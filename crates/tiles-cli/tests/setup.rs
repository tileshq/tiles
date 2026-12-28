//! `tiles setup` end to end (ADR-035): the binary under test in a temporary
//! `HOME`, with stub `pi`, `opencode`, `claude` and `codex` first on `PATH`
//! that log every call and write what the real `mcp add` commands write.
//! No answer, or no, changes nothing; yes sets up every harness through the
//! steps `tiles install` runs, printing one line per step (ADR-060) with no
//! harness output and no path unless `--verbose` adds it; a second run finds each one set up and
//! changes nothing; a user-scope Claude Code server for another `tiles` is
//! replaced after the same question (ADR-039), one in a project's config is
//! named and left, and a failed remove adds nothing; `tiles doctor` offers
//! `tiles setup` until it has run, reading Claude Code's registration from
//! `~/.claude.json` alone. An older `tiles` ahead of the one running on
//! `PATH` is named, with no terminal left where it is with the `mv` command
//! printed and no move listed, and named again by `tiles doctor`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The stub `claude`'s `claude_has <command> <KEY=value>`, which records a
/// `tiles` server as `claude mcp get tiles` (Claude Code 2.1.304) prints it,
/// and writes it to `.claude.json` as `claude mcp add` does.
const CLAUDE_HAS: &str = "claude_has() {
  printf 'tiles:\\n  Scope: User config (available in all your projects)\\n  Type: stdio\\n  Command: %s\\n  Args: mcp\\n  Environment:\\n    %s\\n' \"$1\" \"$2\" > \"$(dirname \"$0\")/../claude-has-tiles\"
  printf '{\"mcpServers\":{\"tiles\":{\"type\":\"stdio\",\"command\":\"%s\",\"args\":[\"mcp\"],\"env\":{\"%s\":\"%s\"}}}}\\n' \"$1\" \"${2%%=*}\" \"${2#*=}\" > \"${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json\"
}";

/// A machine with the four harnesses on `PATH` and nothing set up.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tiles-setup-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["home", "path", "config"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let log = format!("echo \"$(basename \"$0\") $*\" >> '{}/log'", root.display());
    script(
        &root.join("path/claude"),
        &format!(
            "{log}
{CLAUDE_HAS}
case \"$1 $2\" in
  \"--version \") echo '2.1.304 (Claude Code)' ;;
  \"mcp get\") cat '{root}/claude-has-tiles' 2>/dev/null || {{ echo 'No MCP server named \"tiles\".'; exit 1; }} ;;
  \"mcp add\")
    # As Claude Code 2.1.304 reads it: `-e <env...>` takes every word up to
    # the next option, and each must be KEY=value.
    shift 2; name=; env=
    while [ \"$1\" != -- ]; do
      case \"$1\" in
        --scope) shift 2 ;;
        -e) shift
          while [ $# -gt 0 ] && [ \"${{1#-}}\" = \"$1\" ]; do
            case \"$1\" in *=*) env=\"$1\" ;; *) echo \"Invalid environment variable format: $1\" >&2; exit 1 ;; esac
            shift
          done ;;
        *) name=\"$1\"; shift ;;
      esac
    done
    [ \"$name\" = tiles ] || exit 1
    claude_has \"$2\" \"$env\"
    echo \"Added stdio MCP server tiles to user config\" ;;
  \"mcp remove\") if [ -e '{root}/claude-remove-fails' ]; then echo 'cannot write the config' >&2; cat '{root}/claude-remove-fails' >&2; exit 1; fi; rm '{root}/claude-has-tiles'; printf '{{\"mcpServers\":{{}}}}\\n' > \"${{CLAUDE_CONFIG_DIR:-$HOME}}/.claude.json\" ;;
esac",
            root = root.display()
        ),
    );
    script(
        &root.join("path/codex"),
        &format!(
            "{log}
case \"$1 $2\" in
  \"--version \") echo 'codex-cli 0.163.0' ;;
  \"mcp add\")
    while [ \"$1\" != -- ]; do shift; done
    mkdir -p \"$HOME/.codex\"
    printf '[mcp_servers.tiles]\\ncommand = \"%s\"\\nargs = [\"mcp\"]\\n\\n[mcp_servers.tiles.env]\\nTILES_DRAW = \"text\"\\n' \"$2\" > \"$HOME/.codex/config.toml\" ;;
esac"
        ),
    );
    script(&root.join("path/pi"), &format!("{log}\necho 0.70.0"));
    script(&root.join("path/opencode"), &format!("{log}\necho 1.19.3"));
    root
}

/// Runs `tiles <args>` on the machine with `stdin` as its input, `None`
/// for none at all.
fn tiles(root: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    // An Omni URL with no key: Omni is found but not set up, and the
    // Keychain is never asked.
    let half = [("TILES_OMNI_URL", OsStr::new("https://acme.omniapp.co"))];
    tiles_with(root, args, stdin, &half)
}

/// `tiles <args>` on the machine, with `vars` added.
fn command(root: &Path, args: &[&str], vars: &[(&str, &OsStr)]) -> Command {
    let mut command = Command::new(TILES);
    command
        .args(args)
        .env_clear()
        .env("HOME", root.join("home"))
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                Path::new(TILES).parent().unwrap().display()
            ),
        )
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_STATE_DIR", root.join("config"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TERM_PROGRAM", "WarpTerminal")
        .envs(vars.iter().copied())
        .current_dir(root);
    command
}

