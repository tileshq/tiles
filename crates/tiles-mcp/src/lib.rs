//! The Tiles MCP server (ADR-003, ADR-004): the chart tool AI coding harnesses
//! call, over stdio.
//!
//! [`server`] speaks the protocol, [`card`] turns an intent into a saved card
//! through the engine's narrow [`card::Painter`] interface, [`board`] sizes
//! and places several cards on one picture, [`cache`] keeps cards owner-only,
//! [`instructions`] holds the session instruction every harness gets,
//! [`settings`] keeps the theme the user picked and [`theme`] lists and sets
//! it. [`source`] is the seam other data sources join through. `pane`, in
//! the builds that have `tiles pane`, holds the tools that open it and read
//! it (ADR-073).
//! [`look_from_env`] reads the terminal geometry `tiles run` hands the
//! server.

pub mod board;
pub mod cache;
pub mod card;
pub mod failure;
pub mod grid;
pub mod instructions;
#[cfg(debug_assertions)]
pub mod pane;
pub mod server;
pub mod settings;
pub mod source;
pub mod theme;

use card::Look;
use instructions::Reader;

/// The MCP tool name harnesses call to draw a chart. Every agent shows it
/// with the server's name, `tiles`, so it carries no `tiles_` of its own
/// (ADR-116): `tiles_chart` in `OpenCode`, `tiles.chart` in Codex.
pub const TOOL_NAME: &str = "chart";
/// The tool that lists Omni topics.
pub const OMNI_TOPICS_TOOL: &str = "omni_topics";
/// The tool that lists an Omni topic's fields.
pub const OMNI_FIELDS_TOOL: &str = "omni_fields";
/// The tool that lists and sets the card theme.
pub const THEME_TOOL: &str = "theme";
/// What every tool's name began with before ADR-116. A call to an old name
/// (a resumed session, a client that kept the old list) runs the tool the
/// rest names; the list names only the new ones.
pub const OLD_PREFIX: &str = "tiles_";

/// The tool a call to `name` runs: `name` itself, or for an old
/// `tiles_<tool>` name that is not a tool of its own, `<tool>`.
#[must_use]
pub fn current_name<'a>(name: &'a str, listed: &[&str]) -> &'a str {
    match name.strip_prefix(OLD_PREFIX) {
        Some(rest) if !listed.contains(&name) && listed.contains(&rest) => rest,
        _ => name,
    }
}

/// The tools that open the pane and read what the user picked on it
/// (ADR-073), in the builds that have the pane; a release build has none
/// until the pane launches (ADR-070).
#[cfg(debug_assertions)]
pub const PANE_TOOLS: &[&str] = &[pane::OPEN_TOOL, pane::STATE_TOOL];
/// The tools that open the pane and read what the user picked on it
/// (ADR-073): none in a build without the pane (ADR-070).
#[cfg(not(debug_assertions))]
pub const PANE_TOOLS: &[&str] = &[];

/// The intent schema version the tool accepts.
#[must_use]
pub fn accepted_schema() -> u32 {
    tiles_intent::SCHEMA_VERSION
}

/// The terminal's rows on a route where `tiles run` fits no card to them
/// but the terminal could show one fitted ([`card::Look::screen_rows`]).
pub const SCREEN_ROWS_ENV: &str = "TILES_SCREEN_ROWS";

/// The widths, in device px, a `TILES_CELL_PX` cell may have
/// ([`cell_px_from`]).
pub const CELL_PX_WIDTHS: std::ops::RangeInclusive<f32> = 2.0..=200.0;
/// The heights, in device px, a `TILES_CELL_PX` cell may have
/// ([`cell_px_from`]).
pub const CELL_PX_HEIGHTS: std::ops::RangeInclusive<f32> = 2.0..=400.0;

/// The cell a `TILES_CELL_PX` value sets, `WxH` in device px with the width
/// in [`CELL_PX_WIDTHS`] and the height in [`CELL_PX_HEIGHTS`]; None for a
/// value cards ignore, which keeps the default cell.
#[must_use]
pub fn cell_px_from(v: &str) -> Option<(f32, f32)> {
    let (w, h) = v.split_once('x')?;
    let (w, h) = (w.parse::<f32>().ok()?, h.parse::<f32>().ok()?);
    (CELL_PX_WIDTHS.contains(&w) && CELL_PX_HEIGHTS.contains(&h)).then_some((w, h))
}

