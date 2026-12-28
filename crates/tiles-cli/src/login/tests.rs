//! ADR-074: with a login that is there but cannot be read, or is half set,
//! `tiles install` and `tiles setup` never write what they write with none.

use std::cell::RefCell;
use std::path::PathBuf;

use tiles_mcp::source::Reach;
use tiles_omni::{ConfigError, SecretStore};

use crate::harness::Harness;
use crate::install::{self, Dirs, Step};
use crate::setup::{self, Inputs, Plan};

/// A made-up key; no test prints one.
const KEY: &str = "omni_planted_key_7Yq2xL9vR4";

const ACCOUNT: &str = "api-key@acme.omniapp.co";

fn refused(account: &str, code: Option<i32>) -> ConfigError {
    ConfigError::Keychain {
        account: account.into(),
        code,
    }
}

/// A Keychain whose items are there, missing, or refused as macOS refuses
/// them.
#[derive(Clone)]
struct Store {
    url: Result<Option<&'static str>, ConfigError>,
    key: Result<Option<&'static str>, ConfigError>,
    /// What a search for the key's item answers, which reads no value.
    key_there: Result<bool, ConfigError>,
    /// What a search for any host's key answers.
    any_key: Result<bool, ConfigError>,
}

impl SecretStore for Store {
    fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
        let item = match account {
            "url" => self.url.clone()?,
            ACCOUNT => self.key.clone()?,
            _ => None,
        };
        Ok(item.map(str::to_string))
    }

    fn has(&self, account: &str) -> Result<bool, ConfigError> {
        if account == ACCOUNT {
            self.key_there.clone()
        } else {
            Ok(false)
        }
    }

    fn any_key(&self) -> Result<bool, ConfigError> {
        self.any_key.clone()
    }
}

fn empty() -> Store {
    Store {
        url: Ok(None),
        key: Ok(None),
        key_there: Ok(false),
        any_key: Ok(false),
    }
}

/// A login that is there and cannot be used, or not yet.
struct Case {
    name: &'static str,
    vars: &'static [(&'static str, &'static str)],
    store: Store,
}

/// Each way an installed server's login can be there and not be read.
fn unreadable() -> Vec<Case> {
    const ACME: &str = "https://acme.omniapp.co";
    let keychain = |name, store| Case {
        name,
        vars: &[],
        store,
    };
    let url = |e| Store {
        url: Err(e),
        ..empty()
    };
    let key = |e: ConfigError, key_there| Store {
        url: Ok(Some(ACME)),
        key: Err(e),
        key_there,
        any_key: Ok(true),
    };
    let vars = |name, vars| Case {
        name,
        vars,
        store: empty(),
    };
    // errSecUserCanceled, errSecAuthFailed, errSecInteractionNotAllowed.
    let (denied, failed, locked) = (Some(-128), Some(-25_293), Some(-25_308));
    vec![
        keychain("the URL refused, Deny", url(refused("url", denied))),
        keychain("the URL refused, password", url(refused("url", failed))),
        keychain("the URL, Keychain locked", url(refused("url", locked))),
        keychain("the URL not text", url(refused("url", None))),
        keychain(
            "the key refused, Deny",
            key(refused(ACCOUNT, denied), Ok(true)),
        ),
        keychain(
            "the key, Keychain locked",
            key(refused(ACCOUNT, locked), Err(refused(ACCOUNT, locked))),
        ),
        keychain("the key not text", key(refused(ACCOUNT, None), Ok(true))),
        keychain(
            "a URL with no key",
            Store {
                url: Ok(Some(ACME)),
                ..empty()
            },
        ),
        keychain(
            "a key with no URL",
            Store {
                any_key: Ok(true),
                ..empty()
            },
        ),
        keychain(
            "the search for a key refused",
            Store {
                any_key: Err(refused("api-key", locked)),
                ..empty()
            },
        ),
        keychain(
            "a URL that is none",
            Store {
                url: Ok(Some("acme")),
                ..empty()
            },
        ),
        vars("only TILES_OMNI_URL", &[("TILES_OMNI_URL", ACME)]),
        vars("only TILES_OMNI_API_KEY", &[("TILES_OMNI_API_KEY", KEY)]),
        vars(
            "a TILES_OMNI_URL that is none",
            &[("TILES_OMNI_URL", "acme"), ("TILES_OMNI_API_KEY", KEY)],
        ),
        vars(
            "a half-set Tiles pair over the Omni CLI's",
            &[
                ("TILES_OMNI_URL", ACME),
                ("OMNI_BASE_URL", ACME),
                ("OMNI_API_TOKEN", KEY),
            ],
        ),
        Case {
            name: "the Keychain refused over the Omni CLI's",
            vars: &[("OMNI_BASE_URL", ACME), ("OMNI_API_TOKEN", KEY)],
            store: url(refused("url", denied)),
        },
    ]
}

/// A half-set Omni CLI pair, which only Codex's installed server could use.
const HALF_CLI: [&[(&str, &str)]; 2] = [
    &[("OMNI_BASE_URL", "https://acme.omniapp.co")],
    &[("OMNI_API_TOKEN", KEY)],
];

fn dirs(name: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("tiles-login-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Dirs {
        home: root.join("home"),
        config_home: root.join("xdg"),
        codex_home: root.join("codex"),
    }
}

fn gone(dirs: &Dirs) {
    let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
}

