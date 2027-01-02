//! Which terminal Tiles is drawing in, and the image route it takes there
//! (ADR-004).
//!
//! Detection is explicit: an override (`TILES_TERMINAL`, `TILES_ROUTE`, or the
//! `--terminal` and `--route` flags that set them) wins; otherwise the
//! environment names the terminal and any multiplexer; replies to the kitty
//! graphics query, XTVERSION and device attributes fill in what the
//! environment leaves unknown. Every result carries the reason it was chosen,
//! so `tiles doctor` can show it.

use std::fmt;

/// A terminal Tiles knows the rules for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// kitty.
    Kitty,
    /// Ghostty.
    Ghostty,
    /// iTerm2.
    Iterm2,
    /// Warp.
    Warp,
    /// `WezTerm`.
    Wezterm,
    /// The VS Code terminal.
    Vscode,
    /// Rex, from Superlogical.
    Rex,
    /// macOS Terminal.app.
    AppleTerminal,
    /// Alacritty.
    Alacritty,
    /// foot.
    Foot,
    /// Windows Terminal.
    WindowsTerminal,
    /// A VTE terminal such as GNOME Terminal.
    Vte,
    /// xterm.
    Xterm,
    /// Not identified.
    Unknown,
}

impl Terminal {
    /// Every terminal, for overrides and docs.
    pub const ALL: [Terminal; 14] = [
        Terminal::Kitty,
        Terminal::Ghostty,
        Terminal::Iterm2,
        Terminal::Warp,
        Terminal::Wezterm,
        Terminal::Vscode,
        Terminal::Rex,
        Terminal::AppleTerminal,
        Terminal::Alacritty,
        Terminal::Foot,
        Terminal::WindowsTerminal,
        Terminal::Vte,
        Terminal::Xterm,
        Terminal::Unknown,
    ];

    /// The name overrides use.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Terminal::Kitty => "kitty",
            Terminal::Ghostty => "ghostty",
            Terminal::Iterm2 => "iterm2",
            Terminal::Warp => "warp",
            Terminal::Wezterm => "wezterm",
            Terminal::Vscode => "vscode",
            Terminal::Rex => "rex",
            Terminal::AppleTerminal => "apple-terminal",
            Terminal::Alacritty => "alacritty",
            Terminal::Foot => "foot",
            Terminal::WindowsTerminal => "windows-terminal",
            Terminal::Vte => "vte",
            Terminal::Xterm => "xterm",
            Terminal::Unknown => "unknown",
        }
    }

    /// The terminal an override names.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Terminal> {
        Terminal::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The route this terminal takes on its own, outside any multiplexer.
    #[must_use]
    pub fn native_route(self) -> Route {
        match self {
            Terminal::Kitty | Terminal::Ghostty | Terminal::Iterm2 => Route::KittyPlaceholders,
            Terminal::Warp | Terminal::Wezterm | Terminal::Vscode | Terminal::Rex => {
                Route::KittyPrecut
            }
            Terminal::Foot | Terminal::WindowsTerminal => Route::Sixel,
            Terminal::AppleTerminal
            | Terminal::Alacritty
            | Terminal::Vte
            | Terminal::Xterm
            | Terminal::Unknown => Route::Text,
        }
    }
}

/// A multiplexer between Tiles and the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Multiplexer {
    /// herdr: passes kitty graphics through, crop rectangles included, but
    /// ignores the row mark on placeholder cells (ADR-004).
    Herdr,
    /// tmux: passes no graphics without `allow-passthrough`, so Tiles sends none.
    Tmux,
    /// GNU screen: passes no graphics.
    Screen,
}

impl Multiplexer {
    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Multiplexer::Herdr => "herdr",
            Multiplexer::Tmux => "tmux",
            Multiplexer::Screen => "screen",
        }
    }
}

/// How a card reaches the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Kitty graphics drawn through Unicode placeholder cells, which scroll
    /// with the text and survive redraws.
    KittyPlaceholders,
    /// Kitty graphics placed at the cursor; a partly visible card is sent as a
    /// new image of its visible rows and a moved card is deleted and placed
    /// again under a new id.
    KittyPrecut,
    /// One sixel picture, redrawn when it scrolls back into view.
    Sixel,
    /// No inline image: a text summary and the saved PNG's path.
    Text,
}

impl Route {
    /// Every route.
    pub const ALL: [Route; 4] = [
        Route::KittyPlaceholders,
        Route::KittyPrecut,
        Route::Sixel,
        Route::Text,
    ];

    /// The name overrides use.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Route::KittyPlaceholders => "kitty-placeholders",
            Route::KittyPrecut => "kitty-precut",
            Route::Sixel => "sixel",
            Route::Text => "text",
        }
    }

    /// The route an override names.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Route> {
        Route::ALL.into_iter().find(|r| r.name() == name)
    }

    /// Whether the route draws pixels.
    #[must_use]
    pub fn draws_images(self) -> bool {
        self != Route::Text
    }
}

/// What a terminal said back to the queries in [`QUERIES`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replies {
    /// The kitty graphics query was answered `OK`.
    pub kitty_graphics: bool,
    /// The XTVERSION name, such as `kitty(0.39.1)`, cleaned to plain text.
    pub xtversion: Option<String>,
    /// Primary device attributes list 4 (sixel).
    pub sixel: bool,
    /// The cell size in pixels (width, height), from `CSI 16 t`.
    pub cell_px: Option<(u16, u16)>,
    /// The background colour, from `OSC 11`.
    pub background: Option<(u8, u8, u8)>,
    /// kitty's dots per inch, from XTGETTCAP `kitty-query-dpi_x`.
    pub dpi: Option<u16>,
    /// kitty's `kitty-query-os_name` answer (`macos`, `linux`): on macOS its
    /// dots per inch count 72 to 1x, elsewhere 96.
    pub os_name: Option<String>,
    /// kitty's font size in tenths of a point, from `kitty-query-font_size`.
    pub font_tenths: Option<u16>,
    /// Device pixels a point, in tenths, from the third field of the
    /// `OSC 1337 ; ReportCellSize` answer (`iTerm2`'s question, which `WezTerm`
    /// and Konsole answer too).
    pub px_per_point_tenths: Option<u16>,
    /// The device attributes reply arrived, so every earlier reply has too.
    pub complete: bool,
}

/// The questions of [`QUERIES`] after the kitty graphics question, with the
/// XTGETTCAP ones (kitty's `dpi_x`, `os_name`, `font_size`, as DCS strings)
/// or, given `no_xtgettcap`, without them.
macro_rules! after_graphics {
    () => {
        concat!(
            "\x1b[>0q\x1b[16t\x1b]11;?\x1b\\",
            // kitty-query-dpi_x, kitty-query-os_name, kitty-query-font_size.
            "\x1bP+q6b697474792d71756572792d6470695f78\x1b\\",
            "\x1bP+q6b697474792d71756572792d6f735f6e616d65\x1b\\",
            "\x1bP+q6b697474792d71756572792d666f6e745f73697a65\x1b\\",
            "\x1b]1337;ReportCellSize\x1b\\\x1b[c"
        )
    };
    (no_xtgettcap) => {
        concat!(
            "\x1b[>0q\x1b[16t\x1b]11;?\x1b\\",
            "\x1b]1337;ReportCellSize\x1b\\\x1b[c"
        )
    };
}

/// The queries Tiles sends, kitty graphics and XTVERSION first and primary
/// device attributes last: every terminal answers DA1, and answers in order,
/// so its reply marks the end. kitty's `dpi_x`, `os_name` and `font_size`
/// (XTGETTCAP) and `ReportCellSize` (OSC 1337) prove the display's scale
/// ([`scale`]); a terminal that knows neither answers `0+r` or nothing.
/// [`questions`] says which of them a terminal is sent.
pub const QUERIES: &str = concat!(
    "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\",
    after_graphics!()
);

/// The start of the `ReportCellSize` answer.
const CELL_REPORT: &str = "\x1b]1337;ReportCellSize=";

/// A number written as text (`96`, `11.5`) in tenths, when it is one above
/// zero and fits.
fn tenths(text: &str) -> Option<u16> {
    let v = text.trim().parse::<f32>().ok()?;
    let t = (v * 10.0).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Range checked first.
    let t = (t >= 1.0 && t <= f32::from(u16::MAX)).then_some(t as u16);
    t
}

/// The answers to XTGETTCAP questions in `text`, name and value, both read
/// from hex; a name with no value (`0+r`) is left out.
fn capabilities(text: &str) -> Vec<(String, String)> {
    let unhex = |h: &str| -> Option<String> {
        let b = h.as_bytes();
        if !b.len().is_multiple_of(2) || b.len() > 64 {
            return None;
        }
        let bytes = b
            .chunks(2)
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
            .collect::<Option<Vec<u8>>>()?;
        bytes
            .iter()
            .all(u8::is_ascii_graphic)
            .then(|| String::from_utf8_lossy(&bytes).to_ascii_lowercase())
    };
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("\x1bP1+r") {
        rest = &rest[at + 5..];
        let end = rest.find('\x1b').unwrap_or(rest.len());
        for pair in rest[..end].split(';') {
            if let Some((name, value)) = pair.split_once('=')
                && let (Some(name), Some(value)) = (unhex(name), unhex(value))
            {
                out.push((name, value));
            }
        }
        rest = &rest[end..];
    }
    out
}

/// [`QUERIES`] without the kitty graphics question.
const QUERIES_NO_GRAPHICS: &str = after_graphics!();

/// [`QUERIES_NO_GRAPHICS`] without the XTGETTCAP questions: no string but
/// OSC is left.
const QUERIES_NO_DCS: &str = after_graphics!(no_xtgettcap);

/// A terminal that is not sent the kitty graphics question.
#[derive(Debug, PartialEq, Eq)]
pub struct Plain {
    /// What it is.
    pub name: &'static str,
    /// What it is asked instead.
    pub asked: &'static str,
}

/// The terminals that are not sent the kitty graphics question. Each draws
/// text whatever it would answer ([`detect`] reads that answer only where
/// nothing names the terminal and no multiplexer drops graphics), so the
/// question can only show. The one exception is a stale `TMUX` (a terminal
/// opened from a tmux shell): the terminal's own XTVERSION answer refutes it
/// ([`STRAY_TMUX`]) and the terminal takes its own route, which needs no
/// answer to that question. [`plain`] says which one this is; a terminal not
/// here is sent all of [`QUERIES`].
mod plain_terminals {
    use super::{Plain, QUERIES_NO_DCS, QUERIES_NO_GRAPHICS};

    /// tmux, which takes the question as the pane's title and shows it in
    /// the status line. It answers none of the XTGETTCAP questions (tmux
    /// 3.4 sends nothing back), and GNU screen started from its shell keeps
    /// TMUX and is named tmux too, so it is asked no DCS string, which
    /// screen would print.
    pub const TMUX: Plain = Plain {
        name: "tmux",
        asked: QUERIES_NO_DCS,
    };
    /// GNU screen, which passes no graphics, writes a DCS string's body to
    /// the terminal it runs in as text, and answers DA1 alone.
    pub const SCREEN: Plain = Plain {
        name: "GNU screen",
        asked: QUERIES_NO_DCS,
    };
    /// Terminal.app, which prints the question, and a DCS string's body
    /// too: it answers no XTGETTCAP (it does answer OSC 11 before DA1).
    pub const APPLE: Plain = Plain {
        name: "Terminal.app",
        asked: QUERIES_NO_DCS,
    };
    /// Alacritty, which draws no pictures.
    pub const ALACRITTY: Plain = Plain {
        name: "Alacritty",
        asked: QUERIES_NO_GRAPHICS,
    };
    /// A VTE terminal such as GNOME Terminal, where Tiles draws text
    /// whatever it answers.
    pub const VTE: Plain = Plain {
        name: "a VTE terminal",
        asked: QUERIES_NO_GRAPHICS,
    };
    /// The Linux console, which draws no pictures and answers DA1 alone.
    pub const LINUX: Plain = Plain {
        name: "the Linux console",
        asked: QUERIES_NO_GRAPHICS,
    };
}

/// Which terminal of the list above this is, as [`detect`] names it from
/// the environment before anything is written.
#[must_use]
pub fn plain(env: &dyn Fn(&str) -> Option<String>) -> Option<&'static Plain> {
    use plain_terminals::{ALACRITTY, APPLE, LINUX, SCREEN, TMUX, VTE};
    let d = detect(env, None).ok()?;
    let linux = || {
        env(ENV_TERMINAL).is_none_or(|v| v.is_empty())
            && env("TERM").is_some_and(|t| t.eq_ignore_ascii_case("linux"))
    };
    match (d.multiplexer, d.terminal) {
        (Some(Multiplexer::Tmux), _) => Some(&TMUX),
        (Some(Multiplexer::Screen), _) => Some(&SCREEN),
        (_, Terminal::AppleTerminal) => Some(&APPLE),
        (_, Terminal::Alacritty) => Some(&ALACRITTY),
        (_, Terminal::Vte) => Some(&VTE),
        (_, Terminal::Unknown) if linux() => Some(&LINUX),
        _ => None,
    }
}

/// The questions to send this terminal: all of [`QUERIES`] unless it is
/// [`plain`].
#[must_use]
pub fn questions(env: &dyn Fn(&str) -> Option<String>) -> &'static str {
    plain(env).map_or(QUERIES, |p| p.asked)
}

impl Replies {
    /// Whether the background reads as light (relative luminance over 140 of
    /// 255, the prototype's threshold).
    #[must_use]
    pub fn light_background(&self) -> Option<bool> {
        self.background.map(|(r, g, b)| {
            0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b) > 140.0
        })
    }

    /// Reads the replies out of whatever the terminal sent back. Unrelated
    /// bytes (keys the user pressed) are skipped.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Replies {
        let text = String::from_utf8_lossy(bytes);
        let mut out = Replies::default();
        if let Some(at) = text.find("\x1b_Gi=31;") {
            out.kitty_graphics = text[at + 8..].starts_with("OK");
        }
        if let Some(at) = text.find("\x1bP>|") {
            let rest = &text[at + 4..];
            if let Some(end) = rest.find("\x1b\\") {
                let name = crate::sanitize::line(&rest[..end], 60);
                out.xtversion = (!name.is_empty()).then_some(name);
            }
        }
        if let Some(at) = text.find("\x1b[6;") {
            let rest = &text[at + 4..];
            if let Some(end) = rest.find('t') {
                let mut parts = rest[..end].split(';').map(|p| p.parse::<u16>().ok());
                if let (Some(Some(h)), Some(Some(w)), None) =
                    (parts.next(), parts.next(), parts.next())
                    && w > 0
                    && h > 0
                {
                    out.cell_px = Some((w, h));
                }
            }
        }
        for (name, value) in capabilities(&text) {
            match name.as_str() {
                "kitty-query-dpi_x" => {
                    out.dpi = tenths(&value)
                        .map(|t| t.saturating_add(5) / 10)
                        .filter(|d| *d >= 24);
                }
                "kitty-query-os_name" => out.os_name = Some(value),
                "kitty-query-font_size" => out.font_tenths = tenths(&value),
                _ => {}
            }
        }
        if let Some(at) = text.find(CELL_REPORT) {
            let rest = &text[at + CELL_REPORT.len()..];
            let end = rest.find(['\x1b', '\x07']).unwrap_or(rest.len());
            let parts: Vec<Option<u16>> = rest[..end].split(';').map(tenths).collect();
            if let [Some(_), Some(_), Some(scale)] = parts[..] {
                out.px_per_point_tenths = Some(scale);
            }
        }
        if let Some(at) = text.find("\x1b]11;rgb:") {
            let channel = |s: &str| u8::from_str_radix(s.get(..2)?, 16).ok();
            let rest = text.get(at + 9..).unwrap_or_default();
            let mut parts = rest.split('/');
            if let (Some(r), Some(g), Some(b)) = (parts.next(), parts.next(), parts.next())
                && let (Some(r), Some(g), Some(b)) = (channel(r), channel(g), channel(b))
            {
                out.background = Some((r, g, b));
            }
        }
        if let Some(at) = text.find("\x1b[?") {
            let rest = &text[at + 3..];
            if let Some(end) = rest.find('c') {
                let params = &rest[..end];
                if params.bytes().all(|b| b.is_ascii_digit() || b == b';') {
                    out.complete = true;
                    out.sixel = params.split(';').any(|p| p == "4");
                }
            }
        }
        out
    }
}

