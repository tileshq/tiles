//! How a pane ends (ADR-224). The server is told first; then the pane
//! closes the split it is in where its terminal keeps that open after it,
//! as Ghostty does a split it was given a command for: only the split the
//! server named, only once, and nothing where it named none; the screen
//! goes back last.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::super::link::{Guest, Host};
use super::super::open::{Cmd, GHOSTTY};
use super::super::wire::{Ask, Say};
use super::super::{Link, NO_ROWS, end};

const CARD: &str = "a1b2c3";
/// Ghostty's id of a split.
const SPLIT: &str = "5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77";
const SOON: Duration = Duration::from_secs(5);

/// What a pane's end did, in the order it did it.
type Log = RefCell<Vec<String>>;

/// The screen a pane holds as it ends, which says when it goes back.
struct Screen<'a>(&'a Log);

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().push("the screen went back".into());
    }
}

/// The server's end of a line, and a pane on it.
fn linked() -> (RefCell<Host>, Link) {
    let host = Host::new().unwrap();
    let guest = Guest::open(&host.address(), CARD).unwrap();
    (RefCell::new(host), RefCell::new(Some(guest)))
}

fn split(ghostty: u32, terminal: &str) -> Ask {
    Ask::Split {
        ghostty,
        terminal: terminal.to_string(),
    }
}