fn env<'a>(vars: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'a {
    |k| {
        vars.iter()
            .find(|(name, _)| *name == k)
            .map(|(_, v)| (*v).to_string())
    }
}

// What the two commands do with a login, the process's environment and
// Keychain replaced.

fn login(vars: &[(&str, &str)], store: &Store) -> super::Found {
    let env = env(vars);
    let present = |k: &str| env(k).is_some_and(|v| !v.trim().is_empty());
    tiles_omni::OmniConfig::find(&env, &present, store)
}

fn note(h: Harness, vars: &[(&str, &str)], store: &Store) -> Option<String> {
    super::note(&login(vars, store), h, false)
}

fn install_steps(h: Harness, dirs: &Dirs, vars: &[(&str, &str)], store: &Store) -> Vec<Step> {
    crate::install_steps(h, dirs, Reach::default(), &login(vars, store), Vec::new()).unwrap()
}

fn setup_plan(h: Harness, dirs: &Dirs, vars: &[(&str, &str)], store: &Store) -> Plan {
    let login = login(vars, store);
    let spec = |h| install::spec(h, crate::this_tiles(), Reach::default(), &login, Vec::new());
    let inputs = Inputs {
        which: &|n| Some(PathBuf::from("/bin").join(n)),
        dirs,
        spec: &spec,
        claude_tiles: &|_| None,
        opencode: &|_| None,
    };
    setup::plan(h, &inputs)
}

// End of what the two commands do.

/// Runs `steps`, `codex mcp add` faked by writing what it writes: the
/// server's table afresh, so any approval mode and `env_vars` are gone.
fn apply(steps: &[Step], dirs: &Dirs) {
    let run = |program: &str, args: &[String]| {
        assert_eq!(program, "codex");
        let vars: Vec<String> = args
            .windows(2)
            .filter(|w| w[0] == "--env")
            .filter_map(|w| w[1].split_once('='))
            .map(|(k, v)| format!("{k} = \"{v}\"\n"))
            .collect();
        let table = format!(
            "[mcp_servers.tiles]\ncommand = \"{}\"\nargs = [\"mcp\"]\n\n[mcp_servers.tiles.env]\n{}",
            crate::this_tiles().display(),
            vars.concat()
        );
        crate::addons::write_file(&dirs.codex_file(), table.as_bytes())
    };
    install::apply(steps, &run).unwrap();
}

fn permission(dirs: &Dirs) -> serde_json::Value {
    let bytes = std::fs::read(dirs.opencode_file()).unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["permission"].clone()
}

fn asks() -> serde_json::Value {
    crate::install::with_pane(serde_json::json!({
        "tiles_chart": "ask",
        "tiles_theme": "ask",
        "tiles_omni_topics": "ask",
        "tiles_omni_fields": "ask",
    }))
}

fn allows() -> serde_json::Value {
    crate::install::with_pane(serde_json::json!({ "tiles_chart": "allow", "tiles_theme": "allow" }))
}

fn codex(dirs: &Dirs) -> String {
    std::fs::read_to_string(dirs.codex_file()).unwrap()
}

const PROMPT: &str = "default_tools_approval_mode = \"prompt\"\n";

/// The machine as a working login leaves it, and as none does.
fn installed(h: Harness, dirs: &Dirs, with_omni: bool) {
    let vars: &[(&str, &str)] = if with_omni {
        &[
            ("TILES_OMNI_URL", "https://acme.omniapp.co"),
            ("TILES_OMNI_API_KEY", KEY),
        ]
    } else {
        &[]
    };
    apply(&install_steps(h, dirs, vars, &empty()), dirs);
}

/// The names of the cases `wrong` is true of.
fn failing(cases: Vec<Case>, wrong: impl Fn(&Case) -> bool) -> Vec<&'static str> {
    cases
        .into_iter()
        .filter(|c| wrong(c))
        .map(|c| c.name)
        .collect()
}

const NONE: [&str; 0] = [];

#[test]
fn install_opencode_asks_while_the_login_cannot_be_read() {
    for (was, with_omni) in [("ask", Some(true)), ("allow", Some(false)), ("none", None)] {
        let wrong = failing(unreadable(), |c| {
            let dirs = dirs(&format!("install-opencode-{was}"));
            if let Some(with_omni) = with_omni {
                installed(Harness::OpenCode, &dirs, with_omni);
                let was = if with_omni { asks() } else { allows() };
                assert_eq!(permission(&dirs), was);
            }
            apply(
                &install_steps(Harness::OpenCode, &dirs, c.vars, &c.store),
                &dirs,
            );
            let wrong = permission(&dirs) != asks();
            gone(&dirs);
            wrong
        });
        assert_eq!(wrong, NONE, "over a file with {was}");
    }
}

#[test]
fn install_codex_asks_while_the_login_cannot_be_read() {
    for (was, with_omni) in [
        ("prompt", Some(true)),
        ("no mode", Some(false)),
        ("none", None),
    ] {
        let wrong = failing(unreadable(), |c| {
            let dirs = dirs(&format!("install-codex-{}", was.replace(' ', "-")));
            if let Some(with_omni) = with_omni {
                installed(Harness::Codex, &dirs, with_omni);
                assert_eq!(codex(&dirs).contains(PROMPT), with_omni);
            }
            apply(
                &install_steps(Harness::Codex, &dirs, c.vars, &c.store),
                &dirs,
            );
            let wrong = !codex(&dirs).contains(PROMPT);
            gone(&dirs);
            wrong
        });
        assert_eq!(wrong, NONE, "over a file with {was}");
    }
}

