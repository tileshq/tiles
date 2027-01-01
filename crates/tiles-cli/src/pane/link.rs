//! The private line between the MCP server that opened a pane and that pane
//! (ADR-073): a pseudo-terminal the server makes and the pane opens by its
//! path (`tiles pane <id> --agent <path>:<token>`, or `--linked` with the
//! address in [`super::open::LINE_ENV`]). Tiles listens on no port and no
//! socket (ADR-009), and a label read from a row would reach the disk in a
//! file, which ADR-027 forbids; bytes in a pseudo-terminal stay in memory
//! and go when either end closes.
//!
//! A pseudo-terminal's path is given to another one once it is closed, and a
//! printed command outlives the session that printed it. So each line has a
//! random token, which the server keeps as the device's window size and the
//! command carries: a pane writes to and reads a device only when its size is
//! the command's token, and then takes the token off it, as the server does
//! when it lets the line go, so a line is never another terminal and never
//! has two panes.
//!
//! One JSON object a line, each at most [`MAX_LINE`] bytes. The server asks
//! and the pane answers with the question's number, so an answer that comes
//! too late is never taken for another's. The pane writes nothing until it
//! is asked but its start, its first frame and its end, so a pick costs the
//! pane nothing here. Asked to show another card it answers twice: that
//! it has the order, and that the card is drawn or why it is not. Both ends
//! read without blocking and drop a line they cannot read; neither ever waits
//! on the other past a deadline.

use std::cell::Cell;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::{Duration, Instant};

use ring::rand::SecureRandom as _;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags};
use rustix::io::{Errno, FdFlags};
use rustix::pty::OpenptFlags;
use rustix::termios::{OptionalActions, Winsize};
use serde::{Deserialize, Serialize};

use super::open::Kept;
use super::wire::{Ask, Lines, MAX_LINE, Omni, Say};

/// Why a pane has no line.
pub const GONE: &str = "this pane's line to the agent is gone";
/// How long a pane tries to send an answer the server is not reading.
const SEND_WAIT: Duration = Duration::from_millis(200);

/// What one read of a line found.
#[derive(Debug, PartialEq, Eq)]
pub struct Read<T> {
    /// The messages, in order.
    pub said: Vec<T>,
    /// The other end is gone.
    pub gone: bool,
}

fn read_all<T: for<'de> Deserialize<'de>>(fd: BorrowedFd<'_>, lines: &mut Lines) -> Read<T> {
    let mut said = Vec::new();
    let mut buf = [0u8; 4096];
    // Bounded, so an end that writes without stopping cannot hold this one.
    for _ in 0..64 {
        match rustix::io::read(fd, &mut buf) {
            Ok(0) => return Read { said, gone: true },
            Ok(n) => lines.feed(&buf[..n], &mut said),
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => break,
            Err(_) => return Read { said, gone: true },
        }
    }
    Read { said, gone: false }
}

/// `token` as a window size.
fn size_of(token: u64) -> Winsize {
    let [a, b, c, d] = [48, 32, 16, 0].map(|shift| ((token >> shift) & 0xffff) as u16);
    Winsize {
        ws_row: a,
        ws_col: b,
        ws_xpixel: c,
        ws_ypixel: d,
    }
}

/// The token a window size holds; `0` for a line that was taken.
fn token_of(size: Winsize) -> u64 {
    [size.ws_row, size.ws_col, size.ws_xpixel, size.ws_ypixel]
        .into_iter()
        .fold(0, |token, part| (token << 16) | u64::from(part))
}

/// A token for one line, never `0`.
fn new_token() -> Result<u64, String> {
    let mut bytes = [0; 8];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "the system gave no random bytes".to_string())?;
    Ok(u64::from_be_bytes(bytes) | 1)
}

fn wait(fd: BorrowedFd<'_>, flags: PollFlags, left: Duration) -> bool {
    let Ok(left) = Timespec::try_from(left) else {
        return false;
    };
    matches!(poll(&mut [PollFd::from_borrowed_fd(fd, flags)], Some(&left)), Ok(n) if n > 0)
}

