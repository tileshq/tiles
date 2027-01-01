//! What Tiles does with each sequence an agent writes: the named table and
//! the [`Router`]. A sequence in no row is dropped and counted, so a gap
//! shows as a line in the trace and never as a byte on the terminal.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use super::facts::Facts;
use super::memory;
use super::mirror::{self, Ledger};
use super::sniff::{Item, Splitter, Str};
use crate::sanitize;

/// Most sequences of one read that reach the terminal or the agent.
pub const MAX_REQUESTS: usize = 256;
/// Most bytes of answers to one read.
pub const MAX_REPLY: usize = 64 * 1024;
/// Most distinct dropped sequences named; the rest share one name.
pub const MAX_NAMES: usize = 256;
/// Where sequences past [`MAX_NAMES`] are counted.
const OTHERS: &str = "others";
/// Longest a theme switch is held back for the colours that go with it.
const THEME_WAIT: Duration = Duration::from_millis(300);
/// How long answers to Tiles' own questions may still come.
const THEME_LATE: Duration = Duration::from_secs(5);
/// Screens' worth of repeated characters written out in one read.
const MAX_REPEATS: usize = 4;

/// What is done with a class of sequence.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Drawn on the memory terminal only.
    Draw,
    /// Marks a whole frame; never forwarded.
    Frame,
    /// Set on the terminal too, and undone at the end.
    Mirror,
    /// Answered by Tiles.
    Answer,
    /// Written to the terminal cleaned and cut.
    Forward,
    /// Nothing is written anywhere; counted.
    Drop,
}

/// Each row: its name, what is done, and example bytes. Read by the test
/// that holds the code below to it.
#[cfg(test)]
pub const TABLE: &[(&str, Action, &str)] = &[
    ("text", Action::Draw, "text 界\r\n"),
    ("cursor moves", Action::Draw, "\x1b[3;4H"),
    ("erase", Action::Draw, "\x1b[2J"),
    ("erase of kept lines", Action::Draw, "\x1b[3J"),
    ("scroll", Action::Draw, "\x1b[2S"),
    ("SGR", Action::Draw, "\x1b[1;38;2;1;2;3m"),
    ("scroll region", Action::Draw, "\x1b[2;9r"),
    ("saved cursor", Action::Draw, "\x1b7"),
    ("index, reverse index, next line", Action::Draw, "\x1bM"),
    ("alternate screen 47", Action::Draw, "\x1b[?47h"),
    ("alternate screen 1047", Action::Draw, "\x1b[?1047h"),
    ("alternate screen 1049", Action::Draw, "\x1b[?1049h"),
    ("show and hide", Action::Draw, "\x1b[?25l"),
    ("REP", Action::Draw, "x\x1b[3b"),
    ("line drawing", Action::Draw, "\x1b(0q"),
    ("insert mode", Action::Drop, "\x1b[4h"),
    ("autowrap off", Action::Draw, "\x1b[?7lx"),
    ("soft reset", Action::Draw, "\x1b[!p"),
    ("synchronized update", Action::Frame, "\x1b[?2026h"),
    ("mouse 9", Action::Mirror, "\x1b[?9h"),
    ("mouse 1000", Action::Mirror, "\x1b[?1000h"),
    ("mouse 1002", Action::Mirror, "\x1b[?1002h"),
    ("mouse 1003", Action::Mirror, "\x1b[?1003h"),
    ("mouse 1005", Action::Mirror, "\x1b[?1005h"),
    ("mouse 1006", Action::Mirror, "\x1b[?1006h"),
    ("mouse 1016", Action::Mirror, "\x1b[?1016h"),
    ("focus 1004", Action::Mirror, "\x1b[?1004h"),
    ("paste 2004", Action::Mirror, "\x1b[?2004h"),
    ("app cursor 1", Action::Mirror, "\x1b[?1h"),
    ("keypad", Action::Mirror, "\x1b="),
    ("cursor blink 12", Action::Mirror, "\x1b[?12h"),
    ("alternate scroll 1007", Action::Mirror, "\x1b[?1007l"),
    ("grapheme clusters 2027", Action::Mirror, "\x1b[?2027l"),
    ("theme reports 2031", Action::Mirror, "\x1b[?2031h"),
    ("theme query", Action::Answer, "\x1b[?996n"),
    ("keyboard push", Action::Mirror, "\x1b[>1u"),
    ("keyboard set", Action::Mirror, "\x1b[=1u"),
    ("modifyOtherKeys", Action::Mirror, "\x1b[>4;1m"),
    ("cursor shape", Action::Mirror, "\x1b[5 q"),
    ("cursor colour set", Action::Mirror, "\x1b]12;#ff8000\x07"),
    ("pointer shape", Action::Mirror, "\x1b]22;pointer\x07"),
    (
        "agent state",
        Action::Mirror,
        "\x1b]7501;state=idle:app=codex\x07",
    ),
    ("agent state query", Action::Drop, "\x1b]7501;?\x07"),
    (
        "notification query",
        Action::Answer,
        "\x1b]99;i=opentui-notifications:p=?;\x07",
    ),
    ("text sizing", Action::Draw, "\x1b]66;w=1;x\x07"),
    ("text sizing check", Action::Drop, "\x1b]66;w=1; \x07"),
    ("other colours query", Action::Drop, "\x1b]17;?\x07"),
    ("title", Action::Forward, "\x1b]2;a title\x07"),
    ("title stack", Action::Mirror, "\x1b[22;0t"),
    ("notification 9", Action::Forward, "\x1b]9;done\x07"),
    ("notification 99", Action::Forward, "\x1b]99;i=1;done\x1b\\"),
    (
        "notification 777",
        Action::Forward,
        "\x1b]777;notify;a;b\x07",
    ),
    ("bell", Action::Forward, "\x07"),
    ("clipboard write", Action::Forward, "\x1b]52;c;aGk=\x07"),
    ("clipboard read", Action::Drop, "\x1b]52;c;?\x07"),
    ("hyperlink", Action::Drop, "\x1b]8;;https://x.test\x1b\\"),
    ("palette set", Action::Drop, "\x1b]4;1;#ff0000\x1b\\"),
    ("foreground set", Action::Drop, "\x1b]10;#000000\x1b\\"),
    ("background set", Action::Drop, "\x1b]11;#000000\x1b\\"),
    ("palette reset", Action::Drop, "\x1b]104\x1b\\"),
    ("foreground reset", Action::Drop, "\x1b]110\x1b\\"),
    ("background reset", Action::Drop, "\x1b]111\x1b\\"),
    ("OSC 7", Action::Drop, "\x1b]7;file:///x\x07"),
    ("OSC 133", Action::Drop, "\x1b]133;A\x07"),
    ("OSC 633", Action::Drop, "\x1b]633;A\x07"),
    ("OSC 1337", Action::Drop, "\x1b]1337;SetMark\x07"),
    ("cursor query", Action::Answer, "\x1b[6n"),
    ("DEC cursor query", Action::Answer, "\x1b[?6n"),
    ("status query", Action::Answer, "\x1b[5n"),
    ("DA1", Action::Answer, "\x1b[c"),
    ("DA2", Action::Answer, "\x1b[>c"),
    ("XTVERSION", Action::Answer, "\x1b[>q"),
    ("keyboard query", Action::Answer, "\x1b[?u"),
    ("foreground query", Action::Answer, "\x1b]10;?\x07"),
    ("background query", Action::Answer, "\x1b]11;?\x07"),
    ("cursor colour query", Action::Answer, "\x1b]12;?\x07"),
    ("palette query", Action::Answer, "\x1b]4;1;?\x07"),
    ("mode query", Action::Answer, "\x1b[?2026$p"),
    ("size query 14 t", Action::Answer, "\x1b[14t"),
    ("size query 16 t", Action::Answer, "\x1b[16t"),
    ("size query 18 t", Action::Answer, "\x1b[18t"),
    ("resize request", Action::Drop, "\x1b[8;50;200t"),
    ("title report", Action::Drop, "\x1b[21t"),
    ("XTGETTCAP", Action::Answer, "\x1bP+q524742\x1b\\"),
    ("DECRQSS", Action::Answer, "\x1bP$qm\x1b\\"),
    ("kitty graphics", Action::Drop, "\x1b_Ga=d\x1b\\"),
    ("sixel", Action::Drop, "\x1bP0;1q#0\x1b\\"),
    ("privacy message", Action::Drop, "\x1b^x\x1b\\"),
    ("start of string", Action::Drop, "\x1bXx\x1b\\"),
];

