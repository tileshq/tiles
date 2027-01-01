//! Which sink composes a harness in a terminal.
//!
//! Every session in a terminal is composed. A terminal that cannot show the
//! pictures its route names, or one Tiles cannot read, gets the text sink,
//! and why goes to the trace. A terminal Tiles does not know is composed by
//! what it answered, never by what it might be.

use crate::detect::{Detected, ENV_ROUTE, Multiplexer, Replies, Route, Terminal};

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
    /// No picture: each card as text in its block's place, one line of its
    /// title and where it is (ADR-244).
    Text,
}

/// What [`route`] chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Composed, with this picture sink.
    Compose(Sink),
    /// Composed with the text sink, and why: no picture is shown.
    Text(&'static str),
}

impl Choice {
    /// The sink it composes with.
    #[must_use]
    pub fn sink(self) -> Sink {
        match self {
            Self::Compose(sink) => sink,
            Self::Text(_) => Sink::Text,
        }
    }
}

/// A pair drawn as text: a harness by its name on the command line, a
/// terminal, and why. `None` is every one.
pub type Cut = (Option<&'static str>, Option<Terminal>, &'static str);

/// The pairs drawn as text in this build.
pub const CUT: &[Cut] = &[];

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
    if let Some(why) = held(detected) {
        return Choice::Text(why);
    }
    let (terminal, native) = (detected.terminal, detected.terminal.native_route());
    let unknown = terminal == Terminal::Unknown;
    // An unknown terminal takes what its own answers to the first round
    // name: kitty graphics, then sixel, else the cards as text. One whose
    // answers did not end before the time-out is drawn as text, for the
    // rest can reach the agent as keys. A route the person forced is theirs
    // to try.
    let answers = unknown && !forced(detected);
    if answers && !facts.answered {
        return Choice::Text("the terminal did not answer in time");
    }
    let placeholders = native == Route::KittyPlaceholders || unknown;
    let sink = match detected.route {
        Route::Text if answers => return Choice::Text("the terminal answered no picture protocol"),
        Route::Text => return Choice::Text("the terminal shows no pictures"),
        Route::KittyPlaceholders if !placeholders => {
            return Choice::Text("the terminal has no placeholder cells");
        }
        Route::KittyPlaceholders if terminal == Terminal::Kitty => Sink::PlaceholderKitty,
        Route::KittyPlaceholders => Sink::PlaceholderSteps,
        Route::KittyPrecut if placeholders || native == Route::KittyPrecut => Sink::Precut,
        Route::KittyPrecut => return Choice::Text("the terminal has no kitty graphics"),
        Route::Sixel if !sixel => return Choice::Text("sixel pictures are off in this build"),
        Route::Sixel if native == Route::Sixel || facts.sixel => Sink::Sixel,
        Route::Sixel => return Choice::Text("the terminal does not say it draws sixel"),
    };
    let off = cut
        .iter()
        .find(|(h, t, _)| h.is_none_or(|h| h == harness) && t.is_none_or(|t| t == terminal));
    off.map_or(Choice::Compose(sink), |(.., why)| Choice::Text(why))
}

/// Whether the terminal cuts a placed picture to its source rectangle:
/// Rex, `WezTerm` and VS Code do, whatever multiplexer is between, while
/// Warp ignores crop rectangles (ADR-004, ADR-011). herdr's screen,
/// built on libghostty-vt, keeps a placement's source rectangle (ADR-245).
#[must_use]
pub fn source_rect(detected: &Detected) -> bool {
    matches!(
        detected.terminal,
        Terminal::Rex | Terminal::Wezterm | Terminal::Vscode
    )
}

/// Whether the terminal moves a placement placed again under the same image
/// and placement id: Rex does (ADR-248). `WezTerm`, VS Code and a multiplexer
/// between are unchecked, so they keep sending a card's picture again
/// (ADR-245).
#[must_use]
pub fn places_again(detected: &Detected) -> bool {
    detected.terminal == Terminal::Rex && detected.multiplexer.is_none()
}

/// Whether a multiplexer between takes a placement away with `d=i`, keeping
/// its picture, and keeps every picture at the screen's clear: herdr, whose
/// screen is built on libghostty-vt (ADR-249). A copy the terminal holds is
/// then moved, never sent again.
#[must_use]
pub fn unplaces(detected: &Detected) -> bool {
    detected.multiplexer == Some(Multiplexer::Herdr)
}

/// Why the multiplexer between Tiles and the terminal holds the pictures
/// back, or `None` where none is between or they pass (ADR-236). herdr
/// passes kitty graphics on, as cut pictures: [`detect`](crate::detect::detect)
/// names the terminal behind it by the variables herdr leaves, since herdr
/// answers its questions itself, and holds them back only where that terminal
/// draws no kitty graphics or herdr's own are off. tmux passes pictures only
/// with `allow-passthrough` and GNU screen none, so Tiles sends them none.
#[must_use]
pub fn held(detected: &Detected) -> Option<&'static str> {
    match detected.multiplexer? {
        Multiplexer::Tmux => Some("tmux is between Tiles and the terminal"),
        Multiplexer::Screen => Some("screen is between Tiles and the terminal"),
        Multiplexer::Herdr => match detected.route {
            Route::KittyPrecut => None,
            Route::KittyPlaceholders => Some("herdr ignores the placeholder cells' row mark"),
            Route::Sixel => Some("herdr passes no sixel"),
            Route::Text if forced(detected) => Some("the terminal shows no pictures"),
            Route::Text => Some(match detected.terminal.native_route() {
                Route::Text if detected.terminal != Terminal::Unknown => {
                    "the terminal herdr runs in shows no pictures"
                }
                Route::Sixel => "herdr passes no sixel",
                _ => "herdr's own kitty graphics are off",
            }),
        },
    }
}

/// Whether the person forced the route.
fn forced(detected: &Detected) -> bool {
    detected.reason.starts_with(ENV_ROUTE)
}

/// The second round of questions, or `None` where the session shows no
/// picture, the first round was not answered to its end, or the terminal is
/// not one Tiles knows: it is asked nothing more. A terminal that is not
/// asked can print none of them.
#[must_use]
pub fn ask(harness: &str, detected: &Detected, replies: Option<&Replies>) -> Option<&'static str> {
    let replies = replies.filter(|r| r.complete)?;
    if detected.terminal == Terminal::Unknown && !forced(detected) {
        return None;
    }
    match route(harness, detected, &Facts::from_replies(replies)) {
        Choice::Compose(_) => Some(QUERIES),
        Choice::Text(_) => None,
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
