//! `tiles doctor`: the terminal, the image route and why, the cell size cards
//! are drawn for and where it came from, each coding tool, the card
//! cache, and the Omni configuration, with no secret in any line (ADR-008,
//! ADR-009). The Omni key is reported as set or not; the URL
//! only by its host. With Omni, or an Omni login that cannot be read
//! (ADR-074), or a registered source configured, an install that still runs a
//! Tiles tool without asking is flagged with the command that fixes it; each
//! registered source adds its own lines after these. Each coding tool's row
//! names its version, the newest one Tiles was tested with, and whether Tiles
//! is installed for it, in the same words for each; the update check's
//! setting and last run have a line (ADR-032), and the `network:` line names
//! only what Tiles reaches on this machine. After the harness rows, a
//! `setup:` line names the harnesses `tiles setup` would set up (ADR-035),
//! and a `shell:` line says whether a harness typed at a zsh, bash or fish
//! prompt starts through `tiles run`, and through which files (ADR-069). On
//! the text route a `pictures:` line says the terminal shows no pictures, so
//! `tiles run` draws each card as text in its place, and where else they
//! show (ADR-046).

use std::path::PathBuf;

use tiles_omni::{Login, OmniConfig, SecretStore};
use tiles_term::compose::route::Choice;
use tiles_term::detect::{self, Replies};

use crate::harness::Harness;
use crate::install::Dirs;

/// What the report is built from.
pub struct Inputs<'a> {
    /// One environment variable.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// Whether an environment variable is set, text or not.
    pub set: &'a dyn Fn(&str) -> bool,
    /// The terminal's answers, when it was asked.
    pub replies: Option<&'a Replies>,
    /// Why it was not asked: neither standard input nor output is a
    /// terminal, or one is not and `/dev/tty` is no terminal either.
    pub not_asked: Option<&'a str>,
    /// One cell in pixels from the window size, when the terminal sets it.
    pub window: Option<(u16, u16)>,
    /// The scale every display shares ([`crate::displays::scale`]).
    pub displays: fn() -> crate::displays::Displays,
    /// Where a program is on `PATH`.
    pub which: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// The Keychain, or a fake.
    pub secrets: &'a dyn SecretStore,
    /// The cache directory, or why there is none.
    pub cache: Result<PathBuf, String>,
    /// Where the harnesses keep their config, when `HOME` is set.
    pub dirs: Option<Dirs>,
    /// What `opencode --help` and `--version` said, when it is on `PATH`.
    pub opencode: Option<&'a crate::opencode::Found>,
    /// The system's reduced motion (macOS's Reduce Motion, or on Linux the
    /// desktop's), `None` when it cannot be read.
    pub reduce_motion: Option<bool>,
    /// Each harness on `PATH` that was asked its `--version`, with the
    /// version it named.
    pub versions: &'a [(Harness, Option<String>)],
    /// The daily update check's state, `None` when it is off or has
    /// nowhere to keep it (ADR-032).
    pub update: Option<&'a crate::update::State>,
    /// The tools of each registered source that is configured, which an
    /// install must ask before running.
    pub data_tools: Vec<&'static str>,
    /// The seconds Codex must wait for a Tiles tool call, when a configured
    /// source's chart call may take longer than Codex's own default.
    pub codex_timeout: Option<u64>,
    /// The hosts each registered source reaches, in words.
    pub network: Vec<&'static str>,
    /// `tiles setup`'s hint, one line each ([`crate::setup::hints`]).
    pub setup: Vec<String>,
    /// One line per other `tiles` ahead of this one on `PATH`, with the
    /// command that moves it aside, per one behind it, and, when this one
    /// is not on `PATH`, per one that is ([`crate::copies::Copies::doctor`]).
    pub copies: Vec<String>,
}

/// Whether `tiles install` (or `tiles setup`) has set Tiles up for `h`, in
/// the same words for every coding tool: Pi's extension, `OpenCode`'s
/// instruction file, the `tiles` server in Claude Code's `.claude.json` (in
/// the `CLAUDE_CONFIG_DIR` `env` gives, else in the home folder) or in
/// Codex's `config.toml`. Without it, `tiles run` still loads Tiles for one
/// session; the `setup:` line under the rows names the lasting fix.
fn installed(h: Harness, dirs: Option<&Dirs>, env: &dyn Fn(&str) -> Option<String>) -> String {
    let exists = |p: PathBuf| p.exists();
    let yes = dirs.is_some_and(|d| match h {
        Harness::Pi => exists(crate::install::pi_extension(&d.home).join("index.ts")),
        Harness::OpenCode => exists(d.config_home.join("opencode/tiles-instructions.md")),
        Harness::Claude => crate::setup::claude_has_tiles(&d.home, env("CLAUDE_CONFIG_DIR")),
        Harness::Codex => crate::install::codex_has_tiles(&d.codex_home),
    });
    let tiles = if h == Harness::Pi {
        "Tiles extension"
    } else {
        "Tiles"
    };
    if yes {
        format!("{tiles} installed")
    } else {
        format!(
            "{tiles} not installed; tiles run {} loads it per session",
            h.name()
        )
    }
}

/// The terminal's answer to the kitty graphics question, which a plain
/// terminal is not sent ([`detect::plain`]).
pub(crate) fn graphics_answer(r: &Replies, env: &dyn Fn(&str) -> Option<String>) -> &'static str {
    if r.kitty_graphics {
        "yes"
    } else if detect::plain(env).is_some() {
        "not asked"
    } else {
        "no"
    }
}

/// Which way a chart goes under the multiplexer between Tiles and the
/// terminal, and why, by the `choice` `tiles run` draws `d` with (ADR-236):
/// its picture passes through to the terminal, or it opens in the window
/// beside it, or it is drawn as text. `None` where no multiplexer is
/// between.
pub(crate) fn multiplexer_line(
    d: &detect::Detected,
    choice: Choice,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    use detect::Multiplexer;
    let between = d.multiplexer?;
    let name = between.name();
    let why = match (between, choice) {
        (_, Choice::Compose(_)) if d.terminal == detect::Terminal::Unknown => {
            return Some(format!(
                "{name}: pictures pass through to the terminal (nothing names it, so Tiles \
                 sends cut pictures; if charts stay blank, set TILES_TERMINAL or \
                 TILES_ROUTE=text)"
            ));
        }
        (_, Choice::Compose(_)) => {
            return Some(format!(
                "{name}: pictures pass through to {}",
                d.terminal.name()
            ));
        }
        (Multiplexer::Tmux, Choice::Text(_)) => {
            "Tiles sends no pictures through tmux, which passes them only with allow-passthrough"
        }
        (Multiplexer::Screen, Choice::Text(_)) => "GNU screen passes no pictures",
        (Multiplexer::Herdr, Choice::Text(why)) => why,
    };
    let goes = if crate::companion::wanted(detect::Route::Text, env) {
        "charts open in the window beside the terminal"
    } else {
        "charts are drawn as text in the terminal"
    };
    Some(format!("{name}: {goes}, because {why}"))
}

/// The terminal, its answers and the cell size cards are drawn for.
fn terminal_lines(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let mut out = Vec::new();
    let mut cards = None;
    let drawn = |d| crate::run::drawn(Harness::Claude, d, i.replies);
    let terminal = match detect::detect(i.env, i.replies).map(drawn) {
        Ok((d, choice)) => {
            out.push(format!("terminal: {d}"));
            out.extend(multiplexer_line(&d, choice, i.env).map(|l| format!("  {l}")));
            cards = crate::companion::text_route_line(&d, i.env);
            d.terminal
        }
        Err(e) => {
            out.push(format!("terminal: {e}"));
            detect::Terminal::Unknown
        }
    };
    if let Some(r) = i.replies {
        let mut answers = Vec::new();
        if let Some(v) = &r.xtversion {
            answers.push(format!("XTVERSION {v}"));
        }
        answers.push(format!("kitty graphics {}", graphics_answer(r, i.env)));
        answers.push(format!("sixel {}", if r.sixel { "yes" } else { "no" }));
        if let Some((w, h)) = r.cell_px {
            answers.push(format!("cell {w}x{h} px"));
        }
        if let Some(d) = r.dpi {
            match &r.os_name {
                Some(os) => answers.push(format!("{d} dpi on {os}")),
                None => answers.push(format!("{d} dpi")),
            }
        }
        if let Some(t) = r.font_tenths {
            answers.push(format!("font {}.{} pt", t / 10, t % 10));
        }
        if let Some(t) = r.px_per_point_tenths {
            answers.push(format!("ReportCellSize {}.{} px a point", t / 10, t % 10));
        }
        if let Some(light) = r.light_background() {
            answers.push(format!(
                "{} background",
                if light { "light" } else { "dark" }
            ));
        }
        out.push(format!("  answers: {}", answers.join(", ")));
    } else {
        out.push(format!(
            "  answers: not asked ({})",
            clean(i.not_asked.unwrap_or("not a terminal"))
        ));
    }
    out.push(
        match crate::run::cell(i.replies, i.env, terminal, i.window, i.displays) {
            Some((c, from)) => format!("  cell size: {} device px, from {from}", clean(&c)),
            None => "  cell size: not reported; cards use 16x32 device px".into(),
        },
    );
    out.push(format!(
        "  {}",
        crate::run::scale_fact(
            crate::run::scale(i.replies, i.env, terminal, i.window, i.displays),
            i.displays
        )
    ));
    out.extend(cards.map(|c| format!("  {c}")));
    out
}