/// The screen facts a reply needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Now {
    /// Rows and columns.
    pub size: (u16, u16),
    /// The memory terminal's cursor, row and column.
    pub cursor: (u16, u16),
    /// Whether the cursor shows.
    pub cursor_shown: bool,
    /// Whether the memory terminal is on its alternate screen.
    pub alternate: bool,
}

/// Where the router sends each piece of the agent's output, in order.
pub trait Host {
    /// Drawing for [`super::Memory::feed`]: one whole sequence, or text.
    fn draw(&mut self, bytes: &[u8]);
    /// The screen as it stands, every earlier piece drawn.
    fn now(&mut self) -> Now;
    /// Bytes for the agent.
    fn answer(&mut self, bytes: &[u8]);
    /// Bytes for the terminal, built by [`super::mirror`].
    fn terminal(&mut self, bytes: &[u8]);
    /// A synchronized update began (`true`) or ended.
    fn update(&mut self, on: bool);
    /// The agent placed its cursor at `row` and `col`, counted from 1 as the
    /// sequence has them, a missing or 0 parameter read as 1, by
    /// `CSI row;col H` or `CSI row;col f`. Told before the sequence is drawn.
    fn placed(&mut self, _row: u16, _col: u16) {}
}

/// What one sequence leads to.
#[derive(Debug, Default)]
struct Decision {
    draw: Vec<u8>,
    /// `draw` is characters, not a sequence.
    text: bool,
    /// Bytes for the terminal, and whether the ledger holds them: those are
    /// never withheld, or it would not say what is set there.
    terminal: Vec<u8>,
    held: bool,
    answer: Vec<u8>,
    update: Option<bool>,
}

impl Decision {
    fn draw(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            draw: bytes.into(),
            ..Self::default()
        }
    }
    fn answer(text: impl Into<String>) -> Self {
        Self {
            answer: text.into().into_bytes(),
            ..Self::default()
        }
    }
    fn mirror(bytes: Vec<u8>) -> Self {
        Self {
            terminal: bytes,
            held: true,
            ..Self::default()
        }
    }
    fn forward(bytes: Vec<u8>) -> Self {
        Self {
            terminal: bytes,
            ..Self::default()
        }
    }
}

/// Which character sets are chosen, and the last character drawn. The
/// memory terminal knows only ASCII and no `REP`, so both are written out
/// before it.
#[derive(Debug, Default)]
struct Pen {
    /// G0 and G1 hold line drawing.
    sets: [bool; 2],
    /// G1 is shifted in.
    shift: bool,
    saved: ([bool; 2], bool),
    /// The start of a character cut between two reads.
    partial: Vec<u8>,
    last: Option<char>,
}

impl Pen {
    fn drawing(&self) -> bool {
        self.sets[usize::from(self.shift)]
    }

