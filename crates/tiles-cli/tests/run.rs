//! `tiles run --dry-run claude` with a `--settings` of the user's own
//! (ADR-028): Claude Code takes one `--settings`, so the launch names only
//! the file Tiles writes, with the user's settings and Tiles' deny rules
//! merged, and the dry run prints its contents. A value that cannot be read
//! or parsed refuses the launch with one line naming it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn dry_run(dir: &Path, args: &[&str]) -> Output {
    Command::new(TILES)
        .args(["run", "--dry-run", "--terminal", "warp", "claude"])
        .env("TILES_DISPLAYS", "off")
        .args(args)
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env_remove("TILES_OMNI_URL")
        .env_remove("TILES_OMNI_API_KEY")
        .env_remove("TILES_OMNI_MODEL_ID")
        .env_remove("OMNI_BASE_URL")
        .env_remove("OMNI_API_TOKEN")
        .env_remove("TILES_DRAW")
        .output()
        .unwrap()
}

/// The tools every server lists, data source or none: the pane's only in a
/// build that has it (ADR-073).
fn own_tools() -> Vec<&'static str> {
    let mut tools = vec!["chart", "theme"];
    tools.extend(tiles_mcp::PANE_TOOLS);
    tools
}

fn text_of(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The launch's arguments and the settings file's contents, from the dry
/// run's `arg:` and `file:` lines.
fn planned(out: &Output) -> (Vec<String>, serde_json::Value) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let args = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("  arg: "))
        .map(str::to_string)
        .collect();
    let files: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("  file: "))
        .collect();
    assert_eq!(files.len(), 1, "{stdout}");
    let (path, json) = files[0].split_once(" = ").unwrap();
    assert!(path.ends_with("/claude-settings.json"), "{path}");
    (args, serde_json::from_str(json).unwrap())
}