/// [`tiles`] with `vars` for its Omni login.
fn tiles_with(root: &Path, args: &[&str], stdin: Option<&str>, vars: &[(&str, &OsStr)]) -> Output {
    let mut child = command(root, args, vars)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        use std::io::Write as _;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

/// The `OpenCode` permission keys of the pane's tools, which an install sets
/// to `ask` where the build has them (ADR-073).
fn pane_keys() -> Vec<String> {
    tiles_mcp::PANE_TOOLS
        .iter()
        .map(|tool| format!("tiles_{tool}"))
        .collect()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn log(root: &Path) -> String {
    std::fs::read_to_string(root.join("log")).unwrap_or_default()
}

/// Every file an install writes under `HOME`.
fn installed(root: &Path) -> Vec<&'static str> {
    [
        ".pi/agent/extensions/tiles/index.ts",
        ".pi/agent/extensions/tiles/tool.json",
        ".config/opencode/config.json",
        ".config/opencode/tiles-instructions.md",
        ".codex/config.toml",
        ".codex/skills/tiles-theme/SKILL.md",
    ]
    .into_iter()
    .filter(|f| root.join("home").join(f).exists())
    .collect()
}

/// Runs `tiles <args>` on the machine with `vars` added and, on its input, a
/// pipe that stays open and never gets a byte: a run that read it, as a
/// question does, would wait for ever, so one that ends read nothing.
fn tiles_unread(root: &Path, args: &[&str], vars: &[(&str, &OsStr)]) -> Output {
    let mut child = command(root, args, vars)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let held = child.stdin.take();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(120) {
            let _ = child.kill();
            panic!("tiles {args:?} waited on its input");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(held);
    child.wait_with_output().unwrap()
}

/// The variables of an `--auto` run: zsh as the login shell, and the Omni
/// URL with no key that [`tiles`] gives every run.
fn auto_vars() -> [(&'static str, &'static OsStr); 2] {
    [
        ("SHELL", OsStr::new("/bin/zsh")),
        ("TILES_OMNI_URL", OsStr::new("https://acme.omniapp.co")),
    ]
}

/// A machine whose `HOME` has a `.zshrc` and a `.bashrc` of the user's.
fn with_startup_files(root: &Path) -> [(PathBuf, String); 2] {
    [".zshrc", ".bashrc"].map(|f| {
        let path = root.join("home").join(f);
        let text = format!("# the user's {f}\nexport EDITOR=vi\n");
        std::fs::write(&path, &text).unwrap();
        (path, text)
    })
}

/// ADR-185: `tiles setup --auto`, as install.sh, `tiles update` and the
/// package's first run start it, asks nothing and reads nothing, sets up
/// every harness on `PATH` and the shell, and says so in one line; a second
/// run changes nothing and says so in one line.
#[test]
fn auto_sets_up_every_harness_and_shell_found_reading_nothing_and_a_second_run_says_so() {
    let root = machine("auto");
    let rcs = with_startup_files(&root);
    let out = tiles_unread(&root, &["setup", "--auto"], &auto_vars());
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        said,
        "Set up Tiles for Claude Code, Codex, OpenCode and Pi, and in zsh and bash; open a new terminal tab to use it.\n"
    );
    assert_eq!(installed(&root).len(), 6, "{:?}", installed(&root));
    let calls = log(&root);
    for add in [
        format!("claude mcp add --scope user tiles -e TILES_DRAW=text -- {TILES} mcp"),
        format!("codex mcp add tiles --env TILES_DRAW=text -- {TILES} mcp"),
    ] {
        assert!(calls.contains(&add), "{add}: {calls}");
    }
    for (rc, before) in &rcs {
        let now = std::fs::read_to_string(rc).unwrap();
        assert!(
            now.starts_with(before.as_str()) && now.contains("# Added by tiles setup:"),
            "{now}"
        );
    }
    let script = std::fs::read_to_string(root.join("config/shell.sh")).unwrap();
    for h in ["claude", "codex", "opencode", "pi"] {
        assert!(script.contains(&format!("function {h} ")), "{h}: {script}");
    }

    let wired: Vec<String> = rcs
        .iter()
        .map(|(rc, _)| std::fs::read_to_string(rc).unwrap())
        .collect();
    let again = tiles_unread(&root, &["setup", "--auto"], &auto_vars());
    let said = text(&again);
    assert!(again.status.success(), "{said}");
    assert_eq!(
        said,
        "Nothing to set up: Tiles is already set up for Claude Code, Codex, OpenCode and Pi, and in zsh and bash.\n"
    );
    assert_eq!(log(&root).matches("mcp add").count(), 2);
    for ((rc, _), before) in rcs.iter().zip(&wired) {
        assert_eq!(&std::fs::read_to_string(rc).unwrap(), before);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-185: `tiles setup --auto --tools`, as `tiles update` with nothing to
/// install runs it, sets up every harness found and says so in one line,
/// reading nothing, but adds Tiles to no startup file and writes no shell
/// script that is not there; a second run prints nothing.
#[test]
fn auto_tools_sets_up_the_harnesses_alone_and_then_says_nothing() {
    let root = machine("auto-tools");
    let rcs = with_startup_files(&root);
    let out = tiles_unread(&root, &["setup", "--auto", "--tools"], &auto_vars());
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        said,
        "Set up Tiles for Claude Code, Codex, OpenCode and Pi.\n"
    );
    assert_eq!(installed(&root).len(), 6, "{:?}", installed(&root));
    for (rc, before) in &rcs {
        assert_eq!(&std::fs::read_to_string(rc).unwrap(), before);
    }
    assert!(!root.join("config/shell.sh").exists());
    assert!(!root.join("home/.bash_profile").exists());

    let again = tiles_unread(&root, &["setup", "--auto", "--tools"], &auto_vars());
    assert!(again.status.success(), "{}", text(&again));
    assert_eq!(text(&again), "");
    assert_eq!(log(&root).matches("mcp add").count(), 2);
    let _ = std::fs::remove_dir_all(&root);
}

/// Each shell startup file in the machine's home, with what it holds, and
/// whether Tiles' own shell script is there.
fn shell_files(root: &Path) -> (Vec<(String, String)>, bool) {
    let mut rcs: Vec<(String, String)> = std::fs::read_dir(root.join("home"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let f = p.file_name().unwrap().to_string_lossy();
            f.starts_with(".bash") || f.starts_with(".zsh") || f == ".profile"
        })
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (p.display().to_string(), text)
        })
        .collect();
    rcs.sort();
    (rcs, root.join("config/shell.sh").exists())
}

