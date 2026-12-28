use std::cell::RefCell;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use tiles_mcp::source::Found;
use tiles_omni::{BaseUrl, ConfigError, Login, OmniConfig, SecretStore, Source};

use tiles_term::style::{Mark, Style};

use super::{
    Args, CLAUDE_FIX, Change, Inputs, Plan, Registered, Report, Row, add_cards, apply,
    claude_configured_in, harness_row, hints, parse, plan, report, run, run_auto,
};
use crate::copies::{Copies, Other, Place};
use crate::harness::Harness;
use crate::install::{self, Dirs, Step};
use crate::login;

/// The terminal's step in these reports.
fn warp() -> Row {
    Row::new(Mark::Done, "Terminal", "warp: nothing to set up")
}

/// The first line of everything setup prints.
fn header() -> String {
    format!("Tiles {} setup\n", tiles_intent::TILES_VERSION)
}

/// Args with only `--yes` or `--dry-run`.
fn answered(yes: bool, dry_run: bool) -> Args {
    Args {
        yes,
        dry_run,
        verbose: false,
        scale: None,
        auto: false,
        tools: false,
    }
}

fn dirs(name: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("tiles-setup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Dirs {
        home: root.join("home"),
        config_home: root.join("xdg"),
        codex_home: root.join("codex"),
    }
}

fn spec(h: Harness) -> crate::addons::Spec {
    install::spec(
        h,
        PathBuf::from("/opt/tiles"),
        tiles_mcp::source::Reach::default(),
        &Login::Absent,
        Vec::new(),
    )
}

/// What setup reports and the login it counts, where `present` says which
/// keys are set besides what `env` holds.
fn omni(
    env: &dyn Fn(&str) -> Option<String>,
    present: &dyn Fn(&str) -> bool,
    secrets: &dyn SecretStore,
) -> (Found, login::Found) {
    let set = |k: &str| present(k) || env(k).is_some();
    let login = OmniConfig::find(env, &set, secrets);
    (super::omni(env, &login), login)
}

/// A login for `host` found in `source`.
fn found_in(host: &str, source: Source) -> login::Found {
    let base = BaseUrl::parse(&format!("https://{host}")).unwrap();
    Login::Found((base, source))
}

fn on_path(name: &str) -> PathBuf {
    PathBuf::from(format!("/bin/{name}"))
}

/// What `codex mcp add tiles --env TILES_DRAW=text -- /opt/tiles mcp`
/// (codex-cli 0.163.0) writes.
const CODEX_ADDED: &str = "[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n\n[mcp_servers.tiles.env]\nTILES_DRAW = \"text\"\n";

/// What `claude mcp get tiles` (Claude Code 2.1.304) prints after `claude
/// mcp add --scope user tiles -e TILES_DRAW=text -- /opt/tiles mcp`.
const CLAUDE_ADDED: &str = "tiles:\n  Scope: User config (available in all your projects)\n  Status: \u{2714} Connected\n  Type: stdio\n  Command: /opt/tiles\n  Args: mcp\n  Environment:\n    TILES_DRAW=text\n\nTo remove this server, run: claude mcp remove \"tiles\" -s user\n";

#[test]
fn it_takes_yes_dry_run_and_verbose_only() {
    let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert_eq!(args(&[]).unwrap(), Args::default());
    assert_eq!(
        args(&["--yes", "--dry-run", "--verbose"]).unwrap(),
        Args {
            yes: true,
            dry_run: true,
            verbose: true,
            scale: None,
            auto: false,
            tools: false,
        }
    );
    assert!(args(&["-y"]).is_err(), "--yes is the one spelling");
    let e = args(&["--force\u{1b}[2J"]).unwrap_err();
    assert!(e.starts_with("setup has no option \"--force"), "{e}");
    assert!(!e.contains('\u{1b}'), "{e:?}");
    assert_eq!(args(&["foo"]), Err("setup takes no arguments".to_string()));
}

/// ADR-185: `--auto` asks nothing and prints one line, so it takes no
/// option that asks, lists or prints the step list.
#[test]
fn auto_takes_no_other_option() {
    let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert!(args(&["--auto"]).unwrap().auto);
    assert!(!args(&[]).unwrap().auto);
    for bad in [
        &["--auto", "--yes"][..],
        &["--dry-run", "--auto"],
        &["--auto", "--verbose"],
        &["--auto", "--scale", "1"],
    ] {
        let e = args(bad).unwrap_err();
        assert!(e.contains("usage: tiles setup --auto"), "{bad:?}: {e}");
    }
    // `--tools` narrows `--auto` to the coding tools, and goes with it alone.
    let tools = args(&["--tools", "--auto"]).unwrap();
    assert!(tools.auto && tools.tools);
    assert!(!args(&["--auto"]).unwrap().tools);
    for bad in [
        &["--tools"][..],
        &["--tools", "--yes"],
        &["--auto", "--tools", "--dry-run"],
    ] {
        let e = args(bad).unwrap_err();
        assert!(
            e.contains("usage: tiles setup --auto [--tools]"),
            "{bad:?}: {e}"
        );
    }
}

/// ADR-185: the one line of `--auto`, for each kind of outcome.
#[test]
fn auto_line_says_what_was_set_up_in_one_line() {
    use super::{Done, auto_line};
    use crate::shell::Kind;
    let tiles = Path::new("/opt/homebrew/bin/tiles");
    let line = |done: Done| auto_line(&done, tiles);
    let here = Done {
        on_path: true,
        ..Done::default()
    };
    assert_eq!(
        line(Done {
            set: vec![Harness::Pi, Harness::Claude],
            shells: vec![Kind::Zsh, Kind::Bash],
            ..here.clone()
        }),
        "Set up Tiles for Claude Code and Pi, and in zsh and bash; open a new terminal tab to use it."
    );
    assert_eq!(
        line(Done {
            pointed: vec![Harness::Claude],
            ..here.clone()
        }),
        "Pointed Claude Code at /opt/homebrew/bin/tiles."
    );
    assert_eq!(
        line(Done {
            cleaned: vec![Harness::OpenCode],
            shells: vec![Kind::Fish],
            ..here.clone()
        }),
        "Added Tiles to fish; removed an earlier Tiles server from OpenCode; open a new terminal tab to use it."
    );
    assert_eq!(
        line(Done {
            set: vec![Harness::Codex],
            failed: true,
            ..here.clone()
        }),
        "Set up Tiles for Codex; some steps failed; each failed line says what to run."
    );
    assert_eq!(
        line(Done {
            already: vec![Harness::Codex, Harness::Claude],
            already_shells: vec![Kind::Zsh],
            ..here.clone()
        }),
        "Nothing to set up: Tiles is already set up for Claude Code and Codex, and in zsh."
    );
    assert_eq!(
        line(Done {
            already: vec![Harness::Pi],
            ..here.clone()
        }),
        "Nothing to set up: Tiles is already set up for Pi."
    );
    assert_eq!(
        line(Done::default()),
        "No coding tool Tiles supports is on PATH; install Claude Code, Codex, OpenCode or Pi, then run tiles setup again."
    );
    // ADR-192: after tiles shell off, the line says the shell stays off.
    let off = " The shell stays off, as tiles shell off left it; tiles shell on wires it.";
    assert_eq!(
        line(Done {
            set: vec![Harness::Codex],
            shell_off: true,
            ..here.clone()
        }),
        format!("Set up Tiles for Codex.{off}")
    );
    assert_eq!(
        line(Done {
            already: vec![Harness::Pi],
            shell_off: true,
            ..here
        }),
        format!("Nothing to set up: Tiles is already set up for Pi.{off}")
    );
}

#[test]
fn scale_takes_one_to_four_or_auto_and_only_dry_run_beside_it() {
    use super::Scale;
    let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert_eq!(
        args(&["--scale", "1"]).unwrap().scale,
        Some(Scale::Whole(1))
    );
    assert_eq!(
        args(&["--scale", "4"]).unwrap().scale,
        Some(Scale::Whole(4))
    );
    assert_eq!(args(&["--scale", "auto"]).unwrap().scale, Some(Scale::Auto));
    let dry = args(&["--dry-run", "--scale", "2"]).unwrap();
    assert!(dry.dry_run && dry.scale == Some(Scale::Whole(2)));
    for bad in [
        &["--scale"][..],
        &["--scale", "0"],
        &["--scale", "5"],
        &["--scale", "1.5"],
        &["--scale", "\u{1b}[2J"],
        &["--scale", "1", "--yes"],
        &["--verbose", "--scale", "1"],
    ] {
        let e = args(bad).unwrap_err();
        assert!(
            e.contains("tiles setup --scale <1|2|3|4|auto>"),
            "{bad:?}: {e}"
        );
        assert!(!e.contains('\u{1b}'), "{e:?}");
    }
}