/// Writes `message` as one line before `within` passes; `false` when it did
/// not all go. `torn` says whether the last one stopped partway, so its end
/// is written first and the reader drops that one alone.
fn send<T: Serialize>(
    fd: BorrowedFd<'_>,
    torn: &Cell<bool>,
    message: &T,
    within: Duration,
) -> bool {
    let Ok(message) = serde_json::to_vec(message) else {
        return false;
    };
    if message.len() > MAX_LINE {
        return false;
    }
    let mut line = Vec::with_capacity(message.len() + 2);
    if torn.get() {
        line.push(b'\n');
    }
    line.extend(message);
    line.push(b'\n');
    let start = Instant::now();
    let mut rest = line.as_slice();
    while !rest.is_empty() {
        match rustix::io::write(fd, rest) {
            Ok(n) => {
                rest = &rest[n..];
                torn.set(!rest.is_empty());
            }
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => {
                let Some(left) = within.checked_sub(start.elapsed()) else {
                    return false;
                };
                if !wait(fd, PollFlags::OUT, left) {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    true
}

/// The server's end.
pub struct Host {
    master: OwnedFd,
    /// Held open, so the line keeps its settings before a pane opens it and
    /// reading it never ends before this end closes.
    slave: OwnedFd,
    path: String,
    token: u64,
    lines: Lines,
    /// The last message stopped partway.
    torn: Cell<bool>,
}

impl Host {
    /// A new line, its path readable and writable by this user alone.
    ///
    /// # Errors
    ///
    /// When the system has no pseudo-terminal or random bytes to give.
    pub fn new() -> Result<Self, String> {
        let failed = |e: String| format!("cannot make a line to the pane: {e}");
        Self::make(new_token().map_err(failed)?).map_err(|e| failed(e.to_string()))
    }

    fn make(token: u64) -> Result<Self, Errno> {
        let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        rustix::io::fcntl_setfd(&master, FdFlags::CLOEXEC)?;
        rustix::pty::grantpt(&master)?;
        rustix::pty::unlockpt(&master)?;
        let path = rustix::pty::ptsname(&master, Vec::new())?
            .into_string()
            .map_err(|_| Errno::INVAL)?;
        let slave = rustix::fs::open(
            path.as_str(),
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        rustix::fs::fchmod(&slave, Mode::RUSR | Mode::WUSR)?;
        // Raw, with no echo: what the server writes must not come back to it.
        let mut raw = rustix::termios::tcgetattr(&slave)?;
        raw.make_raw();
        rustix::termios::tcsetattr(&slave, OptionalActions::Now, &raw)?;
        rustix::termios::tcsetwinsize(&slave, size_of(token))?;
        rustix::fs::fcntl_setfl(&master, OFlags::RDWR | OFlags::NONBLOCK)?;
        Ok(Self {
            master,
            slave,
            path,
            token,
            lines: Lines::default(),
            torn: Cell::new(false),
        })
    }

    /// What the pane's command names the line by: its path and its token.
    #[must_use]
    pub fn address(&self) -> String {
        format!("{}:{:016x}", self.path, self.token)
    }

    /// The line's token.
    #[must_use]
    pub fn token(&self) -> u64 {
        self.token
    }

    /// Asks the pane something; `false` when it is not reading.
    pub fn ask(&self, ask: &Ask) -> bool {
        send(self.master.as_fd(), &self.torn, ask, SEND_WAIT)
    }

    /// What the pane said, waiting up to `within` for the first of it.
    pub fn listen(&mut self, within: Duration) -> Vec<Say> {
        if !wait(self.master.as_fd(), PollFlags::IN, within) {
            return Vec::new();
        }
        read_all(self.master.as_fd(), &mut self.lines).said
    }
}

impl Drop for Host {
    /// Takes the token off the device, which outlives this end while a
    /// child being started holds copies of its descriptors, so a pane never
    /// takes a line its server left.
    fn drop(&mut self) {
        let _ = rustix::termios::tcsetwinsize(&self.slave, size_of(0));
    }
}

/// The pane's end.
pub struct Guest {
    line: OwnedFd,
    lines: Lines,
    /// The last message stopped partway.
    torn: Cell<bool>,
    omni: Option<Omni>,
    /// The split this pane is in, where that stays open after it.
    kept: Option<Kept>,
}

impl Guest {
    /// Takes the line at `address` ([`Host::address`]) without making it
    /// this process's own terminal, reads the session's Omni if the line
    /// names one, and says hello as the pane on `card`; the server asks for
    /// nothing before that.
    /// The device is written to and read only once its window size is the
    /// address's token, which taking the line clears.
    ///
    /// # Errors
    ///
    /// When `address` names no line that still waits for its pane.
    pub fn open(address: &str, card: &str) -> Result<Self, String> {
        Self::open_as(address, card, std::process::id())
    }

    /// [`Guest::open`] by process `pid`.
    pub(super) fn open_as(address: &str, card: &str, pid: u32) -> Result<Self, String> {
        let gone = || GONE.to_string();
        let (path, token) = address
            .rsplit_once(':')
            .and_then(|(path, token)| Some((path, u64::from_str_radix(token, 16).ok()?)))
            .filter(|(path, token)| path.starts_with("/dev/") && *token != 0)
            .ok_or_else(gone)?;
        let line = rustix::fs::open(
            path,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| gone())?;
        if !rustix::termios::tcgetwinsize(&line).is_ok_and(|size| token_of(size) == token) {
            return Err(gone());
        }
        rustix::termios::tcsetwinsize(&line, size_of(0)).map_err(|_| gone())?;
        let mut guest = Self {
            line,
            lines: Lines::default(),
            torn: Cell::new(false),
            omni: None,
            kept: None,
        };
        guest.omni = guest.read().said.into_iter().find_map(|ask| match ask {
            Ask::Omni(omni) => Some(omni),
            Ask::State { .. } | Ask::Show { .. } | Ask::Close | Ask::Split { .. } => None,
        });
        guest.say(&Say::Hello {
            pid,
            token,
            card: card.to_string(),
        });
        Ok(guest)
    }

    /// The Omni the session uses, when its card's rows come from Omni.
    #[must_use]
    pub fn omni(&self) -> Option<&Omni> {
        self.omni.as_ref()
    }

    /// Tells the server something, a report too long for a line made to fit
    /// ([`Say::fitted`]); one it is not reading is dropped.
    pub fn say(&self, say: &Say) {
        let _ = send(
            self.line.as_fd(),
            &self.torn,
            &say.clone().fitted(),
            SEND_WAIT,
        );
    }

    /// The split this pane is in, where the server said it stays open after
    /// the pane ([`Ask::Split`]): the pane closes it as it ends.
    #[must_use]
    pub fn kept(&self) -> Option<&Kept> {
        self.kept.as_ref()
    }

    /// What the server asked since the last read. The split the pane is in
    /// is kept as it passes; the first one that names a split stands, so no
    /// later line names another terminal to close.
    pub fn read(&mut self) -> Read<Ask> {
        let read: Read<Ask> = read_all(self.line.as_fd(), &mut self.lines);
        for ask in &read.said {
            if let Ask::Split { ghostty, terminal } = ask
                && self.kept.is_none()
            {
                self.kept = Kept::new(*ghostty, terminal);
            }
        }
        read
    }
}

impl AsFd for Guest {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.line.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsFd as _;
    use std::time::{Duration, Instant};

    use super::{Ask, Guest, Host, Omni, SEND_WAIT, Say, send, size_of, token_of};

    const CARD: &str = "a1b2c3";

    const SOON: Duration = Duration::from_secs(5);

    fn heard(host: &mut Host, n: usize) -> Vec<Say> {
        let start = Instant::now();
        let mut out = Vec::new();
        while out.len() < n && start.elapsed() < SOON {
            out.extend(host.listen(Duration::from_millis(50)));
        }
        out
    }

    fn asked(guest: &mut Guest, n: usize) -> Vec<Ask> {
        let start = Instant::now();
        let mut out = Vec::new();
        while out.len() < n && start.elapsed() < SOON {
            out.extend(guest.read().said);
            std::thread::sleep(Duration::from_millis(5));
        }
        out
    }

    #[test]
    fn both_ends_hear_each_other_and_neither_hears_itself() {
        let mut host = Host::new().unwrap();
        assert_eq!(host.listen(Duration::ZERO), []);
        let mut guest = Guest::open(&host.address(), CARD).unwrap();
        let hello = Say::Hello {
            pid: std::process::id(),
            token: host.token(),
            card: CARD.into(),
        };
        assert_eq!(heard(&mut host, 1), [hello]);
        let ask = Ask::State {
            n: 7,
            shared: vec!["Omni".into()],
        };
        assert!(host.ask(&ask));
        assert!(host.ask(&Ask::Close));
        assert_eq!(asked(&mut guest, 2), [ask, Ask::Close]);
        guest.say(&Say::Ready);
        guest.say(&Say::Closed);
        assert_eq!(heard(&mut host, 2), [Say::Ready, Say::Closed]);
        assert_eq!(guest.read().said, []);
    }

    #[test]
    fn the_line_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let host = Host::new().unwrap();
        let mode = std::fs::metadata(&host.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_pane_sees_its_server_go() {
        let host = Host::new().unwrap();
        let mut guest = Guest::open(&host.address(), CARD).unwrap();
        assert!(!guest.read().gone);
        drop(host);
        // Soon, not at once: a child another test starts holds the line
        // until it runs its program.
        let start = Instant::now();
        while !guest.read().gone {
            assert!(start.elapsed() < SOON, "the pane never saw it");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Saying something to no one neither fails nor waits long.
        let start = Instant::now();
        guest.say(&Say::Ready);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_line_the_server_dropped_takes_no_pane_though_a_child_holds_it() {
        // A child another thread starts holds copies of every descriptor
        // until it runs its program, which keep the device open.
        let host = Host::new().unwrap();
        let address = host.address();
        let _childs = (
            host.master.try_clone().unwrap(),
            host.slave.try_clone().unwrap(),
        );
        drop(host);
        assert!(Guest::open(&address, CARD).is_err());
    }

    #[test]
    fn an_address_that_names_no_line_is_refused() {
        for address in [
            "/etc/passwd:0000000000000001",
            "/dev/null:0000000000000001",
            "/dev/no-such-tty:0000000000000001",
            "/dev/null",
            ":1",
            "",
            "x",
        ] {
            assert!(Guest::open(address, CARD).is_err(), "{address}");
        }
    }

    #[test]
    fn a_device_that_is_not_the_commands_own_line_is_neither_written_nor_read() {
        // A recycled path: another line, or a terminal of any size, stands
        // where the command's line was.
        let mut other = Host::new().unwrap();
        let other_path = other.path.clone();
        for token in [other.token() ^ (1 << 40), 1, 0] {
            let stale = format!("{other_path}:{token:016x}");
            assert!(Guest::open(&stale, CARD).is_err(), "{stale}");
        }
        rustix::termios::tcsetwinsize(&other.master, size_of(0)).unwrap();
        assert!(Guest::open(&format!("{other_path}:{:016x}", 0), CARD).is_err());
        assert_eq!(other.listen(Duration::from_millis(50)), []);
        // What was said before is still there to be read by its own pane.
        rustix::termios::tcsetwinsize(&other.master, size_of(other.token())).unwrap();
        let omni = Omni {
            url: "https://acme.omniapp.co/api".into(),
            model: Some("4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01".into()),
        };
        assert!(other.ask(&Ask::Omni(omni.clone())));
        let stale = format!("{other_path}:{:016x}", other.token() ^ (1 << 40));
        assert!(Guest::open(&stale, CARD).is_err());
        let mut own = Guest::open(&other.address(), CARD).unwrap();
        assert_eq!(own.omni(), Some(&omni));
        assert_eq!(own.read().said, []);
        assert!(other.ask(&Ask::Close));
        assert_eq!(asked(&mut own, 1), [Ask::Close]);
    }

    #[test]
    fn a_line_takes_one_pane_even_after_that_one_ends() {
        let mut host = Host::new().unwrap();
        let address = host.address();
        let first = Guest::open(&address, CARD).unwrap();
        assert!(Guest::open(&address, CARD).is_err());
        drop(first);
        assert!(Guest::open(&address, CARD).is_err());
        assert_eq!(heard(&mut host, 2).len(), 1, "one hello");
    }

    #[test]
    fn a_token_is_a_window_size_and_back_and_no_two_lines_share_one() {
        for token in [1, u64::MAX, 0x0102_0304_0506_0708] {
            assert_eq!(token_of(size_of(token)), token);
        }
        let (a, b) = (Host::new().unwrap(), Host::new().unwrap());
        assert_ne!(a.token(), b.token());
    }

    // A message that does not fit stops partway; the next one, such as a
    // close, is read all the same.
    #[test]
    fn a_message_after_one_that_did_not_fit_is_read() {
        let mut host = Host::new().unwrap();
        let mut guest = Guest::open(&host.address(), CARD).unwrap();
        let ask = Ask::State {
            n: 1,
            shared: vec!["x".repeat(1000)],
        };
        while host.ask(&ask) {}
        assert!(guest.read().said.iter().all(|a| *a == ask));
        assert!(host.ask(&Ask::Close));
        let start = Instant::now();
        let mut last = None;
        while last != Some(Ask::Close) && start.elapsed() < SOON {
            last = guest.read().said.pop().or(last);
        }
        assert_eq!(last, Some(Ask::Close));

        let say = Say::Failed {
            why: "x".repeat(1000),
        };
        while send(guest.line.as_fd(), &guest.torn, &say, SEND_WAIT) {}
        heard(&mut host, 1);
        guest.say(&Say::Closed);
        let start = Instant::now();
        let mut last = None;
        while last != Some(Say::Closed) && start.elapsed() < SOON {
            last = host.listen(Duration::from_millis(50)).pop().or(last);
        }
        assert_eq!(last, Some(Say::Closed));
    }

    // A report over one line's MAX_LINE bytes still arrives: its labels
    // go first, then its last picks, and the rest is as the pane read it.
    #[test]
    fn a_report_too_long_for_a_line_arrives_without_its_labels_first() {
        use super::super::wire::{MAX_LINE, Pick, Report, What};
        let pick = |i: usize, labels: usize| Pick {
            what: What::Hidden {
                column: "region".into(),
                series: 2,
            },
            card: i + 1,
            title: format!("Orders by region, card {i}"),
            rows: vec![i + 1],
            labels: vec!["é".repeat(200); labels],
            labels_cut: false,
        };
        let labelled = Report {
            title: "Orders".into(),
            cards: 3,
            picks: (0..3).map(|i| pick(i, 50)).collect(),
            ..Report::default()
        };
        let many = Report {
            title: "Orders".into(),
            cards: 600,
            picks: (0..600).map(|i| pick(i, 0)).collect(),
            ..Report::default()
        };
        for report in [&labelled, &many] {
            let whole = Say::State {
                n: 1,
                card: CARD.into(),
                report: report.clone(),
            };
            assert!(serde_json::to_vec(&whole).unwrap().len() > MAX_LINE);
        }
        let mut host = Host::new().unwrap();
        let guest = Guest::open(&host.address(), CARD).unwrap();
        heard(&mut host, 1);
        let says = std::thread::spawn({
            let many = many.clone();
            move || {
                for (n, report) in [(1, labelled), (2, many)] {
                    guest.say(&Say::State {
                        n,
                        card: CARD.into(),
                        report,
                    });
                }
            }
        });
        let said = heard(&mut host, 2);
        says.join().unwrap();
        let [
            Say::State {
                n: 1, report: one, ..
            },
            Say::State {
                n: 2, report: two, ..
            },
        ] = &said[..]
        else {
            panic!("{said:?}");
        };
        let unlabelled: Vec<Pick> = (0..3)
            .map(|i| Pick {
                labels_cut: true,
                ..pick(i, 0)
            })
            .collect();
        assert_eq!(one.picks, unlabelled);
        assert_eq!(
            (one.title.as_str(), one.cards, one.left_out),
            ("Orders", 3, 0)
        );
        assert!(!two.picks.is_empty() && two.picks.len() < 600);
        assert_eq!(two.picks[..], many.picks[..two.picks.len()]);
        assert_eq!(two.left_out, 600 - two.picks.len());
    }

    #[test]
    fn a_line_nobody_reads_fills_up_and_never_blocks() {
        let host = Host::new().unwrap();
        let _guest = Guest::open(&host.address(), CARD).unwrap();
        let start = Instant::now();
        let ask = Ask::State {
            n: 1,
            shared: vec!["x".repeat(1000)],
        };
        let mut full = false;
        for _ in 0..200 {
            if !host.ask(&ask) {
                full = true;
                break;
            }
        }
        assert!(full, "the line never filled");
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