    /// `text` as the memory terminal draws it: no shift, no bell, and box
    /// characters where line drawing is chosen.
    fn write(&mut self, text: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        for b in text {
            match *b {
                b @ (0x07 | 0x0e | 0x0f) => {
                    if b != 0x07 {
                        self.shift = b == 0x0e;
                    }
                    // Like the control left out, a NUL ends a character cut
                    // before it, so that it never joins the bytes after.
                    if self.cut(&out) {
                        out.push(0);
                    }
                }
                b @ 0x5f..=0x7e if self.drawing() => {
                    let at = usize::from(b - 0x5f);
                    let c = LINES.get(at).copied().unwrap_or(' ');
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                b => out.push(b),
            }
        }
        self.remember(&out);
        out
    }

    /// Whether the text before `out` and `out` end inside a character.
    fn cut(&self, out: &[u8]) -> bool {
        let mut end = self.partial.clone();
        end.extend_from_slice(&out[out.len().saturating_sub(3)..]);
        memory::cut_len(&end) > 0
    }

    fn remember(&mut self, text: &[u8]) {
        let mut end = std::mem::take(&mut self.partial);
        end.extend_from_slice(text);
        let mut chunks = end.utf8_chunks().peekable();
        while let Some(chunk) = chunks.next() {
            self.last = chunk
                .valid()
                .chars()
                .rfind(|c| !c.is_control())
                .or(self.last);
            let bad = chunk.invalid();
            // Only a cut character waits for its rest.
            if chunks.peek().is_none()
                && std::str::from_utf8(bad).is_err_and(|e| e.error_len().is_none())
            {
                self.partial = bad.to_vec();
            } else if !bad.is_empty() {
                self.last = Some(char::REPLACEMENT_CHARACTER);
            }
        }
    }
}

/// A light or dark switch of the terminal: its report is held back while
/// its new colours are asked for, so an agent that asks on the report is
/// not told the old ones.
#[derive(Debug, Default)]
struct Theme {
    /// The last report, 1 for dark and 2 for light.
    is: Option<u8>,
    /// When the colours were asked for, while answers may still come.
    asked: Option<Duration>,
    /// The agent has not been told yet.
    owed: bool,
    /// Another switch came while asking.
    again: bool,
    /// Colours answered, as `OSC` 10 to 12 and 4 gave them.
    colours: [Option<(u8, u8, u8)>; 3],
    palette: Vec<(u8, (u8, u8, u8))>,
    /// The palette numbers known at the start, asked for at each switch.
    wanted: Vec<u8>,
    to_terminal: Vec<u8>,
    to_agent: Vec<u8>,
}

/// DEC line drawing from 0x5f to 0x7e.
const LINES: [char; 32] = [
    ' ', '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─',
    '⎼', '⎽', '├', '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·',
];

/// The agent's output, sorted.
#[derive(Debug, Default)]
pub struct Router {
    /// What is set on the terminal.
    pub ledger: Ledger,
    /// What the terminal answered.
    pub facts: Facts,
    /// Every sequence dropped, with how often.
    pub dropped: BTreeMap<String, u64>,
    /// Attributes the memory terminal cannot hold, with how often each was
    /// asked for.
    pub lost: BTreeMap<&'static str, u64>,
    splitter: Splitter,
    pen: Pen,
    /// The agent is inside its own synchronized update.
    update: bool,
    /// Repeated characters written out in this read.
    repeats: usize,
    /// The agent turned autowrap off, which the memory terminal cannot.
    nowrap: bool,
    theme: Theme,
    /// The start of a character cut between two reads, while `nowrap`.
    tail: Vec<u8>,
}

/// CSI parameters: each `;` part's `:` subparts; `None` when malformed.
/// A number past 65,535 is 65,535, however long, as in xterm.
fn params(body: &[u8]) -> Option<Vec<Vec<u16>>> {
    if body.is_empty() {
        return Some(Vec::new());
    }
    body.split(|b| *b == b';')
        .map(|part| {
            part.split(|b| *b == b':')
                .map(|n| {
                    if n.is_empty() {
                        return Some(0);
                    }
                    match std::str::from_utf8(n).ok()?.parse::<u32>() {
                        Ok(n) => Some(u16::try_from(n).unwrap_or(u16::MAX)),
                        Err(e)
                            if *e.kind() == std::num::IntErrorKind::PosOverflow
                                && n.iter().all(u8::is_ascii_digit) =>
                        {
                            Some(u16::MAX)
                        }
                        Err(_) => None,
                    }
                })
                .collect()
        })
        .collect()
}

impl Router {
    /// A router for a terminal that answered `facts`.
    #[must_use]
    pub fn new(facts: Facts) -> Self {
        Self {
            ledger: Ledger::new(&facts),
            facts,
            ..Self::default()
        }
    }

    /// Sorts one read of the agent's output into `host`.
    pub fn feed(&mut self, bytes: &[u8], host: &mut dyn Host) {
        let (mut requests, mut replied, mut rung) = (0, 0, false);
        self.repeats = 0;
        let mut splitter = std::mem::take(&mut self.splitter);
        splitter.feed(bytes, &mut |item| {
            if let Item::Text(text) = item {
                // Once a read: a flood of bells is one bell.
                if text.contains(&0x07) && !std::mem::replace(&mut rung, true) {
                    host.terminal(b"\x07");
                }
                let drawn = self.pen.write(text);
                if self.nowrap {
                    self.unwrapped(&drawn, host);
                } else if !drawn.is_empty() {
                    host.draw(&drawn);
                }
                return;
            }
            self.end_cut(host);
            let d = self.decide(item, host);
            if let Some(on) = d.update {
                self.update = on;
                host.update(on);
            }
            if d.text && self.nowrap {
                self.unwrapped(&d.draw, host);
            } else if !d.draw.is_empty() {
                host.draw(&d.draw);
            }
            if d.terminal.is_empty() && d.answer.is_empty() {
                return;
            }
            requests += 1;
            let room = requests <= MAX_REQUESTS && replied + d.answer.len() <= MAX_REPLY;
            if !room && !d.held {
                self.drop_named("requests past a read's limit");
                return;
            }
            if !d.terminal.is_empty() {
                host.terminal(&d.terminal);
            }
            if !d.answer.is_empty() {
                replied += d.answer.len();
                host.answer(&d.answer);
            }
        });
        self.splitter = splitter;
    }

    /// Reads one whole sequence the terminal sent, outside a paste. `true`
    /// when it was for Tiles and goes no further: a theme report, or an
    /// answer to Tiles' own question. The agent's own questions never reach
    /// the terminal, so no answer taken here can be to one of them.
    pub fn hear(&mut self, seq: &[u8], now: Duration) -> bool {
        if let [
            0x1b,
            b'[',
            b'?',
            b'9',
            b'9',
            b'7',
            b';',
            n @ (b'1' | b'2'),
            b'n',
        ] = seq
        {
            if !self.ledger.is_set(2031) {
                return false;
            }
            self.theme.is = Some(n - b'0');
            self.theme.owed = true;
            if self.asking(now) {
                self.theme.again = true;
            } else {
                self.ask(now);
            }
            return true;
        }
        if !self.asking(now) {
            return false;
        }
        if seq == b"\x1b[0n" {
            self.settle();
            self.theme.asked = None;
            if std::mem::take(&mut self.theme.again) {
                self.ask(now);
            } else {
                self.tell();
            }
            return true;
        }
        let body = seq.strip_prefix(b"\x1b]").and_then(|s| {
            s.strip_suffix(b"\x07")
                .or_else(|| s.strip_suffix(b"\x1b\\"))
        });
        let Some(body) = body.and_then(|b| std::str::from_utf8(b).ok()) else {
            return false;
        };
        let (code, rest) = body.split_once(';').unwrap_or((body, ""));
        match (code, rest.split_once(';')) {
            ("10", None) => self.theme.colours[0] = colour(rest),
            ("11", None) => self.theme.colours[1] = colour(rest),
            ("12", None) => self.theme.colours[2] = colour(rest),
            ("4", Some((n, rgb))) => {
                if let (Ok(n), Some(rgb)) = (n.parse(), colour(rgb))
                    && self.theme.wanted.contains(&n)
                {
                    self.theme.palette.retain(|(at, _)| *at != n);
                    self.theme.palette.push((n, rgb));
                }
            }
            _ => return false,
        }
        // One that came after the wait is used at once.
        if !self.theme.owed {
            self.settle();
        }
        true
    }

