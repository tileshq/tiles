//! Whether a harness in a terminal is composed, and by which sink.
//!
//! A refusal is never an error: the session keeps main's path (the painter,
//! the harness's own picture, or the text answer), and the reason goes to the
//! trace and the demo. A terminal Tiles does not know is composed by what it
//! answered, never by what it might be.

use crate::detect::{
    Detected, ENV_ROUTE, ENV_TERMINAL, Multiplexer, Replies, Route, Terminal, over_ssh,
    terminal_from_replies,
};

use super::facts::{Facts, QUERIES};

/// A picture protocol by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sink {
    /// Placeholder cells; kitty plays the entrance itself.
    PlaceholderKitty,
    /// Placeholder cells, each entrance step its own picture.
    PlaceholderSteps,
    /// Cut pictures placed at cells.
    Precut,
    /// Sixel.
    Sixel,
    /// No picture: the agent writes each card as text, the summary and the
    /// saved file's path, as on main's text route.
    Text,
}

/// What [`route`] chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Compose, with this sink.
    Compose(Sink),
    /// Main's path, and why.
    Refused(&'static str),
}

/// A pair that keeps main's path: a harness by its name on the command line,
/// a terminal, and why. `None` is every one.
pub type Cut = (Option<&'static str>, Option<Terminal>, &'static str);

/// The pairs cut from this build.
pub const CUT: &[Cut] = &[(
    None,
    Some(Terminal::WindowsTerminal),
    "sixel pictures are not tried in Windows Terminal yet",
)];

/// What `TILES_COMPOSE` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// `1`: composed wherever [`route`] can draw.
    On,
    /// `0`, or any other value: main's path.
    Off,
    /// Unset: composed for the pairs in [`PROVED`], in a terminal Tiles
    /// found itself, on this machine.
    Default,
}

impl Switch {
    /// The switch from the variable's value, `None` when it is unset.
    #[must_use]
    pub fn read(value: Option<&std::ffi::OsStr>) -> Self {
        match value {
            None => Self::Default,
            Some(v) if v == "1" => Self::On,
            Some(_) => Self::Off,
        }
    }

    /// Whether a session of `harness` in `detected` on `os` (as
    /// [`std::env::consts::OS`] names it) is composed, given `choice`, what
    /// [`route`] chose for it. Unset, only a session [`proved`] is.
    #[must_use]
    pub fn wants(
        self,
        harness: &str,
        detected: &Detected,
        replies: Option<&Replies>,
        env: &dyn Fn(&str) -> Option<String>,
        choice: Choice,
        os: &str,
    ) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Default => proved(harness, detected, replies, env, choice, os),
        }
    }
}

/// Whether a session of `harness` in `detected` on `os`, with the
/// terminal's answers `replies` and the environment `env`, is a pair in
/// [`PROVED`] drawn by the sink it was proved with: in a terminal Tiles
/// found, not one named by `--terminal` or `TILES_TERMINAL`; one whose own
/// XTVERSION answer names that terminal, not a terminal that only inherited
/// its variables, once its answers are complete (before then, an answer it
/// gives must name it); and not over SSH, where the terminal is on another
/// machine.
#[must_use]
pub fn proved(
    harness: &str,
    detected: &Detected,
    replies: Option<&Replies>,
    env: &dyn Fn(&str) -> Option<String>,
    choice: Choice,
    os: &str,
) -> bool {
    let itself = replies.is_none_or(|r| {
        terminal_from_replies(r) == Some(detected.terminal)
            || (!r.complete && r.xtversion.is_none())
    });
    itself
        && !named(detected)
        && !over_ssh(env)
        && matches!(choice, Choice::Compose(sink)
            if on_by_default(harness, detected.terminal, sink, os))
}

/// A pair composed with `TILES_COMPOSE` unset: a harness by its name on the
/// command line, a terminal, the operating system it was proved on (as
/// [`std::env::consts::OS`] names it) and the sink it was proved with.
pub type Proved = (&'static str, Terminal, &'static str, Sink);