/// One of the terminal's answers to Tiles' questions, at the start of what
/// was read ([`answer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// An answer this many bytes long: Tiles', and no key.
    Own(usize),
    /// A status or light-or-dark report this many bytes long: the router's
    /// where it waits for one, else the agent's, as a key is.
    Status(usize),
    /// What was read ends inside what may be an answer to one of
    /// [`QUERIES`], as it starts as one does.
    Cut,
}

/// The answer `bytes` starts with, if one does: the one definition of the
/// terminal's answers that the waits ([`typed`]), the live router and the
/// wrapper's keys (`tiles-cli`'s `wrap::answers`) go by. Answers are
/// `CSI ? … u`, `c` or `y`, `CSI > … c`, `CSI 6 ; … t`, and an OSC, DCS or
/// APC string ([`string_len`]); `CSI 0 n` and `CSI ? 997 ; … n` are status
/// reports. A key's sequence (an arrow's `ESC [ A`, Alt and a letter) never
/// is one. Where `bytes` end inside what starts as an answer to [`QUERIES`],
/// it is cut ([`Answer::Cut`]).
#[must_use]
pub fn answer(bytes: &[u8]) -> Option<Answer> {
    match bytes {
        [0x1b] => Some(Answer::Cut),
        [0x1b, b'[', rest @ ..] => {
            let Some(end) = rest.iter().position(|b| !matches!(b, 0x20..=0x3f)) else {
                return asked_start(bytes).then_some(Answer::Cut);
            };
            let n = end + 3;
            match (&rest[..end], rest[end]) {
                (b"0" | [b'?', b'9', b'9', b'7', b';', ..], b'n') => Some(Answer::Status(n)),
                ([b'?', ..], b'u' | b'c' | b'y')
                | ([b'>', ..], b'c')
                | ([b'6', b';', ..], b't') => Some(Answer::Own(n)),
                _ => None,
            }
        }
        [0x1b, b']' | b'P' | b'_', ..] => match string_len(bytes) {
            Some(n) => Some(Answer::Own(n)),
            None => asked_start(bytes).then_some(Answer::Cut),
        },
        _ => None,
    }
}

/// The length of the control string `bytes` starts with, an OSC, DCS, APC
/// or PM, to its first BEL or ST, or `None` where `bytes` end first.
#[must_use]
pub fn string_len(bytes: &[u8]) -> Option<usize> {
    let [0x1b, b']' | b'P' | b'_' | b'^', body @ ..] = bytes else {
        return None;
    };
    let bel = body.iter().position(|b| *b == 0x07).map(|n| n + 1);
    let st = body.windows(2).position(|w| w == b"\x1b\\").map(|n| n + 2);
    bel.into_iter().chain(st).min().map(|n| n + 2)
}

/// Which wait read `bytes`, which says which answers [`typed`] takes out.
/// In both, an answer cut by the end of `bytes` ([`Answer::Cut`]) stays
/// with the keys, where it is: it may be a key pressed last, an Escape or
/// Alt with `_`, and an answer's rest comes after it, to the composed
/// screen's input, which reads the kept keys first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// The first wait: only the answers to [`QUERIES`] are taken out, so a
    /// key typed before another answer, Alt and `_` among them, stays a key.
    First,
    /// The live stream: every answer but a status report
    /// ([`Answer::Status`]) is taken out, and a PM string stays whole, as the
    /// router reads them.
    Live,
}

/// The keys the person typed among `bytes`, the terminal's answers taken
/// out, in the order they were typed: what Tiles read while it waited is
/// passed on, never lost (ADR-109). `wait` says which answers ([`answer`])
/// are taken out, only those to [`QUERIES`] for [`Wait::First`]. An answer
/// cut by the end of `bytes` stays among the keys in both waits ([`Wait`]).
#[must_use]
pub fn typed(bytes: &[u8], wait: Wait) -> Vec<u8> {
    keys_and_cut(bytes, wait, false).0
}

/// Keys kept while Tiles waited for the terminal's answers, over one wait
/// or more, in the order they were typed (ADR-109), and how many of the
/// last are an answer the last wait's end cut ([`Answer::Cut`]). Those
/// are kept for the harness, where the composed screen's input joins
/// them with their rest, but are no key the person is known to have
/// typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    bytes: Vec<u8>,
    cut: usize,
}

impl Kept {
    /// Keeps the keys among `read`, which `wait` read ([`typed`]), after
    /// those kept so far. An answer the last wait left cut is read again
    /// with `read` when `read` holds its rest, which makes it whole and it
    /// is taken out; otherwise it was keys, and stays so, and no key typed
    /// after it is lost (ADR-109).
    pub fn read(&mut self, read: &[u8], wait: Wait) {
        let earlier = self.bytes.split_off(self.bytes.len() - self.cut);
        let mut bytes = [&earlier[..], read].concat();
        let joined = match answer(&bytes) {
            Some(Answer::Cut) => true,
            Some(Answer::Own(n)) => n > earlier.len() && asked(&bytes[..n]),
            _ => false,
        };
        if !earlier.is_empty() && !read.is_empty() && !joined {
            self.bytes.extend(earlier);
            bytes = read.to_vec();
        }
        let (kept, _) = keys_and_cut(&bytes, wait, false);
        let (before, cut) = keys_and_cut(&bytes, wait, true);
        self.cut = cut.map_or(0, |_| kept.len() - before.len());
        self.bytes.extend(kept);
    }

    /// Keeps `keys`, typed before Tiles asked ([`typed_ahead`]), after
    /// those kept so far.
    pub fn push(&mut self, keys: &[u8]) {
        if !keys.is_empty() {
            self.cut = 0;
        }
        self.bytes.extend_from_slice(keys);
    }

    /// Keeps what `later` kept after those kept so far.
    pub fn append(&mut self, later: Self) {
        if !later.bytes.is_empty() {
            self.cut = later.cut;
        }
        self.bytes.extend(later.bytes);
    }

    /// Whether the person typed a key among those kept: an answer the
    /// last wait's end cut, alone, is none.
    #[must_use]
    pub fn held(&self) -> bool {
        self.bytes.len() > self.cut
    }

    /// The kept bytes, keys and a cut answer, in order.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The kept bytes, for the harness.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// [`typed`], and where an answer cut by the end of `bytes` starts, if one
/// does. With `hand_on` the cut piece is left out of the keys, for the read
/// after it ([`typed_ahead`]); without it, it stays among them where it is.
fn keys_and_cut(bytes: &[u8], wait: Wait, hand_on: bool) -> (Vec<u8>, Option<usize>) {
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        match answer(rest) {
            Some(Answer::Own(n)) if wait == Wait::Live || asked(&rest[..n]) => i += n,
            Some(Answer::Cut) if hand_on => return (keys, Some(i)),
            _ => {
                let n = match wait {
                    Wait::First => 1,
                    Wait::Live => string_len(rest).unwrap_or(1),
                };
                keys.extend_from_slice(&rest[..n]);
                i += n;
            }
        }
    }
    (keys, None)
}

/// What the terminal sent before Tiles asked, split: the keys typed ahead,
/// in order, with the whole answers to [`QUERIES`] among them taken out (an
/// earlier command's, late), as [`Wait::First`] does, and what an answer to
/// one of them cut by the end of `bytes`
/// had sent so far. The cut piece is no key yet: the read of the answers
/// starts with it, where its rest completes it or it stays a key, an Escape
/// pressed alone (ADR-149).
#[must_use]
pub fn typed_ahead(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (keys, cut) = keys_and_cut(bytes, Wait::First, true);
    (keys, cut.map_or_else(Vec::new, |at| bytes[at..].to_vec()))
}

/// How the answers to [`QUERIES`] start, and the final byte of the CSI
/// ones, whose parameters are digits and `;`.
const ASKED: [(&[u8], Option<u8>); 8] = [
    (b"\x1b_G", None),
    (b"\x1bP>|", None),
    (b"\x1bP0+r", None),
    (b"\x1bP1+r", None),
    (b"\x1b]11;", None),
    (b"\x1b]1337;", None),
    (b"\x1b[6;", Some(b't')),
    (b"\x1b[?", Some(b'c')),
];

/// Whether `bytes` are all parameters of a CSI answer to [`QUERIES`].
fn parameters(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| b.is_ascii_digit() || *b == b';')
}

/// Whether `bytes`, which the read ends in, start as an answer to
/// [`QUERIES`] does, or are the start of one's head: an answer cut there
/// ([`Answer::Cut`]). Other bytes are keys, as Alt and `_` and what follows.
fn asked_start(bytes: &[u8]) -> bool {
    ASKED.iter().any(|&(head, last)| {
        let n = head.len().min(bytes.len());
        bytes[..n] == head[..n] && (last.is_none() || parameters(&bytes[n..]))
    })
}

/// Whether `answer`, a whole one ([`answer`]), answers a question of
/// [`QUERIES`]: this round's, where an earlier command's late answer to
/// another question is not.
fn asked(answer: &[u8]) -> bool {
    ASKED.iter().any(|&(head, last)| match last {
        None => answer.starts_with(head),
        Some(last) => answer.split_last().is_some_and(|(&end, start)| {
            end == last && start.starts_with(head) && parameters(&start[head.len()..])
        }),
    })
}

/// Where the first whole answer to [`QUERIES`] in `bytes` from `from` on is.
fn first_asked(bytes: &[u8], from: usize) -> Option<std::ops::Range<usize>> {
    let mut i = from;
    while i < bytes.len() {
        match answer(&bytes[i..]) {
            Some(Answer::Own(n)) if asked(&bytes[i..i + n]) => return Some(i..i + n),
            Some(Answer::Cut) => return None,
            _ => i += 1,
        }
    }
    None
}

/// Where the first whole answer to [`QUERIES`] in `bytes` is a device
/// attributes (DA1) reply, its place: keys, and late answers to other
/// questions, before it are passed over. Every terminal answers DA1 last, so
/// a DA1 reply that comes before any other answer is the whole of a
/// terminal's answers, or an earlier command's late reply (ADR-149).
#[must_use]
pub fn leading_device_attributes(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    first_asked(bytes, 0).filter(|at| bytes[at.clone()].starts_with(b"\x1b[?"))
}

/// Whether a whole answer to [`QUERIES`] comes in `bytes` from `from` on.
#[must_use]
pub fn answered_from(bytes: &[u8], from: usize) -> bool {
    first_asked(bytes, from).is_some()
}

/// Whether the environment `env`, or the terminal's answers so far
/// `replies`, name a terminal Tiles knows: such a terminal is waited for
/// longer, as it answers device attributes (ADR-109).
#[must_use]
pub fn names(env: &dyn Fn(&str) -> Option<String>, replies: Option<&Replies>) -> bool {
    detect(env, replies).is_ok_and(|d| d.terminal != Terminal::Unknown)
}

/// Where a cell size came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSource {
    /// The terminal's `CSI 16 t` reply, in device pixels.
    Reply,
    /// The window size in pixels over its rows and columns, where the
    /// terminal's `CSI 16 t` reply was in points (see [`reply_cell`]).
    ReplyPoints,
    /// The window size in pixels over its rows and columns (`TIOCGWINSZ`).
    WindowSize,
    /// The window size, read as points and multiplied by the scale: Warp
    /// and VS Code report it in points at every font, and so did any
    /// terminal whose cell would be under [`MIN_CELL_CSS_HEIGHT`] tall.
    WindowPoints,
    /// The terminal's `CSI 16 t` reply, read as CSS pixels and multiplied by
    /// the scale: VS Code's xterm.js answers in CSS pixels at every font.
    ReplyCss,
}

impl CellSource {
    /// How `tiles doctor` names it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            CellSource::Reply => "the terminal's cell-size reply",
            CellSource::ReplyPoints => {
                "the window size in pixels, as the terminal reports its cell size in points"
            }
            CellSource::WindowSize => "the window size in pixels",
            CellSource::WindowPoints => "the window size, read as points",
            CellSource::ReplyCss => "the terminal's cell-size reply, read as points",
        }
    }
}

/// The shortest cell, in CSS pixels, a window size is read as device
/// pixels in a terminal not known to report points: no terminal font draws
/// a line under 10 points tall, so a shorter cell was reported in points.
pub const MIN_CELL_CSS_HEIGHT: f32 = 10.0;

/// The cell a `CSI 16 t` reply of `reply` means in device pixels, in a
/// window of `window` pixels a cell (`TIOCGWINSZ` over rows and columns)
/// when the terminal reports it: the reply, unless the window's cell is
/// from 1.5 to 4 times as large both ways. Then the reply was in points at
/// the display's backing scale, as iTerm2 answers on a Retina display (7 by
/// 13 for a cell of 14 by 26 device px), and the window's own cell is the
/// one in device pixels. A terminal that answers in device pixels gives its
/// window's cell, and one that reports no window pixels is taken at its
/// word.
#[must_use]
pub fn reply_cell(reply: (u16, u16), window: Option<(u16, u16)>) -> ((u16, u16), CellSource) {
    let points = |(w, h): (u16, u16)| {
        let within = |px: u16, pt: u16| {
            let (px, pt) = (u32::from(px), u32::from(pt));
            2 * px >= 3 * pt && px <= 4 * pt
        };
        within(w, reply.0) && within(h, reply.1)
    };
    match window.filter(|c| points(*c)) {
        Some(c) => (c, CellSource::ReplyPoints),
        None => (reply, CellSource::Reply),
    }
}

/// What proved the display's scale ([`scale`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleSource {
    /// kitty's dots per inch, over 96, or 72 on macOS.
    Dpi,
    /// The pixels a point of the `ReportCellSize` answer.
    CellReport,
    /// The window's cell over a `CSI 16 t` reply in points.
    ReplyPoints,
    /// foot, which answers `CSI 16 t` in points, gave its window's cell.
    ReplyIsWindow,
    /// kitty's cell height against its font size in points.
    FontSize,
}

impl ScaleSource {
    /// How `tiles doctor` and `tiles check` name it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ScaleSource::Dpi => "kitty's dots per inch",
            ScaleSource::CellReport => "the terminal's ReportCellSize answer",
            ScaleSource::ReplyPoints => {
                "the window's cell over the terminal's cell-size reply in points"
            }
            ScaleSource::ReplyIsWindow => {
                "foot's cell-size reply in points, equal to the window's cell"
            }
            ScaleSource::FontSize => "kitty's cell height against its font size",
        }
    }
}

