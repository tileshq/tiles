//! `tiles open <id>` (ADR-021, ADR-023): in a plain shell it tells a person
//! where the card is, drawn again only in a new theme, with the window
//! turned off here; inside `tiles run` it prints what the chart tool would.
//! A card drawn from Omni rows leaves no row on disk, so only the session
//! that fetched them draws it again (ADR-027).

use std::path::Path;
use std::process::Command;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn tiles(dir: &Path, args: &[&str], draw: Option<&str>) -> String {
    let mut cmd = Command::new(TILES);
    cmd.args(args)
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env_remove("TILES_THEME")
        .env_remove("TILES_SESSION")
        .env_remove("TILES_DRAW")
        .env("TILES_WINDOW", "off");
    if let Some(d) = draw {
        cmd.env("TILES_DRAW", d);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn open_in_a_shell_names_the_redrawn_card_and_its_file() {
    let dir = std::env::temp_dir().join(format!("tiles-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let card: serde_json::Value = serde_json::from_str(&tiles(
        &dir,
        &["card", intent.to_str().unwrap()],
        Some("image"),
    ))
    .unwrap();
    let id = card["card"].as_str().unwrap();
    tiles(&dir, &["theme", "light"], None);

    let said = tiles(&dir, &["open", id], None);
    let (head, path) = said.trim_end().split_once(": ").unwrap();
    let new = head
        .strip_prefix("Card ")
        .and_then(|h| h.strip_suffix(" in light"))
        .unwrap_or_else(|| panic!("{said}"));
    assert_ne!(new, id, "a new card");
    assert_eq!(
        Path::new(path),
        dir.join("cache").join(format!("cards/{new}.png"))
    );
    assert!(Path::new(path).is_file());
    assert!(!said.contains("sees the chart"), "{said}");
    let again = tiles(&dir, &["open", new], None);
    assert!(
        again.starts_with(&format!("Card {new} in light: ")),
        "already light, so the same card: {again}"
    );

    let said = tiles(&dir, &["open", id], Some("block"));
    assert!(said.contains("Tiles drew"), "{said}");
    assert!(said.lines().any(|l| l.starts_with("[tile:")), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The person's own line keeps the settings file's path, in an answer and in
/// an error; the same binary's `theme` tells the model neither.
#[test]
fn theme_tells_the_person_the_settings_file_and_the_model_only_that_it_was_saved() {
    use std::io::Write as _;
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("tiles-theme-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("planted-acct");
    let file = home.join(".config/tiles/config.json");
    let command = |args: &[&str]| {
        let mut cmd = Command::new(TILES);
        cmd.args(args)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_UPDATE_CHECK", "off");
        cmd
    };
    let model = || {
        let mut child = command(&["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let call = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "theme", "arguments": { "name": "light" } } });
        writeln!(child.stdin.take().unwrap(), "{call}").unwrap();
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(
            !said.contains('/') && !said.contains("planted-acct"),
            "{said}"
        );
        said
    };

    let out = command(&["theme", "light"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    let saved = format!("Theme set to light, saved in {}. The next", file.display());
    assert!(said.starts_with(&saved), "{said}");
    let said = model();
    assert!(
        said.contains("Theme set to light and saved. The next"),
        "{said}"
    );

    std::fs::remove_dir_all(&home).unwrap();
    std::fs::create_dir_all(file.join("kept")).unwrap();
    let out = command(&["theme", "light"]).output().unwrap();
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with(&format!("tiles: cannot save {}: ", file.display())),
        "{said}"
    );
    let said = model();
    assert!(said.contains("cannot save the settings file: "), "{said}");

    std::fs::remove_dir_all(&home).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".config"), "").unwrap();
    let out = command(&["theme", "light"]).output().unwrap();
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with(&format!("tiles: cannot create {}: ", file.display())),
        "{said}"
    );
    let said = model();
    assert!(
        said.contains("cannot create the settings folder: "),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A cache that cannot be made: the person's own lines name it, and the
/// answers a model reads, `tiles mcp`'s and the `tiles card` behind Pi's
/// extension, do not.
#[test]
fn a_cache_that_cannot_be_made_is_named_to_the_person_and_never_to_the_model() {
    use std::io::Write as _;
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("tiles-cache-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("planted-acct");
    std::fs::create_dir_all(&home).unwrap();
    let cache = home.join("cache");
    std::fs::write(&cache, "").unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let intent: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(intent).unwrap()).unwrap();
    let run = |args: &[&str], stdin: &serde_json::Value| {
        let mut child = Command::new(TILES)
            .args(args)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env("TILES_CACHE_DIR", &cache)
            .env("TILES_CONFIG_DIR", dir.join("config"))
            .env("TILES_UPDATE_CHECK", "off")
            .env("TILES_WINDOW", "off")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A command that reads no input may be gone already.
        let _ = writeln!(child.stdin.take().unwrap(), "{stdin}");
        let out = child.wait_with_output().unwrap();
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };

    let call = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "chart", "arguments": intent } });
    for (args, stdin) in [(&["mcp"][..], &call), (&["card", "-"][..], &intent)] {
        let (said, _) = run(args, stdin);
        assert!(said.contains("cannot create the cache: "), "{said}");
        assert!(
            !said.contains('/') && !said.contains("planted-acct"),
            "{said}"
        );
    }
    let person = format!("tiles: cannot create the cache {}: ", cache.display());
    for args in [&["open", "a1b2c3"][..], &["cache", "clear"][..]] {
        let (_, said) = run(args, &serde_json::Value::Null);
        assert!(said.starts_with(&person), "{args:?}: {said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const BLOCK: &[(&str, &str)] = &[("TILES_DRAW", "block")];
const IMAGE: &[(&str, &str)] = &[("TILES_DRAW", "image")];
const TEXT: &[(&str, &str)] = &[("TILES_DRAW", "text")];

/// The cache in `dir`, under a home named for an account.
fn planted_cache(dir: &Path) -> std::path::PathBuf {
    dir.join("planted-acct/tiles-cache")
}

/// What `tiles <args>` prints on `route`, with `stdin`, from that home.
fn said(dir: &Path, args: &[&str], route: &[(&str, &str)], stdin: &str) -> String {
    use std::io::Write as _;
    use std::process::Stdio;

    let mut child = Command::new(TILES)
        .args(args)
        .env_clear()
        .env("HOME", dir.join("planted-acct"))
        .env("PATH", "/usr/bin:/bin")
        .env("TILES_CACHE_DIR", planted_cache(dir))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_WINDOW", "off")
        .envs(route.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that reads no input may be gone already.
    let _ = writeln!(child.stdin.take().unwrap(), "{stdin}");
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The chart asked for.
fn column() -> serde_json::Value {
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    serde_json::from_str(&std::fs::read_to_string(intent).unwrap()).unwrap()
}

/// What Pi's extension reads of it.
fn pi_card(dir: &Path, route: &[(&str, &str)]) -> serde_json::Value {
    let out = said(dir, &["card", "-"], route, &column().to_string());
    serde_json::from_str(&out).unwrap()
}

/// The MCP server's answer to `method`.
fn mcp(dir: &Path, route: &[(&str, &str)], method: &str) -> serde_json::Value {
    let ask = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": method,
        "params": { "name": "chart", "arguments": column() } });
    let out = said(dir, &["mcp"], route, &ask.to_string());
    serde_json::from_str(&out).unwrap()
}

/// Asks for a chart on `route` as `harness` does, or as a client `tiles run`
/// did not start where there is none: Pi through `tiles card`, the rest
/// through `tiles mcp` with what `tiles run` puts in that server's
/// environment. The line is there as `kept` says; with none, neither the
/// result nor the instruction names any path, and where the instruction asks
/// for one the result holds it. The id is in every result, and `tiles open
/// <id>` gives a person the file.
fn check(name: &str, harness: Option<&str>, routes: &[(&[(&str, &str)], bool)]) {
    let dir = std::env::temp_dir().join(format!("tiles-png-path-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = planted_cache(&dir);
    std::fs::create_dir_all(&cache).unwrap();

    // Every route is tried before the test fails, so one run names them all.
    let mut wrong = Vec::new();
    for (route, kept) in routes {
        let who = format!("{harness:?}, {route:?}");
        let mut env = route.to_vec();
        env.extend(harness.map(|h| ("TILES_HARNESS", h)));
        let text = if harness == Some("pi") {
            let card = pi_card(&dir, route);
            // Pi's renderResult draws from `details.png`, which is this key.
            let png = Path::new(card["png"].as_str().unwrap());
            assert!(png.is_absolute() && png.is_file(), "{who}: {card}");
            card["text"].as_str().unwrap().to_string()
        } else {
            let result = &mcp(&dir, &env, "tools/call")["result"];
            assert_eq!(result["isError"], false, "{who}: {result}");
            result["content"][0]["text"].as_str().unwrap().to_string()
        };
        let at = text.find("(id ").unwrap() + 4;
        let id = &text[at..at + 6];
        let file = cache.join(format!("cards/{id}.png"));
        assert!(file.is_file(), "{who}: {text}");
        // Pi's instruction is in its tool.json, which addons.rs tests.
        let told = if harness == Some("pi") {
            String::new()
        } else {
            mcp(&dir, &env, "initialize")["result"]["instructions"].to_string()
        };
        if *kept {
            if !text.contains(&format!("\n  PNG: {}\n", file.display())) {
                wrong.push(format!("{who}: no PNG line"));
            }
        } else {
            if text.contains("planted-acct")
                || text.contains("PNG")
                || text.split_whitespace().any(|w| w.starts_with('/'))
            {
                wrong.push(format!("{who}: the result names the file"));
            }
            if told.contains("PNG") {
                wrong.push(format!("{who}: the instruction asks for the file"));
            }
            let answer = format!(
                "If the user asks where its file is, tell them to run `tiles open {id}`, which prints the path."
            );
            if !text.contains(&answer) {
                wrong.push(format!(
                    "{who}: nothing says what answers where the file is"
                ));
            }
        }
        assert_eq!(
            said(&dir, &["open", id], &[], ""),
            format!("Card {id} in dark: {}\n", file.display()),
            "{who}"
        );
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opencode_is_given_no_file_where_the_picture_shows() {
    let routes = [(BLOCK, false), (TEXT, true)];
    check("opencode", Some("opencode"), &routes);
}

#[test]
fn codex_is_given_no_file_where_the_picture_shows() {
    let routes = [(BLOCK, false), (TEXT, true)];
    check("codex", Some("codex"), &routes);
}

#[test]
fn pi_is_given_no_file_where_the_picture_shows() {
    let routes = [(BLOCK, false), (IMAGE, false), (TEXT, true)];
    check("pi", Some("pi"), &routes);
}

/// The mod finds a resumed session's cards by the line, whatever route drew
/// them.
#[test]
fn claude_code_keeps_the_file_on_every_route() {
    let routes = [(BLOCK, true), (IMAGE, true), (TEXT, true)];
    check("claude", Some("claude"), &routes);
}

/// A client `tiles run` did not name keeps the line too, an unknown name
/// included.
#[test]
fn an_unknown_client_keeps_the_file_on_every_route() {
    let routes = [(BLOCK, true), (IMAGE, true), (TEXT, true), (&[][..], true)];
    check("unnamed", None, &routes);
    for name in ["", "Codex", "opencode ", "other"] {
        check("other", Some(name), &routes);
    }
}

/// `tiles open` is a person's own command, so inside `tiles run` too its
/// answer keeps the line on every route.
#[test]
fn open_in_a_session_keeps_the_file_on_every_route() {
    let dir = std::env::temp_dir().join(format!("tiles-open-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(planted_cache(&dir)).unwrap();
    let card = pi_card(&dir, IMAGE);
    let id = card["card"].as_str().unwrap();
    let line = format!("\n  PNG: {}/cards/", planted_cache(&dir).display());
    for route in [BLOCK, IMAGE, TEXT] {
        let text = said(&dir, &["open", id], route, "");
        assert!(text.contains(&line), "{route:?}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Once the composed screen gave session abc up (ADR-230), `tiles open`
/// run inside it answers on the text route: no block whose rows would show
/// raw, the PNG's path to give, and the line that says why, with no claim
/// that the terminal shows no pictures.
#[test]
fn open_after_the_composed_screen_gave_up_writes_no_block() {
    let dir = std::env::temp_dir().join(format!("tiles-open-gave-up-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(planted_cache(&dir)).unwrap();
    let card = pi_card(&dir, IMAGE);
    let id = card["card"].as_str().unwrap();
    let route = &[
        ("TILES_DRAW", "block"),
        ("TILES_SESSION", "0000000000000abc"),
    ][..];
    let before = said(&dir, &["open", id], route, "");
    assert!(
        before.contains("\n```tiles\n") && before.contains("[tile:"),
        "{before}"
    );
    std::fs::write(planted_cache(&dir).join("gave-up-0000000000000abc"), "").unwrap();
    let after = said(&dir, &["open", id], route, "");
    for absent in ["\n```tiles\n", "[tile:", "This terminal shows no pictures"] {
        assert!(!after.contains(absent), "{absent}\n{after}");
    }
    for present in [
        "Tiles stopped drawing cards in this terminal for the rest of this session",
        " The card was saved as a PNG; give the user its path.",
    ] {
        assert!(after.contains(present), "{present}\n{after}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const KEY: &str = "omni_planted_key_7Yq2xL9vR4";
const PLANTED: [&str; 4] = [
    "Planted Region 7Yq2xL9vR4",
    "918273.25",
    "Second Planted Row",
    "64.125",
];

// ADR-027: an Omni card's call file carries the call, the geometry and the
// topic, never a row. This test process stands in for the session that
// fetched the rows; `tiles open` runs as another process after it.
#[test]
fn an_omni_card_leaves_no_row_on_disk_and_opens_as_drawn_after_its_session() {
    use tiles_mcp::cache::Cache;
    use tiles_mcp::card::{self, EnginePainter, Look, Theme};
    use tiles_omni::replay::{Exchange, ReplayServer, recorded};

    let dir = std::env::temp_dir().join(format!("tiles-open-omni-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = format!(
        r#"[{{"orders.region":"{}","orders.revenue":{}}},{{"orders.region":"{}","orders.revenue":{}}}]"#,
        PLANTED[0], PLANTED[1], PLANTED[2], PLANTED[3]
    );
    let server = ReplayServer::start(
        KEY,
        std::iter::once(Exchange::new("POST", "/v1/query/run", 200, rows))
            .chain(recorded())
            .collect(),
    );
    let client = tiles_omni::OmniClient::new(server.config());
    let fetch = |q: card::Query<'_>, _: std::time::Instant| match q {
        card::Query::Omni(s) => client
            .query(s)
            .map(card::Fetched::omni)
            .map_err(|e| e.to_string()),
        card::Query::Warehouse(_) | card::Query::File(_) => Err("no warehouse".to_string()),
    };
    let intent = serde_json::json!({
        "v": 1, "form": "bar", "title": "One region leads revenue",
        "fields": { "x": "orders.region", "y": "orders.revenue" },
        "data": { "omni": { "topic": "orders", "fields": ["orders.region", "orders.revenue"] } }
    });
    let cache = Cache::open(&dir.join("cache")).unwrap();
    let painter = EnginePainter::new().unwrap();
    let drawn = card::make(
        &intent.to_string(),
        &painter,
        &fetch,
        &cache,
        &Look::default(),
    )
    .unwrap();
    assert_eq!(drawn.faces[0].fetched.as_deref(), Some("Omni"));
    assert_eq!(server.unrecorded(), []);
    let id = drawn.id;

    let cards = dir.join("cache/cards");
    let mut written = 0;
    for entry in std::fs::read_dir(&cards).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "png") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for value in PLANTED {
            assert!(
                !text.contains(value),
                "{value} in {}: {text}",
                path.display()
            );
        }
        written += 1;
    }
    assert_eq!(written, 2, "the geometry and the call");
    let call: serde_json::Value =
        serde_json::from_slice(&std::fs::read(cards.join(format!("{id}.call.json"))).unwrap())
            .unwrap();
    assert_eq!(call["omni"], serde_json::json!([true]));
    assert_eq!(call["call"]["data"]["omni"]["topic"], "orders");

    // Inside the session the rows are in memory, so the card changes theme
    // in place, and still no row reaches the disk.
    card::redraw(&id, &painter, &cache, Theme::from_name("light").unwrap()).unwrap();
    for name in [format!("{id}.json"), format!("{id}.call.json")] {
        let text = std::fs::read_to_string(cards.join(name)).unwrap();
        assert!(PLANTED.iter().all(|v| !text.contains(v)), "{text}");
    }
    drop(cache);

    tiles(&dir, &["theme", "dark"], None);
    let note = format!(
        "Card {id} was drawn from Omni rows, which Tiles keeps only in the memory of the session \
         that fetched them, so only that session can draw it again in another theme; ask for the \
         chart again to see it in dark."
    );
    let png = cards.join(format!("{id}.png"));
    let expected = format!("Card {id} in light: {}\n{note}\n", png.display());
    assert_eq!(tiles(&dir, &["open", &id], None), expected);
    assert_eq!(
        tiles(&dir, &["open", &id], Some("block")),
        expected,
        "inside tiles run too, the card as drawn"
    );
    let left: Vec<_> = std::fs::read_dir(&cards)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .collect();
    assert_eq!(left.len(), 1, "no new card was drawn");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The real `tiles open` window on macOS, with its Download button pressed
/// by the window itself (`TILES_WINDOW_PRESS=save`, which only this check
/// sets): the window must come up, and the card's PNG land in the
/// Downloads folder of a throwaway home. CI runs it on a throwaway macOS
/// runner with `TILES_WINDOW_TEST` set; anywhere else it does nothing.
#[test]
#[ignore = "opens a window: run by CI's window step on a throwaway macOS runner"]
#[cfg(target_os = "macos")]
fn the_real_window_saves_the_card_when_its_download_button_is_pressed() {
    use std::time::{Duration, Instant};

    if std::env::var_os("TILES_WINDOW_TEST").is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("tiles-open-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let card: serde_json::Value = serde_json::from_str(&tiles(
        &dir,
        &["card", intent.to_str().unwrap()],
        Some("image"),
    ))
    .unwrap();
    let id = card["card"].as_str().unwrap();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let started = Instant::now();
    let out = Command::new(TILES)
        .args(["open", id])
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env("HOME", &home)
        .env("TILES_WINDOW_PRESS", "save")
        .env("TILES_UPDATE_CHECK", "off")
        .env_remove("TILES_THEME")
        .env_remove("TILES_SESSION")
        .env_remove("TILES_DRAW")
        .env_remove("TILES_RUN")
        .env_remove("TILES_WINDOW")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("Opened in a window of its own"), "{said}");
    println!("the window was up after {:?}", started.elapsed());
    // `Card <id> in <theme>: <path>`: the picture the window shows.
    let shown = said
        .lines()
        .next()
        .and_then(|l| l.split_once(": "))
        .map_or_else(|| panic!("{said}"), |(_, p)| std::fs::read(p).unwrap());
    let downloads = home.join("Downloads");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let saved: Vec<Vec<u8>> = std::fs::read_dir(&downloads)
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "png"))
                    .filter_map(|p| std::fs::read(p).ok())
                    .collect()
            })
            .unwrap_or_default();
        if saved.contains(&shown) {
            assert_eq!(saved.len(), 1, "one press, one file");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the Download press saved no copy of the card in {} ({} file(s) there)",
            downloads.display(),
            saved.len()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("the card was saved after {:?}", started.elapsed());
    let _ = std::fs::remove_dir_all(&dir);
}