/// Whether cards in the chat show the value under a resting pointer in
/// `tiles run` here, and why not (ADR-173).
fn hover_line(i: &Inputs<'_>) -> String {
    let why = match detect::detect(i.env, i.replies) {
        Ok(d) => {
            let (d, choice) = crate::run::drawn(Harness::Claude, d, i.replies);
            crate::hover::off_because(d.terminal, d.multiplexer, choice.sink(), i.env)
        }
        Err(_) => crate::hover::switched_off(i.env)
            .or_else(|| Some("the terminal is not known".to_string())),
    };
    match why {
        None => "hover: cards in the chat show the value under a resting pointer \
                 (tiles hover off, or TILES_HOVER=off)"
            .to_string(),
        Some(why) => format!(
            "hover: off, because {}",
            tiles_term::sanitize::line(&why, 200)
        ),
    }
}

/// The `coding tools:` line and one row per coding tool, with its version
/// and install state.
fn harness_lines(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let mut out = vec!["coding tools:".to_string()];
    for h in Harness::ALL {
        match (i.which)(h.name()) {
            Some(path) => {
                let version = i.versions.iter().find(|(v, _)| *v == h).map(|(_, v)| {
                    let cli = i.opencode.and_then(|f| f.cli);
                    format!(
                        "{}  ",
                        clean(&crate::proved::doctor_note(h, cli, v.as_deref()))
                    )
                });
                out.push(format!(
                    "  {:<9}{}  {}{}",
                    h.name(),
                    clean(&path.display().to_string()),
                    version.unwrap_or_default(),
                    installed(h, i.dirs.as_ref(), i.env)
                ));
                if let (Harness::OpenCode, Some(found)) = (h, i.opencode) {
                    out.push(format!(
                        "{:11}{}",
                        "",
                        tiles_term::sanitize::line(&found.describe().1, 600)
                    ));
                }
            }
            None => out.push(format!("  {:<9}not found on PATH", h.name())),
        }
    }
    out.extend(i.setup.iter().cloned());
    out
}

/// A warning for each install that still runs a Tiles tool unasked, where
/// the data tools `tools` are configured, and, with none, for a Codex that
/// forwards the Omni CLI's login, which its own environment may hold where
/// this process's does not (ADR-072), and for an `OpenCode` permission still
/// keyed by a tool's old name (ADR-116).
fn stale_lines(i: &Inputs<'_>, tools: &[&str]) -> Vec<String> {
    let mut stale = match &i.dirs {
        Some(d) if !tools.is_empty() => crate::install::stale_installs(d, tools, i.codex_timeout),
        Some(d) => crate::install::codex_unasked(d, true).into_iter().collect(),
        None => Vec::new(),
    };
    stale.extend(
        i.dirs
            .as_ref()
            .and_then(crate::install::opencode_old_key_line),
    );
    stale
        .iter()
        .map(|s| format!("  warning: {}", tiles_term::sanitize::line(s, 600)))
        .collect()
}

/// The Omni line; whether there is a login every installed server uses,
/// readable or not (ADR-074), which the Omni CLI's is not; and the host
/// Omni queries go to, when there is a login to send them with.
fn omni_line(i: &Inputs<'_>) -> (String, bool, Option<String>) {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    match OmniConfig::read(i.env, i.set, i.secrets) {
        Login::Found(cfg) => {
            let cli = cfg.source == tiles_omni::Source::OmniCli;
            let host = clean(cfg.base.authority());
            let line = format!(
                "omni: connected to {host}, API key set {}, {}{}",
                match cfg.source {
                    tiles_omni::Source::Environment => {
                        "in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
                    }
                    tiles_omni::Source::Keychain => "in the Keychain",
                    tiles_omni::Source::OmniCli => crate::serve::IN_CLI_ENV,
                },
                cfg.model.as_ref().map_or_else(
                    || "every shared model".to_string(),
                    |m| format!("model {}", m.as_str())
                ),
                if cli {
                    "; Codex gets TILES_OMNI_MODEL_ID with this login"
                } else {
                    ""
                }
            );
            (line, !cli, Some(host))
        }
        Login::Absent => (NOT_CONNECTED.to_string(), false, None),
        Login::Unreadable(source, e) => (
            format!(
                "omni: {} a login, but it cannot be used: {}",
                crate::login::there(&e),
                clean(&e.to_string())
            ),
            source != tiles_omni::Source::OmniCli,
            None,
        ),
    }
}

/// The Omni line with no Omni URL anywhere Tiles reads one.
const NOT_CONNECTED: &str = "omni: not connected (optional); run tiles omni set-key https://yourcompany.omniapp.co to connect it (tiles omni --help)";

/// What Tiles reaches over the network on its own: the daily update check
/// while it runs (ADR-032), Omni queries to its host while there is a login
/// (ADR-005), and each configured source's hosts, in words.
fn network_line(update: bool, omni: Option<&str>, sources: &[String]) -> String {
    let mut reached: Vec<String> = Vec::new();
    if update {
        reached.push("the daily update check (api.github.com)".into());
    }
    if let Some(host) = omni {
        reached.push(format!("Omni queries to {host}"));
    }
    reached.extend(sources.iter().cloned());
    let named: Vec<&str> = reached.iter().map(String::as_str).collect();
    match named.as_slice() {
        [] => "network: none".into(),
        [one] => format!("network: only {one}"),
        _ => format!("network: {}", crate::setup::listed(&named)),
    }
}

/// The update check's line, cut at 600 characters rather than the 200 of
/// the others: on the nightly track it runs past 200 and must keep the way
/// back to releases at its end.
fn update_line(
    env: &dyn Fn(&str) -> Option<String>,
    current: &str,
    state: Option<&crate::update::State>,
    now: u64,
) -> String {
    tiles_term::sanitize::line(&crate::update::doctor_line(env, current, state, now), 600)
}