#[test]
fn scale_saves_in_the_settings_file_and_auto_forgets_it() {
    use super::{Scale, save_scale};
    let dir = std::env::temp_dir().join(format!("tiles-setup-scale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.display().to_string();
    let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
    let said = save_scale(Scale::Whole(1), true, &env).unwrap();
    assert!(said.starts_with("Would save scale 1 in "), "{said}");
    assert!(!dir.exists(), "a dry run writes nothing");
    let said = save_scale(Scale::Whole(1), false, &env).unwrap();
    assert!(said.starts_with("Scale 1 saved in "), "{said}");
    assert!(
        said.ends_with("tiles setup --scale auto forgets it."),
        "{said}"
    );
    assert_eq!(tiles_mcp::settings::saved_scale(&env), Some(1.0));
    let said = save_scale(Scale::Auto, false, &env).unwrap();
    assert!(said.starts_with("The saved scale is gone from "), "{said}");
    assert_eq!(tiles_mcp::settings::saved_scale(&env), None);
    assert!(save_scale(Scale::Whole(2), false, &|_| None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_harness_on_path_is_planned_and_an_install_that_matches_is_current() {
    let dirs = dirs("plan");
    let claude_has = RefCell::new(None);
    let has = |_: &Path| claude_has.borrow().as_deref().map(Registered::printed);
    let inputs = Inputs {
        which: &|name| (name != "opencode").then(|| on_path(name)),
        dirs: &dirs,
        spec: &spec,
        claude_tiles: &has,
        opencode: &|_| None,
    };
    assert_eq!(plan(Harness::OpenCode, &inputs), Plan::Missing);
    for h in [Harness::Pi, Harness::Claude, Harness::Codex] {
        let Plan::Install(path, steps) = plan(h, &inputs) else {
            panic!("{h:?} should be planned");
        };
        assert_eq!(path, PathBuf::from(format!("/bin/{}", h.name())));
        assert_ne!(steps, []);
    }
    // Carry out what tiles install does, with the harness commands faked
    // by what they write.
    let codex_file = dirs.codex_home.join("config.toml");
    let run = |program: &str, _: &[String]| {
        if program == "codex" {
            crate::addons::write_file(&codex_file, CODEX_ADDED.as_bytes())
        } else {
            *claude_has.borrow_mut() = Some(CLAUDE_ADDED.to_string());
            Ok(())
        }
    };
    for h in [Harness::Pi, Harness::Claude, Harness::Codex] {
        let Plan::Install(_, steps) = plan(h, &inputs) else {
            panic!()
        };
        install::apply(&steps, &run).unwrap();
        assert_eq!(
            plan(h, &inputs),
            Plan::Current(PathBuf::from(format!("/bin/{}", h.name()))),
            "{h:?} is set up after its install"
        );
    }
    // An install for another tiles binary, or an edited add-on, is planned
    // again.
    std::fs::write(&codex_file, CODEX_ADDED.replace("/opt/tiles", "/old/tiles")).unwrap();
    assert!(matches!(plan(Harness::Codex, &inputs), Plan::Install(..)));
    let tool = install::pi_extension(&dirs.home).join("tool.json");
    std::fs::write(&tool, "{}").unwrap();
    assert!(matches!(plan(Harness::Pi, &inputs), Plan::Install(..)));
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn a_codex_install_with_a_warehouse_waits_out_its_query_and_a_second_run_changes_nothing() {
    let dirs = dirs("codex-timeout");
    let warehouse = |h: Harness| {
        let mut reach = tiles_mcp::source::Reach::default();
        reach.offers.push(tiles_mcp::source::Offer {
            name: "warehouse",
            origin: "BigQuery",
            tools: Vec::new(),
            instruction: String::new(),
            chart_line: String::new(),
            tool_timeout: std::time::Duration::from_secs(300),
        });
        install::spec(
            h,
            PathBuf::from("/opt/tiles"),
            reach,
            &Login::Absent,
            Vec::new(),
        )
    };
    let inputs = Inputs {
        which: &|name| (name == "codex").then(|| on_path(name)),
        dirs: &dirs,
        spec: &warehouse,
        claude_tiles: &|_| None,
        opencode: &|_| None,
    };
    let Plan::Install(_, steps) = plan(Harness::Codex, &inputs) else {
        panic!("Codex should be planned");
    };
    let codex_file = dirs.codex_home.join("config.toml");
    assert!(
        steps.contains(&Step::CodexTimeout(codex_file.clone(), 330)),
        "{steps:?}"
    );
    let run =
        |_: &str, _: &[String]| crate::addons::write_file(&codex_file, CODEX_ADDED.as_bytes());
    install::apply(&steps, &run).unwrap();
    let config: toml::Table = std::fs::read_to_string(&codex_file)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        config["mcp_servers"]["tiles"]["tool_timeout_sec"].as_integer(),
        Some(330)
    );
    assert_eq!(
        plan(Harness::Codex, &inputs),
        Plan::Current(on_path("codex")),
        "a second run changes nothing"
    );
    let longer = std::fs::read_to_string(&codex_file)
        .unwrap()
        .replace("tool_timeout_sec = 330", "tool_timeout_sec = 900");
    std::fs::write(&codex_file, &longer).unwrap();
    assert_eq!(
        plan(Harness::Codex, &inputs),
        Plan::Current(on_path("codex")),
        "a longer wait of the user's is enough"
    );
    let short = longer.replace("= 900", "= 60");
    std::fs::write(&codex_file, &short).unwrap();
    assert!(matches!(plan(Harness::Codex, &inputs), Plan::Install(..)));
    let warned = |config: &str| {
        std::fs::write(&codex_file, config).unwrap();
        install::stale_installs(&dirs, &[], Some(330))
    };
    assert_eq!(
        warned(&short),
        [
            "Codex's tiles server has a tool_timeout_sec under 330, so Codex may stop waiting before a query ends; run tiles install codex"
        ]
    );
    assert_eq!(
        warned(&short.replace("tool_timeout_sec = 60\n", "")),
        [
            "Codex's tiles server has no tool_timeout_sec, so Codex may stop waiting before a query ends; run tiles install codex"
        ]
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// The steps that replace Claude Code's `tiles` server with `/opt/tiles`'s.
fn claude_replace() -> Vec<Step> {
    let mut steps = vec![Step::Run(
        "claude".into(),
        ["mcp", "remove", "tiles", "--scope", "user"]
            .map(String::from)
            .to_vec(),
    )];
    steps.extend(install::steps(
        Harness::Claude,
        Path::new("/h"),
        Path::new("/h"),
        Path::new("/h"),
        &spec(Harness::Claude),
    ));
    steps
}

#[test]
fn a_user_scope_claude_server_for_another_tiles_is_replaced_and_any_other_is_left() {
    let dirs = dirs("claude-other");
    let other = |answer: String| {
        let has = move |_: &Path| Some(Registered::printed(&answer));
        let inputs = Inputs {
            which: &|name| Some(on_path(name)),
            dirs: &dirs,
            spec: &spec,
            claude_tiles: &has,
            opencode: &|_| None,
        };
        plan(Harness::Claude, &inputs)
    };
    let claude = on_path("claude");
    let elsewhere = CLAUDE_ADDED.replace("/opt/tiles", "/Users/me/.local/bin/tiles");
    assert_eq!(
        other(elsewhere.clone()),
        Plan::Replace(
            claude.clone(),
            "set up with another tiles, /Users/me/.local/bin/tiles".into(),
            claude_replace()
        )
    );
    assert!(
        matches!(
            other(elsewhere.replace("TILES_DRAW=text", "TILES_DRAW=image")),
            Plan::Replace(..)
        ),
        "the draw variable is the one tiles install writes back"
    );
    let fix = "run claude mcp remove tiles --scope user, then tiles setup";
    assert_eq!(
        other(elsewhere.replace("    TILES_DRAW=text\n", "    TILES_DRAW=text\n    MINE=1\n")),
        Plan::Other(
            claude.clone(),
            format!(
                "set up with another tiles, /Users/me/.local/bin/tiles, with variables of yours; {fix}"
            )
        ),
        "a variable of the user's is never removed"
    );
    for (scope, label) in [
        ("project", "Project config (shared via .mcp.json)"),
        ("local", "Local config (private to you in this project)"),
    ] {
        assert_eq!(
            other(elsewhere.replace("User config (available in all your projects)", label)),
            Plan::Other(
                claude.clone(),
                format!(
                    "set up with another tiles, /Users/me/.local/bin/tiles, in Claude Code's {scope} config; Tiles leaves it: run claude mcp remove tiles --scope {scope}, then tiles setup"
                )
            ),
            "{scope}"
        );
    }
    assert_eq!(
        other(elsewhere.replace(
            "  Scope: User config (available in all your projects)\n",
            ""
        )),
        Plan::Other(
            claude.clone(),
            format!("set up with another tiles, /Users/me/.local/bin/tiles; {fix}")
        ),
        "a server whose scope is not said is left"
    );
    let without_env = CLAUDE_ADDED.replace("  Environment:\n    TILES_DRAW=text\n", "");
    let with_env = CLAUDE_ADDED.replace("TILES_DRAW=text", "TILES_DRAW=image");
    for answer in [
        without_env,
        with_env,
        CLAUDE_ADDED.replace("Args: mcp", "Args: "),
    ] {
        assert_eq!(
            other(answer),
            Plan::Other(
                claude.clone(),
                format!("set up with this tiles, but not with mcp and TILES_DRAW=text; {fix}")
            )
        );
    }
    let mine = CLAUDE_ADDED.replace("    TILES_DRAW=text\n", "    TILES_DRAW=text\n    MINE=1\n");
    assert_eq!(
        other(mine),
        Plan::Current(claude),
        "a variable of the user's is kept"
    );
    assert!(matches!(
        other("tiles:\n  Scope: User config (available in all your projects)\n  Type: http\n  URL: https://x\n".into()),
        Plan::Other(..)
    ));
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn a_replacement_is_named_before_the_one_question_with_its_steps_under_verbose() {
    let replace = Plan::Replace(
        on_path("claude"),
        "set up with another tiles, /old/tiles".into(),
        claude_replace(),
    );
    let r = report(
        vec![(Harness::Claude, replace.clone())],
        warp(),
        &Copies::default(),
        &[],
    );
    assert_eq!(r.installs, [(Harness::Claude, claude_replace())]);
    assert!(!r.left);
    let (text, installed, ok) = drive(Args::default(), &r, None);
    assert!(installed.is_empty() && ok, "no answer replaces nothing");
    assert!(
        text.contains(
            "  Claude Code    (set up with another tiles, /old/tiles; Tiles will replace it)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("Set up Tiles for Claude Code? [y/N] "),
        "{text}"
    );
    assert!(
        text.contains(
            "  Claude Code    (no answer; set up with another tiles, /old/tiles: run claude mcp remove tiles --scope user, then tiles setup)\n"
        ),
        "{text}"
    );
    assert!(text.contains("Nothing changed."), "{text}");
    assert!(!text.contains("claude mcp add"), "{text}");
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &r, None);
    assert!(
        text.contains(
            "      /bin/claude\n      run claude mcp remove tiles --scope user\n      run claude mcp add --scope user tiles -e TILES_DRAW=text -- /opt/tiles mcp\n"
        ),
        "{text}"
    );
    let (text, installed, _) = drive(answered(true, false), &r, None);
    assert_eq!(installed, [Harness::Claude]);
    assert!(
        text.contains(
            "  Claude Code    (configured; it was set up with another tiles, /old/tiles)\n"
        ),
        "{text}"
    );
    assert_eq!(
        hints(&[(Harness::Claude, replace)]),
        [
            "  setup: Claude Code is set up with another tiles, /old/tiles; run tiles setup to replace it"
        ]
    );
}

/// A Claude Code faked by what its `mcp` commands do to its `tiles`
/// server, which starts as `has`; `remove` fails when `fails`.
struct FakeClaude {
    has: RefCell<Option<String>>,
    fails: bool,
    ran: RefCell<Vec<String>>,
}

impl FakeClaude {
    fn new(has: &str, fails: bool) -> Self {
        Self {
            has: RefCell::new(Some(has.to_string())),
            fails,
            ran: RefCell::new(Vec::new()),
        }
    }

    fn run(&self, program: &str, args: &[String]) -> Result<(), String> {
        self.ran
            .borrow_mut()
            .push(format!("{program} {}", args.join(" ")));
        match args.get(1).map(String::as_str) {
            Some("remove") if self.fails => Err("claude exited with exit status: 1".into()),
            Some("remove") => {
                *self.has.borrow_mut() = None;
                Ok(())
            }
            Some("add") if self.has.borrow().is_some() => {
                Err("claude exited with exit status: 1".into())
            }
            Some("add") => {
                *self.has.borrow_mut() = Some(CLAUDE_ADDED.to_string());
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[test]
fn a_stale_claude_server_is_replaced_and_a_current_one_is_untouched() {
    let dirs = dirs("claude-replace");
    let stale = CLAUDE_ADDED.replace("/opt/tiles", "/old/tiles");
    let fake = FakeClaude::new(&stale, false);
    let has = |_: &Path| fake.has.borrow().as_deref().map(Registered::printed);
    let inputs = Inputs {
        which: &|name| Some(on_path(name)),
        dirs: &dirs,
        spec: &spec,
        claude_tiles: &has,
        opencode: &|_| None,
    };
    let Plan::Replace(_, _, steps) = plan(Harness::Claude, &inputs) else {
        panic!("a stale server is replaced");
    };
    apply(&steps, &|p, a| fake.run(p, a)).unwrap();
    assert_eq!(
        *fake.ran.borrow(),
        [
            "claude mcp remove tiles --scope user",
            "claude mcp add --scope user tiles -e TILES_DRAW=text -- /opt/tiles mcp",
        ]
    );
    assert_eq!(fake.has.borrow().as_deref(), Some(CLAUDE_ADDED));
    assert_eq!(
        plan(Harness::Claude, &inputs),
        Plan::Current(on_path("claude")),
        "a current server is left as it is"
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn a_failed_remove_adds_nothing_and_says_what_to_run() {
    let stale = CLAUDE_ADDED.replace("/opt/tiles", "/old/tiles");
    let fake = FakeClaude::new(&stale, true);
    let e = apply(&claude_replace(), &|p, a| fake.run(p, a)).unwrap_err();
    assert_eq!(
        e,
        "claude exited with exit status: 1; Claude Code keeps its old tiles server: run claude mcp remove tiles --scope user, then tiles setup"
    );
    assert_eq!(
        *fake.ran.borrow(),
        ["claude mcp remove tiles --scope user"],
        "no second server is added"
    );
    assert_eq!(fake.has.borrow().as_deref(), Some(stale.as_str()));
}

#[test]
fn a_harness_left_for_the_user_is_never_called_set_up() {
    let other = Plan::Other(
        PathBuf::from("/bin/claude"),
        "set up with another tiles, /old/tiles".into(),
    );
    let refused = Plan::Refused(
        PathBuf::from("/bin/opencode"),
        "holds settings of yours".into(),
    );
    for left in [other, refused] {
        let plans = vec![
            (Harness::Pi, Plan::Current(PathBuf::from("/bin/pi"))),
            (Harness::Claude, left),
        ];
        let (text, installed, ok) = drive(
            Args::default(),
            &report(plans, warp(), &Copies::default(), &[]),
            None,
        );
        assert!(installed.is_empty() && ok);
        assert!(text.contains("(left as it is: "), "{text}");
        assert!(
            text.contains("Nothing for Tiles to change; see the lines above.\n"),
            "{text}"
        );
        assert!(!text.contains("[y/N]"), "{text}");
    }
}

#[test]
fn claude_codes_own_config_is_read_for_its_tiles_server_alone() {
    let configured = |text: &str| Registered::configured(text);
    let server = r#"{"oauthAccount":{"x":1},"mcpServers":{"other":{"command":"x","env":{"KEY":"secret"}},"tiles":{"type":"stdio","command":"/old/tiles","args":["mcp"],"env":{"TILES_DRAW":"text"}}}}"#;
    assert_eq!(
        configured(server),
        Ok(Some(Registered {
            scope: Some("user".into()),
            command: Some("/old/tiles".into()),
            args: vec!["mcp".into()],
            env: vec!["TILES_DRAW=text".into()],
        }))
    );
    assert_eq!(configured(r#"{"numStartups":3}"#), Ok(None));
    assert_eq!(configured(r#"{"mcpServers":{"other":{}}}"#), Ok(None));
    assert_eq!(
        configured(r#"{"mcpServers":{"tiles":{"type":"http","url":"https://x"}}}"#),
        Ok(Some(Registered {
            scope: Some("user".into()),
            ..Registered::default()
        }))
    );
    for odd in [
        "",
        "not json",
        "[]",
        r#"{"mcpServers":3}"#,
        r#"{"mcpServers":{"tiles":"x"}}"#,
        r#"{"mcpServers":{"tiles":{"command":3}}}"#,
        r#"{"mcpServers":{"tiles":{"command":"/t","args":"mcp"}}}"#,
        r#"{"mcpServers":{"tiles":{"command":"/t","env":{"TILES_DRAW":1}}}}"#,
    ] {
        assert_eq!(configured(odd), Err(()), "{odd}");
    }
}

/// A `.claude.json` holding a user-scope `tiles` server, the shape
/// `claude mcp add --scope user tiles` writes.
const CLAUDE_JSON_WITH_TILES: &str =
    r#"{"mcpServers":{"tiles":{"type":"stdio","command":"/t/tiles","args":["mcp"],"env":{}}}}"#;

#[test]
fn claude_codes_config_is_read_from_claude_config_dir_when_it_is_set() {
    let dirs = dirs("claude-config-dir");
    let moved = dirs.home.parent().unwrap().join("claude-config");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::create_dir_all(&dirs.home).unwrap();
    std::fs::write(moved.join(".claude.json"), CLAUDE_JSON_WITH_TILES).unwrap();
    let found = claude_configured_in(&dirs.home, Some(moved.display().to_string()));
    assert!(matches!(found, Ok(Some(_))), "{found:?}");
    // With the variable set, a `.claude.json` in HOME is not Claude Code's.
    std::fs::remove_file(moved.join(".claude.json")).unwrap();
    std::fs::write(dirs.home.join(".claude.json"), CLAUDE_JSON_WITH_TILES).unwrap();
    assert_eq!(
        claude_configured_in(&dirs.home, Some(moved.display().to_string())),
        Err(())
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn claude_codes_config_is_read_from_home_when_claude_config_dir_is_unset_or_empty() {
    let dirs = dirs("claude-home");
    std::fs::create_dir_all(&dirs.home).unwrap();
    std::fs::write(dirs.home.join(".claude.json"), CLAUDE_JSON_WITH_TILES).unwrap();
    for unset in [None, Some(String::new())] {
        let found = claude_configured_in(&dirs.home, unset.clone());
        assert!(matches!(found, Ok(Some(_))), "{unset:?}: {found:?}");
    }
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn a_config_of_the_users_is_refused_never_planned() {
    let dirs = dirs("refused");
    let mine = dirs.config_home.join("opencode/config.json");
    crate::addons::write_file(&mine, br#"{"theme":"mine"}"#).unwrap();
    let inputs = Inputs {
        which: &|name| Some(on_path(name)),
        dirs: &dirs,
        spec: &spec,
        claude_tiles: &|_| None,
        opencode: &|_| None,
    };
    let Plan::Refused(_, why) = plan(Harness::OpenCode, &inputs) else {
        panic!("planned over the user's config.json");
    };
    assert!(why.contains("holds settings of yours"), "{why}");
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// ADR-127: an `OpenCode` launcher gets no `config.json`, whose tiles server
/// `tiles check` cannot prove a `tiles run` session replaces; one an earlier
/// install wrote is named with its `mv` and left, and sst/opencode's CLI, or
/// one whose `--help` does not answer, is installed as before.
#[test]
fn an_opencode_launcher_gets_no_config_file_and_an_old_one_is_named() {
    use crate::opencode::Cli;
    let dirs = dirs("launcher");
    let file = dirs.config_home.join("opencode/config.json");
    let inputs = |cli: Option<Cli>| {
        plan(
            Harness::OpenCode,
            &Inputs {
                which: &|name| Some(on_path(name)),
                dirs: &dirs,
                spec: &spec,
                claude_tiles: &|_| None,
                opencode: &|path| {
                    assert_eq!(path, on_path("opencode"));
                    cli
                },
            },
        )
    };
    assert_eq!(
        inputs(Some(Cli::Launcher)),
        Plan::ByRun(on_path("opencode"), super::LAUNCHER.into())
    );
    for other in [Some(Cli::Public), None] {
        let Plan::Install(_, steps) = inputs(other) else {
            panic!("{other:?} should be installed");
        };
        assert!(
            steps
                .iter()
                .any(|s| matches!(s, Step::Write(p, _) if *p == file)),
            "{steps:?}"
        );
    }

    // A config.json of the user's with no tiles server is no concern of a
    // launcher's.
    crate::addons::write_file(&file, br#"{"theme":"mine"}"#).unwrap();
    assert!(matches!(inputs(Some(Cli::Launcher)), Plan::ByRun(..)));

    // What an earlier install wrote is planned to be moved aside; one with
    // other user settings is planned to have only mcp.tiles removed.
    std::fs::remove_file(&file).unwrap();
    let Plan::Install(_, steps) = inputs(Some(Cli::Public)) else {
        panic!("sst/opencode should be installed");
    };
    install::apply(&steps, &|_, _| Ok(())).unwrap();
    let Plan::Clean(path, _, clean_steps) = inputs(Some(Cli::Launcher)) else {
        panic!("an old Tiles-only install should be planned for cleanup");
    };
    assert_eq!(path, on_path("opencode"));
    assert_eq!(
        clean_steps,
        vec![Step::CleanOpencode {
            path: file.clone(),
            move_aside: true,
        }]
    );

    crate::addons::write_file(
        &file,
        br#"{"theme":"mine","mcp":{"tiles":{"type":"local","command":["/opt/tiles","mcp"],"enabled":true}}}"#,
    )
    .unwrap();
    let Plan::Clean(path, _, clean_steps) = inputs(Some(Cli::Launcher)) else {
        panic!("a Tiles server alongside user settings should be planned for surgical cleanup");
    };
    assert_eq!(path, on_path("opencode"));
    assert_eq!(
        clean_steps,
        vec![Step::CleanOpencode {
            path: file.clone(),
            move_aside: false,
        }]
    );

    // An unparseable file naming tiles, or a tiles entry not provably Tiles'
    // own, is left alone with the command that moves it aside.
    for text in [
        &b"{\"mcp\": {\"tiles\": {}"[..],
        &b"{\"mcp\":{\"tiles\":{\"type\":\"local\",\"command\":[\"/usr/bin/custom\",\"mcp\"]}}}"[..],
    ] {
        crate::addons::write_file(&file, text).unwrap();
        let Plan::Other(path, why) = inputs(Some(Cli::Launcher)) else {
            panic!("unparseable or non-Tiles server should be left alone: {text:?}");
        };
        assert_eq!(path, on_path("opencode"));
        assert_eq!(
            why,
            format!(
                "a launcher with a background service, and {f} holds a tiles server from an earlier install, which tiles setup no longer writes for a launcher; run: mv -n {f} {f}.aside",
                f = file.display()
            )
        );
    }
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn a_launcher_cleanup_asks_once_and_counts_as_set_up() {
    let file = PathBuf::from("/home/u/.config/opencode/config.json");
    let copies = Copies {
        this: PathBuf::from("/opt/homebrew/bin/tiles"),
        current: "0.3.1".into(),
        on_path: true,
        ..Copies::default()
    };
    let cases = [
        (
            true,
            "Tiles will move it aside",
            "Tiles would move it aside",
            install::CleanedOpencode::MovedAside(file.with_extension("json.aside-2")),
            format!(
                "moved {} aside, to {}, as it held only an old tiles server; {}",
                file.display(),
                file.with_extension("json.aside-2").display(),
                super::LAUNCHER
            ),
        ),
        (
            false,
            "Tiles will remove it, keeping a copy beside it",
            "Tiles would remove it, keeping a copy beside it",
            install::CleanedOpencode::RemovedWithBackup(file.with_extension("json.bak")),
            format!(
                "removed the old tiles server from {}, a copy is at {}; {}",
                file.display(),
                file.with_extension("json.bak").display(),
                super::LAUNCHER
            ),
        ),
    ];
    for (move_aside, will_phrase, would_phrase, outcome, done_phrase) in cases {
        let step = Step::CleanOpencode {
            path: file.clone(),
            move_aside,
        };
        let plans = vec![(
            Harness::OpenCode,
            Plan::Clean(
                PathBuf::from("/bin/opencode"),
                format!(
                    "{} holds a tiles server from an earlier install",
                    file.display()
                ),
                vec![step],
            ),
        )];
        let r = report(plans.clone(), warp(), &copies, &[]);
        assert_eq!(
            hints(&plans),
            vec![format!(
                "  setup: OpenCode: {} holds a tiles server from an earlier install; run tiles setup to remove it",
                file.display()
            )]
        );

        // Dry run changes nothing and names which action would happen.
        let (dry, installed, ok) = drive(answered(false, true), &r, None);
        assert!(installed.is_empty() && ok, "{dry}");
        assert!(dry.contains(would_phrase), "{dry}");
        assert!(dry.contains("Dry run: nothing changed."), "{dry}");

        // Declined asks with the planned action and changes nothing.
        let (declined, installed, ok) = drive(Args::default(), &r, Some("n"));
        assert!(installed.is_empty() && ok, "{declined}");
        assert!(declined.contains(will_phrase), "{declined}");
        assert!(
            declined.contains("Set up Tiles for OpenCode? [y/N] "),
            "{declined}"
        );
        assert!(declined.contains("you answered no;"), "{declined}");
        assert!(declined.contains("Nothing changed."), "{declined}");

        // Accepted applies the cleanup step, names the backup/aside path, and
        // closes with Tiles installed.
        let (done, applied, ok) =
            drive_with_cleaned(Args::default(), &r, Some("y\n"), Some(&outcome));
        assert!(ok && applied == vec![Harness::OpenCode], "{done}");
        assert!(
            done.contains(will_phrase) && done.contains(&done_phrase),
            "{done}"
        );
        assert!(done.ends_with("Tiles is installed.\n"), "{done}");
    }
}

fn drive_with_cleaned(
    args: Args,
    report: &Report,
    reply: Option<&str>,
    cleaned: Option<&install::CleanedOpencode>,
) -> (String, Vec<Harness>, bool) {
    let mut out = Vec::new();
    let mut answer = || reply.map(str::to_string);
    let applied = RefCell::new(Vec::new());
    let apply = |h: Harness, _: &[Step]| {
        applied.borrow_mut().push(h);
        (None, Ok(cleaned.cloned()))
    };
    let ok = run(
        args,
        report,
        false,
        Style::default(),
        &mut out,
        &mut answer,
        &apply,
    )
    .unwrap();
    (String::from_utf8(out).unwrap(), applied.into_inner(), ok)
}

/// ADR-127: a launcher's row says why there is nothing to install, asks
/// nothing, counts as set up in the closing line, and gives `tiles doctor`
/// no hint.
#[test]
fn a_launcher_reads_nothing_to_install_and_is_set_up() {
    let plans = vec![
        (Harness::Pi, Plan::Missing),
        (
            Harness::OpenCode,
            Plan::ByRun(PathBuf::from("/bin/opencode"), super::LAUNCHER.into()),
        ),
    ];
    let copies = Copies {
        this: PathBuf::from("/opt/homebrew/bin/tiles"),
        current: "0.2.0".into(),
        on_path: true,
        ..Copies::default()
    };
    let r = report(plans.clone(), warp(), &copies, &[]);
    for args in [
        Args::default(),
        answered(true, false),
        answered(false, true),
    ] {
        let (text, installed, ok) = drive(args, &r, None);
        assert!(installed.is_empty() && ok, "{args:?}");
        assert!(!text.contains("[y/N]"), "{text}");
        assert!(
            text.contains(
                "  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)\n"
            ),
            "{text}"
        );
        if !args.dry_run {
            assert!(
                text.contains("  Tiles on PATH  (already set up)\n"),
                "{text}"
            );
            assert!(text.ends_with("Tiles is installed.\n"), "{text}");
        }
    }
    assert_eq!(hints(&plans), Vec::<String>::new());
}

/// A store that records each account read, and holds `url` and maybe a
/// key under `api-key@acme.omniapp.co`.
struct Store {
    url: Option<&'static str>,
    key: bool,
    read: RefCell<Vec<String>>,
}

impl SecretStore for Store {
    fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
        self.read.borrow_mut().push(account.to_string());
        Ok(match account {
            "url" => self.url.map(str::to_string),
            "api-key@acme.omniapp.co" if self.key => Some("omni_planted_key_7Yq2".into()),
            _ => None,
        })
    }

    fn has(&self, account: &str) -> Result<bool, ConfigError> {
        Ok(account == "api-key@acme.omniapp.co" && self.key)
    }

    fn any_key(&self) -> Result<bool, ConfigError> {
        Ok(self.key)
    }
}

fn store(url: Option<&'static str>, key: bool) -> Store {
    Store {
        url,
        key,
        read: RefCell::new(Vec::new()),
    }
}

/// ADR-072: with the Omni CLI's login, a Codex set up before it is out of
/// date until its config names the two variables, asks, and marks the server.
#[test]
fn codex_is_out_of_date_until_it_forwards_the_omni_cli_login() {
    let dirs = dirs("codex-forward");
    let cli = |h| {
        install::spec(
            h,
            PathBuf::from("/opt/tiles"),
            tiles_mcp::source::Reach::default(),
            &found_in("cli.omniapp.co", Source::OmniCli),
            Vec::new(),
        )
    };
    let inputs = Inputs {
        which: &|n| Some(on_path(n)),
        dirs: &dirs,
        spec: &cli,
        claude_tiles: &|_| None,
        opencode: &|_| None,
    };
    let Plan::Install(_, steps) = plan(Harness::Codex, &inputs) else {
        panic!("not set up yet");
    };
    let config = |marker: &str| {
        format!(
            "[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n\n[mcp_servers.tiles.env]\nTILES_DRAW = \"text\"\n{marker}"
        )
    };
    let write = |marker: &str| {
        std::fs::create_dir_all(&dirs.codex_home).unwrap();
        std::fs::write(dirs.codex_file(), config(marker)).unwrap();
    };
    apply(&steps, &|_, _| {
        write("TILES_RUN_OMNI = \"1\"\n");
        Ok(())
    })
    .unwrap();
    assert!(matches!(plan(Harness::Codex, &inputs), Plan::Current(_)));
    let done = std::fs::read_to_string(dirs.codex_file()).unwrap();
    for line in [
        "TILES_RUN_OMNI = \"1\"\n",
        "default_tools_approval_mode = \"prompt\"\n",
        "env_vars = [\"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]\n",
    ] {
        assert!(done.contains(line), "{done}");
        std::fs::write(dirs.codex_file(), done.replace(line, "")).unwrap();
        assert!(
            matches!(plan(Harness::Codex, &inputs), Plan::Install(..)),
            "without {line}"
        );
    }
    // A shell without the login leaves the forwarded names, and the user's
    // own beside them, as they are.
    std::fs::write(
        dirs.codex_file(),
        done.replace("env_vars = [", "env_vars = [\"HTTPS_PROXY\", "),
    )
    .unwrap();
    assert!(matches!(plan(Harness::Codex, &inputs), Plan::Current(_)));
    let without = Inputs {
        spec: &spec,
        ..inputs
    };
    assert!(matches!(plan(Harness::Codex, &without), Plan::Current(_)));
    let _ = std::fs::remove_dir_all(dirs.codex_home.parent().unwrap());
}

/// ADR-072: a Keychain login with a model limit exported leaves a Codex
/// install that already asks as it is.
#[test]
fn a_keychain_login_with_a_model_limit_plans_no_codex_reinstall() {
    let dirs = dirs("codex-keychain-limit");
    let limit = |k: &str| {
        (k == "TILES_OMNI_MODEL_ID").then(|| "00000000-0000-0000-0000-000000000000".to_string())
    };
    let (_, login) = omni(
        &limit,
        &|k| k == "TILES_OMNI_MODEL_ID",
        &store(Some("https://acme.omniapp.co"), true),
    );
    assert_eq!(login, found_in("acme.omniapp.co", Source::Keychain));
    let keychain = |h| {
        install::spec(
            h,
            PathBuf::from("/opt/tiles"),
            tiles_mcp::source::Reach::default(),
            &login,
            Vec::new(),
        )
    };
    let inputs = Inputs {
        which: &|n| Some(on_path(n)),
        dirs: &dirs,
        spec: &keychain,
        claude_tiles: &|_| None,
        opencode: &|_| None,
    };
    let Plan::Install(_, steps) = plan(Harness::Codex, &inputs) else {
        panic!("not set up yet");
    };
    apply(&steps, &|_, _| {
        std::fs::create_dir_all(&dirs.codex_home).unwrap();
        std::fs::write(dirs.codex_file(), CODEX_ADDED).unwrap();
        Ok(())
    })
    .unwrap();
    assert!(matches!(plan(Harness::Codex, &inputs), Plan::Current(_)));
    let _ = std::fs::remove_dir_all(dirs.codex_home.parent().unwrap());
}

#[test]
fn omni_is_found_from_its_url_and_the_key_is_never_read() {
    let none = |_: &str| None;
    let absent = |_: &str| false;
    let keychain = store(Some("https://acme.omniapp.co"), true);
    assert_eq!(
        omni(&none, &absent, &keychain),
        (
            Found {
                line: "omni: set up for acme.omniapp.co, key in the Keychain".into(),
                next: Vec::new(),
            },
            found_in("acme.omniapp.co", Source::Keychain)
        )
    );
    assert_eq!(*keychain.read.borrow(), ["url"], "only the URL is read");
    let no_key = store(Some("https://acme.omniapp.co/api"), false);
    assert_eq!(
        omni(&none, &absent, &no_key),
        (
            Found {
                line: "omni: the Keychain names acme.omniapp.co but holds no API key for it".into(),
                next: vec!["tiles omni set-key https://acme.omniapp.co".into()],
            },
            Login::Unreadable(
                Source::Keychain,
                ConfigError::NoKeyFor("acme.omniapp.co".into())
            )
        )
    );
    assert_eq!(
        omni(&none, &absent, &store(None, false)).0.line,
        "omni: not connected; optional, see tiles omni --help"
    );

    let url = |k: &str| (k == "TILES_OMNI_URL").then(|| "https://acme.omniapp.co".to_string());
    let key_set = |k: &str| k == "TILES_OMNI_API_KEY";
    let untouched = store(None, false);
    assert_eq!(
        omni(&url, &key_set, &untouched),
        (
            Found {
                line: "omni: set up for acme.omniapp.co, in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)".into(),
                next: Vec::new(),
            },
            found_in("acme.omniapp.co", Source::Environment)
        )
    );
    assert!(untouched.read.borrow().is_empty());
    let (found, login) = omni(&url, &absent, &untouched);
    assert_eq!(
        login,
        Login::Unreadable(
            Source::Environment,
            ConfigError::MixedSources("TILES_OMNI_URL")
        )
    );
    assert_eq!(
        found.line,
        "omni: TILES_OMNI_URL names acme.omniapp.co but TILES_OMNI_API_KEY is not set"
    );
    assert!(
        found.next[0].ends_with("tiles omni set-key https://acme.omniapp.co"),
        "{found:?}"
    );
    assert_eq!(
        omni(&none, &key_set, &untouched).0.line,
        "omni: TILES_OMNI_API_KEY is set without TILES_OMNI_URL"
    );
}

#[test]
fn the_omni_cli_variables_are_found_last_and_no_key_is_read() {
    let none = |_: &str| None;
    let absent = |_: &str| false;
    // Omni CLI variables are reported when neither TILES_OMNI_* nor the Keychain
    // is set, and of the installed harnesses only Codex reaches Omni through them.
    let cli_url = |k: &str| (k == "OMNI_BASE_URL").then(|| "https://cli.omniapp.co".to_string());
    let cli_token = |k: &str| k == "OMNI_API_TOKEN";
    assert_eq!(
        omni(&cli_url, &cli_token, &store(None, false)),
        (
            Found {
                line: "omni: set up for cli.omniapp.co, in the Omni CLI environment (OMNI_BASE_URL and OMNI_API_TOKEN, together), for sessions tiles run starts and Codex with Tiles installed only".into(),
                next: Vec::new(),
            },
            found_in("cli.omniapp.co", Source::OmniCli)
        )
    );
    // Keychain wins over Omni CLI variables without reading the Keychain key.
    let kc_over_cli = store(Some("https://acme.omniapp.co"), true);
    assert_eq!(
        omni(&cli_url, &cli_token, &kc_over_cli),
        (
            Found {
                line: "omni: set up for acme.omniapp.co, key in the Keychain".into(),
                next: Vec::new(),
            },
            found_in("acme.omniapp.co", Source::Keychain)
        )
    );
    assert_eq!(*kc_over_cli.read.borrow(), ["url"]);
    // Half-set Omni CLI variables are reported with what finishes them.
    let (found, login) = omni(&cli_url, &absent, &store(None, false));
    assert_eq!(
        login,
        Login::Unreadable(Source::OmniCli, ConfigError::MixedSources("OMNI_BASE_URL"))
    );
    assert_eq!(
        found.line,
        "omni: OMNI_BASE_URL names cli.omniapp.co but OMNI_API_TOKEN is not set"
    );
    assert_eq!(
        found.next,
        vec![
            "set OMNI_API_TOKEN beside OMNI_BASE_URL, or run tiles omni set-key https://cli.omniapp.co"
        ]
    );
    assert_eq!(
        omni(&none, &cli_token, &store(None, false)).0.line,
        "omni: OMNI_API_TOKEN is set without OMNI_BASE_URL"
    );
}

fn plans() -> Vec<(Harness, Plan)> {
    vec![
        (Harness::Pi, Plan::Current(PathBuf::from("/bin/pi"))),
        (Harness::OpenCode, Plan::Missing),
        (
            Harness::Claude,
            Plan::Install(
                PathBuf::from("/bin/claude"),
                vec![Step::Run("claude".into(), vec!["mcp".into(), "add".into()])],
            ),
        ),
        (
            Harness::Codex,
            Plan::Install(
                PathBuf::from("/bin/codex"),
                vec![Step::Write(PathBuf::from("/c/SKILL.md"), b"x".to_vec())],
            ),
        ),
    ]
}

fn data() -> Vec<Found> {
    vec![Found {
        line: "warehouse: not set up; found a gcloud login at /h/adc.json".into(),
        next: vec!["tiles warehouse setup --billing-project <id> --project <id>".into()],
    }]
}

/// Runs the report with `args`, answering `reply`, and returns what it
/// printed, the harnesses it installed and whether it succeeded.
fn drive(args: Args, report: &Report, reply: Option<&str>) -> (String, Vec<Harness>, bool) {
    let asked = RefCell::new(false);
    let mut answer = || {
        *asked.borrow_mut() = true;
        reply.map(str::to_string)
    };
    let installed = RefCell::new(Vec::new());
    let apply = |h: Harness, _: &[Step]| {
        installed.borrow_mut().push(h);
        if h == Harness::Codex {
            (None, Err("codex exited with exit status: 1".to_string()))
        } else {
            (None, Ok(None))
        }
    };
    let mut out = Vec::new();
    let ok = run(
        args,
        report,
        false,
        Style::default(),
        &mut out,
        &mut answer,
        &apply,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    if args.yes || args.dry_run {
        assert!(!*asked.borrow(), "asked despite {args:?}");
    }
    (text, installed.into_inner(), ok)
}

#[test]
fn it_lists_every_step_asks_once_and_no_answer_or_no_changes_nothing() {
    let report = report(plans(), warp(), &Copies::default(), &data());
    for reply in [None, Some("\n"), Some("n\n"), Some("no\n"), Some("yep\n")] {
        let (text, installed, ok) = drive(Args::default(), &report, reply);
        assert!(installed.is_empty(), "{reply:?} installed {installed:?}");
        assert!(ok);
        assert!(text.contains("Nothing changed."), "{text}");
        assert!(
            text.contains("Set up Tiles for Claude Code and Codex? [y/N] "),
            "{text}"
        );
    }
    let (text, installed, ok) = drive(Args::default(), &report, None);
    let width = "Tiles on PATH".len();
    assert_eq!(
        text,
        format!(
            "{}  {:<width$}  (will configure)
  {:<width$}  (will configure)
tiles setup --dry-run --verbose lists each change.
Set up Tiles for Claude Code and Codex? [y/N]\u{20}

  Tiles on PATH  (not on PATH: add  to PATH, then open a new terminal tab)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
  OpenCode       (skipped: not on PATH)
  Claude Code    (skipped: no answer)
  Codex          (skipped: no answer)
  Warehouse      (not set up; found a gcloud login at /h/adc.json; to finish: tiles warehouse setup --billing-project <id> --project <id>; then tiles setup again)
Nothing changed. See the Tiles on PATH line, then run tiles setup again to set Tiles up, or tiles install <tool> for one coding tool.
",
            header(),
            "Claude Code",
            "Codex",
        )
    );
    assert!(installed.is_empty() && ok);
}

#[test]
fn each_row_says_why_a_reply_other_than_yes_changed_nothing() {
    let tools = report(plans(), warp(), &Copies::default(), &data());
    let (root, _places, shell) = zsh_machine("shell-reply");
    for (reply, why) in [
        (None, "skipped: no answer"),
        (Some("maybe\n"), "skipped: you did not answer yes"),
        (Some("\n"), "skipped: you answered no"),
        (Some("n\n"), "skipped: you answered no"),
        (Some("No\n"), "skipped: you answered no"),
    ] {
        let (text, installed, ok) = drive(Args::default(), &tools, reply);
        assert!(installed.is_empty() && ok, "{reply:?}: {text}");
        for label in ["Claude Code", "Codex"] {
            assert!(
                text.contains(&format!("  {label:<13}  ({why})\n")),
                "{reply:?}: {text}"
            );
        }
        let (text, _, ok) = drive(Args::default(), &shell, reply);
        assert!(ok, "{reply:?}: {text}");
        assert!(
            text.contains(&format!("  Shell          ({why})\n")),
            "{reply:?}: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_finished_machine_reads_already_set_up_with_paths_only_under_verbose() {
    let current = vec![
        (Harness::Pi, Plan::Current(PathBuf::from("/bin/pi"))),
        (Harness::OpenCode, Plan::Missing),
        (Harness::Claude, Plan::Current(PathBuf::from("/bin/claude"))),
    ];
    let copies = Copies {
        this: PathBuf::from("/opt/homebrew/bin/tiles"),
        current: "0.2.0".into(),
        on_path: true,
        ..Copies::default()
    };
    let r = report(current, warp(), &copies, &[]);
    let (text, installed, ok) = drive(Args::default(), &r, None);
    assert!(installed.is_empty() && ok);
    assert_eq!(
        text,
        format!(
            "{}  Tiles on PATH  (already set up)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
  OpenCode       (skipped: not on PATH)
  Claude Code    (already set up)
Tiles is installed.
",
            header()
        )
    );
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &r, None);
    assert!(
        text.contains(
            "  Tiles on PATH  (already set up)\n      /opt/homebrew/bin/tiles, version 0.2.0\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("  Pi             (already set up)\n      /bin/pi\n"),
        "{text}"
    );
}

#[test]
fn a_terminal_gets_marks_and_the_same_words_as_a_pipe() {
    let r = report(plans(), warp(), &Copies::default(), &data());
    let printed = |style: Style| {
        let mut out = Vec::new();
        let apply = |h: Harness, _: &[Step]| {
            if h == Harness::Codex {
                (None, Err("codex exited with exit status: 1".to_string()))
            } else {
                (None, Ok(None))
            }
        };
        let args = answered(true, false);
        run(args, &r, false, style, &mut out, &mut || None, &apply).unwrap();
        String::from_utf8(out).unwrap()
    };
    let marked = printed(Style::new(true, false));
    assert!(
        marked.contains("  \u{1b}[32m\u{2713}\u{1b}[0m Claude Code    (configured)\n"),
        "{marked}"
    );
    assert!(
        marked.contains("  \u{1b}[2m\u{2013}\u{1b}[0m OpenCode       (skipped: not on PATH)\n"),
        "{marked}"
    );
    assert!(
        marked.contains("  \u{1b}[31m\u{2717}\u{1b}[0m Codex          (failed: "),
        "{marked}"
    );
    for words in [Style::new(false, false), Style::new(true, true)] {
        let plain = printed(words);
        assert!(
            !plain.contains('\u{1b}') && !plain.contains('\u{2713}'),
            "{plain}"
        );
        let mut unmarked = marked.clone();
        for mark in [
            "\u{1b}[32m\u{2713}\u{1b}[0m ",
            "\u{1b}[2m\u{2013}\u{1b}[0m ",
            "\u{1b}[33m!\u{1b}[0m ",
            "\u{1b}[31m\u{2717}\u{1b}[0m ",
        ] {
            unmarked = unmarked.replace(mark, "");
        }
        assert_eq!(unmarked, plain);
    }
}

#[test]
fn yes_installs_each_harness_and_reports_a_failure_without_stopping() {
    let report = report(plans(), warp(), &Copies::default(), &data());
    for (args, reply) in [
        (Args::default(), Some("y\n")),
        (Args::default(), Some(" YES \n")),
        (answered(true, false), None),
    ] {
        let (text, installed, ok) = drive(args, &report, reply);
        assert_eq!(installed, [Harness::Claude, Harness::Codex]);
        assert!(!ok, "codex failed");
        assert!(text.contains("  Claude Code    (configured)\n"), "{text}");
        assert!(
            text.contains(
                "  Codex          (failed: codex exited with exit status: 1; then tiles setup again)\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("Some steps failed; each failed line says what to run.\n"),
            "{text}"
        );
    }
}

#[test]
fn a_failed_line_gets_the_fix_unless_it_already_ends_with_one() {
    let plan = Plan::Install(on_path("codex"), Vec::new());
    let r = report(Vec::new(), warp(), &Copies::default(), &[]);
    let state = |e: &str| harness_row(&r, Harness::Codex, &plan, Change::Failed(e)).state;
    assert_eq!(
        state("codex said: run tiles setup with care"),
        "failed: codex said: run tiles setup with care; then tiles setup again"
    );
    let fixed = format!("claude failed; {CLAUDE_FIX}");
    assert_eq!(state(&fixed), format!("failed: {fixed}"));
}

#[test]
fn the_closing_line_sends_no_one_to_a_tiles_that_will_not_start_this_one() {
    let current = || vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))];
    let install = || {
        vec![(
            Harness::Pi,
            Plan::Install(PathBuf::from("/bin/pi"), Vec::new()),
        )]
    };
    let none = || vec![(Harness::Pi, Plan::Missing)];
    let last = |plans: Vec<(Harness, Plan)>, copies: &Copies| {
        let r = report(plans, warp(), copies, &[]);
        let (text, _, ok) = drive(Args::default(), &r, None);
        assert!(ok, "{text}");
        text.lines().last().unwrap().to_string()
    };
    let (root, _old, stale) = shadowed("closing", "0.1.2");
    let unfound = Copies::default();
    for (copies, row) in [(&stale, "Other tiles"), (&unfound, "Tiles on PATH")] {
        assert_eq!(
            last(current(), copies),
            format!(
                "Not yet: see the {row} line, then start a session with tiles run pi, and ask for a chart. If no card shows, run tiles check."
            )
        );
        assert_eq!(
            last(install(), copies),
            format!(
                "Nothing changed. See the {row} line, then run tiles setup again to set Tiles up, or tiles install <tool> for one coding tool."
            )
        );
        assert_eq!(
            last(none(), copies),
            format!(
                "No coding tool Tiles supports is on PATH; see the {row} line, then install Claude Code, Codex, OpenCode or Pi, then run tiles setup again."
            )
        );
    }
    assert_eq!(
        last(
            vec![(
                Harness::Pi,
                Plan::Refused(PathBuf::from("/bin/pi"), "holds settings of yours".into())
            )],
            &stale
        ),
        "Nothing for Tiles to change; see the lines above."
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dry_run_prints_the_plan_and_changes_nothing() {
    let report = report(plans(), warp(), &Copies::default(), &data());
    let (text, installed, ok) = drive(answered(true, true), &report, Some("y\n"));
    assert!(installed.is_empty() && ok);
    assert!(
        text.contains("  Claude Code    (would configure)\n"),
        "{text}"
    );
    assert!(!text.contains("run claude mcp add"), "{text}");
    assert!(text.ends_with("Dry run: nothing changed.\n"), "{text}");
    assert!(!text.contains("[y/N]"), "{text}");
    let verbose = Args {
        dry_run: true,
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &report, None);
    assert!(
        text.contains(
            "  Claude Code    (would configure)\n      /bin/claude\n      run claude mcp add\n"
        ),
        "{text}"
    );
}

#[test]
fn a_second_run_and_a_machine_with_no_harness_ask_nothing() {
    let current = vec![
        (Harness::Pi, Plan::Current(PathBuf::from("/bin/pi"))),
        (Harness::OpenCode, Plan::Missing),
        (Harness::Claude, Plan::Missing),
        (Harness::Codex, Plan::Missing),
    ];
    let (text, installed, ok) = drive(
        Args::default(),
        &report(current, warp(), &Copies::default(), &[]),
        None,
    );
    assert!(installed.is_empty() && ok);
    assert!(text.contains("(already set up)"), "{text}");
    assert!(
        text.contains("start a session with tiles run pi, and ask for a chart."),
        "{text}"
    );
    assert!(
        !text.contains("[y/N]") && !text.contains("to finish"),
        "{text}"
    );
    let none = Harness::ALL.map(|h| (h, Plan::Missing)).to_vec();
    let (text, _, _) = drive(
        Args::default(),
        &report(none, warp(), &Copies::default(), &[]),
        None,
    );
    assert!(
        text.contains("No coding tool Tiles supports is on PATH"),
        "{text}"
    );
}

#[test]
fn step_lines_are_one_plain_line_each() {
    let hostile = Found {
        line: "warehouse: \u{1b}]52;c;aGk=\u{7}found\nmore".into(),
        next: vec!["tiles \u{202e}x".into()],
    };
    let r = report(
        vec![
            (
                Harness::OpenCode,
                Plan::Refused(PathBuf::from("/bin/\u{1b}[2Jopencode"), "no\nway".into()),
            ),
            (
                Harness::Claude,
                Plan::Replace(
                    PathBuf::from("/bin/claude"),
                    "set up with another tiles, /\u{1b}]52;c;aGk=\u{7}old".into(),
                    claude_replace(),
                ),
            ),
        ],
        warp(),
        &Copies {
            this: PathBuf::from("/usr/local/bin/tiles"),
            current: "0.1.9".into(),
            others: vec![Other {
                path: PathBuf::from("/h/\u{7}bin/tiles"),
                version: Some("0.1.2".into()),
                against: Some(std::cmp::Ordering::Less),
                place: Place::Ahead,
                yours: false,
                aside: Some(PathBuf::from("/h/\u{7}bin/tiles-0.1.2-old")),
                twins: Vec::new(),
            }],
            on_path: true,
        },
        &[hostile],
    );
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &r, None);
    assert!(
        !text
            .chars()
            .any(|c| c != '\n' && tiles_intent::forbidden(c)),
        "{text:?}"
    );
    assert!(text.lines().any(|l| l.contains("found more")), "{text}");
}

#[test]
fn on_the_text_route_setup_says_cards_are_drawn_as_text_and_where_else_they_show() {
    let env = |vars: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            vars.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_string())
        }
    };
    let apple = env(&[("TERM_PROGRAM", "Apple_Terminal")]);
    let mut shown = report(plans(), warp(), &Copies::default(), &[]);
    add_cards(&mut shown, &apple);
    let (text, _, _) = drive(Args::default(), &shown, None);
    assert!(
        text.contains(
            "  Pictures       (no pictures here, so tiles run draws cards as text; tiles doctor says more)\n"
        ),
        "{text}"
    );
    let here = if cfg!(target_os = "macos") {
        "tiles run also shows each session's cards in one window beside this terminal (TILES_WINDOW=off keeps it closed)"
    } else {
        "each reply gives the card's PNG path"
    };
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &shown, None);
    assert!(
        text.contains(&format!(
            "      pictures: none in this terminal, so tiles run draws each card as text in its place; Warp, Ghostty, kitty, iTerm2, WezTerm and Rex draw them as pictures. Here {here}.\n"
        )),
        "{text}"
    );
    // A terminal that draws, and one setup cannot name, get no such line.
    for vars in [
        &[("TERM_PROGRAM", "WarpTerminal")][..],
        &[("TERM_PROGRAM", "rex")],
        &[],
    ] {
        let mut shown = report(plans(), warp(), &Copies::default(), &[]);
        add_cards(&mut shown, &env(vars));
        assert_eq!(shown.pictures, None, "{vars:?}");
    }
    // Forced to the text route, any terminal gets it.
    let mut shown = report(plans(), warp(), &Copies::default(), &[]);
    add_cards(&mut shown, &env(&[("TILES_ROUTE", "text")]));
    assert!(shown.pictures.is_some());
}

/// A machine with `tiles` `version` in `local`, ahead of the running one,
/// 0.1.9, in `usr` on `PATH`, and the copies setup finds there.
fn shadowed(name: &str, version: &str) -> (PathBuf, PathBuf, Copies) {
    let root = several(name, &[("local", version)]);
    let copies = copies_in(&root, &["local", "usr"]);
    (root.clone(), root.join("local/tiles"), copies)
}

/// A machine with a `tiles` of each version in its directory, and the
/// running one, 0.1.9, in `usr`.
fn several(name: &str, others: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("tiles-setup-copy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (bin, version) in others.iter().chain(&[("usr", "0.1.9")]) {
        std::fs::create_dir_all(root.join(bin)).unwrap();
        let p = root.join(bin).join("tiles");
        std::fs::write(
            &p,
            format!("#!/bin/sh\necho 'tiles {version} (intent schema 1)'\n"),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    root
}

/// The copies setup finds with `bins` of `root` on `PATH`.
fn copies_in(root: &Path, bins: &[&str]) -> Copies {
    use std::os::unix::fs::MetadataExt;
    let this = root.join("usr/tiles");
    let path = std::env::join_paths(bins.iter().map(|b| root.join(b))).unwrap();
    let uid = std::fs::metadata(&this).unwrap().uid();
    crate::copies::find(&path, &this, "0.1.9", uid, &|p| {
        crate::opencode::ask_with(p, &["--version"], std::time::Duration::from_secs(30))
    })
}

/// [`drive_copies`] in a terminal, with one reply per question.
fn drive_replies(args: Args, copies: &Copies, style: Style, replies: &[&str]) -> String {
    let pi = Plan::Current(PathBuf::from("/bin/pi"));
    let r = report(vec![(Harness::Pi, pi)], warp(), copies, &[]);
    let mut replies = replies.iter();
    let mut answer = || replies.next().map(ToString::to_string);
    let mut out = Vec::new();
    run(args, &r, true, style, &mut out, &mut answer, &|_, _| {
        (None, Ok(None))
    })
    .unwrap();
    assert_eq!(replies.next(), None, "a reply no question took");
    String::from_utf8(out).unwrap()
}

/// Runs setup over `copies` with every harness already set up, `tty`
/// saying whether a person can answer, replying `reply`; returns what it
/// printed, whether it asked, and whether it succeeded.
fn drive_copies(
    args: Args,
    copies: &Copies,
    tty: bool,
    reply: Option<&str>,
) -> (String, bool, bool) {
    drive_plan(
        Plan::Current(PathBuf::from("/bin/pi")),
        args,
        copies,
        tty,
        reply,
    )
}

/// [`drive_copies`] with Pi's plan `pi`.
fn drive_plan(
    pi: Plan,
    args: Args,
    copies: &Copies,
    tty: bool,
    reply: Option<&str>,
) -> (String, bool, bool) {
    let r = report(vec![(Harness::Pi, pi)], warp(), copies, &[]);
    let asked = RefCell::new(false);
    let mut answer = || {
        *asked.borrow_mut() = true;
        reply.map(str::to_string)
    };
    let mut out = Vec::new();
    let style = Style::default();
    let ok = run(args, &r, tty, style, &mut out, &mut answer, &|_, _| {
        (None, Ok(None))
    })
    .unwrap();
    (String::from_utf8(out).unwrap(), asked.into_inner(), ok)
}

#[test]
fn an_older_tiles_first_on_path_is_moved_aside_only_after_a_yes() {
    let (root, old, copies) = shadowed("yes", "0.1.2");
    let aside = root.join("local/tiles-0.1.2-old");
    let mv = format!("mv -n {} {}", old.display(), aside.display());
    for reply in [None, Some("\n"), Some("n\n")] {
        let (text, asked, ok) = drive_copies(Args::default(), &copies, true, reply);
        assert!(asked && ok);
        assert!(old.exists() && !aside.exists(), "{reply:?} moved it");
        assert_eq!(
            text,
            format!(
                "{}  Other tiles    ({}, version 0.1.2, is older than this one and ahead of it on PATH; Tiles will move it aside, to tiles-0.1.2-old beside it)
tiles setup --dry-run --verbose lists each change.
Move {} aside, to {}? [y/N] {}
  Tiles on PATH  (installed)
  Other tiles    ({}, version 0.1.2, is older than this one and comes first on PATH, so a terminal runs it; run: {mv}; then open a new terminal tab)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
Not yet: see the Other tiles line, then start a session with tiles run pi, and ask for a chart. If no card shows, run tiles check.
",
                header(),
                old.display(),
                old.display(),
                aside.display(),
                if reply.is_none() { "\n" } else { "" },
                old.display(),
            )
        );
    }
    let (text, _, ok) = drive_copies(Args::default(), &copies, true, Some("Y\n"));
    assert!(ok);
    assert!(!old.exists() && aside.exists());
    assert!(
        text.contains(&format!(
            "  Other tiles    (moved {} aside, to {}; open a new terminal tab to run this one)\n",
            old.display(),
            aside.display(),
        )),
        "{text}"
    );
    assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    // Moved already: the name it wanted is taken, so the move fails, says
    // so, and replaces nothing.
    std::fs::write(&old, "new").unwrap();
    let (text, _, ok) = drive_copies(Args::default(), &copies, true, Some("y\n"));
    assert!(!ok, "{text}");
    assert!(
        text.contains(&format!(
            "  Other tiles    (could not move {}: {} exists now; run: {mv}; then open a new terminal tab)\n",
            old.display(),
            aside.display()
        )),
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "new");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn without_a_terminal_or_with_yes_or_a_dry_run_setup_prints_the_move_and_asks_nothing() {
    let (root, old, copies) = shadowed("no-tty", "0.1.2");
    let mv = format!(
        "mv -n {} {}",
        old.display(),
        root.join("local/tiles-0.1.2-old").display()
    );
    let printed = format!(
        "  Other tiles    ({}, version 0.1.2, is older than this one and comes first on PATH, so a terminal runs it; run: {mv}; then open a new terminal tab)\n",
        old.display()
    );
    for (args, tty) in [
        (Args::default(), false),
        (answered(true, false), true),
        (answered(false, true), true),
    ] {
        let (text, asked, ok) = drive_copies(args, &copies, tty, Some("y\n"));
        assert!(!asked && ok, "{args:?}");
        assert!(text.contains(&printed), "{args:?}: {text}");
        assert!(!text.contains("Tiles will move"), "{args:?}: {text}");
        assert!(old.exists());
    }
    // With an install to make, --yes lists only the install, and a dry run
    // says it changed nothing.
    let install = || Plan::Install(PathBuf::from("/bin/pi"), Vec::new());
    for (yes, dry_run) in [(true, false), (false, true)] {
        let (text, _, _) = drive_plan(install(), answered(yes, dry_run), &copies, true, None);
        assert!(!text.contains("Tiles will move"), "{text}");
        assert!(text.contains(&printed), "{text}");
        assert_eq!(
            text.contains("Dry run: nothing changed.\n"),
            dry_run,
            "{text}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_a_harness_left_the_move_is_the_one_change_setup_names() {
    let (root, _old, copies) = shadowed("left", "0.1.2");
    let refused = Plan::Refused(PathBuf::from("/bin/pi"), "holds settings of yours".into());
    let (text, asked, ok) = drive_plan(refused, Args::default(), &copies, true, Some("n\n"));
    assert!(asked && ok);
    assert!(text.contains("Tiles will move it aside"), "{text}");
    assert!(
        text.ends_with("Tiles changes no coding tool; see the lines above.\n"),
        "{text}"
    );
    assert!(!text.contains("Nothing for Tiles to change"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn declining_the_install_says_no_harness_changed_and_still_asks_the_move() {
    let (root, old, copies) = shadowed("decline", "0.1.2");
    let aside = root.join("local/tiles-0.1.2-old");
    let r = report(
        vec![(
            Harness::Pi,
            Plan::Install(PathBuf::from("/bin/pi"), Vec::new()),
        )],
        warp(),
        &copies,
        &[],
    );
    for (move_reply, moved) in [("n\n", false), ("y\n", true)] {
        let mut replies = vec!["n\n", move_reply].into_iter();
        let mut answer = || replies.next().map(str::to_string);
        let applied = RefCell::new(false);
        let apply = |_: Harness, _: &[Step]| {
            *applied.borrow_mut() = true;
            (None, Ok(None))
        };
        let mut out = Vec::new();
        let ok = run(
            Args::default(),
            &r,
            true,
            Style::default(),
            &mut out,
            &mut answer,
            &apply,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(ok && !*applied.borrow(), "{text}");
        assert_eq!(replies.next(), None, "{text}");
        assert!(
            text.contains(&format!(
                "Set up Tiles for Pi? [y/N] Move {} aside, to {}? [y/N] ",
                old.display(),
                aside.display()
            )),
            "{text}"
        );
        assert!(
            text.contains("  Pi             (skipped: you answered no)\n"),
            "{text}"
        );
        assert!(text.contains("No coding tool changed."), "{text}");
        assert!(!text.contains("Nothing changed"), "{text}");
        assert_eq!((old.exists(), aside.exists()), (!moved, moved), "{text}");
        assert_eq!(text.contains("(moved "), moved, "{text}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_newer_tiles_first_on_path_is_named_newer_and_never_offered() {
    let (root, newer, copies) = shadowed("newer", "0.2.0");
    for (args, tty) in [(Args::default(), true), (Args::default(), false)] {
        let (text, asked, ok) = drive_copies(args, &copies, tty, Some("y\n"));
        assert!(!asked && ok);
        assert!(newer.exists());
        assert_eq!(
            text,
            format!(
                "{}  Tiles on PATH  (already set up)
  Other tiles    ({}, version 0.2.0, is newer than this one and comes first on PATH, so a terminal runs it)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
Tiles is installed.
",
                header(),
                newer.display(),
            )
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_older_tiles_later_on_path_is_only_named_and_blocks_nothing() {
    let (root, old, mut copies) = shadowed("behind", "0.1.2");
    copies.others[0].place = Place::Behind;
    let (text, asked, ok) = drive_copies(Args::default(), &copies, true, Some("y\n"));
    assert!(!asked && ok && old.exists());
    assert!(
        text.contains(&format!(
            "  Other tiles    ({}, version 0.1.2, is later on PATH, so a terminal runs this one)\n",
            old.display(),
        )),
        "{text}"
    );
    assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_newer_tiles_later_on_path_is_named_newer_and_never_offered() {
    let (root, newer, mut copies) = shadowed("newer-behind", "0.2.0");
    copies.others[0].place = Place::Behind;
    for tty in [true, false] {
        let (text, asked, ok) = drive_copies(Args::default(), &copies, tty, Some("y\n"));
        assert!(!asked && ok && newer.exists());
        assert!(
            text.contains(&format!(
                "  Other tiles    ({}, version 0.2.0, is newer than this one but later on PATH, so a terminal runs this older one; run: {} setup)\n",
                newer.display(),
                newer.display(),
            )),
            "{text}"
        );
        assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_tiles_later_on_path_says_a_terminal_runs_this_one_only_when_none_stays_ahead() {
    let (root, old, mut copies) = shadowed("three", "0.1.2");
    let later = |against| Other {
        path: root.join("later/tiles"),
        version: Some("0.2.0".into()),
        against: Some(against),
        place: Place::Behind,
        ..copies.others[0].clone()
    };
    let more = [later(Ordering::Greater), later(Ordering::Less)];
    copies.others.extend(more);
    let (text, _, _) = drive_copies(Args::default(), &copies, false, None);
    assert!(
        text.contains(&format!(
            "is newer than this one but later on PATH; run: {} setup)\n",
            root.join("later/tiles").display()
        )),
        "{text}"
    );
    assert!(text.contains("is later on PATH than this one)\n"), "{text}");
    assert!(!text.contains("runs this"), "{text}");
    // Once the copy ahead is moved, a terminal runs this one.
    let (text, _, ok) = drive_copies(Args::default(), &copies, true, Some("y\n"));
    assert!(ok && !old.exists(), "{text}");
    assert!(
        text.contains("later on PATH, so a terminal runs this older one; run: "),
        "{text}"
    );
    assert!(
        text.contains("later on PATH, so a terminal runs this one)\n"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_says_to_run_this_one_only_when_no_copy_stays_ahead() {
    let plain = Style::default();
    let (args, not_yet) = (Args::default(), "Not yet: see the Other tiles line, then ");
    // Two older ones ahead, and only the first is moved.
    let root = several("two", &[("a", "0.1.2"), ("b", "0.1.3")]);
    let copies = copies_in(&root, &["a", "b", "usr"]);
    let (a, b) = (root.join("a/tiles"), root.join("b/tiles"));
    let older = |p: &Path, v: &str, place: &str| {
        format!(
            "  Other tiles    ({}, version {v}, is older than this one and {place}",
            p.display()
        )
    };
    let text = drive_replies(args, &copies, plain, &["n\n", "n\n"]);
    assert!(
        text.contains(&older(
            &a,
            "0.1.2",
            "comes first on PATH, so a terminal runs it; run: "
        )),
        "{text}"
    );
    assert!(
        text.contains(&older(&b, "0.1.3", "also ahead of it on PATH; run: ")),
        "{text}"
    );
    let text = drive_replies(args, &copies, plain, &["y\n", "n\n"]);
    let moved = format!(
        "  Other tiles    (moved {} aside, to {})\n",
        a.display(),
        root.join("a/tiles-0.1.2-old").display()
    );
    assert!(text.contains(&moved), "{text}");
    assert!(
        text.contains(&older(
            &b,
            "0.1.3",
            "comes first on PATH, so a terminal runs it; run: "
        )),
        "{text}"
    );
    assert!(
        !text.contains("run this one") && text.contains(not_yet),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&root);
    // A newer one first, and the older one after it is moved.
    let root = several("newer-first", &[("a", "0.2.0"), ("b", "0.1.2")]);
    let copies = copies_in(&root, &["a", "b", "usr"]);
    let text = drive_replies(args, &copies, plain, &["y\n"]);
    assert!(
        text.contains("(moved ") && !text.contains("run this one"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_moved_link_names_the_file_it_led_to_when_that_stays_ahead() {
    for (bins, left) in [(["link", "a", "usr"], true), (["a", "link", "usr"], false)] {
        let root = several("link", &[("a", "0.1.2"), ("later", "0.1.1")]);
        std::fs::create_dir_all(root.join("link")).unwrap();
        std::os::unix::fs::symlink(root.join("a/tiles"), root.join("link/tiles")).unwrap();
        let bins: Vec<&str> = bins.into_iter().chain(["later"]).collect();
        let copies = copies_in(&root, &bins);
        assert_eq!(copies.others.len(), 2);
        let text = drive_replies(Args::default(), &copies, Style::default(), &["y\n"]);
        let still = format!(
            "; {} is still ahead of this one on PATH)\n",
            root.join("a/tiles").display()
        );
        assert_eq!(text.contains(&still), left, "{text}");
        assert_eq!(
            !text.contains("open a new terminal tab to run this one)"),
            left,
            "{text}"
        );
        assert_eq!(
            !text.contains("so a terminal runs this one)"),
            left,
            "{text}"
        );
        assert_eq!(
            text.contains("Not yet: see the Other tiles line, then "),
            left,
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_move_that_fails_keeps_its_copy_ahead() {
    let root = several("failed", &[("local", "0.1.2"), ("later", "0.1.1")]);
    let copies = copies_in(&root, &["local", "usr", "later"]);
    std::fs::write(root.join("local/tiles-0.1.2-old"), "taken").unwrap();
    let text = drive_replies(Args::default(), &copies, Style::default(), &["y\n"]);
    assert!(text.contains("could not move "), "{text}");
    assert!(text.contains("is later on PATH than this one)\n"), "{text}");
    assert!(!text.contains("runs this"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_this_one_off_path_the_copy_on_path_is_named_and_older_only_when_it_is() {
    for (version, said) in [
        ("0.1.9", "is the same version as this one and "),
        ("0.2.0", "is newer than this one and "),
        ("0.1.2", "is older than this one and "),
        ("dev", ""),
    ] {
        let root = several(
            &format!("only-{version}"),
            &[("local", version), ("later", "0.1.2")],
        );
        // The running one, in usr, is not on PATH.
        let copies = copies_in(&root, &["local", "later"]);
        for tty in [true, false] {
            let (text, asked, _) = drive_copies(Args::default(), &copies, tty, Some("y\n"));
            assert!(!asked, "{text}");
            assert!(
                text.contains(&format!(
                    "  Other tiles    ({}, version {version}, {said}comes first on PATH, so a terminal runs it; this one is not on PATH)\n  Other tiles    ({}, version 0.1.2, is older than this one and also on PATH)\n",
                    root.join("local/tiles").display(),
                    root.join("later/tiles").display(),
                )),
                "{text}"
            );
            assert!(root.join("local/tiles").exists() && root.join("later/tiles").exists());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // On PATH, no line says this one is not.
    let (root, _, copies) = shadowed("only-on", "0.1.9");
    let (text, _, _) = drive_copies(Args::default(), &copies, false, None);
    assert!(
        text.contains("comes first on PATH, so a terminal runs it)\n"),
        "{text}"
    );
    assert!(!text.contains("not on PATH"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_copy_of_an_unknown_version_ahead_is_not_called_older() {
    let (root, _, copies) = shadowed("unknown", "dev");
    let text = drive_replies(Args::default(), &copies, Style::default(), &["n\n"]);
    assert!(
        text.contains("version dev, is ahead of this one on PATH; Tiles will move it aside, to tiles-dev-old beside it)\n"),
        "{text}"
    );
    assert!(!text.contains("is older"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_newer_copy_later_on_path_is_left_to_the_user_and_verbose_agrees_after_a_move() {
    let root = several("marks", &[("local", "0.1.2"), ("later", "0.2.0")]);
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let copies = copies_in(&root, &["local", "usr", "later"]);
    let text = drive_replies(verbose, &copies, Style::new(true, false), &["y\n"]);
    let newer = root.join("later/tiles");
    let row = text
        .lines()
        .find(|l| l.contains("Other tiles") && l.contains("version 0.2.0"))
        .unwrap();
    assert!(row.contains("\u{1b}[33m!\u{1b}[0m"), "{row:?}");
    let end = format!(
        "so a terminal runs this older one; run: {} setup",
        newer.display()
    );
    assert_eq!(text.matches(&end).count(), 2, "{text}");
    assert!(!text.contains("comes first on PATH"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The environment of [`zsh_machine`]: zsh as the login shell, and the
/// Homebrew `tiles` on `PATH`, as its copies say.
fn zsh_on_path(k: &str) -> Option<String> {
    match k {
        "SHELL" => Some("/bin/zsh".into()),
        "PATH" => Some("/opt/homebrew/bin:/usr/bin:/bin".into()),
        _ => None,
    }
}

/// A report for a Mac with Pi set up and zsh as the login shell under a home
/// of its own, and where the shell wiring goes there.
fn zsh_machine(name: &str) -> (PathBuf, crate::shell::Places, Report) {
    let dirs = dirs(name);
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let copies = Copies {
        this: PathBuf::from("/opt/homebrew/bin/tiles"),
        current: "0.2.0".into(),
        on_path: true,
        ..Copies::default()
    };
    let mut r = report(
        vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
        warp(),
        &copies,
        &[],
    );
    r.shell = crate::shell::plan(
        &places,
        &zsh_on_path,
        Path::new("/opt/homebrew/bin/tiles"),
        &crate::shell::Found {
            harnesses: Harness::ALL.to_vec(),
            ..crate::shell::Found::default()
        },
    );
    (dirs.home.parent().unwrap().to_path_buf(), places, r)
}

#[test]
fn the_shell_is_wired_only_after_the_one_question() {
    let (root, places, r) = zsh_machine("shell-ask");
    for (reply, why) in [(None, "no answer"), (Some("n\n"), "you answered no")] {
        let (text, _, ok) = drive(Args::default(), &r, reply);
        assert!(ok);
        assert_eq!(
            text,
            format!(
                "{}  Shell          (will add Tiles to zsh: claude, codex, opencode or pi, typed in a new terminal tab, starts with Tiles)
tiles setup --dry-run --verbose lists each change.
Add Tiles to zsh? [y/N] 

  Tiles on PATH  (installed)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
  Shell          (skipped: {why})
Nothing changed. Run tiles setup again to set Tiles up, or tiles install <tool> for one coding tool.
",
                header()
            )
        );
        assert!(!places.zshrc.exists() && !places.script.exists());
    }
    let (text, _, _) = drive(answered(false, true), &r, None);
    assert!(
        text.contains("  Shell          (would add Tiles to zsh: "),
        "{text}"
    );
    assert!(text.ends_with("Dry run: nothing changed.\n"), "{text}");
    assert!(!places.zshrc.exists());

    let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
    assert!(ok);
    assert!(
        text.contains("  Shell          (added Tiles to zsh; open a new terminal tab to use it)\n"),
        "{text}"
    );
    assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    assert_eq!(
        std::fs::read_to_string(&places.zshrc).unwrap(),
        crate::shell::block(&places.script, false)
    );
    assert_eq!(
        std::fs::read_to_string(&places.script).unwrap(),
        crate::shell::script(Path::new("/opt/homebrew/bin/tiles"), &Harness::ALL, None)
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_wired_shell_is_left_as_it_is_and_listed_with_its_files_under_verbose() {
    let (root, places, r) = zsh_machine("shell-again");
    crate::shell::apply(&r.shell.as_ref().unwrap().edits).unwrap();
    let (_, _, again) = zsh_machine("shell-again-plan");
    let mut again = again;
    again.shell = crate::shell::plan(
        &places,
        &zsh_on_path,
        Path::new("/opt/homebrew/bin/tiles"),
        &crate::shell::Found {
            harnesses: Harness::ALL.to_vec(),
            ..crate::shell::Found::default()
        },
    );
    let (text, _, ok) = drive(Args::default(), &again, None);
    assert!(ok);
    assert_eq!(
        text,
        format!(
            "{}  Tiles on PATH  (already set up)
  Terminal       (warp: nothing to set up)
  Pi             (already set up)
  Shell          (already set up in zsh)
Tiles is installed.
",
            header()
        )
    );
    let verbose = Args {
        verbose: true,
        ..Args::default()
    };
    let (text, _, _) = drive(verbose, &again, None);
    assert!(
        text.contains(&format!(
            "  Shell          (already set up in zsh)\n      read from {}\n",
            places.zshrc.display()
        )),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_closing_line_names_each_harness_set_up_and_the_shell_starts() {
    for (name, wired, blocked_last) in [
        (
            "shell-close-claude",
            vec![Harness::Claude],
            "Not yet: see the Tiles on PATH line, then open a new terminal tab, type claude, and ask for a chart. If no card shows, run tiles check.\n",
        ),
        (
            "shell-close-both",
            vec![Harness::Pi, Harness::Claude],
            "Not yet: see the Tiles on PATH line, then open a new terminal tab, type claude or pi, and ask for a chart. If no card shows, run tiles check.\n",
        ),
        (
            "shell-close-none",
            Vec::new(),
            "Not yet: see the Tiles on PATH line, then start a session with tiles run claude or tiles run pi, and ask for a chart. If no card shows, run tiles check.\n",
        ),
    ] {
        for (suffix, on_path, last) in [
            ("open", true, "Tiles is installed.\n"),
            ("blocked", false, blocked_last),
        ] {
            let (root, places, mut r) = zsh_machine(&format!("{name}-{suffix}"));
            r.copies.on_path = on_path;
            r.plans = vec![
                (Harness::Pi, Plan::Current(PathBuf::from("/usr/bin/pi"))),
                (Harness::Claude, Plan::Current(PathBuf::from("/bin/claude"))),
            ];
            r.shell = crate::shell::plan(
                &places,
                &zsh_on_path,
                Path::new("/opt/homebrew/bin/tiles"),
                &crate::shell::Found {
                    harnesses: wired.clone(),
                    others: vec![Harness::Pi],
                    ..crate::shell::Found::default()
                },
            );
            let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
            assert!(ok, "{text}");
            assert!(text.ends_with(last), "{name}-{suffix}: {text}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

#[test]
fn an_unblocked_setup_with_only_shell_wiring_says_tiles_is_installed() {
    let (root, _, mut r) = zsh_machine("shell-close-refused");
    r.plans = vec![(
        Harness::Pi,
        Plan::Refused(PathBuf::from("/bin/pi"), "holds settings of yours".into()),
    )];
    r.left = true;
    let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
    assert!(ok, "{text}");
    assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_shell_step_names_none_one_or_several_harnesses_in_the_readme_order() {
    use super::shell_gives;
    assert_eq!(
        shell_gives(&[]),
        "no coding tool Tiles supports is on PATH; one you install later starts with Tiles once you run tiles setup again"
    );
    assert_eq!(
        shell_gives(&[Harness::Codex]),
        "codex, typed in a new terminal tab, starts with Tiles"
    );
    assert_eq!(
        shell_gives(&Harness::ALL),
        "claude, codex, opencode or pi, typed in a new terminal tab, starts with Tiles"
    );
}

#[test]
fn the_question_names_the_harnesses_in_the_readme_order_then_the_shell() {
    let (root, _places, mut r) = zsh_machine("shell-question");
    let steps = || vec![Step::Run("pi".into(), Vec::new())];
    r.plans = vec![
        (
            Harness::Pi,
            Plan::Install(PathBuf::from("/bin/pi"), steps()),
        ),
        (
            Harness::Claude,
            Plan::Install(PathBuf::from("/bin/claude"), steps()),
        ),
    ];
    r.installs = vec![(Harness::Pi, steps()), (Harness::Claude, steps())];
    let (text, _, _) = drive(Args::default(), &r, Some("n\n"));
    assert!(
        text.contains("Set up Tiles for Claude Code and Pi, and add it to zsh? [y/N] "),
        "{text}"
    );
    r.shell = None;
    let (text, _, _) = drive(Args::default(), &r, Some("n\n"));
    assert!(
        text.contains("Set up Tiles for Claude Code and Pi? [y/N] "),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_shell_found_after_another_was_wired_is_the_one_setup_names() {
    let (root, places, r) = zsh_machine("shell-partial");
    crate::shell::apply(&r.shell.as_ref().unwrap().edits).unwrap();
    std::fs::write(&places.bashrc, "export N=1\n").unwrap();
    let mut again = r;
    again.shell = crate::shell::plan(
        &places,
        &zsh_on_path,
        Path::new("/opt/homebrew/bin/tiles"),
        &crate::shell::Found {
            harnesses: vec![Harness::Pi],
            ..crate::shell::Found::default()
        },
    );
    let (text, asked, _) = drive(Args::default(), &again, Some("n\n"));
    assert!(
        text.contains(
            "  Shell          (will add Tiles to bash: pi, typed in a new terminal tab, starts with Tiles)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("Add Tiles to bash? [y/N] "),
        "{text} {asked:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_shell_edits_are_listed_under_verbose_before_the_question() {
    let (root, places, r) = zsh_machine("shell-verbose");
    let args = Args {
        verbose: true,
        dry_run: true,
        ..Args::default()
    };
    let (text, _, _) = drive(args, &r, None);
    assert!(
        text.contains(&format!(
            "      write {}\n      add 2 lines to the end of {}\n",
            places.script.display(),
            places.zshrc.display()
        )),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_tiles_off_path_is_put_on_path_by_the_shell_wiring_only_on_yes() {
    let dirs = dirs("shell-off-path");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let mut r = report(
        vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
        warp(),
        &copies,
        &[],
    );
    r.shell = crate::shell::plan(
        &places,
        &|k| match k {
            "SHELL" => Some("/bin/bash".into()),
            "PATH" => Some("/usr/bin:/bin".into()),
            _ => None,
        },
        &bin.join("tiles"),
        &crate::shell::Found {
            harnesses: vec![Harness::Pi],
            ..crate::shell::Found::default()
        },
    );
    let dir = bin.display();
    let will = format!(
        "  Shell          (will add Tiles to bash: pi, typed in a new terminal tab, starts with Tiles; it also adds {dir} to PATH)\n"
    );
    let off = format!(
        "  Tiles on PATH  (not on PATH: add {dir} to PATH, then open a new terminal tab; for example, run: echo 'export PATH=\"{dir}:$PATH\"' >> ~/.bash_profile)\n"
    );

    let (text, _, ok) = drive(Args::default(), &r, Some("n\n"));
    assert!(ok, "{text}");
    assert!(text.contains(&will), "{text}");
    assert!(text.contains(&off), "{text}");
    assert!(
        text.ends_with("Nothing changed. See the Tiles on PATH line, then run tiles setup again to set Tiles up, or tiles install <tool> for one coding tool.\n"),
        "{text}"
    );
    assert!(!places.bash_login[0].exists());

    let dry = Args {
        dry_run: true,
        ..Args::default()
    };
    let (text, _, _) = drive(dry, &r, None);
    assert!(
        text.contains(&format!(
            "  Shell          (would add Tiles to bash: pi, typed in a new terminal tab, starts with Tiles; it also adds {dir} to PATH)\n"
        )),
        "{text}"
    );
    // One instruction for one step: the line to paste is for a real n.
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (would add {dir} to PATH through the shell wiring; open a new terminal tab)\n"
        )),
        "{text}"
    );
    assert!(!text.contains("for example"), "{text}");
    assert!(!places.bash_login[0].exists());

    let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
    assert!(ok, "{text}");
    assert!(text.contains(&will), "{text}");
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (added {dir} to PATH; open a new terminal tab)\n"
        )),
        "{text}"
    );
    assert!(text.ends_with("Tiles is installed.\n"), "{text}");
    // The PATH line is in its own file, read by its own lines, not in the
    // harness script tiles shell off deletes.
    assert!(
        std::fs::read_to_string(&places.path_sh)
            .unwrap()
            .contains(&format!("export PATH='{dir}'\":$PATH\""))
    );
    assert!(
        !std::fs::read_to_string(&places.script)
            .unwrap()
            .contains("PATH=")
    );
    assert!(
        std::fs::read_to_string(&places.bash_login[0])
            .unwrap()
            .contains(&crate::shell::path_block(&places.path_sh, false))
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// What `tiles setup --auto` prints after `tiles shell off`, with `shell`
/// the login shell and the folder of `tiles` off `PATH` here.
fn auto_with_shell_off(places: &crate::shell::Places, bin: &Path, shell: &str) -> String {
    let env = |k: &str| match k {
        "SHELL" => Some(format!("/bin/{shell}")),
        "PATH" => Some("/usr/bin:/bin".into()),
        _ => None,
    };
    let found = crate::shell::Found {
        harnesses: vec![Harness::Pi],
        ..crate::shell::Found::default()
    };
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let mut r = report(
        vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
        warp(),
        &copies,
        &[],
    );
    r.shell =
        crate::shell::plan(places, &env, &bin.join("tiles"), &found).map(crate::shell::Plan::off);
    r.shell_off = true;
    let mut out = Vec::new();
    let ok = run_auto(
        &r,
        Style::default(),
        &mut out,
        &|_, _| (None, Ok(None)),
        false,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "{text}");
    text
}

#[test]
fn after_shell_off_auto_says_a_kept_path_puts_tiles_on_path_and_gives_no_hint() {
    let dirs = dirs("shell-off-kept-path");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let added = format!(
        "  Tiles on PATH  (added {} to PATH; open a new terminal tab)\n",
        bin.display()
    );
    let text = auto_with_shell_off(&places, &bin, "bash");
    assert!(text.contains(&added), "{text}");
    // What tiles shell off leaves of that first setup: path.sh and the
    // lines that read it. Run again in the same tab, nothing is left to add.
    assert!(places.path_sh.is_file());
    let text = auto_with_shell_off(&places, &bin, "bash");
    assert!(text.contains(&added), "{text}");
    assert!(!text.contains("not on PATH"), "{text}");
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn after_shell_off_auto_gives_the_path_hint_when_no_tiles_file_puts_tiles_there() {
    let dirs = dirs("shell-off-changed-zshrc");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let changed = "# Added by tiles setup: changed by hand\n. ~/my-tiles.sh\n";
    std::fs::write(&places.zshrc, changed).unwrap();
    let bin = dirs.home.join(".local/bin");
    let text = auto_with_shell_off(&places, &bin, "zsh");
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (not on PATH: add {} to PATH, then open a new terminal tab; for example, run: ",
            bin.display()
        )),
        "{text}"
    );
    assert!(!text.contains("to PATH; open a new terminal tab"), "{text}");
    assert_eq!(std::fs::read_to_string(&places.zshrc).unwrap(), changed);
    assert!(!places.path_sh.exists());
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn declined_the_path_hint_names_the_bash_login_file_that_exists() {
    let dirs = dirs("shell-profile-hint");
    std::fs::create_dir_all(&dirs.home).unwrap();
    std::fs::write(dirs.home.join(".profile"), "export EDITOR=vi\n").unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let mut r = report(
        vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
        warp(),
        &copies,
        &[],
    );
    r.shell = crate::shell::plan(
        &places,
        &|k| match k {
            "SHELL" => Some("/bin/bash".into()),
            "PATH" => Some("/usr/bin:/bin".into()),
            _ => None,
        },
        &bin.join("tiles"),
        &crate::shell::Found {
            harnesses: vec![Harness::Pi],
            ..crate::shell::Found::default()
        },
    );
    let dir = bin.display();
    let (text, _, ok) = drive(Args::default(), &r, Some("n\n"));
    assert!(ok, "{text}");
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (not on PATH: add {dir} to PATH, then open a new terminal tab; for example, run: echo 'export PATH=\"{dir}:$PATH\"' >> ~/.profile)\n"
        )),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn with_no_harness_a_no_still_says_what_to_install() {
    let dirs = dirs("shell-no-harness-no");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: true,
        ..Copies::default()
    };
    let mut r = report(Vec::new(), warp(), &copies, &[]);
    r.shell = crate::shell::plan(
        &places,
        &|k| match k {
            "SHELL" => Some("/bin/zsh".into()),
            "PATH" => Some(format!("{}:/usr/bin:/bin", bin.display())),
            _ => None,
        },
        &bin.join("tiles"),
        &crate::shell::Found::default(),
    );
    let (text, _, ok) = drive(Args::default(), &r, Some("n\n"));
    assert!(ok, "{text}");
    assert!(
        text.contains("(will add Tiles to zsh: no coding tool Tiles supports is on PATH; one you install later starts with Tiles once you run tiles setup again)\n"),
        "{text}"
    );
    assert!(
        text.contains("  Shell          (skipped: you answered no)\n"),
        "{text}"
    );
    // Not "Nothing changed. ... or tiles install <tool>": there is no tool.
    assert!(
        text.ends_with("No coding tool Tiles supports is on PATH; install Claude Code, Codex, OpenCode or Pi, then run tiles setup again.\n"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

#[test]
fn with_no_harness_yet_the_next_setup_is_in_a_new_terminal_tab() {
    let dirs = dirs("shell-no-harness");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let mut r = report(Vec::new(), warp(), &copies, &[]);
    r.shell = crate::shell::plan(
        &places,
        &|k| match k {
            "SHELL" => Some("/bin/zsh".into()),
            "PATH" => Some("/usr/bin:/bin".into()),
            _ => None,
        },
        &bin.join("tiles"),
        &crate::shell::Found::default(),
    );
    let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
    assert!(ok, "{text}");
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (added {} to PATH; open a new terminal tab)\n",
            bin.display()
        )),
        "{text}"
    );
    // tiles is on PATH only in a new tab, where setup must run again.
    assert!(
        text.ends_with("No coding tool Tiles supports is on PATH; install Claude Code, Codex, OpenCode or Pi, then run tiles setup again in a new terminal tab.\n"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// Run again with the shell already wired and the folder of `tiles` still
/// off this tab's `PATH`, setup changes nothing, so the `Tiles on PATH` line
/// says the wiring already puts the folder there, not that setup added it.
#[test]
fn a_shell_wired_already_does_not_say_it_added_the_folder_to_path() {
    let dirs = dirs("shell-path-again");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let plan = || {
        let mut r = report(
            vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
            warp(),
            &copies,
            &[],
        );
        r.shell = crate::shell::plan(
            &places,
            &|k| match k {
                "SHELL" => Some("/bin/zsh".into()),
                "PATH" => Some("/usr/bin:/bin".into()),
                _ => None,
            },
            &bin.join("tiles"),
            &crate::shell::Found {
                harnesses: vec![Harness::Pi],
                ..crate::shell::Found::default()
            },
        );
        r
    };
    let dir = bin.display();
    let added = format!("  Tiles on PATH  (added {dir} to PATH; open a new terminal tab)\n");
    let (text, _, ok) = drive(Args::default(), &plan(), Some("y\n"));
    assert!(ok, "{text}");
    assert!(text.contains(&added), "{text}");
    let zshrc = std::fs::read_to_string(&places.zshrc).unwrap();

    let kept = format!(
        "  Tiles on PATH  (already set up: the shell wiring puts {dir} on PATH; open a new terminal tab)\n"
    );
    let again = plan();
    assert!(again.shell.as_ref().is_some_and(|p| p.edits.is_empty()));
    for args in [
        Args::default(),
        answered(true, false),
        answered(false, true),
    ] {
        let (text, _, ok) = drive(args, &again, None);
        assert!(ok, "{args:?}: {text}");
        assert!(!text.contains("[y/N]"), "{args:?}: {text}");
        assert!(
            text.contains("  Shell          (already set up in zsh)\n"),
            "{args:?}: {text}"
        );
        assert!(!text.contains(&added), "{args:?}: {text}");
        assert!(text.contains(&kept), "{args:?}: {text}");
        assert!(!text.contains("not on PATH"), "{args:?}: {text}");
    }
    assert_eq!(std::fs::read_to_string(&places.zshrc).unwrap(), zshrc);
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// Run again with the shell already wired and the folder of `tiles` still
/// off this tab's `PATH` after one more harness turns up, setup's only edit
/// rewrites Tiles' script and leaves the `PATH` lines as they are, so the
/// Shell line before the question and the `Tiles on PATH` line after it do
/// not say setup adds the folder there.
#[test]
fn a_script_rewrite_alone_does_not_say_it_added_the_folder_to_path() {
    let dirs = dirs("shell-path-rewrite");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let plan = |found: &[Harness]| {
        let mut r = report(
            found
                .iter()
                .map(|&h| {
                    (
                        h,
                        Plan::Current(PathBuf::from(format!("/bin/{}", h.name()))),
                    )
                })
                .collect(),
            warp(),
            &copies,
            &[],
        );
        r.shell = crate::shell::plan(
            &places,
            &|k| match k {
                "SHELL" => Some("/bin/zsh".into()),
                "PATH" => Some("/usr/bin:/bin".into()),
                _ => None,
            },
            &bin.join("tiles"),
            &crate::shell::Found {
                harnesses: found.to_vec(),
                ..crate::shell::Found::default()
            },
        );
        r
    };
    let dir = bin.display();
    let added = format!("  Tiles on PATH  (added {dir} to PATH; open a new terminal tab)\n");
    let also = format!("; it also adds {dir} to PATH");
    let (text, _, ok) = drive(Args::default(), &plan(&[Harness::Pi]), Some("y\n"));
    assert!(ok, "{text}");
    assert!(text.contains(&added), "{text}");
    assert!(text.contains(&also), "{text}");
    let zshrc = std::fs::read_to_string(&places.zshrc).unwrap();
    let path_sh = std::fs::read_to_string(&places.path_sh).unwrap();
    let script = std::fs::read_to_string(&places.script).unwrap();

    let again = plan(&[Harness::Pi, Harness::Codex]);
    let shell = again.shell.as_ref().unwrap();
    assert_eq!(
        shell
            .edits
            .iter()
            .map(crate::shell::Edit::describe)
            .collect::<Vec<_>>(),
        vec![format!("write {}", places.script.display())],
    );
    let (text, _, ok) = drive(Args::default(), &again, Some("y\n"));
    assert!(ok, "{text}");
    assert!(
        text.contains("  Shell          (will add Tiles to zsh: "),
        "{text}"
    );
    assert!(!text.contains(&also), "{text}");
    assert!(!text.contains(&added), "{text}");
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (already set up: the shell wiring puts {dir} on PATH; open a new terminal tab)\n"
        )),
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(&places.zshrc).unwrap(), zshrc);
    assert_eq!(std::fs::read_to_string(&places.path_sh).unwrap(), path_sh);
    assert_ne!(std::fs::read_to_string(&places.script).unwrap(), script);
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

/// After `tiles shell off`, which keeps `path.sh` and the lines that read
/// it, interactive setup wires the shell again: the Shell line before the
/// question and the `Tiles on PATH` line after it agree that setup puts the
/// folder of `tiles` on `PATH`.
#[test]
fn wiring_again_after_shell_off_says_the_same_of_path_before_and_after() {
    let dirs = dirs("shell-off-rewire");
    std::fs::create_dir_all(&dirs.home).unwrap();
    let places = crate::shell::Places::new(&dirs, &|_| None);
    let bin = dirs.home.join(".local/bin");
    auto_with_shell_off(&places, &bin, "zsh");
    assert!(places.path_sh.is_file());
    assert!(!places.script.exists());
    let copies = Copies {
        this: bin.join("tiles"),
        current: "0.2.0".into(),
        on_path: false,
        ..Copies::default()
    };
    let mut r = report(
        vec![(Harness::Pi, Plan::Current(PathBuf::from("/bin/pi")))],
        warp(),
        &copies,
        &[],
    );
    r.shell = crate::shell::plan(
        &places,
        &|k| match k {
            "SHELL" => Some("/bin/zsh".into()),
            "PATH" => Some("/usr/bin:/bin".into()),
            _ => None,
        },
        &bin.join("tiles"),
        &crate::shell::Found {
            harnesses: vec![Harness::Pi],
            ..crate::shell::Found::default()
        },
    );
    let path_sh = std::fs::read_to_string(&places.path_sh).unwrap();
    let dir = bin.display();
    let (text, _, ok) = drive(Args::default(), &r, Some("y\n"));
    assert!(ok, "{text}");
    assert!(
        text.contains(&format!("; it also adds {dir} to PATH")),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "  Tiles on PATH  (added {dir} to PATH; open a new terminal tab)\n"
        )),
        "{text}"
    );
    assert!(places.script.is_file());
    assert_eq!(std::fs::read_to_string(&places.path_sh).unwrap(), path_sh);
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}