#[test]
fn setup_offers_no_reinstall_that_stops_asking() {
    for h in [Harness::OpenCode, Harness::Codex] {
        let wrong = failing(unreadable(), |c| {
            let dirs = dirs(&format!("setup-keeps-{}", h.name()));
            installed(h, &dirs, true);
            let plan = setup_plan(h, &dirs, c.vars, &c.store);
            gone(&dirs);
            !matches!(plan, Plan::Current(_))
        });
        assert_eq!(wrong, NONE, "{}", h.name());
    }
}

#[test]
fn setup_sets_up_to_ask_while_the_login_cannot_be_read() {
    for h in [Harness::OpenCode, Harness::Codex] {
        for was in [Some(false), None] {
            let wrong = failing(unreadable(), |c| {
                let dirs = dirs(&format!("setup-asks-{}-{was:?}", h.name()));
                if let Some(with_omni) = was {
                    installed(h, &dirs, with_omni);
                }
                let plan = setup_plan(h, &dirs, c.vars, &c.store);
                let Plan::Install(_, steps) = plan else {
                    gone(&dirs);
                    return true;
                };
                apply(&steps, &dirs);
                let asked = match h {
                    Harness::OpenCode => permission(&dirs) == asks(),
                    _ => codex(&dirs).contains(PROMPT),
                };
                gone(&dirs);
                !asked
            });
            assert_eq!(wrong, NONE, "{} from {was:?}", h.name());
        }
    }
}

/// With no login, or only a blank variable or a model id, an install writes
/// what it wrote before ADR-074.
#[test]
fn an_absent_login_installs_as_with_no_omni() {
    let blank: [&[(&str, &str)]; 3] = [
        &[],
        &[("TILES_OMNI_URL", " ")],
        &[(
            "TILES_OMNI_MODEL_ID",
            "00000000-0000-0000-0000-000000000000",
        )],
    ];
    for vars in blank {
        let dirs = dirs("absent");
        for h in Harness::ALL {
            let spec = crate::addons::Spec {
                tiles: crate::this_tiles(),
                draw: install::installed_draw(h),
                reach: Reach::default(),
                env: vec![(
                    "TILES_DRAW".into(),
                    install::installed_draw(h).name().into(),
                )],
                forward: false,
                describe_omni: true,
                forms: Vec::new(),
            };
            let before = install::steps(h, &dirs.home, &dirs.config_home, &dirs.codex_home, &spec);
            let steps = install_steps(h, &dirs, vars, &empty());
            assert_eq!(steps, before, "{} {vars:?}", h.name());
            assert!(!steps.iter().any(|s| matches!(s, Step::CodexPrompt(_))));
            let Plan::Install(_, planned) = setup_plan(h, &dirs, vars, &empty()) else {
                panic!("{} is not set up", h.name());
            };
            assert_eq!(planned, before, "{} {vars:?}", h.name());
        }
        installed(Harness::OpenCode, &dirs, false);
        assert_eq!(permission(&dirs), allows());
        gone(&dirs);
    }
}

/// ADR-072: only Codex's installed server uses the Omni CLI's variables, and
/// with one of them it gets the prompt and neither name.
#[test]
fn a_half_set_omni_cli_pair_counts_for_codex_alone() {
    for vars in HALF_CLI {
        let dirs = dirs("half-cli");
        for h in Harness::ALL {
            let absent = install_steps(h, &dirs, &[], &empty());
            let steps = install_steps(h, &dirs, vars, &empty());
            assert_eq!(steps == absent, h != Harness::Codex, "{}", h.name());
            assert_eq!(
                note(h, vars, &empty()).is_some(),
                h == Harness::Codex,
                "{}",
                h.name()
            );
        }
        let both = [
            ("OMNI_BASE_URL", "https://acme.omniapp.co"),
            ("OMNI_API_TOKEN", KEY),
        ];
        apply(
            &install_steps(Harness::Codex, &dirs, &both, &empty()),
            &dirs,
        );
        assert!(codex(&dirs).contains("OMNI_API_TOKEN"));
        apply(&install_steps(Harness::Codex, &dirs, vars, &empty()), &dirs);
        let after = codex(&dirs);
        assert!(after.contains(PROMPT), "{after}");
        for name in ["OMNI_BASE_URL", "OMNI_API_TOKEN", "TILES_RUN_OMNI"] {
            assert!(!after.contains(name), "{after}");
        }
        gone(&dirs);
    }
}

/// A model can read what `tiles install` prints in its own shell.
#[test]
fn the_note_says_why_and_names_no_host_and_no_secret() {
    for c in unreadable() {
        let h = Harness::OpenCode;
        // A key whose item is there counts as found, since none is read.
        let found = matches!(login(c.vars, &c.store), tiles_omni::Login::Found(_));
        let Some(said) = note(h, c.vars, &c.store) else {
            assert!(found, "{}", c.name);
            continue;
        };
        assert!(!found, "{}", c.name);
        for hidden in ["acme", "omniapp", KEY, "7Yq2", "api-key@"] {
            assert!(!said.contains(hidden), "{}: {said}", c.name);
        }
        assert!(said.contains("run tiles install opencode again"), "{said}");
        // A Keychain that refuses may hold no login.
        let refuses = said.contains("(status ");
        assert_eq!(said.starts_with("there may be "), refuses, "{said}");
        assert_eq!(said.starts_with("there is "), !refuses, "{said}");
    }
    let status = note(
        Harness::OpenCode,
        &[],
        &Store {
            url: Err(refused("url", Some(-25_308))),
            ..empty()
        },
    );
    assert!(status.unwrap().contains("status -25308"));
    assert_eq!(note(Harness::OpenCode, &[], &empty()), None);
}

