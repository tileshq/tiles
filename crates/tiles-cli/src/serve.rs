//! `tiles mcp` (the MCP server on stdio), `tiles card` (one intent to one
//! saved card, for the Pi extension), `tiles theme` and `tiles open`. Both
//! wire the engine, the card cache, the Omni source and the registered
//! sources ([`tiles_mcp::source::Source`]) into `tiles-mcp`; the Omni client
//! is built only when an intent or a browse tool needs it, and only from the
//! user's own configuration (ADR-005, ADR-008), and a source only serves a
//! session while the user has configured it.

use std::cell::OnceCell;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use serde_json::json;
use tiles_intent::source::{OmniSource, Table};
use tiles_mcp::cache::{self, Cache};
use tiles_mcp::card::{self, EnginePainter, Fetched, Look, Query};
use tiles_mcp::failure::Failure;
use tiles_mcp::instructions::{Draw, Reader};
use tiles_mcp::server::{Browse, Server};
use tiles_mcp::source::{Offer, Reach, Source};
use tiles_omni::{
    ConfigError, ENV_CLI_TOKEN, ENV_CLI_URL, Keychain, Login, OmniClient, OmniConfig, env_set,
    env_text,
};

pub(crate) fn env(key: &str) -> Option<String> {
    env_text(key)
}

/// The cache directory this process uses.
pub(crate) fn cache_dir() -> Result<PathBuf, String> {
    cache::default_dir(&env)
        .ok_or_else(|| "no HOME to keep cards under; set TILES_CACHE_DIR".to_string())
}

/// The cache for a command the user typed, whose refusal names the folder.
pub(crate) fn open_cache() -> Result<Cache, String> {
    session_cache().map_err(|e| e.to_person())
}

/// The cache for an answer a model reads, `tiles mcp`'s and `tiles card`'s,
/// whose refusal names no path (ADR-013).
fn session_cache() -> Result<Cache, Failure> {
    Cache::open(&cache_dir().map_err(|e| Failure::from(e.as_str()))?)
}

/// The geometry from the environment, with the conversation's width and
/// the terminal's rows the session's wrapper last wrote
/// ([`crate::wrap::conversation_file`]), so a resize or a harness panel
/// applies to the next card. The rows count only where `tiles run` passed
/// `TILES_ROWS`, on the pre-cut route.
pub(crate) fn look() -> Look {
    let mut look = tiles_mcp::look_from_env(&env);
    let Some(size) = look
        .session
        .zip(cache_dir().ok())
        .and_then(|(session, dir)| {
            std::fs::read_to_string(crate::wrap::conversation_file(&dir, session)).ok()
        })
    else {
        return look;
    };
    #[cfg(feature = "compose")]
    let size = late_cell(size, &mut look);
    let mut parts = size.split_whitespace().map(|p| p.parse::<u16>().ok());
    if let Some(cols) = parts.next().flatten().filter(|c| (10..=1000).contains(c)) {
        look.term_cols = cols;
    }
    if let Some(rows) = parts.next().flatten().filter(|r| (2..=1000).contains(r))
        && look.term_rows.is_some()
    {
        look.term_rows = Some(rows);
    }
    look
}

/// Longest the first card waits for the terminal to answer its cell's size.
#[cfg(feature = "compose")]
const CELL_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

/// The session's file `size` with the cell's size, where a composed session
/// notes one, taken into `look`. `?` is a terminal that has not answered:
/// the first card, and no other, waits for it a moment.
#[cfg(feature = "compose")]
fn late_cell(size: String, look: &mut Look) -> String {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WAITED: AtomicBool = AtomicBool::new(false);
    let mut size = size;
    let pending = |size: &str| size.split_whitespace().nth(2) == Some("?");
    if pending(&size) && !WAITED.swap(true, Ordering::SeqCst) {
        let until = std::time::Instant::now() + CELL_WAIT;
        while pending(&size) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if let Some((session, dir)) = look.session.zip(cache_dir().ok())
                && let Ok(now) =
                    std::fs::read_to_string(crate::wrap::conversation_file(&dir, session))
                && !now.is_empty()
            {
                size = now;
            }
        }
    }
    if let Some((w, h)) = cell_in(&size) {
        look.cell_px = (f32::from(w), f32::from(h));
        // The scale the late answers prove comes with the cell (ADR-140).
        if let Some(scale) = scale_in(&size) {
            look.scale = f32::from(scale);
        }
    }
    size
}

