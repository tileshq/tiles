//! `tiles check`: one line per check, `pass` or `fail` first, then the fact,
//! for a terminal that cannot be driven from the development Mac (Warp,
//! ADR-025). It reads the terminal's answers, the variables `tiles run` would
//! set, the harnesses on `PATH`, the card cache and the `TILES_TRACE` file.
//! Of a saved card it prints only its id, form, theme, claim tone and rows,
//! never a value or title from its rows (ADR-013).

use std::path::{Path, PathBuf};

use tiles_engine::Theme;
use tiles_intent::{TILES_VERSION, Tone};
use tiles_mcp::settings::Source;
use tiles_term::detect::{self, CellSource, Detected, Replies, Route, Terminal};

use crate::harness::{self, Harness};
use crate::install::OpencodeInstall;
use crate::wrap::TRACE_SESSION;

/// What the checks read.
pub struct Inputs<'a> {
    /// One environment variable.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// The terminal's answers, when it was asked.
    pub replies: Option<&'a Replies>,
    /// Why it was not asked: neither standard input nor output is a
    /// terminal, or one is not and `/dev/tty` is no terminal either.
    pub not_asked: Option<&'a str>,
    /// The terminal's size and window cell.
    pub screen: crate::run::Screen,
    /// Where a program is on `PATH`.
    pub which: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// The cache directory, or why there is none.
    pub cache: Result<PathBuf, String>,
    /// `--tag`: the release tag that was installed.
    pub tag: Option<&'a str>,
    /// What `opencode --help` and `--version` said, when it is on `PATH`.
    pub opencode: Option<&'a crate::opencode::Found>,
    /// `OpenCode`'s `config.json` when it holds a tiles server, as
    /// `tiles install opencode` writes it, or names one and does not parse.
    pub opencode_install: Option<OpencodeInstall>,
    /// macOS's Reduce Motion, `None` when it cannot be read.
    pub reduce_motion: Option<bool>,
    /// Each harness on `PATH` that was asked its `--version`, with the
    /// version it named (ADR-032).
    pub versions: &'a [(Harness, Option<String>)],
    /// Whether this is macOS, where `tiles run` shows cards in a window
    /// beside a terminal that draws none ([`crate::companion::kept`]).
    pub macos: bool,
    /// The line naming the other `tiles` on `PATH` beside this one
    /// ([`crate::copies::Copies::check`]), `None` when this is the only one.
    pub copies: Option<String>,
}

/// Saved cards described, newest first.
const NEWEST: usize = 5;
/// Largest geometry, call or trace file read.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn line(ok: bool, fact: &str) -> String {
    format!(
        "{} {}",
        if ok { "pass" } else { "fail" },
        tiles_term::sanitize::line(fact, 600)
    )
}

/// The checks, one line each.
#[must_use]
pub fn report(i: &Inputs<'_>) -> Vec<String> {
    let mut out = vec![version(i.tag)];
    // Another tiles on PATH: which one a terminal runs (ADR-178).
    out.extend(i.copies.as_deref().map(|fact| line(false, fact)));
    let drawn = |d| crate::run::drawn(Harness::Claude, d, i.replies);
    let detected = match detect::detect(i.env, i.replies).map(drawn) {
        Ok(d) => {
            let window = crate::companion::kept(i.macos, d.route, i.env);
            out.push(terminal(&d, window, i.macos));
            Some((d, window))
        }
        Err(e) => {
            out.push(line(false, &format!("terminal: {e}")));
            None
        }
    };
    if let Some((d, window)) = &detected {
        out.push(graphics(i, d.route, *window));
        out.push(cell(i, d.terminal, *window));
        out.push(scale(i, d.terminal));
        out.push(rows(i, d));
        out.push(motion(i, d));
        out.extend(splits(d.terminal));
        out.extend(harnesses(i.which, d, *window, i.versions));
    }
    out.extend(opencode(i));
    let (theme, source) = tiles_mcp::settings::theme(i.env);
    out.push(line(
        true,
        &format!(
            "theme: {}, {}, for every coding tool",
            theme.name(),
            match source {
                Source::Env => "from TILES_THEME",
                Source::Saved => "saved with tiles theme",
                Source::Default => "the default",
            }
        ),
    ));
    match &i.cache {
        Ok(dir) => {
            let cards = dir.join("cards");
            out.push(cache_line(&cards));
            out.extend(newest(&cards, theme));
            out.extend(trace(i.env, &cards));
        }
        Err(e) => out.push(line(false, &format!("cards: {e}"))),
    }
    out
}

/// The terminal and its route. On the text route the terminal draws no
/// picture: on macOS `tiles run` shows the cards in a window beside it,
/// which passes (ADR-046); with that window off, or off macOS, each card is
/// drawn as text alone, which fails.
fn terminal(d: &Detected, window: bool, macos: bool) -> String {
    let fact = format!("terminal: {d}");
    match d.route {
        Route::Text if window => line(
            true,
            &format!("{fact}; cards show in a window beside the terminal"),
        ),
        Route::Text if macos => line(
            false,
            &format!("{fact}; TILES_WINDOW is off, so tiles run draws each card as text"),
        ),
        Route::Text => line(
            false,
            &format!(
                "{fact}; the text route draws no pictures, so tiles run draws each card as text"
            ),
        ),
        _ => line(true, &fact),
    }
}

/// How cards enter in `tiles run` here: the entrance's frames on the
/// route, the reduced fade, or none (ADR-030).
fn motion(i: &Inputs<'_>, d: &Detected) -> String {
    use crate::motion::Motion;
    let (m, _) = crate::motion::setting(i.env, || i.reduce_motion);
    let route = d.route.name();
    let fact = match (harness::animates(d), m, m.frames()) {
        (false, _, _) => format!("motion: no entrance on the {route} route"),
        (true, Motion::Off, _) | (true, _, None) => "motion: off".to_string(),
        (true, Motion::Reduce, Some((n, ms))) => format!(
            "motion: reduce, {n} frames over {} ms",
            u32::from(n.saturating_sub(1)) * u32::from(ms)
        ),
        (true, Motion::On, Some((n, ms))) => {
            format!("motion: entrance on the {route} route, {n} frames at {ms} ms")
        }
    };
    line(true, &fact)
}

/// That the terminal dims a split while another one has the keyboard, the
/// cards in it too, and the line of its own config that turns that off
/// (ADR-225): Ghostty and `WezTerm`, which dim one unless told not to. No
/// program can turn it off for them, so the line passes and says how. In
/// Ghostty it also names the variable that tells the pane the dim is off.
fn splits(terminal: Terminal) -> Option<String> {
    let (name, setting, then) = match terminal {
        Terminal::Ghostty => (
            "Ghostty",
            "unfocused-split-opacity = 1",
            ", then set TILES_SPLIT_OPACITY=off so Tiles stops drawing the pane against \
             the dim",
        ),
        Terminal::Wezterm => (
            "WezTerm",
            "inactive_pane_hsb = { saturation = 1.0, brightness = 1.0 }",
            "",
        ),
        _ => return None,
    };
    Some(line(
        true,
        &format!(
            "splits: {name} dims a split while another one has the keyboard, and the \
             cards in it; to keep them at full contrast, add {setting} to its config{then}"
        ),
    ))
}

fn version(tag: Option<&str>) -> String {
    match tag {
        Some(tag) => {
            let ok = tag.strip_prefix('v').unwrap_or(tag) == TILES_VERSION;
            let is = if ok { "is" } else { "is not" };
            line(
                ok,
                &format!("version: tiles {TILES_VERSION} {is} release {tag}"),
            )
        }
        None if TILES_VERSION == "0.0.0" => line(
            true,
            "version: tiles 0.0.0, built from source (no release tag)",
        ),
        None => line(
            true,
            &format!("version: tiles {TILES_VERSION}, from release v{TILES_VERSION}"),
        ),
    }
}

/// The terminal's picture answers for the route. Where cards show in the
/// window beside the terminal (`window`), it needs none.
fn graphics(i: &Inputs<'_>, route: Route, window: bool) -> String {
    let Some(r) = i.replies else {
        let why = i.not_asked.unwrap_or("stdin or stdout is not a terminal");
        return if window {
            line(
                true,
                &format!(
                    "graphics: not asked ({why}); the window beside the terminal needs no answer"
                ),
            )
        } else {
            line(false, &format!("graphics: not asked; {why}"))
        };
    };
    let yes = |b: bool| if b { "yes" } else { "no" };
    if window {
        return line(
            true,
            &format!(
                "graphics: kitty {}, sixel {}; the window beside the terminal needs neither",
                crate::doctor::graphics_answer(r, i.env),
                yes(r.sixel)
            ),
        );
    }
    let ok = match route {
        Route::KittyPlaceholders | Route::KittyPrecut => r.kitty_graphics,
        Route::Sixel => r.sixel,
        Route::Text => false,
    };
    line(
        ok,
        &format!(
            "graphics: kitty {}, sixel {}, for the {} route",
            crate::doctor::graphics_answer(r, i.env),
            yes(r.sixel),
            route.name()
        ),
    )
}

/// The cell size `tiles run` would pass, and the two candidates it chose
/// from. None found, or a `TILES_CELL_PX` cards ignore, fails, except where
/// cards show in the window beside the terminal (`window`), which shows
/// them at the default size.
fn cell(i: &Inputs<'_>, terminal: Terminal, window: bool) -> String {
    let scale = crate::run::scale(
        i.replies,
        i.env,
        terminal,
        i.screen.window,
        i.screen.displays,
    )
    .map_or_else(|| tiles_mcp::look_from_env(i.env).scale, |(s, _)| s);
    let size = |(w, h): (u16, u16)| format!("{w}x{h}");
    let reply = i
        .replies
        .and_then(|r| r.cell_px)
        .map_or_else(|| "none".into(), size);
    let window_size = match (
        i.screen.window,
        detect::cell_px(terminal, None, i.screen.window, scale),
    ) {
        (None, _) => "none".into(),
        (Some(w), None) => format!("{} per cell, too small to use", size(w)),
        (Some(w), Some((c, CellSource::WindowPoints))) => {
            format!("{} per cell, read as points {}", size(w), size(c))
        }
        (Some(w), Some((c, _))) => format!("{} per cell, as device px {}", size(w), size(c)),
    };
    let candidates = format!("(cell-size reply: {reply}; window size: {window_size})");
    let none = if i.replies.is_none() {
        "the terminal was not asked"
    } else {
        "the terminal reported none"
    };
    match crate::run::cell(
        i.replies,
        i.env,
        terminal,
        i.screen.window,
        i.screen.displays,
    ) {
        Some((c, from)) if from == crate::run::FROM_DEFAULT_CELL => line(
            window,
            &format!(
                "cell size: {none}, so cards use {c} device px, the default 8x16 CSS px at the \
                 scale {candidates}"
            ),
        ),
        Some((c, "TILES_CELL_PX")) if tiles_mcp::cell_px_from(&c).is_none() => {
            let (w, h) = tiles_mcp::card::Look::default().cell_px;
            let (ws, hs) = (tiles_mcp::CELL_PX_WIDTHS, tiles_mcp::CELL_PX_HEIGHTS);
            line(
                window,
                &format!(
                    "cell size: TILES_CELL_PX={c} is not a cell size cards take (WxH device px, \
                     {}-{} by {}-{}), so cards use {w}x{h} device px, the default cell \
                     {candidates}",
                    ws.start(),
                    ws.end(),
                    hs.start(),
                    hs.end()
                ),
            )
        }
        Some((c, from)) => line(
            true,
            &format!("cell size: {c} device px, from {from} {candidates}"),
        ),
        None if i.replies.is_none() => line(
            window,
            &format!(
                "cell size: the terminal was not asked, so cards use 16x32 device px (window size: {window_size})"
            ),
        ),
        None => line(
            window,
            &format!(
                "cell size: the terminal reported none, so cards use 16x32 device px {candidates}"
            ),
        ),
    }
}

