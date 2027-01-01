use super::{
    Command, Render, harness, help, install_args, named, parse, parse_args, picture, print_doctor,
    read_input, refusal, render, source_command, source_lines, version_line, write_atomic,
};
use tiles_engine::{Options, Theme};
use tiles_mcp::source::Source;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn version_prints_the_release_alone() {
    // The first command the README has a user run: `tiles` and the release,
    // nothing internal such as the chart schema, which `tiles doctor` names.
    for spelling in ["--version", "-V", "version"] {
        assert_eq!(parse_args(&args(spelling)), Ok(Command::Version));
    }
    assert_eq!(
        version_line(),
        format!("tiles {}", tiles_intent::TILES_VERSION)
    );
}

#[test]
fn render_parses_its_options() {
    let Ok(Command::Render(r)) = parse_args(&args(
        "render in.json -o out.png --theme dark --width 800 --scale 3",
    )) else {
        panic!("render should parse");
    };
    assert_eq!(r.input, "in.json");
    assert_eq!(r.output.to_str(), Some("out.png"));
    assert_eq!(r.opts.theme, Theme::from_name("dark").unwrap());
    assert_eq!(r.opts.width, 800.0);
    assert_eq!(r.scale, 3.0);
    let default = Theme::default();
    let Ok(Command::Render(r)) = parse_args(&args(&format!(
        "render in.json -o x --theme {}",
        default.name()
    ))) else {
        panic!("the default theme's name should parse");
    };
    assert_eq!(r.opts.theme, default);
    assert!(r.themed);
    let Ok(Command::Render(r)) = parse_args(&args("render in.json -o x")) else {
        panic!("no theme should parse");
    };
    assert!(!r.themed, "the settings decide");
}

#[test]
fn theme_and_open_parse() {
    assert_eq!(parse_args(&args("theme")), Ok(Command::Theme(None)));
    assert_eq!(
        parse_args(&args("theme dark")),
        Ok(Command::Theme(Some("dark".into())))
    );
    assert_eq!(
        parse_args(&args("open a1b2c3")),
        Ok(Command::Open("a1b2c3".into()))
    );
    assert!(parse_args(&args("theme dark light")).is_err());
    assert!(parse_args(&args("open")).is_err());
    assert_eq!(
        parse_args(&args("copy a1b2c3")),
        Ok(Command::Picture(
            picture::Action::Copy,
            Some("a1b2c3".into())
        ))
    );
    assert_eq!(
        parse_args(&args("save a1b2c3")),
        Ok(Command::Picture(
            picture::Action::Save,
            Some("a1b2c3".into())
        ))
    );
    // With no id, the most recent card (ADR-217): card ids are not on
    // screen, so the person need not know one.
    assert_eq!(
        parse_args(&args("copy")),
        Ok(Command::Picture(picture::Action::Copy, None))
    );
    assert_eq!(
        parse_args(&args("save")),
        Ok(Command::Picture(picture::Action::Save, None))
    );
    for command in ["copy", "save"] {
        assert_eq!(
            parse_args(&args(&format!("{command} a1b2c3 d4e5f6"))),
            Err(help::Misuse::of(
                command,
                format!("{command} takes one card id")
            ))
        );
    }
    for (command, flag) in [
        ("theme", "--bogus"),
        ("open", "--bogus"),
        ("theme", "-x"),
        ("copy", "--png"),
        ("save", "-o"),
    ] {
        assert_eq!(
            parse_args(&args(&format!("{command} {flag}"))),
            Err(help::Misuse::of(
                command,
                format!("{command} has no option \"{flag}\"")
            )),
            "{command} {flag}"
        );
    }
    assert_eq!(parse_args(&args("cache clear")), Ok(Command::CacheClear));
    for (wrong, why) in [
        ("cache", "the only cache command is tiles cache clear"),
        ("cache empty", "the only cache command is tiles cache clear"),
        ("cache clear now", "cache clear takes no arguments"),
    ] {
        assert_eq!(
            parse_args(&args(wrong)),
            Err(help::Misuse::of("cache", why)),
            "{wrong}"
        );
    }
}

