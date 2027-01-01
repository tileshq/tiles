//! `tiles mcp` (the MCP server on stdio), `tiles card` (one intent to one
//! saved card, for the Pi extension), `tiles pane --session` (the pane's
//! tools for that extension, in a build that has the pane), `tiles theme`
//! and `tiles open`. The first two wire the engine, the card cache, the Omni
//! source and the registered sources ([`tiles_mcp::source::Source`]) into
//! `tiles-mcp`; the Omni client
//! is built only when an intent or a browse tool needs it, and only from the
//! user's own configuration (ADR-005, ADR-008), and a source only serves a
//! session while the user has configured it.

use std::cell::RefCell;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use serde_json::json;
use tiles_intent::source::OmniSource;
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

#[cfg(any(debug_assertions, feature = "nightly"))]
use crate::pane::agent::Omni as Session;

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
    let size = late_cell(size, &mut look);
    let mut parts = size.split_whitespace().map(|p| p.parse::<u16>().ok());
    if let Some(cols) = parts.next().flatten().filter(|c| (10..=1000).contains(c)) {
        look.term_cols = cols;
    }
    if let Some(rows) = parts.next().flatten().filter(|r| (2..=1000).contains(r)) {
        look.term_rows = look.term_rows.map(|_| rows);
        look.screen_rows = look.screen_rows.map(|_| rows);
    }
    look
}

/// Longest the first card waits for the terminal to answer its cell's size.
const CELL_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

/// The session's file `size` with the cell's size, where a composed session
/// notes one, taken into `look`. `?` is a terminal that has not answered:
/// the first card, and no other, waits for it a moment.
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
fn scale_in(size: &str) -> Option<u8> {
    let scale = size.split_whitespace().nth(3)?.parse().ok()?;
    (1..=4).contains(&scale).then_some(scale)
}

/// The cell's size in the session's file, width first.
fn cell_in(size: &str) -> Option<(u16, u16)> {
    let (w, h) = size.split_whitespace().nth(2)?.split_once('x')?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    ((4..=1000).contains(&w) && (8..=1000).contains(&h)).then_some((w, h))
}

#[cfg(test)]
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

#[cfg(test)]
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
const NO_LOGIN: &str = "Omni is not configured: run tiles omni set-key <your Omni URL>, or, except under Codex, set TILES_OMNI_URL and TILES_OMNI_API_KEY; the Omni CLI's OMNI_BASE_URL and OMNI_API_TOKEN work only in sessions tiles run starts and in Codex set up by tiles install codex with both set (tiles omni --help)";

/// Why a session set up with Omni, by `tiles run` or the Codex install, whose
/// server got no login has none.
const LOGIN_ABSENT: &str = "Omni is not configured: this session was set up to use Omni but no login reached its server; run tiles omni set-key <your Omni URL>, or, under Codex, which passes on no login but OMNI_BASE_URL and OMNI_API_TOKEN, start it with both set and TILES_OMNI_URL and TILES_OMNI_API_KEY unset; then start the session again (tiles omni --help)";

/// Why a session `tiles run` started without Omni refuses it.
const WITHOUT_OMNI: &str = "tiles run started this session without Omni, so Omni stays off in it; set Omni up where tiles run sees it (tiles omni --help) and start the session again";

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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
fn session_omni(
    started: Result<(Option<bool>, Login<OmniConfig>), String>,
) -> (bool, Result<OmniConfig, String>) {
    match started {
        Ok((set_up, login)) => omni_on(set_up, login),
        Err(why) => (false, Err(why)),
    }
}

fn omni_on<T>(set_up: Option<bool>, login: Login<T>) -> (bool, Result<T, String>) {
    let offers = match &login {
        Login::Found(_) => true,
        Login::Unreadable(..) => set_up == Some(true),
        Login::Absent => false,
    };
    (offers, standing(set_up, login))
}