    /// Bytes for the terminal and for the agent that [`Router::hear`] or the
    /// clock led to.
    pub fn themes(&mut self, now: Duration) -> (Vec<u8>, Vec<u8>) {
        if self.theme.owed && self.due().is_some_and(|due| now >= due) {
            self.settle();
            self.tell();
        }
        let t = &mut self.theme;
        (
            std::mem::take(&mut t.to_terminal),
            std::mem::take(&mut t.to_agent),
        )
    }

    /// When [`Router::themes`] must be called though nothing was heard.
    #[must_use]
    pub fn due(&self) -> Option<Duration> {
        let asked = self.theme.asked.filter(|_| self.theme.owed);
        asked.map(|asked| asked + THEME_WAIT)
    }

    fn asking(&self, now: Duration) -> bool {
        let asked = self.theme.asked;
        asked.is_some_and(|asked| now.saturating_sub(asked) < THEME_LATE)
    }

    fn ask(&mut self, now: Duration) {
        let t = &mut self.theme;
        t.asked = Some(now);
        t.colours = [None; 3];
        t.palette.clear();
        // The agent's colour on the cursor is not the terminal's own.
        let cursor = !self.ledger.coloured();
        if t.wanted.is_empty() {
            t.wanted = self.facts.palette.iter().map(|(n, _)| *n).collect();
        }
        let wanted = t.wanted.iter().copied();
        t.to_terminal.extend(mirror::ask_colours(cursor, wanted));
    }

    /// Takes the colours answered for the terminal's. One not answered is
    /// not known any more: the old theme's would be wrong.
    fn settle(&mut self) {
        let t = &mut self.theme;
        self.facts.colours = t.colours;
        self.facts.palette.clone_from(&t.palette);
        if !self.ledger.coloured() {
            self.ledger.cursor_was(t.colours[2]);
        }
    }

    fn tell(&mut self) {
        let t = &mut self.theme;
        if std::mem::take(&mut t.owed)
            && self.ledger.is_set(2031)
            && let Some(n) = t.is
        {
            t.to_agent.extend(format!("\x1b[?997;{n}n").into_bytes());
        }
    }

    /// Dark (1) or light (2), as the last report or the background says.
    fn scheme(&self) -> Option<u8> {
        self.theme.is.or_else(|| {
            let (r, g, b) = self.facts.colours[1]?;
            // Relative luminance, as `detect::Replies::light_background`.
            let l = 2126 * u32::from(r) + 7152 * u32::from(g) + 722 * u32::from(b);
            Some(if l > 1_400_000 { 2 } else { 1 })
        })
    }

    /// Ends a character cut by a sequence: it never gets its rest, and the
    /// terminal shows U+FFFD in its place at once. A NUL, which draws
    /// nothing, ends it in the memory terminal as in the terminal, rather
    /// than leave its start to join the text after the sequence.
    fn end_cut(&mut self, host: &mut dyn Host) {
        if self.nowrap {
            if !self.tail.is_empty() {
                self.pen.last = Some(char::REPLACEMENT_CHARACTER);
                self.unwrapped(b"\0", host);
            }
        } else if !self.pen.partial.is_empty() {
            self.pen.last = Some(char::REPLACEMENT_CHARACTER);
            host.draw(b"\0");
        }
        self.pen.partial.clear();
        self.tail.clear();
    }

    /// Draws text with autowrap off: a character past the last column is
    /// written over it, where the memory terminal alone would start a row.
    fn unwrapped(&mut self, text: &[u8], host: &mut dyn Host) {
        let mut bytes = std::mem::take(&mut self.tail);
        bytes.extend_from_slice(text);
        let mut out = String::new();
        let mut col = None;
        // A rule is one character many times.
        let mut measured = (' ', 1);
        let mut chunks = bytes.utf8_chunks().peekable();
        while let Some(chunk) = chunks.next() {
            // Only the end of the text can be the start of a character
            // whose rest is to come.
            let cut = chunks.peek().is_none()
                && std::str::from_utf8(chunk.invalid()).is_err_and(|e| e.error_len().is_none());
            let bad = if cut {
                self.tail = chunk.invalid().to_vec();
                None
            } else if chunk.invalid().is_empty() {
                None
            } else {
                Some(char::REPLACEMENT_CHARACTER)
            };
            for c in chunk.valid().chars().chain(bad) {
                if c.is_control() {
                    // Where it leaves the cursor is the memory terminal's to
                    // say.
                    out.push(c);
                    host.draw(std::mem::take(&mut out).as_bytes());
                    col = None;
                    continue;
                }
                let (cols, at) = col.unwrap_or_else(|| columns(host));
                if c != measured.0 {
                    measured = (c, cell_width(c));
                }
                let w = measured.1;
                if w > cols {
                    continue;
                }
                if at + w > cols {
                    // From a column of its own the row cannot wrap.
                    let _ = write!(out, "\x1b[{}G", cols - w + 1);
                    out.push(c);
                    col = Some((cols, cols));
                } else {
                    out.push(c);
                    col = Some((cols, at + w));
                }
            }
        }
        if !out.is_empty() {
            host.draw(out.as_bytes());
        }
    }

    fn decide(&mut self, item: Item<'_>, host: &mut dyn Host) -> Decision {
        match item {
            Item::Text(text) => Decision::draw(text),
            Item::Escape => Decision::default(),
            Item::Esc(inter, end) => self.esc(inter, end),
            Item::Csi(body, end) => self.csi(body, end, host),
            Item::String(kind, body, bel) => self.string(kind, body, bel),
            Item::Cut(what) => self.drop_one(what),
        }
    }

    /// Counts something dropped.
    pub fn drop_named(&mut self, name: &str) {
        let name = sanitize::line(name, 40);
        let room = self.dropped.len() < MAX_NAMES || self.dropped.contains_key(&name);
        let name = if room { name } else { OTHERS.to_string() };
        *self.dropped.entry(name).or_default() += 1;
    }

    fn drop_one(&mut self, name: &str) -> Decision {
        self.drop_named(name);
        Decision::default()
    }

    fn drop_csi(&mut self, body: &[u8], end: u8) -> Decision {
        let name = format!("CSI {}{}", String::from_utf8_lossy(body), char::from(end));
        self.drop_one(&name)
    }

    fn lose(&mut self, what: &'static str) {
        *self.lost.entry(what).or_default() += 1;
    }