#[test]
fn a_long_refusal_is_printed_whole_wrapped_and_clean() {
    let command =
        "`DBT_MR_DATASET=dbt_mr_1234 dbt parse --target mr --target-path target/tiles/mr-1234`";
    let path = "`/Users/ada/Projects/analytics/dbt/target/tiles/mr-1234/manifest.json`";
    let hint = format!(
        "No manifest for MR 1234's partial build. At the MR's commit, run {command} from the dbt project directory `/Users/ada/Projects/analytics/dbt`, then ask again; it writes {path} \u{1b}]52;c;eA==\u{7}end"
    );
    assert!(hint.chars().count() > 300, "longer than the old cut");
    let plain = refusal(&hint, None);
    assert!(!plain.contains('\n'), "not a terminal: one line");
    assert!(plain.starts_with("tiles: No manifest for MR 1234's partial build."));
    assert!(plain.ends_with("?]52;c;eA==?end"), "{plain}");
    let wrapped = refusal(&hint, Some(60));
    for text in [&plain, &wrapped] {
        assert!(!text.contains(['\u{1b}', '\u{7}']), "{text:?}");
    }
    let lines: Vec<&str> = wrapped.lines().collect();
    assert!(lines.len() > 4, "{wrapped}");
    assert!(lines[0].starts_with("tiles: "));
    for line in &lines[1..] {
        assert!(
            line.starts_with("       ") && !line.starts_with("        "),
            "{line:?}"
        );
    }
    let whole = |l: &&str| l.trim() == command || l.trim() == path;
    for line in &lines {
        assert!(line.chars().count() <= 60 || whole(line), "{line:?}");
    }
    assert!(
        lines.iter().any(|l| l.trim() == command),
        "the command keeps one line: {wrapped}"
    );
    assert!(
        lines.iter().any(|l| l.trim() == path),
        "the path is never split: {wrapped}"
    );
    let rejoined: Vec<&str> = wrapped
        .trim_start_matches("tiles: ")
        .split_whitespace()
        .collect();
    assert_eq!(
        rejoined,
        plain
            .trim_start_matches("tiles: ")
            .split_whitespace()
            .collect::<Vec<_>>(),
        "every word is printed"
    );
    assert!(refusal(&"x ".repeat(5_000), None).ends_with('…'));
    let corpus: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hostile/text.json"
        ))
        .unwrap(),
    )
    .unwrap();
    for e in corpus["entries"].as_array().unwrap() {
        let e = e.as_str().unwrap();
        for cols in [None, Some(40), Some(160)] {
            let text = refusal(&format!("{e} {e} then ask again"), cols);
            assert!(
                text.lines()
                    .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                "{cols:?} {e:?}"
            );
            assert!(cols.is_some() || !text.contains('\n'), "{e:?}");
        }
    }
}

#[test]
fn a_path_in_backticks_never_splits_even_with_spaces() {
    let project = "`/Users/ada/Library/Mobile Documents/com~apple~CloudDocs/analytics/dbt`";
    let path = "`/Users/ada/Library/Mobile Documents/com~apple~CloudDocs/analytics/dbt/target/tiles/mr-1234/manifest.json`";
    let hint = format!(
        "No manifest for MR 1234's partial build. At the MR's commit, run `DBT_MR_DATASET=dbt_mr_1234 dbt parse --target mr` from the dbt project directory {project}, then ask again; it writes {path}"
    );
    let wrapped = refusal(&hint, Some(80));
    let lines: Vec<&str> = wrapped.lines().collect();
    assert!(lines.len() > 3, "{wrapped}");
    for span in [project, path] {
        assert!(
            lines.iter().any(|l| l.contains(span)),
            "{span} on one line: {wrapped}"
        );
    }
    for line in &lines {
        assert!(
            line.chars().count() <= 80
                || line.trim().trim_end_matches([',', ';']) == project
                || line.trim() == path,
            "{line:?}"
        );
    }
}

#[test]
fn an_unmatched_backtick_wraps_as_plain_words() {
    let text = format!(
        "BigQuery said: Syntax error: Unexpected ` at [1:8] {}then ask again",
        "near the end of the query ".repeat(6)
    );
    let wrapped = refusal(&text, Some(60));
    let lines: Vec<&str> = wrapped.lines().collect();
    assert!(lines.len() > 3, "{wrapped}");
    for line in &lines {
        assert!(line.chars().count() <= 60, "{line:?}");
    }
    assert_eq!(
        wrapped
            .trim_start_matches("tiles: ")
            .split_whitespace()
            .collect::<Vec<_>>(),
        text.split_whitespace().collect::<Vec<_>>(),
        "every word is printed"
    );
}