#[test]
fn a_users_settings_file_or_json_is_merged_and_passed_once() {
    let dir = std::env::temp_dir().join(format!("tiles-run-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache").display().to_string();
    let read_rule = format!("Read(/{cache}/**)");
    let bash_rule = format!("Bash(*{cache}*)");

    let mine = dir.join("mine.json");
    std::fs::write(
        &mine,
        r#"{"permissions":{"deny":["Read(//secret/**)"],"allow":["Bash(ls *)"]},"model":"fast"}"#,
    )
    .unwrap();
    let out = dry_run(&dir, &["-p", "hi", "--settings", mine.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text_of(&out));
    let (args, settings) = planned(&out);
    assert_eq!(args[..2], ["-p", "hi"]);
    assert_eq!(
        args.iter().filter(|a| *a == "--settings").count(),
        1,
        "{args:?}"
    );
    assert!(
        !args.contains(&mine.to_str().unwrap().to_string()),
        "{args:?}"
    );
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    assert_eq!(deny[0], "Read(//secret/**)", "the user's rules come first");
    assert!(deny.contains(&serde_json::json!(read_rule)), "{deny:?}");
    assert!(deny.contains(&serde_json::json!(bash_rule)), "{deny:?}");
    assert_eq!(
        settings["permissions"]["allow"],
        serde_json::json!(["Bash(ls *)"])
    );
    assert_eq!(settings["model"], "fast");
    assert!(settings.get("sandbox").is_none(), "{settings}");

    let inline = format!(r#"{{"permissions":{{"deny":["{read_rule}"]}},"theme":"light"}}"#);
    let out = dry_run(&dir, &["--settings", &inline]);
    assert!(out.status.success(), "{}", text_of(&out));
    let (args, settings) = planned(&out);
    assert_eq!(args.iter().filter(|a| *a == "--settings").count(), 1);
    assert!(!args.contains(&inline), "{args:?}");
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    assert_eq!(
        deny.iter()
            .filter(|r| **r == serde_json::json!(read_rule))
            .count(),
        1,
        "a rule the user already has is not added again: {deny:?}"
    );
    assert_eq!(settings["theme"], "light");

    let plain = dry_run(&dir, &[]);
    assert!(plain.status.success(), "{}", text_of(&plain));
    let (_, settings) = planned(&plain);
    assert_eq!(
        settings["permissions"]["deny"].as_array().unwrap()[..2],
        [serde_json::json!(read_rule), serde_json::json!(bash_rule)]
    );

    let missing = dir.join("none.json");
    let out = dry_run(&dir, &["--settings", missing.to_str().unwrap()]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(
        err.starts_with(&format!(
            "tiles: cannot read --settings {}: ",
            missing.display()
        )),
        "{err}"
    );
    let out = dry_run(&dir, &["--settings", "{oops"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("tiles: cannot parse --settings {oops: "),
        "{err}"
    );
    assert_eq!(err.lines().count(), 1, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_settings_file_is_shown_whole() {
    let dir = std::env::temp_dir().join(format!("tiles-run-long-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let allow: Vec<String> = (0..300).map(|i| format!("Bash(tool-{i:03} *)")).collect();
    let mine = dir.join("mine.json");
    let settings = serde_json::json!({ "permissions": { "allow": allow } });
    let text = settings.to_string();
    assert!(text.len() > 4000, "{} characters", text.len());
    std::fs::write(&mine, &text).unwrap();
    let out = dry_run(&dir, &["--settings", mine.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text_of(&out));
    let (_, shown) = planned(&out);
    assert_eq!(
        shown["permissions"]["allow"],
        settings["permissions"]["allow"]
    );
    let cache = dir.join("cache").display().to_string();
    assert_eq!(
        shown["permissions"]["deny"].as_array().unwrap()[..2],
        [
            serde_json::json!(format!("Read(/{cache}/**)")),
            serde_json::json!(format!("Bash(*{cache}*)")),
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR-032: a dry run prints the plan it always did on stdout; a Claude
/// Code of another minor version than Tiles was proved on adds one line on
/// stderr, and one whose version cannot be read adds nothing.
#[test]
fn a_dry_run_names_an_unproved_harness_version_and_nothing_else() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-run-version-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let claude = dir.join("bin/claude");
    let run = |answer: &str| {
        std::fs::write(&claude, format!("#!/bin/sh\n{answer}\n")).unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(TILES)
            .args(["run", "--dry-run", "--terminal", "warp", "claude"])
            .env("TILES_DISPLAYS", "off")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", dir.join("bin").display()),
            )
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_CONFIG_DIR", dir.join("config"))
            .env_remove("TILES_OMNI_URL")
            .env_remove("TILES_OMNI_API_KEY")
            .env_remove("TILES_OMNI_MODEL_ID")
            .env_remove("OMNI_BASE_URL")
            .env_remove("OMNI_API_TOKEN")
            .env_remove("TILES_DRAW")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", text_of(&out));
        // The add-ons directory, the session token and the process id
        // `tiles run` names itself by change per run.
        let blank = |text: &str, after: &str, keep: fn(char) -> bool| {
            text.split(after)
                .enumerate()
                .map(|(i, part)| {
                    if i == 0 {
                        part.to_string()
                    } else {
                        part.trim_start_matches(keep).to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(&format!("{after}N"))
        };
        let plan: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| blank(l, "/run/", |c| c.is_ascii_digit()))
            .map(|l| blank(&l, "TILES_SESSION\":\"", |c| c.is_ascii_hexdigit()))
            .map(|l| blank(&l, "TILES_SESSION=", |c| c.is_ascii_hexdigit()))
            .map(|l| blank(&l, "TILES_RUN_PID\":\"", |c| c.is_ascii_digit()))
            .collect();
        (plan, String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (proved, said) = run("echo '2.1.354 (Claude Code)'");
    assert_eq!(said, "");
    assert!(proved.iter().any(|l| l == "program: claude"), "{proved:?}");
    let (newer, said) = run("echo '2.2.0 (Claude Code)'");
    assert_eq!(newer, proved);
    assert_eq!(
        said,
        "Tiles was proved on Claude Code 2.1.354, and this is 2.2.0; if a card misdraws, run tiles check\n"
    );
    let (unread, said) = run("exit 1");
    assert_eq!(unread, proved);
    assert_eq!(said, "");
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR-032: a harness that clears the screen on start wipes the line
/// printed before it, so `tiles run` prints the same line again once the
/// harness exits.
#[test]
fn the_version_line_shows_again_after_the_harness_exits() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-run-after-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let claude = dir.join("bin/claude");
    std::fs::write(
        &claude,
        "#!/bin/sh\ncase \"$1\" in --version) echo '2.2.0 (Claude Code)' ;; *) echo harness ran >&2 ;; esac\n",
    )
    .unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(TILES)
        .args(["run", "--terminal", "warp", "claude"])
        .env("TILES_DISPLAYS", "off")
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", dir.join("bin").display()),
        )
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env_remove("TILES_OMNI_URL")
        .env_remove("TILES_OMNI_API_KEY")
        .env_remove("TILES_OMNI_MODEL_ID")
        .env_remove("OMNI_BASE_URL")
        .env_remove("OMNI_API_TOKEN")
        .env_remove("TILES_DRAW")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text_of(&out));
    let line = "Tiles was proved on Claude Code 2.1.354, and this is 2.2.0; if a card misdraws, run tiles check";
    let said: Vec<String> = String::from_utf8_lossy(&out.stderr)
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(said, [line, "harness ran", line], "{said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR-013, ADR-071: `OMNI_BASE_URL` and `OMNI_API_TOKEN` count as Omni
/// configured, so `tiles run` withholds `--allowedTools` unless `--allow-omni`
/// is passed, and never prints the token.
#[test]
fn omni_cli_environment_variables_enable_omni_approvals_without_leaking_the_token() {
    const TOKEN: &str = "omni_planted_token_9Kx4pQ2mZ8";
    let dir = std::env::temp_dir().join(format!("tiles-run-omni-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run_with = |extra: &[&str]| {
        Command::new(TILES)
            .args(["run", "--dry-run", "--terminal", "warp"])
            .env("TILES_DISPLAYS", "off")
            .args(extra)
            .arg("claude")
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_CONFIG_DIR", dir.join("config"))
            .env_remove("TILES_OMNI_URL")
            .env_remove("TILES_OMNI_API_KEY")
            .env_remove("TILES_OMNI_MODEL_ID")
            .env("OMNI_BASE_URL", "https://cli.omniapp.co")
            .env("OMNI_API_TOKEN", TOKEN)
            .env_remove("TILES_DRAW")
            .output()
            .unwrap()
    };
    let out = run_with(&[]);
    let combined = text_of(&out);
    assert!(out.status.success(), "{combined}");
    assert!(!combined.contains(TOKEN), "{combined}");
    let (args, _) = planned(&out);
    assert!(
        !args.iter().any(|a| a == "--allowedTools"),
        "Omni configured must not pre-approve tools: {args:?}"
    );
    let allowed = run_with(&["--allow-omni"]);
    let combined = text_of(&allowed);
    assert!(allowed.status.success(), "{combined}");
    assert!(!combined.contains(TOKEN), "{combined}");
    let (args, _) = planned(&allowed);
    let tools = args
        .windows(2)
        .find_map(|w| (w[0] == "--allowedTools").then_some(w[1].as_str()))
        .unwrap_or_default();
    assert!(
        tools.contains("mcp__tiles__omni_topics") && tools.contains("mcp__tiles__omni_fields"),
        "{args:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

const PLANTED_TOKEN: &str = "omni_planted_token_9Kx4pQ2mZ8";
const PLANTED_MODEL: &str = "5b1f8c1e-6a0d-4d2c-9f3b-2c7e1a9d4b60";

/// A scratch `HOME` with an empty Claude Code settings folder, a project
/// folder and a cache.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tiles-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["home/.claude", "project/.claude", "other"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    root
}

/// `tiles` in `root`'s project, with no Omni variable of this machine's.
fn tiles_in(root: &Path) -> Command {
    let mut c = Command::new(TILES);
    c.env_clear()
        .env("HOME", root.join("home"))
        .env("PATH", "/usr/bin:/bin")
        .env("TILES_CACHE_DIR", root.join("cache"))
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .current_dir(root.join("project"));
    c
}

fn settings_env(names: &[&str]) -> String {
    let env: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .map(|n| {
            let value = match *n {
                "OMNI_BASE_URL" => "https://cli.omniapp.co",
                _ => PLANTED_TOKEN,
            };
            ((*n).to_string(), value.into())
        })
        .collect();
    serde_json::json!({ "model": "fast", "env": env }).to_string()
}

/// The tools the launch `c` plans to pre-approve and the variables it gives
/// the MCP server.
fn claude_plan(c: &mut Command) -> (Option<String>, serde_json::Map<String, serde_json::Value>) {
    claude_plan_of(&c.output().unwrap())
}

/// [`claude_plan`], of a dry run that ended with `out`.
fn claude_plan_of(out: &Output) -> (Option<String>, serde_json::Map<String, serde_json::Value>) {
    let said = text_of(out);
    assert!(out.status.success(), "{said}");
    assert!(!said.contains(PLANTED_TOKEN), "{said}");
    let (args, _) = planned(out);
    let after = |flag: &str| {
        args.windows(2)
            .find_map(|w| (w[0] == flag).then(|| w[1].clone()))
    };
    let config: serde_json::Value = serde_json::from_str(&after("--mcp-config").unwrap()).unwrap();
    let env = config["mcpServers"]["tiles"]["env"].as_object().unwrap();
    (after("--allowedTools"), env.clone())
}

const DRY_RUN: [&str; 5] = ["run", "--dry-run", "--terminal", "warp", "claude"];

// ADR-073: the openers read the terminal's own variables, and `--terminal`.
#[cfg(debug_assertions)]
#[test]
fn the_mcp_server_gets_the_terminals_own_variables() {
    let root = machine("opener-env");
    let (_, env) = claude_plan(
        tiles_in(&root)
            .env("TERM_PROGRAM", "WezTerm")
            .env("WEZTERM_PANE", "42")
            .args(DRY_RUN),
    );
    assert_eq!(env["TERM_PROGRAM"], "WezTerm");
    assert_eq!(env["WEZTERM_PANE"], "42");
    assert_eq!(env["TILES_TERMINAL"], "warp");
    assert!(!env.contains_key("HERDR_PANE_ID"));
    let _ = std::fs::remove_dir_all(&root);
}

/// `c` run to its end as [`Command::output`] runs it, with the id its
/// process had.
fn output_and_pid(c: &mut Command) -> (Output, u32) {
    let child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    (child.wait_with_output().unwrap(), pid)
}

// ADR-073: the server is told which process `tiles run` is, so its openers
// know the wrapper whatever the file of `tiles` is called; what another
// `tiles run` left in the environment is not passed on, and the harness is
// told nothing.
#[cfg(debug_assertions)]
#[test]
fn the_mcp_server_is_told_which_process_tiles_run_is() {
    let root = machine("wrapper-pid");
    let (out, pid) = output_and_pid(tiles_in(&root).env("TILES_RUN_PID", "1").args(DRY_RUN));
    let (_, env) = claude_plan_of(&out);
    assert_eq!(env["TILES_RUN_PID"], pid.to_string());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("  env: TILES_RUN_PID="),
        "the harness is told: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::too_many_lines)] // One machine, its settings rewritten case by case.
fn claude_settings_that_set_the_omni_login_leave_every_tool_to_ask() {
    let both = settings_env(&["OMNI_BASE_URL", "OMNI_API_TOKEN"]);
    let root = machine("settings-omni");
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
    // The chart tool's list, and with it the pane's tools in a build that
    // has the pane (ADR-203).
    let approved: String = std::iter::once("mcp__tiles__chart,mcp__tiles__theme".to_string())
        .chain(
            tiles_mcp::PANE_TOOLS
                .iter()
                .map(|t| format!(",mcp__tiles__{t}")),
        )
        .collect();
    assert_eq!(tools.as_deref(), Some(approved.as_str()));
    assert_eq!(env["TILES_RUN_OMNI"], "0");

    for file in [
        "home/.claude/settings.json",
        "project/.claude/settings.json",
        "project/.claude/settings.local.json",
    ] {
        std::fs::write(root.join(file), &both).unwrap();
        let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
        assert_eq!(tools, None, "{file}");
        assert_eq!(env["TILES_RUN_OMNI"], "1", "{file}");
        std::fs::remove_file(root.join(file)).unwrap();
    }

    std::fs::write(root.join("other/settings.json"), &both).unwrap();
    let (tools, _) = claude_plan(
        tiles_in(&root)
            .args(DRY_RUN)
            .env("CLAUDE_CONFIG_DIR", root.join("other")),
    );
    assert_eq!(tools, None, "CLAUDE_CONFIG_DIR");

    let (tools, _) = claude_plan(
        tiles_in(&root)
            .args(["run", "--dry-run", "--terminal", "warp"])
            .args(["--allow-omni", "claude"])
            .env("CLAUDE_CONFIG_DIR", root.join("other")),
    );
    assert!(tools.unwrap().contains("mcp__tiles__omni_topics"));

    let inline = r#"{"env":{"OMNI_BASE_URL":"https://cli.omniapp.co","OMNI_API_TOKEN":"x"}}"#;
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN).args(["--settings", inline]));
    assert!(tools.is_some(), "--settings is not looked at");
    assert_eq!(env["TILES_RUN_OMNI"], "0");

    std::fs::write(
        root.join("home/.claude/settings.json"),
        settings_env(&["OMNI_API_TOKEN"]),
    )
    .unwrap();
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
    assert_eq!(tools, None, "one name alone is half a login (ADR-074)");
    assert_eq!(env["TILES_RUN_OMNI"], "1");
    let said = text_of(&tiles_in(&root).args(DRY_RUN).output().unwrap());
    assert!(
        said.contains(". Claude Code's settings name OMNI_API_TOKEN. Tiles' tools")
            && said.contains("and !tiles doctor in the session shows the login"),
        "{said}"
    );
    let (tools, _) = claude_plan(
        tiles_in(&root)
            .args(DRY_RUN)
            .env("OMNI_BASE_URL", "https://cli.omniapp.co"),
    );
    assert_eq!(tools, None, "the shell sets the other name");
    let said = text_of(
        &tiles_in(&root)
            .args(DRY_RUN)
            .env("OMNI_BASE_URL", "https://cli.omniapp.co")
            .output()
            .unwrap(),
    );
    assert!(!said.contains("cannot be used"), "{said}");
    let malformed = || {
        let mut c = tiles_in(&root);
        c.args(DRY_RUN)
            .env("OMNI_BASE_URL", "http://cli.omniapp.co");
        text_of(&c.output().unwrap())
    };
    let said = malformed();
    assert!(
        said.contains("cannot be used"),
        "the settings leave the shell's URL: {said}"
    );
    assert!(
        !said.contains("Claude Code's settings name"),
        "the bad URL is the shell's: {said}"
    );

    std::fs::write(root.join("home/.claude/settings.json"), &both).unwrap();
    let said = malformed();
    assert!(
        !said.contains("cannot be used"),
        "the settings replace the shell's URL: {said}"
    );
    let mut bad_model = tiles_in(&root);
    bad_model.args(DRY_RUN).env("TILES_OMNI_MODEL_ID", "../x");
    let said = text_of(&bad_model.output().unwrap());
    assert!(
        said.contains("TILES_OMNI_MODEL_ID is not a model UUID")
            && !said.contains("Claude Code's settings name"),
        "the bad model id is the shell's: {said}"
    );
    let (tools, env) = claude_plan(
        tiles_in(&root)
            .args(DRY_RUN)
            .env("TILES_OMNI_URL", "https://tiles.omniapp.co"),
    );
    assert_eq!(tools, None, "half of Tiles' own pair is there (ADR-074)");
    assert_eq!(env["TILES_RUN_OMNI"], "1");
    std::fs::remove_file(root.join("home/.claude/settings.json")).unwrap();
    for url in ["http://cli.omniapp.co", " "] {
        let (tools, env) = claude_plan(
            tiles_in(&root)
                .args(DRY_RUN)
                .env("OMNI_BASE_URL", url)
                .env("OMNI_API_TOKEN", PLANTED_TOKEN),
        );
        assert_eq!(tools, None, "the shell's {url:?} is there (ADR-074)");
        assert_eq!(env["TILES_RUN_OMNI"], "1");
    }

    std::fs::write(root.join("home/.claude/settings.json"), "{oops").unwrap();
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
    assert!(tools.is_some(), "a file Claude Code cannot read");
    assert_eq!(env["TILES_RUN_OMNI"], "0");

    std::fs::write(root.join("home/.claude/settings.json"), &both).unwrap();
    let out = tiles_in(&root)
        .args(["run", "--dry-run", "--terminal", "warp", "codex"])
        .output()
        .unwrap();
    let said = text_of(&out);
    assert!(
        codex_env(&out).contains("TILES_RUN_OMNI=\"0\""),
        "only Claude Code loads its settings: {said}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Every file under `dir`, with its bytes.
fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flat_map(|e| {
            let path = e.unwrap().path();
            if path.is_dir() {
                files_under(&path)
            } else {
                let bytes = std::fs::read(&path).unwrap();
                vec![(path, bytes)]
            }
        })
        .collect()
}

/// ADR-071: with the Omni CLI's login in every Claude Code settings file, or
/// in the shell, neither the plan `tiles run` prints nor any file, argument
/// or variable it writes for a harness holds the token.
#[test]
fn no_plan_and_no_file_tiles_run_writes_holds_the_token() {
    use std::os::unix::fs::PermissionsExt as _;
    let both = settings_env(&["OMNI_BASE_URL", "OMNI_API_TOKEN"]);
    let leaks = |bytes: &[u8]| String::from_utf8_lossy(bytes).contains(PLANTED_TOKEN);
    for (harness, in_settings) in [
        ("claude", true),
        ("claude", false),
        ("opencode", false),
        ("codex", false),
        ("pi", false),
    ] {
        let root = machine(&format!("no-token-{harness}-{in_settings}"));
        if in_settings {
            for file in [
                "home/.claude/settings.json",
                "project/.claude/settings.json",
                "project/.claude/settings.local.json",
            ] {
                std::fs::write(root.join(file), &both).unwrap();
            }
        }
        let stub = root.join(harness);
        let seen = root.join("seen");
        std::fs::create_dir_all(&seen).unwrap();
        std::fs::write(
            &stub,
            format!(
                "#!/bin/sh\ncase \"$1\" in --version|--help) echo 1.0.0; exit 0 ;; esac\ncp -R {}/cache {1}/cache\nprintf '%s\\n' \"$@\" > {1}/args\nenv | grep -v '^OMNI_' > {1}/env\n",
                root.display(),
                seen.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        for dry_run in [true, false] {
            let mut c = tiles_in(&root);
            c.env("PATH", format!("{}:/usr/bin:/bin", root.display()));
            if !in_settings {
                with_cli_login(&mut c);
            }
            c.arg("run");
            if dry_run {
                c.arg("--dry-run");
            }
            let out = c.args(["--terminal", "warp", harness]).output().unwrap();
            let said = text_of(&out);
            assert!(out.status.success(), "{said}");
            assert!(!said.contains(PLANTED_TOKEN), "{said}");
            if dry_run && matches!(harness, "claude" | "opencode") {
                assert!(said.contains("\"TILES_RUN_OMNI\":\"1\""), "{said}");
            }
        }
        let written: Vec<_> = ["seen", "cache", "config"]
            .iter()
            .flat_map(|d| files_under(&root.join(d)))
            .collect();
        for name in ["args", "env", "instructions.md"] {
            assert!(
                written.iter().any(|(p, _)| p.ends_with(name)),
                "{harness} left no {name}"
            );
        }
        for (path, bytes) in &written {
            assert!(!leaks(bytes), "{harness}: {}", path.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// The dry run shows Codex's session instruction as the launch passes it,
/// whole: with Omni reached it runs past 2000 characters, and its Omni
/// sentence naming `omni_topics` comes late.
#[test]
fn a_dry_run_shows_the_session_instruction_the_launch_passes() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = machine("whole-instruction");
    let seen = root.join("seen");
    std::fs::create_dir_all(&seen).unwrap();
    let stub = root.join("codex");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\ncase \"$1\" in --version|--help) echo 1.0.0; exit 0 ;; esac\nprintf '%s\\n' \"$@\" > {}/args\n",
            seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = |dry_run: bool| {
        let mut c = tiles_in(&root);
        c.env("PATH", format!("{}:/usr/bin:/bin", root.display()));
        with_cli_login(&mut c).arg("run");
        if dry_run {
            c.arg("--dry-run");
        }
        let out = c.args(["--terminal", "warp", "codex"]).output().unwrap();
        assert!(out.status.success(), "{}", text_of(&out));
        out
    };
    let instruction = |args: &str| {
        args.lines()
            .find(|l| l.starts_with("developer_instructions="))
            .unwrap_or_else(|| panic!("{args}"))
            .to_string()
    };
    let shown = String::from_utf8_lossy(&run(true).stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("  arg: "))
        .collect::<Vec<_>>()
        .join("\n");
    let shown = instruction(&shown);
    run(false);
    let passed = instruction(&std::fs::read_to_string(seen.join("args")).unwrap());
    assert!(passed.len() > 2000, "{} characters", passed.len());
    assert!(passed.contains("omni_topics"), "{passed}");
    assert_eq!(shown, passed);
    let _ = std::fs::remove_dir_all(&root);
}

/// The environment table the dry run `out` gives Codex's tiles server.
fn codex_env(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("  arg: mcp_servers.tiles.env="))
        .unwrap_or_else(|| panic!("{}", text_of(out)))
        .to_string()
}

/// `c` with the Omni CLI's login in its environment.
fn with_cli_login(c: &mut Command) -> &mut Command {
    c.env("OMNI_BASE_URL", "https://127.0.0.1:9")
        .env("OMNI_API_TOKEN", PLANTED_TOKEN)
}

/// The `env_vars` the dry run `out` gives Codex's tiles server, if any.
fn codex_env_vars(out: &Output) -> Option<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("  arg: mcp_servers.tiles.env_vars="))
        .map(str::to_string)
}

/// ADR-072: Codex starts its servers without `OMNI_*`, so `tiles run codex`
/// names the two variables in `env_vars` when theirs is the login it counted,
/// sets every tool to ask, and takes them out when another login is.
#[test]
fn codex_forwards_the_omni_cli_login_by_name() {
    let root = machine("codex-omni");
    let plan = |c: &mut Command| {
        let out = c
            .args(["run", "--dry-run", "--terminal", "warp", "codex"])
            .output()
            .unwrap();
        let said = text_of(&out);
        assert!(out.status.success(), "{said}");
        assert!(
            !said.contains(PLANTED_TOKEN) && !said.contains(PLANTED_MODEL),
            "{said}"
        );
        let asks = said
            .lines()
            .any(|l| l.ends_with("mcp_servers.tiles.default_tools_approval_mode=\"prompt\""));
        let told = said
            .lines()
            .find_map(|l| l.strip_prefix("  arg: developer_instructions="))
            .unwrap()
            .contains("data.omni");
        (asks, told, codex_env(&out), codex_env_vars(&out))
    };
    let (asks, told, env, names) = plan(with_cli_login(&mut tiles_in(&root)));
    assert!(asks && told, "the login makes every tool ask");
    assert!(env.contains("TILES_RUN_OMNI=\"1\""), "{env}");
    assert_eq!(
        names.as_deref(),
        Some("[\"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]")
    );

    let (asks, told, env, names) = plan(&mut tiles_in(&root));
    assert!(!asks && !told, "charts run as they do without Omni");
    assert!(env.contains("TILES_RUN_OMNI=\"0\""), "{env}");
    assert_eq!(names, None);

    let tiles_login = |c: &mut Command| {
        with_cli_login(c)
            .env("TILES_OMNI_URL", "https://tiles.omniapp.co")
            .env("TILES_OMNI_API_KEY", PLANTED_TOKEN);
        plan(c)
    };
    let (asks, told, env, names) = tiles_login(&mut tiles_in(&root));
    assert!(asks && told);
    assert!(env.contains("TILES_RUN_OMNI=\"1\""), "{env}");
    assert_eq!(names, None, "the login counted is not the Omni CLI's");
    let (.., names) = tiles_login(tiles_in(&root).env("TILES_OMNI_MODEL_ID", PLANTED_MODEL));
    assert_eq!(names, None, "the model limit goes only with that login");

    // The user's own entries in Codex's config stay, and an installed
    // server's login names go when the login counted is another one.
    std::fs::create_dir_all(root.join("home/.codex")).unwrap();
    std::fs::write(
        root.join("home/.codex/config.toml"),
        "[mcp_servers.tiles]\ncommand = \"t\"\nenv_vars = [\"HTTPS_PROXY\", \"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]\n",
    )
    .unwrap();
    let (.., names) = tiles_login(&mut tiles_in(&root));
    assert_eq!(
        names.as_deref(),
        Some("[\"HTTPS_PROXY\", \"TILES_OMNI_MODEL_ID\"]")
    );
    let (.., names) = plan(with_cli_login(&mut tiles_in(&root)));
    assert_eq!(
        names.as_deref(),
        Some("[\"HTTPS_PROXY\", \"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]")
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A machine whose `codex mcp add` writes the server's table afresh, as
/// codex-cli 0.172.0's does.
fn codex_machine(name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let root = machine(name);
    let stub = root.join("codex");
    std::fs::write(
        &stub,
        "#!/bin/sh\n[ \"$1 $2\" = 'mcp add' ] || exit 0\nenv=''\nwhile [ \"$1\" != -- ]; do\n  [ \"$1\" = --env ] && env=\"$env${2%%=*} = \\\"${2#*=}\\\"\n\"\n  shift\ndone\nmkdir -p \"$HOME/.codex\"\nprintf '[mcp_servers.tiles]\\ncommand = \"%s\"\\nargs = [\"mcp\"]\\n\\n[mcp_servers.tiles.env]\\n%s' \"$2\" \"$env\" > \"$HOME/.codex/config.toml\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    root
}

fn codex_path(root: &Path) -> String {
    format!("{}:/usr/bin:/bin", root.display())
}

fn codex_config(root: &Path) -> PathBuf {
    root.join("home/.codex/config.toml")
}

/// The tiles server `tiles install codex` writes, with the Omni CLI's login
/// set or not; no value of it is said or written.
fn codex_installed(root: &Path, login: bool) -> toml::Table {
    let mut c = tiles_in(root);
    c.env("PATH", codex_path(root)).args(["install", "codex"]);
    if login {
        with_cli_login(&mut c).env("TILES_OMNI_MODEL_ID", PLANTED_MODEL);
    }
    let out = c.output().unwrap();
    let said = text_of(&out);
    assert!(out.status.success(), "{said}");
    let config = std::fs::read_to_string(codex_config(root)).unwrap();
    for text in [&said, &config] {
        assert!(
            !text.contains(PLANTED_TOKEN)
                && !text.contains("127.0.0.1")
                && !text.contains(PLANTED_MODEL),
            "{text}"
        );
    }
    let config: toml::Table = config.parse().unwrap();
    config["mcp_servers"]["tiles"].as_table().unwrap().clone()
}

/// The environment an installed server's table holds.
fn server_env(t: &toml::Table) -> serde_json::Map<String, serde_json::Value> {
    t["env"]
        .as_table()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().into()))
        .collect()
}

/// ADR-072: `tiles install codex` with the Omni CLI's login set writes the
/// variables' names, the approvals and the server's permission to read them,
/// and no value; the server so installed offers Omni, and one installed
/// without the login does not.
#[test]
fn a_codex_install_forwards_the_omni_cli_login_by_name() {
    let root = codex_machine("install-codex-omni");
    let plain = codex_installed(&root, false);
    assert!(!plain.contains_key("env_vars") && !plain.contains_key("default_tools_approval_mode"));
    let (tools, _) = served(&root, &server_env(&plain));
    assert_eq!(tools, own_tools());

    let with = codex_installed(&root, true);
    assert_eq!(
        with["env_vars"],
        toml::Value::from(vec![
            "OMNI_BASE_URL",
            "OMNI_API_TOKEN",
            "TILES_OMNI_MODEL_ID"
        ])
    );
    assert_eq!(with["default_tools_approval_mode"].as_str(), Some("prompt"));
    assert_eq!(server_env(&with)["TILES_RUN_OMNI"], "1");
    let (tools, chart) = served(&root, &server_env(&with));
    assert!(tools.contains(&"omni_topics".to_string()), "{tools:?}");
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("could not connect to Omni"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-072: an installed Codex whose session has no login, a refused model
/// limit or another login.
#[test]
fn an_installed_codex_session_says_what_its_login_lacks_and_keeps_the_limit() {
    let root = codex_machine("codex-omni-session");
    let with = codex_installed(&root, true);
    // A Codex started without the two variables says how to get them there.
    let (tools, chart) = served_by(&mut tiles_in(&root), &server_env(&with));
    assert_eq!(tools, own_tools());
    let said = chart["content"][0]["text"].as_str().unwrap();
    for fix in [
        "OMNI_BASE_URL",
        "OMNI_API_TOKEN",
        "TILES_OMNI_API_KEY unset",
        "tiles omni set-key",
    ] {
        assert!(said.contains(fix), "{said}");
    }

    // A login that arrived is not called absent when the limit is refused.
    let (_, chart) = served_by(
        with_cli_login(&mut tiles_in(&root)).env("TILES_OMNI_MODEL_ID", "my-model"),
        &server_env(&with),
    );
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(
        said.contains("TILES_OMNI_MODEL_ID is not a model UUID"),
        "{said}"
    );

    // The session that counts another login keeps the limit the install
    // forwards and drops the two login names.
    let out = tiles_in(&root)
        .env("PATH", codex_path(&root))
        .env("TILES_OMNI_URL", "https://tiles.omniapp.co")
        .env("TILES_OMNI_API_KEY", PLANTED_TOKEN)
        .args(["run", "--dry-run", "--terminal", "warp", "codex"])
        .output()
        .unwrap();
    assert_eq!(
        codex_env_vars(&out).as_deref(),
        Some("[\"TILES_OMNI_MODEL_ID\"]"),
        "{}",
        text_of(&out)
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-072: `tiles doctor` warns of an install that forwards the login and
/// lost its approvals, whether or not its own environment holds the login.
#[test]
fn doctor_names_a_codex_that_forwards_the_login_unasked() {
    let root = codex_machine("codex-omni-doctor");
    let file = codex_config(&root);
    codex_installed(&root, true);
    let doctor = |login: bool| {
        let mut c = tiles_in(&root);
        if login {
            with_cli_login(&mut c);
        }
        text_of(
            &c.env("PATH", codex_path(&root))
                .arg("doctor")
                .output()
                .unwrap(),
        )
    };
    for login in [true, false] {
        let said = doctor(login);
        assert!(!said.contains("without asking"), "{said}");
    }
    let config = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        config.replace("default_tools_approval_mode = \"prompt\"\n", ""),
    )
    .unwrap();
    for login in [true, false] {
        let said = doctor(login);
        assert!(said.contains("without asking"), "login {login}: {said}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-072: the user's own names outlive `codex mcp add`, with the login and,
/// once its two names go, without it; the limit stays.
#[test]
fn a_codex_install_keeps_the_users_own_env_vars() {
    let root = codex_machine("codex-env-vars");
    let file = codex_config(&root);
    std::fs::create_dir_all(root.join("home/.codex")).unwrap();
    let own = "env_vars = [\"HTTPS_PROXY\", { name = \"X\", source = \"remote\" }]\n";
    let header = "[mcp_servers.tiles]\n";
    std::fs::write(&file, format!("{header}command = \"t\"\n{own}")).unwrap();
    let mine: toml::Table = own.parse().unwrap();
    let mine = mine["env_vars"].as_array().unwrap();
    let mut both = mine.clone();
    both.extend(["OMNI_BASE_URL", "OMNI_API_TOKEN", "TILES_OMNI_MODEL_ID"].map(toml::Value::from));
    for _ in 0..2 {
        assert_eq!(
            codex_installed(&root, true)["env_vars"].as_array(),
            Some(&both)
        );
    }
    let out = tiles_in(&root)
        .env("PATH", codex_path(&root))
        .args(["install", "--dry-run", "codex"])
        .output()
        .unwrap();
    let said = text_of(&out);
    assert!(
        said.contains("keep your env_vars but OMNI_BASE_URL and OMNI_API_TOKEN under"),
        "{said}"
    );
    let mut limited = mine.clone();
    limited.push("TILES_OMNI_MODEL_ID".into());
    for _ in 0..2 {
        assert_eq!(
            codex_installed(&root, false)["env_vars"].as_array(),
            Some(&limited)
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-072: the model limit goes to Codex only with the Omni CLI's login, so
/// one exported beside another login, or none, plans no reinstall, which
/// would drop the user's other keys.
#[test]
fn a_model_limit_with_another_login_leaves_a_codex_install_up_to_date() {
    let root = codex_machine("codex-limit");
    let outdated = |pairs: &[(&str, &str)]| {
        let out = tiles_in(&root)
            .env("PATH", codex_path(&root))
            .env("TILES_OMNI_MODEL_ID", PLANTED_MODEL)
            .envs(pairs.iter().copied())
            .arg("doctor")
            .output()
            .unwrap();
        text_of(&out)
            .lines()
            .any(|l| l.contains("  setup: ") && l.contains("Codex"))
    };
    let other = [
        ("TILES_OMNI_URL", "https://tiles.omniapp.co"),
        ("TILES_OMNI_API_KEY", PLANTED_TOKEN),
    ];
    assert!(outdated(&[]) && outdated(&other), "not installed yet");
    for login in [&[][..], &other[..]] {
        let out = tiles_in(&root)
            .env("PATH", codex_path(&root))
            .envs(login.iter().copied())
            .args(["install", "codex"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", text_of(&out));
        assert!(!outdated(login), "{login:?}");
    }
    let cli = [
        ("OMNI_BASE_URL", "https://127.0.0.1:9"),
        ("OMNI_API_TOKEN", PLANTED_TOKEN),
    ];
    assert!(outdated(&cli), "the Omni CLI's login is not forwarded yet");
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-072: no installed server but Codex's uses the Omni CLI's login, so an
/// `OpenCode` install beside it is the install without Omni.
#[test]
fn an_opencode_install_does_not_count_the_omni_cli_login() {
    let root = machine("install-omni");
    let out = with_cli_login(&mut tiles_in(&root))
        .args(["install", "opencode"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text_of(&out));
    let config: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("home/.config/opencode/config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(config["permission"]["tiles_chart"], "allow");
    let out = with_cli_login(&mut tiles_in(&root))
        .arg("doctor")
        .output()
        .unwrap();
    let said = text_of(&out);
    assert!(!said.contains("without asking"), "{said}");
    let env = config["mcp"]["tiles"]["environment"].as_object().unwrap();
    let (tools, chart) = served(&root, env);
    assert_eq!(tools, own_tools());
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("Omni is not configured"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-071: `tiles card` uses the Omni CLI's login in a Pi session `tiles
/// run` started, through the variables its `tool.json` holds, and nowhere
/// else. The session's other programs get no `TILES_RUN_OMNI`.
#[test]
fn pi_uses_the_omni_cli_login_only_in_a_tiles_run_session() {
    let root = machine("pi-omni");
    a_pi_that_keeps_its_tool_json(&root);
    let out = with_cli_login(&mut tiles_in(&root))
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .args(["run", "--terminal", "warp", "pi"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text_of(&out));
    assert_eq!(
        std::fs::read_to_string(root.join("inherited")).unwrap(),
        "[]\n"
    );
    let tool: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("tool.json")).unwrap()).unwrap();
    let intent = root.join("intent.json");
    std::fs::write(&intent, omni_chart().to_string()).unwrap();
    let card = |env: &serde_json::Map<String, serde_json::Value>| {
        let out = with_cli_login(&mut tiles_in(&root))
            .arg("card")
            .arg(&intent)
            .envs(env.iter().map(|(k, v)| (k, v.as_str().unwrap())))
            .output()
            .unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(answer["ok"], false, "{answer}");
        answer["error"].as_str().unwrap().to_string()
    };
    let env = tool["env"].as_object().unwrap();
    assert_eq!(env["TILES_RUN_OMNI"], "1");
    let said = card(env);
    assert!(said.contains("could not connect to Omni"), "{said}");
    let said = card(&serde_json::Map::new());
    assert!(
        said.contains("run tiles omni set-key") && said.contains("sessions tiles run starts"),
        "{said}"
    );
    let mut without = env.clone();
    for (k, v) in [
        ("TILES_RUN_OMNI", "0"),
        ("TILES_OMNI_URL", "https://127.0.0.1:9"),
        ("TILES_OMNI_API_KEY", PLANTED_TOKEN),
    ] {
        without.insert(k.to_string(), v.into());
    }
    let said = card(&without);
    assert!(
        said.contains("tiles run started this session without Omni"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Puts a `pi` in `root` that keeps the run's `tool.json` there, and what it
/// inherited of `TILES_RUN_OMNI`, and ends.
fn a_pi_that_keeps_its_tool_json(root: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let pi = root.join("pi");
    std::fs::write(
        &pi,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 1.7.0; exit 0; }}\ncp \"${{TILES_ADDONS}}pi/tool.json\" {0}/tool.json\necho \"[$TILES_RUN_OMNI]\" > {0}/inherited\n",
            root.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&pi, std::fs::Permissions::from_mode(0o755)).unwrap();
}

// ADR-213: Pi's extension is given the pane's tools with the command that
// answers them and the variables the openers read, as the other harnesses'
// servers are (ADR-073), and its instruction names the pane. That command,
// run as the extension runs it, answers a call.
#[cfg(debug_assertions)]
#[test]
fn pis_extension_gets_the_panes_command_and_the_terminals_own_variables() {
    use std::io::{BufRead as _, Write as _};
    let root = machine("pi-pane");
    a_pi_that_keeps_its_tool_json(&root);
    let (out, pid) = output_and_pid(
        tiles_in(&root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("TERM_PROGRAM", "WezTerm")
            .env("WEZTERM_PANE", "42")
            .args(["run", "--terminal", "warp", "pi"]),
    );
    assert!(out.status.success(), "{}", text_of(&out));
    let tool: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("tool.json")).unwrap()).unwrap();
    let env = tool["env"].as_object().unwrap();
    assert_eq!(env["TERM_PROGRAM"], "WezTerm");
    assert_eq!(env["WEZTERM_PANE"], "42");
    assert_eq!(env["TILES_TERMINAL"], "warp");
    assert_eq!(env["TILES_RUN_PID"], pid.to_string());
    assert!(!env.contains_key("HERDR_PANE_ID"));
    let instructions = tool["instructions"].as_str().unwrap();
    assert!(instructions.contains("pane_open"), "{instructions}");
    let names: Vec<&str> = tool["pane"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["tiles_pane_open", "tiles_pane_state"]);
    let command: Vec<&str> = tool["pane"]["command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    let mut session = tiles_in(&root)
        .args(&command)
        .envs(env.iter().map(|(k, v)| (k, v.as_str().unwrap())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let call = serde_json::json!({ "n": 1, "tool": "pane_state", "arguments": {}, "drew": [] });
    writeln!(session.stdin.take().unwrap(), "{call}").unwrap();
    let mut said = String::new();
    std::io::BufReader::new(session.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    let answer: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!(answer["n"], 1, "{answer}");
    assert_eq!(answer["isError"], false, "{answer}");
    let text = answer["text"].as_str().unwrap();
    assert!(
        text.starts_with("This session has opened no pane"),
        "{text}"
    );
    assert!(session.wait().unwrap().success());
    let _ = std::fs::remove_dir_all(&root);
}

fn omni_chart() -> serde_json::Value {
    serde_json::json!({
        "v": 1, "form": "column", "title": "Orders peaked in W2",
        "claim": { "kind": "rank", "tone": "good" },
        "fields": { "x": "orders.week", "y": "orders.count" }, "highlight": ["W2"],
        "data": { "omni": { "topic": "orders", "fields": ["orders.week", "orders.count"] } }
    })
}

/// The MCP server's tool names and its answer to a chart from an Omni topic,
/// started as Claude Code starts it: with the launch's variables over an
/// environment that holds the Omni CLI's login.
fn served(
    root: &Path,
    env: &serde_json::Map<String, serde_json::Value>,
) -> (Vec<String>, serde_json::Value) {
    served_by(with_cli_login(&mut tiles_in(root)), env)
}

/// What [`served`] returns of the server `command` starts.
fn served_by(
    command: &mut Command,
    env: &serde_json::Map<String, serde_json::Value>,
) -> (Vec<String>, serde_json::Value) {
    use std::io::Write as _;
    let mut child = command
        .arg("mcp")
        .envs(env.iter().map(|(k, v)| (k, v.as_str().unwrap())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "chart", "arguments": omni_chart()
        } }),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let said = text_of(&out);
    assert!(!said.contains(PLANTED_TOKEN), "{said}");
    let answer = |id: u64| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .find(|v| v["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}: {said}"))
    };
    let tools = answer(2)["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    (tools, answer(3)["result"].clone())
}

/// ADR-074: a session started while the login cannot be read asks before each
/// Tiles call, and its server says why it has no login.
#[test]
fn a_session_whose_login_cannot_be_read_asks_and_says_why() {
    let root = machine("mcp-half");
    let half = ("TILES_OMNI_URL", "https://tiles.omniapp.co");
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN).envs([half]));
    assert_eq!(tools, None, "nothing is pre-approved");
    assert_eq!(env["TILES_RUN_OMNI"], "1");
    let out = tiles_in(&root).args(DRY_RUN).envs([half]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        said.matches("tiles: there is an Omni login, but it cannot be used: TILES_OMNI_URL is set but not TILES_OMNI_API_KEY").count(),
        1,
        "{said}"
    );
    assert!(!said.contains("tiles.omniapp.co"), "{said}");
    let (tools, chart) = served_by(tiles_in(&root).envs([half]), &env);
    for tool in ["omni_topics", "omni_fields"] {
        assert!(tools.iter().any(|t| t == tool), "{tools:?}");
    }
    assert_eq!(chart["isError"], true, "{chart}");
    let said = chart.to_string();
    assert!(
        said.contains("TILES_OMNI_URL is set but not TILES_OMNI_API_KEY")
            && said.contains("; start the session again once this is fixed"),
        "{said}"
    );
    assert!(!said.contains("tiles.omniapp.co"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_server_whose_session_was_pre_approved_without_omni_refuses_omni() {
    let root = machine("mcp-omni");
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
    assert!(tools.is_some(), "this session runs tiles_chart unasked");
    let (tools, chart) = served(&root, &env);
    assert_eq!(tools, own_tools());
    assert_eq!(chart["isError"], true, "{chart}");
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(
        said.contains("tiles run started this session without Omni"),
        "{said}"
    );

    std::fs::write(
        root.join("home/.claude/settings.json"),
        settings_env(&["OMNI_BASE_URL", "OMNI_API_TOKEN"]),
    )
    .unwrap();
    let (tools, env) = claude_plan(tiles_in(&root).args(DRY_RUN));
    assert_eq!(tools, None, "this session asks first");
    let (tools, chart) = served(&root, &env);
    assert!(tools.iter().any(|t| t == "omni_topics"), "{tools:?}");
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("could not connect to Omni"), "{said}");

    let mut unmarked = env;
    unmarked.remove("TILES_RUN_OMNI");
    let (tools, chart) = served(&root, &unmarked);
    assert_eq!(tools, own_tools());
    let said = chart["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("Omni is not configured"), "{said}");
    for (k, v) in [
        ("TILES_OMNI_URL", "https://127.0.0.1:9"),
        ("TILES_OMNI_API_KEY", PLANTED_TOKEN),
    ] {
        unmarked.insert(k.to_string(), v.into());
    }
    let (tools, _) = served(&root, &unmarked);
    assert!(
        tools.iter().any(|t| t == "omni_topics"),
        "Tiles' own variables need no launcher: {tools:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// `tiles setup --scale 1` saves the scale cards are drawn at where the
/// terminal proves none, a dry run hands it to the server, and `--scale
/// auto` forgets it (ADR-179). Warp proves none, and no display is asked.
#[test]
fn a_scale_saved_by_setup_reaches_the_server_and_auto_forgets_it() {
    let dir = std::env::temp_dir().join(format!("tiles-run-saved-scale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tiles = |args: &[&str]| {
        Command::new(TILES)
            .args(args)
            .env("TILES_DISPLAYS", "off")
            .env("TERM_PROGRAM", "WarpTerminal")
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_CONFIG_DIR", dir.join("config"))
            .env("TILES_UPDATE_CHECK", "off")
            .env_remove("TILES_SCALE")
            .env_remove("TILES_CELL_PX")
            .env_remove("TILES_DRAW")
            .env_remove("SSH_CONNECTION")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let given = || {
        let out = tiles(&["run", "--dry-run", "--terminal", "warp", "claude"]);
        assert!(out.status.success(), "{}", text_of(&out));
        let text = text_of(&out);
        ["1", "2"]
            .into_iter()
            .find(|s| text.contains(&format!("\"TILES_SCALE\":\"{s}\"")))
    };
    assert_eq!(given(), None, "nothing proves a scale: the server's 2");
    let out = tiles(&["setup", "--scale", "1"]);
    assert!(out.status.success(), "{}", text_of(&out));
    assert!(
        text_of(&out).starts_with("Scale 1 saved in "),
        "{}",
        text_of(&out)
    );
    assert_eq!(given(), Some("1"));
    let out = tiles(&["check"]);
    assert!(
        text_of(&out).contains(
            "pass scale: 1 device px per CSS px, from the saved setting (tiles setup --scale)\n"
        ),
        "{}",
        text_of(&out)
    );
    let out = tiles(&["setup", "--scale", "auto"]);
    assert!(out.status.success(), "{}", text_of(&out));
    assert_eq!(given(), None);
    let out = tiles(&["setup", "--scale", "7"]);
    assert_eq!(out.status.code(), Some(2), "{}", text_of(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A session with no terminal on the text route writes each card's summary
/// and PNG path as text (docs/surfaces.md): no window opens for it, so its
/// instruction names none and tells the model to give the path. On macOS a
/// terminal on the text route keeps a window beside it (ADR-046), and this
/// session, its output piped, used to be told the window shows each chart.
#[test]
fn a_session_with_no_terminal_is_told_of_no_window() {
    let dir = std::env::temp_dir().join(format!("tiles-run-no-window-{}", std::process::id()));
    let out = Command::new(TILES)
        .args(["run", "--dry-run", "--terminal", "apple-terminal", "claude"])
        .env("TILES_DISPLAYS", "off")
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env_remove("TILES_WINDOW")
        .env_remove("TILES_ROUTE")
        .env_remove("TILES_DRAW")
        .env_remove("TILES_OMNI_URL")
        .env_remove("TILES_OMNI_API_KEY")
        .env_remove("OMNI_BASE_URL")
        .env_remove("OMNI_API_TOKEN")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = text_of(&out);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("draw: text, composed: no"), "{text}");
    assert!(!text.contains("Tiles window"), "{text}");
    assert!(
        text.contains("give the PNG path from the result, so they can open or share it"),
        "{text}"
    );
}