    fn esc(&mut self, inter: Option<u8>, end: u8) -> Decision {
        match (inter, end) {
            (None, b'c') => {
                self.pen = Pen::default();
                self.nowrap = false;
                Decision {
                    draw: vec![0x1b, end],
                    ..Decision::mirror(self.ledger.undo())
                }
            }
            (None, b'7') => self.save(),
            (None, b'8') => self.restore(),
            (None, b'M') => Decision::draw([0x1b, end]),
            (None, b'D') => Decision::draw(*b"\n"),
            (None, b'E') => Decision::draw(*b"\r\n"),
            // Nothing is drawn by the keypad's mode.
            (None, b'=' | b'>') => Decision::mirror(self.ledger.keypad(end == b'=')),
            (Some(g @ (b'(' | b')')), _) => {
                self.pen.sets[usize::from(g == b')')] = end == b'0';
                if matches!(end, b'0' | b'B') {
                    return Decision::default();
                }
                self.drop_one(&format!("ESC {} {}", char::from(g), char::from(end)))
            }
            // The end of a string already over.
            (None, b'\\') => Decision::default(),
            (Some(i), _) => self.drop_one(&format!("ESC {} {}", char::from(i), char::from(end))),
            (None, _) => self.drop_one(&format!("ESC {}", char::from(end))),
        }
    }

    fn save(&mut self) -> Decision {
        self.pen.saved = (self.pen.sets, self.pen.shift);
        Decision::draw(*b"\x1b7")
    }

    fn restore(&mut self) -> Decision {
        (self.pen.sets, self.pen.shift) = self.pen.saved;
        Decision::draw(*b"\x1b8")
    }

    /// DECSTR, as the VT220 has it and xterm does: normal rendition, the
    /// cursor shown, origin mode off, the whole screen as the scroll region,
    /// ASCII in G0 and G1, autowrap on (xterm's default, where the VT220
    /// turns it off), and the saved cursor at home in normal rendition. The
    /// screen and the cursor's place stay. Of what is mirrored, xterm's
    /// DECSTR also resets cursor keys, the keypad, `modifyOtherKeys` and the
    /// cursor's shape and blink, so where the agent set them they go back on
    /// the terminal too.
    fn soft_reset(&mut self, host: &mut dyn Host) -> Decision {
        let (y, x) = host.now().cursor;
        self.pen.sets = [false; 2];
        self.pen.shift = false;
        self.pen.saved = ([false; 2], false);
        self.nowrap = false;
        // Setting the scroll region moves the cursor home, where the save is
        // made; then it goes back.
        Decision {
            draw: format!(
                "\x1b[m\x1b[?25h\x1b[?6l\x1b[r\x1b7\x1b[{};{}H",
                y + 1,
                x + 1
            )
            .into_bytes(),
            ..Decision::mirror(self.ledger.soft_reset())
        }
    }

    fn csi(&mut self, body: &[u8], end: u8, host: &mut dyn Host) -> Decision {
        let private = body
            .first()
            .copied()
            .filter(|b| (b'<'..=b'?').contains(b))
            .unwrap_or(0);
        let rest = &body[usize::from(private != 0)..];
        let (rest, inter) = match rest.last() {
            Some(b @ 0x20..=0x2f) => (&rest[..rest.len() - 1], *b),
            _ => (rest, 0),
        };
        let Some(p) = params(rest) else {
            return self.drop_csi(body, end);
        };
        let first = p.first().and_then(|s| s.first()).copied().unwrap_or(0);
        let second = p.get(1).and_then(|s| s.first()).copied();
        match (private, inter, end) {
            (0, 0, b'm') => self.sgr(&p),
            // A count past the screen's edge does what one at it does, and
            // the memory terminal takes a second for 65,535 of some.
            (0, 0, b'@' | b'P' | b'X' | b'L' | b'M' | b'S') => {
                Decision::draw(counted(&p, end, host.now().size))
            }
            (0, 0, b'H' | b'f') => {
                host.placed(first.max(1), second.unwrap_or(1).max(1));
                Decision::draw(built(0, &p, b'H'))
            }
            (0, 0, b'A'..=b'H' | b'J' | b'K' | b'd' | b'r') | (b'?', 0, b'J' | b'K') => {
                Decision::draw(built(private, &p, end))
            }
            // More parameters make it a mouse highlight.
            (0, 0, b'T') if p.len() <= 1 => Decision::draw(counted(&p, b'T', host.now().size)),
            (0, 0, b'`') => Decision::draw(built(0, &p, b'G')),
            (0, 0, b'a') => Decision::draw(built(0, &p, b'C')),
            (0, 0, b'e') => Decision::draw(built(0, &p, b'B')),
            (0, 0, b'b') => self.repeat(first, host),
            (0, b'!', b'p') if p.is_empty() => self.soft_reset(host),
            (0, 0, b's') if body.is_empty() => self.save(),
            (0, 0, b'u') if body.is_empty() => self.restore(),
            (0, 0, b'h' | b'l') if p.len() == 1 && matches!(first, 4 | 20) => {
                // Off is the memory terminal's only state.
                if end == b'l' {
                    return Decision::default();
                }
                self.drop_one(if first == 4 {
                    "insert mode"
                } else {
                    "newline mode"
                })
            }
            (b'?', 0, b'h' | b'l') => self.modes(&p, end, host),
            (b'?', b'$', b'p') => {
                let now = host.now();
                Decision::answer(self.mode_report(first, &now))
            }
            (0 | b'?', 0, b'n') if first == 6 => {
                let now = host.now();
                let (y, x) = now.cursor;
                // A cursor waiting to wrap stands past the last column.
                let x = x.min(now.size.1.saturating_sub(1));
                let mark = if private == 0 { "" } else { "?" };
                let (y, x) = (u32::from(y) + 1, u32::from(x) + 1);
                Decision::answer(format!("\x1b[{mark}{y};{x}R"))
            }
            (b'?', 0, b'n') if first == 996 => match self.scheme() {
                Some(n) => Decision::answer(format!("\x1b[?997;{n}n")),
                None => self.drop_csi(body, end),
            },
            (0, 0, b'n') if first == 5 => Decision::answer("\x1b[0n"),
            (0, 0, b'c') if first == 0 => {
                // Sixel is taken out whoever filled the facts in: no agent
                // draws its own pictures.
                let known = self.facts.da1.as_deref().filter(|p| numbers(p));
                let kept: Vec<&str> = known
                    .unwrap_or("62")
                    .split(';')
                    .filter(|n| *n != "4")
                    .collect();
                Decision::answer(format!("\x1b[?{}c", kept.join(";")))
            }
            (b'>', 0, b'c') if first == 0 => {
                match self.facts.da2.as_deref().filter(|p| numbers(p)) {
                    Some(p) => Decision::answer(format!("\x1b[>{p}c")),
                    None => self.drop_csi(body, end),
                }
            }
            (b'>', 0, b'q') if first == 0 => match &self.facts.version {
                Some(v) => Decision::answer(format!("\x1bP>|{}\x1b\\", sanitize::line(v, 60))),
                None => self.drop_csi(body, end),
            },
            (b'?' | b'>' | b'<' | b'=', 0, b'u') => self.keyboard(private, first, second, p.len()),
            (b'>', 0, b'm') if first == 4 && second.is_none_or(|n| n <= 3) => {
                Decision::mirror(self.ledger.other_keys(second.unwrap_or(0)))
            }
            (0, b' ', b'q') if first <= 6 => Decision::mirror(self.ledger.cursor_shape(first)),
            (0, 0, b't') => self.window(body, first, host),
            _ => self.drop_csi(body, end),
        }
    }

