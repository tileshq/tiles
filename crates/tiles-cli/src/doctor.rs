//! `tiles doctor`: the terminal, the image route and why, the cell size cards
//! are drawn for and where it came from, each harness and its add-on, the card
//! cache, and the Omni configuration, with no secret in any line (ADR-008,
//! ADR-009). The Omni key is reported as set or not; the URL
//! only by its host. With Omni, or an Omni login that cannot be read
//! (ADR-074), or a registered source configured, an install that still runs a
//! Tiles tool without asking is flagged with the command that fixes it; each
//! registered source adds its own lines after these. Each harness's row names
//! its version and the newest one Tiles was proved on, and the update check's
//! setting and last run have a line (ADR-032). After the harness rows, a
//! `setup:` line names the harnesses `tiles setup` would set up (ADR-035),
//! and a `shell:` line says whether a harness typed at a zsh, bash or fish
//! prompt starts through `tiles run`, and through which files (ADR-069). On
//! the text route a `pictures:` line says cards will not draw inline there
//! and how they open instead (ADR-046).

use std::path::PathBuf;

use tiles_omni::{ConfigError, Login, OmniConfig, SecretStore};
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
    pub displays: fn() -> Option<f32>,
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
    /// macOS's Reduce Motion, `None` when it cannot be read.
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
    /// command that moves it aside, and per newer one behind it
    /// ([`crate::copies::Copies::doctor`]).
    pub copies: Vec<String>,
}

fn installed(h: Harness, dirs: Option<&Dirs>) -> &'static str {
    let exists = |p: Option<PathBuf>| p.is_some_and(|p| p.exists());
    match h {
        Harness::Pi => {
            if exists(dirs.map(|d| d.home.join(".pi/agent/extensions/tiles/index.ts"))) {
                "add-on installed"
            } else {
                "add-on not installed (tiles run pi loads it per session)"
            }
        }
        Harness::OpenCode => {
            if exists(dirs.map(|d| d.config_home.join("opencode/tiles-instructions.md"))) {
                "installed (config.json)"
            } else {
                "not installed (tiles run opencode loads Tiles per session)"
            }
        }
        Harness::Claude | Harness::Codex => {
            "MCP server per session through tiles run; tiles install adds it for good"
        }
    }
}

/// The terminal, its answers and the cell size cards are drawn for.
fn terminal_lines(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let mut out = Vec::new();
    let mut cards = None;
    let terminal = match detect::detect(i.env, i.replies) {
        Ok(d) => {
            out.push(format!("terminal: {d}"));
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
        answers.push(format!(
            "kitty graphics {}",
            if r.kitty_graphics { "yes" } else { "no" }
        ));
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
        crate::run::scale_fact(crate::run::scale(
            i.replies, i.env, terminal, i.window, i.displays
        ))
    ));
    out.extend(cards.map(|c| format!("  {c}")));
    out
}