/// The theme from [`settings::theme`] (`TILES_THEME`, else the settings
/// file, else the design tokens' default theme), and the geometry from `TILES_COLS`, `TILES_ROWS`,
/// `TILES_CELL_PX` (`WxH` device pixels, [`cell_px_from`]), `TILES_SCALE`, `TILES_FRAMES`
/// (draw the entrance: one card's frames, 2 to 60), `TILES_FPS` (`60` draws
/// three frames to each of main's, ADR-104), `TILES_MOTION`
/// (`reduce` draws the reduced entrance), `TILES_TEXT_BLOCK` (`1` sizes a
/// card's block to its text, [`TEXT_BLOCK_ENV`]), `TILES_BUTTONS` (`1` leaves
/// each card's title room for the Copy and Download pill, [`BUTTONS_ENV`]),
/// `TILES_WINDOW` (`off` keeps `tiles open`'s window shut, [`window_on`]) and
/// `TILES_SESSION` (the `tiles run` session's hex token), each ignored when
/// absent or out of range.
#[must_use]
pub fn look_from_env(env: &dyn Fn(&str) -> Option<String>) -> Look {
    let mut look = Look {
        theme: settings::theme(env).0,
        ..Look::default()
    };
    if let Some(cols) = env("TILES_COLS")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|c| (10..=1000).contains(c))
    {
        look.term_cols = cols;
    }
    let rows = |name: &str| {
        env(name)
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|r| (2..=1000).contains(r))
    };
    look.term_rows = rows("TILES_ROWS");
    look.screen_rows = rows(SCREEN_ROWS_ENV);
    if let Some(cell) = env("TILES_CELL_PX").as_deref().and_then(cell_px_from) {
        look.cell_px = cell;
    }
    if let Some(n) = env("TILES_FRAMES")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|n| (2..=60).contains(n))
    {
        look.frames = n;
    }
    if env("TILES_MOTION").as_deref() == Some("reduce") {
        look.entrance = tiles_engine::Entrance::Reduced;
    }
    if env("TILES_ENTRANCE").as_deref() == Some("whole")
        && look.entrance == tiles_engine::Entrance::Full
    {
        look.entrance = tiles_engine::Entrance::Whole;
    }
    look.text = env(TEXT_BLOCK_ENV).as_deref() == Some("1");
    look.buttons = env(BUTTONS_ENV).as_deref() == Some("1");
    look.companion = companion_from_env(env);
    look.window = card::WINDOW && window_on(env);
    {
        look.beside = env(BESIDE_ENV).as_deref() == Some("1");
        if env(FPS_ENV).as_deref() == Some("60") {
            look.split = 3;
        }
    }
    look.session = session_from_env(env);
    if let Some(s) = env("TILES_SCALE")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|s| (0.5..=4.0).contains(s))
    {
        look.scale = s;
    }
    look
}

/// The `tiles run` session `TILES_SESSION` names in `env`: its hex token,
/// 1 to 16 hex digits, else `None`.
#[must_use]
pub fn session_from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<u64> {
    env("TILES_SESSION")
        .filter(|v| (1..=16).contains(&v.len()))
        .and_then(|v| u64::from_str_radix(&v, 16).ok())
}

/// The variable with which `tiles run` asks for the entrance at 60 fps,
/// `60`, where the terminal keeps up (ADR-104): three frames drawn to each
/// of main's 50 ms. Any other value, or none, is main's.
pub const FPS_ENV: &str = "TILES_FPS";

/// The variable `tiles run` sets, in the MCP server's own environment, to the
/// name of the harness that server works for (ADR-084).
pub const HARNESS_ENV: &str = "TILES_HARNESS";

/// The variable `tiles run` sets to `1` when its companion window shows the
/// session's cards beside the terminal (ADR-046), so a chart result does
/// not send the person to `tiles open` for a window of its own (ADR-201).
pub const COMPANION_ENV: &str = "TILES_COMPANION";

/// Whether [`COMPANION_ENV`] says the companion window shows the cards. The
/// server never guesses it from the terminal: only `tiles run` knows it
/// keeps the window.
#[must_use]
pub fn companion_from_env(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(COMPANION_ENV).as_deref() == Some("1")
}

/// The variable that, set to `off`, `0`, `false` or `no`, keeps `tiles open`
/// and `tiles run` from opening a window (ADR-023, ADR-046).
pub const WINDOW_ENV: &str = "TILES_WINDOW";

/// Whether [`WINDOW_ENV`] leaves windows on: unset, or anything but `off`,
/// `0`, `false` or `no` in any case.
#[must_use]
pub fn window_on(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(WINDOW_ENV).is_none_or(|v| {
        !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "off" | "0" | "false" | "no"
        )
    })
}

/// Who reads the server's chart results, by [`HARNESS_ENV`].
#[must_use]
pub fn reader_from_env(env: &dyn Fn(&str) -> Option<String>) -> Reader {
    match env(HARNESS_ENV).as_deref() {
        Some("opencode" | "codex") => Reader::ById,
        _ => Reader::ByPath,
    }
}