    /// `REP`, at most a row of it, and a few screens' worth a read.
    fn repeat(&mut self, n: u16, host: &mut dyn Host) -> Decision {
        let Some(c) = self.pen.last else {
            return Decision::default();
        };
        let (rows, cols) = host.now().size;
        let n = usize::from(n.max(1)).min(usize::from(cols.max(1)));
        if self.repeats + n > MAX_REPEATS * usize::from(rows) * usize::from(cols) {
            return self.drop_one("CSI b past a read's limit");
        }
        self.repeats += n;
        Decision {
            text: true,
            ..Decision::draw(c.to_string().repeat(n))
        }
    }

    /// SGR with what the memory terminal cannot hold taken out: a semicolon
    /// form of the underline colour would read as dim and a colour of its
    /// own.
    fn sgr(&mut self, p: &[Vec<u16>]) -> Decision {
        let mut out = Vec::new();
        let mut i = 0;
        while i < p.len() {
            let part = &p[i];
            i += 1;
            match part.as_slice() {
                [4, 0] => out.push("24".to_string()),
                [4, _, ..] => {
                    self.lose("underline style");
                    out.push("4".to_string());
                }
                [58] => {
                    self.lose("underline colour");
                    i += colour_len(p.get(i));
                }
                [58, ..] => self.lose("underline colour"),
                [9] => self.lose("strikethrough"),
                [5 | 6] => self.lose("blink"),
                [8] => self.lose("conceal"),
                [53] => self.lose("overline"),
                [21] => {
                    self.lose("double underline");
                    out.push("4".to_string());
                }
                [25 | 28 | 29 | 55 | 59] => {}
                [38 | 48, _, ..] => {
                    // `38:2::r:g:b` names a colour space the memory terminal
                    // has no room for.
                    let part: Vec<u16> = match part.as_slice() {
                        [k, 2, _, rgb @ ..] if rgb.len() >= 3 => {
                            vec![*k, 2, rgb[0], rgb[1], rgb[2]]
                        }
                        p => p.to_vec(),
                    };
                    out.push(join(&part, ":"));
                }
                [k @ (38 | 48)] => {
                    let n = colour_len(p.get(i));
                    if n == 0 || i + n > p.len() {
                        // Cut short: what is left is the colour's, not
                        // attributes of its own.
                        break;
                    }
                    let colour: Vec<u16> = p[i..i + n]
                        .iter()
                        .map(|s| s.first().copied().unwrap_or(0))
                        .collect();
                    i += n;
                    out.push(format!("{k};{}", join(&colour, ";")));
                }
                part => out.push(join(part, ":")),
            }
        }
        if out.is_empty() && !p.is_empty() {
            return Decision::default();
        }
        Decision::draw(format!("\x1b[{}m", out.join(";")))
    }

    fn modes(&mut self, p: &[Vec<u16>], end: u8, host: &mut dyn Host) -> Decision {
        let on = end == b'h';
        let set = char::from(end);
        let mut d = Decision::default();
        for n in p.iter().filter_map(|s| s.first()).copied() {
            match n {
                2026 => d.update = Some(on),
                6 | 25 | 47 | 1049 => d.draw.extend(format!("\x1b[?{n}{set}").bytes()),
                1047 => {
                    // What came before it in the sequence is drawn first, so
                    // the screen it leaves is the one it reads.
                    if !d.draw.is_empty() {
                        host.draw(&std::mem::take(&mut d.draw));
                    }
                    d.draw = switched(on, host.now());
                }
                1048 => {
                    let saved = if on { self.save() } else { self.restore() };
                    d.draw.extend(saved.draw);
                }
                n if self.ledger.mirrors(n) => {
                    d.terminal.extend(self.ledger.mode(n, on));
                    d.held = true;
                }
                7 => self.nowrap = !on,
                // Off is its only state.
                1015 if !on => {}
                n => self.drop_named(&format!("CSI ? {n} {set}")),
            }
        }
        d
    }

    /// DECRPM: 1 set, 2 reset, 0 not known.
    fn mode_report(&self, n: u16, now: &Now) -> String {
        let is = match n {
            2026 => Some(self.update),
            25 => Some(now.cursor_shown),
            7 => Some(!self.nowrap),
            47 | 1047 | 1049 => Some(now.alternate),
            // Whether the terminal has it is known once it has reported.
            2031 if self.theme.is.is_none() => None,
            n if self.ledger.mirrors(n) => Some(self.ledger.is_set(n)),
            _ => None,
        };
        let v = match is {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        };
        format!("\x1b[?{n};{v}$y")
    }

    fn keyboard(&mut self, kind: u8, first: u16, second: Option<u16>, len: usize) -> Decision {
        if !self.facts.keyboard {
            return self.drop_one(&format!("CSI {} u, not spoken here", char::from(kind)));
        }
        match kind {
            b'?' if len == 0 => Decision::answer(format!("\x1b[?{}u", self.ledger.flags())),
            b'>' => match self.ledger.push_flags(first) {
                Some(bytes) => Decision::mirror(bytes),
                None => self.drop_one("CSI > u past the stack's depth"),
            },
            b'<' => Decision::mirror(self.ledger.pop_flags(first)),
            b'=' => Decision::mirror(self.ledger.set_flags(first, second.unwrap_or(1))),
            _ => self.drop_one("CSI ? u with parameters"),
        }
    }