/// `login`, or why a session's server refuses Omni until it is started again.
/// A server looks for the login only as it starts, so each refusal says to
/// start the session again.
fn standing<T>(set_up: Option<bool>, login: Login<T>) -> Result<T, String> {
    match login {
        Login::Found(found) => Ok(found),
        Login::Unreadable(_, e) => Err(format!(
            "{}; start the session again once this is fixed",
            session_refusal(&e, absent(set_up))
        )),
        Login::Absent if set_up == Some(true) => Err(LOGIN_ABSENT.to_string()),
        Login::Absent => Err(format!("{NO_LOGIN}; {NO_LOGIN_YET}")),
    }
}

/// What a server that found no login as it started adds: one stored later
/// reaches the next session only.
const NO_LOGIN_YET: &str = "this session's server found no login as it started, so start the session again once one is set";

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

/// Why a pane an agent opened has no Omni login.
#[cfg(any(debug_assertions, feature = "nightly"))]
const NO_PANE_LOGIN: &str = "no Omni login in this split's environment; export it where the terminal starts, or run tiles omni set-key <your Omni URL>";

/// Why a pane an agent opened refuses the Omni login it found.
#[cfg(any(debug_assertions, feature = "nightly"))]
const OTHER_PANE_LOGIN: &str = "the Omni login in this split's environment is for another Omni URL than the agent's session uses; export the session's login where the terminal starts";

/// Why a pane an agent opened refuses an Omni login of another model limit.
#[cfg(any(debug_assertions, feature = "nightly"))]
const OTHER_PANE_MODEL: &str = "the Omni model limit in this split's environment is not the agent's session's; set TILES_OMNI_MODEL_ID where the terminal starts to what the session has, or unset it if the session has none";

/// Why a pane whose line to its session is gone asks Omni for nothing.
#[cfg(any(debug_assertions, feature = "nightly"))]
const NO_PANE_SESSION: &str = "this pane's line to the agent's session is gone, so which Omni URL the session uses is not known; ask the agent to open the pane again, or run tiles pane <card id> on its own";

/// The login a pane an agent opened uses: what its session's server would
/// find in the split's own environment, and only for the Omni URL and model
/// limit `session` its line says the session uses. The agent is told why
/// there is none, so a refusal names no host and no model.
#[cfg(any(debug_assertions, feature = "nightly"))]
pub(crate) fn pane_login(session: Option<&Session>) -> Result<OmniConfig, String> {
    let login = match run_omni() {
        Some(false) => return Err(WITHOUT_OMNI.to_string()),
        run => omni_login(run == Some(true)).into_result(),
    }
    .map_err(|e| session_refusal(&e, NO_PANE_LOGIN))?;
    for_session(login, session)
}

/// `login`, when it is for the Omni URL and model limit of `session`.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn for_session(login: OmniConfig, session: Option<&Session>) -> Result<OmniConfig, String> {
    let Some(session) = session else {
        return Err(NO_PANE_SESSION.to_string());
    };
    let own = session_of(&login);
    if own.url != session.url {
        return Err(OTHER_PANE_LOGIN.to_string());
    }
    if own.model != session.model {
        return Err(OTHER_PANE_MODEL.to_string());
    }
    Ok(login)
}

/// What a pane's login must match of `login`.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn session_of(login: &OmniConfig) -> Session {
    Session {
        url: login.base.to_string(),
        model: login.model.as_ref().map(ToString::to_string),
    }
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

/// Why a warehouse query has no rows.
const NO_WAREHOUSE: &str =
    "no warehouse is configured for Tiles; tiles doctor says how to set one up";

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
        .unwrap_or_else(|| Err(NO_WAREHOUSE.into()))
}

/// An Omni client, once a login was found for one.
pub(crate) type SharedOmni = Arc<OnceLock<OmniClient>>;

/// The client `omni` holds, made from `login` where it holds none yet; a
/// refusal is not kept, since a locked Keychain may be unlocked.
pub(crate) fn omni_of(
    omni: &OnceLock<OmniClient>,
    login: impl Fn() -> Result<OmniConfig, String>,
) -> Result<&OmniClient, String> {
    match omni.get() {
        Some(client) => Ok(client),
        None => login().map(|login| omni.get_or_init(|| OmniClient::new(login))),
    }
}