/// The display's scale in the session's file, after the cell: a whole
/// number from 1 to 4.
#[cfg(feature = "compose")]
fn scale_in(size: &str) -> Option<u8> {
    let scale = size.split_whitespace().nth(3)?.parse().ok()?;
    (1..=4).contains(&scale).then_some(scale)
}

/// The cell's size in the session's file, width first.
#[cfg(feature = "compose")]
fn cell_in(size: &str) -> Option<(u16, u16)> {
    let (w, h) = size.split_whitespace().nth(2)?.split_once('x')?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    ((4..=1000).contains(&w) && (8..=1000).contains(&h)).then_some((w, h))
}

#[cfg(all(test, feature = "compose"))]
#[test]
fn a_late_cell_size_is_read_and_anything_else_is_not() {
    assert_eq!(cell_in("84 42 9x18"), Some((9, 18)));
    for bad in [
        "84 42",
        "84 42 ?",
        "84 42 9",
        "84 42 9x",
        "84 42 0x0",
        "84 42 9999x18",
        "",
    ] {
        assert_eq!(cell_in(bad), None, "{bad:?}");
    }
}

#[cfg(all(test, feature = "compose"))]
#[test]
fn a_late_scale_is_read_and_anything_else_is_not() {
    assert_eq!(scale_in("84 42 9x18 1"), Some(1));
    assert_eq!(scale_in("84 42 18x36 2"), Some(2));
    for bad in [
        "84 42 9x18",
        "84 42 9x18 0",
        "84 42 9x18 5",
        "84 42 9x18 1.5",
        "84 42 ? 1x",
    ] {
        assert_eq!(scale_in(bad), None, "{bad:?}");
    }
}

pub(crate) fn draw() -> Draw {
    Draw::from_name(env("TILES_DRAW").as_deref())
}

/// Whether `tiles run`'s companion window shows the cards (ADR-046).
fn companion() -> bool {
    tiles_mcp::companion_from_env(&env)
}

/// The opt-in that lets the values of a card drawn from Omni rows reach the
/// model: `TILES_OMNI_VALUES_TO_MODEL=1`, and nothing else.
pub(crate) fn omni_values() -> bool {
    env("TILES_OMNI_VALUES_TO_MODEL").as_deref() == Some("1")
}

/// The opt-in that lets the values of a card drawn from a file's rows
/// reach the model: `TILES_FILE_VALUES_TO_MODEL=1`, and nothing else
/// (ADR-170).
pub(crate) fn file_values() -> bool {
    env("TILES_FILE_VALUES_TO_MODEL").as_deref() == Some("1")
}

/// Where the Omni CLI's login is and who uses it, as `tiles doctor` and
/// `tiles setup` say it (ADR-071).
pub(crate) const IN_CLI_ENV: &str = "in the Omni CLI environment (OMNI_BASE_URL and OMNI_API_TOKEN, together), for sessions tiles run starts and Codex with Tiles installed only";

/// Why a session that may not use the Omni CLI's login has none.
const NO_LOGIN: &str = "Omni is not configured: run tiles omni set-key <your Omni URL>, or, except under Codex, set TILES_OMNI_URL and TILES_OMNI_API_KEY; the Omni CLI's OMNI_BASE_URL and OMNI_API_TOKEN work only in sessions tiles run starts and in Codex set up by tiles install codex with both set (docs/omni.md)";

/// Why a session set up with Omni, by `tiles run` or the Codex install, whose
/// server got no login has none.
const LOGIN_ABSENT: &str = "Omni is not configured: this session was set up to use Omni but no login reached its server; run tiles omni set-key <your Omni URL>, or, under Codex, which passes on no login but OMNI_BASE_URL and OMNI_API_TOKEN, start it with both set and TILES_OMNI_URL and TILES_OMNI_API_KEY unset; then start the session again (docs/omni.md)";