/// The display's scale cards are drawn at, and what proved it
/// ([`crate::run::scale`]); 2 where nothing proves one, with the setting
/// that says otherwise.
fn scale(i: &Inputs<'_>, terminal: Terminal) -> String {
    let fact = match crate::run::scale(
        i.replies,
        i.env,
        terminal,
        i.screen.window,
        i.screen.displays,
    ) {
        Some((s, from)) => format!("scale: {s} device px per CSS px, from {from}"),
        None if i.replies.is_none() => format!(
            "scale: 2 device px per CSS px, the default; the terminal was not asked{}; {}",
            crate::run::displays_none(i.screen.displays),
            crate::run::SCALE_HOW
        ),
        None => format!(
            "scale: 2 device px per CSS px, the default; the terminal reported no scale{}; {}",
            crate::run::displays_none(i.screen.displays),
            crate::run::SCALE_HOW
        ),
    };
    line(true, &fact)
}

/// Whether a route that shows only a card's visible rows gets the rows, and
/// the tallest card they allow.
fn rows(i: &Inputs<'_>, detected: &Detected) -> String {
    let cache = i.cache.as_deref().unwrap_or(Path::new(""));
    let vars = crate::run::look_env(i.replies, i.env, cache, Harness::Claude, detected, i.screen);
    let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let route = detected.route.name();
    match detected.route {
        Route::KittyPrecut => {}
        Route::Sixel => {
            return line(
                true,
                "rows: the sixel route draws a tall card cut at the screen's edge, so it gets no TILES_ROWS",
            );
        }
        Route::KittyPlaceholders => {
            return line(
                true,
                &format!("rows: the {route} route scrolls a whole card, so it needs no TILES_ROWS"),
            );
        }
        Route::Text => {
            return line(true, "rows: the text route needs no TILES_ROWS");
        }
    }
    match (
        get("TILES_ROWS"),
        tiles_mcp::look_from_env(&get).card_rows(),
    ) {
        (Some(r), Some(most)) => line(
            true,
            &format!(
                "rows: TILES_ROWS={r} on the {route} route, so a card stands at most {most} rows"
            ),
        ),
        _ => line(
            false,
            &format!("rows: no TILES_ROWS on the {route} route, so a tall card loses its headline"),
        ),
    }
}

/// Each harness on `PATH`, in the README's order, who draws its card, and
/// for Pi, Claude Code and Codex whether Tiles is tested with its version
/// (ADR-032); `OpenCode`'s is the `opencode server:` line. On the text
/// route a card passes where it shows in the window beside the terminal
/// (`window`).
fn harnesses(
    which: &dyn Fn(&str) -> Option<PathBuf>,
    detected: &Detected,
    window: bool,
    versions: &[(Harness, Option<String>)],
) -> Vec<String> {
    let found: Vec<String> = [
        Harness::Claude,
        Harness::Codex,
        Harness::OpenCode,
        Harness::Pi,
    ]
    .into_iter()
    .filter_map(|h| {
        let path = which(h.name())?;
        // Every session in a terminal is composed: the card is a picture
        // where the terminal shows one, else a text card in its place.
        let who = match (detected.route, window) {
            (Route::Text, true) => {
                "drawn as text by tiles run, and shown in the window beside the terminal"
            }
            (Route::Text, false) => "drawn as text by tiles run",
            _ => "drawn by tiles run",
        };
        let version = versions
            .iter()
            .find(|(v, _)| *v == h)
            .and_then(|(_, v)| crate::proved::check_line(h, v.as_deref()))
            .map(|(ok, said)| line(ok, &said));
        let mut lines = vec![line(
            true,
            &format!("{}: {}, {who}", h.name(), path.display()),
        )];
        lines.extend(version);
        Some(lines)
    })
    .flatten()
    .collect();
    if found.is_empty() {
        return vec![line(
            false,
            "coding tools: none of claude, codex, opencode or pi on PATH",
        )];
    }
    found
}

/// Which server a `tiles run opencode` session's model calls, on the
/// `OpenCode` on `PATH`, and whether an installed tiles server could take
/// its place (ADR-029).
fn opencode(i: &Inputs<'_>) -> Vec<String> {
    use crate::opencode::Cli;
    let Some(found) = i.opencode else {
        return Vec::new();
    };
    let (ok, said) = found.check_fact();
    let mut out = vec![line(ok, &format!("opencode server: {said}"))];
    match (&i.opencode_install, found.cli) {
        (None, _) => {}
        (Some(OpencodeInstall::Installed(file)), Some(Cli::Public)) => out.push(line(
            true,
            &format!(
                "opencode install: {} also holds a tiles server; tiles run's own takes over in its sessions",
                file.display()
            ),
        )),
        (Some(OpencodeInstall::Installed(file)), cli) => {
            let fix = if cli == Some(Cli::Launcher)
                && read(file).is_some_and(|b| crate::install::plan_opencode_cleanup(&b).is_some())
            {
                "run tiles setup to remove it"
            } else {
                "move the file aside, or run a tiles run opencode session with TILES_TRACE set and read its trace line"
            };
            out.push(line(
                false,
                &format!(
                    "opencode install: {} also holds a tiles server, and which of the two this OpenCode keeps is not tested yet; {fix}",
                    file.display()
                ),
            ));
        }
        (Some(OpencodeInstall::Unparseable { file, error }), _) => out.push(line(
            false,
            &format!(
                "opencode install: {} could not be parsed ({error}); check by hand whether it holds a tiles server",
                file.display()
            ),
        )),
    }
    out
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&read(path)?).ok()
}

fn read(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The saved cards' ids, newest first.
fn saved(cards: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(cards) else {
        return Vec::new();
    };
    let mut ids: Vec<(std::time::SystemTime, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json")?;
            if !tiles_term::block::is_card_id(id) {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, id.to_string()))
        })
        .collect();
    ids.sort();
    ids.into_iter().rev().map(|(_, id)| id).collect()
}

fn cache_line(cards: &Path) -> String {
    let count = tiles_mcp::cache::saved_cards(cards);
    line(true, &format!("cards: {}, {count} saved", cards.display()))
}

/// The claim tones anywhere in a call: one for a chart, one per card for a
/// row or a dashboard. Each is read as the card drew it: trimmed and in any
/// case, and neutral when a claim's tone is missing or unknown.
fn tones(v: &serde_json::Value, out: &mut Vec<Tone>) {
    match v {
        serde_json::Value::Object(m) => {
            if let Some(claim) = m.get("claim").and_then(serde_json::Value::as_object) {
                let given = claim
                    .get("tone")
                    .and_then(serde_json::Value::as_str)
                    .map(|s| s.trim().to_lowercase());
                out.push(
                    Tone::ALL
                        .into_iter()
                        .find(|t| given.as_deref() == Some(t.name()))
                        .unwrap_or(Tone::Neutral),
                );
            }
            m.values().for_each(|v| tones(v, out));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|v| tones(v, out)),
        _ => {}
    }
}

/// The claims in plain words, bad news first, as each draws its highlight:
/// red for bad news, the accent for good news and neutral claims.
fn claims(found: &[Tone]) -> String {
    let count = |t: Tone| found.iter().filter(|f| **f == t).count();
    let noun = |kinds: &str, n: usize| {
        if n == 1 {
            format!("a {kinds} claim")
        } else {
            format!("{kinds} claims")
        }
    };
    let mut parts = Vec::new();
    match count(Tone::Bad) {
        0 => {}
        1 => parts.push("a bad-news claim (its highlight is red on purpose)".to_string()),
        _ => parts.push("bad-news claims (their highlights are red on purpose)".to_string()),
    }
    let (good, neutral) = (count(Tone::Good), count(Tone::Neutral));
    let kinds = match (good, neutral) {
        (0, 0) => None,
        (_, 0) => Some("good-news"),
        (0, _) => Some("neutral"),
        _ => Some("good-news and neutral"),
    };
    if let Some(kinds) = kinds {
        parts.push(format!(
            "{} (highlighted in the accent)",
            noun(kinds, good + neutral)
        ));
    }
    if parts.is_empty() {
        "no claim given".to_string()
    } else {
        parts.join(" and ")
    }
}

/// The newest saved cards: theme, claim tones and rows, each passing when
/// it is no taller than its terminal allowed, whatever its theme. A card
/// saved in another theme, or with none, says so, and a last line then names
/// the command that removes every saved card.
fn newest(cards: &Path, theme: Theme) -> Vec<String> {
    let mut other = false;
    let mut out: Vec<String> = saved(cards)
        .into_iter()
        .take(NEWEST)
        .map(|id| {
            let meta = read_json(&cards.join(format!("{id}.json"))).unwrap_or_default();
            let call = read_json(&cards.join(format!("{id}.call.json"))).unwrap_or_default();
            let form = call
                .pointer("/call/form")
                .and_then(serde_json::Value::as_str)
                .filter(|f| {
                    (1..=24).contains(&f.len())
                        && f.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
                })
                .unwrap_or("several cards");
            let kept = meta.get("theme").and_then(serde_json::Value::as_str);
            let drawn = if kept == Some(theme.name()) {
                format!("{} theme", theme.name())
            } else {
                other = true;
                match kept.filter(|t| tiles_engine::tokens::valid_name(t)) {
                    Some(t) => format!("saved in the {t} theme, not {}", theme.name()),
                    None => "no saved theme".to_string(),
                }
            };
            let mut found = Vec::new();
            tones(
                call.get("call").unwrap_or(&serde_json::Value::Null),
                &mut found,
            );
            let tone = claims(&found);
            let num = |v: Option<&serde_json::Value>| {
                v.and_then(serde_json::Value::as_u64)
                    .and_then(|n| u16::try_from(n).ok())
            };
            let card_rows = num(meta.get("rows"));
            let term_rows = num(call.pointer("/look/term_rows"));
            let most = term_rows.and_then(|r| {
                tiles_mcp::card::Look {
                    term_rows: Some(r),
                    ..tiles_mcp::card::Look::default()
                }
                .card_rows()
            });
            let (fits, rows) = match (card_rows, term_rows, most) {
                (Some(c), Some(t), Some(m)) => (c <= m, format!("{c} rows of {t}, at most {m}")),
                (Some(c), ..) => (true, format!("{c} rows")),
                _ => (true, "rows unknown".to_string()),
            };
            line(fits, &format!("card {id}: {form}, {drawn}, {tone}, {rows}"))
        })
        .collect();
    if other {
        out.push(line(
            true,
            "saved cards: tiles cache clear removes every saved card",
        ));
    }
    out
}