/// The report, line by line.
#[must_use]
pub fn report(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    // The release and the chart schema it speaks; `tiles --version` prints
    // the release alone.
    let mut out = vec![format!(
        "tiles {} (chart schema {})",
        tiles_intent::TILES_VERSION,
        tiles_intent::SCHEMA_VERSION
    )];
    out.extend(i.copies.iter().map(|l| {
        format!(
            "  {}",
            tiles_term::sanitize::line(l, crate::copies::LONGEST)
        )
    }));
    let current = tiles_intent::TILES_VERSION;
    out.extend(i.update.and_then(|state| {
        let installed = crate::update::installed_here(i.env);
        let track = crate::update::track(i.env, current, installed);
        let repo = crate::update::repo(i.env).ok()?;
        crate::update::notice(
            current,
            state,
            installed,
            track,
            &repo,
            crate::update::nightly_key(),
        )
    }));
    out.extend(terminal_lines(i));
    out.push(format!(
        "  overrides: TILES_TERMINAL={}, TILES_ROUTE={}, TILES_CELL_PX={}",
        clean(&(i.env)("TILES_TERMINAL").unwrap_or_else(|| "unset".into())),
        clean(&(i.env)("TILES_ROUTE").unwrap_or_else(|| "unset".into())),
        clean(&(i.env)("TILES_CELL_PX").unwrap_or_else(|| "unset".into())),
    ));
    let (motion, source) = crate::motion::setting(i.env, || i.reduce_motion);
    out.push(format!(
        "motion: {}, from {} (TILES_MOTION=on|reduce|off)",
        motion.name(),
        source.name()
    ));
    out.push(hover_line(i));
    out.extend(harness_lines(i));
    match &i.cache {
        Ok(dir) => {
            let cards = tiles_mcp::cache::saved_cards(&dir.join("cards"));
            out.push(format!(
                "cards: {}, {cards} saved",
                clean(&dir.join("cards").display().to_string())
            ));
        }
        Err(e) => out.push(format!("cards: {}", clean(e))),
    }
    let mut data_tools = i.data_tools.clone();
    let (line, installs_use_it, omni_host) = omni_line(i);
    if installs_use_it {
        data_tools.extend([tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL]);
    }
    out.push(line);
    out.extend(stale_lines(i, &data_tools));
    out.push(update_line(i.env, current, i.update, crate::update::now()));
    let sources: Vec<String> = i.network.iter().map(|h| clean(h)).collect();
    out.push(network_line(
        i.update.is_some(),
        omni_host.as_deref(),
        &sources,
    ));
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use tiles_omni::{ConfigError, SecretStore};
    use tiles_term::detect::Replies;

    use super::{Inputs, report};
    use crate::install::Dirs;

    struct Store(Option<String>);

    impl SecretStore for Store {
        fn any_key(&self) -> Result<bool, ConfigError> {
            Ok(self.0.is_some())
        }

        fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
            Ok(match account {
                "url" => self
                    .0
                    .as_ref()
                    .map(|_| "https://acme.omniapp.co".to_string()),
                "api-key@acme.omniapp.co" => self.0.clone(),
                _ => None,
            })
        }
    }

    const KEY: &str = "omni_planted_key_7Yq2xL9vR4";

    fn run(vars: &[(&str, &str)], store: &Store) -> String {
        run_in(vars, store, None)
    }

    fn run_in(vars: &[(&str, &str)], store: &dyn SecretStore, dirs: Option<Dirs>) -> String {
        let warp = b"\x1b_Gi=31;OK\x1b\\\x1bP>|WarpTerminal\x1b\\\x1b[?62c";
        run_answered(vars, store, dirs, warp, (8, 16))
    }

    fn run_answered(
        vars: &[(&str, &str)],
        store: &dyn SecretStore,
        dirs: Option<Dirs>,
        answers: &[u8],
        window: (u16, u16),
    ) -> String {
        run_on(vars, store, dirs, answers, window, crate::displays::none)
    }

    /// [`run_answered`] on a machine whose displays all have the scale
    /// `displays` returns.
    fn run_on(
        vars: &[(&str, &str)],
        store: &dyn SecretStore,
        dirs: Option<Dirs>,
        answers: &[u8],
        window: (u16, u16),
        displays: fn() -> crate::displays::Displays,
    ) -> String {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        let env = move |k: &str| map.get(k).cloned();
        let which = |p: &str| (p == "pi").then(|| PathBuf::from("/usr/local/bin/pi"));
        let replies = Replies::parse(answers);
        report(&Inputs {
            env: &env,
            set: &|k| env(k).is_some_and(|v| !v.trim().is_empty()),
            replies: Some(&replies),
            not_asked: None,
            window: Some(window),
            displays,
            which: &which,
            secrets: store,
            cache: Ok(PathBuf::from("/c")),
            dirs,
            opencode: None,
            reduce_motion: Some(true),
            versions: &[],
            update: None,
            data_tools: Vec::new(),
            codex_timeout: None,
            network: Vec::new(),
            setup: Vec::new(),
            copies: Vec::new(),
        })
        .join("\n")
    }

    #[test]
    fn opencode_is_reported_with_its_version_and_server() {
        let env = |_: &str| None;
        let which = |p: &str| (p == "opencode").then(|| PathBuf::from("/u/.local/bin/opencode"));
        let text = |version: Option<&str>| {
            let found = crate::opencode::Found {
                cli: Some(crate::opencode::Cli::Launcher),
                version: version.map(str::to_string),
            };
            report(&Inputs {
                env: &env,
                set: &|k| env(k).is_some_and(|v| !v.trim().is_empty()),
                replies: None,
                not_asked: Some("not a terminal"),
                window: None,
                displays: crate::displays::none,
                which: &which,
                secrets: &Store(None),
                cache: Ok(PathBuf::from("/c")),
                dirs: None,
                opencode: Some(&found),
                reduce_motion: None,
                versions: &[],
                update: None,
                data_tools: Vec::new(),
                codex_timeout: None,
                network: Vec::new(),
                setup: Vec::new(),
                copies: Vec::new(),
            })
            .join("\n")
        };
        let said = text(Some("2.0.32"));
        assert!(
            said.contains(
                "  opencode /u/.local/bin/opencode  Tiles not installed; tiles run opencode loads it per session\n           OpenCode 2.0.32, a launcher with a background service: tiles run passes --standalone"
            ),
            "{said}"
        );
        let said = text(None);
        let sentence = crate::opencode::Found {
            cli: Some(crate::opencode::Cli::Launcher),
            version: None,
        }
        .describe()
        .1;
        assert!(sentence.len() > 200, "{sentence}");
        assert!(
            said.contains(&format!("\n           {sentence}\n")),
            "the whole sentence, uncut:\n{said}"
        );
    }

    /// ADR-032: each coding tool's row names its version and the one Tiles
    /// was tested with; the update notice follows the version line and the
    /// check's setting comes before the network line, which names the check.
    #[test]
    fn the_rows_name_each_version_and_the_update_check_has_a_line() {
        use crate::harness::Harness;
        let env = |_: &str| None;
        let which = |p: &str| {
            matches!(p, "pi" | "codex").then(|| PathBuf::from(format!("/usr/local/bin/{p}")))
        };
        let state = crate::update::State {
            checked: Some(1_792_436_886),
            latest: Some(crate::update::Version::parse("0.1.5").unwrap()),
        };
        let versions = [
            (Harness::Pi, Some("1.7.0".to_string())),
            (Harness::Codex, None),
        ];
        let text = report(&Inputs {
            env: &env,
            set: &|k| env(k).is_some_and(|v| !v.trim().is_empty()),
            replies: None,
            not_asked: Some("not a terminal"),
            window: None,
            displays: crate::displays::none,
            which: &which,
            secrets: &Store(None),
            cache: Ok(PathBuf::from("/c")),
            dirs: None,
            opencode: None,
            reduce_motion: None,
            versions: &versions,
            update: Some(&state),
            data_tools: Vec::new(),
            codex_timeout: None,
            network: Vec::new(),
            setup: Vec::new(),
            copies: Vec::new(),
        });
        let joined = text.join("\n");
        assert!(
            joined.contains(
                "\n  pi       /usr/local/bin/pi  1.7.0 (tested with 1.12.0)  Tiles extension not installed; tiles run pi loads it per session\n"
            ),
            "{joined}"
        );
        assert!(
            joined.contains(
                "\n  codex    /usr/local/bin/codex  version unknown (tested with 0.180.0)  Tiles not installed; tiles run codex loads it per session\n"
            ),
            "{joined}"
        );
        assert_eq!(text[1], "Tiles v0.1.5 is available; run tiles update");
        let network = text
            .iter()
            .position(|l| l.starts_with("network: "))
            .unwrap();
        assert!(text[network - 1].starts_with("update check: "), "{joined}");
        assert_eq!(
            text[network],
            "network: only the daily update check (api.github.com)"
        );
    }

    /// On the nightly track the update-check line runs past the 200
    /// characters other lines are cut at, and still ends with the track
    /// and the way back to releases.
    #[test]
    fn the_nightly_update_line_keeps_its_track_whole() {
        use crate::update::{State, Version};
        let env = |_: &str| None;
        let t = 1_792_436_886;
        let state = State {
            checked: Some(t),
            latest: Version::parse_release("9.9.9-nightly.20260102.7"),
        };
        let line = super::update_line(&env, "0.4.1-nightly.20260101.6", Some(&state), t + 60);
        assert!(line.chars().count() > 200, "{line}");
        assert!(
            line.ends_with(
                "seen v9.9.9-nightly.20260102.7; on the nightly track (tiles update --channel stable leaves it)"
            ),
            "{line}"
        );
    }

    #[test]
    fn the_report_names_the_motion_setting_and_its_source() {
        let off = |k: &str| (k == "TILES_MOTION").then(|| "off".to_string());
        let which = |_: &str| None;
        let text = |env: &dyn Fn(&str) -> Option<String>, system: Option<bool>| {
            report(&Inputs {
                env,
                set: &|k| env(k).is_some_and(|v| !v.trim().is_empty()),
                replies: None,
                not_asked: Some("not a terminal"),
                window: None,
                displays: crate::displays::none,
                which: &which,
                secrets: &Store(None),
                cache: Ok(PathBuf::from("/c")),
                dirs: None,
                opencode: None,
                reduce_motion: system,
                versions: &[],
                update: None,
                data_tools: Vec::new(),
                codex_timeout: None,
                network: Vec::new(),
                setup: Vec::new(),
                copies: Vec::new(),
            })
            .join("\n")
        };
        assert!(
            text(&off, Some(true))
                .contains("\nmotion: off, from TILES_MOTION (TILES_MOTION=on|reduce|off)\n")
        );
        let none = |_: &str| None;
        let system = if cfg!(target_os = "macos") {
            "macOS Reduce Motion"
        } else {
            "the desktop's reduced motion"
        };
        assert!(
            text(&none, Some(true)).contains(&format!("\nmotion: reduce, from {system} ")),
            "{}",
            text(&none, Some(true))
        );
        assert!(text(&none, None).contains("\nmotion: on, from default "));
    }

    #[test]
    fn the_report_names_the_scale_and_what_proved_it() {
        // kitty 0.51.1 under Xvfb at 96 dpi, as recorded (ADR-108).
        let kitty = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;18;9t\x1bP1+r6b697474792d71756572792d6470695f78=3936\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;52;c";
        let text = run_answered(
            &[("TERM", "xterm-kitty")],
            &Store(None),
            None,
            kitty,
            (9, 18),
        );
        assert!(
            text.contains("cell 9x18 px, 96 dpi on linux, font 11.0 pt"),
            "{text}"
        );
        assert!(
            text.contains("\n  scale: 1 device px a CSS px, from kitty's dots per inch\n"),
            "{text}"
        );
        let wez = b"\x1bP>|WezTerm 20240203-110809-5046fc22\x1b\\\x1b[6;16;8t\x1b]1337;ReportCellSize=12.0;6.0;1.3\x1b\\\x1b[?65;4;6;18;22c";
        let text = run_answered(
            &[("TERM_PROGRAM", "WezTerm")],
            &Store(None),
            None,
            wez,
            (8, 16),
        );
        assert!(text.contains("ReportCellSize 1.3 px a point"), "{text}");
        assert!(
            text.contains(
                "\n  scale: 1 device px a CSS px, from the terminal's ReportCellSize answer\n"
            ),
            "{text}"
        );
        // Ghostty on a Retina Mac proves none: the server's 2, as before,
        // with the setting that says otherwise named (ADR-179).
        let ghostty = b"\x1b[6;29;13t\x1b[?62;22c";
        let text = run_answered(
            &[("TERM_PROGRAM", "ghostty")],
            &Store(None),
            None,
            ghostty,
            (13, 29),
        );
        assert!(
            text.contains(
                "\n  scale: 2 device px a CSS px, as the terminal proves none; on a 1x display, \
                 set it to 1 with tiles setup --scale 1\n"
            ),
            "{text}"
        );
        // A Mac whose displays all have one scale proves it.
        let text = run_on(
            &[("TERM_PROGRAM", "ghostty")],
            &Store(None),
            None,
            ghostty,
            (13, 29),
            || crate::displays::Displays::Scale(2.0),
        );
        assert!(
            text.contains(
                "\n  scale: 2 device px a CSS px, from the Mac's displays, all of one scale\n"
            ),
            "{text}"
        );
        // Displays of mixed scales, or no answer, prove none, and say so.
        let text = run_on(
            &[("TERM_PROGRAM", "ghostty")],
            &Store(None),
            None,
            ghostty,
            (13, 29),
            || crate::displays::Displays::NoScale,
        );
        assert!(
            text.contains(
                "\n  scale: 2 device px a CSS px, as the terminal proves none and the displays \
                 gave none (mixed scales, or no answer); on a 1x display, set it to 1 with tiles \
                 setup --scale 1\n"
            ),
            "{text}"
        );
        // With displays of mixed scales, the saved setting.
        let dir = std::env::temp_dir().join(format!("tiles-doctor-scale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = dir.display().to_string();
        tiles_mcp::settings::save_scale(&|k| (k == "TILES_CONFIG_DIR").then(|| d.clone()), Some(1))
            .unwrap();
        let saved = [
            ("TERM_PROGRAM", "ghostty"),
            ("TILES_CONFIG_DIR", d.as_str()),
        ];
        let text = run_answered(&saved, &Store(None), None, ghostty, (13, 29));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            text.contains(
                "\n  scale: 1 device px a CSS px, from the saved setting (tiles setup --scale)\n"
            ),
            "{text}"
        );
        let set = [("TERM_PROGRAM", "ghostty"), ("TILES_SCALE", "1")];
        let text = run_answered(&set, &Store(None), None, ghostty, (13, 29));
        assert!(
            text.contains("\n  scale: 1 device px a CSS px, from TILES_SCALE\n"),
            "{text}"
        );
    }

    #[test]
    fn the_report_names_terminal_route_harnesses_and_omni() {
        let text = run(
            &[
                ("TERM_PROGRAM", "WarpTerminal"),
                ("TILES_OMNI_URL", "https://acme.omniapp.co"),
                ("TILES_OMNI_API_KEY", KEY),
            ],
            &Store(None),
        );
        assert!(
            text.contains("terminal: warp, route kitty-precut"),
            "{text}"
        );
        assert!(text.contains("kitty graphics yes"));
        assert!(
            text.contains("  cell size: 16x32 device px, from the window size, read as points"),
            "{text}"
        );
        assert!(text.contains("  pi       /usr/local/bin/pi"));
        assert!(text.contains("  codex    not found on PATH"));
        assert!(
            text.contains(
                "omni: connected to acme.omniapp.co, API key set in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
            ),
            "{text}"
        );
        let text = run(&[], &Store(Some(KEY.into())));
        assert!(
            text.contains("omni: connected to acme.omniapp.co, API key set in the Keychain"),
            "{text}"
        );
        let text = run(
            &[
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", KEY),
            ],
            &Store(None),
        );
        assert!(
            text.contains(
                "omni: connected to cli.omniapp.co, API key set in the Omni CLI environment (OMNI_BASE_URL and OMNI_API_TOKEN, together), for sessions tiles run starts and Codex with Tiles installed only, every shared model; Codex gets TILES_OMNI_MODEL_ID with this login"
            ),
            "{text}"
        );
        // Precedence: Keychain wins over Omni CLI env vars; TILES_ env vars win over both.
        let text = run(
            &[
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", KEY),
            ],
            &Store(Some(KEY.into())),
        );
        assert!(
            text.contains("omni: connected to acme.omniapp.co, API key set in the Keychain"),
            "{text}"
        );
        let text = run(
            &[
                ("TILES_OMNI_URL", "https://tiles.omniapp.co"),
                ("TILES_OMNI_API_KEY", KEY),
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", KEY),
            ],
            &Store(Some(KEY.into())),
        );
        assert!(
            text.contains(
                "omni: connected to tiles.omniapp.co, API key set in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
            ),
            "{text}"
        );
    }

    /// What `tiles run` draws with is what doctor reports: Konsole, which
    /// Tiles does not know, by the kitty graphics it answered, and a herdr
    /// pane whose terminal nothing names by the pictures herdr passes on.
    #[test]
    fn doctor_reports_the_route_tiles_run_draws_with() {
        let konsole = run_answered(
            &[("TERM", "xterm-256color"), ("KONSOLE_VERSION", "230805")],
            &Store(None),
            None,
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b[?62;1;4c",
            (9, 18),
        );
        assert!(
            konsole.contains("terminal: unknown, route kitty-precut ("),
            "{konsole}"
        );
        assert!(!konsole.contains("  pictures: "), "{konsole}");
        let herdr = run_answered(
            &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1-t1-p2")],
            &Store(None),
            None,
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c",
            (9, 18),
        );
        let terminal = herdr
            .lines()
            .find(|l| l.starts_with("terminal: "))
            .unwrap_or_default();
        assert!(
            terminal.starts_with("terminal: unknown inside herdr, route kitty-precut (")
                && terminal.ends_with("; herdr passes kitty graphics through)"),
            "{herdr}"
        );
    }

    /// One line says which way a chart goes under the multiplexer, and why.
    #[test]
    fn doctor_says_which_way_a_chart_goes_under_a_multiplexer() {
        let herdr = b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty\x1b\\\x1b[6;16;8t\x1b[?62;22c";
        let line = |vars: &[(&str, &str)], answers: &[u8]| {
            let text = run_answered(vars, &Store(None), None, answers, (8, 16));
            let lines: Vec<&str> = text.lines().collect();
            let at = lines
                .iter()
                .position(|l| l.starts_with("terminal: "))
                .unwrap_or_else(|| panic!("{text}"));
            let next = lines.get(at + 1).copied().unwrap_or_default();
            (next.to_string(), text)
        };
        let pane = [("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")];
        let rex = [pane[0], pane[1], ("REX_BLOCK", "b1")];
        let (got, text) = line(&rex, herdr);
        assert_eq!(got, "  herdr: pictures pass through to rex", "{text}");
        assert!(
            text.contains(
                "terminal: rex inside herdr, route kitty-precut (REX_* left in the herdr pane)"
            ),
            "{text}"
        );
        assert!(!text.contains("  pictures: "), "{text}");
        let window = if cfg!(target_os = "macos") {
            "charts open in the window beside the terminal"
        } else {
            "charts are drawn as text in the terminal"
        };
        let (got, text) = line(&pane, herdr);
        assert_eq!(
            got,
            "  herdr: pictures pass through to the terminal (nothing names it, so Tiles sends \
             cut pictures; if charts stay blank, set TILES_TERMINAL or TILES_ROUTE=text)",
            "{text}"
        );
        let apple = [
            pane[0],
            pane[1],
            ("__CFBundleIdentifier", "com.apple.Terminal"),
        ];
        let (got, text) = line(&apple, herdr);
        assert_eq!(
            got,
            format!("  herdr: {window}, because the terminal herdr runs in shows no pictures"),
            "{text}"
        );
        let off = b"\x1bP>|libghostty\x1b\\\x1b[?62;22c";
        let (got, text) = line(&rex, off);
        assert_eq!(
            got,
            format!("  herdr: {window}, because herdr's own kitty graphics are off"),
            "{text}"
        );
        let tmux = [
            ("TERM", "tmux-256color"),
            ("TERM_PROGRAM", "tmux"),
            ("TMUX", "/t,1,0"),
            ("REX_BLOCK", "b1"),
        ];
        let (got, text) = line(&tmux, b"\x1bP>|tmux 3.4\x1b\\\x1b[?62;22c");
        assert_eq!(
            got,
            format!(
                "  tmux: {window}, because Tiles sends no pictures through tmux, which passes them \
                 only with allow-passthrough"
            ),
            "{text}"
        );
        let plain = run(&[("TERM_PROGRAM", "WarpTerminal")], &Store(None));
        for name in ["herdr: ", "tmux: ", "screen: "] {
            assert!(!plain.contains(&format!("  {name}")), "{plain}");
        }
    }

    /// The multiplexer line gives the reason `tiles run` draws as text by,
    /// the one the terminal line gives: a first round cut short by the
    /// time-out in a herdr pane is not herdr's kitty graphics being off.
    #[test]
    fn doctor_says_why_a_multiplexer_pane_is_drawn_as_text_as_tiles_run_does() {
        let window = if cfg!(target_os = "macos") {
            "charts open in the window beside the terminal"
        } else {
            "charts are drawn as text in the terminal"
        };
        let pane = [("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")];
        let cut = b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty\x1b\\";
        let text = run_answered(&pane, &Store(None), None, cut, (8, 16));
        assert!(
            text.contains("drawn as text: the terminal did not answer in time"),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "\n  herdr: {window}, because the terminal did not answer in time\n"
            )),
            "{text}"
        );
    }

    /// Where no terminal was asked, as when a tool runs `tiles doctor`, the
    /// line says what `tiles run` decides once one answers: a route the
    /// person forces is still held back by a multiplexer that passes no
    /// pictures, and herdr in a terminal nothing names passes them, with no
    /// time-out, since nothing was asked.
    #[test]
    fn doctor_does_not_pass_a_forced_route_a_multiplexer_holds_back() {
        let window = if cfg!(target_os = "macos") {
            "charts open in the window beside the terminal"
        } else {
            "charts are drawn as text in the terminal"
        };
        let unasked = |vars: &[(&str, &str)]| {
            let map: HashMap<String, String> = vars
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect();
            let env = move |k: &str| map.get(k).cloned();
            report(&Inputs {
                env: &env,
                set: &|k| env(k).is_some_and(|v| !v.trim().is_empty()),
                replies: None,
                not_asked: Some("not a terminal"),
                window: None,
                displays: crate::displays::none,
                which: &|_| None,
                secrets: &Store(None),
                cache: Ok(PathBuf::from("/c")),
                dirs: None,
                opencode: None,
                reduce_motion: None,
                versions: &[],
                update: None,
                data_tools: Vec::new(),
                codex_timeout: None,
                network: Vec::new(),
                setup: Vec::new(),
                copies: Vec::new(),
            })
            .join("\n")
        };
        let tmux = unasked(&[
            ("TERM", "tmux-256color"),
            ("TERM_PROGRAM", "tmux"),
            ("TMUX", "/t,1,0"),
            ("TILES_ROUTE", "kitty-precut"),
        ]);
        assert!(
            tmux.contains(&format!(
                "\n  tmux: {window}, because Tiles sends no pictures through tmux, which passes \
                 them only with allow-passthrough\n"
            )),
            "{tmux}"
        );
        let herdr = unasked(&[
            ("TERM", "xterm-256color"),
            ("TERM_PROGRAM", "herdr"),
            ("REX_BLOCK", "b1"),
            ("TILES_ROUTE", "sixel"),
        ]);
        assert!(
            herdr.contains(&format!(
                "\n  herdr: {window}, because herdr passes no sixel\n"
            )),
            "{herdr}"
        );
        assert!(!tmux.contains("pictures pass through"), "{tmux}");
        assert!(!herdr.contains("pictures pass through"), "{herdr}");
        let unnamed = unasked(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")]);
        assert!(
            unnamed.contains(
                "\n  herdr: pictures pass through to the terminal (nothing names it, so Tiles \
                 sends cut pictures; if charts stay blank, set TILES_TERMINAL or \
                 TILES_ROUTE=text)\n"
            ),
            "{unnamed}"
        );
        assert!(!unnamed.contains("did not answer in time"), "{unnamed}");
    }

    #[test]
    fn doctor_names_rex_and_gives_no_pictures_line() {
        let text = run_answered(
            &[("TERM_PROGRAM", "rex"), ("GHOSTTY_RESOURCES_DIR", "/g")],
            &Store(None),
            None,
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|rex 0.0.1\x1b\\\x1b[?62;22c",
            (8, 16),
        );
        assert!(
            text.contains("terminal: rex, route kitty-precut (TERM_PROGRAM=rex or TERM=xterm-rex)"),
            "{text}"
        );
        assert!(!text.contains("  pictures: "), "{text}");
    }

    #[test]
    fn on_the_text_route_a_line_says_cards_are_drawn_as_text() {
        let text = run(&[("TERM_PROGRAM", "Apple_Terminal")], &Store(None));
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with("terminal: apple-terminal, route text"))
            .unwrap_or_else(|| panic!("{text}"));
        let pictures = lines[at + 1..]
            .iter()
            .find(|l| l.starts_with("  pictures: "))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(
            pictures.starts_with("  pictures: none in this terminal, so tiles run draws each card as text in its place; Warp, Ghostty, kitty, iTerm2, WezTerm and Rex draw them as pictures. Here "),
            "{pictures}"
        );
        assert_eq!(text.matches("  pictures: ").count(), 1, "{text}");
        let warp = run(&[("TERM_PROGRAM", "WarpTerminal")], &Store(None));
        assert!(!warp.contains("  pictures: "), "{warp}");
    }

    #[test]
    fn no_secret_appears_whether_the_key_comes_from_env_or_keychain() {
        for (vars, store) in [
            (
                vec![
                    ("TILES_OMNI_URL", "https://acme.omniapp.co"),
                    ("TILES_OMNI_API_KEY", KEY),
                ],
                Store(None),
            ),
            (
                vec![("TILES_OMNI_URL", "https://acme.omniapp.co")],
                Store(Some(KEY.into())),
            ),
            (vec![], Store(Some(KEY.into()))),
            (
                vec![("TILES_OMNI_URL", "ftp://bad"), ("TILES_OMNI_API_KEY", KEY)],
                Store(None),
            ),
            (vec![("TILES_OMNI_API_KEY", KEY)], Store(None)),
            (
                vec![
                    ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                    ("OMNI_API_TOKEN", KEY),
                ],
                Store(None),
            ),
            (
                vec![("OMNI_BASE_URL", "https://cli.omniapp.co")],
                Store(Some(KEY.into())),
            ),
            (
                vec![("OMNI_BASE_URL", "ftp://bad"), ("OMNI_API_TOKEN", KEY)],
                Store(None),
            ),
            (vec![("OMNI_API_TOKEN", KEY)], Store(None)),
            (
                vec![
                    ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                    ("OMNI_API_TOKEN", "bad omni_planted_key_7Yq2xL9vR4\n"),
                ],
                Store(None),
            ),
        ] {
            let text = run(&vars, &store);
            assert!(!text.contains(KEY), "{text}");
            assert!(!text.contains("7Yq2"), "{text}");
        }
    }

    /// ADR-074: an install that runs Tiles unasked is flagged while the login
    /// cannot be read, unless it is one the installed server never uses.
    #[test]
    fn an_unasked_install_is_flagged_while_the_login_cannot_be_read() {
        struct Locked;
        impl SecretStore for Locked {
            fn any_key(&self) -> Result<bool, ConfigError> {
                self.get("api-key").map(|_| false)
            }

            fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
                Err(ConfigError::Keychain {
                    account: account.into(),
                    code: Some(-25_308),
                })
            }
        }
        let root = std::env::temp_dir().join(format!("tiles-doctor-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = Dirs {
            home: root.clone(),
            config_home: root.join("xdg"),
            codex_home: root.join("codex"),
        };
        let config = crate::addons::opencode_config(
            "/opt/tiles",
            &[],
            &tiles_mcp::source::Reach::default(),
            &[],
            &root.join("xdg/opencode/tiles-instructions.md"),
        );
        crate::addons::write_file(
            &root.join("xdg/opencode/config.json"),
            config.to_string().as_bytes(),
        )
        .unwrap();
        crate::addons::write_file(
            &root.join("codex/config.toml"),
            b"[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\n",
        )
        .unwrap();
        let half = |k| {
            run_in(
                &[(k, "https://acme.omniapp.co")],
                &Store(None),
                Some(dirs.clone()),
            )
        };
        let locked = run_in(&[], &Locked, Some(dirs.clone()));
        assert!(locked.contains("unlock the login Keychain"), "{locked}");
        for (text, there) in [(&half("TILES_OMNI_URL"), "is"), (&locked, "may be")] {
            assert!(
                text.contains(&format!(
                    "omni: there {there} a login, but it cannot be used: "
                )),
                "{text}"
            );
            assert!(text.contains("run tiles install opencode"), "{text}");
            assert!(text.contains("run tiles install codex"), "{text}");
        }
        let cli = half("OMNI_BASE_URL");
        assert!(
            cli.contains("omni: there is a login, but it cannot be used: "),
            "{cli}"
        );
        assert!(!cli.contains("warning:"), "{cli}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One machine, checked with Omni, without it and with the warehouse.
    fn an_install_that_still_runs_tiles_tools_unasked_is_flagged_once_omni_is_set() {
        let root = std::env::temp_dir().join(format!("tiles-doctor-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = Dirs {
            home: root.clone(),
            config_home: root.join("xdg"),
            codex_home: root.join("codex"),
        };
        let opencode = crate::addons::opencode_config(
            "/opt/tiles",
            &[],
            &tiles_mcp::source::Reach::default(),
            &[],
            &root.join("xdg/opencode/tiles-instructions.md"),
        );
        crate::addons::write_file(
            &root.join("xdg/opencode/config.json"),
            opencode.to_string().as_bytes(),
        )
        .unwrap();
        crate::addons::write_file(
            &root.join("codex/config.toml"),
            b"[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n",
        )
        .unwrap();
        let keychain = Store(Some(KEY.into()));
        let text = run_in(&[], &keychain, Some(dirs.clone()));
        let warnings: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("  warning: "))
            .collect();
        assert_eq!(warnings.len(), 2, "{text}");
        assert!(
            warnings[0].ends_with("run tiles install opencode"),
            "{text}"
        );
        assert!(warnings[1].ends_with("run tiles install codex"), "{text}");
        let no_omni = run_in(&[], &Store(None), Some(dirs.clone()));
        assert!(!no_omni.contains("warning:"), "{no_omni}");
        let warehouse = |dirs: Option<Dirs>| {
            report(&Inputs {
                env: &|_| None,
                set: &|_| false,
                replies: None,
                not_asked: Some("not a terminal"),
                window: None,
                displays: crate::displays::none,
                which: &|_| None,
                secrets: &Store(None),
                cache: Ok(PathBuf::from("/c")),
                dirs,
                opencode: None,
                reduce_motion: None,
                versions: &[],
                update: None,
                data_tools: vec!["warehouse_models", "warehouse_columns"],
                codex_timeout: Some(330),
                network: vec![
                    "warehouse calls to bigquery.googleapis.com and oauth2.googleapis.com",
                ],
                setup: Vec::new(),
                copies: Vec::new(),
            })
            .join("\n")
        };
        let said = warehouse(Some(dirs.clone()));
        assert_eq!(
            said.lines()
                .filter(|l| l.starts_with("  warning: "))
                .count(),
            3,
            "a configured warehouse flags them too, and Codex's short wait: {said}"
        );
        assert!(
            said.contains("  warning: Codex's tiles server has no tool_timeout_sec, so Codex may stop waiting before a query ends; run tiles install codex"),
            "{said}"
        );
        assert!(
            said.ends_with(
                "network: only warehouse calls to bigquery.googleapis.com and oauth2.googleapis.com"
            ),
            "{said}"
        );
        let changed = crate::install::reapply_approvals(
            &dirs,
            &[tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL],
            None,
        );
        assert_eq!(changed.len(), 2, "{changed:?}");
        let text = run_in(&[], &keychain, Some(dirs.clone()));
        assert!(!text.contains("warning:"), "{text}");
        let said = warehouse(Some(dirs.clone()));
        assert_eq!(
            said.lines()
                .filter(|l| l.starts_with("  warning: "))
                .count(),
            2,
            "the OpenCode file does not list the warehouse tools yet, and Codex waits too little: {said}"
        );
        crate::install::reapply_approvals(
            &dirs,
            &["warehouse_models", "warehouse_columns"],
            Some(330),
        );
        assert!(!warehouse(Some(dirs)).contains("warning:"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn doctor_checks_jsonc_opencode_config_and_warns_on_broken_file() {
        let root = std::env::temp_dir().join(format!("tiles-doctor-jsonc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = Dirs {
            home: root.clone(),
            config_home: root.join("xdg"),
            codex_home: root.join("codex"),
        };
        let file = root.join("xdg/opencode/config.json");
        let keychain = Store(Some(KEY.into()));

        // A JSONC config with // and /* */ comments, trailing commas, and a
        // URL containing // inside a string, holding the tiles server at allow.
        let commented_unasked = br#"{
  // OpenCode allows line comments and trailing commas.
  "$schema": "https://opencode.ai/config.json",
  /* Block comment above the server */
  "mcp": {
    "tiles": {
      "type": "local",
      "command": ["/opt/tiles", "mcp"],
      "enabled": true,
    },
  },
  "permission": {
    "tiles_chart": "allow", // still unasked
    "tiles_theme": "allow",
  },
}
"#;
        crate::addons::write_file(&file, commented_unasked).unwrap();
        let text = run_in(&[], &keychain, Some(dirs.clone()));
        let warnings: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("  warning: "))
            .collect();
        assert_eq!(warnings.len(), 1, "{text}");
        assert!(
            warnings[0].contains("OpenCode's config.json")
                && warnings[0].contains("refuses that file")
                && warnings[0].contains("by hand"),
            "{text}"
        );

        // Once every Tiles tool asks, doctor checks the commented config
        // normally and stays quiet.
        let commented_asks = br#"{
  // Every Tiles tool asks now.
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "tiles": {
      "type": "local", /* inline block comment */
      "command": ["/opt/tiles", "mcp"],
      "enabled": true,
    },
  },
  "permission": {
    "tiles_chart": "ask",
    "tiles_theme": "ask",
    "tiles_omni_topics": "ask",
    "tiles_omni_fields": "ask",
    "tiles_pane_open": "ask",
    "tiles_pane_state": "ask",
  },
}
"#;
        crate::addons::write_file(&file, commented_asks).unwrap();
        let text = run_in(&[], &keychain, Some(dirs.clone()));
        assert!(!text.contains("warning:"), "{text}");

        // A broken file that names the tiles server produces a clear warning
        // naming the file and the parse error.
        crate::addons::write_file(&file, b"{\n  // broken\n  \"mcp\": { \"tiles\": oops }\n")
            .unwrap();
        let text = run_in(&[], &keychain, Some(dirs.clone()));
        let warnings: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("  warning: "))
            .collect();
        assert_eq!(warnings.len(), 1, "{text}");
        let path_str = file.display().to_string();
        assert!(
            warnings[0].contains(&path_str)
                && warnings[0].contains("could not be parsed")
                && warnings[0].contains("line 3"),
            "{text}"
        );

        // Hostile bytes in an unparseable config never reach the terminal raw.
        crate::addons::write_file(&file, "\x1b]52;c;eA==\x07\u{202e}{\"tiles\" bad".as_bytes())
            .unwrap();
        let text = run_in(&[], &keychain, Some(dirs));
        assert!(text.contains("  warning: "), "{text}");
        assert!(
            text.lines()
                .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
            "{text}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hostile_environment_values_are_printed_plain() {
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
                "TILES_OMNI_URL",
                "OMNI_BASE_URL",
                "OMNI_API_TOKEN",
            ] {
                let text = run(&[(key, e)], &Store(None));
                assert!(
                    text.lines()
                        .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                    "{key} {e:?}"
                );
            }
        }
        assert!(run(&[], &Store(None)).contains(&format!("\n{}\n", super::NOT_CONNECTED)));
    }

    #[test]
    fn a_harness_on_path_without_tiles_set_up_is_offered_tiles_setup() {
        use crate::harness::Harness;
        use crate::setup::{Plan, hints};
        let lines = |plans: &[(Harness, Plan)]| {
            report(&Inputs {
                env: &|_| None,
                set: &|_| false,
                replies: None,
                not_asked: Some("not a terminal"),
                window: None,
                displays: crate::displays::none,
                which: &|_| None,
                secrets: &Store(None),
                cache: Ok(PathBuf::from("/c")),
                dirs: None,
                opencode: None,
                reduce_motion: None,
                versions: &[],
                update: None,
                data_tools: Vec::new(),
                codex_timeout: None,
                network: Vec::new(),
                setup: hints(plans),
                copies: Vec::new(),
            })
        };
        let install = |h: &str| Plan::Install(PathBuf::from(h), Vec::new());
        let text = lines(&[
            (Harness::Pi, install("/bin/pi")),
            (
                Harness::Claude,
                Plan::Replace(
                    PathBuf::from("/bin/claude"),
                    "set up with another tiles, /old/tiles".into(),
                    Vec::new(),
                ),
            ),
            (Harness::Codex, install("/bin/codex")),
        ]);
        let rows = text
            .iter()
            .rposition(|l| l.ends_with("not found on PATH"))
            .unwrap();
        assert_eq!(
            text[rows + 1..rows + 3],
            [
                "  setup: Tiles is not set up, or is out of date, for Pi and Codex; run tiles setup",
                "  setup: Claude Code is set up with another tiles, /old/tiles; run tiles setup to replace it",
            ]
        );
        let current = lines(&[(
            Harness::OpenCode,
            Plan::Current(PathBuf::from("/bin/opencode")),
        )]);
        // No offer to run setup; the scale line's own `tiles setup --scale 1`
        // is a setting, not that offer (ADR-179).
        assert!(!current.iter().any(|l| l.contains("run tiles setup")));
        assert!(!current.iter().any(|l| l.trim_start().starts_with("setup:")));
    }

    /// Installs Tiles under `dirs` for each coding tool in `set_up`, as
    /// `tiles install` leaves it.
    fn install_for(dirs: &Dirs, set_up: &[crate::harness::Harness]) {
        use crate::harness::Harness;
        let write = |path: PathBuf, text: &str| {
            crate::addons::write_file(&path, text.as_bytes()).unwrap();
        };
        for h in set_up {
            match h {
                Harness::Pi => write(
                    crate::install::pi_extension(&dirs.home).join("index.ts"),
                    "",
                ),
                Harness::OpenCode => {
                    let instructions = dirs.config_home.join("opencode/tiles-instructions.md");
                    write(instructions.clone(), "");
                    let config = crate::addons::opencode_config(
                        "/opt/tiles",
                        &[],
                        &tiles_mcp::source::Reach::default(),
                        &[],
                        &instructions,
                    );
                    write(
                        dirs.config_home.join("opencode/config.json"),
                        &config.to_string(),
                    );
                }
                Harness::Claude => write(
                    dirs.home.join(".claude.json"),
                    r#"{"mcpServers":{"tiles":{"command":"/opt/tiles","args":["mcp"]}}}"#,
                ),
                Harness::Codex => write(
                    dirs.codex_home.join("config.toml"),
                    "[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n",
                ),
            }
        }
    }

    /// A machine for the whole-report snapshots: a home under `name` where
    /// Tiles is installed for each coding tool in `set_up`, every install
    /// asking before an Omni call, and the report `tiles doctor` prints there
    /// in Warp with the coding tools in `on_path` at their tested versions.
    fn snapshot(
        name: &str,
        on_path: &[crate::harness::Harness],
        set_up: &[crate::harness::Harness],
        omni: bool,
    ) -> (PathBuf, String) {
        use crate::harness::Harness;
        let root = std::env::temp_dir().join(format!("tiles-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = Dirs {
            home: root.join("home"),
            config_home: root.join("home/.config"),
            codex_home: root.join("home/.codex"),
        };
        install_for(&dirs, set_up);
        crate::install::reapply_approvals(
            &dirs,
            &[tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL],
            None,
        );
        let env = |k: &str| match k {
            "TERM_PROGRAM" => Some("WarpTerminal".to_string()),
            "TILES_UPDATE_CHECK" => Some("off".to_string()),
            _ => None,
        };
        let which = |p: &str| {
            on_path
                .iter()
                .any(|h| h.name() == p)
                .then(|| PathBuf::from(format!("/usr/local/bin/{p}")))
        };
        let versions: Vec<(Harness, Option<String>)> = [
            (Harness::Pi, "1.10.0"),
            (Harness::OpenCode, "1.19.6"),
            (Harness::Claude, "2.1.354"),
            (Harness::Codex, "0.180.0"),
        ]
        .into_iter()
        .filter(|(h, _)| on_path.contains(h))
        .map(|(h, v)| (h, Some(v.to_string())))
        .collect();
        let opencode = crate::opencode::Found {
            cli: Some(crate::opencode::Cli::Public),
            version: Some("1.19.6".into()),
        };
        // What tiles doctor passes from tiles setup's plans and the shell's
        // status line, each pinned in its own tests.
        let plans: Vec<(Harness, crate::setup::Plan)> = on_path
            .iter()
            .filter(|h| !set_up.contains(h))
            .map(|h| {
                (
                    *h,
                    crate::setup::Plan::Install(PathBuf::from(h.name()), Vec::new()),
                )
            })
            .collect();
        let mut setup = crate::setup::hints(&plans);
        setup.push(format!(
            "  shell: Tiles is in zsh ({}): pi, opencode, claude and codex typed in a new terminal tab start with Tiles",
            dirs.home.join(".zshrc").display()
        ));
        let replies = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|WarpTerminal\x1b\\\x1b[?62c");
        let text = report(&Inputs {
            env: &env,
            set: &|k| env(k).is_some(),
            replies: Some(&replies),
            not_asked: None,
            window: Some((8, 16)),
            displays: crate::displays::none,
            which: &which,
            secrets: &Store(omni.then(|| KEY.to_string())),
            cache: Ok(root.join("cache")),
            dirs: Some(dirs),
            opencode: on_path.contains(&Harness::OpenCode).then_some(&opencode),
            reduce_motion: None,
            versions: &versions,
            update: None,
            data_tools: Vec::new(),
            codex_timeout: None,
            network: Vec::new(),
            setup,
            copies: Vec::new(),
        })
        .join("\n");
        (root, text)
    }

    /// The first lines of every snapshot, through `motion:`.
    fn snapshot_head() -> String {
        format!(
            "tiles {} (chart schema {})
terminal: warp, route kitty-precut (TERM_PROGRAM=WarpTerminal)
  answers: XTVERSION WarpTerminal, kitty graphics yes, sixel no
  cell size: 16x32 device px, from the window size, read as points
  scale: 2 device px a CSS px, as the terminal proves none; on a 1x display, set it to 1 with tiles setup --scale 1
  overrides: TILES_TERMINAL=unset, TILES_ROUTE=unset, TILES_CELL_PX=unset
motion: on, from default (TILES_MOTION=on|reduce|off)
hover: off, because warp is not yet checked for it
",
            tiles_intent::TILES_VERSION,
            tiles_intent::SCHEMA_VERSION
        )
    }

    #[test]
    fn snapshot_of_a_healthy_setup() {
        use crate::harness::Harness;
        let (root, text) = snapshot("healthy", &Harness::ALL, &Harness::ALL, true);
        assert_eq!(
            text,
            format!(
                "{}coding tools:
  pi       /usr/local/bin/pi  1.10.0 (tested with 1.12.0)  Tiles extension installed
  opencode /usr/local/bin/opencode  1.19.6 (tested with 1.19.6)  Tiles installed
           OpenCode 1.19.6, sst/opencode's CLI: each TUI starts its own server, which loads the session's tiles server from OPENCODE_CONFIG_CONTENT; tested with 1.19.6
  claude   /usr/local/bin/claude  2.1.354 (tested with 2.1.354)  Tiles installed
  codex    /usr/local/bin/codex  0.180.0 (tested with 0.180.0)  Tiles installed
  shell: Tiles is in zsh ({home}/.zshrc): pi, opencode, claude and codex typed in a new terminal tab start with Tiles
cards: {root}/cache/cards, 0 saved
omni: connected to acme.omniapp.co, API key set in the Keychain, every shared model
update check: off (TILES_UPDATE_CHECK=off); tiles update still installs a release from tileshq/tiles
network: only Omni queries to acme.omniapp.co",
                snapshot_head(),
                home = root.join("home").display(),
                root = root.display(),
            )
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_with_a_coding_tool_missing_and_one_not_set_up() {
        use crate::harness::Harness;
        let (root, text) = snapshot(
            "missing",
            &[Harness::Pi, Harness::OpenCode, Harness::Claude],
            &[Harness::Pi, Harness::OpenCode],
            true,
        );
        assert_eq!(
            text,
            format!(
                "{}coding tools:
  pi       /usr/local/bin/pi  1.10.0 (tested with 1.12.0)  Tiles extension installed
  opencode /usr/local/bin/opencode  1.19.6 (tested with 1.19.6)  Tiles installed
           OpenCode 1.19.6, sst/opencode's CLI: each TUI starts its own server, which loads the session's tiles server from OPENCODE_CONFIG_CONTENT; tested with 1.19.6
  claude   /usr/local/bin/claude  2.1.354 (tested with 2.1.354)  Tiles not installed; tiles run claude loads it per session
  codex    not found on PATH
  setup: Tiles is not set up, or is out of date, for Claude Code; run tiles setup
  shell: Tiles is in zsh ({home}/.zshrc): pi, opencode, claude and codex typed in a new terminal tab start with Tiles
cards: {root}/cache/cards, 0 saved
omni: connected to acme.omniapp.co, API key set in the Keychain, every shared model
update check: off (TILES_UPDATE_CHECK=off); tiles update still installs a release from tileshq/tiles
network: only Omni queries to acme.omniapp.co",
                snapshot_head(),
                home = root.join("home").display(),
                root = root.display(),
            )
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A user who installed with the curl line has no copy of the repository,
    /// so the Omni line points at the guide every install carries: the
    /// `tiles omni --help` page, not a path in the repository.
    #[test]
    fn the_omni_line_points_at_a_guide_every_install_has() {
        assert!(
            super::NOT_CONNECTED.ends_with("(tiles omni --help)"),
            "{}",
            super::NOT_CONNECTED
        );
        let typed = ["omni", "--help"].map(String::from);
        assert_eq!(
            crate::parse_args(&typed),
            Ok(crate::Command::HelpFor("omni".into()))
        );
        let page = crate::help::command("omni", &[]).expect("tiles omni --help");
        assert!(page.contains("tiles omni set-key"), "{page}");
        assert!(!page.contains("docs/"), "{page}");
    }

    #[test]
    fn snapshot_with_omni_not_connected() {
        use crate::harness::Harness;
        let (root, text) = snapshot("no-omni", &Harness::ALL, &Harness::ALL, false);
        assert_eq!(
            text,
            format!(
                "{}coding tools:
  pi       /usr/local/bin/pi  1.10.0 (tested with 1.12.0)  Tiles extension installed
  opencode /usr/local/bin/opencode  1.19.6 (tested with 1.19.6)  Tiles installed
           OpenCode 1.19.6, sst/opencode's CLI: each TUI starts its own server, which loads the session's tiles server from OPENCODE_CONFIG_CONTENT; tested with 1.19.6
  claude   /usr/local/bin/claude  2.1.354 (tested with 2.1.354)  Tiles installed
  codex    /usr/local/bin/codex  0.180.0 (tested with 0.180.0)  Tiles installed
  shell: Tiles is in zsh ({home}/.zshrc): pi, opencode, claude and codex typed in a new terminal tab start with Tiles
cards: {root}/cache/cards, 0 saved
omni: not connected (optional); run tiles omni set-key https://yourcompany.omniapp.co to connect it (tiles omni --help)
update check: off (TILES_UPDATE_CHECK=off); tiles update still installs a release from tileshq/tiles
network: none",
                snapshot_head(),
                home = root.join("home").display(),
                root = root.display(),
            )
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A card drawn with motion on is saved with its entrance frames, its
    /// geometry and its call; the `cards:` line counts its `<id>.png` once,
    /// as `tiles cache clear` does.
    #[test]
    fn the_cards_line_counts_a_card_with_its_entrance_frames_once() {
        let dir = std::env::temp_dir().join(format!("tiles-doctor-cards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = tiles_mcp::cache::Cache::open(&dir).unwrap();
        cache.write_card("00000a", b"png").unwrap();
        cache
            .write_frames("00000a", &vec![b"frame".to_vec(); 12])
            .unwrap();
        cache.write_meta("00000a", &serde_json::json!({})).unwrap();
        cache.write_call("00000a", &serde_json::json!({})).unwrap();
        let env = |_: &str| None;
        let said = report(&Inputs {
            env: &env,
            set: &|_| false,
            replies: None,
            not_asked: Some("not a terminal"),
            window: None,
            displays: crate::displays::none,
            which: &|_| None,
            secrets: &Store(None),
            cache: Ok(dir.clone()),
            dirs: None,
            opencode: None,
            reduce_motion: None,
            versions: &[],
            update: None,
            data_tools: Vec::new(),
            codex_timeout: None,
            network: Vec::new(),
            setup: Vec::new(),
            copies: Vec::new(),
        });
        let _ = std::fs::remove_dir_all(&dir);
        let line = format!("cards: {}, 1 saved", dir.join("cards").display());
        assert!(said.contains(&line), "{said:#?}");
    }

    #[test]
    fn the_network_line_names_only_what_tiles_reaches() {
        use super::network_line;
        assert_eq!(network_line(false, None, &[]), "network: none");
        assert_eq!(
            network_line(true, None, &[]),
            "network: only the daily update check (api.github.com)"
        );
        assert_eq!(
            network_line(true, Some("acme.omniapp.co"), &[]),
            "network: the daily update check (api.github.com) and Omni queries to acme.omniapp.co"
        );
        assert_eq!(
            network_line(
                true,
                Some("acme.omniapp.co"),
                &["warehouse calls to bigquery.googleapis.com".into()]
            ),
            "network: the daily update check (api.github.com), Omni queries to acme.omniapp.co and warehouse calls to bigquery.googleapis.com"
        );
    }
}