/// Setup's own row for the login stands out and says what finishes it, since
/// its installs count the login; a skipped row would read as no Omni.
#[test]
fn setups_row_for_an_unreadable_login_says_what_finishes_it() {
    for c in unreadable() {
        let login = login(c.vars, &c.store);
        let row = setup::omni(&env(c.vars), &login);
        let found = matches!(login, tiles_omni::Login::Found(_));
        assert_eq!(row.next.is_empty(), found, "{}: {row:?}", c.name);
        assert_eq!(row.line.starts_with("omni: set up for "), found, "{row:?}");
        assert!(!row.line.contains(KEY), "{row:?}");
    }
}

/// What the note says the install did, per harness: Claude Code's install is
/// the same whatever the login, and Pi's extension asks only before it
/// fetches.
#[test]
fn the_note_says_what_each_harness_does() {
    let half = login(&[("TILES_OMNI_URL", "https://acme.omniapp.co")], &empty());
    let why = "there is an Omni login, but it cannot be used: TILES_OMNI_URL is set but not TILES_OMNI_API_KEY; set both, or unset it to use the Keychain (https://github.com/tileshq/tiles/blob/main/docs/omni.md)";
    for (h, dry_run, then) in [
        (Harness::Claude, false, ""),
        (Harness::Claude, true, ""),
        (
            Harness::Pi,
            false,
            ". Pi asks before it fetches from Omni; run tiles install pi again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::Pi,
            true,
            ". Pi asks before it fetches from Omni; run tiles install pi again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::OpenCode,
            false,
            ". Tiles' tools in opencode ask before each call; run tiles install opencode again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::OpenCode,
            true,
            ". Tiles' tools in opencode would ask before each call; run tiles install opencode again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::Codex,
            false,
            ". Tiles' tools in codex ask before each call; run tiles install codex again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::Codex,
            true,
            ". Tiles' tools in codex would ask before each call; run tiles install codex again once tiles doctor shows the login you want, or none",
        ),
    ] {
        assert_eq!(
            super::note(&half, h, dry_run),
            Some(format!("{why}{then}")),
            "{} {dry_run}",
            h.name()
        );
    }
}

/// One `tiles install` of `h` whose harness command is `run`: how it ended,
/// what it printed and what it warned.
fn install_with(
    h: Harness,
    dirs: &Dirs,
    dry_run: bool,
    store: &RefCell<Store>,
    run: &install::RunCommand<'_>,
) -> (Result<(), String>, Vec<String>, Vec<String>) {
    let (mut said, mut warned) = (Vec::new(), Vec::new());
    let install = crate::Install {
        harness: h,
        dirs,
        reach: Reach::default(),
        forms: Vec::new(),
        dry_run,
    };
    let ended = install.run(
        &|| login(&[], &store.borrow()),
        run,
        &mut |line| said.push(line.to_string()),
        &mut |line| warned.push(line.to_string()),
    );
    (ended, said, warned)
}

/// The note comes after the steps, so a step that failed is not said to have
/// made the tools ask.
#[test]
fn the_note_is_said_only_of_an_install_that_ran() {
    let locked = RefCell::new(Store {
        url: Err(refused("url", Some(-25_308))),
        ..empty()
    });
    let dirs = dirs("note-after");
    let fails = |_: &str, _: &[String]| Err("codex exited with 1".to_string());
    let (ended, _, warned) = install_with(Harness::Codex, &dirs, false, &locked, &fails);
    assert!(ended.is_err());
    assert_eq!(warned, NONE);
    let (ended, said, warned) = install_with(Harness::Codex, &dirs, true, &locked, &fails);
    assert_eq!(ended, Ok(()), "a dry run runs nothing");
    assert!(
        warned[0].contains("would ask before each call"),
        "{warned:?}"
    );
    assert!(!said.iter().any(|l| l.starts_with("installed")), "{said:?}");
    assert!(!dirs.codex_file().exists());
    let (ended, said, warned) = install_with(Harness::OpenCode, &dirs, false, &locked, &fails);
    assert_eq!(ended, Ok(()));
    assert!(said.last().unwrap().starts_with("installed"), "{said:?}");
    assert!(warned[0].contains("ask before each call"), "{warned:?}");
    gone(&dirs);
}

/// A login that works, as `tiles omni set-key` stores it.
fn working() -> Store {
    Store {
        url: Ok(Some("https://acme.omniapp.co")),
        key: Ok(Some(KEY)),
        key_there: Ok(true),
        any_key: Ok(true),
    }
}

/// A login that is there once it is stored, whether or not it reads.
fn stored() -> [Store; 2] {
    [
        working(),
        Store {
            url: Err(refused("url", Some(-25_308))),
            ..empty()
        },
    ]
}