/// The `harnesses:` line and one row per harness, with its version and
/// install state.
fn harness_lines(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let mut out = vec!["harnesses:".to_string()];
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
                    installed(h, i.dirs.as_ref())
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

/// The Omni line, and whether there is a login every installed server uses,
/// readable or not (ADR-074); the Omni CLI's is not one.
fn omni_line(i: &Inputs<'_>) -> (String, bool) {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    match OmniConfig::read(i.env, i.set, i.secrets) {
        Login::Found(cfg) => {
            let cli = cfg.source == tiles_omni::Source::OmniCli;
            let line = format!(
                "omni: configured for {}, API key set {}, {}{}",
                clean(cfg.base.authority()),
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
            (line, !cli)
        }
        Login::Absent => {
            let why = ConfigError::Missing("URL").to_string();
            (format!("omni: not configured: {}", clean(&why)), false)
        }
        Login::Unreadable(source, e) => (
            format!(
                "omni: {} a login, but it cannot be used: {}",
                crate::login::there(&e),
                clean(&e.to_string())
            ),
            source != tiles_omni::Source::OmniCli,
        ),
    }
}

/// The report, line by line.
#[must_use]
pub fn report(i: &Inputs<'_>) -> Vec<String> {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let mut out = vec![format!(
        "tiles {} (intent schema {})",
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
        crate::update::notice(current, state, crate::update::packaged_here(i.env))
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
    out.extend(harness_lines(i));
    match &i.cache {
        Ok(dir) => {
            let cards = std::fs::read_dir(dir.join("cards")).map_or(0, |d| {
                d.filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
                    .count()
            });
            out.push(format!(
                "cards: {} ({cards} saved)",
                clean(&dir.display().to_string())
            ));
        }
        Err(e) => out.push(format!("cards: {}", clean(e))),
    }
    let mut data_tools = i.data_tools.clone();
    let (line, installs_use_it) = omni_line(i);
    if installs_use_it {
        data_tools.extend([tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL]);
    }
    out.push(line);
    out.extend(stale_lines(i, &data_tools));
    out.push(clean(&crate::update::doctor_line(
        i.env,
        current,
        i.update,
        crate::update::now(),
    )));
    let mut network =
        "network: none, except Omni queries to the host above (ADR-005), the update check (ADR-032)"
            .to_string();
    for hosts in &i.network {
        network.push_str(", ");
        network.push_str(&clean(hosts));
    }
    if let Some(at) = network.rfind(", ") {
        network.replace_range(at..at + 2, " and ");
    }
    out.push(network);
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
        displays: fn() -> Option<f32>,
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
                "  opencode /u/.local/bin/opencode  not installed (tiles run opencode loads Tiles per session)\n           OpenCode 2.0.32, a launcher with a background service: tiles run passes --standalone"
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

    /// ADR-032: each harness's row names its version and the one Tiles was
    /// proved on; the update notice follows the version line and the
    /// check's setting comes before the network line.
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
                "\n  pi       /usr/local/bin/pi  1.7.0 (proved on 1.8.0)  add-on not installed"
            ),
            "{joined}"
        );
        assert!(
            joined.contains(
                "\n  codex    /usr/local/bin/codex  version unknown (proved on 0.174.0)  MCP server"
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
            "network: none, except Omni queries to the host above (ADR-005) and the update check (ADR-032)"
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
        assert!(text(&none, Some(true)).contains("\nmotion: reduce, from macOS Reduce Motion "));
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
        // with the setting that says otherwise named (ADR-134).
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
            || Some(2.0),
        );
        assert!(
            text.contains(
                "\n  scale: 2 device px a CSS px, from the Mac's displays, all of one scale\n"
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
                "omni: configured for acme.omniapp.co, API key set in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
            ),
            "{text}"
        );
        let text = run(&[], &Store(Some(KEY.into())));
        assert!(
            text.contains("omni: configured for acme.omniapp.co, API key set in the Keychain"),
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
                "omni: configured for cli.omniapp.co, API key set in the Omni CLI environment (OMNI_BASE_URL and OMNI_API_TOKEN, together), for sessions tiles run starts and Codex with Tiles installed only, every shared model; Codex gets TILES_OMNI_MODEL_ID with this login"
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
            text.contains("omni: configured for acme.omniapp.co, API key set in the Keychain"),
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
                "omni: configured for tiles.omniapp.co, API key set in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
            ),
            "{text}"
        );
    }

    #[test]
    fn doctor_names_rex_and_gives_no_pictures_line() {
        let text = run(
            &[("TERM_PROGRAM", "rex"), ("GHOSTTY_RESOURCES_DIR", "/g")],
            &Store(None),
        );
        assert!(
            text.contains("terminal: rex, route kitty-precut (TERM_PROGRAM=rex or TERM=xterm-rex)"),
            "{text}"
        );
        assert!(!text.contains("  pictures: "), "{text}");
    }

    #[test]
    fn on_the_text_route_a_line_says_cards_will_not_draw_inline() {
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
            pictures.starts_with("  pictures: none in this terminal, so cards will not draw inline here; Warp, Ghostty, kitty, iTerm2, WezTerm and Rex draw them inline. Here "),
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
                network: vec!["warehouse calls to bigquery.googleapis.com and oauth2.googleapis.com (ADR-031)"],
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
                "network: none, except Omni queries to the host above (ADR-005), the update check (ADR-032) and warehouse calls to bigquery.googleapis.com and oauth2.googleapis.com (ADR-031)"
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
        assert!(run(&[], &Store(None)).contains("omni: not configured: no Omni URL"));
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
        // is a setting, not that offer (ADR-134).
        assert!(!current.iter().any(|l| l.contains("run tiles setup")));
        assert!(!current.iter().any(|l| l.trim_start().starts_with("setup:")));
    }
}