/// ADR-192: after `tiles shell off`, `tiles setup --auto`, as every
/// install and update runs it, still sets the coding tools up but adds no
/// shell line and writes no shell script, and its line says the shell stays
/// off; `tiles shell on` wires the shell again, and `--auto` then keeps it.
/// A `tiles setup` typed by hand that wires the shell turns it back on too.
#[test]
fn auto_after_shell_off_leaves_the_shell_off_until_shell_on() {
    let root = machine("auto-shell-off");
    let rcs = with_startup_files(&root);
    let vars = auto_vars();
    let run = |args: &[&str]| {
        let out = tiles_unread(&root, args, &vars);
        assert!(out.status.success(), "{args:?}: {}", text(&out));
        text(&out)
    };
    run(&["setup", "--auto"]);
    let wired = shell_files(&root);
    assert!(wired.1);
    run(&["shell", "off"]);
    let off = shell_files(&root);
    assert!(!off.1);
    for (rc, before) in &rcs {
        assert_eq!(&std::fs::read_to_string(rc).unwrap(), before);
    }
    // A coding tool to set up still is: Codex, its config gone.
    std::fs::remove_dir_all(root.join("home/.codex")).unwrap();
    let stays = " The shell stays off, as tiles shell off left it; tiles shell on wires it.\n";
    assert_eq!(
        run(&["setup", "--auto"]),
        format!("Set up Tiles for Codex.{stays}")
    );
    assert_eq!(shell_files(&root), off, "the shell stays off");
    assert_eq!(
        run(&["setup", "--auto"]),
        format!(
            "Nothing to set up: Tiles is already set up for Claude Code, Codex, OpenCode and Pi.{stays}"
        )
    );
    assert_eq!(shell_files(&root), off, "the shell stays off");

    let on = run(&["shell", "on"]);
    assert!(
        on.ends_with(
            "Open a new terminal tab: claude, codex, opencode and pi, typed there, start with Tiles.\n"
        ),
        "{on}"
    );
    assert_eq!(shell_files(&root), wired, "shell on wires it as setup did");
    let again = "Nothing to set up: Tiles is already set up for Claude Code, Codex, OpenCode and Pi, and in zsh and bash.\n";
    assert_eq!(run(&["setup", "--auto"]), again);
    assert_eq!(shell_files(&root), wired);

    run(&["shell", "off"]);
    let yes = tiles_with(&root, &["setup", "--yes"], None, &vars);
    assert!(yes.status.success(), "{}", text(&yes));
    assert_eq!(shell_files(&root), wired, "setup --yes wires it");
    assert_eq!(run(&["setup", "--auto"]), again, "and it is on again");
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-185: nothing is set up for a harness that is not on `PATH`: only
/// Claude Code here, and only its function in the shell script.
#[test]
fn auto_sets_up_nothing_for_a_harness_that_is_not_there() {
    let root = machine("auto-claude-only");
    for h in ["codex", "opencode", "pi"] {
        std::fs::remove_file(root.join("path").join(h)).unwrap();
    }
    std::fs::write(root.join("home/.zshrc"), "# the user's .zshrc\n").unwrap();
    let out = tiles_unread(&root, &["setup", "--auto"], &auto_vars());
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        said,
        "Set up Tiles for Claude Code, and in zsh; open a new terminal tab to use it.\n"
    );
    assert_eq!(installed(&root), Vec::<&str>::new());
    assert!(!root.join("home/.bashrc").exists() && !root.join("home/.bash_profile").exists());
    let script = std::fs::read_to_string(root.join("config/shell.sh")).unwrap();
    assert!(script.contains("function claude "), "{script}");
    for h in ["codex", "opencode", "pi"] {
        assert!(!script.contains(&format!("function {h} ")), "{h}: {script}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-185's laptop: Claude Code set up with a `tiles` the
/// update moved aside, and Pi not set up. `--auto` points Claude Code at
/// this `tiles` and sets Pi and the shell up, in one line, asking nothing.
#[test]
fn auto_points_a_claude_code_set_up_with_another_tiles_at_this_one() {
    let root = machine("auto-moved");
    for h in ["codex", "opencode"] {
        std::fs::remove_file(root.join("path").join(h)).unwrap();
    }
    with_startup_files(&root);
    std::fs::write(
        root.join("claude-has-tiles"),
        old_server("User config (available in all your projects)"),
    )
    .unwrap();
    let out = tiles_unread(&root, &["setup", "--auto"], &auto_vars());
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        said,
        format!(
            "Set up Tiles for Pi, and in zsh and bash; pointed Claude Code at {TILES}; open a new terminal tab to use it.\n"
        )
    );
    let ran: Vec<String> = log(&root)
        .lines()
        .filter(|l| l.starts_with("claude mcp remove") || l.starts_with("claude mcp add"))
        .map(str::to_string)
        .collect();
    assert_eq!(
        ran,
        [
            "claude mcp remove tiles --scope user".to_string(),
            format!("claude mcp add --scope user tiles -e TILES_DRAW=text -- {TILES} mcp"),
        ]
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-185: with no harness on `PATH`, `--auto` wires the shell, as
/// `--yes` does, and says what to install, in one line, asking nothing.
#[test]
fn auto_with_no_harness_on_path_says_what_to_install() {
    let root = machine("auto-none");
    for h in ["claude", "codex", "opencode", "pi"] {
        std::fs::remove_file(root.join("path").join(h)).unwrap();
    }
    let out = tiles_unread(&root, &["setup", "--auto"], &auto_vars());
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        said,
        "Added Tiles to zsh; no coding tool Tiles supports is on PATH; install Claude Code, Codex, OpenCode or Pi, then run tiles setup again.\n"
    );
    assert_eq!(installed(&root), Vec::<&str>::new());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn no_answer_or_no_changes_nothing() {
    let root = machine("declined");
    for (stdin, why) in [
        (None, "no answer"),
        (Some(""), "no answer"),
        (Some("n\n"), "you answered no"),
        (Some("N\n"), "you answered no"),
        (Some("maybe\n"), "you did not answer yes"),
    ] {
        let out = tiles(&root, &["setup"], stdin);
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        assert!(
            said.contains("Set up Tiles for Claude Code, Codex, OpenCode and Pi? [y/N] "),
            "{said}"
        );
        assert!(
            said.contains(&format!("  Pi             (skipped: {why})\n")),
            "{stdin:?}: {said}"
        );
        assert!(said.contains("Nothing changed."), "{said}");
        assert_eq!(installed(&root), Vec::<&str>::new(), "{stdin:?}");
        assert!(!log(&root).contains("mcp add"), "{}", log(&root));
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn yes_sets_up_every_harness_and_a_second_run_changes_nothing() {
    let root = machine("accepted");
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(
        doctor.contains(
            "  setup: Tiles is not set up, or is out of date, for Pi, OpenCode and Codex; run tiles setup"
        ),
        "{doctor}"
    );

    let dry = tiles(&root, &["setup", "--dry-run"], None);
    assert!(
        text(&dry).contains("Dry run: nothing changed."),
        "{}",
        text(&dry)
    );
    assert_eq!(installed(&root), Vec::<&str>::new());

    let out = tiles(&root, &["setup"], Some("y\n"));
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    // A build without the warehouse source (ADR-059) says nothing about one.
    let warehouse = "(skipped: no gcloud login, dbt project or dbt profiles.yml found)";
    if text(&tiles(&root, &["--help"], None)).contains("tiles warehouse") {
        assert!(said.contains(warehouse), "{said}");
    } else {
        assert!(!said.contains("Warehouse"), "{said}");
    }
    for line in [
        "  Terminal       (warp: nothing to set up)\n",
        "  Pi             (configured)\n",
        "  OpenCode       (configured)\n",
        "  Claude Code    (configured)\n",
        "  Codex          (configured)\n",
        "  Omni           (TILES_OMNI_URL names acme.omniapp.co but TILES_OMNI_API_KEY is not set; to finish: ",
        "then tiles setup again)\n",
        "Tiles is installed.\n",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert!(
        !said.contains("Added stdio MCP server") && !said.contains(TILES),
        "no harness output and no path: {said}"
    );
    assert_eq!(installed(&root).len(), 6, "{:?}", installed(&root));
    assert!(log(&root).contains(&format!(
        "claude mcp add --scope user tiles -e TILES_DRAW=text -- {TILES} mcp"
    )));
    assert!(log(&root).contains(&format!(
        "codex mcp add tiles --env TILES_DRAW=text -- {TILES} mcp"
    )));

    let before = log(&root).matches("mcp add").count();
    let again = tiles(&root, &["setup"], None);
    let said = text(&again);
    assert!(again.status.success(), "{said}");
    for h in ["Pi    ", "OpenCode", "Claude Code", "Codex"] {
        assert!(
            said.lines()
                .any(|l| l.starts_with(&format!("  {h}")) && l.ends_with("(already set up)")),
            "{h}: {said}"
        );
    }
    assert!(!said.contains("[y/N]"), "{said}");
    assert!(said.ends_with("Tiles is installed.\n"), "{said}");
    assert_eq!(log(&root).matches("mcp add").count(), before);

    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(!doctor.contains("run tiles setup"), "{doctor}");

    let verbose = text(&tiles(&root, &["setup", "--dry-run", "--verbose"], None));
    assert!(
        verbose.contains(&format!("      {}", root.join("path/claude").display())),
        "{verbose}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-074: every run here has an Omni URL with no key, a login that is there
/// and cannot be used, so `tiles install` and `tiles setup` set the harnesses
/// up to ask, over a file that asks, one that does not, and none.
#[test]
fn a_half_set_omni_login_installs_to_ask() {
    let root = machine("half-set");
    let opencode = root.join("home/.config/opencode/config.json");
    let codex = root.join("home/.codex/config.toml");
    let mut asks = serde_json::json!({
        "tiles_chart": "ask",
        "tiles_theme": "ask",
        "tiles_omni_topics": "ask",
        "tiles_omni_fields": "ask",
    });
    for key in pane_keys() {
        asks[key] = "ask".into();
    }
    let config = || -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(&opencode).unwrap()).unwrap()
    };
    let check = |step: &str| {
        assert_eq!(config()["permission"], asks, "{step}");
        let config = std::fs::read_to_string(&codex).unwrap();
        assert!(
            config.contains("default_tools_approval_mode = \"prompt\""),
            "{step}: {config}"
        );
    };
    let install = |step: &str| {
        let outs = ["opencode", "codex"].map(|h| tiles(&root, &["install", h], None));
        check(step);
        for out in outs {
            assert!(out.status.success(), "{}", text(&out));
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(
                said.contains("TILES_OMNI_URL is set but not TILES_OMNI_API_KEY")
                    && said.contains("ask before each call"),
                "{said}"
            );
            assert!(!said.contains("acme"), "{said}");
        }
    };
    install("none");
    install("over files that ask");
    let mut unasked = config();
    unasked["permission"] = serde_json::json!({
        "tiles_chart": "allow",
        "tiles_theme": "allow",
    });
    std::fs::write(&opencode, unasked.to_string()).unwrap();
    install("over an OpenCode file that does not ask");
    let said = text(&tiles(&root, &["setup", "--yes"], None));
    assert!(
        said.contains("  OpenCode       (already set up)\n"),
        "{said}"
    );
    std::fs::write(&opencode, unasked.to_string()).unwrap();
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(
        doctor.contains("run tiles install opencode"),
        "doctor flags it meanwhile: {doctor}"
    );
    assert!(
        doctor.contains(
            "  setup: Tiles is not set up, or is out of date, for OpenCode; run tiles setup"
        ),
        "{doctor}"
    );
    let asking = std::fs::read_to_string(&codex).unwrap();
    std::fs::write(&codex, asking.replace("default_tools_approval_mode", "#")).unwrap();
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(
        doctor.contains("run tiles install codex"),
        "doctor flags Codex too: {doctor}"
    );
    let said = text(&tiles(&root, &["setup", "--yes"], None));
    assert!(said.contains("  OpenCode       (configured)\n"), "{said}");
    check("setup");
    let _ = std::fs::remove_dir_all(&root);
}

/// A URL that is not text is set: half a login alone, and one that is no Omni
/// URL beside a key.
#[test]
fn a_url_that_is_not_text_installs_to_ask() {
    let root = machine("not-text");
    let url = OsStr::from_bytes(b"https://acme\xff.omniapp.co");
    for (vars, why) in [
        (
            &[("TILES_OMNI_URL", url)][..],
            "TILES_OMNI_URL is set but not TILES_OMNI_API_KEY",
        ),
        (
            &[
                ("TILES_OMNI_URL", url),
                ("TILES_OMNI_API_KEY", OsStr::new("made-up")),
            ][..],
            "the Omni URL is not text",
        ),
    ] {
        let out = tiles_with(&root, &["install", "opencode"], None, vars);
        let said = text(&out);
        assert!(out.status.success() && said.contains(why), "{said}");
        let config = root.join("home/.config/opencode/config.json");
        let config = std::fs::read_to_string(config).unwrap();
        assert!(!config.contains("\"allow\""), "{config}");
        assert!(config.contains("omni_topics"), "{config}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// An empty `XDG_CONFIG_HOME` or `CODEX_HOME` is unset, as the harnesses read
/// it: the file they read is the one that asks.
#[test]
fn an_empty_directory_variable_installs_under_home() {
    let root = machine("empty-dirs");
    let empty = OsStr::new("");
    let vars = [
        ("TILES_OMNI_URL", OsStr::new("https://acme.omniapp.co")),
        ("XDG_CONFIG_HOME", empty),
        ("CODEX_HOME", empty),
    ];
    for harness in ["opencode", "codex"] {
        let out = tiles_with(&root, &["install", harness], None, &vars);
        assert!(out.status.success(), "{}", text(&out));
    }
    let config = root.join("home/.config/opencode/config.json");
    assert!(std::fs::read_to_string(config).unwrap().contains("\"ask\""));
    let codex = std::fs::read_to_string(root.join("home/.codex/config.toml")).unwrap();
    assert!(
        codex.contains("default_tools_approval_mode = \"prompt\""),
        "{codex}"
    );
    for stray in ["opencode", "config.toml", "skills"] {
        assert!(
            !root.join(stray).exists(),
            "{stray} in the working directory"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// With no login, or a blank variable for one, nothing asks and nothing is
/// said. Not on macOS, where this asks the Keychain.
#[cfg(not(target_os = "macos"))]
#[test]
fn no_login_or_a_blank_one_installs_as_before() {
    let blank = OsStr::new(" ");
    for (n, vars) in [
        &[][..],
        &[("TILES_OMNI_API_KEY", blank)][..],
        &[("TILES_OMNI_URL", blank), ("OMNI_API_TOKEN", blank)][..],
    ]
    .into_iter()
    .enumerate()
    {
        let root = machine(&format!("blank-{n}"));
        let installed = || {
            let config = root.join("home/.config/opencode/config.json");
            let config = std::fs::read_to_string(config).unwrap();
            let codex = std::fs::read_to_string(root.join("home/.codex/config.toml")).unwrap();
            let read: serde_json::Value = serde_json::from_str(&config).unwrap();
            let panes = pane_keys();
            for (key, value) in read["permission"].as_object().unwrap() {
                let asks = panes.contains(key);
                assert_eq!(value, if asks { "ask" } else { "allow" }, "{config}");
            }
            assert!(!codex.contains("approval"), "{codex}");
        };
        let out = tiles_with(&root, &["setup", "--yes"], None, vars);
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        assert!(
            said.contains("  Omni           (not connected; optional, see tiles omni --help)\n"),
            "{said}"
        );
        installed();
        for harness in ["opencode", "codex"] {
            let out = tiles_with(&root, &["install", harness], None, vars);
            assert!(out.status.success(), "{}", text(&out));
            assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        }
        installed();
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A `tiles setup` after `OpenCode` 1.19.3, 1.19.5 or 1.19.6 first loaded the
/// `config.json` Tiles wrote, which adds `$schema` to it.
#[test]
fn opencodes_schema_key_reads_as_already_set_up() {
    let root = machine("schema-key");
    assert!(tiles(&root, &["setup"], Some("y\n")).status.success());
    let file = root.join("home/.config/opencode/config.json");
    let mut config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    config["$schema"] = serde_json::json!("https://opencode.ai/config.json");
    let loaded = serde_json::to_vec_pretty(&config).unwrap();
    std::fs::write(&file, &loaded).unwrap();

    let again = tiles(&root, &["setup"], None);
    let said = text(&again);
    assert!(again.status.success(), "{said}");
    assert!(
        said.contains("  OpenCode       (already set up)\n"),
        "{said}"
    );
    assert!(!said.contains("[y/N]"), "{said}");
    assert_eq!(std::fs::read(&file).unwrap(), loaded, "setup left the file");
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(!doctor.contains("run tiles setup"), "{doctor}");

    let install = tiles(&root, &["install", "opencode"], None);
    assert!(install.status.success(), "{}", text(&install));

    // The key does not make the user's own settings ours.
    let mine = br#"{"$schema":"https://opencode.ai/config.json","theme":"mine"}"#;
    std::fs::write(&file, mine).unwrap();
    let said = text(&tiles(&root, &["setup"], None));
    assert!(
        said.contains(
            "  OpenCode       (left as it is: OpenCode's config.json holds settings of yours"
        ),
        "{said}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), mine);
    let _ = std::fs::remove_dir_all(&root);
}

/// A `config.json` of the user's own, after `OpenCode` loaded it and added
/// `$schema`: only its keys are ones Tiles also writes.
#[test]
fn a_users_config_with_opencodes_schema_key_is_refused() {
    let root = machine("schema-key-users");
    let file = root.join("home/.config/opencode/config.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mine = br#"{"$schema":"https://opencode.ai/config.json","permission":{"bash":"ask"},"instructions":["~/rules.md"]}"#;
    std::fs::write(&file, mine).unwrap();

    let said = text(&tiles(&root, &["setup", "--yes"], None));
    assert!(
        said.contains(
            "  OpenCode       (left as it is: OpenCode's config.json holds settings of yours"
        ),
        "{said}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), mine, "setup left the file");

    let install = tiles(&root, &["install", "opencode"], None);
    let said = text(&install);
    assert!(!install.status.success(), "{said}");
    assert!(
        said.contains("OpenCode's config.json holds settings of yours"),
        "{said}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), mine, "install left the file");
    let _ = std::fs::remove_dir_all(&root);
}

/// A `deny` the user set on a Tiles tool of a `config.json` `OpenCode` loaded,
/// which an install at `allow` would widen.
#[test]
fn an_approval_value_of_the_users_is_refused() {
    let root = machine("users-deny");
    assert!(tiles(&root, &["setup"], Some("y\n")).status.success());
    let file = root.join("home/.config/opencode/config.json");
    let mut config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    config["$schema"] = serde_json::json!("https://opencode.ai/config.json");
    config["permission"]["tiles_chart"] = serde_json::json!("deny");
    let mine = serde_json::to_vec(&config).unwrap();
    std::fs::write(&file, &mine).unwrap();

    let said = text(&tiles(&root, &["setup", "--yes"], None));
    assert!(
        said.contains(
            "  OpenCode       (left as it is: OpenCode's config.json holds settings of yours"
        ),
        "{said}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), mine, "setup left the file");

    let install = tiles(&root, &["install", "opencode"], None);
    assert!(!install.status.success(), "{}", text(&install));
    assert_eq!(std::fs::read(&file).unwrap(), mine, "install left the file");
    let _ = std::fs::remove_dir_all(&root);
}

/// What `claude mcp get tiles` prints of a server for `/old/tiles` kept in
/// `scope`'s config.
fn old_server(scope: &str) -> String {
    format!(
        "tiles:\n  Scope: {scope}\n  Type: stdio\n  Command: /old/tiles\n  Args: mcp\n  Environment:\n    TILES_DRAW=text\n"
    )
}

#[test]
fn a_user_scope_claude_server_for_another_tiles_is_replaced_after_the_question() {
    let root = machine("claude-other");
    let has = root.join("claude-has-tiles");
    std::fs::write(
        &has,
        old_server("User config (available in all your projects)"),
    )
    .unwrap();
    let out = tiles(&root, &["setup"], Some("n\n"));
    let said = text(&out);
    assert!(
        said.contains(
            "  Claude Code    (set up with another tiles, /old/tiles; Tiles will replace it)\n"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "  Claude Code    (you answered no; set up with another tiles, /old/tiles: run claude mcp remove tiles --scope user, then tiles setup)\n"
        ),
        "{said}"
    );
    assert!(said.contains("Nothing changed."), "{said}");
    assert!(!log(&root).contains("claude mcp remove"), "{}", log(&root));
    assert!(!log(&root).contains("claude mcp add"), "{}", log(&root));

    let out = tiles(&root, &["setup"], Some("y\n"));
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains(
            "  Claude Code    (configured; it was set up with another tiles, /old/tiles)\n"
        ),
        "{said}"
    );
    let log = log(&root);
    let ran: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("claude mcp remove") || l.starts_with("claude mcp add"))
        .collect();
    assert_eq!(
        ran,
        [
            "claude mcp remove tiles --scope user",
            &format!("claude mcp add --scope user tiles -e TILES_DRAW=text -- {TILES} mcp"),
        ]
    );
    let again = text(&tiles(&root, &["setup"], None));
    assert!(
        again.contains("  Claude Code    (already set up)\n"),
        "{again}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_project_scope_claude_server_is_named_and_left() {
    let root = machine("claude-project");
    let server = old_server("Project config (shared via .mcp.json)");
    std::fs::write(root.join("claude-has-tiles"), &server).unwrap();
    let out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains(
            "  Claude Code    (left as it is: set up with another tiles, /old/tiles, in Claude Code's project config; Tiles leaves it: run claude mcp remove tiles --scope project, then tiles setup)\n"
        ),
        "{said}"
    );
    assert!(!log(&root).contains("claude mcp add"), "{}", log(&root));
    assert!(!log(&root).contains("claude mcp remove"), "{}", log(&root));
    assert_eq!(
        std::fs::read_to_string(root.join("claude-has-tiles")).unwrap(),
        server
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_remove_leaves_claude_code_as_it_was() {
    let root = machine("claude-remove-fails");
    let server = old_server("User config (available in all your projects)");
    std::fs::write(root.join("claude-has-tiles"), &server).unwrap();
    std::fs::write(root.join("claude-remove-fails"), "").unwrap();
    let out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains(
            "  Claude Code    (failed: claude exited with exit status: 1: cannot write the config; Claude Code keeps its old tiles server: run claude mcp remove tiles --scope user, then tiles setup)\n"
        ),
        "{said}"
    );
    assert!(log(&root).contains("claude mcp remove"), "{}", log(&root));
    assert!(!log(&root).contains("claude mcp add"), "{}", log(&root));
    assert_eq!(
        std::fs::read_to_string(root.join("claude-has-tiles")).unwrap(),
        server
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_harness_that_prints_pages_of_stderr_leaves_the_fix_on_its_line() {
    let root = machine("claude-remove-long");
    let server = old_server("User config (available in all your projects)");
    std::fs::write(root.join("claude-has-tiles"), &server).unwrap();
    std::fs::write(root.join("claude-remove-fails"), "x".repeat(20_000)).unwrap();
    let out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    let row = said
        .lines()
        .find(|l| l.starts_with("  Claude Code    (failed: "))
        .unwrap_or_else(|| panic!("{said}"));
    assert!(
        row.ends_with(
            "…; Claude Code keeps its old tiles server: run claude mcp remove tiles --scope user, then tiles setup)"
        ),
        "{row}"
    );
    assert!(row.chars().count() < 500, "{row}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn yes_answers_for_a_script() {
    let root = machine("scripted");
    let out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(!said.contains("[y/N]"), "{said}");
    assert_eq!(installed(&root).len(), 6, "{said}");
    let bad = tiles(&root, &["setup", "--now"], None);
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn doctor_reads_claude_codes_config_and_starts_no_server() {
    let root = machine("doctor-claude");
    let doctor = |config: Option<&str>| {
        let file = root.join("home/.claude.json");
        match config {
            Some(text) => std::fs::write(&file, text).unwrap(),
            None => {
                let _ = std::fs::remove_file(&file);
            }
        }
        let said = text(&tiles(&root, &["doctor"], None));
        said.lines()
            .filter(|l| l.starts_with("  setup: "))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let without_claude = [
        "  setup: Tiles is not set up, or is out of date, for Pi, OpenCode and Codex; run tiles setup",
    ];
    assert_eq!(
        doctor(None),
        without_claude,
        "no file: nothing said of Claude Code"
    );
    assert_eq!(
        doctor(Some("[]")),
        without_claude,
        "another shape: nothing said"
    );
    assert_eq!(
        doctor(Some(r#"{"mcpServers":{"other":{"command":"x"}}}"#)),
        [
            "  setup: Tiles is not set up, or is out of date, for Pi, OpenCode, Claude Code and Codex; run tiles setup"
        ]
    );
    assert_eq!(
        doctor(Some(
            r#"{"mcpServers":{"tiles":{"type":"stdio","command":"/old/tiles","args":["mcp"],"env":{"TILES_DRAW":"text"}}}}"#
        )),
        [
            without_claude[0],
            "  setup: Claude Code is set up with another tiles, /old/tiles; run tiles setup to replace it",
        ]
    );
    let this = format!(
        r#"{{"mcpServers":{{"tiles":{{"type":"stdio","command":"{TILES}","args":["mcp"],"env":{{"TILES_DRAW":"text"}}}}}}}}"#
    );
    assert_eq!(doctor(Some(&this)), without_claude, "this tiles is set up");
    assert!(!log(&root).contains("claude mcp"), "{}", log(&root));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_older_tiles_ahead_on_path_is_named_and_without_a_terminal_left_with_its_mv() {
    let root = machine("old-copy");
    for d in ["old", "new"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let old = root.join("old/tiles");
    script(&old, "echo 'tiles 0.1.2 (intent schema 1)'");
    std::os::unix::fs::symlink(TILES, root.join("new/tiles")).unwrap();
    // A file that cannot run, first on PATH, is not the one a terminal runs.
    std::fs::create_dir_all(root.join("plain")).unwrap();
    std::fs::write(root.join("plain/tiles"), "notes\n").unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(root.join("new/tiles"))
            .args(args)
            .env_clear()
            .env("HOME", root.join("home"))
            .env(
                "PATH",
                format!(
                    "{}:{}:{}:{}:/usr/bin:/bin",
                    root.join("plain").display(),
                    root.join("old").display(),
                    root.join("new").display(),
                    root.join("path").display()
                ),
            )
            .env("TILES_CONFIG_DIR", root.join("config"))
            .env("TILES_STATE_DIR", root.join("config"))
            .env("TILES_UPDATE_CHECK", "off")
            .env("TILES_DISPLAYS", "off")
            .env("TERM_PROGRAM", "WarpTerminal")
            .current_dir(&root)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        text(&out)
    };
    let aside = root.join("old/tiles-0.1.2-old");
    let mv = format!("mv -n {} {}", old.display(), aside.display());
    let setup = run(&["setup"]);
    assert!(
        setup.contains(&format!(
            "  Other tiles    ({}, version 0.1.2, comes first on PATH, so a terminal runs it; run: {mv}; then open a new terminal tab)\n",
            old.display()
        )),
        "{setup}"
    );
    assert!(
        setup.contains("  Tiles on PATH  (already set up)\n"),
        "{setup}"
    );
    assert!(!setup.contains("Tiles will move"), "{setup}");
    assert!(!setup.contains("? [y/N] y"), "{setup}");
    assert!(old.exists() && !aside.exists(), "moved without a terminal");
    assert!(
        setup.ends_with(
            "Nothing changed. See the Other tiles line, then run tiles setup again to set Tiles up, or tiles install <tool> for one coding tool.\n"
        ),
        "{setup}"
    );
    let doctor = run(&["doctor"]);
    assert!(
        doctor.lines().nth(1).is_some_and(|l| l
            .starts_with(&format!("  tiles: {}, version 0.1.2", old.display()))
            && l.ends_with(&format!(
                "; to leave one, run: {mv}; then open a new terminal tab"
            ))),
        "{doctor}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-127: on an `OpenCode` launcher a fresh `tiles setup` writes no
/// `config.json`, so its own `tiles check` prints no `opencode install` line
/// and fails nothing for `OpenCode`, and a second setup still changes nothing.
#[test]
fn a_fresh_setup_on_the_opencode_launcher_passes_its_own_check() {
    let root = machine("launcher");
    // The launcher 2.4.4's own flag line and version answer.
    script(
        &root.join("path/opencode"),
        "case \"$1\" in\n  --help) echo '  --standalone           Run with a private server instead of the background service' ;;\n  --version) echo 'opencode v2.4.4' ;;\nesac",
    );
    for h in ["pi", "claude", "codex"] {
        std::fs::remove_file(root.join("path").join(h)).unwrap();
    }
    let out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains(
            "  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)\n"
        ),
        "{said}"
    );
    assert!(said.ends_with("Tiles is installed.\n"), "{said}");
    assert_eq!(installed(&root), Vec::<&str>::new());

    let check = text(&tiles(&root, &["check"], None));
    assert!(
        !check.lines().any(|l| l.contains("opencode install")),
        "{check}"
    );
    assert!(
        !check.lines().any(|l| l.starts_with("fail opencode")),
        "{check}"
    );

    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(!doctor.contains("  setup: "), "{doctor}");
    let again = text(&tiles(&root, &["setup"], None));
    assert!(!again.contains("[y/N]"), "{again}");
    assert_eq!(installed(&root), Vec::<&str>::new());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn check_reads_commented_opencode_config_json() {
    let root = machine("check-opencode-jsonc");
    let config_file = root.join("home/.config/opencode/config.json");
    std::fs::create_dir_all(config_file.parent().unwrap()).unwrap();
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
    std::fs::write(&config_file, commented).unwrap();

    // Stub launcher OpenCode (ADR-029): --help lists --standalone, --version
    // prints opencode v2.0.32; an installed tiles server fails opencode install.
    script(
        &root.join("path/opencode"),
        "case \"$1\" in\n  --help) echo '  --standalone  Run with a private server instead of the background service' ;;\n  --version) echo 'opencode v2.0.32' ;;\nesac",
    );
    let launcher_out = tiles(&root, &["check"], None);
    let launcher_said = text(&launcher_out);
    assert!(!launcher_out.status.success(), "{launcher_said}");
    assert!(
        launcher_said.lines().any(|l| l.starts_with(&format!(
            "fail opencode install: {} also holds a tiles server, and which of the two this OpenCode keeps is not tested yet;",
            config_file.display()
        ))),
        "{launcher_said}"
    );

    // Stub public sst/opencode CLI: opencode install passes.
    script(
        &root.join("path/opencode"),
        "case \"$1\" in\n  --help) echo 'Commands: opencode [project]' ;;\n  --version) echo '1.19.5' ;;\nesac",
    );
    let public_out = tiles(&root, &["check"], None);
    let public_said = text(&public_out);
    assert!(
        public_said.lines().any(|l| l == format!(
            "pass opencode install: {} also holds a tiles server; tiles run's own takes over in its sessions",
            config_file.display()
        )),
        "{public_said}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

fn launcher_machine(name: &str) -> (PathBuf, PathBuf) {
    let root = machine(name);
    script(
        &root.join("path/opencode"),
        "case \"$1\" in\n  --help) echo '  --standalone           Run with a private server instead of the background service' ;;\n  --version) echo 'opencode v2.5.1' ;;\nesac",
    );
    for h in ["pi", "claude", "codex"] {
        std::fs::remove_file(root.join("path").join(h)).unwrap();
    }
    let config_file = root.join("home/.config/opencode/config.json");
    (root, config_file)
}

#[test]
fn opencode_launcher_setup_moves_aside_an_old_install_config_and_check_passes() {
    let (root, config_file) = launcher_machine("launcher-clean-alone");

    // Produce a real earlier Tiles install's config.json.
    let installed_out = tiles(&root, &["install", "opencode"], None);
    assert!(installed_out.status.success(), "{}", text(&installed_out));
    let original = std::fs::read(&config_file).unwrap();

    // Before setup cleanup, tiles check fails opencode install.
    let before = text(&tiles(&root, &["check"], None));
    assert!(
        before
            .lines()
            .any(|l| l.starts_with("fail opencode install:")),
        "{before}"
    );

    // Pre-existing config.json.aside must never be overwritten.
    let aside1 = config_file.with_extension("json.aside");
    std::fs::write(&aside1, b"existing aside").unwrap();

    // Interactive setup (same path as the installer's setup run) cleans it up
    // under the single confirmation question.
    let aside2 = config_file.with_extension("json.aside-2");
    let setup_out = tiles(&root, &["setup"], Some("y\n"));
    let said = text(&setup_out);
    assert!(setup_out.status.success(), "{said}");
    assert!(
        said.contains(&format!(
            "  OpenCode       ({} holds a tiles server from an earlier install; Tiles will move it aside)\n",
            config_file.display()
        )),
        "{said}"
    );
    assert!(said.contains("Set up Tiles for OpenCode? [y/N] "), "{said}");
    assert!(
        said.contains(&format!(
            "  OpenCode       (moved {} aside, to {}, as it held only an old tiles server; nothing to install: ",
            config_file.display(),
            aside2.display(),
        )),
        "{said}"
    );
    assert!(
        !config_file.exists(),
        "old install config should be moved aside"
    );
    assert_eq!(std::fs::read(&aside1).unwrap(), b"existing aside");
    assert_eq!(std::fs::read(&aside2).unwrap(), original);

    // After cleanup, tiles check passes OpenCode with no opencode install line.
    let after = text(&tiles(&root, &["check"], None));
    assert!(
        !after.lines().any(|l| l.contains("opencode install")),
        "{after}"
    );
    assert!(
        !after.lines().any(|l| l.starts_with("fail opencode")),
        "{after}"
    );

    // Second setup asks nothing and changes nothing; doctor gives no setup hint.
    let again = text(&tiles(&root, &["setup"], None));
    assert!(!again.contains("[y/N]"), "{again}");
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(!doctor.contains("  setup: "), "{doctor}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn opencode_launcher_setup_removes_only_tiles_entry_keeping_user_settings_byte_for_byte() {
    let (root, config_file) = launcher_machine("launcher-clean-mixed");
    std::fs::create_dir_all(config_file.parent().unwrap()).unwrap();
    let original = "{\n\
  // User comment stays\n\
  \"theme\": \"catppuccin\",\n\
  \"mcp\": {\n\
    \"github\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"npx\", \"mcp-github\"]\n\
    },\n\
    \"tiles\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"/Users/alice/.local/bin/tiles\", \"mcp\"],\n\
      \"environment\": { \"TILES_DRAW\": \"text\" },\n\
      \"enabled\": true\n\
    }\n\
  },\n\
  \"model\": \"claude-sonnet\"\n\
}\n";
    let expected = "{\n\
  // User comment stays\n\
  \"theme\": \"catppuccin\",\n\
  \"mcp\": {\n\
    \"github\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"npx\", \"mcp-github\"]\n\
    }\n\
  },\n\
  \"model\": \"claude-sonnet\"\n\
}\n";
    std::fs::write(&config_file, original).unwrap();

    let before = text(&tiles(&root, &["check"], None));
    assert!(
        before
            .lines()
            .any(|l| l.starts_with("fail opencode install:")),
        "{before}"
    );

    // Pre-existing config.json.bak must never be overwritten.
    let bak1 = config_file.with_extension("json.bak");
    let bak2 = config_file.with_extension("json.bak-2");
    std::fs::write(&bak1, b"earlier backup").unwrap();

    // Dry run names the removal-with-copy plan and changes nothing.
    let dry_out = tiles(&root, &["setup", "--dry-run"], None);
    let dry_said = text(&dry_out);
    assert!(dry_out.status.success(), "{dry_said}");
    assert!(
        dry_said.contains(&format!(
            "  OpenCode       ({} holds a tiles server from an earlier install; Tiles would remove it, keeping a copy beside it)\n",
            config_file.display()
        )),
        "{dry_said}"
    );
    assert_eq!(std::fs::read_to_string(&config_file).unwrap(), original);
    assert!(!bak2.exists(), "dry run should not write a backup");

    let setup_out = tiles(&root, &["setup", "--yes"], None);
    let said = text(&setup_out);
    assert!(setup_out.status.success(), "{said}");
    assert!(
        said.contains(&format!(
            "  OpenCode       (removed the old tiles server from {}, a copy is at {}; nothing to install: ",
            config_file.display(),
            bak2.display(),
        )),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(&config_file).unwrap(), expected);
    assert_eq!(std::fs::read(&bak1).unwrap(), b"earlier backup");
    assert_eq!(std::fs::read_to_string(&bak2).unwrap(), original);

    let after = text(&tiles(&root, &["check"], None));
    assert!(
        !after.lines().any(|l| l.contains("opencode install")),
        "{after}"
    );
    assert!(
        !after.lines().any(|l| l.starts_with("fail opencode")),
        "{after}"
    );

    let again = text(&tiles(&root, &["setup"], None));
    assert!(!again.contains("[y/N]"), "{again}");
    assert_eq!(std::fs::read_to_string(&config_file).unwrap(), expected);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn opencode_launcher_setup_leaves_unparseable_or_custom_config_alone() {
    for (name, raw) in [
        ("unparseable", b"{\"mcp\": {\"tiles\": {}".as_slice()),
        (
            "custom-server",
            br#"{"mcp":{"tiles":{"type":"local","command":["/usr/local/bin/custom-server","mcp"],"enabled":true}}}"#,
        ),
    ] {
        let (root, config_file) = launcher_machine(&format!("launcher-leave-{name}"));
        std::fs::create_dir_all(config_file.parent().unwrap()).unwrap();
        std::fs::write(&config_file, raw).unwrap();

        let setup_out = tiles(&root, &["setup", "--yes"], None);
        let said = text(&setup_out);
        assert!(setup_out.status.success(), "{name}: {said}");
        let aside = config_file.with_extension("json.aside");
        assert!(
            said.contains(&format!(
                "  OpenCode       (left as it is: a launcher with a background service, and {} holds a tiles server from an earlier install, which tiles setup no longer writes for a launcher; run: mv -n {} {})\n",
                config_file.display(),
                config_file.display(),
                aside.display(),
            )),
            "{name}: {said}"
        );
        assert_eq!(std::fs::read(&config_file).unwrap(), raw, "{name}");
        assert!(!aside.exists(), "{name}: should not create .aside");
        assert!(
            !config_file.with_extension("json.bak").exists(),
            "{name}: should not create .bak"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Every file under `dir`, at any depth.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// `tiles setup --verbose` lists each file a step changes, as `tiles setup
/// --help` says: what a dry run lists on a machine with the four harnesses
/// and nothing set up, here with a half-set Omni login, is the golden text
/// `tests/words/setup-dry-run-verbose.txt`, with the scratch folder as
/// `<scratch>`. With that login and, off macOS, with none, every file the run with
/// `--yes` then adds under `HOME`, by Tiles or by a harness's own `mcp add`
/// (Claude Code's `.claude.json` and Codex's `config.toml` among them), ends a
/// line of that list.
/// `TILES_BLESS=1 cargo test -p tiles-cli --test setup` rewrites the text.
#[test]
fn a_verbose_dry_run_lists_each_file_a_step_changes() {
    const GOLDEN: &str = "tests/words/setup-dry-run-verbose.txt";
    let half = [("TILES_OMNI_URL", OsStr::new("https://acme.omniapp.co"))];
    let passes = [("verbose-files", &half[..]), ("verbose-files-no-omni", &[])];
    // With no login, setup asks the Keychain on macOS, which may hold the
    // user's own.
    let passes = passes
        .into_iter()
        .filter(|(_, vars)| !vars.is_empty() || !cfg!(target_os = "macos"));
    for (name, vars) in passes {
        let root = machine(name);
        let dry = tiles_with(&root, &["setup", "--dry-run", "--verbose"], None, vars);
        assert!(dry.status.success(), "{}", text(&dry));
        let listed = String::from_utf8_lossy(&dry.stdout).into_owned();
        if !vars.is_empty() {
            let scratch = root.display().to_string();
            let said = format!(
                "# What tiles setup --dry-run --verbose lists on a machine with nothing set up.\n\
                 # Written by crates/tiles-cli/tests/setup.rs; scripts/check-words.py lints each line.\n\n{}",
                listed
                    .replace(TILES, "<tiles>")
                    .replace(&scratch, "<scratch>")
                    .replace(tiles_intent::TILES_VERSION, "<version>")
            );
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
            if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
                std::fs::write(&path, &said).unwrap();
            } else {
                let golden = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    golden == said,
                    "{GOLDEN} differs from what tiles setup lists; run TILES_BLESS=1 cargo test -p tiles-cli --test setup \
                     for a change you meant:\n--- golden\n{golden}\n--- now\n{said}"
                );
            }
        }

        let before = files_under(&root.join("home"));
        let out = tiles_with(&root, &["setup", "--yes"], None, vars);
        assert!(out.status.success(), "{}", text(&out));
        let written: Vec<PathBuf> = files_under(&root.join("home"))
            .into_iter()
            .filter(|f| !before.contains(f))
            .collect();
        assert!(written.len() >= 4, "{written:?}");
        for file in written {
            assert!(
                listed.contains(&format!(" {}\n", file.display())),
                "{name}: {} was written but not listed:\n{listed}",
                file.display()
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