/// The variable with which `tiles run` asks for the short block
/// ([`tiles_term::block::short_lines`]), set only where the invisible screen
/// draws: no other route finds its rows.
pub const SHORT_ROWS_ENV: &str = "TILES_SHORT_ROWS";

/// Whether [`SHORT_ROWS_ENV`] asks for the short block.
#[must_use]
pub fn short_rows_from_env(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(SHORT_ROWS_ENV).as_deref() == Some("1")
}

/// The variable with which a composed run asks for a block of tokens alone,
/// with no title on its first row. The title is the model's own words, and
/// the invisible screen covers the block's rows: beside a token they could
/// be half of a command the person is asked to allow.
pub const BARE_BLOCK_ENV: &str = "TILES_BARE_BLOCK";

/// Whether [`BARE_BLOCK_ENV`] asks for the block without its title.
#[must_use]
pub fn bare_block_from_env(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(BARE_BLOCK_ENV).as_deref() == Some("1")
}

/// The variable with which a composed run asks for several charts of one
/// call beside each other, on one scale where they show one measure
/// ([`card::Look::beside`]). A server that is told nothing draws and
/// describes its tool as it would without the invisible screen.
pub const BESIDE_ENV: &str = "TILES_BESIDE";

/// The variable with which a composed run that draws each card as text
/// asks for a block of the card's text: as many rows as its lines take,
/// not the rows of its picture, which no one sees there
/// ([`card::Look::text`], ADR-201).
pub const TEXT_BLOCK_ENV: &str = "TILES_TEXT_BLOCK";

/// The variable with which a composed run whose cards in the chat take a
/// click asks for room at each card's title for the Copy and Download pill
/// ([`card::Look::buttons`], ADR-247).
pub const BUTTONS_ENV: &str = "TILES_BUTTONS";

/// The variable that tells this run's server whether its cards' titles
/// leave room for the Copy and Download pill: `1` where `on`; `0` where
/// not and `env` holds one already, from an agent this run was started in;
/// else nothing.
#[must_use]
pub fn buttons_env(on: bool, env: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    if on {
        vec![(BUTTONS_ENV.to_string(), "1".to_string())]
    } else if env(BUTTONS_ENV).is_some() {
        vec![(BUTTONS_ENV.to_string(), "0".to_string())]
    } else {
        Vec::new()
    }
}