/// The rows `source` names, from `omni`.
pub(crate) fn omni_rows(omni: &OmniClient, source: &OmniSource) -> Result<Fetched, String> {
    omni.query(source)
        .map(Fetched::omni)
        .map_err(|e| e.to_string())
}

/// The Omni client, made on first use from `login`.
struct Omni<'a> {
    login: Box<dyn Fn() -> Result<OmniConfig, String> + 'a>,
    client: SharedOmni,
}

impl<'a> Omni<'a> {
    fn new(login: impl Fn() -> Result<OmniConfig, String> + 'a) -> Self {
        Self {
            login: Box::new(login),
            client: SharedOmni::default(),
        }
    }

    /// A session's, whose start found `started`: the login its panes are
    /// told of is the one it asks with, and a refusal stands, whatever is
    /// stored later.
    fn started(started: Result<OmniConfig, String>) -> Self {
        let found = std::cell::Cell::new(None);
        let why = match started {
            Ok(login) => {
                found.set(Some(login));
                String::new()
            }
            Err(why) => why,
        };
        Self::new(move || found.take().ok_or_else(|| why.clone()))
    }

    fn client(&self) -> Result<&OmniClient, String> {
        omni_of(&self.client, &self.login)
    }

    fn fetch(&self, source: &OmniSource) -> Result<Fetched, String> {
        omni_rows(self.client()?, source)
    }
}

/// Fetches a query's rows as `tiles card` does: an Omni topic with the
/// user's own configuration, the client made on first use, and a warehouse
/// query from the first configured source that runs one. `tiles pane`
/// fetches through it too, so its rows stay in its own memory (ADR-027).
pub(crate) struct Fetcher<'a> {
    omni: Omni<'a>,
    offered: Vec<(&'a dyn Source, Offer)>,
}

impl<'a> Fetcher<'a> {
    /// A fetcher over Omni, reached with `login`, and each configured source
    /// of `sources`.
    pub(crate) fn new(
        sources: &[&'a dyn Source],
        login: impl Fn() -> Result<OmniConfig, String> + 'a,
    ) -> Self {
        Self {
            omni: Omni::new(login),
            offered: offered(sources),
        }
    }

    /// Finds the Omni login rows will be asked for with, or says why there is
    /// none.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    pub(crate) fn omni_login(&self) -> Result<(), String> {
        self.omni.client().map(drop)
    }

    /// Its Omni client, for another thread to ask with or to make.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    pub(crate) fn shared_omni(&self) -> SharedOmni {
        Arc::clone(&self.omni.client)
    }

    /// Whether a source here runs warehouse queries, or says there is none.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    pub(crate) fn warehouse(&self) -> Result<(), String> {
        if self.offered.is_empty() {
            Err(NO_WAREHOUSE.into())
        } else {
            Ok(())
        }
    }

    /// The rows `query` names; `started` is when the call began, so a
    /// call's cards share one time budget.
    pub(crate) fn fetch(&self, query: Query<'_>, started: Instant) -> Result<Fetched, String> {
        match query {
            Query::Omni(source) => self.omni.fetch(source),
            Query::Warehouse(source) => fetch_warehouse(&self.offered, source, started),
            Query::File(source) => crate::file_rows::fetch(source),
        }
    }
}

impl Browse for Omni<'_> {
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
    let started = this_session();
    #[cfg(any(debug_assertions, feature = "nightly"))]
    let pane = session_pane(&started);
    let (offers_omni, login) = session_omni(started);
    let omni = Omni::started(login);
    // A source configured after the session started stays off until the
    // next one, since the harness's tool approvals were set without it.
    let offered = offered(sources);
    let fetch = |query: Query<'_>, started: Instant| match query {
        Query::Omni(source) => omni.fetch(source),
        Query::Warehouse(source) => fetch_warehouse(&offered, source, started),
        Query::File(source) => crate::file_rows::fetch(source),
    };
    let server = Server {
        painter: &painter,
        fetch: &fetch,
        browse: offers_omni.then_some(&omni as &dyn Browse),
        sources: offered.clone(),
        #[cfg(any(debug_assertions, feature = "nightly"))]
        panes: Some(&pane),
        #[cfg(not(any(debug_assertions, feature = "nightly")))]
        panes: None,
        cache: session_cache(),
        look: &look,
        draw: draw(),
        shared: shared(&offered),
        drawn: RefCell::default(),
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

/// The pane of a session that found `started` as it began: it reads this
/// process's variables and tells the panes it opens which Omni login the
/// session has, if any (ADR-073).
#[cfg(any(debug_assertions, feature = "nightly"))]
fn session_pane(
    started: &Result<(Option<bool>, Login<OmniConfig>), String>,
) -> crate::pane::agent::Agent<'static> {
    let session = match started {
        Ok((_, Login::Found(login))) => Some(session_of(login)),
        _ => None,
    };
    crate::pane::agent::Agent::new(&env, &crate::pane::agent::run, crate::this_tiles(), session)
}