    fn window(&mut self, body: &[u8], first: u16, host: &mut dyn Host) -> Decision {
        let px = self.facts.cell_px;
        match (first, px) {
            (14, Some((w, h))) => {
                let (rows, cols) = host.now().size;
                Decision::answer(format!(
                    "\x1b[4;{};{}t",
                    u32::from(h) * u32::from(rows),
                    u32::from(w) * u32::from(cols)
                ))
            }
            (16, Some((w, h))) => Decision::answer(format!("\x1b[6;{h};{w}t")),
            (18, _) => {
                let (rows, cols) = host.now().size;
                Decision::answer(format!("\x1b[8;{rows};{cols}t"))
            }
            (22, _) => match self.ledger.push_title() {
                Some(bytes) => Decision::mirror(bytes),
                None => self.drop_csi(body, b't'),
            },
            (23, _) => match self.ledger.pop_title() {
                Some(bytes) => Decision::mirror(bytes),
                None => self.drop_csi(body, b't'),
            },
            _ => self.drop_csi(body, b't'),
        }
    }

    fn string(&mut self, kind: Str, body: &[u8], bel: bool) -> Decision {
        match kind {
            Str::Osc => self.osc(body, bel),
            Str::Dcs if body.starts_with(b"+q") => Decision::answer("\x1bP0+r\x1b\\"),
            Str::Dcs if body.starts_with(b"$q") => Decision::answer("\x1bP0$r\x1b\\"),
            Str::Dcs => {
                // Named by its introducer: the numbers, then one letter.
                let end = body.iter().position(u8::is_ascii_alphabetic);
                let intro = &body[..end.map_or(0, |n| n + 1).min(12)];
                let what = if intro.ends_with(b"q") {
                    " (sixel)"
                } else {
                    ""
                };
                let at = intro.last().map_or(' ', |b| char::from(*b));
                self.drop_one(&format!("DCS {at}{what}"))
            }
            Str::Apc if body.starts_with(b"G") => self.drop_one("APC G (kitty graphics)"),
            Str::Apc => self.drop_one("APC"),
            Str::Pm => self.drop_one("PM"),
            Str::Sos => self.drop_one("SOS"),
        }
    }

    fn osc(&mut self, body: &[u8], bel: bool) -> Decision {
        let text = String::from_utf8_lossy(body);
        let (code, rest) = text.split_once(';').unwrap_or((&text, ""));
        let st = if bel { "\x07" } else { "\x1b\\" };
        let sent = match code {
            "0" | "1" | "2" => {
                let which = code.bytes().next().unwrap_or(b'0') - b'0';
                Some(mirror::title(which, rest))
            }
            "9" => mirror::note(rest),
            "99" => {
                let (meta, payload) = rest.split_once(';').unwrap_or((rest, ""));
                let version = self.facts.version.as_deref().unwrap_or_default();
                if let Some(answer) = mirror::note_answer(meta, version) {
                    return Decision {
                        answer,
                        ..Decision::default()
                    };
                }
                mirror::note_kitty(meta, payload)
            }
            "777" => rest.strip_prefix("notify;").map(|rest| {
                let (title, body) = rest.split_once(';').unwrap_or((rest, ""));
                mirror::note_titled(title, body)
            }),
            "52" => return self.clipboard(rest),
            "4" => return self.palette(rest, st),
            "10" | "11" | "12" if rest.split(';').all(|p| p == "?") => {
                return self.colours(code, rest, st);
            }
            // What an agent that means 112 may say to kitty.
            "12" if rest == "default" => {
                return Decision::mirror(self.ledger.reset_cursor_colour());
            }
            "12" => match colour(rest) {
                Some(rgb) => return Decision::mirror(self.ledger.cursor_colour(rgb)),
                None => None,
            },
            "22" => match self.ledger.pointer(rest) {
                Some(bytes) => return Decision::mirror(bytes),
                None => None,
            },
            "66" => match sized(rest) {
                Some(text) => {
                    return Decision {
                        draw: text.into_bytes(),
                        text: true,
                        ..Decision::default()
                    };
                }
                None => None,
            },
            "7501" => {
                let version = self.facts.version.as_deref().unwrap_or_default();
                if let Some(answer) = mirror::state_answer(rest, version) {
                    return Decision {
                        answer,
                        ..Decision::default()
                    };
                }
                match self.ledger.state(rest) {
                    Some(bytes) => return Decision::mirror(bytes),
                    None => None,
                }
            }
            "112" => return Decision::mirror(self.ledger.reset_cursor_colour()),
            "8" => {
                if rest.split_once(';').is_some_and(|(_, url)| !url.is_empty()) {
                    self.lose("hyperlink");
                }
                return Decision::default();
            }
            _ => None,
        };
        if let Some(bytes) = sent {
            return Decision::forward(bytes);
        }
        let digits: String = code.chars().filter(char::is_ascii_digit).take(5).collect();
        let what = if rest.ends_with('?') { "query" } else { "set" };
        self.drop_one(&format!("OSC {digits} {what}"))
    }

    fn clipboard(&mut self, rest: &str) -> Decision {
        let Some((which, data)) = rest.split_once(';') else {
            return self.drop_one("OSC 52");
        };
        if data == "?" {
            return self.drop_one("OSC 52 read");
        }
        let ours = which.is_empty() || which.contains(['c', 's']);
        let text = if ours {
            mirror::decode(data.as_bytes())
        } else {
            None
        };
        match text.and_then(|t| mirror::clipboard(&t)) {
            Some(bytes) => Decision::forward(bytes),
            None => self.drop_one("OSC 52 write refused"),
        }
    }

    /// `OSC 4`: colours asked for are answered, colours set are not set.
    fn palette(&mut self, rest: &str, st: &str) -> Decision {
        let mut out = String::new();
        let mut parts = rest.split(';').take(2 * MAX_NAMES);
        let mut missed = None;
        while let (Some(n), Some(what)) = (parts.next(), parts.next()) {
            if what != "?" {
                missed = Some("OSC 4 set");
                continue;
            }
            let known = n.parse::<u8>().ok().and_then(|n| {
                let found = self.facts.palette.iter().find(|(at, _)| *at == n);
                found.map(|(_, rgb)| (n, *rgb))
            });
            match known {
                Some((n, rgb)) => {
                    let _ = write!(out, "\x1b]4;{n};{}{st}", spec(rgb));
                }
                None => missed = missed.or(Some("OSC 4 query, colour not known")),
            }
        }
        if out.is_empty() {
            return self.drop_one(missed.unwrap_or("OSC 4"));
        }
        if let Some(what) = missed {
            self.drop_named(what);
        }
        Decision::answer(out)
    }