#[test]
fn usage_errors_are_one_line_and_clean() {
    for (a, want) in [
        ("render in.json", "needs -o"),
        ("render -o out.png", "needs a chart file"),
        ("render in.json -o x --theme blue", "is not a theme; use "),
        ("render in.json -o x --width wide", "not a number"),
        ("render in.json -o x --width NaN", "not a number"),
        ("render a b -o x", "one chart file"),
        (
            "render in.json -o x --bogus",
            "render has no option \"--bogus\"",
        ),
        ("draw", "unknown command \"draw\""),
        ("doctor now", "doctor takes no arguments"),
        ("forms x", "forms takes no arguments"),
        ("--licence x", "--licence takes no arguments"),
        ("check --tags", "check has no option \"--tags\""),
        ("open", "open needs a card id"),
        ("card", "card needs a chart file"),
    ] {
        let e = parse_args(&args(a)).unwrap_err();
        assert!(e.why.contains(want), "{a}: {e:?}");
        assert!(!e.why.contains('\n'));
    }
    let hostile = vec!["\u{1b}]52;c;aGk=\u{7}".to_string()];
    let e = parse_args(&hostile).unwrap_err();
    for line in e.lines().lines() {
        assert!(!line.chars().any(tiles_intent::forbidden), "{e:?}");
    }
}