/// Why a session `tiles run` started without Omni refuses it.
const WITHOUT_OMNI: &str = "tiles run started this session without Omni, so Omni stays off in it; set Omni up where tiles run sees it (docs/omni.md) and start the session again";

/// The Omni login: `TILES_OMNI_*`, then the Keychain, then, with `cli`, the
/// Omni CLI's `OMNI_BASE_URL` and `OMNI_API_TOKEN`, which are never read
/// without it.
fn omni_login(cli: bool) -> Login<OmniConfig> {
    let hidden = |key: &str| !cli && [ENV_CLI_URL, ENV_CLI_TOKEN].contains(&key);
    OmniConfig::read(
        &|key| (!hidden(key)).then(|| env(key)).flatten(),
        &|key| !hidden(key) && env_set(key),
        &Keychain,
    )
}

/// The login of a command a person runs, the Omni CLI's included.
pub(crate) fn own_login() -> Result<OmniConfig, String> {
    omni_login(true).into_result().map_err(|e| e.to_string())
}

/// How the session was set up ([`run_omni`]) and the login it may use: none
/// where `tiles run` started it without Omni, and the Omni CLI's only where
/// it, or the Codex install, counted Omni.
fn this_session() -> Result<(Option<bool>, Login<OmniConfig>), String> {
    let set_up = run_omni();
    if set_up == Some(false) {
        return Err(WITHOUT_OMNI.to_string());
    }
    Ok((set_up, omni_login(set_up == Some(true))))
}

/// The login `tiles card` uses, read each time it runs.
fn session_login() -> Result<OmniConfig, String> {
    let (set_up, login) = this_session()?;
    login
        .into_result()
        .map_err(|e| session_refusal(&e, absent(set_up)))
}

/// The login a session's server uses, whose refusal stands for the session.
fn server_login() -> Result<OmniConfig, String> {
    let (set_up, login) = this_session()?;
    standing(set_up, login)
}

/// What a session set up as `set_up` ([`run_omni`]) says of no login.
fn absent(set_up: Option<bool>) -> &'static str {
    if set_up == Some(true) {
        LOGIN_ABSENT
    } else {
        NO_LOGIN
    }
}

/// Whether the session's server offers the Omni tools, and why it refuses Omni
/// for the whole session, if it does. With a login that cannot be read it
/// offers them only in a session set up with Omni, whose tools ask
/// ([`run_omni`]).
fn session_omni() -> (bool, Result<(), String>) {
    match this_session() {
        Ok((set_up, login)) => omni_on(set_up, login.map(drop)),
        Err(why) => (false, Err(why)),
    }
}

fn omni_on(set_up: Option<bool>, login: Login<()>) -> (bool, Result<(), String>) {
    let offers = match login {
        Login::Found(()) => true,
        Login::Unreadable(..) => set_up == Some(true),
        Login::Absent => false,
    };
    (offers, standing(set_up, login))
}

/// `login`, or why a session's server refuses Omni until it is started again.
fn standing<T>(set_up: Option<bool>, login: Login<T>) -> Result<T, String> {
    match login {
        Login::Found(found) => Ok(found),
        Login::Unreadable(_, e) => Err(format!(
            "{}; start the session again once this is fixed",
            session_refusal(&e, absent(set_up))
        )),
        Login::Absent => Err(absent(set_up).to_string()),
    }
}

/// Why a session's server has no login, `absent` where none is stored. It
/// reaches the model, so it names no host, which a Keychain account does.
pub(crate) fn session_refusal(e: &ConfigError, absent: &str) -> String {
    match e {
        ConfigError::Missing(_) | ConfigError::KeychainWrite { .. } => absent.to_string(),
        ConfigError::NoKeyFor(_) => {
            "the Keychain holds an Omni URL but no API key for its host; run tiles omni set-key <your Omni URL>"
                .to_string()
        }
        ConfigError::NoUrlForKey => {
            "the Keychain holds an Omni API key but no Omni URL; run tiles omni set-key <your Omni URL>".to_string()
        }
        ConfigError::Keychain {
            code: Some(code), ..
        } => format!(
            "the Keychain refused to read Tiles' Omni login (status {code}); unlock the login Keychain, or allow tiles in Keychain Access"
        ),
        ConfigError::Keychain { code: None, .. } => {
            "an item of Tiles' Omni login in the Keychain is not text; run tiles omni set-key <your Omni URL>"
                .to_string()
        }
        ConfigError::MixedSources(_)
        | ConfigError::BadUrl(_)
        | ConfigError::BadKey(_)
        | ConfigError::BadModelId(_) => e.to_string(),
    }
}