    /// `OSC 10` to `12` asked for; each further `?` asks for the next.
    fn colours(&mut self, code: &str, rest: &str, st: &str) -> Decision {
        let first = match code {
            "10" => 0,
            "11" => 1,
            _ => 2,
        };
        let mut out = String::new();
        for (at, _) in (first..3).zip(rest.split(';')) {
            let known = match at {
                2 => self.ledger.colour(),
                at => self.facts.colours[at],
            };
            match known {
                Some(rgb) => {
                    let _ = write!(out, "\x1b]{};{}{st}", at + 10, spec(rgb));
                }
                None => self.drop_named(&format!("OSC {} query, colour not known", at + 10)),
            }
        }
        Decision::answer(out)
    }
}

/// The screen's columns and the column the next character goes to. The last
/// one counts as full: the cursor may be waiting to wrap there, which the
/// host does not say, and a move to it is right either way.
fn columns(host: &mut dyn Host) -> (usize, usize) {
    let now = host.now();
    let cols = usize::from(now.size.1.max(1));
    let at = usize::from(now.cursor.1);
    (cols, if at + 1 >= cols { cols } else { at })
}

/// `CSI ? 1047 h` or `l` for the memory terminal, from the screen as it
/// stands. As xterm has it, the cursor stays where it is across the switch,
/// and the alternate screen is cleared on the way out. The memory terminal
/// keeps a cursor for each screen, so the one switched to is put where the
/// other stood. A switch to the screen already shown is nothing.
fn switched(on: bool, now: Now) -> Vec<u8> {
    if on == now.alternate {
        return Vec::new();
    }
    let (y, x) = now.cursor;
    let clear = if on { "" } else { "\x1b[2J" };
    let set = if on { 'h' } else { 'l' };
    // A known limit. In xterm both screens share one origin mode and one
    // scroll region, and the cursor keeps its place on the screen across
    // 1047. The memory terminal keeps them per screen and reads this move
    // under those of the screen switched to, so the cursor can land elsewhere
    // than in xterm whenever that screen's origin mode or scroll region is
    // not xterm's one setting, on 1047 h and l alike. The table's tests pin
    // where it lands. Neither `Now` nor the router knows a screen's origin
    // mode or scroll region, and no harness is known to use 1047 with origin
    // mode, so it is left so.
    format!("{clear}\x1b[?47{set}\x1b[{};{}H", y + 1, x + 1).into_bytes()
}

/// The cells `c` takes on the memory terminal, asked of a small one of its
/// kind, so the two always agree.
fn cell_width(c: char) -> usize {
    if c.is_ascii() {
        return 1;
    }
    let mut probe = vt100::Parser::new(1, 8, 0);
    probe.process(b"x");
    probe.process(c.encode_utf8(&mut [0; 4]).as_bytes());
    usize::from(probe.screen().cursor_position().1.saturating_sub(1))
}

/// A drawing sequence written again from its numbers.
fn built(private: u8, p: &[Vec<u16>], end: u8) -> Vec<u8> {
    let first: Vec<u16> = p.iter().map(|s| s.first().copied().unwrap_or(0)).collect();
    let mut out = b"\x1b[".to_vec();
    if private != 0 {
        out.push(private);
    }
    out.extend(join(&first, ";").into_bytes());
    out.push(end);
    out
}

/// [`built`] for a count of cells or rows, cut at the screen's.
fn counted(p: &[Vec<u16>], end: u8, (rows, cols): (u16, u16)) -> Vec<u8> {
    let most = match end {
        b'@' | b'P' | b'X' => cols,
        _ => rows,
    };
    let cut = p
        .iter()
        .map(|s| vec![s.first().copied().unwrap_or(0).min(most)])
        .collect::<Vec<_>>();
    built(0, &cut, end)
}

/// How many parameters a `38;…` or `58;…` colour takes.
fn colour_len(kind: Option<&Vec<u16>>) -> usize {
    match kind.and_then(|s| s.first()) {
        Some(2) => 4,
        Some(5) => 2,
        _ => 0,
    }
}

fn join(n: &[u16], by: &str) -> String {
    n.iter().map(u16::to_string).collect::<Vec<_>>().join(by)
}

/// Whether an answer kept from the terminal is digits and `;` alone, as the
/// parsing of it promised.
fn numbers(p: &str) -> bool {
    !p.is_empty() && p.len() <= 64 && p.bytes().all(|b| b.is_ascii_digit() || b == b';')
}

fn spec((r, g, b): (u8, u8, u8)) -> String {
    format!("rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}")
}

/// An X11 colour by its numbers: `#` with 1 to 4 digits a channel, or
/// `rgb:r/g/b`. A name is not read.
fn colour(text: &str) -> Option<(u8, u8, u8)> {
    let channel = |s: &str| {
        let ok = (1..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit());
        let v = u32::from_str_radix(s, 16).ok().filter(|_| ok)?;
        let max = 16u32.pow(u32::try_from(s.len()).ok()?) - 1;
        u8::try_from(v * 255 / max).ok()
    };
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.is_ascii() || hex.is_empty() || hex.len() % 3 != 0 {
            return None;
        }
        let n = hex.len() / 3;
        return Some((
            channel(&hex[..n])?,
            channel(&hex[n..2 * n])?,
            channel(&hex[2 * n..])?,
        ));
    }
    let mut parts = text.strip_prefix("rgb:")?.split('/');
    let rgb = (
        channel(parts.next()?)?,
        channel(parts.next()?)?,
        channel(parts.next()?)?,
    );
    parts.next().is_none().then_some(rgb)
}

/// The text of a sized text (`OSC 66`), as plain text: the memory terminal
/// has cells of one size, and what a person is to read is never dropped. A
/// text that says it is wider than its characters is followed by as many
/// blanks. `None` for one with nothing to read: an agent sends a blank to see
/// whether the cursor moves, and it must not, or every glyph comes this way.
fn sized(rest: &str) -> Option<String> {
    let (meta, payload) = rest.split_once(';')?;
    let mut text: String = payload
        .chars()
        .filter(|c| super::types::printable(*c))
        .collect();
    if text.trim().is_empty() {
        return None;
    }
    let width = meta
        .split(':')
        .filter_map(|p| p.strip_prefix("w="))
        .find_map(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    // The protocol's widest is 7. Only ASCII's own width is sure here.
    if text.is_ascii() {
        let blanks = width.min(7).saturating_sub(text.len());
        text.extend(std::iter::repeat_n(' ', blanks));
    }
    Some(text)
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