/// What `tiles omni set-key` does to the installs under `dirs`: sets them to
/// ask, stores and sets them again, through the code it runs.
fn set_key(store: &RefCell<Store>, login: Store, dirs: &Dirs) {
    let ask = || {
        for h in [Harness::OpenCode, Harness::Codex] {
            if install::may_run_unasked(h, dirs, &super::OMNI_TOOLS) {
                let _ = install::make_ask(h, dirs, &super::OMNI_TOOLS);
            }
        }
    };
    ask();
    *store.borrow_mut() = login;
    ask();
}

fn install_asks(h: Harness, dirs: &Dirs) -> bool {
    match h {
        Harness::OpenCode => permission(dirs) == asks(),
        _ => codex(dirs).contains(PROMPT),
    }
}

/// `codex mcp add`, which writes the server's table afresh.
fn codex_add(dirs: &Dirs) -> Result<(), String> {
    let table = format!(
        "[mcp_servers.tiles]\ncommand = \"{}\"\nargs = [\"mcp\"]\n\n[mcp_servers.tiles.env]\nTILES_DRAW = \"text\"\n",
        crate::this_tiles().display()
    );
    crate::addons::write_file(&dirs.codex_file(), table.as_bytes())
}

/// A login stored while `tiles install codex` runs `codex mcp add`, before and
/// after it writes the table, and in both orders with `set-key`'s own edit.
#[test]
fn a_login_stored_during_an_install_leaves_it_asking() {
    for login in stored() {
        for before_table in [true, false] {
            let dirs = dirs("install-race");
            let store = RefCell::new(empty());
            let run = |_: &str, _: &[String]| {
                if before_table {
                    set_key(&store, login.clone(), &dirs);
                    codex_add(&dirs)
                } else {
                    codex_add(&dirs)?;
                    set_key(&store, login.clone(), &dirs);
                    Ok(())
                }
            };
            let (ended, said, _) = install_with(Harness::Codex, &dirs, false, &store, &run);
            assert_eq!(ended, Ok(()));
            assert!(install_asks(Harness::Codex, &dirs), "{before_table}");
            let edits = said.iter().filter(|l| l.contains("\"prompt\"")).count();
            assert_eq!(edits, usize::from(before_table), "{said:?}");
            gone(&dirs);
        }
    }
}

/// A login stored while `tiles setup` waits for its answer.
#[test]
fn a_login_stored_at_setups_question_leaves_the_installs_asking() {
    for login in stored() {
        let dirs = dirs("setup-race");
        let store = RefCell::new(empty());
        let before = self::login(&[], &empty());
        let plans =
            [Harness::OpenCode, Harness::Codex].map(|h| (h, setup_plan(h, &dirs, &[], &empty())));
        let report = setup::report(
            plans.to_vec(),
            setup::terminal(&env(&[])),
            &crate::copies::Copies::default(),
            &[setup::omni(&env(&[]), &before)],
        );
        let apply = |h: Harness, steps: &[Step]| {
            let (now, ended) = setup::set_up(
                h,
                steps,
                &|_, _| codex_add(&dirs),
                &dirs,
                (&before, &|| self::login(&[], &store.borrow())),
            );
            (now.map(|now| setup::omni(&env(&[]), &now)), ended)
        };
        let mut answer = || {
            set_key(&store, login.clone(), &dirs);
            Some("y\n".to_string())
        };
        let mut out = Vec::new();
        let ok = setup::run(
            setup::parse(&[]).unwrap(),
            &report,
            true,
            tiles_term::style::Style::new(false, true),
            &mut out,
            &mut answer,
            &apply,
        )
        .unwrap();
        let said = String::from_utf8(out).unwrap();
        assert!(ok, "{said}");
        for h in [Harness::OpenCode, Harness::Codex] {
            assert!(install_asks(h, &dirs), "{}: {said}", h.name());
        }
        // The Omni line is the login there is, not the one there was.
        assert!(!said.contains("no Omni URL"), "{said}");
        assert_eq!(said.matches("  Omni ").count(), 1, "{said}");
        gone(&dirs);
    }
}

/// With no login, or one counted already, nothing is looked at again.
#[test]
fn the_second_look_is_only_at_an_install_that_does_not_ask() {
    let looks = RefCell::new(0);
    for before in unreadable() {
        let dirs = dirs("second-look");
        let before = login(before.vars, &before.store);
        let now = || {
            *looks.borrow_mut() += 1;
            login(&[], &empty())
        };
        for h in Harness::ALL {
            let changed = super::look_again(&before, &now, &dirs, h, true);
            assert_eq!(changed, None, "{}", h.name());
        }
    }
    assert_eq!(*looks.borrow(), 0);
}