/// The display's scale, device pixels a CSS pixel, as the terminal proves
/// it, and how: a whole number from 1 to 4, or `None` when nothing it
/// answered proves one, and the MCP server keeps its 2. In order:
///
/// - kitty's dots per inch (XTGETTCAP `kitty-query-dpi_x`) over 96, or over
///   72 where `kitty-query-os_name` is `macos`: 96 under Xvfb, 192 in weston
///   at `--scale=2`.
/// - `ReportCellSize`'s pixels a point `s`, or three quarters of it when
///   that is the nearer whole number: `iTerm2` gives its backing scale,
///   Konsole 1.0, `WezTerm` its dots per inch over 72 (1.3 at 96, 2.7 at 192), points
///   that are a 72nd of an inch where its dots per inch count 96 to 1x.
/// - A window's cell 1.5 to 4 times the `CSI 16 t` reply ([`reply_cell`]):
///   their ratio, as iTerm2 on a Retina display and foot in weston at
///   `--scale=2` (9 by 18 points in 18 by 35 px).
/// - foot answers `CSI 16 t` in points, so its reply equal to the window's
///   cell is 1x. iTerm2 answers in points too, but a 1x iTerm2 is left to
///   its `ReportCellSize`: no 1x iTerm2 was recorded.
/// - kitty's cell height in device pixels under twice its font size in
///   points is 1x, else 2x: 18 px for 11 pt at 96 dpi, 36 px at 192; a 2x
///   Mac draws an 11 pt font about 26 px a line, a 1x one about 13.
#[must_use]
pub fn scale(
    terminal: Terminal,
    replies: Option<&Replies>,
    window: Option<(u16, u16)>,
) -> Option<(f32, ScaleSource)> {
    let r = replies?;
    let whole = |v: f32| {
        let n = v.round();
        ((n - v).abs() <= 0.25 && (1.0..=4.0).contains(&n)).then_some(n)
    };
    if let Some(dpi) = r.dpi {
        let base = if r.os_name.as_deref() == Some("macos") {
            72.0
        } else {
            96.0
        };
        if let Some(s) = whole(f32::from(dpi) / base) {
            return Some((s, ScaleSource::Dpi));
        }
    }
    if let Some(t) = r.px_per_point_tenths {
        let s = f32::from(t) / 10.0;
        let off = |v: f32| (v - v.round()).abs();
        let s = if off(s) <= off(0.75 * s) { s } else { 0.75 * s };
        if let Some(s) = whole(s) {
            return Some((s, ScaleSource::CellReport));
        }
    }
    let usable = |(w, h): &(u16, u16)| *w >= 4 && *h >= 8;
    let reply = r.cell_px.filter(usable);
    if let (Some(reply), Some(window)) = (reply, window.filter(usable)) {
        if reply_cell(reply, Some(window)).1 == CellSource::ReplyPoints
            && let Some(s) = whole(f32::from(window.1) / f32::from(reply.1))
        {
            return Some((s, ScaleSource::ReplyPoints));
        }
        if terminal == Terminal::Foot
            && reply.0.abs_diff(window.0) <= 1
            && reply.1.abs_diff(window.1) <= 1
        {
            return Some((1.0, ScaleSource::ReplyIsWindow));
        }
    }
    if terminal == Terminal::Kitty
        && let (Some(pt), Some((_, h))) = (r.font_tenths, reply)
    {
        let s = if u32::from(h) * 10 < 2 * u32::from(pt) {
            1.0
        } else {
            2.0
        };
        return Some((s, ScaleSource::FontSize));
    }
    None
}

/// The cell size in device pixels at `scale` device pixels per CSS pixel,
/// and where it came from: the `CSI 16 t` reply as [`reply_cell`] reads it
/// beside the window, else the window size (`TIOCGWINSZ` over rows and
/// columns), read as points in Warp, which reports points at every font,
/// and elsewhere when a cell would be under [`MIN_CELL_CSS_HEIGHT`] tall.
/// VS Code's xterm.js gives both in CSS pixels at every font (7 by 14 for a
/// cell of 14 by 28 device px on a 2x display), so there both are read as
/// points. `None` leaves the MCP server's default.
#[must_use]
pub fn cell_px(
    terminal: Terminal,
    reply: Option<(u16, u16)>,
    window: Option<(u16, u16)>,
    scale: f32,
) -> Option<((u16, u16), CellSource)> {
    let usable = |(w, h): (u16, u16)| w >= 4 && h >= 8;
    let window = window.filter(|(w, h)| *w > 0 && *h > 0);
    let times = |v: u16| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped first.
        let px = (f32::from(v) * scale)
            .round()
            .clamp(1.0, f32::from(u16::MAX)) as u16;
        px
    };
    let css = terminal == Terminal::Vscode;
    if let Some(c) = reply.filter(|c| usable(*c)) {
        if css {
            let c = (times(c.0), times(c.1));
            return usable(c).then_some((c, CellSource::ReplyCss));
        }
        return Some(reply_cell(c, window.filter(|c| usable(*c))));
    }
    let (w, h) = window?;
    if terminal == Terminal::Warp || css || f32::from(h) / scale < MIN_CELL_CSS_HEIGHT {
        let c = (times(w), times(h));
        return usable(c).then_some((c, CellSource::WindowPoints));
    }
    usable((w, h)).then_some(((w, h), CellSource::WindowSize))
}

/// The detected terminal and the route Tiles will use, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    /// The terminal.
    pub terminal: Terminal,
    /// The multiplexer in between, if any.
    pub multiplexer: Option<Multiplexer>,
    /// The route.
    pub route: Route,
    /// Why, in one line.
    pub reason: String,
    /// Variables that named a multiplexer and were not counted, and why
    /// ([`STRAY_HERDR`], [`STRAY_HERDR_UNKNOWN`], [`STRAY_TMUX`]); the
    /// trace's session line says so too.
    pub ignored: Option<&'static str>,
}

impl fmt::Display for Detected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.terminal.name())?;
        if let Some(m) = self.multiplexer {
            write!(f, " inside {}", m.name())?;
        }
        write!(f, ", route {} ({})", self.route.name(), self.reason)
    }
}

/// Why `HERDR_*` was not counted: the terminal answered XTVERSION with its
/// own name, and herdr answers it as libghostty, so no herdr pane is between.
pub const STRAY_HERDR: &str =
    "HERDR_* ignored: the terminal answered XTVERSION itself, where herdr answers libghostty";

/// Why `HERDR_*` was not counted: a terminal Tiles does not know gave no
/// libghostty XTVERSION answer, which herdr always gives, so no herdr pane
/// is between.
pub const STRAY_HERDR_UNKNOWN: &str = "HERDR_* ignored: a terminal Tiles does not know gave no libghostty XTVERSION answer, which herdr always gives";

/// Why `TMUX` was not counted: the terminal answered XTVERSION with its own
/// name, and tmux answers it as tmux, so no tmux pane is between.
pub const STRAY_TMUX: &str =
    "TMUX ignored: the terminal answered XTVERSION itself, where tmux answers tmux";

/// The environment override for the terminal.
pub const ENV_TERMINAL: &str = "TILES_TERMINAL";
/// The environment override for the route.
pub const ENV_ROUTE: &str = "TILES_ROUTE";

/// Why an override was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadOverride(pub String);