/// Where the login a session `tiles run` starts may use comes from, the Omni
/// CLI's included.
pub(crate) fn session_source() -> Login<tiles_omni::Source> {
    omni_login(true).map(|config| config.source)
}

/// The login a server that gets the variables `names` from somewhere else,
/// over this process's own, would find. Their values are not read here, so
/// each stands as a well-formed one.
pub(crate) fn configured_with(names: &[&str]) -> Login<tiles_omni::Source> {
    let elsewhere = |key: &str| {
        names
            .contains(&key)
            .then(|| "https://set.omniapp.co".to_string())
    };
    OmniConfig::read(
        &|key| elsewhere(key).or_else(|| env(key)),
        &|key| names.contains(&key) || env_set(key),
        &Keychain,
    )
    .map(|config| config.source)
}

/// What `tiles run`, or the Codex install, said of Omni when it set the
/// server's approvals ([`crate::harness::RUN_OMNI_ENV`]): whether it counted
/// Omni as configured, or `None` where neither did. Only `Some(true)` lets a
/// server use the Omni CLI's login (ADR-071).
fn run_omni() -> Option<bool> {
    match env(crate::harness::RUN_OMNI_ENV).as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}

/// Each registered source the user has configured, with what it offers.
pub(crate) fn offered<'a>(sources: &[&'a dyn Source]) -> Vec<(&'a dyn Source, Offer)> {
    sources
        .iter()
        .filter_map(|s| s.offer().map(|o| (*s, o)))
        .collect()
}

/// What a session can fetch from: Omni, when `omni` says it is reached, and
/// each configured source.
pub(crate) fn reach(sources: &[&dyn Source], omni: bool) -> Reach {
    Reach {
        omni,
        offers: offered(sources).into_iter().map(|(_, o)| o).collect(),
    }
}

/// The origins whose values a chart result may hold: Omni's with
/// `TILES_OMNI_VALUES_TO_MODEL=1`, a file's with
/// `TILES_FILE_VALUES_TO_MODEL=1`, a source's with its own opt-in.
pub(crate) fn shared(offered: &[(&dyn Source, Offer)]) -> Vec<String> {
    let mut out = Vec::new();
    if omni_values() {
        out.push("Omni".to_string());
    }
    if file_values() {
        out.push(crate::file_rows::ORIGIN.to_string());
    }
    out.extend(
        offered
            .iter()
            .filter(|(s, _)| s.values_to_model())
            .map(|(_, o)| o.origin.to_string()),
    );
    out
}

/// A warehouse query's rows from the first configured source that runs
/// them.
pub(crate) fn fetch_warehouse(
    offered: &[(&dyn Source, Offer)],
    query: &tiles_intent::source::WarehouseSource,
    started: Instant,
) -> Result<Fetched, String> {
    offered
        .iter()
        .find_map(|(s, _)| s.fetch(query, started))
        .unwrap_or_else(|| {
            Err("no warehouse is configured for Tiles; tiles doctor says how to set one up".into())
        })
}

/// The Omni client, made on first use from `login`.
struct Omni {
    login: fn() -> Result<OmniConfig, String>,
    client: OnceCell<Result<OmniClient, String>>,
}

impl Omni {
    fn new(login: fn() -> Result<OmniConfig, String>) -> Self {
        Self {
            login,
            client: OnceCell::new(),
        }
    }