/// Has the pane read its line until the server's `Close`, sent here last.
fn read_all(host: &RefCell<Host>, link: &Link) {
    assert!(host.borrow().ask(&Ask::Close));
    let begun = Instant::now();
    loop {
        let read = link.borrow_mut().as_mut().unwrap().read();
        if read.said.contains(&Ask::Close) {
            return;
        }
        assert!(begun.elapsed() < SOON, "the line was never read whole");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What the pane said by now that is not its start: its end, once it came.
fn told(host: &RefCell<Host>) -> Vec<Say> {
    let begun = Instant::now();
    let mut said = Vec::new();
    while said.is_empty() && begun.elapsed() < SOON {
        said.extend(host.borrow_mut().listen(Duration::from_millis(50)));
        said.retain(|say| !matches!(say, Say::Hello { .. }));
    }
    said
}

/// Ends the pane on `link` as `shown` went, each command it runs answered by
/// `reply`, and returns how it ended and what happened in order: what the
/// server had been told by the time a command ran, the command's words after
/// its script, and the screen going back.
fn ended(
    host: &RefCell<Host>,
    link: &Link,
    shown: Result<(), &str>,
    reply: Result<&str, &str>,
) -> (Result<(), String>, Vec<String>) {
    let log = Log::default();
    let run = |cmd: &Cmd| {
        assert_eq!(cmd.program, "/usr/bin/osascript");
        assert_eq!(cmd.args[..3], ["-l", "JavaScript", "-e"]);
        assert_eq!(cmd.args[3], GHOSTTY, "Ghostty's own script");
        let mut log = log.borrow_mut();
        log.push(format!("the server heard {:?}", told(host)));
        log.push(cmd.args[4..].join(" "));
        reply.map(String::from).map_err(String::from)
    };
    let shown = shown.map(|()| Screen(&log)).map_err(String::from);
    let how = end(link, shown, false, &run);
    (how, log.into_inner())
}

#[test]
fn a_pane_tells_the_server_then_closes_its_ghostty_split_then_gives_the_screen_back() {
    let (host, link) = linked();
    assert!(host.borrow().ask(&split(9, SPLIT)));
    // The first split named stands: no later line names another terminal.
    assert!(
        host.borrow()
            .ask(&split(7, "0A0A0A0A-0000-4000-8000-000000000000"))
    );
    read_all(&host, &link);
    let (how, did) = ended(&host, &link, Ok(()), Ok("ok\n"));
    assert_eq!(how, Ok(()));
    assert_eq!(
        did,
        [
            "the server heard [Closed]".to_string(),
            format!("9 close {SPLIT}"),
            "the screen went back".to_string(),
        ]
    );
}

// The server names the split once Ghostty answered it, so a pane that ends
// at once may not have read its line since: it reads it as it ends.
#[test]
fn a_split_named_after_the_panes_last_read_is_still_closed() {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use std::os::fd::AsFd as _;
    let (host, link) = linked();
    assert!(host.borrow().ask(&split(9, SPLIT)));
    {
        let pane = link.borrow();
        let fd = pane.as_ref().unwrap().as_fd();
        let soon = Timespec::try_from(SOON).unwrap();
        let held = poll(
            &mut [PollFd::from_borrowed_fd(fd, PollFlags::IN)],
            Some(&soon),
        );
        assert!(matches!(held, Ok(1)), "the line holds it: {held:?}");
    }
    let (how, did) = ended(&host, &link, Ok(()), Ok("ok\n"));
    assert_eq!(how, Ok(()));
    assert_eq!(did[1], format!("9 close {SPLIT}"), "{did:?}");
}

#[test]
fn a_split_that_does_not_close_is_asked_once_and_the_pane_ends_all_the_same() {
    let failed = [
        Err("osascript did not answer"),
        Err("Ghostty refused the request (-1728)"),
        Ok(""),
    ];
    for reply in failed {
        let (host, link) = linked();
        assert!(host.borrow().ask(&split(9, SPLIT)));
        read_all(&host, &link);
        let (how, did) = ended(&host, &link, Ok(()), reply);
        assert_eq!(how, Ok(()), "{reply:?}");
        assert_eq!(did.len(), 3, "{reply:?}: {did:?}");
        assert_eq!(did[2], "the screen went back", "{reply:?}");
    }
}

#[test]
fn a_pane_told_of_no_split_asks_nothing_of_any_terminal() {
    let back = ["the screen went back".to_string()];
    // A pane the user started has no line.
    let (host, _) = linked();
    let (how, did) = ended(&host, &RefCell::new(None), Ok(()), Ok("ok\n"));
    assert_eq!((how, did.as_slice()), (Ok(()), &back[..]));
    // Every opener but Ghostty's names no split.
    let (host, link) = linked();
    read_all(&host, &link);
    let (how, did) = ended(&host, &link, Ok(()), Ok("ok\n"));
    assert_eq!((how, did.as_slice()), (Ok(()), &back[..]));
    assert_eq!(told(&host), [Say::Closed]);
    // Nor is one closed that Ghostty could not have named.
    let long = "a".repeat(65);
    for (ghostty, terminal) in [
        (0, SPLIT),
        (9, ""),
        (9, "a b"),
        (9, "$(id)"),
        (9, long.as_str()),
    ] {
        let (host, link) = linked();
        assert!(host.borrow().ask(&split(ghostty, terminal)));
        read_all(&host, &link);
        let (_, did) = ended(&host, &link, Ok(()), Ok("ok\n"));
        assert_eq!(did, back, "{ghostty} {terminal:?}");
    }
}

// A pane that failed gave its screen back as it failed, and says why there:
// its split stays, Ghostty's notice under the reason, until a key is pressed.
#[test]
fn a_pane_that_failed_leaves_its_split_with_why() {
    let (host, link) = linked();
    assert!(host.borrow().ask(&split(9, SPLIT)));
    read_all(&host, &link);
    let (how, did) = ended(&host, &link, Err("no card a1b2c3"), Ok("ok\n"));
    assert_eq!(how, Err("no card a1b2c3".into()));
    assert!(did.is_empty(), "no terminal is asked anything: {did:?}");
    let why = "no card a1b2c3".to_string();
    assert_eq!(told(&host), [Say::Failed { why }]);
    // A reason that may quote a fetched row is not told.
    let (host, link) = linked();
    let shown: Result<Screen<'_>, String> = Err("a row".into());
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    assert_eq!(end(&link, shown, true, &never), Err("a row".into()));
    let why = NO_ROWS.to_string();
    assert_eq!(told(&host), [Say::Failed { why }]);
}