/// `tiles pane --session`: the session's side of the pane for an add-on with
/// no MCP server ([`crate::pane::session`], ADR-213), until standard input
/// closes. Its pane is the one `tiles mcp` has ([`session_pane`]), with the
/// Omni login found once, as it starts, and its answers are the server's on
/// the block route too ([`Draw::Block`]).
#[cfg(any(debug_assertions, feature = "nightly"))]
pub fn pane_session(sources: &[&dyn Source]) -> ExitCode {
    let pane = session_pane(&this_session());
    let served = crate::pane::session::serve(
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        &pane,
        &session_cache(),
        &shared(&offered(sources)),
        draw() == Draw::Block,
    );
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "tiles: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The chart call `json` without its `pane` key, and whether the key asked
/// for the pane ([`card::pane_key`]). A call without the key, or one that
/// is no JSON, comes back as it was written.
fn without_pane_key(json: String) -> Result<(String, bool), String> {
    let Ok(mut call) = serde_json::from_str::<serde_json::Value>(&json) else {
        return Ok((json, false));
    };
    let sent = call.clone();
    let for_pane = card::pane_key(&mut call).map_err(|e| card::Refusal::Intent(e).to_string())?;
    Ok(if call == sent {
        (json, for_pane)
    } else {
        (call.to_string(), for_pane)
    })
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
        // The key opens no pane on this route, Pi's included (ADR-213): a
        // call that sends it is drawn as if it had not, and its result says
        // so (ADR-203).
        let (json, for_pane) = without_pane_key(json)?;
        let look = look();
        card::make(&json, &painter, &fetch, &cache, &look)
            .map(|mut c| {
                let draw = card::after_give_up(&mut c, draw, &cache, look.session);
                if for_pane {
                    c.notes.insert(0, card::no_pane_note(&c));
                }
                (c, draw)
            })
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
                    tiles_mcp::companion_from_env(&env),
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
        return match crate::window::show(&shown.path, &shown.title, light, &shown.id) {
            Ok(()) => Ok(format!(
                "{said}\nOpened in a window of its own; Cmd-W closes it, and its Copy and \
                 Download buttons (Cmd-C, Cmd-S) copy or save the card."
            )),
            Err(e) => Err(format!("{said}; {e}")),
        };
    }
    let mut card = card::reopen(id, &painter, &cache, &look)?;
    let draw = card::after_give_up(&mut card, draw(), &cache, look.session);
    Ok(card::text_result(
        &card,
        draw,
        tiles_mcp::companion_from_env(&env),
        &shared(&offered(sources)),
        Reader::ByPath,
    ))
}

#[cfg(test)]
mod tests {
    use tiles_omni::{ApiKey, ConfigError, Login, OmniConfig, Source};

    // A pane asks for its login at each card: one refused, as by a locked
    // Keychain, may be given the next time.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    #[test]
    fn a_refused_login_is_asked_for_again_and_a_found_one_is_not() {
        let asked = std::cell::Cell::new(0);
        let server = tiles_omni::replay::ReplayServer::start("replay-key", Vec::new());
        let login = || {
            asked.set(asked.get() + 1);
            if asked.get() == 1 {
                return Err("the Keychain is locked".to_string());
            }
            Ok(server.config())
        };
        let fetcher = super::Fetcher::new(&[], login);
        assert_eq!(fetcher.omni_login(), Err("the Keychain is locked".into()));
        assert_eq!(fetcher.omni_login(), Ok(()));
        assert_eq!(fetcher.omni_login(), Ok(()));
        assert_eq!(asked.get(), 2);
    }