/// The pairs composed with `TILES_COMPOSE` unset, each proved live with a
/// real model. A pair joins on another operating system once proved there.
pub const PROVED: &[Proved] = &[
    ("claude", Terminal::Kitty, "linux", Sink::PlaceholderKitty),
    ("claude", Terminal::Foot, "linux", Sink::Sixel),
];

/// Whether `harness` in `terminal` on `os`, drawn by `sink`, is in
/// [`PROVED`].
#[must_use]
pub fn on_by_default(harness: &str, terminal: Terminal, sink: Sink, os: &str) -> bool {
    PROVED
        .iter()
        .any(|&(h, t, o, s)| h == harness && t == terminal && o == os && s == sink)
}

/// Whether the sixel sink draws in this build.
pub const SIXEL: bool = true;

/// The choice for `harness` (its name on the command line) in `detected`.
#[must_use]
pub fn route(harness: &str, detected: &Detected, facts: &Facts) -> Choice {
    pick(harness, detected, facts, CUT, SIXEL)
}

/// [`route`] over a given cut list, so the rule is tested apart from what
/// the list holds tonight.
fn pick(harness: &str, detected: &Detected, facts: &Facts, cut: &[Cut], sixel: bool) -> Choice {
    if let Some(between) = detected.multiplexer {
        return Choice::Refused(match between {
            Multiplexer::Tmux => "tmux is between Tiles and the terminal",
            Multiplexer::Screen => "screen is between Tiles and the terminal",
            Multiplexer::Herdr => "herdr is between Tiles and the terminal",
        });
    }
    let (terminal, native) = (detected.terminal, detected.terminal.native_route());
    let unknown = terminal == Terminal::Unknown;
    // An unknown terminal takes what its own answers to the first round
    // name: kitty graphics, then sixel, else the cards as text. One whose
    // answers did not end before the time-out is refused, for the rest can
    // reach the agent as keys. A route the person forced is theirs to try.
    let answers = unknown && !forced(detected);
    if answers && !facts.answered {
        return Choice::Refused("the terminal did not answer in time");
    }
    let placeholders = native == Route::KittyPlaceholders || unknown;
    let sink = match detected.route {
        Route::Text if answers => Sink::Text,
        Route::Text => return Choice::Refused("the terminal shows no pictures"),
        Route::KittyPlaceholders if !placeholders => {
            return Choice::Refused("the terminal has no placeholder cells");
        }
        Route::KittyPlaceholders if terminal == Terminal::Kitty => Sink::PlaceholderKitty,
        Route::KittyPlaceholders => Sink::PlaceholderSteps,
        Route::KittyPrecut if placeholders || native == Route::KittyPrecut => Sink::Precut,
        Route::KittyPrecut => return Choice::Refused("the terminal has no kitty graphics"),
        Route::Sixel if !sixel => return Choice::Refused("sixel pictures are off in this build"),
        Route::Sixel if native == Route::Sixel || facts.sixel => Sink::Sixel,
        Route::Sixel => return Choice::Refused("the terminal does not say it draws sixel"),
    };
    let off = cut
        .iter()
        .find(|(h, t, _)| h.is_none_or(|h| h == harness) && t.is_none_or(|t| t == terminal));
    off.map_or(Choice::Compose(sink), |(.., why)| Choice::Refused(why))
}

/// Whether the person forced the route.
fn forced(detected: &Detected) -> bool {
    detected.reason.starts_with(ENV_ROUTE)
}

/// Whether the person named the terminal.
fn named(detected: &Detected) -> bool {
    detected
        .reason
        .split("; ")
        .any(|part| part.strip_suffix(" override") == Some(ENV_TERMINAL))
}

/// The second round of questions, or `None` where the session is not
/// composed, the first round was not answered to its end, or the terminal
/// is not one Tiles knows: main asks it nothing more. A terminal that is not
/// asked can print none of them.
#[must_use]
pub fn ask(harness: &str, detected: &Detected, replies: Option<&Replies>) -> Option<&'static str> {
    let replies = replies.filter(|r| r.complete)?;
    if detected.terminal == Terminal::Unknown && !forced(detected) {
        return None;
    }
    match route(harness, detected, &Facts::from_replies(replies)) {
        Choice::Compose(_) => Some(QUERIES),
        Choice::Refused(_) => None,
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