    /// A session's, whose start found `started`: a refusal then stands,
    /// whatever `login` would find later.
    fn started(login: fn() -> Result<OmniConfig, String>, started: Result<(), String>) -> Self {
        let omni = Self::new(login);
        if let Err(why) = started {
            let _ = omni.client.set(Err(why));
        }
        omni
    }

    fn client(&self) -> Result<&OmniClient, String> {
        self.client
            .get_or_init(|| (self.login)().map(OmniClient::new))
            .as_ref()
            .map_err(Clone::clone)
    }

    fn fetch(&self, source: &OmniSource) -> Result<Table, String> {
        self.client()?.query(source).map_err(|e| e.to_string())
    }
}

/// Fetches a query's rows as `tiles card` does: an Omni topic with the
/// user's own configuration, the client made on first use, and a warehouse
/// query from the first configured source that runs one. `tiles pane`
/// fetches through it too, so its rows stay in its own memory (ADR-027).
pub(crate) struct Fetcher<'a> {
    omni: Omni,
    offered: Vec<(&'a dyn Source, Offer)>,
}

impl<'a> Fetcher<'a> {
    /// A fetcher over Omni, reached with `login`, and each configured source
    /// of `sources`.
    pub(crate) fn new(
        sources: &[&'a dyn Source],
        login: fn() -> Result<OmniConfig, String>,
    ) -> Self {
        Self {
            omni: Omni::new(login),
            offered: offered(sources),
        }
    }

    /// The rows `query` names; `started` is when the call began, so a
    /// call's cards share one time budget.
    pub(crate) fn fetch(&self, query: Query<'_>, started: Instant) -> Result<Fetched, String> {
        match query {
            Query::Omni(source) => self.omni.fetch(source).map(Fetched::omni),
            Query::Warehouse(source) => fetch_warehouse(&self.offered, source, started),
            Query::File(source) => crate::file_rows::fetch(source),
        }
    }
}

impl Browse for Omni {
    fn topics(&self) -> Result<String, String> {
        let mut out = Vec::new();
        crate::omni::topics(self.client()?, &mut out).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn fields(&self, topic: &str) -> Result<String, String> {
        let mut out = Vec::new();
        crate::omni::fields(self.client()?, topic, &mut out).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

/// `tiles mcp`: serves until standard input closes.
pub fn mcp(sources: &[&dyn Source]) -> ExitCode {
    let mut log = io::stderr();
    if io::IsTerminal::is_terminal(&io::stdin()) {
        // Typed at a prompt, where no coding tool is talking to it.
        let _ = writeln!(
            log,
            "{} Press Ctrl-D to quit.",
            crate::help::MCP_IN_A_TERMINAL
        );
    }
    let painter = match EnginePainter::new() {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(log, "tiles: {}", tiles_term::sanitize::line(&e, 300));
            return ExitCode::FAILURE;
        }
    };
    let (offers_omni, login) = session_omni();
    let omni = Omni::started(server_login, login);
    // A source configured after the session started stays off until the
    // next one, since the harness's tool approvals were set without it.
    let offered = offered(sources);
    let fetch = |query: Query<'_>, started: Instant| match query {
        Query::Omni(source) => omni.fetch(source).map(Fetched::omni),
        Query::Warehouse(source) => fetch_warehouse(&offered, source, started),
        Query::File(source) => crate::file_rows::fetch(source),
    };
    let server = Server {
        painter: &painter,
        fetch: &fetch,
        browse: offers_omni.then_some(&omni as &dyn Browse),
        sources: offered.clone(),
        cache: session_cache(),
        look: &look,
        draw: draw(),
        companion: companion(),
        shared: shared(&offered),
        env: &env,
    };
    let stdin = io::stdin();
    let outcome = server.serve(&mut stdin.lock(), &mut io::stdout().lock(), &mut log);
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(log, "tiles: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `tiles card <chart.json|->`: draws and saves one card and prints it as
/// one JSON object, `{"ok": true, ...}` or `{"ok": false, "error"}`.
pub fn card(input: &str, sources: &[&dyn Source]) -> ExitCode {
    let offered = offered(sources);
    let outcome = (|| {
        let json = crate::read_input(input)?;
        let painter = EnginePainter::new()?;
        let fetcher = Fetcher::new(sources, session_login);
        let fetch = |query: Query<'_>, started: Instant| fetcher.fetch(query, started);
        let cache = session_cache().map_err(|e| e.to_string())?;
        let draw = draw();
        card::make(&json, &painter, &fetch, &cache, &look())
            .map(|c| (c, draw))
            .map_err(|r| r.to_string())
    })();
    let (value, code) = match outcome {
        Ok((c, draw)) => (
            json!({
                "ok": true,
                "card": c.id,
                "png": c.path.display().to_string(),
                "title": c.title,
                "form": c.forms(),
                "cols": c.cells.0,
                "rows": c.cells.1,
                "width": c.size_px.0,
                "height": c.size_px.1,
                "text": card::text_result(
                    &c,
                    draw,
                    companion(),
                    &shared(&offered),
                    Reader::ById,
                ),
            }),
            ExitCode::SUCCESS,
        ),
        Err(e) => (
            json!({ "ok": false, "error": tiles_term::sanitize::line(&e, 600) }),
            ExitCode::FAILURE,
        ),
    };
    println!("{value}");
    code
}

/// `tiles theme [name]`: lists the themes, or saves one; inside a `tiles
/// run` kitty session the session's earlier cards change with it (ADR-021).
pub fn theme(name: Option<&str>) -> Result<String, String> {
    let Some(name) = name else {
        return Ok(tiles_mcp::theme::list(&env));
    };
    let chosen = tiles_mcp::theme::parse(name)?;
    let session = look().swapping_session();
    let painter = EnginePainter::new()?;
    let cache = session.and_then(|_| open_cache().ok());
    tiles_mcp::theme::set(chosen, &env, &painter, cache.as_ref(), session)
}

/// Usage of `tiles cache`.
pub const CACHE_USAGE: &str = "tiles cache clear";

/// `tiles cache clear`: removes every saved card, its call and its entrance
/// frames, and says how many cards went. Rows a running session fetched from
/// Omni or a warehouse were never on disk and go when that session ends
/// (ADR-027).
pub fn cache_clear() -> Result<String, String> {
    open_cache()?.clear().map(cleared)
}

/// What `tiles cache clear` prints for `n` cards removed.
#[must_use]
pub fn cleared(n: usize) -> String {
    format!("Removed {n} {}.", if n == 1 { "card" } else { "cards" })
}

/// `tiles open <id>`. Inside `tiles run` it draws an earlier card again as
/// a new card in the theme in force and prints what the chart tool would
/// (the placeholder block where the wrapper draws), for terminals that
/// cannot change a card in place (ADR-021). In a plain shell, `!tiles open`
/// in a harness included, it prints the card's id, theme and PNG path, the
/// card drawn again in the theme in force only when it was drawn in
/// another, and on macOS shows it in a window of its own (ADR-023). A card
/// drawn from fetched rows is shown as it was drawn, with a line saying only
/// the session that fetched them can draw it in another theme, and inside
/// `tiles run` with no window (ADR-027).
pub fn open(id: &str, sources: &[&dyn Source]) -> Result<String, String> {
    let painter = EnginePainter::new()?;
    let look = look();
    let cache = open_cache()?;
    let id = id.trim();
    // A card drawn from fetched rows is drawn again only by the session
    // that fetched them, never by this process (ADR-027): it is shown as
    // drawn.
    if env("TILES_DRAW").is_none() || card::needs_its_session(&cache, id) {
        let shown = card::shown(id, &painter, &cache, look.theme)?;
        let mut said = format!(
            "Card {} in {}: {}",
            shown.id,
            shown.theme.name(),
            tiles_term::sanitize::line(&shown.path.display().to_string(), 600)
        );
        if let Some(note) = &shown.note {
            said.push('\n');
            said.push_str(&tiles_term::sanitize::line(note, 400));
        }
        if !crate::window::wanted(&env) {
            return Ok(said);
        }
        let light = shown.theme.is_light();
        return match crate::window::show(&shown.path, &shown.title, light) {
            Ok(()) => Ok(format!(
                "{said}\nOpened in a window of its own; Cmd-W closes it."
            )),
            Err(e) => Err(format!("{said}; {e}")),
        };
    }
    let card = card::reopen(id, &painter, &cache, &look)?;
    Ok(card::text_result(
        &card,
        draw(),
        companion(),
        &shared(&offered(sources)),
        Reader::ByPath,
    ))
}

#[cfg(test)]
mod tests {
    use tiles_omni::{ApiKey, ConfigError, Login, OmniConfig, Source};

    /// ADR-013: a login error a session's server answers with reaches the
    /// model provider, so no Keychain account's host is in it.
    #[test]
    fn a_session_refusal_names_no_host() {
        let account = || "api-key@acme.omniapp.co".to_string();
        let refusal = |e| super::session_refusal(&e, super::LOGIN_ABSENT);
        for e in [
            ConfigError::NoKeyFor("acme.omniapp.co".into()),
            ConfigError::NoUrlForKey,
            ConfigError::Keychain {
                account: account(),
                code: Some(-128),
            },
            ConfigError::Keychain {
                account: account(),
                code: None,
            },
            ConfigError::KeychainWrite {
                account: account(),
                code: Some(-128),
            },
        ] {
            let said = refusal(e);
            assert!(!said.contains("acme"), "{said}");
        }
        let said = refusal(ConfigError::Keychain {
            account: account(),
            code: Some(-128),
        });
        assert!(
            said.contains("status -128") && said.contains("Keychain Access"),
            "{said}"
        );
        assert_eq!(
            refusal(ConfigError::BadModelId(tiles_omni::ENV_MODEL_ID)),
            "TILES_OMNI_MODEL_ID is not a model UUID"
        );
    }

    /// ADR-074: a login that cannot be read is refused for the session, which
    /// offers the Omni tools only where it was set up with them and they ask.
    #[test]
    fn an_unreadable_login_offers_omni_only_where_the_tools_ask() {
        for set_up in [Some(true), None] {
            for (e, want) in [
                (
                    ConfigError::Keychain {
                        account: "api-key@acme.omniapp.co".into(),
                        code: Some(-25_308),
                    },
                    "the Keychain refused to read Tiles' Omni login (status -25308); unlock the login Keychain, or allow tiles in Keychain Access; start the session again once this is fixed",
                ),
                (
                    ConfigError::BadUrl("is not text"),
                    "the Omni URL is not text; start the session again once this is fixed",
                ),
                (
                    ConfigError::BadKey(ApiKey::new("").err().unwrap()),
                    "the Omni API key is empty; start the session again once this is fixed",
                ),
                (
                    ConfigError::BadModelId(tiles_omni::ENV_MODEL_ID),
                    "TILES_OMNI_MODEL_ID is not a model UUID; start the session again once this is fixed",
                ),
            ] {
                let login = Login::Unreadable(Source::Keychain, e.clone());
                assert_eq!(
                    super::omni_on(set_up, login),
                    (set_up == Some(true), Err(want.to_string()))
                );
                let first_use: Login<OmniConfig> = Login::Unreadable(Source::Keychain, e);
                assert_eq!(
                    super::standing(set_up, first_use).err().as_deref(),
                    Some(want)
                );
            }
            assert_eq!(super::omni_on(set_up, Login::Found(())), (true, Ok(())));
            let (offers, refused) = super::omni_on(set_up, Login::Absent);
            assert!(!offers && refused.is_err());
        }
    }

    /// A refusal the session started with stands, whatever login is there
    /// later; a session that started with a login reads it on first use.
    #[test]
    fn a_session_keeps_the_refusal_it_started_with() {
        fn never() -> Result<OmniConfig, String> {
            panic!("a refused session read the login again")
        }
        fn later() -> Result<OmniConfig, String> {
            Err("read on first use".into())
        }
        let refused = super::Omni::started(never, Err("no login".into()));
        for _ in 0..2 {
            assert_eq!(refused.client().err().as_deref(), Some("no login"));
        }
        let started = super::Omni::started(later, Ok(()));
        assert_eq!(started.client().err().as_deref(), Some("read on first use"));
    }
}