impl fmt::Display for BadOverride {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn terminal_from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<(Terminal, &'static str)> {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
    let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
    // Most specific first: a terminal's own variables survive a `TERM` that
    // a multiplexer or SSH rewrote. Rex comes before them all, since a stray
    // GHOSTTY_RESOURCES_DIR or KITTY_WINDOW_ID must not name it, and only by
    // these two: a tmux or herdr inside Rex inherits its REX_* variables.
    // Then a TERM_PROGRAM the terminal sets itself, before the variables
    // another terminal left in the shell it was started from: VS Code
    // opened from iTerm2 keeps ITERM_SESSION_ID, and iTerm2 opened from
    // Ghostty keeps GHOSTTY_RESOURCES_DIR. kitty sets no TERM_PROGRAM and
    // keeps the one it was started with, so its own variable comes first.
    // Those leftovers name a terminal only when TERM_PROGRAM names none, or
    // names a multiplexer that set it in place of the terminal's: Zed opened
    // from Ghostty keeps GHOSTTY_RESOURCES_DIR beside TERM_PROGRAM=zed, and
    // is left unknown, to be drawn by what it answers.
    let leftovers = matches!(program.as_str(), "" | "tmux" | "herdr");
    let found = if program == "rex" || term == "xterm-rex" {
        (Terminal::Rex, "TERM_PROGRAM=rex or TERM=xterm-rex")
    } else if has("KITTY_WINDOW_ID") || program == "kitty" || term == "xterm-kitty" {
        (Terminal::Kitty, "KITTY_WINDOW_ID or TERM")
    } else if program == "ghostty" || term.contains("ghostty") {
        (Terminal::Ghostty, "TERM_PROGRAM=ghostty")
    } else if program == "warpterminal" {
        (Terminal::Warp, "TERM_PROGRAM=WarpTerminal")
    } else if program == "iterm.app" {
        (Terminal::Iterm2, "TERM_PROGRAM=iTerm.app")
    } else if program == "wezterm" {
        (Terminal::Wezterm, "TERM_PROGRAM=WezTerm")
    } else if program == "vscode" {
        (Terminal::Vscode, "TERM_PROGRAM=vscode")
    } else if program == "apple_terminal" {
        (Terminal::AppleTerminal, "TERM_PROGRAM=Apple_Terminal")
    } else if leftovers && has("GHOSTTY_RESOURCES_DIR") {
        (Terminal::Ghostty, "GHOSTTY_RESOURCES_DIR")
    } else if leftovers
        && (has("WARP_SESSION_ID")
            || has("WARP_TERMINAL_SESSION_UUID")
            || has("WARP_IS_LOCAL_SHELL_SESSION"))
    {
        (Terminal::Warp, "WARP_*")
    } else if leftovers && has("ITERM_SESSION_ID") {
        (Terminal::Iterm2, "ITERM_SESSION_ID")
    } else if leftovers && has("WEZTERM_PANE") {
        (Terminal::Wezterm, "WEZTERM_PANE")
    } else if has("WT_SESSION") {
        (Terminal::WindowsTerminal, "WT_SESSION")
    } else if has("ALACRITTY_WINDOW_ID") || term == "alacritty" {
        (Terminal::Alacritty, "ALACRITTY_WINDOW_ID or TERM")
    } else if term.starts_with("foot") {
        (Terminal::Foot, "TERM=foot")
    } else if has("VTE_VERSION") {
        (Terminal::Vte, "VTE_VERSION")
    } else {
        return None;
    };
    Some(found)
}

/// The terminal a herdr pane runs in, by a variable of its own that herdr
/// leaves in the pane: herdr sets `TERM` and `TERM_PROGRAM` itself and takes
/// out `KITTY_WINDOW_ID`, `WEZTERM_PANE` and `ITERM_SESSION_ID`, but keeps the
/// rest of the shell it was started from (herdr 0.9.5, read in a lab on
/// 29 December 2026). Ghostty's and Warp's are read by `terminal_from_env`
/// already; Terminal.app is named last, by the bundle macOS starts its
/// shells from, since a terminal started from one of them keeps it. herdr
/// answers the terminal's questions itself, so these are all that names it
/// (ADR-236). Only an unknown terminal no override names, in a herdr pane,
/// is named so.
fn behind_herdr(
    env: &dyn Fn(&str) -> Option<String>,
    multiplexer: Option<Multiplexer>,
    terminal: Terminal,
    forced: Option<Terminal>,
) -> Option<(Terminal, &'static str)> {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    if multiplexer != Some(Multiplexer::Herdr) || terminal != Terminal::Unknown || forced.is_some()
    {
        None
    } else if has("REX_BLOCK") || has("REX_BIN_DIR") || has("REX_SESSION") {
        Some((Terminal::Rex, "REX_* left in the herdr pane"))
    } else if has("KITTY_PID") || has("KITTY_PUBLIC_KEY") {
        Some((Terminal::Kitty, "KITTY_PID left in the herdr pane"))
    } else if has("WEZTERM_UNIX_SOCKET") || has("WEZTERM_EXECUTABLE") {
        Some((
            Terminal::Wezterm,
            "WEZTERM_UNIX_SOCKET left in the herdr pane",
        ))
    } else if env("__CFBundleIdentifier").is_some_and(|b| b == "com.apple.Terminal") {
        Some((
            Terminal::AppleTerminal,
            "__CFBundleIdentifier=com.apple.Terminal left in the herdr pane",
        ))
    } else {
        None
    }
}

/// Whether tmux's own `TERM_PROGRAM` or `TERM` names it, as tmux sets them in
/// its panes.
fn tmux_names_itself(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("TERM_PROGRAM").is_some_and(|p| p.eq_ignore_ascii_case("tmux"))
        || env("TERM").is_some_and(|t| t.to_ascii_lowercase().starts_with("tmux"))
}

fn multiplexer_from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<Multiplexer> {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
    let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
    // Innermost first: a multiplexer inherits the variables of the one it
    // runs in, but sets TERM_PROGRAM or TERM itself.
    if tmux_names_itself(env) {
        Some(Multiplexer::Tmux)
    } else if program == "herdr" {
        Some(Multiplexer::Herdr)
    } else if has("TMUX") {
        Some(Multiplexer::Tmux)
    } else if has("STY") || term.starts_with("screen") {
        Some(Multiplexer::Screen)
    } else if has("HERDR_PANE_ID") || has("HERDR_SESSION") {
        Some(Multiplexer::Herdr)
    } else {
        None
    }
}

/// Each terminal that names itself in its XTVERSION answer, by how the
/// answer starts.
const NAMES: [(&str, Terminal); 7] = [
    ("kitty", Terminal::Kitty),
    ("ghostty", Terminal::Ghostty),
    ("iterm2", Terminal::Iterm2),
    ("wezterm", Terminal::Wezterm),
    ("foot", Terminal::Foot),
    ("xterm(", Terminal::Xterm),
    ("rex ", Terminal::Rex),
];

fn terminal_from_replies(r: &Replies) -> Option<Terminal> {
    let name = r.xtversion.as_deref()?.to_ascii_lowercase();
    if name.contains("libghostty") {
        // herdr answers XTVERSION as libghostty: it is the multiplexer, not
        // the terminal.
        return None;
    }
    NAMES
        .into_iter()
        .find(|(n, _)| name.starts_with(n))
        .map(|(_, t)| t)
}

/// Whether the first round `r`, answered to its end, says the terminal is
/// not `named`, one its variables name: `named` gives its own name to
/// XTVERSION, and this answer gives another, as a terminal opened from
/// `named`'s shell does with the variables it inherited.
fn refutes(r: &Replies, named: Terminal) -> bool {
    r.complete
        && NAMES.iter().any(|(_, t)| *t == named)
        && r.xtversion
            .as_deref()
            .is_some_and(|v| !v.to_ascii_lowercase().contains("libghostty"))
        && terminal_from_replies(r) != Some(named)
}

/// The terminal no override names, and why: the one its variables name,
/// unless its own XTVERSION answer in `replies` says otherwise with no
/// multiplexer `between` ([`refutes`]), when it is known by its answers
/// alone, as a terminal that inherited another's variables is.
fn found_terminal(
    env: &dyn Fn(&str) -> Option<String>,
    replies: Option<&Replies>,
    between: bool,
) -> (Terminal, String) {
    let from_env = terminal_from_env(env);
    let refuted = !between && from_env.is_some_and(|(t, _)| replies.is_some_and(|r| refutes(r, t)));
    let (terminal, mut reason) = if let Some((t, why)) = from_env.filter(|_| !refuted) {
        (t, why.to_string())
    } else if let Some(t) = replies.and_then(terminal_from_replies) {
        (t, "XTVERSION reply".to_string())
    } else {
        (Terminal::Unknown, "nothing identified it".to_string())
    };
    if let Some((t, _)) = from_env.filter(|_| refuted) {
        reason.push_str("; its XTVERSION answer is not ");
        reason.push_str(t.name());
        reason.push_str("'s, whose variables it has");
    }
    (terminal, reason)
}

/// `terminal`'s own route ([`Terminal::native_route`]), but for a VS Code
/// whose first round, answered to its end, names no kitty graphics, the
/// sixel route when it names sixel and the text route when it names neither.
/// VS Code draws pictures only with `terminal.integrated.enableImages` on;
/// with it off, it names neither, and a picture sent there is never shown.
/// A kitty graphics picture sent to one that names sixel alone is never shown
/// either. A terminal the person named (`forced`), or one with a multiplexer
/// `between` it and Tiles, which answers for it, keeps its route. A terminal
/// Tiles does not know is routed by what its replies list.
fn native_route(
    terminal: Terminal,
    forced: Option<Terminal>,
    between: bool,
    replies: Option<&Replies>,
    reason: &mut String,
) -> Route {
    if terminal == Terminal::Vscode
        && forced.is_none()
        && !between
        && let Some(r) = replies.filter(|r| r.complete && !r.kitty_graphics)
    {
        if r.sixel {
            reason.push_str("; it answered sixel but not kitty graphics");
            return Route::Sixel;
        }
        reason.push_str(
            "; it answered neither kitty graphics nor sixel \
             (VS Code's terminal.integrated.enableImages is off)",
        );
        return Route::Text;
    }
    if terminal == Terminal::Unknown
        && let Some(r) = replies
    {
        if r.kitty_graphics {
            reason.push_str("; answered the kitty graphics query");
            return Route::KittyPrecut;
        }
        if r.sixel {
            reason.push_str("; device attributes list sixel");
            return Route::Sixel;
        }
    }
    terminal.native_route()
}

/// The route a card takes through the multiplexer between, and why, where
/// it is not the terminal's own (ADR-236).
fn through(
    multiplexer: Option<Multiplexer>,
    terminal: Terminal,
    forced: bool,
    replies: Option<&Replies>,
    route: Route,
) -> Option<(Route, &'static str)> {
    match multiplexer {
        // herdr leaves the kitty graphics query unanswered where its own
        // kitty graphics are off (`terminal.kitty_graphics = false`); it
        // answers it itself otherwise, whatever the terminal.
        Some(Multiplexer::Herdr)
            if (route.draws_images() || terminal == Terminal::Unknown)
                && replies.is_some_and(|r| r.complete && !r.kitty_graphics) =>
        {
            Some((
                Route::Text,
                "; herdr answered no kitty graphics query, so its kitty graphics are off",
            ))
        }
        // A terminal nothing names behind herdr is drawn as herdr draws.
        Some(Multiplexer::Herdr) if terminal == Terminal::Unknown && !forced => {
            Some((Route::KittyPrecut, "; herdr passes kitty graphics through"))
        }
        Some(Multiplexer::Herdr) if route == Route::Sixel => {
            Some((Route::Text, "; herdr passes no sixel"))
        }
        Some(Multiplexer::Herdr) if route == Route::KittyPlaceholders => Some((
            Route::KittyPrecut,
            "; herdr ignores the placeholder row mark",
        )),
        Some(Multiplexer::Tmux | Multiplexer::Screen) if route.draws_images() => {
            Some((Route::Text, "; the multiplexer passes no graphics"))
        }
        _ => None,
    }
}

/// Detects the terminal and route from the environment (`env` looks up one
/// variable) and the query replies, if any were read.
///
/// # Errors
///
/// When `TILES_TERMINAL` or `TILES_ROUTE` names nothing Tiles knows.
pub fn detect(
    env: &dyn Fn(&str) -> Option<String>,
    replies: Option<&Replies>,
) -> Result<Detected, BadOverride> {
    let mut multiplexer = match replies.and_then(|r| r.xtversion.as_deref()) {
        Some(v) if v.to_ascii_lowercase().starts_with("tmux") => Some(Multiplexer::Tmux),
        _ => multiplexer_from_env(env),
    };
    // A terminal opened from a shell in a herdr pane (`open -na Ghostty`)
    // keeps that pane's HERDR_* variables, and its TERM_PROGRAM too where
    // it sets none of its own, as kitty and foot. herdr answers XTVERSION
    // itself, as libghostty, so a terminal's own answer proves no herdr pane
    // is between: the variables are the launching shell's, whatever
    // TERM_PROGRAM says.
    let mut ignored = None;
    if multiplexer == Some(Multiplexer::Herdr) && replies.and_then(terminal_from_replies).is_some()
    {
        multiplexer = None;
        ignored = Some(STRAY_HERDR);
    }
    // The same for a terminal opened from a shell in a tmux pane: it keeps
    // TMUX but sets its own TERM_PROGRAM and TERM. tmux answers XTVERSION
    // itself, as tmux (read above), so a terminal's own answer proves no
    // tmux pane is between.
    if multiplexer == Some(Multiplexer::Tmux)
        && !tmux_names_itself(env)
        && replies.and_then(terminal_from_replies).is_some()
    {
        multiplexer = None;
        ignored = Some(STRAY_TMUX);
    }
    let forced_terminal = match env(ENV_TERMINAL).filter(|v| !v.is_empty()) {
        Some(name) => Some(Terminal::from_name(&name).ok_or_else(|| {
            BadOverride(format!(
                "{ENV_TERMINAL}={} is not a terminal Tiles knows; use one of: {}",
                crate::sanitize::line(&name, 40),
                Terminal::ALL.map(Terminal::name).join(", ")
            ))
        })?),
        None => None,
    };
    let forced_route = match env(ENV_ROUTE).filter(|v| !v.is_empty()) {
        Some(name) => Some(Route::from_name(&name).ok_or_else(|| {
            BadOverride(format!(
                "{ENV_ROUTE}={} is not a route; use one of: {}",
                crate::sanitize::line(&name, 40),
                Route::ALL.map(Route::name).join(", ")
            ))
        })?),
        None => None,
    };
    let (mut terminal, mut reason) = match forced_terminal {
        Some(t) => (t, format!("{ENV_TERMINAL} override")),
        None => found_terminal(env, replies, multiplexer.is_some()),
    };
    // herdr always answers XTVERSION as libghostty, so a terminal Tiles does
    // not know that answered otherwise, or not at all, has no herdr pane
    // between: its HERDR_* and TERM_PROGRAM are the launching shell's.
    if multiplexer == Some(Multiplexer::Herdr)
        && terminal == Terminal::Unknown
        && replies.is_some_and(|r| {
            !r.xtversion
                .as_deref()
                .is_some_and(|v| v.to_ascii_lowercase().contains("libghostty"))
        })
    {
        multiplexer = None;
        ignored = Some(STRAY_HERDR_UNKNOWN);
    }
    if let Some((t, why)) = behind_herdr(env, multiplexer, terminal, forced_terminal) {
        (terminal, reason) = (t, why.to_string());
    }
    let mut route = native_route(
        terminal,
        forced_terminal,
        multiplexer.is_some(),
        replies,
        &mut reason,
    );
    if let Some((r, why)) = through(
        multiplexer,
        terminal,
        forced_terminal.is_some(),
        replies,
        route,
    ) {
        route = r;
        reason.push_str(why);
    }
    if let Some(why) = ignored {
        reason.push_str("; ");
        reason.push_str(why);
    }
    if let Some(r) = forced_route {
        route = r;
        reason = if forced_terminal.is_some() {
            format!("{ENV_ROUTE} override; {ENV_TERMINAL} override")
        } else {
            format!("{ENV_ROUTE} override")
        };
    }
    Ok(Detected {
        terminal,
        multiplexer,
        route,
        reason,
        ignored,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{Multiplexer, Replies, Route, Terminal, detect};

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    fn route(pairs: &[(&str, &str)]) -> Route {
        detect(&env(pairs), None).unwrap().route
    }

    #[test]
    fn each_terminal_takes_its_adr_004_route() {
        assert_eq!(route(&[("KITTY_WINDOW_ID", "1")]), Route::KittyPlaceholders);
        assert_eq!(
            route(&[("TERM_PROGRAM", "ghostty")]),
            Route::KittyPlaceholders
        );
        assert_eq!(
            route(&[("TERM_PROGRAM", "iTerm.app")]),
            Route::KittyPlaceholders
        );
        assert_eq!(
            route(&[("TERM_PROGRAM", "WarpTerminal")]),
            Route::KittyPrecut
        );
        assert_eq!(route(&[("TERM_PROGRAM", "WezTerm")]), Route::KittyPrecut);
        assert_eq!(route(&[("TERM_PROGRAM", "vscode")]), Route::KittyPrecut);
        assert_eq!(route(&[("TERM", "foot")]), Route::Sixel);
        assert_eq!(route(&[("WT_SESSION", "x")]), Route::Sixel);
        assert_eq!(route(&[("TERM_PROGRAM", "Apple_Terminal")]), Route::Text);
        assert_eq!(route(&[("ALACRITTY_WINDOW_ID", "1")]), Route::Text);
        assert_eq!(route(&[]), Route::Text);
    }

    #[test]
    fn herdr_inside_warp_is_precut_and_inside_kitty_too() {
        let d = detect(
            &env(&[("TERM_PROGRAM", "WarpTerminal"), ("HERDR_PANE_ID", "p1")]),
            None,
        )
        .unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Warp, Some(Multiplexer::Herdr), Route::KittyPrecut)
        );
        let d = detect(
            &env(&[("KITTY_WINDOW_ID", "1"), ("HERDR_PANE_ID", "p1")]),
            None,
        )
        .unwrap();
        assert_eq!(d.route, Route::KittyPrecut);
        assert!(d.reason.contains("herdr"));
    }

    /// A pane whose terminal nothing names is drawn as herdr draws: herdr
    /// passes kitty graphics on, as v0.3.3 drew there.
    #[test]
    fn a_multiplexer_pane_that_names_no_terminal_still_draws() {
        let d = detect(&env(&[("TERM_PROGRAM", "herdr")]), None).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (
                Terminal::Unknown,
                Some(Multiplexer::Herdr),
                Route::KittyPrecut
            )
        );
        let r = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.2\x1b\\\x1b[?62c");
        let d = detect(&env(&[("TERM_PROGRAM", "herdr")]), Some(&r)).unwrap();
        assert_eq!(d.route, Route::KittyPrecut);
        // A terminal the person named is drawn as that terminal draws.
        let named = [("TERM_PROGRAM", "herdr"), ("TILES_TERMINAL", "kitty")];
        let d = detect(&env(&named), Some(&r)).unwrap();
        assert_eq!((d.terminal, d.route), (Terminal::Kitty, Route::KittyPrecut));
    }

    /// The variables a herdr 0.9.5 pane kept of the shell it was started
    /// from, read in a lab on 29 December 2026, name the terminal behind it;
    /// those it takes out name none.
    #[test]
    fn the_terminal_behind_a_multiplexer_is_named_by_what_it_leaves() {
        let pane = [("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")];
        for (left, terminal, route) in [
            (
                &[("REX_BLOCK", "b1")][..],
                Terminal::Rex,
                Route::KittyPrecut,
            ),
            (&[("REX_BIN_DIR", "/r")], Terminal::Rex, Route::KittyPrecut),
            (&[("REX_SESSION", "s")], Terminal::Rex, Route::KittyPrecut),
            (&[("KITTY_PID", "42")], Terminal::Kitty, Route::KittyPrecut),
            (
                &[("KITTY_PUBLIC_KEY", "k")],
                Terminal::Kitty,
                Route::KittyPrecut,
            ),
            (
                &[("WEZTERM_UNIX_SOCKET", "/w")],
                Terminal::Wezterm,
                Route::KittyPrecut,
            ),
            (
                &[("WEZTERM_EXECUTABLE", "/w")],
                Terminal::Wezterm,
                Route::KittyPrecut,
            ),
            (
                &[("GHOSTTY_RESOURCES_DIR", "/g")],
                Terminal::Ghostty,
                Route::KittyPrecut,
            ),
            (
                &[("WARP_SESSION_ID", "w")],
                Terminal::Warp,
                Route::KittyPrecut,
            ),
            (
                &[("ALACRITTY_WINDOW_ID", "5")],
                Terminal::Alacritty,
                Route::Text,
            ),
            (&[("VTE_VERSION", "7600")], Terminal::Vte, Route::Text),
            (
                &[("__CFBundleIdentifier", "com.apple.Terminal")],
                Terminal::AppleTerminal,
                Route::Text,
            ),
            // A terminal started from a Terminal.app shell keeps its bundle.
            (
                &[
                    ("REX_BLOCK", "b1"),
                    ("__CFBundleIdentifier", "com.apple.Terminal"),
                ],
                Terminal::Rex,
                Route::KittyPrecut,
            ),
            // Ghostty's own variable wins over a stray one of Rex's.
            (
                &[("GHOSTTY_RESOURCES_DIR", "/g"), ("REX_BLOCK", "b1")],
                Terminal::Ghostty,
                Route::KittyPrecut,
            ),
            (
                &[("TERM_SESSION_ID", "t")],
                Terminal::Unknown,
                Route::KittyPrecut,
            ),
            (
                &[("ITERM_PROFILE", "p")],
                Terminal::Unknown,
                Route::KittyPrecut,
            ),
        ] {
            let mut pairs = pane.to_vec();
            pairs.extend_from_slice(left);
            let d = detect(&env(&pairs), None).unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer, d.route),
                (terminal, Some(Multiplexer::Herdr), route),
                "{left:?}: {d}"
            );
        }
        // Outside herdr they name nothing.
        for alone in [
            "REX_BLOCK",
            "KITTY_PID",
            "WEZTERM_UNIX_SOCKET",
            "__CFBundleIdentifier",
        ] {
            assert_eq!(terminal(&[(alone, "x")]), Terminal::Unknown, "{alone}");
            assert_eq!(
                terminal(&[(alone, "x"), ("TMUX", "/t,1,0")]),
                Terminal::Unknown,
                "{alone}"
            );
        }
    }

    /// herdr with `terminal.kitty_graphics = false` leaves the kitty
    /// graphics query unanswered and draws no picture.
    #[test]
    fn a_multiplexer_with_its_kitty_graphics_off_is_drawn_as_text() {
        let pane = [("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b1")];
        let off = Replies::parse(b"\x1bP>|libghostty\x1b\\\x1b[?62;22c");
        let d = detect(&env(&pane), Some(&off)).unwrap();
        assert_eq!((d.terminal, d.route), (Terminal::Rex, Route::Text));
        assert!(
            d.reason.ends_with("so its kitty graphics are off"),
            "{}",
            d.reason
        );
        let d = detect(&env(&pane[..1]), Some(&off)).unwrap();
        assert_eq!((d.terminal, d.route), (Terminal::Unknown, Route::Text));
        // Answers cut short by the time-out say nothing of it.
        let cut = Replies::parse(b"\x1bP>|libghostty\x1b\\");
        assert_eq!(
            detect(&env(&pane), Some(&cut)).unwrap().route,
            Route::KittyPrecut
        );
    }

    /// The variables of a herdr pane, as herdr sets them in its own panes.
    const HERDR_PANE: [(&str, &str); 6] = [
        ("HERDR_ENV", "1"),
        ("HERDR_PANE_ID", "w1-t1-p2"),
        ("HERDR_SOCKET_PATH", "/Users/o/.config/herdr/herdr.sock"),
        ("HERDR_TAB_ID", "w1-t1"),
        ("HERDR_WORKSPACE_ID", "w1"),
        ("HERDR_SESSION", "main"),
    ];

    #[test]
    fn a_ghostty_opened_from_a_herdr_pane_is_ghostty_alone() {
        // Ghostty 1.4.0 started with `open -na` from a shell in a herdr
        // pane: it sets its own TERM and TERM_PROGRAM and keeps the rest.
        let mut pairs = vec![
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.4.0"),
            (
                "GHOSTTY_RESOURCES_DIR",
                "/Applications/Ghostty.app/Contents/Resources/ghostty",
            ),
        ];
        pairs.extend(HERDR_PANE);
        let r = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62;22;52c");
        let d = detect(&env(&pairs), Some(&r)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Ghostty, None, Route::KittyPlaceholders)
        );
        assert_eq!(d.ignored, Some(super::STRAY_HERDR));
        assert!(d.reason.contains(super::STRAY_HERDR), "{}", d.reason);
        // Named by the reply alone, with no Ghostty variable, it is the same.
        let d = detect(&env(&HERDR_PANE), Some(&r)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Ghostty, None, Route::KittyPlaceholders)
        );
        // With no reply nothing proves the pane is not this terminal.
        let d = detect(&env(&pairs), None).unwrap();
        assert_eq!(
            (d.multiplexer, d.route, d.ignored),
            (Some(Multiplexer::Herdr), Route::KittyPrecut, None)
        );
    }

    #[test]
    fn a_real_herdr_pane_in_ghostty_stays_herdr() {
        // herdr sets TERM_PROGRAM itself and answers XTVERSION as
        // libghostty; Ghostty's own variables reach its panes.
        let mut pairs = vec![
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "herdr"),
            (
                "GHOSTTY_RESOURCES_DIR",
                "/Applications/Ghostty.app/Contents/Resources/ghostty",
            ),
        ];
        pairs.extend(HERDR_PANE);
        let r = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c");
        let d = detect(&env(&pairs), Some(&r)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route, d.ignored),
            (
                Terminal::Ghostty,
                Some(Multiplexer::Herdr),
                Route::KittyPrecut,
                None
            )
        );
        // With no reply read, the pane's variables are all there is.
        let d = detect(&env(&pairs), None).unwrap();
        assert_eq!(d.multiplexer, Some(Multiplexer::Herdr));
    }

    #[test]
    fn a_terminal_tiles_knows_opened_from_a_herdr_pane_is_alone() {
        use crate::compose::facts::Facts;
        use crate::compose::route::{Choice, Sink, route as drawn_by};
        // Each started from a shell in a herdr pane: kitty and foot set no
        // TERM_PROGRAM and keep the pane's; iTerm2 and WezTerm set their own.
        let cases = [
            (
                &[
                    ("TERM", "xterm-kitty"),
                    ("KITTY_WINDOW_ID", "7"),
                    ("TERM_PROGRAM", "herdr"),
                ][..],
                &b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.39.1)\x1b\\\x1b[?62c"[..],
                Terminal::Kitty,
                Route::KittyPlaceholders,
                Sink::PlaceholderKitty,
            ),
            (
                &[
                    ("TERM", "xterm-256color"),
                    ("TERM_PROGRAM", "iTerm.app"),
                    ("ITERM_SESSION_ID", "w0t0p0:ABC"),
                ][..],
                &b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[?62;4c"[..],
                Terminal::Iterm2,
                Route::KittyPlaceholders,
                Sink::PlaceholderSteps,
            ),
            (
                &[
                    ("TERM", "xterm-256color"),
                    ("TERM_PROGRAM", "WezTerm"),
                    ("WEZTERM_PANE", "0"),
                ][..],
                &b"\x1b_Gi=31;OK\x1b\\\x1bP>|WezTerm 20240203-110809-5046fc22\x1b\\\x1b[?65;4c"[..],
                Terminal::Wezterm,
                Route::KittyPrecut,
                Sink::Precut,
            ),
            (
                &[("TERM", "foot"), ("TERM_PROGRAM", "herdr")][..],
                &b"\x1bP>|foot(1.16.2)\x1b\\\x1b[?62;4;22c"[..],
                Terminal::Foot,
                Route::Sixel,
                Sink::Sixel,
            ),
        ];
        let herdr = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62c");
        let mut wrong = Vec::new();
        for (own, answers, terminal, way, sink) in cases {
            let mut pairs = own.to_vec();
            pairs.extend(HERDR_PANE);
            let r = Replies::parse(answers);
            let d = detect(&env(&pairs), Some(&r)).unwrap();
            let drawn = drawn_by("claude", &d, &Facts::from_replies(&r));
            if (d.terminal, d.multiplexer, d.route) != (terminal, None, way)
                || drawn != Choice::Compose(sink)
                || d.ignored != Some(super::STRAY_HERDR)
                || !d.reason.contains(super::STRAY_HERDR)
            {
                wrong.push(format!("{}: {d}; composed as {drawn:?}", terminal.name()));
            }
            // With no reply read, nothing proves the pane is not this one,
            // and herdr's own answer keeps herdr.
            for kept in [None, Some(&herdr)] {
                let d = detect(&env(&pairs), kept).unwrap();
                assert_eq!(
                    (d.multiplexer, d.ignored),
                    (Some(Multiplexer::Herdr), None),
                    "{pairs:?} {kept:?}"
                );
            }
        }
        assert!(wrong.is_empty(), "taken for herdr:\n{}", wrong.join("\n"));
        // The pane's own variables with a terminal's answer are that
        // terminal's: herdr never answers with a terminal's name.
        let kitty = Replies::parse(b"\x1bP>|kitty(0.39.1)\x1b\\\x1b[?62c");
        let d = detect(&env(&HERDR_PANE), Some(&kitty)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.ignored),
            (Terminal::Kitty, None, Some(super::STRAY_HERDR))
        );
        // So are a pane's variables in Ghostty, TERM_PROGRAM=herdr with
        // them, where Ghostty answers itself.
        let mut pairs = vec![
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "herdr"),
            ("GHOSTTY_RESOURCES_DIR", "/Applications/Ghostty.app"),
        ];
        pairs.extend(HERDR_PANE);
        let ghostty = Replies::parse(b"\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62c");
        let d = detect(&env(&pairs), Some(&ghostty)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route, d.ignored),
            (
                Terminal::Ghostty,
                None,
                Route::KittyPlaceholders,
                Some(super::STRAY_HERDR)
            )
        );
    }

    #[test]
    fn a_terminal_tiles_does_not_know_opened_from_a_herdr_pane_is_alone() {
        // Konsole started from a shell in a herdr pane keeps its HERDR_*
        // and answers XTVERSION with its own name, as herdr never does.
        let mut pairs = vec![("TERM", "xterm-256color")];
        pairs.extend(HERDR_PANE);
        let konsole =
            Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1;4c");
        let d = detect(&env(&pairs), Some(&konsole)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.ignored),
            (Terminal::Unknown, None, Some(super::STRAY_HERDR_UNKNOWN))
        );
        assert!(
            d.reason.contains(super::STRAY_HERDR_UNKNOWN),
            "{}",
            d.reason
        );
        let only_pane = [("TERM", "xterm-256color"), ("HERDR_PANE_ID", "w1-t1-p2")];
        // Konsole sets no TERM_PROGRAM, so it keeps the pane's herdr one; an
        // answer with no XTVERSION is no herdr answer either.
        let mut named = pairs.clone();
        named.push(("TERM_PROGRAM", "herdr"));
        let unnamed = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;22c");
        for (pairs, r) in [
            (&only_pane[..], &konsole),
            (&named[..], &konsole),
            (&named[..], &unnamed),
            (&only_pane[..], &unnamed),
        ] {
            let d = detect(&env(pairs), Some(r)).unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer, d.ignored),
                (Terminal::Unknown, None, Some(super::STRAY_HERDR_UNKNOWN)),
                "{pairs:?} {r:?}"
            );
        }
        // herdr's own libghostty answer, or no answer read, keeps herdr and
        // its pre-cut route.
        let herdr = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c");
        for (pairs, r) in [
            (&only_pane[..], Some(&herdr)),
            (&pairs[..], Some(&herdr)),
            (&named[..], Some(&herdr)),
            (&pairs[..], None),
            (&named[..], None),
        ] {
            let d = detect(&env(pairs), r).unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer, d.route, d.ignored),
                (
                    Terminal::Unknown,
                    Some(Multiplexer::Herdr),
                    Route::KittyPrecut,
                    None
                ),
                "{pairs:?} {r:?}"
            );
        }
    }

    #[test]
    fn the_innermost_multiplexer_wins() {
        let tmux_in_herdr = [
            ("TERM_PROGRAM", "tmux"),
            ("TMUX", "/t,1,0"),
            ("HERDR_PANE_ID", "p1"),
            ("WARP_SESSION_ID", "w"),
        ];
        let d = detect(&env(&tmux_in_herdr), None).unwrap();
        assert_eq!(
            (d.multiplexer, d.route),
            (Some(Multiplexer::Tmux), Route::Text)
        );
        let r = Replies::parse(b"\x1bP>|tmux 3.7\x1b\\\x1b[?62;4c");
        let d = detect(
            &env(&[("HERDR_PANE_ID", "p1"), ("WARP_SESSION_ID", "w")]),
            Some(&r),
        )
        .unwrap();
        assert_eq!(
            (d.multiplexer, d.route),
            (Some(Multiplexer::Tmux), Route::Text)
        );
        let herdr = [("TERM_PROGRAM", "herdr"), ("TMUX", "/stale,1,0")];
        assert_eq!(
            detect(&env(&herdr), None).unwrap().multiplexer,
            Some(Multiplexer::Herdr)
        );
    }

    #[test]
    fn tmux_and_screen_fall_back_to_text() {
        assert_eq!(
            route(&[("KITTY_WINDOW_ID", "1"), ("TMUX", "/tmp/t,1,0")]),
            Route::Text
        );
        assert_eq!(
            route(&[
                ("TERM_PROGRAM", "WarpTerminal"),
                ("TERM", "screen-256color")
            ]),
            Route::Text
        );
    }

    #[test]
    fn a_ghostty_opened_from_a_tmux_shell_is_ghostty_alone() {
        // Ghostty started from a shell in a tmux pane sets its own TERM and
        // TERM_PROGRAM and keeps the pane's TMUX.
        let pairs = [
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "ghostty"),
            ("TMUX", "/stale,1,0"),
        ];
        let r = Replies::parse(b"\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62;22;52c");
        let d = detect(&env(&pairs), Some(&r)).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route, d.ignored),
            (
                Terminal::Ghostty,
                None,
                Route::KittyPlaceholders,
                Some(super::STRAY_TMUX)
            )
        );
        assert!(d.reason.contains(super::STRAY_TMUX), "{}", d.reason);
        // In a real tmux pane tmux answers XTVERSION itself.
        let r = Replies::parse(b"\x1bP>|tmux 3.4\x1b\\\x1b[?62;22c");
        let d = detect(&env(&pairs), Some(&r)).unwrap();
        assert_eq!(
            (d.multiplexer, d.route, d.ignored),
            (Some(Multiplexer::Tmux), Route::Text, None)
        );
        // With no answer nothing proves the pane is not there.
        let r = Replies::parse(b"\x1b[?62;22c");
        for r in [Some(&r), None] {
            let d = detect(&env(&pairs), r).unwrap();
            assert_eq!(
                (d.multiplexer, d.route, d.ignored),
                (Some(Multiplexer::Tmux), Route::Text, None)
            );
        }
    }

    #[test]
    fn overrides_win_and_are_reported() {
        let d = detect(
            &env(&[
                ("TERM_PROGRAM", "WarpTerminal"),
                ("TILES_TERMINAL", "kitty"),
            ]),
            None,
        )
        .unwrap();
        assert_eq!(
            (d.terminal, d.route),
            (Terminal::Kitty, Route::KittyPlaceholders)
        );
        let d = detect(
            &env(&[("KITTY_WINDOW_ID", "1"), ("TILES_ROUTE", "sixel")]),
            None,
        )
        .unwrap();
        assert_eq!(d.route, Route::Sixel);
        assert_eq!(d.reason, "TILES_ROUTE override");
        assert_eq!(d.to_string(), "kitty, route sixel (TILES_ROUTE override)");
    }

    #[test]
    fn a_bad_override_is_refused_without_echoing_escapes() {
        let e = detect(&env(&[("TILES_TERMINAL", "\x1b]52;c;x\x07kitty")]), None).unwrap_err();
        assert!(!e.0.contains('\x1b') && !e.0.contains('\x07'));
        assert!(e.0.contains("use one of: kitty, ghostty"));
        assert!(detect(&env(&[("TILES_ROUTE", "magic")]), None).is_err());
    }

    #[test]
    fn replies_identify_an_unknown_terminal() {
        let bytes = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.39.1)\x1b\\\x1b[?62;4;22c";
        let r = Replies::parse(bytes);
        assert!(r.kitty_graphics && r.sixel && r.complete);
        assert_eq!(r.xtversion.as_deref(), Some("kitty(0.39.1)"));
        let d = detect(&env(&[]), Some(&r)).unwrap();
        assert_eq!(
            (d.terminal, d.route),
            (Terminal::Kitty, Route::KittyPlaceholders)
        );
        let r = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;22c");
        assert_eq!(
            detect(&env(&[]), Some(&r)).unwrap().route,
            Route::KittyPrecut
        );
        let r = Replies::parse(b"\x1b[?62;4c");
        assert_eq!(detect(&env(&[]), Some(&r)).unwrap().route, Route::Sixel);
    }

    #[test]
    fn a_terminal_opened_from_another_s_shell_is_known_by_its_own_answers() {
        // Konsole 23.08.5 started from a shell in kitty keeps KITTY_WINDOW_ID
        // and answers XTVERSION with its own name: its answers pick the route.
        let kitty_shell = [
            ("TERM", "xterm-256color"),
            ("KITTY_WINDOW_ID", "1"),
            ("KONSOLE_VERSION", "230805"),
        ];
        for (bytes, route) in [
            (
                &b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b[?62;1;4c"[..],
                Route::KittyPrecut,
            ),
            (b"\x1bP>|mlterm 3.9.3\x1b\\\x1b[?63;1;4c", Route::Sixel),
            (b"\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1c", Route::Text),
            // VS Code's xterm.js, opened from kitty, is not xterm.
            (
                b"\x1b_Gi=31;OK\x1b\\\x1bP>|xterm.js(5.5.0)\x1b\\\x1b[?62;22c",
                Route::KittyPrecut,
            ),
        ] {
            let r = Replies::parse(bytes);
            let d = detect(&env(&kitty_shell), Some(&r)).unwrap();
            assert_eq!((d.terminal, d.route), (Terminal::Unknown, route), "{r:?}");
            assert!(d.reason.contains("is not kitty's"), "{}", d.reason);
        }
        // One Tiles knows by its answer is that one: xterm by its own form.
        let xterm = Replies::parse(b"\x1bP>|XTerm(390)\x1b\\\x1b[?64;1;2;4c");
        let d = detect(&env(&kitty_shell), Some(&xterm)).unwrap();
        assert_eq!((d.terminal, d.route), (Terminal::Xterm, Route::Text));
        let ghostty = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62;22c");
        let d = detect(&env(&kitty_shell), Some(&ghostty)).unwrap();
        assert_eq!(
            (d.terminal, d.route),
            (Terminal::Ghostty, Route::KittyPlaceholders)
        );
        // kitty's own answer, no XTVERSION, answers the time-out cut, a
        // terminal or route the person named, or a multiplexer between, leave
        // the terminal its variables name.
        let own = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.39.1)\x1b\\\x1b[?62;4c");
        let unnamed = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c");
        let cut = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\");
        for r in [&own, &unnamed, &cut] {
            let d = detect(&env(&kitty_shell), Some(r)).unwrap();
            assert_eq!(
                (d.terminal, d.route),
                (Terminal::Kitty, Route::KittyPlaceholders),
                "{r:?}"
            );
        }
        let konsole =
            Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1;4c");
        let named = [("KITTY_WINDOW_ID", "1"), ("TILES_TERMINAL", "kitty")];
        assert_eq!(
            detect(&env(&named), Some(&konsole)).unwrap().terminal,
            Terminal::Kitty
        );
        let routed = [
            ("KITTY_WINDOW_ID", "1"),
            ("TILES_ROUTE", "kitty-placeholders"),
        ];
        assert_eq!(
            detect(&env(&routed), Some(&konsole)).unwrap().route,
            Route::KittyPlaceholders
        );
        let tmux = [("KITTY_WINDOW_ID", "1"), ("TMUX", "/t,1,0")];
        assert_eq!(
            detect(&env(&tmux), Some(&konsole)).unwrap().terminal,
            Terminal::Kitty
        );
        // A terminal that gives no name of its own is not refuted by one.
        let warp = [("TERM_PROGRAM", "WarpTerminal")];
        assert_eq!(
            detect(&env(&warp), Some(&konsole)).unwrap().terminal,
            Terminal::Warp
        );
    }

    fn terminal(pairs: &[(&str, &str)]) -> Terminal {
        detect(&env(pairs), None).unwrap().terminal
    }

    #[test]
    fn rex_is_named_by_either_variable_and_takes_the_precut_route() {
        for pairs in [
            &[("TERM_PROGRAM", "rex"), ("TERM", "xterm-256color")][..],
            &[("TERM", "xterm-rex")],
        ] {
            let d = detect(&env(pairs), None).unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer, d.route),
                (Terminal::Rex, None, Route::KittyPrecut),
                "{pairs:?}"
            );
        }
        assert_eq!(Terminal::from_name("rex"), Some(Terminal::Rex));
    }

    #[test]
    fn a_rex_lookalike_is_not_rex() {
        for pairs in [
            &[("TERM", "xterm-rex-extra")][..],
            &[("TERM", "rex")],
            &[("TERM_PROGRAM", "rexy")],
            &[("TERM_PROGRAM", "xterm-rex")],
        ] {
            let d = detect(&env(pairs), None).unwrap();
            assert_eq!((d.terminal, d.route), (Terminal::Unknown, Route::Text));
        }
    }

    #[test]
    fn rex_variables_alone_name_no_terminal() {
        let rex_only = [
            ("REX_SESSION", "s"),
            ("REX_BLOCK", "b"),
            ("REX_SERVER", "x"),
            ("REX_BIN_DIR", "/r"),
        ];
        assert_eq!(terminal(&rex_only), Terminal::Unknown);
    }

    #[test]
    fn rex_wins_over_a_stray_variable_of_another_terminal() {
        for stray in [
            ("GHOSTTY_RESOURCES_DIR", "/g"),
            ("KITTY_WINDOW_ID", "1"),
            ("WARP_SESSION_ID", "w"),
            ("ITERM_SESSION_ID", "i"),
            ("WEZTERM_PANE", "1"),
        ] {
            let pairs = [("TERM_PROGRAM", "rex"), stray];
            let d = detect(&env(&pairs), None).unwrap();
            assert_eq!((d.terminal, d.route), (Terminal::Rex, Route::KittyPrecut));
            let pairs = [("TERM", "xterm-rex"), stray];
            assert_eq!(terminal(&pairs), Terminal::Rex, "{stray:?}");
        }
    }

    #[test]
    fn a_terminals_own_term_program_wins_over_a_stray_variable_of_another() {
        // A terminal started from another one's shell keeps that shell's
        // variables beside the TERM_PROGRAM it sets itself.
        let own = [
            ("ghostty", Terminal::Ghostty),
            ("WarpTerminal", Terminal::Warp),
            ("iTerm.app", Terminal::Iterm2),
            ("WezTerm", Terminal::Wezterm),
            ("vscode", Terminal::Vscode),
            ("Apple_Terminal", Terminal::AppleTerminal),
        ];
        let strays = [
            ("GHOSTTY_RESOURCES_DIR", "/g"),
            ("WARP_SESSION_ID", "w"),
            ("ITERM_SESSION_ID", "w0t0p0:ABC"),
            ("WEZTERM_PANE", "0"),
        ];
        let mut wrong = Vec::new();
        for (program, named) in own {
            for stray in strays {
                let got = terminal(&[("TERM_PROGRAM", program), stray]);
                if got != named {
                    wrong.push(format!(
                        "TERM_PROGRAM={program}, {}: {}",
                        stray.0,
                        got.name()
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "named by a stray variable:\n{}",
            wrong.join("\n")
        );
        // Under tmux, whose TERM_PROGRAM names no terminal, each variable
        // still names its own.
        let theirs = [
            Terminal::Ghostty,
            Terminal::Warp,
            Terminal::Iterm2,
            Terminal::Wezterm,
        ];
        for (stray, named) in strays.into_iter().zip(theirs) {
            let d = detect(&env(&[("TERM_PROGRAM", "tmux"), stray]), None).unwrap();
            assert_eq!(d.terminal, named);
            let family = &stray.0[..=stray.0.find('_').unwrap()];
            assert!(
                d.reason.starts_with(family) && !d.reason.contains("TERM_PROGRAM="),
                "{stray:?}: {}",
                d.reason
            );
        }
        // kitty sets no TERM_PROGRAM and keeps the one it was started with.
        let kitty_from_iterm2 = [
            ("TERM_PROGRAM", "iTerm.app"),
            ("ITERM_SESSION_ID", "w0t0p0:ABC"),
            ("KITTY_WINDOW_ID", "1"),
        ];
        assert_eq!(terminal(&kitty_from_iterm2), Terminal::Kitty);
    }

    #[test]
    fn a_leftover_variable_names_no_terminal_whose_term_program_tiles_does_not_know() {
        // Zed opened from Ghostty, Hyper and Tabby from iTerm2: each sets a
        // TERM_PROGRAM of its own and keeps the shell's leftover. It is left
        // unknown, to be drawn by what it answers, not named by the leftover.
        let ghostty = ("GHOSTTY_RESOURCES_DIR", "/g");
        let iterm2 = ("ITERM_SESSION_ID", "w0t0p0:ABC");
        let wezterm = ("WEZTERM_PANE", "0");
        let warp = ("WARP_SESSION_ID", "w");
        for (program, stray) in [
            ("zed", ghostty),
            ("Hyper", iterm2),
            ("Tabby", iterm2),
            ("zed", wezterm),
            ("zed", warp),
        ] {
            let d = detect(
                &env(&[("TERM_PROGRAM", program), ("TERM", "xterm-256color"), stray]),
                None,
            )
            .unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer),
                (Terminal::Unknown, None),
                "TERM_PROGRAM={program}, {}: {}",
                stray.0,
                d.reason
            );
        }
        // With no TERM_PROGRAM, or the one a multiplexer set in its panes,
        // the leftover still names the terminal it came from.
        let named = [
            (ghostty, Terminal::Ghostty),
            (iterm2, Terminal::Iterm2),
            (wezterm, Terminal::Wezterm),
            (warp, Terminal::Warp),
        ];
        for (stray, terminal) in named {
            let alone = detect(&env(&[("TERM", "xterm-256color"), stray]), None).unwrap();
            assert_eq!(alone.terminal, terminal, "{}: {}", stray.0, alone.reason);
            let tmux = detect(&env(&[("TERM_PROGRAM", "tmux"), stray]), None).unwrap();
            assert_eq!(
                (tmux.terminal, tmux.multiplexer),
                (terminal, Some(Multiplexer::Tmux)),
                "tmux, {}: {}",
                stray.0,
                tmux.reason
            );
        }
        let in_tmux = detect(&env(&[("TERM_PROGRAM", "tmux"), ghostty]), None).unwrap();
        assert!(
            in_tmux.reason.starts_with("GHOSTTY_RESOURCES_DIR"),
            "{}",
            in_tmux.reason
        );
    }

    #[test]
    fn tmux_inside_rex_stays_on_text() {
        // tmux rewrites TERM_PROGRAM and TERM and inherits REX_*.
        let rewritten = [
            ("TERM_PROGRAM", "tmux"),
            ("TERM", "tmux-256color"),
            ("TMUX", "/t,1,0"),
            ("REX_SESSION", "s"),
        ];
        let d = detect(&env(&rewritten), None).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Unknown, Some(Multiplexer::Tmux), Route::Text)
        );
        let kept = [("TERM_PROGRAM", "rex"), ("TMUX", "/t,1,0")];
        let d = detect(&env(&kept), None).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Rex, Some(Multiplexer::Tmux), Route::Text)
        );
    }

    #[test]
    fn herdr_inside_rex_stays_on_precut() {
        // herdr rewrites TERM_PROGRAM and inherits REX_*, which name Rex
        // behind it (ADR-236).
        let rewritten = [
            ("TERM_PROGRAM", "herdr"),
            ("TERM", "xterm-256color"),
            ("REX_SESSION", "s"),
        ];
        let d = detect(&env(&rewritten), None).unwrap();
        assert_eq!(
            (d.terminal, d.multiplexer, d.route),
            (Terminal::Rex, Some(Multiplexer::Herdr), Route::KittyPrecut)
        );
        for kept in [
            [("TERM_PROGRAM", "herdr"), ("TERM", "xterm-rex")],
            [("TERM_PROGRAM", "rex"), ("HERDR_PANE_ID", "p1")],
        ] {
            let d = detect(&env(&kept), None).unwrap();
            assert_eq!(
                (d.terminal, d.multiplexer, d.route),
                (Terminal::Rex, Some(Multiplexer::Herdr), Route::KittyPrecut)
            );
        }
    }

    #[test]
    fn an_xtversion_reply_names_rex_where_the_environment_does_not() {
        let bytes = b"\x1b_Gi=31;OK\x1b\\\x1bP>|rex 0.0.1793047680-g2db882\x1b\\\x1b[?62;22c";
        let r = Replies::parse(bytes);
        let over_ssh = [("TERM", "xterm-256color")];
        let d = detect(&env(&over_ssh), Some(&r)).unwrap();
        assert_eq!((d.terminal, d.route), (Terminal::Rex, Route::KittyPrecut));
        assert_eq!(d.reason, "XTVERSION reply");
        // Named, Rex keeps its route when it never answers the kitty query.
        let r = Replies::parse(b"\x1bP>|rex 0.0.1\x1b\\\x1b[?62;22c");
        assert_eq!(
            detect(&env(&over_ssh), Some(&r)).unwrap().route,
            Route::KittyPrecut
        );
        for other in [
            b"\x1bP>|rexx 1.0\x1b\\".as_slice(),
            b"\x1bP>|rex\x1b\\",
            b"\x1bP>|rex-term 1.0\x1b\\",
        ] {
            let r = Replies::parse(other);
            assert_eq!(
                detect(&env(&over_ssh), Some(&r)).unwrap().terminal,
                Terminal::Unknown,
                "{other:?}"
            );
        }
    }

    #[test]
    fn the_questions_without_graphics_are_the_rest_of_all_of_them() {
        let all = format!("{}{}", crate::kitty::QUERY, super::QUERIES_NO_GRAPHICS);
        assert_eq!(super::QUERIES, all);
        // Terminal.app's are those but the three XTGETTCAP questions, in order.
        let mut dcs = super::QUERIES_NO_GRAPHICS.to_string();
        for q in [
            "\x1bP+q6b697474792d71756572792d6470695f78\x1b\\",
            "\x1bP+q6b697474792d71756572792d6f735f6e616d65\x1b\\",
            "\x1bP+q6b697474792d71756572792d666f6e745f73697a65\x1b\\",
        ] {
            assert_eq!(dcs.matches(q).count(), 1, "{q:?}");
            dcs = dcs.replace(q, "");
        }
        assert_eq!(super::QUERIES_NO_DCS, dcs);
        assert!(
            !super::QUERIES_NO_DCS.contains("\x1bP") && !super::QUERIES_NO_DCS.contains("\x1b_")
        );
    }

    fn plain(pairs: &[(&str, &str)]) -> Option<&'static str> {
        super::plain(&env(pairs)).map(|p| p.name)
    }

    #[test]
    fn each_plain_terminal_is_named_before_it_is_asked() {
        let apple = ("TERM_PROGRAM", "Apple_Terminal");
        let named: [(&[(&str, &str)], &str); 12] = [
            (&[apple, ("TERM", "xterm-256color")], "Terminal.app"),
            (&[apple], "Terminal.app"),
            // Terminal.app opened from Warp keeps WARP_*, and its own
            // TERM_PROGRAM names it.
            (
                &[apple, ("WARP_SESSION_ID", "w"), ("HERDR_PANE_ID", "p1")],
                "Terminal.app",
            ),
            (&[("TILES_TERMINAL", "apple-terminal")], "Terminal.app"),
            (&[("TERM_PROGRAM", "tmux"), ("TERM", "dumb")], "tmux"),
            (&[("KITTY_WINDOW_ID", "1"), ("TMUX", "/t,1,0")], "tmux"),
            (&[("TILES_TERMINAL", "kitty"), ("TMUX", "/t,1,0")], "tmux"),
            (&[("TERM", "screen")], "GNU screen"),
            (&[("STY", "1.a"), ("KITTY_WINDOW_ID", "1")], "GNU screen"),
            (&[("TERM", "alacritty")], "Alacritty"),
            (&[("VTE_VERSION", "7600")], "a VTE terminal"),
            (&[("TERM", "linux")], "the Linux console"),
        ];
        for (pairs, name) in named {
            assert_eq!(plain(pairs), Some(name), "{pairs:?}");
        }
        assert_eq!(super::questions(&env(&[apple])), super::QUERIES_NO_DCS);
        assert_eq!(
            super::questions(&env(&[("STY", "1.a")])),
            super::QUERIES_NO_DCS
        );
        assert_eq!(
            super::questions(&env(&[("TMUX", "/t,1,0")])),
            super::QUERIES_NO_DCS
        );
        // GNU screen started from a tmux shell keeps its TMUX and is named
        // tmux, so tmux's list is what screen writes out.
        assert_eq!(
            super::questions(&env(&[
                ("TERM", "screen.xterm-256color"),
                ("STY", "1.a"),
                ("TMUX", "/t,1,0"),
            ])),
            super::QUERIES_NO_DCS
        );
    }

    #[test]
    fn a_terminal_not_named_plain_is_asked_everything() {
        let apple = ("TERM_PROGRAM", "Apple_Terminal");
        let asked: [&[(&str, &str)]; 15] = [
            &[],
            &[("TERM", "xterm-256color")],
            &[("TERM", "dumb")],
            &[apple, ("KITTY_WINDOW_ID", "1")],
            &[apple, ("TERM", "xterm-256color"), ("KITTY_WINDOW_ID", "1")],
            &[apple, ("TILES_TERMINAL", "no-such")],
            &[("TERM", "linux"), ("TILES_TERMINAL", "unknown")],
            &[apple, ("TERM", "xterm-kitty")],
            &[apple, ("TERM", "xterm-ghostty")],
            &[apple, ("TERM", "xterm-rex")],
            &[apple, ("TILES_TERMINAL", "unknown")],
            &[("TERM", "dumb"), ("TILES_TERMINAL", "kitty")],
            &[("TERM", "linux"), ("KITTY_WINDOW_ID", "1")],
            &[("TERM_PROGRAM", "herdr"), ("TMUX", "/t,1,0")],
            &[("TERM", "xterm"), ("XTERM_VERSION", "XTerm(390)")],
        ];
        for pairs in asked {
            assert_eq!(plain(pairs), None, "{pairs:?}");
            assert_eq!(super::questions(&env(pairs)), super::QUERIES);
        }
    }

    /// Nothing is lost by not asking: over every mix of the variables that
    /// name a terminal, a plain one is detected the same whatever it would
    /// have answered. `TERM` values that can belong to no other terminal
    /// are left out: an answer there is not possible.
    #[test]
    fn a_plain_terminal_is_detected_the_same_without_the_question() {
        let yes = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62c");
        let no = Replies::parse(b"\x1b[?62c");
        let choices: [(&str, &[&str]); 9] = [
            (
                "TERM",
                &[
                    "",
                    "xterm-256color",
                    "xterm-kitty",
                    "tmux",
                    "screen",
                    "alacritty",
                    "xterm-ghostty",
                    "foot",
                    "xterm-rex",
                ],
            ),
            (
                "TERM_PROGRAM",
                &[
                    "",
                    "Apple_Terminal",
                    "tmux",
                    "herdr",
                    "WarpTerminal",
                    "rex",
                    "iTerm.app",
                    "WezTerm",
                    "vscode",
                ],
            ),
            ("TMUX", &["", "/t,1,0"]),
            ("STY", &["", "1.a"]),
            ("HERDR_PANE_ID", &["", "p1"]),
            ("KITTY_WINDOW_ID", &["", "1"]),
            ("VTE_VERSION", &["", "7600"]),
            (
                "TILES_TERMINAL",
                &["", "unknown", "apple-terminal", "kitty"],
            ),
            ("TILES_ROUTE", &["", "kitty-precut"]),
        ];
        let total: usize = choices.iter().map(|(_, v)| v.len()).product();
        let mut plain_seen = 0;
        for case in 0..total {
            let mut rest = case;
            let pairs = choices.map(|(k, v)| {
                let pick = v[rest % v.len()];
                rest /= v.len();
                (k, pick)
            });
            let env = env(&pairs);
            if super::plain(&env).is_some() {
                plain_seen += 1;
                let found = |r| detect(&env, Some(r)).map(|d| (d.terminal, d.multiplexer, d.route));
                assert_eq!(found(&yes), found(&no), "{pairs:?}");
            }
        }
        assert!(plain_seen > 1000 && plain_seen < total, "{plain_seen}");
    }

    #[test]
    fn replies_carry_cell_size_and_background() {
        let r = Replies::parse(b"\x1b[6;36;18t\x1b]11;rgb:ffff/fafa/f0f0\x1b\\\x1b[?62c");
        assert_eq!(r.cell_px, Some((18, 36)));
        assert_eq!(r.background, Some((255, 250, 240)));
        assert_eq!(r.light_background(), Some(true));
        let r = Replies::parse(b"\x1b]11;rgb:1e1e/1e1e/2e2e\x07\x1b[6;0;9t");
        assert_eq!(r.light_background(), Some(false));
        assert_eq!(r.cell_px, None);
    }

    #[test]
    fn a_cell_size_comes_from_the_reply_then_the_window_read_as_points_in_warp() {
        use super::{CellSource, cell_px};
        let kitty = cell_px(Terminal::Kitty, Some((18, 36)), Some((9, 18)), 2.0);
        assert_eq!(
            kitty,
            Some(((18, 36), CellSource::Reply)),
            "kitty as before"
        );
        let device = cell_px(Terminal::Ghostty, None, Some((16, 32)), 2.0);
        assert_eq!(device, Some(((16, 32), CellSource::WindowSize)));
        // Warp's window size is in points at every font: 8x16 at its default
        // font, 10x20 at a 16 pt font, which no threshold tells from pixels.
        let warp = cell_px(Terminal::Warp, None, Some((8, 16)), 2.0);
        assert_eq!(warp, Some(((16, 32), CellSource::WindowPoints)));
        let warp = cell_px(Terminal::Warp, None, Some((10, 20)), 2.0);
        assert_eq!(warp, Some(((20, 40), CellSource::WindowPoints)));
        // Elsewhere only a cell too short for any font was reported in points.
        let short = cell_px(Terminal::Wezterm, None, Some((8, 16)), 2.0);
        assert_eq!(short, Some(((16, 32), CellSource::WindowPoints)));
        let tall = cell_px(Terminal::Wezterm, None, Some((10, 20)), 2.0);
        assert_eq!(tall, Some(((10, 20), CellSource::WindowSize)));
        assert_eq!(cell_px(Terminal::Warp, None, None, 2.0), None);
        assert_eq!(cell_px(Terminal::Wezterm, None, None, 2.0), None);
        assert_eq!(
            cell_px(Terminal::Warp, Some((0, 9)), Some((0, 0)), 2.0),
            None
        );
    }

    /// VS Code's xterm.js answers `CSI 16 t` and reports its window in CSS
    /// pixels: 7x14 for a cell of 14x28 device px on a 2x Mac (the owner's
    /// laptop measured 14.4x27.5). Read as device px, a card was laid out
    /// at half its width and the terminal stretched it over twice the rows.
    #[test]
    fn vs_code_s_cell_reply_in_css_pixels_is_read_at_the_scale() {
        use super::{CellSource, cell_px};
        let at = |reply, window, scale| cell_px(Terminal::Vscode, reply, window, scale);
        let two = Some(((14, 28), CellSource::ReplyCss));
        assert_eq!(at(Some((7, 14)), Some((7, 14)), 2.0), two);
        assert_eq!(at(Some((7, 14)), None, 2.0), two);
        // At any font: a cell tall enough to pass for device pixels is not.
        assert_eq!(
            at(Some((12, 24)), Some((12, 24)), 2.0),
            Some(((24, 48), CellSource::ReplyCss))
        );
        assert_eq!(
            at(Some((8, 17)), Some((8, 17)), 1.0),
            Some(((8, 17), CellSource::ReplyCss))
        );
        assert_eq!(
            at(None, Some((12, 24)), 2.0),
            Some(((24, 48), CellSource::WindowPoints))
        );
        // Every other terminal reads the same reply as before.
        for t in Terminal::ALL.into_iter().filter(|t| *t != Terminal::Vscode) {
            assert_eq!(
                cell_px(t, Some((12, 24)), Some((12, 24)), 2.0),
                Some(((12, 24), CellSource::Reply)),
                "{t:?}"
            );
        }
    }

    #[test]
    fn iterm2_answers_its_cell_in_points_and_its_window_in_device_pixels() {
        use super::{CellSource, cell_px};
        // Live iTerm2 3.7.9 on a Retina Mac (the Mac pass on 52dd94fd, 4.1):
        // `CSI 16 t` gave a 7 by 13 point cell, while its window was 1680 by
        // 1040 device px over 120 columns and 40 rows, 14 by 26 a cell.
        let r = Replies::parse(b"\x1b[6;13;7t");
        assert_eq!(r.cell_px, Some((7, 13)), "the reply as it was given");
        let window = Some((1680 / 120, 1040 / 40));
        for terminal in [Terminal::Iterm2, Terminal::Unknown] {
            assert_eq!(
                cell_px(terminal, r.cell_px, window, 2.0),
                Some(((14, 26), CellSource::ReplyPoints)),
                "{terminal:?}: drawn for the device pixels, not the points"
            );
        }
        // Points at a backing scale of 3, and a larger font whose point cell
        // is not a whole number (iTerm2 answers it rounded): the window's own
        // cell stands.
        assert_eq!(
            cell_px(Terminal::Iterm2, Some((7, 13)), Some((21, 39)), 2.0).map(|(c, _)| c),
            Some((21, 39))
        );
        assert_eq!(
            cell_px(Terminal::Iterm2, Some((8, 17)), Some((17, 33)), 2.0).map(|(c, _)| c),
            Some((17, 33))
        );
    }

    #[test]
    fn a_reply_in_device_pixels_stands_whatever_the_window_says() {
        use super::{CellSource, cell_px};
        // The first rounds recorded from real terminals (kitty, WezTerm,
        // Konsole and foot under Xvfb or weston, Ghostty 1.4.0 on the Retina
        // Mac): each answers its cell in device pixels, the same cell its
        // window gives.
        for (name, bytes, terminal) in [
            (
                "kitty 0.32.2",
                &b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;c"[..],
                Terminal::Kitty,
            ),
            (
                "kitty 0.51.1",
                b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;52;c",
                Terminal::Kitty,
            ),
            (
                "WezTerm 20240203",
                b"\x1b_Gi=31;OK\x1b\\\x1bP>|WezTerm 20240203-110809-5046fc22\x1b\\\x1b[6;16;8t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?65;4;6;18;22c",
                Terminal::Wezterm,
            ),
            (
                "Konsole 23.08.5",
                b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;1;4c",
                Terminal::Unknown,
            ),
            (
                "foot 1.16.2",
                b"\x1bP>|foot(1.16.2)\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;4;22c",
                Terminal::Foot,
            ),
            ("Ghostty 1.4.0", b"\x1b[6;29;13t", Terminal::Ghostty),
        ] {
            let reply = Replies::parse(bytes).cell_px;
            let cell = reply.unwrap();
            for window in [Some(cell), None, Some((cell.0 + 1, cell.1 + 1))] {
                assert_eq!(
                    cell_px(terminal, reply, window, 2.0),
                    Some((cell, CellSource::Reply)),
                    "{name}, window {window:?}"
                );
            }
        }
        // iTerm2 on a display of scale 1 answers points that are pixels.
        assert_eq!(
            cell_px(Terminal::Iterm2, Some((7, 15)), Some((7, 15)), 2.0),
            Some(((7, 15), CellSource::Reply))
        );
        // Without its window's pixels, iTerm2's reply is taken as it is.
        assert_eq!(
            cell_px(Terminal::Iterm2, Some((7, 13)), None, 2.0),
            Some(((7, 13), CellSource::Reply))
        );
        // A window larger one way only, or more than four times either way,
        // is not a cell the reply gave in points.
        for window in [(14, 13), (7, 26), (29, 53)] {
            assert_eq!(
                cell_px(Terminal::Iterm2, Some((7, 13)), Some(window), 2.0),
                Some(((7, 13), CellSource::Reply)),
                "{window:?}"
            );
        }
    }

    #[test]
    fn background_reads_two_and_four_digit_channels() {
        let r = Replies::parse(b"\x1b]11;rgb:ff/fa/f0\x1b\\");
        assert_eq!(r.background, Some((255, 250, 240)));
        let r = Replies::parse(b"\x1b]11;rgb:12ab/34cd/56ef\x07");
        assert_eq!(r.background, Some((0x12, 0x34, 0x56)));
    }

    #[test]
    fn a_short_or_split_background_reply_is_no_background() {
        for reply in [
            b"\x1b]11;rgb:".as_slice(),
            b"\x1b]11;rgb:f",
            b"\x1b]11;rgb:ff",
            b"\x1b]11;rgb:ff/ff/f",
            b"\x1b]11;rgb:\xe2\x80",
        ] {
            assert_eq!(Replies::parse(reply).background, None, "{reply:?}");
        }
    }

    #[test]
    fn replies_ignore_noise_and_errors() {
        let r = Replies::parse(b"abc\x1b_Gi=31;ENOTSUPPORTED\x1b\\");
        assert!(!r.kitty_graphics && !r.complete);
        let r = Replies::parse(b"\x1bP>|evil\x1b]52;c;x\x07\x1b\\\x1b[?1;2c");
        assert!(!r.xtversion.unwrap().contains('\x1b'));
        assert!(r.complete && !r.sixel);
    }

    #[test]
    fn the_first_round_asks_what_proves_the_display_s_scale_before_da1() {
        use super::QUERIES;
        // kitty's XTGETTCAP keys (kitty-query-dpi_x, -os_name, -font_size)
        // and iTerm2's ReportCellSize, which WezTerm and Konsole answer too:
        // the only answers that tell a 1x display from a 2x one.
        let hex = |s: &str| {
            use std::fmt::Write as _;
            s.bytes().fold(String::new(), |mut out, b| {
                let _ = write!(out, "{b:02x}");
                out
            })
        };
        let da1 = QUERIES.find("\x1b[c").unwrap();
        for key in ["dpi_x", "os_name", "font_size"] {
            let q = format!("\x1bP+q{}\x1b\\", hex(&format!("kitty-query-{key}")));
            assert!(
                QUERIES.find(&q).is_some_and(|at| at < da1),
                "{key} is asked before DA1"
            );
        }
        assert!(
            QUERIES
                .find("\x1b]1337;ReportCellSize\x1b\\")
                .is_some_and(|at| at < da1)
        );
        assert!(QUERIES.ends_with("\x1b[c"), "DA1 stays last");
    }

    /// First rounds recorded at 11 pt (the probe of ADR-108): under
    /// Xvfb at 96 dpi, and foot and kitty on Wayland in weston at `--scale`
    /// 1 or 2; the window's cell is `TIOCGWINSZ` over rows and columns.
    const KITTY_X11: &[u8] = b"\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;18;9t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";
    const KITTY_51_X11: &[u8] = b"\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;18;9t\x1bP1+r6b697474792d71756572792d6470695f78=3936\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;52;c";
    const WEZTERM_X11: &[u8] = b"\x1bP>|WezTerm 20240203-110809-5046fc22\x1b\\\x1b[6;16;8t\x1bP0+r6B697474792D71756572792D6470695F78\x1b\\\x1bP0+r6B697474792D71756572792D6F735F6E616D65\x1b\\\x1bP0+r6B697474792D71756572792D666F6E745F73697A65\x1b\\\x1b]1337;ReportCellSize=12.0;6.0;1.3\x1b\\\x1b[?65;4;6;18;22c";
    const KONSOLE_X11: &[u8] = b"\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]1337;ReportCellSize=18.0;9.0;1.0\x07\x1b[?62;1;4c";
    const FOOT: &[u8] = b"\x1bP>|foot(1.16.2)\x1b\\\x1b[6;18;9t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP0+r6b697474792d71756572792d666f6e745f73697a65\x1b\\\x1b[?62;4;22c";
    const KITTY_WAYLAND_2X: &[u8] = b"\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";
    const KITTY_51_WAYLAND_2X: &[u8] = b"\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;36;18t\x1bP1+r6b697474792d71756572792d6470695f78=313932\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;52;c";

    #[test]
    fn the_scale_is_what_the_terminal_proves() {
        use super::{ScaleSource, scale};
        let at = |terminal, answers: &[u8], window| {
            scale(terminal, Some(&Replies::parse(answers)), Some(window))
        };
        let kitty = Terminal::Kitty;
        assert_eq!(
            at(kitty, KITTY_X11, (9, 18)),
            Some((1.0, ScaleSource::FontSize))
        );
        assert_eq!(
            at(kitty, KITTY_51_X11, (9, 18)),
            Some((1.0, ScaleSource::Dpi))
        );
        let wez = Terminal::Wezterm;
        assert_eq!(
            at(wez, WEZTERM_X11, (8, 16)),
            Some((1.0, ScaleSource::CellReport))
        );
        let unknown = Terminal::Unknown;
        assert_eq!(
            at(unknown, KONSOLE_X11, (9, 18)),
            Some((1.0, ScaleSource::CellReport))
        );
        let foot = Terminal::Foot;
        assert_eq!(
            at(foot, FOOT, (9, 18)),
            Some((1.0, ScaleSource::ReplyIsWindow))
        );
        // The same displays at 2x.
        assert_eq!(
            at(kitty, KITTY_WAYLAND_2X, (18, 36)),
            Some((2.0, ScaleSource::FontSize))
        );
        assert_eq!(
            at(kitty, KITTY_51_WAYLAND_2X, (18, 36)),
            Some((2.0, ScaleSource::Dpi))
        );
        assert_eq!(
            at(foot, FOOT, (18, 35)),
            Some((2.0, ScaleSource::ReplyPoints))
        );
        let iterm = b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[6;13;7t\x1b[?62;4c";
        let iterm2 = Terminal::Iterm2;
        assert_eq!(
            at(iterm2, iterm, (14, 26)),
            Some((2.0, ScaleSource::ReplyPoints))
        );
        assert_eq!(
            at(iterm2, iterm, (7, 13)),
            None,
            "no 1x iTerm2 was recorded"
        );
        let iterm_1x = b"\x1b[6;13;7t\x1b]1337;ReportCellSize=13.0;7.0;1.0\x1b\\\x1b[?62;4c";
        assert_eq!(
            at(iterm2, iterm_1x, (7, 13)),
            Some((1.0, ScaleSource::CellReport))
        );
        // WezTerm's points are a 72nd of an inch: 2.7 a point is 192 dpi.
        let wez2 = b"\x1b[6;32;16t\x1b]1337;ReportCellSize=12.0;6.0;2.7\x1b\\\x1b[?65c";
        assert_eq!(
            at(wez, wez2, (16, 32)),
            Some((2.0, ScaleSource::CellReport))
        );
        // kitty on a Mac counts 72 dots an inch to 1x.
        let mac = b"\x1bP1+r6b697474792d71756572792d6470695f78=313434\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6d61636f73\x1b\\\x1b[?62c";
        assert_eq!(at(kitty, mac, (16, 32)), Some((2.0, ScaleSource::Dpi)));
    }

    #[test]
    fn a_terminal_that_proves_no_scale_leaves_the_server_s() {
        use super::scale;
        // Ghostty 1.4.0 on a Retina Mac, and kitty, WezTerm and Ghostty
        // answering CSI 16 t in device pixels: a reply equal to the window
        // proves nothing there.
        let ghostty = Replies::parse(b"\x1b[6;29;13t\x1b[?62;22c");
        assert_eq!(
            scale(Terminal::Ghostty, Some(&ghostty), Some((13, 29))),
            None
        );
        let plain = Replies::parse(b"\x1b[6;18;9t\x1b[?62c");
        for t in [
            Terminal::Kitty,
            Terminal::Wezterm,
            Terminal::Ghostty,
            Terminal::Unknown,
        ] {
            assert_eq!(scale(t, Some(&plain), Some((9, 18))), None, "{t:?}");
        }
        assert_eq!(scale(Terminal::Foot, None, Some((9, 18))), None);
        assert_eq!(scale(Terminal::Foot, Some(&plain), None), None);
        // Nonsense answers prove nothing either.
        for bad in [
            &b"\x1bP1+r6b697474792d71756572792d6470695f78=3130303030\x1b\\\x1b[?62c"[..],
            b"\x1bP1+r6b697474792d71756572792d6470695f78=2d3936\x1b\\\x1b[?62c",
            b"\x1bP1+r6b697474792d71756572792d6470695f78=7a7a\x1b\\\x1b[?62c",
            b"\x1b]1337;ReportCellSize=12.0;6.0\x1b\\\x1b[?62c",
            b"\x1b]1337;ReportCellSize=12;6;NaN\x07\x1b[?62c",
            b"\x1b]1337;ReportCellSize=12;6;9\x07\x1b[?62c",
            b"\x1bP1+r6b697474792d71756572792d6470695f78=39\x1b]52;c;x\x07\x1b[?62c",
        ] {
            let r = Replies::parse(bad);
            assert_eq!(scale(Terminal::Unknown, Some(&r), None), None, "{bad:?}");
        }
    }

    #[test]
    fn kitty_s_answers_are_read_from_hex() {
        let r = Replies::parse(KITTY_51_X11);
        assert_eq!(
            (r.dpi, r.os_name.as_deref(), r.font_tenths),
            (Some(96), Some("linux"), Some(110))
        );
        assert!(r.complete);
        let r = Replies::parse(KITTY_X11);
        assert_eq!(
            (r.dpi, r.font_tenths),
            (None, Some(110)),
            "0+r is no answer"
        );
        let r = Replies::parse(WEZTERM_X11);
        assert_eq!(
            (r.px_per_point_tenths, r.cell_px),
            (Some(13), Some((8, 16)))
        );
    }

    #[test]
    fn the_keys_typed_among_the_answers_are_kept_in_order() {
        let answers = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\
            \x1b]11;rgb:1010/1414/1818\x1b\\\x1bP0+r6b69\x1b\\\
            \x1bP1+r6b69=3131\x1b\\\x1b]1337;ReportCellSize=17.0;8.0;2.0\x07\x1b[?62;c";
        assert_eq!(super::typed(answers, super::Wait::First), b"");
        let mut mixed = b"a".to_vec();
        mixed.extend_from_slice(&answers[..31]);
        mixed.extend_from_slice(b"\x1b[A");
        mixed.extend_from_slice(&answers[31..]);
        mixed.extend_from_slice(b"b\r\x1bb");
        assert_eq!(super::typed(&mixed, super::Wait::First), b"a\x1b[Ab\r\x1bb");
        // An answer cut where the wait ended stays with the keys.
        assert_eq!(
            super::typed(b"x\x1bP>|kit", super::Wait::First),
            b"x\x1bP>|kit"
        );
        assert_eq!(
            super::typed(b"x\x1b[6;36", super::Wait::First),
            b"x\x1b[6;36"
        );
        assert_eq!(super::typed(b"x\x1b", super::Wait::First), b"x\x1b");
        // Keys that only look like an answer's start are keys.
        assert_eq!(
            super::typed(b"\x1b[6;5~\x1b[?", super::Wait::First),
            b"\x1b[6;5~\x1b[?"
        );
    }

    #[test]
    fn what_came_before_the_questions_keeps_its_keys_and_drops_its_answers() {
        // An earlier command's late device attributes reply, between keys
        // typed ahead (ADR-149).
        let ahead = b"ab\x1b[?64;1;2;4;6;17;18;21;22;52cc\x1b_Gi=31;OK\x1b\\d";
        assert_eq!(super::typed_ahead(ahead), (b"abcd".to_vec(), Vec::new()));
        // A piece cut by the end is handed on to the read, not kept as keys.
        for (bytes, cut) in [
            (&b"x\x1b"[..], &b"\x1b"[..]),
            (b"x\x1b[", b"\x1b["),
            (b"x\x1b[?64;1", b"\x1b[?64;1"),
            (b"x\x1bP>|iTe", b"\x1bP>|iTe"),
        ] {
            assert_eq!(super::typed_ahead(bytes), (b"x".to_vec(), cut.to_vec()));
        }
    }

    #[test]
    fn a_device_attributes_reply_before_any_other_answer_leads() {
        let da1 = b"\x1b[?64;1;2;4;6;17;18;21;22;52c";
        let mut stale = b"k".to_vec();
        stale.extend_from_slice(da1);
        assert_eq!(
            super::leading_device_attributes(&stale),
            Some(1..1 + da1.len())
        );
        assert!(!super::answered_from(&stale, 1 + da1.len()));
        // A key after it is no answer; this round's first answer is.
        stale.extend_from_slice(b"z\x1b_Gi=31;");
        assert!(!super::answered_from(&stale, 1 + da1.len()));
        stale.extend_from_slice(b"OK\x1b\\");
        assert!(super::answered_from(&stale, 1 + da1.len()));
        // DA1 after another answer, or after a cut one, does not lead.
        assert_eq!(
            super::leading_device_attributes(b"\x1b[6;18;9t\x1b[?62c"),
            None
        );
        assert_eq!(super::leading_device_attributes(b"\x1bP>|kit"), None);
        assert_eq!(super::leading_device_attributes(b"ab"), None);
        // An arrow key that looks like CSI is a key.
        assert_eq!(
            super::leading_device_attributes(b"\x1b[A\x1b[?62c"),
            Some(3..9)
        );
    }

    /// A read that ends inside what starts as an answer to Tiles' questions
    /// keeps those bytes among the keys, where they are, in both waits: they
    /// may be a key pressed last, and an answer's rest comes after them.
    #[test]
    fn an_answer_cut_by_either_waits_end_stays_with_the_keys() {
        use super::Wait::{First, Live};
        for read in [
            &b"x\x1bP>|kit"[..],
            b"x\x1b[6;36",
            b"x\x1b]11;rgb:0",
            b"x\x1b_Gi=31",
            b"x\x1b[?64;1",
            b"x\x1b",
        ] {
            for wait in [First, Live] {
                assert_eq!(super::typed(read, wait), read, "{read:?} {wait:?}");
            }
        }
        // Whole answers before the cut one are still taken out.
        for wait in [First, Live] {
            assert_eq!(
                super::typed(b"a\x1b[6;36;18tb\x1b[6;3", wait),
                b"ab\x1b[6;3",
                "{wait:?}"
            );
        }
    }

    #[test]
    fn the_shared_filter_keeps_a_cut_answer_in_both_waits() {
        assert_eq!(
            super::typed(b"x\x1bP>|kit", super::Wait::First),
            b"x\x1bP>|kit"
        );
        assert_eq!(
            super::typed(b"x\x1bP>|kit", super::Wait::Live),
            b"x\x1bP>|kit"
        );
    }

    #[test]
    fn the_first_wait_takes_out_only_the_answers_to_its_own_questions() {
        use super::Wait::{First, Live};
        // Answers to questions the first wait does not ask, which the live
        // router takes as Tiles': kitty's keyboard flags (`CSI ? flags u`),
        // DECRPM (`CSI ? Ps ; Pm $ y`), DA2 (`CSI > Pp ; Pv ; Pc c`), an
        // OSC 10 colour, and DECRQSS (`DCS 1 $ r … ST`).
        for answer in [
            &b"\x1b[?1u"[..],
            b"\x1b[?2026;2$y",
            b"\x1b[>1;4000;32c",
            b"\x1b]10;rgb:ffff/ffff/ffff\x07",
            b"\x1bP1$r0m\x1b\\",
        ] {
            let read = [&b"a"[..], answer, b"b"].concat();
            assert_eq!(super::typed(&read, First), read, "{answer:?}");
            assert_eq!(super::typed(&read, Live), b"ab", "{answer:?}");
        }
        // A status report is the agent's, as a key is, in both.
        for status in [&b"\x1b[0n"[..], b"\x1b[?997;1n"] {
            for wait in [First, Live] {
                assert_eq!(super::typed(status, wait), status, "{wait:?}");
            }
        }
        // Cut by the end, an answer to other questions stays with the
        // keys in both waits, as one to Tiles' own does.
        for cut in [&b"\x1b[?2026;2$"[..], b"\x1b[>1;40", b"\x1b]10;rgb:ff"] {
            let read = [&b"x"[..], cut].concat();
            for wait in [First, Live] {
                assert_eq!(super::typed(&read, wait), read, "{cut:?} {wait:?}");
            }
        }
    }

    #[test]
    fn alt_and_a_string_s_introducer_then_keys_stay_keys_in_the_first_wait() {
        use super::Wait::{First, Live};
        // readline's yank-last-arg (`M-_`) and `ls` Enter, and Alt-Shift-P
        // and `a`, typed as a wait that nothing answered ends: no answer to
        // Tiles' questions starts so.
        for read in [&b"\x1b_ls\r"[..], b"\x1bPa", b"\x1b]a"] {
            for wait in [First, Live] {
                assert_eq!(super::typed(read, wait), read, "{read:?} {wait:?}");
            }
        }
        // The start of one of Tiles' answers is cut, and stays with the keys in both waits.
        for cut in [&b"\x1b]1"[..], b"\x1b_", b"\x1bP1+r6b", b"\x1b[?64;1"] {
            let read = [&b"x"[..], cut].concat();
            assert_eq!(super::typed(&read, First), read, "{cut:?}");
            assert_eq!(super::typed(&read, Live), read, "{cut:?}");
        }
        // A string runs to its first BEL or ST, whatever comes before it.
        assert_eq!(super::string_len(b"\x1b]a\x1b_Gi=31;OK\x1b\\"), Some(15));
        assert_eq!(super::string_len(b"\x1b^x\x07"), Some(4));
        assert_eq!(super::string_len(b"\x1b]a"), None);
    }

    #[test]
    fn alt_and_a_string_s_introducer_before_an_answer_stay_keys_in_the_first_wait() {
        use super::Wait::First;
        // readline's yank-last-arg (`M-_`), Alt-Shift-P, and Alt-] with
        // `ls` Enter, typed before kitty's answers: only the answers go.
        for (keys, answer) in [
            (&b"\x1b_"[..], &b"\x1b_Gi=31;OK\x1b\\"[..]),
            (b"\x1bP", b"\x1bP>|kitty(0.32.2)\x1b\\"),
            (b"\x1b]ls\r", b"\x1b]11;rgb:1010/1414/1818\x1b\\"),
        ] {
            let read = [keys, answer].concat();
            assert_eq!(super::typed(&read, First), keys, "{read:?}");
        }
        // `M-_` typed ahead is cut, and stays a key once the answer comes.
        let (keys, cut) = super::typed_ahead(b"x\x1b_");
        assert_eq!((&keys[..], &cut[..]), (&b"x"[..], &b"\x1b_"[..]));
        let read = [&cut[..], b"\x1b_Gi=31;OK\x1b\\"].concat();
        assert_eq!(super::typed(&read, First), b"\x1b_");
    }

    #[test]
    fn a_pm_string_is_read_whole_in_the_live_stream_and_byte_by_byte_first() {
        use super::Wait::{First, Live};
        // The router reads a PM to its first ST and gives it all to the
        // agent; the first wait finds kitty's answer inside it.
        let read = b"\x1b^x\x1b_Gi=31;OK\x1b\\";
        assert_eq!(super::typed(read, Live), read);
        assert_eq!(super::typed(read, First), b"\x1b^x");
    }

    #[test]
    fn device_attributes_after_a_cut_answer_do_not_lead() {
        // An OSC 11 answer the read ends inside comes before any DA1 after
        // it, which is then this round's.
        let read = b"\x1b]11;rgb:12\x1b[?62c";
        assert_eq!(super::leading_device_attributes(read), None);
        assert!(!super::answered_from(b"k\x1b]11;rgb:12\x1b[?62c", 1));
    }

    #[test]
    fn a_late_answer_to_another_question_does_not_stop_device_attributes_leading() {
        // An earlier command's late kitty keyboard flags and DA1 replies:
        // the flags answer none of this round's questions.
        let stale = b"\x1b[?1u\x1b[?62c";
        assert_eq!(super::leading_device_attributes(stale), Some(5..11));
        assert!(!super::answered_from(stale, 11));
        let mut read = stale.to_vec();
        read.extend_from_slice(b"\x1b[?0u");
        assert!(!super::answered_from(&read, 11));
        read.extend_from_slice(b"\x1b[6;18;9t");
        assert!(super::answered_from(&read, 11));
    }

    #[test]
    fn a_terminal_is_named_by_its_environment_or_its_xtversion() {
        assert!(super::names(&env(&[("KITTY_WINDOW_ID", "1")]), None));
        assert!(!super::names(&env(&[("TERM", "xterm-256color")]), None));
        let replies = Replies::parse(b"\x1bP>|WezTerm 20240203\x1b\\");
        assert!(super::names(&env(&[]), Some(&replies)));
        assert!(!super::names(&env(&[]), Some(&Replies::default())));
    }

    /// What [`super::Kept`] keeps of `reads`, each read by its wait in turn.
    fn kept(reads: &[(&[u8], super::Wait)]) -> super::Kept {
        let mut kept = super::Kept::default();
        for &(read, wait) in reads {
            kept.read(read, wait);
        }
        kept
    }

    #[test]
    fn kept_answers_alone_hold_no_key() {
        use super::Wait::{First, Live};
        // The person typed nothing in each: what stays is an answer cut by
        // the last wait's end, or nothing.
        for (reads, left) in [
            (&[][..], &b""[..]),
            (&[(&b"\x1b[?62;"[..], First)][..], &b"\x1b[?62;"[..]),
            // A lone Escape at the cut.
            (&[(&b"\x1b"[..], First)][..], &b"\x1b"[..]),
            (&[(&b"\x1bP>|kit"[..], First)][..], &b"\x1bP>|kit"[..]),
            (
                &[(&b"\x1b_Gi=31;OK\x1b\\\x1b[?62;"[..], First)][..],
                &b"\x1b[?62;"[..],
            ),
            // The second round reads the cut answer again with its rest.
            (
                &[(&b"\x1b[?62;"[..], First), (&b"4c"[..], Live)][..],
                &b""[..],
            ),
            (
                &[(&b"\x1b[?62;"[..], First), (&b""[..], Live)][..],
                &b"\x1b[?62;"[..],
            ),
            (
                &[(&b"\x1b[?62;"[..], First), (&b"4c\x1b[6;"[..], Live)][..],
                &b"\x1b[6;"[..],
            ),
        ] {
            let kept = kept(reads);
            assert!(!kept.held(), "{reads:?}");
            assert_eq!(kept.bytes(), left, "{reads:?}");
        }
    }

    #[test]
    fn keys_typed_around_a_cut_answer_are_held() {
        use super::Wait::{First, Live};
        for (reads, left) in [
            (&[(&b"l"[..], First)][..], &b"l"[..]),
            // Typed before the cut.
            (&[(&b"l\x1b[?62;"[..], First)][..], &b"l\x1b[?62;"[..]),
            // An Escape, and Alt and `[`, typed while Tiles waited, answers
            // after them: keys.
            (
                &[(&b"\x1b\x1b_Gi=31;OK\x1b\\"[..], First)][..],
                &b"\x1b"[..],
            ),
            (
                &[(&b"\x1b[\x1bP>|kitty(0.32.2)\x1b\\"[..], First)][..],
                &b"\x1b["[..],
            ),
            // Typed after the joined answer, and between two answers.
            (
                &[(&b"\x1b[?62;"[..], First), (&b"4cl"[..], Live)][..],
                &b"l"[..],
            ),
            (
                &[(&b"\x1b[?62;"[..], First), (&b"4cl\x1b[6;"[..], Live)][..],
                &b"l\x1b[6;"[..],
            ),
        ] {
            let kept = kept(reads);
            assert!(kept.held(), "{reads:?}");
            assert_eq!(kept.bytes(), left, "{reads:?}");
        }
        // Keys typed before Tiles asked count, whatever the wait kept after.
        let mut ahead = super::Kept::default();
        ahead.push(b"q");
        ahead.append(kept(&[(b"\x1b[?62;", First)]));
        assert!(ahead.held());
        assert_eq!(ahead.bytes(), b"q\x1b[?62;");
    }

    #[test]
    fn keys_typed_after_a_cut_that_is_no_answer_are_kept() {
        use super::Wait::{First, Live};
        // Alt and `]` or `_` pressed as the first wait ends, then keys typed
        // in the second round before its answer: no rest of a cut answer.
        for (reads, left) in [
            (
                &[
                    (&b"\x1b]"[..], First),
                    (&b"ab\x1b_Gi=31;OK\x1b\\"[..], Live),
                ][..],
                &b"\x1b]ab"[..],
            ),
            (
                &[
                    (&b"\x1b_"[..], First),
                    (&b"ab\x1b_Gi=31;OK\x1b\\"[..], Live),
                ][..],
                &b"\x1b_ab"[..],
            ),
        ] {
            let kept = kept(reads);
            assert!(kept.held(), "{reads:?}");
            assert_eq!(kept.bytes(), left, "{reads:?}");
        }
        // A cut answer's rest still makes it whole, in one read or two.
        for reads in [
            &[
                (&b"\x1b]11;rgb:12"[..], First),
                (&b"34/5678/9abc\x1b\\"[..], Live),
            ][..],
            &[(&b"\x1b_Gi=3"[..], First), (&b"1;OK\x1b\\"[..], Live)][..],
            &[
                (&b"\x1b[?62;"[..], First),
                (&b"4"[..], Live),
                (&b"c"[..], Live),
            ][..],
        ] {
            let kept = kept(reads);
            assert!(!kept.held(), "{reads:?}");
            assert_eq!(kept.bytes(), b"", "{reads:?}");
        }
    }
}