/// The variables that tell this run's server how to write its blocks and
/// draw its cards: only a composed run asks for anything, and only one
/// that draws each card as `text` for the text's block. One that `env`
/// holds already, from an agent this run was started in, is taken back.
#[must_use]
pub fn block_env(
    composed: bool,
    text: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let short = composed && env("TILES_COMPOSE_SHORT").as_deref() == Some("1");
    [
        (BARE_BLOCK_ENV, composed),
        (BESIDE_ENV, composed),
        (SHORT_ROWS_ENV, short),
        (TEXT_BLOCK_ENV, composed && text),
    ]
    .into_iter()
    .filter(|(name, on)| *on || env(name).is_some())
    .map(|(name, on)| (name.to_string(), u8::from(on).to_string()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{COMPANION_ENV, TOOL_NAME, accepted_schema, companion_from_env, look_from_env};
    use crate::card::Theme;

    #[test]
    fn tool_accepts_the_current_schema() {
        assert_eq!(TOOL_NAME, "chart");
        assert_eq!(accepted_schema(), 1);
    }

    #[test]
    fn look_reads_valid_settings_and_ignores_the_rest() {
        let env = |k: &str| match k {
            "TILES_THEME" => Some("light".to_string()),
            "TILES_COLS" => Some("120".to_string()),
            "TILES_ROWS" => Some("48".to_string()),
            "TILES_CELL_PX" => Some("18x36".to_string()),
            "TILES_SCALE" => Some("9".to_string()),
            "TILES_FRAMES" => Some("15".to_string()),
            "TILES_SESSION" => Some("0000000000000abc".to_string()),
            _ => None,
        };
        let look = look_from_env(&env);
        assert_eq!(look.theme, Theme::from_name("light").unwrap());
        assert_eq!(look.term_cols, 120);
        assert_eq!(look.term_rows, Some(48));
        assert_eq!(look.screen_rows, None);
        assert_eq!(look_from_env(&|_| None).term_rows, None);
        let scrolls = look_from_env(&|k| (k == crate::SCREEN_ROWS_ENV).then(|| "45".to_string()));
        assert_eq!((scrolls.term_rows, scrolls.screen_rows), (None, Some(45)));
        assert_eq!(look.cell_px, (18.0, 36.0));
        assert!((look.scale - 2.0).abs() < f32::EPSILON);
        assert_eq!(look.frames, 15);
        assert_eq!(look.session, Some(0xabc));
        assert_eq!(super::Look::default().session, None);
        assert_eq!(look_from_env(&|_| None).theme, Theme::default(), "ADR-021");
        for &t in Theme::all() {
            let named = |k: &str| (k == "TILES_THEME").then(|| t.name().to_string());
            assert_eq!(look_from_env(&named).theme, t);
        }
        let one = |k: &str| (k == "TILES_FRAMES").then(|| "1".to_string());
        assert_eq!(look_from_env(&one).frames, 0, "one frame is no entrance");
        let bad = |k: &str| (k == "TILES_CELL_PX").then(|| "NaNxinf".to_string());
        assert_eq!(look_from_env(&bad).cell_px, (16.0, 32.0));
    }

    #[test]
    fn only_a_session_that_plays_entrances_swaps_cards_in_place() {
        let warp = |k: &str| (k == "TILES_SESSION").then(|| "abc".to_string());
        assert_eq!(look_from_env(&warp).session, Some(0xabc));
        assert_eq!(look_from_env(&warp).swapping_session(), None);
        let kitty = |k: &str| match k {
            "TILES_SESSION" => Some("abc".to_string()),
            "TILES_FRAMES" => Some("15".to_string()),
            _ => None,
        };
        assert_eq!(look_from_env(&kitty).swapping_session(), Some(0xabc));
        let precut = |k: &str| match k {
            "TILES_SESSION" => Some("abc".to_string()),
            "TILES_FRAMES" => Some("10".to_string()),
            "TILES_ROWS" => Some("40".to_string()),
            _ => None,
        };
        assert_eq!(
            look_from_env(&precut).swapping_session(),
            None,
            "the pre-cut route plays the entrance but keeps old pictures"
        );
    }

    #[test]
    fn sixty_fps_draws_three_frames_to_each_of_mains() {
        let fps = |v: &'static str| move |k: &str| (k == super::FPS_ENV).then(|| v.to_string());
        assert_eq!(look_from_env(&fps("60")).split, 3, "ADR-104");
        for other in ["20", "30", "120", "", "sixty"] {
            assert_eq!(look_from_env(&fps(other)).split, 1, "{other:?} is main's");
        }
        assert_eq!(look_from_env(&|_| None).split, 1);
    }

    #[test]
    fn reduce_motion_draws_the_reduced_entrance() {
        let reduce = |k: &str| (k == "TILES_MOTION").then(|| "reduce".to_string());
        assert_eq!(
            look_from_env(&reduce).entrance,
            tiles_engine::Entrance::Reduced
        );
        assert_eq!(
            look_from_env(&|_| None).entrance,
            tiles_engine::Entrance::Full
        );
    }

    #[test]
    fn tiles_window_off_leaves_no_window_for_tiles_open() {
        for off in ["off", "0", "false", "no", " OFF "] {
            let env = |k: &str| (k == "TILES_WINDOW").then(|| off.to_string());
            assert!(!look_from_env(&env).window, "{off:?}");
        }
        let on = |k: &str| (k == "TILES_WINDOW").then(|| "on".to_string());
        assert_eq!(look_from_env(&on).window, cfg!(target_os = "macos"));
        assert_eq!(look_from_env(&|_| None).window, cfg!(target_os = "macos"));
    }

    #[test]
    fn the_whole_entrance_is_asked_for_by_the_invisible_screen_alone() {
        use tiles_engine::Entrance;
        let at = |name: &str, value: &str| {
            let (name, value) = (name.to_string(), value.to_string());
            look_from_env(&move |k: &str| (k == name).then(|| value.clone())).entrance
        };
        assert_eq!(at("TILES_ENTRANCE", "whole"), Entrance::Whole);
        assert_eq!(at("TILES_ENTRANCE", "full"), Entrance::Full);
        assert_eq!(at("TILES_ENTRANCE", ""), Entrance::Full);
        // Reduced motion goes first: it moves nothing at all.
        let both = |k: &str| match k {
            "TILES_MOTION" => Some("reduce".to_string()),
            "TILES_ENTRANCE" => Some("whole".to_string()),
            _ => None,
        };
        assert_eq!(look_from_env(&both).entrance, Entrance::Reduced);
    }

    #[test]
    fn only_tiles_run_says_its_window_shows_the_cards() {
        assert!(companion_from_env(
            &|k| (k == COMPANION_ENV).then(|| "1".into())
        ));
        assert!(!companion_from_env(&|_| None));
        assert!(!companion_from_env(
            &|k| (k == COMPANION_ENV).then(|| "0".into())
        ));
        let text_route = |k: &str| (k == "TILES_DRAW").then(|| "text".to_string());
        assert!(
            !companion_from_env(&text_route),
            "never guessed from the route"
        );
    }
}