/// An install that cannot be set to ask has failed, whatever was installed.
#[test]
fn an_install_that_cannot_be_set_to_ask_fails() {
    // A table Tiles cannot add the mode to, a file that is not text, one that
    // is no TOML, and a mode of the user's own.
    for left in [
        &b"mcp_servers = { tiles = { command = \"tiles\" } }\n"[..],
        b"[mcp_servers.tiles]\ncommand = \"\xff\"\n",
        b"[mcp_servers.tiles\n",
        b"[mcp_servers.tiles]\ncommand = \"t\"\ndefault_tools_approval_mode = \"auto\"\n",
    ] {
        for login in stored() {
            let dirs = dirs("second-look-fails");
            let store = RefCell::new(empty());
            let run = |_: &str, _: &[String]| {
                *store.borrow_mut() = login.clone();
                crate::addons::write_file(&dirs.codex_file(), left)
            };
            let (ended, said, warned) = install_with(Harness::Codex, &dirs, false, &store, &run);
            let e = ended.unwrap_err();
            assert!(
                e.contains("an Omni login now, and Tiles could not set codex to ask"),
                "{e}"
            );
            // Nothing says it is installed, or that its tools ask.
            assert!(!said.iter().any(|l| l.starts_with("installed")), "{said:?}");
            assert_eq!(warned, NONE);
            gone(&dirs);
            // A step that failed as well is the error said first, with the
            // login there is; then why the install may run unasked, unless
            // that is the mode the user set.
            let theirs = left.ends_with(b"\"auto\"\n");
            let check = |e: &str| {
                assert!(e.starts_with("codex failed at mcp"), "{e}");
                assert_eq!(e.contains("could not set codex to ask"), !theirs, "{e}");
            };
            let store = RefCell::new(empty());
            let fails = |program: &str, args: &[String]| {
                *store.borrow_mut() = login.clone();
                crate::addons::write_file(&dirs.codex_file(), left)?;
                Err(format!("{program} failed at {}", args[0]))
            };
            let (ended, _, _) = install_with(Harness::Codex, &dirs, false, &store, &fails);
            check(&ended.unwrap_err());
            let before = self::login(&[], &empty());
            let steps = [Step::Run("codex".into(), vec!["mcp".into()])];
            let now = || self::login(&[], &store.borrow());
            let (now, ended) =
                setup::set_up(Harness::Codex, &steps, &fails, &dirs, (&before, &now));
            check(&ended.unwrap_err());
            assert_eq!(now, Some(self::login(&[], &login)));
            gone(&dirs);
        }
    }
}

/// The same for an `OpenCode` file that cannot be read, is no JSON or holds
/// settings of the user's own by the second look.
#[test]
fn an_opencode_file_that_cannot_be_set_to_ask_fails() {
    for (left, why) in [
        (None, "cannot read"),
        (
            Some(&b"{ \"mcp\": { \"tiles\": "[..]),
            "could not be parsed",
        ),
        (
            Some(
                br#"{"model":"x","mcp":{"tiles":{"type":"local"}},"permission":{"tiles_chart":"allow"}}"#,
            ),
            "by hand",
        ),
    ] {
        let dirs = dirs("second-look-opencode");
        installed(Harness::OpenCode, &dirs, false);
        match left {
            Some(bytes) => crate::addons::write_file(&dirs.opencode_file(), bytes).unwrap(),
            None => std::fs::remove_file(dirs.opencode_file()).unwrap(),
        }
        let now = || login(&[], &working());
        let before = login(&[], &empty());
        let changed = super::look_again(&before, &now, &dirs, Harness::OpenCode, true);
        let e = changed.unwrap().asked.unwrap_err();
        assert!(e.contains(why), "{e}");
        gone(&dirs);
    }
}

/// A step that fails after the server is written leaves it asking too, with a
/// login stored meanwhile and with one counted from the start: the theme
/// skill's, whose folder is a file, and `codex mcp add` itself.
#[test]
fn a_failed_step_still_leaves_the_install_asking() {
    for login in stored() {
        for counted_before in [false, true] {
            for (skills_is_a_file, add_fails) in [(true, false), (false, true), (true, true)] {
                let case = format!("{counted_before} {skills_is_a_file} {add_fails}");
                let start = || {
                    if counted_before {
                        login.clone()
                    } else {
                        empty()
                    }
                };
                let fresh = || {
                    let dirs = dirs("failed-step");
                    if skills_is_a_file {
                        crate::addons::write_file(&dirs.codex_home.join("skills"), b"x").unwrap();
                    }
                    (dirs, RefCell::new(start()))
                };
                let add = |store: &RefCell<Store>, dirs: &Dirs| {
                    set_key(store, login.clone(), dirs);
                    codex_add(dirs)?;
                    if add_fails {
                        return Err("codex exited with 1".to_string());
                    }
                    Ok(())
                };
                let first = |e: &str| {
                    let want = if add_fails {
                        "codex exited with 1"
                    } else {
                        "skills"
                    };
                    assert!(e.contains(want), "{case}: {e}");
                };

                let (dirs, store) = fresh();
                let run = |_: &str, _: &[String]| add(&store, &dirs);
                let (ended, said, _) = install_with(Harness::Codex, &dirs, false, &store, &run);
                first(&ended.unwrap_err());
                assert!(install_asks(Harness::Codex, &dirs), "install: {case}");
                assert!(!said.iter().any(|l| l.starts_with("installed")), "{said:?}");
                gone(&dirs);

                let (dirs, store) = fresh();
                let before = self::login(&[], &store.borrow());
                let Plan::Install(_, steps) =
                    setup_plan(Harness::Codex, &dirs, &[], &store.borrow().clone())
                else {
                    panic!("{case}");
                };
                let (now, ended) = setup::set_up(
                    Harness::Codex,
                    &steps,
                    &|_, _| add(&store, &dirs),
                    &dirs,
                    (&before, &|| self::login(&[], &store.borrow())),
                );
                first(&ended.unwrap_err());
                assert!(install_asks(Harness::Codex, &dirs), "setup: {case}");
                assert_eq!(now, Some(self::login(&[], &login)), "{case}");
                gone(&dirs);
            }
        }
    }
}