    // ADR-073: a pane an agent opened asks only its session's Omni.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    #[test]
    fn a_login_is_used_only_for_the_sessions_omni_url_and_model_limit() {
        const MODELS: [&str; 2] = [
            "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01",
            "5f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01",
        ];
        const URL: &str = "https://acme.omniapp.co/api";
        // A Keychain with nothing in it, whatever this machine's holds.
        struct Empty;
        impl tiles_omni::SecretStore for Empty {
            fn get(&self, _: &str) -> Result<Option<String>, ConfigError> {
                Ok(None)
            }
            fn any_key(&self) -> Result<bool, ConfigError> {
                Ok(false)
            }
        }
        let login = |model: Option<&str>| {
            let env = |key: &str| match key {
                "TILES_OMNI_URL" => Some("https://acme.omniapp.co".to_string()),
                "TILES_OMNI_API_KEY" => Some("omni_planted_key".to_string()),
                "TILES_OMNI_MODEL_ID" => model.map(str::to_uppercase),
                _ => None,
            };
            tiles_omni::OmniConfig::resolve(env, &Empty).unwrap()
        };
        let session = |url: &str, model: Option<&str>| super::Session {
            url: url.into(),
            model: model.map(String::from),
        };
        let limits = [None, Some(MODELS[0]), Some(MODELS[1])];
        let mut why = Vec::new();
        for own in limits {
            for theirs in limits {
                let used = super::for_session(login(own), Some(&session(URL, theirs)));
                if own == theirs {
                    assert_eq!(used.unwrap().base.to_string(), URL);
                } else {
                    let refused = used.unwrap_err();
                    assert!(refused.contains("model limit"), "{refused}");
                    why.push(refused);
                }
            }
            why.push(super::for_session(login(own), None).unwrap_err());
            for other in ["", "https://other.omniapp.co/api"] {
                let other = session(other, own);
                why.push(super::for_session(login(own), Some(&other)).unwrap_err());
            }
        }
        for why in why {
            assert!(!why.contains("acme") && !why.contains("omniapp"), "{why}");
            assert!(!why.contains("8c2a1e"), "{why}");
        }
    }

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
                let login: Login<()> = Login::Unreadable(Source::Keychain, e.clone());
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
            let (offers, refused) = super::omni_on(set_up, Login::<()>::Absent);
            assert!(!offers && refused.is_err());
        }
    }

    /// A server that found no login as it started keeps refusing Omni, so a
    /// login stored meanwhile is told to wait for the next session, not to
    /// be stored again.
    #[test]
    fn a_server_that_found_no_login_says_to_start_the_session_again() {
        for set_up in [Some(true), None] {
            let (offers, refused) = super::omni_on(set_up, Login::<()>::Absent);
            let refused = refused.unwrap_err();
            assert!(!offers);
            assert!(refused.contains("run tiles omni set-key"), "{refused}");
            assert!(refused.contains("start the session again"), "{refused}");
        }
    }

    /// A refusal the session started with stands, whatever login is there
    /// later; a session that started with a login asks the Omni of that one,
    /// which its panes are told of (ADR-073), on every call.
    #[test]
    fn a_session_keeps_the_refusal_or_the_login_it_started_with() {
        use tiles_mcp::server::Browse as _;
        let refused = super::Omni::started(Err("no login".into()));
        for _ in 0..2 {
            assert_eq!(refused.client().err().as_deref(), Some("no login"));
        }
        let server =
            tiles_omni::replay::ReplayServer::start("replay-key", tiles_omni::replay::recorded());
        let started = super::Omni::started(Ok(server.config()));
        for _ in 0..2 {
            let topics = started.topics().unwrap();
            assert!(topics.starts_with("2 topics in Omni"), "{topics}");
        }
    }
}