#[test]
fn an_intent_file_of_the_payload_limit_is_read_and_one_byte_more_is_refused() {
    let limit = tiles_intent::MAX_PAYLOAD_BYTES;
    let dir = std::env::temp_dir().join(format!("tiles-cli-limit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (at, over) = (dir.join("at.json"), dir.join("over.json"));
    std::fs::write(&at, " ".repeat(limit)).unwrap();
    std::fs::write(&over, " ".repeat(limit + 1)).unwrap();
    assert_eq!(read_input(at.to_str().unwrap()).map(|s| s.len()), Ok(limit));
    let refused = read_input(over.to_str().unwrap()).unwrap_err();
    assert!(refused.contains("byte limit"), "{refused}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn writes_replace_the_target_and_leave_no_temporary_file() {
    let dir = std::env::temp_dir().join(format!("tiles-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("card.png");
    write_atomic(&out, b"one").unwrap();
    write_atomic(&out, b"two").unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"two");
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn render_writes_the_card_and_each_entrance_frame() {
    let dir = std::env::temp_dir().join(format!("tiles-cli-frames-{}", std::process::id()));
    let intent = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tiles-engine/tests/intents/column.json");
    let r = Render {
        input: intent.to_string_lossy().into_owned(),
        output: dir.join("card.png"),
        opts: Options::default(),
        themed: true,
        scale: 0.5,
        frames: Some(dir.join("frames")),
        timings: false,
    };
    std::fs::create_dir_all(&dir).unwrap();
    let report = render(&r, &[]).unwrap();
    assert!(report.contains("10 frames"), "{report}");
    for i in 0..10 {
        let png = std::fs::read(dir.join(format!("frames/frame-{i:02}.png"))).unwrap();
        assert!(png.starts_with(b"\x89PNG"), "frame {i}");
    }
    assert_eq!(std::fs::read_dir(dir.join("frames")).unwrap().count(), 10);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A registered source that answers with whatever text it was given.
struct Echo(&'static str, String);

impl Source for Echo {
    fn name(&self) -> &'static str {
        self.0
    }

    fn usage(&self) -> &'static str {
        "tiles echo <text>"
    }

    fn doctor(&self) -> Vec<String> {
        vec![format!("echo: {}", self.1)]
    }

    fn command(&self, args: &[String]) -> Result<String, String> {
        if args.is_empty() {
            Err(format!("no text\n{}", self.1))
        } else {
            Ok(format!("{}\n{}", args.join(" "), self.1))
        }
    }
}

#[test]
fn a_registered_source_gets_its_command_usage_and_doctor_lines() {
    let echo = Echo("echo", "ok".into());
    let sources: [&dyn Source; 1] = [&echo];
    assert_eq!(
        parse(&args("echo hello there"), &["echo"]),
        Ok(Command::Source(0, args("hello there")))
    );
    assert_eq!(
        source_command(sources[0], &args("hello"), None),
        Ok("hello\nok".to_string())
    );
    let overview = help::overview(&sources);
    assert!(
        overview.contains("\nMore data sources\n  tiles echo <text>\n"),
        "{overview}"
    );
    let run = help::command("run", &["echo"]).unwrap();
    assert!(run.contains("\n  --allow-echo "), "{run}");
    assert_eq!(source_lines(&sources), vec!["echo: ok".to_string()]);
    assert_eq!(
        parse_args(&args("echo")).unwrap_err().why,
        "unknown command \"echo\""
    );
}

#[test]
fn update_takes_its_own_arguments() {
    assert_eq!(
        parse_args(&args("update --check")),
        Ok(Command::Update(args("--check")))
    );
    assert_eq!(parse_args(&args("update")), Ok(Command::Update(vec![])));
    let help = help::command("update", &[]).unwrap();
    assert!(
        help.contains(
            "\nusage: tiles update [--check] [--allow-older] [--channel stable|nightly] [<tag>]\n"
        ),
        "{help}"
    );
}

#[test]
fn a_source_never_takes_a_built_in_command() {
    assert_eq!(parse(&args("doctor"), &["doctor"]), Ok(Command::Doctor));
    assert!(parse(&args("doctor now"), &["doctor"]).is_err());
}

#[test]
fn a_sources_text_reaches_the_terminal_plain() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for entry in json["entries"].as_array().unwrap() {
        let entry = entry.as_str().unwrap().to_string();
        let echo = Echo("echo", entry.clone());
        let sources: [&dyn Source; 1] = [&echo];
        let shown = [
            source_command(sources[0], std::slice::from_ref(&entry), None).unwrap(),
            source_command(sources[0], &[], None).unwrap_err(),
            source_lines(&sources).join("\n"),
        ];
        for text in shown {
            let unsafe_char = text
                .chars()
                .find(|&c| c != '\n' && tiles_intent::forbidden(c));
            assert_eq!(unsafe_char, None, "{entry:?} gave {text:?}");
        }
    }
}

/// A source its own `setup` command configures, as `tiles warehouse setup`
/// does.
struct Settable(std::cell::Cell<bool>);

impl Source for Settable {
    fn name(&self) -> &'static str {
        "warehouse"
    }

    fn usage(&self) -> &'static str {
        "tiles warehouse setup"
    }

    fn doctor(&self) -> Vec<String> {
        Vec::new()
    }

    fn command(&self, _: &[String]) -> Result<String, String> {
        self.0.set(true);
        Ok("saved".into())
    }

    fn offer(&self) -> Option<tiles_mcp::source::Offer> {
        self.0.get().then(|| tiles_mcp::source::Offer {
            name: "warehouse",
            origin: "BigQuery",
            tools: vec![tiles_mcp::source::Tool {
                name: "warehouse_models",
                title: "t",
                description: "d",
                input: serde_json::json!({}),
            }],
            instruction: String::new(),
            chart_line: String::new(),
            tool_timeout: std::time::Duration::from_secs(300),
        })
    }
}

#[test]
fn a_source_its_command_configures_makes_every_install_ask() {
    let root = std::env::temp_dir().join(format!("tiles-cli-settable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dirs = crate::install::Dirs {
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
        &crate::install::pi_extension(&root).join("tool.json"),
        b"{}",
    )
    .unwrap();
    crate::addons::write_file(
        &root.join("codex/config.toml"),
        b"[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n",
    )
    .unwrap();
    let source = Settable(std::cell::Cell::new(false));
    let said = source_command(&source, &args("setup"), Some(&dirs)).unwrap();
    assert!(
        said.starts_with("saved\nset the Tiles tools to ask in "),
        "{said}"
    );
    assert!(
        said.contains("\nset tool_timeout_sec = 330 for Codex's tiles server in "),
        "Codex waits out the source's 300 s: {said}"
    );
    let codex: toml::Table = std::fs::read_to_string(root.join("codex/config.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        codex["mcp_servers"]["tiles"]["default_tools_approval_mode"].as_str(),
        Some("prompt")
    );
    assert_eq!(
        codex["mcp_servers"]["tiles"]["tool_timeout_sec"].as_integer(),
        Some(330)
    );
    assert!(
        said.ends_with("\nPi's installed Tiles extension predates this and has no warehouse tools; run tiles install pi to add them"),
        "{said}"
    );
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("xdg/opencode/config.json")).unwrap())
            .unwrap();
    assert_eq!(config["permission"]["tiles_chart"], "ask");
    assert_eq!(config["permission"]["tiles_warehouse_models"], "ask");
    assert_eq!(
        source_command(&source, &args("setup"), Some(&dirs)).unwrap(),
        "saved",
        "a source already configured changes nothing"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn render_fetches_a_warehouse_query_only_through_a_configured_source() {
    let dir = std::env::temp_dir().join(format!("tiles-cli-render-wh-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let intent = dir.join("intent.json");
    std::fs::write(
        &intent,
        r#"{"v":1,"form":"column","title":"T","fields":{"x":"a","y":"b"},"data":{"warehouse":{"sql":"SELECT 'x' AS a, 1 AS b"}}}"#,
    )
    .unwrap();
    let r = Render {
        input: intent.to_string_lossy().into_owned(),
        output: dir.join("card.png"),
        opts: Options::default(),
        themed: true,
        scale: 0.5,
        frames: None,
        timings: false,
    };
    let e = render(&r, &[]).unwrap_err();
    assert_eq!(
        e,
        "warehouse: no warehouse is configured for Tiles; tiles doctor says how to set one up"
    );
    let unconfigured = Settable(std::cell::Cell::new(false));
    assert_eq!(render(&r, &[&unconfigured]).unwrap_err(), e);
    assert!(!dir.join("card.png").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pi_lists_a_sources_tools_only_while_it_is_configured() {
    let source = Settable(std::cell::Cell::new(false));
    let tools = |source: &Settable| {
        let spec = crate::addons::Spec {
            tiles: "/opt/tiles".into(),
            draw: tiles_mcp::instructions::Draw::Image,
            reach: crate::serve::reach(&[source], false),
            env: Vec::new(),
            forward: false,
            describe_omni: true,
            forms: Vec::new(),
        };
        crate::addons::pi_tool(&spec)["tools"].clone()
    };
    assert_eq!(tools(&source), serde_json::json!([]));
    source.command(&args("setup")).unwrap();
    assert_eq!(
        tools(&source),
        serde_json::json!([{ "name": "warehouse_models", "description": "d", "inputSchema": {} }])
    );
}

#[test]
fn licence_prints_the_code_design_and_font_licences() {
    assert_eq!(parse_args(&args("--licence")), Ok(Command::Licence));
    assert!(parse_args(&args("--licence now")).is_err());
    let text = super::licence_lines();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].starts_with("Code: FSL-1.1-ALv2"), "{text}");
    assert!(lines[2].contains("SIL Open Font License 1.1"), "{text}");
    assert!(!text.contains("placeholder"), "{text}");
    let pack = tiles_engine::SEAL_SOURCE.strip_prefix("pack ");
    assert_eq!(
        lines[1].starts_with("Design pack "),
        pack.is_some(),
        "{text}"
    );
    // Only the house pack is under the design licence; the plain theme a
    // build from source draws is part of the code (ADR-040).
    assert_eq!(
        lines[1].contains("the Tiles Design Licence"),
        pack.is_some(),
        "{text}"
    );
}

/// Every command this build has, as `tiles --help` and the parser know them.
fn every_command() -> Vec<&'static str> {
    let mut names = vec![
        "setup", "run", "check", "doctor", "update", "theme", "open", "copy", "save", "cache",
        "install", "shell", "omni", "render", "forms", "card", "mcp", "replay",
    ];
    // A nightly build and one with debug assertions have the pane, listed
    // after `save` (ADR-197).
    if cfg!(any(debug_assertions, feature = "nightly")) {
        names.insert(9, "pane");
    }
    names
}

#[test]
fn every_command_answers_help_and_dash_h() {
    for name in every_command() {
        for flag in ["--help", "-h"] {
            assert_eq!(
                parse_args(&args(&format!("{name} {flag}"))),
                Ok(Command::HelpFor(name.to_string())),
                "{name} {flag}"
            );
        }
        for help in ["help", "--help", "-h"] {
            assert_eq!(
                parse_args(&args(&format!("{help} {name}")))
                    .unwrap_err()
                    .lines(),
                format!("tiles: {help} takes no arguments\nSee tiles {name} --help."),
            );
        }
        let text = help::command(name, &[]).unwrap();
        assert!(text.starts_with(&format!("tiles {name} ")), "{text}");
        assert!(text.contains(&format!("\nusage: tiles {name}")), "{text}");
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "{name}: {line}");
        }
    }
    // A flag after the options goes to the tool, even --help.
    assert_eq!(
        parse_args(&args("run --allow-omni claude --help")),
        Ok(Command::Run(args("--allow-omni claude --help")))
    );
    assert_eq!(
        parse_args(&args("run --terminal kitty -h")),
        Ok(Command::HelpFor("run".into()))
    );
    assert_eq!(
        parse_args(&args("run --from-shell claude -h")),
        Ok(Command::Run(args("--from-shell claude -h")))
    );
}

#[test]
fn the_list_of_commands_names_each_once_in_a_new_users_order() {
    let text = help::overview(&[]);
    let at = |name: &str| {
        let line = format!("\n  tiles {name} ");
        assert_eq!(text.matches(&line).count(), 1, "{name}: {text}");
        text.find(&line).unwrap()
    };
    let order: Vec<usize> = every_command()
        .iter()
        .filter(|n| **n != "replay")
        .map(|n| at(n))
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    for line in text.lines() {
        assert!(line.chars().count() <= 80, "{line}");
    }
    assert!(!text.contains("harness"), "{text}");
    assert!(!text.contains("intent"), "{text}");
}

#[test]
fn a_usage_error_is_one_line_and_a_pointer_to_help() {
    for (a, help) in [
        ("render x.json", "See tiles render --help."),
        ("doctor x", "See tiles doctor --help."),
        ("cache", "See tiles cache --help."),
        ("foo", "See tiles --help."),
        ("help foo", "See tiles --help."),
        ("help run extra", "See tiles run --help."),
    ] {
        let lines = parse_args(&args(a)).unwrap_err().lines();
        let lines: Vec<&str> = lines.lines().collect();
        assert_eq!(lines.len(), 2, "{a}: {lines:?}");
        assert!(lines[0].starts_with("tiles: "), "{a}: {lines:?}");
        assert_eq!(lines[1], help, "{a}");
    }
    assert_eq!(
        parse_args(&args("render x.json")).unwrap_err().lines(),
        "tiles: render needs -o <out.png>\nSee tiles render --help."
    );
}

#[test]
fn help_before_a_sources_name_points_at_its_own_help() {
    assert_eq!(
        parse(&args("help warehouse"), &["warehouse"])
            .unwrap_err()
            .lines(),
        "tiles: help takes no arguments\nSee tiles warehouse --help."
    );
    assert_eq!(
        parse(&args("help warehouse"), &[]).unwrap_err().lines(),
        "tiles: unknown command \"warehouse\"\nSee tiles --help."
    );
}

#[test]
fn install_takes_dry_run_on_either_side_of_the_tool() {
    for a in ["--dry-run claude", "claude --dry-run"] {
        assert_eq!(
            install_args(&args(a)),
            Ok((harness::Harness::Claude, true)),
            "{a}"
        );
    }
    assert_eq!(
        install_args(&args("claude")),
        Ok((harness::Harness::Claude, false))
    );
    for (a, why) in [
        ("claude extra", "install takes one coding tool"),
        ("claude --bogus", "install has no option \"--bogus\""),
        (
            "",
            "install needs a coding tool: claude, codex, opencode or pi",
        ),
        (
            "vim",
            "\"vim\" is not a coding tool Tiles supports; use claude, codex, opencode or pi",
        ),
    ] {
        assert_eq!(install_args(&args(a)), Err(why.to_string()), "{a}");
    }
}

#[test]
fn licence_takes_either_spelling() {
    assert_eq!(parse_args(&args("--licence")), Ok(Command::Licence));
    assert_eq!(parse_args(&args("--license")), Ok(Command::Licence));
}

#[test]
fn a_refusal_about_the_whole_chart_names_the_file() {
    assert_eq!(
        named(
            "arguments: not a valid chart: expected value at line 1 column 1",
            "x.json"
        ),
        "x.json is not a valid chart: expected value at line 1 column 1"
    );
    assert_eq!(
        named("arguments: has no form, fields or data", "x.json"),
        "x.json: has no form, fields or data"
    );
    assert_eq!(
        named("arguments: larger than the 2 byte limit", "-"),
        "stdin: larger than the 2 byte limit"
    );
    assert_eq!(named("title: too long", "x.json"), "title: too long");
}

/// `tiles --help` as a new user reads it, pinned whole: a nightly build and
/// one with debug assertions name the pane among the cards' commands, and a
/// stable release does not (ADR-197).
#[test]
fn the_list_of_commands_reads_as_pinned() {
    let text = help::overview(&[]);
    let pane = if cfg!(any(debug_assertions, feature = "nightly")) {
        "  tiles pane          show a card as an interactive dashboard\n"
    } else {
        ""
    };
    assert_eq!(
        text,
        format!(
            "\
Tiles draws charts in your terminal for Claude Code, Codex, OpenCode and Pi.

usage: tiles <command> [<options>]

Start here
  tiles setup         add Tiles to every coding tool on your PATH
  tiles run           start a coding tool with Tiles
  tiles check         test how cards draw in this terminal
  tiles doctor        show what Tiles found, and what to fix
  tiles update        install a newer release of Tiles

Cards
  tiles theme         list the themes, or switch to one
  tiles open          show a card again and print its file
  tiles copy          put a card's picture on the clipboard
  tiles save          save a card's picture to Downloads
{pane}  tiles cache clear   delete every saved card

Set up by hand
  tiles install       add Tiles to one coding tool
  tiles shell off     undo setup's change to your shell
  tiles omni set-key  connect your Omni account

For scripts and add-ons
  tiles render        draw a chart file to a PNG
  tiles forms         list the chart forms and when to use each
  tiles card          draw one card (the Pi extension runs this)
  tiles mcp           the MCP server (coding tools start it)

tiles <command> --help shows what a command does and its options.
tiles --version prints the version, and tiles --licence the licences."
        )
    );
}

/// `tiles setup --help`, pinned whole.
#[test]
fn setup_help_reads_as_pinned() {
    assert_eq!(
        help::command("setup", &[]).unwrap(),
        "\
tiles setup adds Tiles to every coding tool on your PATH, so cards draw when you
start one in a new terminal tab. It lists what it will change and asks once.

usage: tiles setup [--yes] [--dry-run] [--verbose]
       tiles setup --scale <1|2|3|4|auto> [--dry-run]
       tiles setup --auto [--tools]

options:
  --yes             change without asking
  --dry-run         list what would change, and change nothing
  --verbose         list each file a step changes
  --scale <n|auto>  save the display scale cards are drawn at where the terminal
                    proves none, and set up nothing else; auto forgets it
  --auto            set up without asking, read nothing from the keyboard, and
                    print one line of what was set up; install.sh and tiles
                    update run it
  --tools           with --auto, set up the coding tools alone, add no line to a
                    startup file, and print nothing when nothing needed it"
    );
}

/// A reader that takes its first line and is then gone, as `head -1` is.
struct Head(Vec<u8>);

impl std::io::Write for Head {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.0.contains(&b'\n') {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        let line = b
            .iter()
            .position(|&c| c == b'\n')
            .map_or(b.len(), |i| i + 1);
        self.0.extend_from_slice(&b[..line]);
        Ok(line)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn doctor_stops_printing_when_its_reader_is_gone() {
    let text = "tiles 0.4.0\nterminal: kitty\ncache: /tmp/cards, 0 saved";
    let mut whole = Vec::new();
    assert_eq!(
        print_doctor(&mut whole, text),
        std::process::ExitCode::SUCCESS
    );
    assert_eq!(whole, format!("{text}\n").into_bytes());
    let mut head = Head(Vec::new());
    assert_eq!(
        print_doctor(&mut head, text),
        std::process::ExitCode::FAILURE
    );
    assert_eq!(head.0, b"tiles 0.4.0\n");
}