/// What `tiles run` says of a login it counts and cannot read.
#[test]
fn a_session_says_why_its_tools_ask() {
    use tiles_omni::{Login, Source};
    let half = Login::Unreadable(
        Source::Environment,
        ConfigError::MixedSources("TILES_OMNI_URL"),
    );
    let why = "there is an Omni login, but it cannot be used: TILES_OMNI_URL is set but not TILES_OMNI_API_KEY; set both, or unset it to use the Keychain (https://github.com/tileshq/tiles/blob/main/docs/omni.md)";
    for (h, then) in [
        (Harness::Pi, ". Pi asks before it fetches from Omni"),
        (
            Harness::OpenCode,
            ". Tiles' tools in opencode ask before each call; start it again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::Claude,
            ". Tiles' tools in claude ask before each call; start it again once tiles doctor shows the login you want, or none",
        ),
        (
            Harness::Codex,
            ". Tiles' tools in codex ask before each call; start it again once tiles doctor shows the login you want, or none",
        ),
    ] {
        let said = super::run_note(&half, h, false, &[]).unwrap();
        assert_eq!(said, format!("{why}{then}"));
        assert!(said.len() < 380, "one line of tiles run's: {}", said.len());
        assert_eq!(super::run_note(&half, h, true, &[]).as_deref(), Some(why));
        assert_eq!(super::run_note(&Login::Absent, h, false, &[]), None);
        assert_eq!(
            super::run_note(&Login::Found(Source::Keychain), h, false, &[]),
            None
        );
    }
    let locked = Login::Unreadable(Source::Keychain, refused(ACCOUNT, Some(-25_308)));
    let said = super::run_note(&locked, Harness::Codex, false, &[]).unwrap();
    assert!(said.starts_with("there may be ") && said.contains("unlock the login Keychain"));
    assert!(said.len() < 380 && !said.contains("acme"), "{said}");
}

/// While the login cannot be read the installed server offers no Omni tool, so
/// the model is not told to use one; a reinstall with it read tells it.
#[test]
fn an_unreadable_login_is_approved_and_not_described() {
    let tells = |h: Harness, dirs: &Dirs| {
        let file = match h {
            Harness::Pi => install::pi_extension(&dirs.home).join("tool.json"),
            _ => dirs.config_home.join("opencode/tiles-instructions.md"),
        };
        std::fs::read_to_string(file)
            .unwrap()
            .contains("data.omni with a topic")
    };
    for h in [Harness::OpenCode, Harness::Pi] {
        let told = failing(unreadable(), |c| {
            let dirs = dirs(&format!("described-{}", h.name()));
            apply(&install_steps(h, &dirs, c.vars, &c.store), &dirs);
            let found = matches!(login(c.vars, &c.store), tiles_omni::Login::Found(_));
            let wrong = tells(h, &dirs) != found;
            // It reads as set up, while the login cannot be read and after.
            let current = matches!(setup_plan(h, &dirs, c.vars, &c.store), Plan::Current(_));
            gone(&dirs);
            wrong || !current
        });
        assert_eq!(told, NONE, "{}", h.name());
        let dirs = dirs("described");
        installed(h, &dirs, true);
        assert!(tells(h, &dirs));
        gone(&dirs);
    }
}

/// ADR-074: `tiles run` counts a login that cannot be read, whichever source
/// it is in, and Codex forwards only a whole Omni CLI pair.
#[test]
fn a_session_counts_a_login_that_cannot_be_read() {
    use tiles_omni::{Login, OmniConfig, Source};
    let counted = |vars: &[(&str, &str)], store: &Store| {
        let env = env(vars);
        let present = |k: &str| env(k).is_some_and(|v| !v.trim().is_empty());
        super::in_session(&OmniConfig::read(&env, &present, store).map(|c| c.source))
    };
    let wrong = failing(unreadable(), |c| {
        let counted = counted(c.vars, &c.store);
        !counted.omni || counted.forward
    });
    assert_eq!(wrong, NONE);
    for vars in HALF_CLI {
        let counted = counted(vars, &empty());
        assert!(counted.omni && !counted.forward, "{vars:?}");
    }
    let cli = [
        ("OMNI_BASE_URL", "https://acme.omniapp.co"),
        ("OMNI_API_TOKEN", KEY),
    ];
    assert!(counted(&cli, &empty()).forward);
    assert!(!counted(&[], &empty()).omni);
    let absent: Login<Source> = Login::Absent;
    assert!(!super::in_session(&absent).forward);
}

/// ADR-074: with any unreadable login but a half-set Omni CLI pair, a Codex
/// reinstall also takes the forwarded names out.
#[test]
fn a_codex_reinstall_takes_the_forwarded_names_out() {
    let cli = [
        ("OMNI_BASE_URL", "https://acme.omniapp.co"),
        ("OMNI_API_TOKEN", KEY),
    ];
    let kept = failing(unreadable(), |c| {
        if matches!(login(c.vars, &c.store), tiles_omni::Login::Found(_)) {
            return false;
        }
        let dirs = dirs("names-out");
        apply(&install_steps(Harness::Codex, &dirs, &cli, &empty()), &dirs);
        assert!(codex(&dirs).contains("OMNI_API_TOKEN"));
        apply(
            &install_steps(Harness::Codex, &dirs, c.vars, &c.store),
            &dirs,
        );
        let after = codex(&dirs);
        gone(&dirs);
        ["OMNI_BASE_URL", "OMNI_API_TOKEN", "TILES_RUN_OMNI"]
            .iter()
            .any(|name| after.contains(name))
    });
    assert_eq!(kept, NONE);
}