/// The cards saved for `session`: those the screen draws, then those that
/// took the text route, which no screen draws.
fn session_cards(cards: &Path, session: &str) -> (Vec<String>, Vec<String>) {
    let mut made = Vec::new();
    let mut as_text = Vec::new();
    for id in saved(cards).into_iter().rev() {
        let Some(meta) = read_json(&cards.join(format!("{id}.json"))) else {
            continue;
        };
        if meta.get("session").and_then(serde_json::Value::as_str) != Some(session) {
            continue;
        }
        if meta.get("text_route") == Some(&serde_json::Value::Bool(true)) {
            as_text.push(id);
        } else {
            made.push(id);
        }
    }
    (made, as_text)
}

/// When `TILES_TRACE` names a file: whether the last session in it saw every
/// card it made whole on screen, its block's last row in and its card
/// known, which the composed screen needs before it draws one and says in
/// the trace when it does (`<id> whole:`). A card that took the text route
/// is drawn by no screen, so it is named but never looked for.
fn trace(env: &dyn Fn(&str) -> Option<String>, cards: &Path) -> Option<String> {
    let path = PathBuf::from(env("TILES_TRACE")?);
    if !path.is_file() {
        return None;
    }
    let shown = path.display();
    let text = String::from_utf8_lossy(&read(&path).unwrap_or_default()).into_owned();
    let Some(start) = text
        .match_indices(TRACE_SESSION)
        .map(|(at, _)| at)
        .filter(|at| *at == 0 || text.as_bytes()[at - 1] == b'\n')
        .last()
    else {
        return Some(line(
            false,
            &format!(
                "trace: {shown} has no session; run tiles run <coding tool> with TILES_TRACE set first"
            ),
        ));
    };
    let session = &text[start + TRACE_SESSION.len()..];
    let session: String = session
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let after = &text[start..];
    let (made, as_text) = session_cards(cards, &session);
    // A session that gave up drew no card from then on, whatever it saw
    // whole before.
    if let Some(why) = after
        .lines()
        .find_map(|l| l.strip_prefix("compose: gave up, "))
    {
        return Some(line(
            false,
            &format!(
                "trace: the last session in {shown} gave up the invisible screen ({}), so it showed no card from then on",
                tiles_term::sanitize::line(why, 80)
            ),
        ));
    }
    if made.is_empty() && as_text.is_empty() {
        // A card another session's tiles server made is none of this
        // session's: its block is never said whole.
        return Some(line(
            false,
            &format!("trace: the last session in {shown} made no card"),
        ));
    }
    let blank: Vec<&str> = made
        .iter()
        .filter(|id| !after.lines().any(|l| l.contains(&format!("{id} whole:"))))
        .map(String::as_str)
        .collect();
    let cards = |n: usize| {
        if n == 1 {
            "1 card".to_string()
        } else {
            format!("{n} cards")
        }
    };
    let its = |n: usize| if n == 1 { "its" } else { "all" };
    if made.is_empty() {
        return Some(line(
            true,
            &format!(
                "trace: the last session in {shown} sent {} {} as text, not drawn: {}",
                its(as_text.len()),
                cards(as_text.len()),
                as_text.join(", ")
            ),
        ));
    }
    let saw = its(made.len());
    Some(if blank.is_empty() {
        line(
            true,
            &format!(
                "trace: the last session in {shown} saw {saw} {} whole: {}",
                cards(made.len()),
                made.join(", ")
            ),
        )
    } else {
        let they = if blank.len() == 1 { "it" } else { "they" };
        line(
            false,
            &format!(
                "trace: the last session in {shown} made {} and never saw {} whole, so {they} stayed blank",
                cards(made.len()),
                blank.join(", ")
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use tiles_term::detect::Replies;

    use super::{Inputs, OpencodeInstall, report};
    use crate::harness::Harness;
    use tiles_engine::Theme;

    /// A row value an Omni topic could return; no check line may show it.
    const ROW_VALUE: &str = "acme_planted_row_4417";

    fn run(vars: &[(&str, &str)], cache: &Path, window: Option<(u16, u16)>) -> Vec<String> {
        run_with(vars, cache, window, &[])
    }

    fn run_with(
        vars: &[(&str, &str)],
        cache: &Path,
        window: Option<(u16, u16)>,
        versions: &[(Harness, Option<String>)],
    ) -> Vec<String> {
        run_on(vars, cache, window, versions, crate::displays::none, None)
    }

    fn run_copies(
        vars: &[(&str, &str)],
        cache: &Path,
        window: Option<(u16, u16)>,
        versions: &[(Harness, Option<String>)],
        copies: Option<String>,
    ) -> Vec<String> {
        run_on(vars, cache, window, versions, crate::displays::none, copies)
    }

    /// [`run_with`] on a machine whose displays answer `displays`.
    fn run_on(
        vars: &[(&str, &str)],
        cache: &Path,
        window: Option<(u16, u16)>,
        versions: &[(Harness, Option<String>)],
        displays: fn() -> crate::displays::Displays,
        copies: Option<String>,
    ) -> Vec<String> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        let env = move |k: &str| map.get(k).cloned();
        let which = |p: &str| (p != "codex").then(|| PathBuf::from(format!("/opt/bin/{p}")));
        let replies = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62c");
        report(&Inputs {
            env: &env,
            replies: Some(&replies),
            not_asked: None,
            screen: crate::run::Screen {
                size: (50, 154),
                window,
                displays,
            },
            which: &which,
            cache: Ok(cache.to_path_buf()),
            tag: Some("v0.0.0"),
            opencode: None,
            opencode_install: None,
            reduce_motion: Some(false),
            versions,
            macos: false,
            copies,
        })
    }

    #[test]
    fn another_tiles_on_path_fails_a_line_that_names_the_one_a_terminal_runs() {
        use crate::copies::{Copies, Other, Place};
        let dir = cache("copies");
        let other = |path: &str, version: &str, place| Other {
            path: PathBuf::from(path),
            version: Some(version.into()),
            against: None,
            place,
            yours: true,
            aside: None,
            twins: Vec::new(),
        };
        let copies = Copies {
            this: PathBuf::from("/opt/homebrew/bin/tiles"),
            current: "0.3.2".into(),
            others: vec![other("/Users/me/.local/bin/tiles", "0.3.1", Place::Ahead)],
            on_path: true,
        };
        let lines = run_copies(&[], &dir, None, &[], copies.check(&[], None));
        assert_eq!(
            lines[1],
            "fail tiles on PATH: a terminal runs /Users/me/.local/bin/tiles (version 0.3.1); also on PATH: /opt/homebrew/bin/tiles (version 0.3.2); run tiles update to leave one"
        );
        // A copy tiles update would leave is named with the command that
        // moves it instead.
        let mut theirs = other("/Users/me/.local/bin/tiles", "0.3.1", Place::Ahead);
        theirs.yours = false;
        theirs.aside = Some(PathBuf::from("/Users/me/.local/bin/tiles-0.3.1-old"));
        let lines = run_copies(&[], &dir, None, &[], copies.check(&[theirs], None));
        assert_eq!(
            lines[1],
            "fail tiles on PATH: a terminal runs /Users/me/.local/bin/tiles (version 0.3.1); also on PATH: /opt/homebrew/bin/tiles (version 0.3.2); to leave one, run: sudo mv -n /Users/me/.local/bin/tiles /Users/me/.local/bin/tiles-0.3.1-old"
        );
        // One tiles on PATH: no line.
        let alone = run_copies(&[], &dir, None, &[], Copies::default().check(&[], None));
        assert!(
            !alone.iter().any(|l| l.contains("tiles on PATH")),
            "{alone:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn has(lines: &[String], want: &str) -> bool {
        lines.iter().any(|l| l == want)
    }

    fn cache(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-check-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        dir
    }

    fn card(dir: &Path, id: &str, theme: &str, tone: &str, rows: u16, session: &str) {
        let call = serde_json::json!({ "v": 1, "form": "column", "title": ROW_VALUE,
                                       "claim": { "kind": "change", "tone": tone } });
        card_with(dir, id, theme, &call, rows, session);
    }

    fn card_with(
        dir: &Path,
        id: &str,
        theme: &str,
        call: &serde_json::Value,
        rows: u16,
        session: &str,
    ) {
        let meta = serde_json::json!({
            "cols": 58, "rows": rows, "title": ROW_VALUE, "frames": 0,
            "session": session, "theme": theme,
        });
        let call = serde_json::json!({
            "call": call,
            "omni": [true],
            "look": { "term_cols": 154, "term_rows": 50, "cell_px": [16, 32], "scale": 2.0 },
        });
        let cards = dir.join("cards");
        std::fs::write(cards.join(format!("{id}.json")), meta.to_string()).unwrap();
        std::fs::write(cards.join(format!("{id}.call.json")), call.to_string()).unwrap();
        std::fs::write(cards.join(format!("{id}.png")), b"png").unwrap();
    }

    #[test]
    fn check_names_rex_and_its_route_with_no_replies() {
        let dir = cache("rex");
        let lines = run(&[("TERM_PROGRAM", "rex")], &dir, None);
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("pass terminal: rex, route kitty-precut")),
            "{lines:#?}"
        );
    }

    #[test]
    fn a_terminal_that_proves_no_scale_names_the_setting_and_a_saved_one_is_named() {
        // Warp proves none, and on this machine no display is asked.
        let dir = cache("scale");
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, Some((8, 16)));
        assert!(
            has(
                &lines,
                "pass scale: 2 device px per CSS px, the default; the terminal reported no scale; \
                 on a 1x display, set it to 1 with tiles setup --scale 1"
            ),
            "{lines:#?}"
        );
        // Displays asked that gave no one scale say so.
        let lines = run_on(
            &[("TERM_PROGRAM", "WarpTerminal")],
            &dir,
            Some((8, 16)),
            &[],
            || crate::displays::Displays::NoScale,
            None,
        );
        assert!(
            has(
                &lines,
                "pass scale: 2 device px per CSS px, the default; the terminal reported no scale \
                 and the displays gave none (mixed scales, or no answer); on a 1x display, set it \
                 to 1 with tiles setup --scale 1"
            ),
            "{lines:#?}"
        );
        let config = dir.join("config");
        let c = config.display().to_string();
        tiles_mcp::settings::save_scale(&|k| (k == "TILES_CONFIG_DIR").then(|| c.clone()), Some(1))
            .unwrap();
        let lines = run(
            &[("TERM_PROGRAM", "WarpTerminal"), ("TILES_CONFIG_DIR", &c)],
            &dir,
            Some((8, 16)),
        );
        assert!(
            has(
                &lines,
                "pass scale: 1 device px per CSS px, from the saved setting (tiles setup --scale)"
            ),
            "{lines:#?}"
        );
        // Warp's window is read as points at the saved scale.
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("pass cell size: 8x16 device px, from")),
            "{lines:#?}"
        );
        // With no window either, the server's default cell at that scale.
        let lines = run(
            &[("TERM_PROGRAM", "WarpTerminal"), ("TILES_CONFIG_DIR", &c)],
            &dir,
            None,
        );
        assert!(
            lines.iter().any(|l| l.starts_with(
                "fail cell size: the terminal reported none, so cards use 8x16 device px, the \
                 default 8x16 CSS px at the scale (cell-size reply: none;"
            )),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cell size line names `TILES_CELL_PX` only when the size came from
    /// that variable; a size the terminal gave is named by its source alone,
    /// and a value the card server ignores names the cell cards use, failing
    /// unless cards show in the window beside the terminal.
    #[test]
    fn cell_size_names_tiles_cell_px_only_when_it_is_set() {
        let dir = cache("cell-px");
        let window = Some((8, 16));
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, window);
        let line = lines
            .iter()
            .find(|l| l.contains("cell size:"))
            .expect("a cell size line");
        assert_eq!(
            line,
            "pass cell size: 16x32 device px, from the window size, read as points (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)"
        );
        assert!(!line.contains("TILES_CELL_PX"), "{line}");
        let lines = run(
            &[("TERM_PROGRAM", "WarpTerminal"), ("TILES_CELL_PX", "20x40")],
            &dir,
            window,
        );
        assert!(
            has(
                &lines,
                "pass cell size: 20x40 device px, from TILES_CELL_PX (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)"
            ),
            "{lines:#?}"
        );
        // A value the card server does not take keeps its default cell, so
        // the line fails and names that cell, not the value.
        for bad in ["abc", "0x0", "500x900", ""] {
            let lines = run(
                &[("TERM_PROGRAM", "WarpTerminal"), ("TILES_CELL_PX", bad)],
                &dir,
                window,
            );
            let want = format!(
                "fail cell size: TILES_CELL_PX={bad} is not a cell size cards take (WxH device px, 2-200 by 2-400), so cards use 16x32 device px, the default cell (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)"
            );
            assert!(has(&lines, &want), "{bad:?}: {lines:#?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn warp_reads_its_window_as_points_and_tiles_run_draws_for_every_harness() {
        let dir = cache("warp");
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, Some((8, 16)));
        assert!(
            has(&lines, "pass version: tiles 0.0.0 is release v0.0.0"),
            "{lines:#?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("pass terminal: warp, route kitty-precut")),
            "{lines:#?}"
        );
        assert!(has(
            &lines,
            "pass graphics: kitty yes, sixel no, for the kitty-precut route"
        ));
        assert!(
            has(
                &lines,
                "pass cell size: 16x32 device px, from the window size, read as points (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)"
            ),
            "{lines:#?}"
        );
        assert!(has(
            &lines,
            "pass rows: TILES_ROWS=50 on the kitty-precut route, so a card stands at most 40 rows"
        ));
        assert!(
            has(&lines, "pass pi: /opt/bin/pi, drawn by tiles run"),
            "{lines:#?}"
        );
        assert!(has(
            &lines,
            "pass claude: /opt/bin/claude, drawn by tiles run"
        ));
        assert!(has(
            &lines,
            "pass opencode: /opt/bin/opencode, drawn by tiles run"
        ));
        assert!(!lines.iter().any(|l| l.contains("codex")));
        assert!(has(
            &lines,
            &format!(
                "pass theme: {}, the default, for every coding tool",
                Theme::default().name()
            )
        ));
        let cards = dir.join("cards").display().to_string();
        assert!(
            has(&lines, &format!("pass cards: {cards}, 0 saved")),
            "{lines:#?}"
        );
        let silent = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, None);
        assert!(
            has(
                &silent,
                "fail cell size: the terminal reported none, so cards use 16x32 device px (cell-size reply: none; window size: none)"
            ),
            "{silent:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sixel_terminal_gets_no_rows_and_keeps_its_window_as_pixels() {
        let dir = cache("sixel");
        let lines = run(
            &[("TILES_TERMINAL", "foot"), ("TILES_ROUTE", "sixel")],
            &dir,
            Some((16, 32)),
        );
        assert!(
            has(
                &lines,
                "pass rows: the sixel route draws a tall card cut at the screen's edge, so it gets no TILES_ROWS"
            ),
            "{lines:#?}"
        );
        assert!(
            has(
                &lines,
                "pass cell size: 16x32 device px, from the window size in pixels (cell-size reply: none; window size: 16x32 per cell, as device px 16x32)"
            ),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kitty_keeps_its_reply_and_needs_no_rows() {
        let dir = cache("kitty");
        let lines = run(
            &[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "1")],
            &dir,
            Some((18, 36)),
        );
        assert!(
            has(
                &lines,
                "pass rows: the kitty-placeholders route scrolls a whole card, so it needs no TILES_ROWS"
            ),
            "{lines:#?}"
        );
        assert!(
            has(&lines, "pass pi: /opt/bin/pi, drawn by tiles run"),
            "{lines:#?}"
        );
        assert!(has(
            &lines,
            "pass claude: /opt/bin/claude, drawn by tiles run"
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_text_route_scrolls_no_card_and_needs_no_rows() {
        let dir = cache("text");
        let lines = run(
            &[("TILES_TERMINAL", "foot"), ("TILES_ROUTE", "text")],
            &dir,
            None,
        );
        assert!(
            has(&lines, "pass rows: the text route needs no TILES_ROWS"),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_card_shows_its_theme_and_tone_and_never_a_row_value() {
        let dir = cache("cards");
        let default = Theme::default().name();
        card(&dir, "f1099b", default, "bad", 25, "00000000000000aa");
        card(&dir, "a1b2c3", default, "good", 45, "00000000000000aa");
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, Some((8, 16)));
        assert!(
            has(
                &lines,
                &format!(
                    "pass card f1099b: column, {default} theme, a bad-news claim (its highlight is red on purpose), 25 rows of 50, at most 40"
                )
            ),
            "{lines:#?}"
        );
        assert!(
            has(
                &lines,
                &format!(
                    "fail card a1b2c3: column, {default} theme, a good-news claim (highlighted in the accent), 45 rows of 50, at most 40"
                )
            ),
            "{lines:#?}"
        );
        assert!(
            lines.iter().all(|l| !l.contains("tiles cache clear")),
            "{lines:#?}"
        );
        assert!(lines.iter().all(|l| !l.contains(ROW_VALUE)), "{lines:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A card saved in another theme is checked like any other: it fails
    /// only when taller than its terminal allowed, says which theme it was
    /// saved in, and one line names the command that removes every card.
    #[test]
    fn a_saved_card_in_another_theme_keeps_its_row_check_and_names_its_theme() {
        let dir = cache("other-theme");
        let now = Theme::default().name();
        let other = Theme::all()
            .iter()
            .map(|t| t.name())
            .find(|n| *n != now)
            .unwrap();
        card(&dir, "cc0001", other, "neutral", 25, "00000000000000aa");
        card(&dir, "cc0002", other, "neutral", 45, "00000000000000aa");
        card(&dir, "cc0003", "night2", "neutral", 25, "00000000000000aa");
        card(&dir, "cc0004", now, "good", 25, "00000000000000aa");
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, Some((8, 16)));
        for want in [
            format!(
                "pass card cc0001: column, saved in the {other} theme, not {now}, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40"
            ),
            format!(
                "fail card cc0002: column, saved in the {other} theme, not {now}, a neutral claim (highlighted in the accent), 45 rows of 50, at most 40"
            ),
            format!(
                "pass card cc0003: column, saved in the night2 theme, not {now}, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40"
            ),
            format!(
                "pass card cc0004: column, {now} theme, a good-news claim (highlighted in the accent), 25 rows of 50, at most 40"
            ),
        ] {
            assert!(has(&lines, &want), "{want}\n{lines:#?}");
        }
        let clear: Vec<_> = lines
            .iter()
            .filter(|l| l.contains("tiles cache clear"))
            .collect();
        assert_eq!(
            clear,
            ["pass saved cards: tiles cache clear removes every saved card"]
        );
        assert!(lines.iter().all(|l| !l.contains(ROW_VALUE)), "{lines:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A card whose meta names no valid theme, or does not parse, passes
    /// when it fits, as "no saved theme", and never prints what it held.
    #[test]
    fn a_saved_card_with_no_valid_theme_says_no_saved_theme() {
        let dir = cache("no-theme");
        let cards = dir.join("cards");
        card(&dir, "cc0005", "unused", "neutral", 25, "00000000000000aa");
        let meta = serde_json::json!({ "cols": 58, "rows": 25, "title": ROW_VALUE, "frames": 0 });
        std::fs::write(cards.join("cc0005.json"), meta.to_string()).unwrap();
        card(&dir, "cc0006", "unused", "neutral", 25, "00000000000000aa");
        std::fs::write(
            cards.join("cc0006.json"),
            format!("{{\"theme\": \"{ROW_VALUE}"),
        )
        .unwrap();
        card(&dir, "cc0007", ROW_VALUE, "neutral", 25, "00000000000000aa");
        let lines = run(&[("TERM_PROGRAM", "WarpTerminal")], &dir, Some((8, 16)));
        for want in [
            "pass card cc0005: column, no saved theme, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40",
            "pass card cc0006: column, no saved theme, a neutral claim (highlighted in the accent), rows unknown",
            "pass card cc0007: column, no saved theme, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40",
        ] {
            assert!(has(&lines, want), "{want}\n{lines:#?}");
        }
        let clear: Vec<_> = lines
            .iter()
            .filter(|l| l.contains("tiles cache clear"))
            .collect();
        assert_eq!(
            clear,
            ["pass saved cards: tiles cache clear removes every saved card"]
        );
        assert!(lines.iter().all(|l| !l.contains(ROW_VALUE)), "{lines:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_board_names_every_claim_with_bad_news_first() {
        let dir = cache("claims");
        let claim = |tone: &str| {
            serde_json::json!({ "v": 1, "form": "column", "title": ROW_VALUE,
                                "claim": { "kind": "change", "tone": tone } })
        };
        let board = |tones: &[&str]| {
            let mut first = claim(tones[0]);
            let row: Vec<_> = tones[1..].iter().map(|t| claim(t)).collect();
            first["row"] = serde_json::Value::Array(row);
            first
        };
        for (id, call) in [
            ("aa0001", board(&["good", "bad"])),
            ("aa0002", board(&["good", "good"])),
            ("aa0003", board(&["bad", "bad"])),
            ("aa0004", board(&["neutral", "bad", "good", "bad"])),
            (
                "aa0005",
                serde_json::json!({ "v": 1, "form": "column", "title": ROW_VALUE }),
            ),
        ] {
            card_with(&dir, id, "dark", &call, 25, "00000000000000aa");
        }
        let lines = run(&[("TILES_THEME", "dark")], &dir, None);
        for want in [
            "card aa0001: column, dark theme, a bad-news claim (its highlight is red on purpose) and a good-news claim (highlighted in the accent), 25 rows of 50, at most 40",
            "card aa0002: column, dark theme, good-news claims (highlighted in the accent), 25 rows of 50, at most 40",
            "card aa0003: column, dark theme, bad-news claims (their highlights are red on purpose), 25 rows of 50, at most 40",
            "card aa0004: column, dark theme, bad-news claims (their highlights are red on purpose) and good-news and neutral claims (highlighted in the accent), 25 rows of 50, at most 40",
            "card aa0005: column, dark theme, no claim given, 25 rows of 50, at most 40",
        ] {
            assert!(has(&lines, &format!("pass {want}")), "{want}\n{lines:#?}");
        }
        assert!(lines.iter().all(|l| !l.contains("tone")), "{lines:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_card_reads_each_claim_as_the_card_drew_it() {
        let dir = cache("loose-claims");
        let claim = |claim: serde_json::Value| serde_json::json!({ "v": 1, "form": "column", "title": ROW_VALUE, "claim": claim });
        let mut bad_board = claim(serde_json::json!({ "kind": "change", "tone": "bad" }));
        bad_board["row"] = serde_json::json!([claim(
            serde_json::json!({ "kind": "change", "tone": "Bad" })
        )]);
        for (id, call) in [
            (
                "bb0001",
                claim(serde_json::json!({ "kind": "change", "tone": " Bad " })),
            ),
            ("bb0002", bad_board),
            ("bb0003", claim(serde_json::json!({ "kind": "change" }))),
            (
                "bb0004",
                claim(serde_json::json!({ "kind": "change", "tone": "loud" })),
            ),
        ] {
            card_with(&dir, id, "dark", &call, 25, "00000000000000aa");
        }
        let lines = run(&[("TILES_THEME", "dark")], &dir, None);
        for want in [
            "card bb0001: column, dark theme, a bad-news claim (its highlight is red on purpose), 25 rows of 50, at most 40",
            "card bb0002: column, dark theme, bad-news claims (their highlights are red on purpose), 25 rows of 50, at most 40",
            "card bb0003: column, dark theme, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40",
            "card bb0004: column, dark theme, a neutral claim (highlighted in the accent), 25 rows of 50, at most 40",
        ] {
            assert!(has(&lines, &format!("pass {want}")), "{want}\n{lines:#?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_call_with_an_empty_form_or_none_is_named_several_cards() {
        let dir = cache("empty-form");
        for (id, call) in [
            (
                "cc0001",
                serde_json::json!({ "v": 1, "form": "", "title": ROW_VALUE }),
            ),
            ("cc0002", serde_json::json!({ "v": 1, "title": ROW_VALUE })),
        ] {
            card_with(&dir, id, "dark", &call, 25, "00000000000000aa");
        }
        let lines = run(&[("TILES_THEME", "dark")], &dir, None);
        for id in ["cc0001", "cc0002"] {
            let want = format!(
                "pass card {id}: several cards, dark theme, no claim given, 25 rows of 50, at most 40"
            );
            assert!(has(&lines, &want), "{want}\n{lines:#?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One trace file, rewritten case by case.
    fn the_trace_check_reads_the_last_session_only() {
        let dir = cache("trace");
        card(
            &dir,
            "aaaaaa",
            Theme::default().name(),
            "neutral",
            20,
            "00000000000000aa",
        );
        card(
            &dir,
            "bbbbbb",
            Theme::default().name(),
            "neutral",
            20,
            "00000000000000bb",
        );
        card(
            &dir,
            "cccccc",
            Theme::default().name(),
            "neutral",
            20,
            "00000000000000bb",
        );
        let trace = dir.join("trace.txt");
        // The later session's line ends in what detection ignored.
        let header = |s| {
            let ignored = (s == 0xbb).then_some(tiles_term::detect::STRAY_HERDR);
            crate::wrap::trace_header(
                s,
                tiles_term::detect::Route::KittyPrecut,
                (50, 154),
                ignored,
            )
        };
        let first = format!(
            "{}\n   10.0 aaaaaa whole: its block is on screen with its card\n",
            header(0xaa)
        );
        let path = trace.display().to_string();
        let vars = [
            ("TERM_PROGRAM", "WarpTerminal"),
            ("TILES_TRACE", path.as_str()),
        ];
        std::fs::write(&trace, &first).unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!("pass trace: the last session in {path} saw its 1 card whole: aaaaaa")
            ),
            "{lines:#?}"
        );
        std::fs::write(
            &trace,
            format!(
                "{first}{}\n   12.0 bbbbbb whole: its block is on screen with its card\n",
                header(0xbb)
            ),
        )
        .unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!(
                    "fail trace: the last session in {path} made 2 cards and never saw cccccc whole, so it stayed blank"
                )
            ),
            "{lines:#?}"
        );
        std::fs::write(
            &trace,
            format!(
                "{first}{}\n   12.0 bbbbbb whole: its block is on screen with its card\n   13.0 cccccc whole: its block is on screen with its card\n",
                header(0xbb)
            ),
        )
        .unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!(
                    "pass trace: the last session in {path} saw all 2 cards whole: bbbbbb, cccccc"
                )
            ),
            "{lines:#?}"
        );
        std::fs::write(&trace, format!("{}\n", header(0xaa))).unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!(
                    "fail trace: the last session in {path} made 1 card and never saw aaaaaa whole, so it stayed blank"
                )
            ),
            "{lines:#?}"
        );
        // A session that gave up, after its card was seen whole or before.
        std::fs::write(
            &trace,
            format!(
                "{first}{}\n   12.0 bbbbbb whole: its block is on screen with its card\ncompose: gave up, the screen model kept failing\n",
                header(0xbb)
            ),
        )
        .unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!(
                    "fail trace: the last session in {path} gave up the invisible screen (the screen model kept failing), so it showed no card from then on"
                )
            ),
            "{lines:#?}"
        );
        std::fs::write(&trace, format!("{}\n", header(0xcc))).unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!("fail trace: the last session in {path} made no card")
            ),
            "{lines:#?}"
        );
        std::fs::write(&trace, "  1.0 aaaaaa whole:\n").unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("fail trace:") && l.contains("has no session"))
        );
        let lines = run(&[("TILES_TRACE", "/nonexistent/trace")], &dir, None);
        assert!(!lines.iter().any(|l| l.contains("trace:")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A card that takes the text route is drawn by no screen, so no trace
    /// says it whole: the session's other cards alone are counted.
    #[test]
    fn the_trace_check_counts_no_card_that_takes_the_text_route() {
        let dir = cache("trace-text-route");
        for id in ["dddddd", "eeeeee"] {
            card(
                &dir,
                id,
                Theme::default().name(),
                "neutral",
                20,
                "00000000000000dd",
            );
        }
        let geometry = dir.join("cards").join("dddddd.json");
        let mut meta: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&geometry).unwrap()).unwrap();
        meta["text_route"] = true.into();
        std::fs::write(&geometry, meta.to_string()).unwrap();
        let trace = dir.join("trace.txt");
        let header =
            crate::wrap::trace_header(0xdd, tiles_term::detect::Route::Text, (50, 154), None);
        let path = trace.display().to_string();
        let vars = [
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("TILES_TRACE", path.as_str()),
        ];
        std::fs::write(
            &trace,
            format!("{header}\n   12.0 eeeeee whole: its block is on screen with its card\n"),
        )
        .unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!("pass trace: the last session in {path} saw its 1 card whole: eeeeee")
            ),
            "{lines:#?}"
        );
        std::fs::write(&trace, format!("{header}\n")).unwrap();
        let lines = run(&vars, &dir, None);
        assert!(
            has(
                &lines,
                &format!(
                    "fail trace: the last session in {path} made 1 card and never saw eeeeee whole, so it stayed blank"
                )
            ),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session whose cards all took the text route sent each to the
    /// person as text: the trace line passes and names them; one that
    /// saved no card still made none.
    #[test]
    fn the_trace_check_passes_a_session_whose_cards_all_went_out_as_text() {
        let dir = cache("trace-all-text");
        let session = |s: u64| format!("{s:016x}");
        for (id, s) in [("a1a1a1", 0xd1), ("b2b2b2", 0xd2), ("c3c3c3", 0xd2)] {
            card(
                &dir,
                id,
                Theme::default().name(),
                "neutral",
                20,
                &session(s),
            );
            let geometry = dir.join("cards").join(format!("{id}.json"));
            let mut meta: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&geometry).unwrap()).unwrap();
            meta["text_route"] = true.into();
            std::fs::write(&geometry, meta.to_string()).unwrap();
        }
        let trace = dir.join("trace.txt");
        let path = trace.display().to_string();
        let vars = [
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("TILES_TRACE", path.as_str()),
        ];
        let header =
            |s| crate::wrap::trace_header(s, tiles_term::detect::Route::Text, (50, 154), None);
        for (s, want) in [
            (
                0xd1,
                format!(
                    "pass trace: the last session in {path} sent its 1 card as text, not drawn: a1a1a1"
                ),
            ),
            (
                0xd2,
                format!(
                    "pass trace: the last session in {path} sent all 2 cards as text, not drawn: b2b2b2, c3c3c3"
                ),
            ),
            (
                0xd3,
                format!("fail trace: the last session in {path} made no card"),
            ),
        ] {
            std::fs::write(&trace, format!("{}\n", header(s))).unwrap();
            let lines = run(&vars, &dir, None);
            assert!(has(&lines, &want), "{want}\n{lines:#?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_opencode_lines_name_its_server_and_an_install_beside_it() {
        use crate::opencode::{Cli, Found};
        let dir = cache("opencode");
        let env = |k: &str| (k == "TERM_PROGRAM").then(|| "WarpTerminal".to_string());
        let which = |p: &str| (p == "opencode").then(|| PathBuf::from("/u/.local/bin/opencode"));
        let lines = |found: &Found, install: Option<&str>| {
            report(&Inputs {
                env: &env,
                replies: None,
                not_asked: Some("not a terminal"),
                screen: crate::run::Screen {
                    size: (24, 100),
                    window: None,
                    displays: crate::displays::none,
                },
                which: &which,
                cache: Ok(dir.clone()),
                tag: None,
                opencode: Some(found),
                opencode_install: install.map(|f| OpencodeInstall::Installed(PathBuf::from(f))),
                reduce_motion: None,
                versions: &[],
                macos: false,
                copies: None,
            })
        };
        let launcher = Found {
            cli: Some(Cli::Launcher),
            version: Some("2.0.32".into()),
        };
        let out = lines(&launcher, None);
        assert!(
            has(
                &out,
                "pass opencode server: OpenCode 2.0.32 runs as a background service, so tiles run starts it with --standalone to load Tiles in each session; tested with 2.0.32"
            ),
            "{out:#?}"
        );
        assert!(!out.iter().any(|l| l.contains("opencode install")));
        let out = lines(&launcher, Some("/u/.config/opencode/config.json"));
        assert!(
            out.iter().any(|l| l.starts_with(
                "fail opencode install: /u/.config/opencode/config.json also holds a tiles server, and which of the two this OpenCode keeps is not tested yet;"
            )),
            "{out:#?}"
        );
        let public = Found {
            cli: Some(Cli::Public),
            version: Some("1.19.3".into()),
        };
        let out = lines(&public, None);
        assert!(
            !out.iter().any(|l| l.contains("opencode install")),
            "{out:#?}"
        );
        let out = lines(&public, Some("/u/.config/opencode/config.json"));
        assert!(
            has(
                &out,
                "pass opencode install: /u/.config/opencode/config.json also holds a tiles server; tiles run's own takes over in its sessions"
            ),
            "{out:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One file, read by each OpenCode kind in turn.
    fn a_commented_opencode_config_keeps_the_opencode_install_line() {
        use crate::install::Dirs;
        use crate::opencode::{Cli, Found};

        let dir = cache("opencode-jsonc");
        let dirs = Dirs {
            home: dir.join("home"),
            config_home: dir.join("xdg"),
            codex_home: dir.join("codex"),
        };
        let file = dirs.opencode_file();
        let commented = br#"{
  // User comment in OpenCode config.json
  "$schema": "https://opencode.ai/config.json",
  /* Block comment */
  "mcp": {
    "tiles": {
      "type": "local",
      "command": ["/opt/tiles", "mcp"],
      "enabled": true,
    },
  },
}
"#;
        crate::addons::write_file(&file, commented).unwrap();

        let env = |k: &str| (k == "TERM_PROGRAM").then(|| "WarpTerminal".to_string());
        let which = |p: &str| (p == "opencode").then(|| PathBuf::from("/u/.local/bin/opencode"));
        let run_check = |found: &Found| {
            report(&Inputs {
                env: &env,
                replies: None,
                not_asked: Some("not a terminal"),
                screen: crate::run::Screen {
                    size: (24, 100),
                    window: None,
                    displays: crate::displays::none,
                },
                which: &which,
                cache: Ok(dir.clone()),
                tag: None,
                opencode: Some(found),
                opencode_install: dirs.opencode_install(),
                reduce_motion: None,
                versions: &[],
                macos: false,
                copies: None,
            })
        };

        let launcher = Found {
            cli: Some(Cli::Launcher),
            version: Some("2.0.32".into()),
        };
        let out = run_check(&launcher);
        assert!(
            has(
                &out,
                &format!(
                    "fail opencode install: {} also holds a tiles server, and which of the two this OpenCode keeps is not tested yet; run tiles setup to remove it",
                    file.display()
                )
            ),
            "{out:#?}"
        );

        let not_provably_tiles = br#"{
  "theme": "dark",
  "mcp": {
    "tiles": {
      "type": "local",
      "command": ["/opt/tiles", "mcp", "--verbose"],
    },
  },
}
"#;
        crate::addons::write_file(&file, not_provably_tiles).unwrap();
        let out = run_check(&launcher);
        assert!(
            has(
                &out,
                &format!(
                    "fail opencode install: {} also holds a tiles server, and which of the two this OpenCode keeps is not tested yet; move the file aside, or run a tiles run opencode session with TILES_TRACE set and read its trace line",
                    file.display()
                )
            ),
            "{out:#?}"
        );
        crate::addons::write_file(&file, commented).unwrap();

        let public = Found {
            cli: Some(Cli::Public),
            version: Some("1.19.5".into()),
        };
        let out = run_check(&public);
        assert!(
            has(
                &out,
                &format!(
                    "pass opencode install: {} also holds a tiles server; tiles run's own takes over in its sessions",
                    file.display()
                )
            ),
            "{out:#?}"
        );

        let without_tiles = br#"{
  // Commented config without a tiles server
  "theme": "dark",
}
"#;
        crate::addons::write_file(&file, without_tiles).unwrap();
        let out = run_check(&launcher);
        assert!(
            !out.iter().any(|l| l.contains("opencode install")),
            "{out:#?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unparseable_opencode_config_that_names_tiles_fails_with_the_file_and_error() {
        use crate::install::Dirs;
        use crate::opencode::{Cli, Found};

        let dir = cache("opencode-unparseable");
        let dirs = Dirs {
            home: dir.join("home"),
            config_home: dir.join("xdg"),
            codex_home: dir.join("codex"),
        };
        let file = dirs.opencode_file();
        let env = |k: &str| (k == "TERM_PROGRAM").then(|| "WarpTerminal".to_string());
        let which = |p: &str| (p == "opencode").then(|| PathBuf::from("/u/.local/bin/opencode"));
        let run_check = |found: &Found| {
            report(&Inputs {
                env: &env,
                replies: None,
                not_asked: Some("not a terminal"),
                screen: crate::run::Screen {
                    size: (24, 100),
                    window: None,
                    displays: crate::displays::none,
                },
                which: &which,
                cache: Ok(dir.clone()),
                tag: None,
                opencode: Some(found),
                opencode_install: dirs.opencode_install(),
                reduce_motion: None,
                versions: &[],
                macos: false,
                copies: None,
            })
        };
        let launcher = Found {
            cli: Some(Cli::Launcher),
            version: Some("2.0.32".into()),
        };
        let public = Found {
            cli: Some(Cli::Public),
            version: Some("1.19.5".into()),
        };

        for (raw, error) in [
            (
                b"{\"mcp\": {\"tiles\": {\"timeout\": {env:MS}}}}".as_slice(),
                "key must be a string",
            ),
            (
                b"{\"mcp\": {\"tiles\": {}} /* unterminated",
                "unterminated block comment",
            ),
            (b"{\"mcp\": {\"tiles\": {}}} // \xff\xfe", "invalid UTF-8"),
        ] {
            crate::addons::write_file(&file, raw).unwrap();
            for found in [&launcher, &public] {
                let out = run_check(found);
                assert!(
                    out.iter().any(|l| l.starts_with(&format!(
                        "fail opencode install: {} could not be parsed (",
                        file.display()
                    )) && l.contains(error)),
                    "{raw:?}: {out:#?}"
                );
            }
        }

        crate::addons::write_file(&file, b"{\"mcp\": {\"db\": {\"port\": {env:PORT}}}}").unwrap();
        for found in [&launcher, &public] {
            let out = run_check(found);
            assert!(
                !out.iter().any(|l| l.contains("opencode install")),
                "{out:#?}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_no_terminal_to_ask_the_graphics_line_names_dev_tty() {
        let dir = cache("no-tty");
        let env = |k: &str| (k == "TERM_PROGRAM").then(|| "WarpTerminal".to_string());
        let which = |_: &str| None;
        let why = "stdin or stdout is not a terminal and /dev/tty cannot be opened: Device not configured (os error 6)";
        let lines = report(&Inputs {
            env: &env,
            replies: None,
            not_asked: Some(why),
            screen: crate::run::Screen {
                size: (24, 100),
                window: None,
                displays: crate::displays::none,
            },
            which: &which,
            cache: Ok(dir.clone()),
            tag: None,
            opencode: None,
            opencode_install: None,
            reduce_motion: None,
            versions: &[],
            macos: false,
            copies: None,
        });
        assert!(
            has(&lines, &format!("fail graphics: not asked; {why}")),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR-032: a harness version Tiles was not proved on fails the line
    /// after its harness, one that cannot be read passes and says so, and
    /// `OpenCode`'s stays the `opencode server:` line.
    #[test]
    fn each_harness_version_gets_a_line_after_its_harness() {
        let dir = cache("versions");
        let warp = [("TERM_PROGRAM", "WarpTerminal")];
        let versions = [
            (Harness::Pi, Some("1.3.4".to_string())),
            (Harness::OpenCode, Some("1.19.3".to_string())),
            (Harness::Claude, Some("2.2.0".to_string())),
        ];
        let lines = run_with(&warp, &dir, None, &versions);
        let at = |want: &str| {
            lines
                .iter()
                .position(|l| l == want)
                .unwrap_or_else(|| panic!("{want}\n{}", lines.join("\n")))
        };
        assert_eq!(
            at("pass pi version: Pi 1.3.4; Tiles is tested with 1.3.0"),
            at("pass pi: /opt/bin/pi, drawn by tiles run") + 1
        );
        assert_eq!(
            at(
                "fail claude version: Claude Code 2.2.0; Tiles is tested with 2.1.354, so a card may draw wrong"
            ),
            at("pass claude: /opt/bin/claude, drawn by tiles run") + 1
        );
        assert!(!lines.iter().any(|l| l.contains("opencode version")));
        assert!(
            !lines.iter().any(|l| l.contains("codex version")),
            "codex is not on PATH"
        );
        let lines = run_with(&warp, &dir, None, &[(Harness::Claude, None)]);
        assert!(has(
            &lines,
            "pass claude version: claude --version could not be read; Tiles is tested with 2.1.354"
        ));
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hostile/text.json"
        );
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for e in json["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap())
        {
            let lines = run_with(&warp, &dir, None, &[(Harness::Pi, Some(e.to_string()))]);
            assert!(
                lines
                    .iter()
                    .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                "{e:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_tag_fails_the_version_check_and_a_source_build_passes() {
        assert_eq!(
            super::version(Some("v0.1.1")),
            "fail version: tiles 0.0.0 is not release v0.1.1"
        );
        assert_eq!(
            super::version(None),
            "pass version: tiles 0.0.0, built from source (no release tag)"
        );
    }

    #[test]
    fn hostile_environment_values_are_printed_plain() {
        let dir = cache("hostile");
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hostile/text.json"
        );
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for e in json["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap())
        {
            for key in [
                "TILES_CELL_PX",
                "TILES_TERMINAL",
                "TILES_ROUTE",
                "TILES_THEME",
                "TILES_CACHE_DIR",
            ] {
                let lines = run(&[("TERM_PROGRAM", "WarpTerminal"), (key, e)], &dir, None);
                assert!(
                    lines
                        .iter()
                        .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                    "{key} {e:?}"
                );
            }
            // What OpenCode answers and where its config sits are printed too.
            let env = |_: &str| None;
            let which = |_: &str| None;
            let found = crate::opencode::Found {
                cli: None,
                version: Some(e.to_string()),
            };
            for install in [
                OpencodeInstall::Installed(PathBuf::from(e)),
                OpencodeInstall::Unparseable {
                    file: PathBuf::from(e),
                    error: e.to_string(),
                },
            ] {
                let lines = report(&Inputs {
                    env: &env,
                    replies: None,
                    not_asked: Some(e),
                    screen: crate::run::Screen {
                        size: (24, 100),
                        window: None,
                        displays: crate::displays::none,
                    },
                    which: &which,
                    cache: Ok(dir.clone()),
                    tag: Some(e),
                    opencode: Some(&found),
                    opencode_install: Some(install),
                    reduce_motion: None,
                    versions: &[],
                    macos: false,
                    copies: None,
                });
                assert!(
                    lines
                        .iter()
                        .any(|l| l.starts_with("fail opencode install:"))
                );
                assert!(
                    lines
                        .iter()
                        .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                    "opencode {e:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod snapshot_tests {
    use std::path::{Path, PathBuf};

    use tiles_term::detect::Replies;

    use super::{Inputs, report};
    use crate::harness::Harness;

    /// What Terminal.app answers Tiles' queries: no kitty graphics and no
    /// XTVERSION, only primary device attributes, without sixel.
    const APPLE_TERMINAL: &[u8] = b"\x1b[?1;2c";
    /// What Warp answers: kitty graphics, its XTVERSION name, then device
    /// attributes.
    const WARP: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|Warp\x1b\\\x1b[?62c";

    /// The whole report for `vars`, the terminal's `answers`, `window`'s
    /// cell, the coding tools `installed` with the versions they name, on
    /// macOS or not.
    fn whole(
        vars: &[(&str, &str)],
        answers: &[u8],
        window: Option<(u16, u16)>,
        installed: &[(Harness, &str)],
        macos: bool,
        cache: &Path,
    ) -> Vec<String> {
        asked(vars, Some(answers), window, installed, macos, cache)
    }

    /// [`whole`], where `answers` is `None` when no terminal could be asked.
    fn asked(
        vars: &[(&str, &str)],
        answers: Option<&[u8]>,
        window: Option<(u16, u16)>,
        installed: &[(Harness, &str)],
        macos: bool,
        cache: &Path,
    ) -> Vec<String> {
        let env = |k: &str| {
            vars.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_string())
        };
        let which = |p: &str| {
            installed
                .iter()
                .any(|(h, _)| h.name() == p)
                .then(|| PathBuf::from(format!("/opt/homebrew/bin/{p}")))
        };
        let versions: Vec<(Harness, Option<String>)> = installed
            .iter()
            .filter(|(h, _)| *h != Harness::OpenCode)
            .map(|(h, v)| (*h, Some((*v).to_string())))
            .collect();
        let replies = answers.map(Replies::parse);
        report(&Inputs {
            env: &env,
            replies: replies.as_ref(),
            not_asked: replies
                .is_none()
                .then_some("stdin and stdout are not terminals"),
            screen: crate::run::Screen {
                size: (50, 154),
                window,
                displays: crate::displays::none,
            },
            which: &which,
            cache: Ok(cache.to_path_buf()),
            tag: Some("v0.0.0"),
            opencode: None,
            opencode_install: None,
            reduce_motion: Some(false),
            versions: &versions,
            macos,
            copies: None,
        })
    }

    /// Each coding tool at the newest version Tiles is tested with.
    const ALL: [(Harness, &str); 4] = [
        (Harness::Claude, "2.1.354"),
        (Harness::Codex, "0.174.0"),
        (Harness::OpenCode, "1.19.6"),
        (Harness::Pi, "1.10.0"),
    ];

    fn cache(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tiles-check-snapshot-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        dir
    }

    /// The lines after the version line every snapshot shares: the theme
    /// and the empty card folder.
    fn tail(dir: &Path) -> String {
        format!(
            "pass theme: {}, the default, for every coding tool\npass cards: {}, 0 saved",
            tiles_engine::Theme::default().name(),
            dir.join("cards").display()
        )
    }

    /// Konsole 23.08.5's first round: kitty graphics, its name, its cell
    /// and device attributes. No variable of its own names a terminal.
    const KONSOLE: &[u8] =
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b[?62;1;4c";

    /// What `tiles run` draws with is what check reports: Konsole, which
    /// Tiles does not know, by the kitty graphics it answered, and a herdr
    /// pane as text, though herdr passes kitty graphics on.
    #[test]
    fn check_reports_the_route_tiles_run_draws_with() {
        let dir = cache("drawn");
        let konsole = whole(
            &[("TERM", "xterm-256color"), ("KONSOLE_VERSION", "230805")],
            KONSOLE,
            Some((9, 18)),
            &ALL[..1],
            false,
            &dir,
        );
        let of = |lines: &[String], key: &str| {
            lines
                .iter()
                .find(|l| l.contains(key))
                .cloned()
                .unwrap_or_default()
        };
        assert!(
            of(&konsole, "terminal: ").starts_with("pass terminal: unknown, route kitty-precut ("),
            "{konsole:#?}"
        );
        assert!(
            of(&konsole, "claude: ").ends_with(", drawn by tiles run"),
            "{konsole:#?}"
        );
        let herdr = whole(
            &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1-t1-p2")],
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c",
            Some((9, 18)),
            &ALL[..1],
            false,
            &dir,
        );
        let terminal = of(&herdr, "terminal: ");
        assert!(
            terminal.starts_with("fail terminal: unknown inside herdr, route text (")
                && terminal.contains("drawn as text: herdr is between Tiles and the terminal"),
            "{herdr:#?}"
        );
        assert!(
            of(&herdr, "claude: ").ends_with(", drawn as text by tiles run"),
            "{herdr:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_inline_terminal_passes_with_tiles_run_drawing_for_every_coding_tool() {
        let dir = cache("warp");
        let lines = whole(
            &[("TERM_PROGRAM", "WarpTerminal")],
            WARP,
            Some((8, 16)),
            &ALL,
            false,
            &dir,
        );
        assert_eq!(
            lines.join("\n"),
            format!(
                "\
pass version: tiles 0.0.0 is release v0.0.0
pass terminal: warp, route kitty-precut (TERM_PROGRAM=WarpTerminal or WARP_*)
pass graphics: kitty yes, sixel no, for the kitty-precut route
pass cell size: 16x32 device px, from the window size, read as points (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)
pass scale: 2 device px per CSS px, the default; the terminal reported no scale; on a 1x display, set it to 1 with tiles setup --scale 1
pass rows: TILES_ROWS=50 on the kitty-precut route, so a card stands at most 40 rows
pass motion: entrance on the kitty-precut route, 10 frames at 50 ms
pass claude: /opt/homebrew/bin/claude, drawn by tiles run
pass claude version: Claude Code 2.1.354, the version Tiles is tested with
pass codex: /opt/homebrew/bin/codex, drawn by tiles run
pass codex version: Codex 0.174.0, the version Tiles is tested with
pass opencode: /opt/homebrew/bin/opencode, drawn by tiles run
pass pi: /opt/homebrew/bin/pi, drawn by tiles run
pass pi version: Pi 1.10.0, the version Tiles is tested with
{}",
                tail(&dir)
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Terminal.app draws no pictures, so on macOS `tiles run` shows the
    /// cards in a window beside it (ADR-046): every line passes, and the
    /// terminal line says where the cards appear.
    #[test]
    fn terminal_app_on_macos_passes_and_says_cards_show_in_the_window_beside_it() {
        let dir = cache("apple");
        let lines = whole(
            &[("TERM_PROGRAM", "Apple_Terminal")],
            APPLE_TERMINAL,
            None,
            &ALL,
            true,
            &dir,
        );
        assert_eq!(
            lines.join("\n"),
            format!(
                "\
pass version: tiles 0.0.0 is release v0.0.0
pass terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); cards show in a window beside the terminal
pass graphics: kitty not asked, sixel no; the window beside the terminal needs neither
pass cell size: the terminal reported none, so cards use 16x32 device px (cell-size reply: none; window size: none)
pass scale: 2 device px per CSS px, the default; the terminal reported no scale; on a 1x display, set it to 1 with tiles setup --scale 1
pass rows: the text route needs no TILES_ROWS
pass motion: no entrance on the text route
pass claude: /opt/homebrew/bin/claude, drawn as text by tiles run, and shown in the window beside the terminal
pass claude version: Claude Code 2.1.354, the version Tiles is tested with
pass codex: /opt/homebrew/bin/codex, drawn as text by tiles run, and shown in the window beside the terminal
pass codex version: Codex 0.174.0, the version Tiles is tested with
pass opencode: /opt/homebrew/bin/opencode, drawn as text by tiles run, and shown in the window beside the terminal
pass pi: /opt/homebrew/bin/pi, drawn as text by tiles run, and shown in the window beside the terminal
pass pi version: Pi 1.10.0, the version Tiles is tested with
{}",
                tail(&dir)
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `TILES_CELL_PX` cards ignore leaves them at the default cell, which
    /// the window beside Terminal.app shows, so the cell size line passes
    /// there and still names the value.
    #[test]
    fn terminal_app_on_macos_passes_a_tiles_cell_px_cards_ignore() {
        let dir = cache("apple-cell-px");
        let lines = whole(
            &[("TERM_PROGRAM", "Apple_Terminal"), ("TILES_CELL_PX", "abc")],
            APPLE_TERMINAL,
            None,
            &ALL[..1],
            true,
            &dir,
        );
        assert!(
            lines.iter().any(|l| l
                == "pass cell size: TILES_CELL_PX=abc is not a cell size cards take (WxH device px, 2-200 by 2-400), so cards use 16x32 device px, the default cell (cell-size reply: none; window size: none)"),
            "{lines:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With the window turned off, or off macOS, Terminal.app shows no
    /// picture: those lines fail and say each card is drawn as text.
    #[test]
    fn terminal_app_with_no_window_fails_and_says_why() {
        let dir = cache("apple-off");
        let fails = |vars: &[(&str, &str)], macos: bool| -> Vec<String> {
            whole(vars, APPLE_TERMINAL, None, &ALL[..1], macos, &dir)
                .into_iter()
                .filter(|l| l.starts_with("fail "))
                .collect()
        };
        let apple = ("TERM_PROGRAM", "Apple_Terminal");
        assert_eq!(
            fails(&[apple, ("TILES_WINDOW", "off")], true).join("\n"),
            "\
fail terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); TILES_WINDOW is off, so tiles run draws each card as text
fail graphics: kitty not asked, sixel no, for the text route
fail cell size: the terminal reported none, so cards use 16x32 device px (cell-size reply: none; window size: none)"
        );
        assert_eq!(
            fails(&[apple], false).join("\n"),
            "\
fail terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); the text route draws no pictures, so tiles run draws each card as text
fail graphics: kitty not asked, sixel no, for the text route
fail cell size: the terminal reported none, so cards use 16x32 device px (cell-size reply: none; window size: none)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With no terminal to ask, as when a coding tool runs `tiles check`
    /// for the user, Terminal.app on macOS still passes: the window beside
    /// it needs no answer. Off macOS the same lines fail, saying nothing was
    /// asked rather than that the terminal reported nothing.
    #[test]
    fn terminal_app_on_macos_passes_when_no_terminal_could_be_asked() {
        let dir = cache("apple-unasked");
        let apple = [("TERM_PROGRAM", "Apple_Terminal")];
        let lines = asked(&apple, None, None, &ALL[..1], true, &dir);
        assert_eq!(
            lines.join("\n"),
            format!(
                "\
pass version: tiles 0.0.0 is release v0.0.0
pass terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); cards show in a window beside the terminal
pass graphics: not asked (stdin and stdout are not terminals); the window beside the terminal needs no answer
pass cell size: the terminal was not asked, so cards use 16x32 device px (window size: none)
pass scale: 2 device px per CSS px, the default; the terminal was not asked; on a 1x display, set it to 1 with tiles setup --scale 1
pass rows: the text route needs no TILES_ROWS
pass motion: no entrance on the text route
pass claude: /opt/homebrew/bin/claude, drawn as text by tiles run, and shown in the window beside the terminal
pass claude version: Claude Code 2.1.354, the version Tiles is tested with
{}",
                tail(&dir)
            )
        );
        let linux: Vec<String> = asked(&apple, None, None, &ALL[..1], false, &dir)
            .into_iter()
            .filter(|l| l.starts_with("fail "))
            .collect();
        assert_eq!(
            linux.join("\n"),
            "\
fail terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); the text route draws no pictures, so tiles run draws each card as text
fail graphics: not asked; stdin and stdout are not terminals
fail cell size: the terminal was not asked, so cards use 16x32 device px (window size: none)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A terminal that answers the cell-size query is named in plain words,
    /// whether its answer is in device pixels (kitty) or in points (iTerm2
    /// on a Retina display, read by the window's cell).
    #[test]
    fn a_cell_size_reply_is_named_in_plain_words() {
        let dir = cache("cell-reply");
        let kitty = whole(
            &[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "1")],
            b"\x1b_Gi=31;OK\x1b\\\x1b[6;36;18t\x1b[?62c",
            Some((18, 36)),
            &ALL[..1],
            false,
            &dir,
        );
        let iterm = whole(
            &[("TERM_PROGRAM", "iTerm.app")],
            b"\x1b_Gi=31;OK\x1b\\\x1b[6;13;7t\x1b[?62c",
            Some((14, 26)),
            &ALL[..1],
            false,
            &dir,
        );
        let of = |lines: &[String], key: &str| {
            lines
                .iter()
                .find(|l| l.starts_with(key))
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(
            of(&kitty, "pass cell size:"),
            "pass cell size: 18x36 device px, from the terminal's cell-size reply (cell-size reply: 18x36; window size: 18x36 per cell, as device px 18x36)"
        );
        assert_eq!(
            of(&iterm, "pass cell size:"),
            "pass cell size: 14x26 device px, from the window size in pixels, as the terminal reports its cell size in points (cell-size reply: 7x13; window size: 14x26 per cell, as device px 14x26)"
        );
        assert_eq!(
            of(&iterm, "pass scale:"),
            "pass scale: 2 device px per CSS px, from the window's cell over the terminal's cell-size reply in points"
        );
        assert!(
            kitty.iter().chain(&iterm).all(|l| !l.contains("CSI")),
            "{kitty:#?}{iterm:#?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A coding tool that is not installed gets no line and fails nothing;
    /// with none installed, one line says so.
    #[test]
    fn a_coding_tool_that_is_not_installed_gets_no_line() {
        let dir = cache("claude-only");
        let warp = [("TERM_PROGRAM", "WarpTerminal")];
        let lines = whole(&warp, WARP, Some((8, 16)), &ALL[..1], false, &dir);
        assert_eq!(
            lines.join("\n"),
            format!(
                "\
pass version: tiles 0.0.0 is release v0.0.0
pass terminal: warp, route kitty-precut (TERM_PROGRAM=WarpTerminal or WARP_*)
pass graphics: kitty yes, sixel no, for the kitty-precut route
pass cell size: 16x32 device px, from the window size, read as points (cell-size reply: none; window size: 8x16 per cell, read as points 16x32)
pass scale: 2 device px per CSS px, the default; the terminal reported no scale; on a 1x display, set it to 1 with tiles setup --scale 1
pass rows: TILES_ROWS=50 on the kitty-precut route, so a card stands at most 40 rows
pass motion: entrance on the kitty-precut route, 10 frames at 50 ms
pass claude: /opt/homebrew/bin/claude, drawn by tiles run
pass claude version: Claude Code 2.1.354, the version Tiles is tested with
{}",
                tail(&dir)
            )
        );
        let none = whole(&warp, WARP, Some((8, 16)), &[], false, &dir);
        assert_eq!(
            none.iter()
                .filter(|l| l.starts_with("fail "))
                .collect::<Vec<_>>(),
            ["fail coding tools: none of claude, codex, opencode or pi on PATH"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod motion_tests {
    use tiles_term::detect::Replies;

    use super::{Inputs, report};

    /// The report's motion line in `terminal` (`TERM_PROGRAM`) with
    /// `TILES_MOTION` at `setting` and macOS's Reduce Motion at `system`.
    fn motion(terminal: &str, setting: Option<&str>, system: Option<bool>) -> String {
        let env = |k: &str| match k {
            "TERM_PROGRAM" => Some(terminal.to_string()),
            "TILES_MOTION" => setting.map(str::to_string),
            _ => None,
        };
        let which = |_: &str| None;
        let replies = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62c");
        report(&Inputs {
            env: &env,
            replies: Some(&replies),
            not_asked: None,
            screen: crate::run::Screen {
                size: (50, 154),
                window: Some((8, 16)),
                displays: crate::displays::none,
            },
            which: &which,
            cache: Err("no cache".into()),
            tag: None,
            opencode: None,
            opencode_install: None,
            reduce_motion: system,
            versions: &[],
            macos: false,
            copies: None,
        })
        .into_iter()
        .find(|l| l.contains(" motion: "))
        .unwrap_or_default()
    }

    // Ghostty and WezTerm dim a split without the keyboard, cards and all,
    // and only their own config turns that off: check says which line, and
    // in Ghostty the variable that then stops the pane drawing against it.
    #[test]
    fn check_names_the_setting_that_keeps_a_split_at_full_contrast() {
        let splits = |terminal: &str| {
            let env = |k: &str| (k == "TERM_PROGRAM").then(|| terminal.to_string());
            let which = |_: &str| None;
            let replies = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62c");
            let lines = report(&Inputs {
                env: &env,
                replies: Some(&replies),
                not_asked: None,
                screen: crate::run::Screen {
                    size: (50, 154),
                    window: Some((8, 16)),
                    displays: crate::displays::none,
                },
                which: &which,
                cache: Err("no cache".into()),
                tag: None,
                opencode: None,
                opencode_install: None,
                reduce_motion: None,
                versions: &[],
                macos: false,
                copies: None,
            });
            let at = lines.iter().position(|l| l.contains(" splits: "));
            // It stands with the terminal's own lines, after the entrance.
            assert!(at.is_none_or(|at| lines[at - 1].starts_with("pass motion: ")));
            at.map(|at| lines[at].clone())
        };
        assert_eq!(
            splits("ghostty").as_deref(),
            Some(
                "pass splits: Ghostty dims a split while another one has the keyboard, and the \
                 cards in it; to keep them at full contrast, add unfocused-split-opacity = 1 to \
                 its config, then set TILES_SPLIT_OPACITY=off so Tiles stops drawing the pane \
                 against the dim"
            )
        );
        assert_eq!(
            splits("WezTerm").as_deref(),
            Some(
                "pass splits: WezTerm dims a split while another one has the keyboard, and the \
                 cards in it; to keep them at full contrast, add inactive_pane_hsb = \
                 { saturation = 1.0, brightness = 1.0 } to its config"
            )
        );
        // No other terminal is known to dim one.
        for other in [
            "kitty",
            "iTerm.app",
            "WarpTerminal",
            "Apple_Terminal",
            "vscode",
        ] {
            assert_eq!(splits(other), None, "{other}");
        }
    }

    #[test]
    fn check_names_the_entrance_the_route_plays() {
        assert_eq!(
            motion("WarpTerminal", None, Some(false)),
            "pass motion: entrance on the kitty-precut route, 10 frames at 50 ms"
        );
        assert_eq!(
            motion("WarpTerminal", None, Some(true)),
            "pass motion: reduce, 4 frames over 150 ms"
        );
        assert_eq!(
            motion("WarpTerminal", Some("off"), Some(true)),
            "pass motion: off"
        );
        assert_eq!(
            motion("WarpTerminal", Some("on"), Some(true)),
            "pass motion: entrance on the kitty-precut route, 10 frames at 50 ms",
            "TILES_MOTION wins over the system"
        );
    }
}