/// `tiles setup`'s row says each thing once.
#[test]
fn setups_row_says_the_fix_once() {
    let row = |store: &Store| {
        let row = setup::omni(&env(&[]), &login(&[], store));
        format!("{}; to finish: {}", row.line, row.next.join("; "))
    };
    let url = |code| Store {
        url: Err(refused("url", code)),
        ..empty()
    };
    assert_eq!(
        row(&url(Some(-128))),
        "omni: the Keychain refused to read Tiles' Omni login (status -128); to finish: unlock the login Keychain, or allow tiles in Keychain Access"
    );
    assert_eq!(
        row(&url(None)),
        "omni: an item of Tiles' Omni login in the Keychain is not text; to finish: tiles omni set-key <your Omni URL>"
    );
    let key = Store {
        any_key: Ok(true),
        ..empty()
    };
    assert_eq!(
        row(&key),
        "omni: the Keychain holds an Omni API key but no Omni URL; to finish: tiles omni set-key <your Omni URL>"
    );
}

/// With Codex not installed, only that is said.
#[test]
fn a_harness_that_is_not_installed_says_only_that() {
    for login in stored() {
        let dirs = dirs("not-installed");
        let store = RefCell::new(empty());
        let fails = |program: &str, _: &[String]| {
            *store.borrow_mut() = login.clone();
            Err(format!("cannot run {program}"))
        };
        let (ended, _, warned) = install_with(Harness::Codex, &dirs, false, &store, &fails);
        assert_eq!(ended, Err("cannot run codex".to_string()));
        assert_eq!(warned, NONE);
        gone(&dirs);
    }
}

/// A login Claude Code's settings name part of, which a terminal's
/// `tiles doctor` never sees; the settings are named only for the variable the
/// reason names.
#[test]
fn a_login_in_claude_codes_settings_is_said_to_be_there() {
    use tiles_omni::{Login, Source};
    let cli = |e| Login::Unreadable(Source::OmniCli, e);
    let said = |login: &Login<Source>, names: &[&str]| {
        let said = super::run_note(login, Harness::Claude, false, names).unwrap();
        assert!(said.len() < 380, "one line of tiles run's: {}", said.len());
        assert!(
            said.ends_with(". Tiles' tools in claude ask before each call; fix it, start claude again, and !tiles doctor in the session shows the login"),
            "{said}"
        );
        said
    };
    let half = cli(ConfigError::MixedSources("OMNI_BASE_URL"));
    let named = ". Claude Code's settings name OMNI_BASE_URL. Tiles' tools";
    assert!(said(&half, &["OMNI_BASE_URL"]).contains(named));
    let both = ["OMNI_BASE_URL", "OMNI_API_TOKEN"];
    for (login, names) in [
        (&half, &both[1..]),
        (
            &cli(ConfigError::BadUrl("must start with https://")),
            &both[1..],
        ),
        (
            &cli(ConfigError::BadModelId(tiles_omni::ENV_MODEL_ID)),
            &both[..],
        ),
    ] {
        let said = said(login, names);
        assert!(!said.contains("Claude Code's settings"), "{said}");
    }
}

/// A config that is there and cannot be read may run a tool unasked; one that
/// is not there, or that only mentions a path with "tiles" in it, does not.
#[test]
fn a_config_that_cannot_be_read_is_not_silence() {
    let tools = super::OMNI_TOOLS;
    for (h, file) in [
        (Harness::OpenCode, "xdg/opencode/config.json"),
        (Harness::Codex, "codex/config.toml"),
    ] {
        let dirs = dirs("unreadable-config");
        let root = dirs.home.parent().unwrap().to_path_buf();
        assert!(!install::may_run_unasked(h, &dirs, &tools), "not there");
        std::fs::create_dir_all(root.join(file)).unwrap();
        assert!(install::may_run_unasked(h, &dirs, &tools), "a directory");
        let problem = install::make_ask(h, &dirs, &tools).problem.unwrap();
        assert!(problem.contains("cannot read"), "{problem}");
        gone(&dirs);
        // No folder of the harness's, but a file in its place.
        let folder = root.join(file);
        crate::addons::write_file(folder.parent().unwrap(), b"x").unwrap();
        assert!(!install::may_run_unasked(h, &dirs, &tools), "no folder");
        gone(&dirs);
    }
    let step = |left: &[u8]| {
        let dirs = dirs("failed-step-config");
        let store = RefCell::new(empty());
        let fails = |_: &str, _: &[String]| {
            *store.borrow_mut() = working();
            if left.is_empty() {
                std::fs::create_dir_all(dirs.codex_file()).unwrap();
            } else {
                crate::addons::write_file(&dirs.codex_file(), left)?;
            }
            Err("cannot run codex".to_string())
        };
        let (ended, _, _) = install_with(Harness::Codex, &dirs, false, &store, &fails);
        gone(&dirs);
        ended.unwrap_err()
    };
    let e = step(b"");
    assert!(
        e.starts_with("cannot run codex; ") && e.contains("cannot read"),
        "{e}"
    );
    let e = step(b"[projects.\"/Users/x/tiles\"\n");
    assert_eq!(e, "cannot run codex", "no tiles server is named");
}
