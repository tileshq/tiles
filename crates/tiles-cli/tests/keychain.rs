//! An Omni login in a Keychain that cannot be read (ADR-074), through the real
//! macOS Keychain and the `tiles` binary, with no person: CI's macOS job alone
//! runs it, on a hosted runner that is thrown away after.
//!
//! Every process runs with `HOME` set to a temporary directory, under which
//! macOS keeps the default keychain and search list it reads, so the only user
//! keychain Tiles finds is one made here and the runner's own settings are
//! never written. They are read before and after, and put back should they
//! differ. A library loaded into `tiles` turns Keychain prompts off for that
//! process, so a read macOS would ask about is refused instead, and every
//! command has a time limit. A locked keychain then answers [`REFUSED`]; the
//! answer it gives over SSH, [`NO_SESSION`], the library puts in its place.
//! Elsewhere the test refuses to run ([`refusal`]).

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");
/// How long one command may take.
const LIMIT: Duration = Duration::from_secs(60);
/// The made-up login. The host resolves nowhere.
const HOST: &str = "tiles-f1.invalid";
const MADE_UP: &str = "made_up_key_f1";
const PASSWORD: &str = "made-up";
const PROMPT: &str = "default_tools_approval_mode = \"prompt\"";
/// `security`'s exit status for an item that is not there.
const NOT_FOUND: i32 = 44;
/// errSecAuthFailed, what a locked keychain answers a process that turned
/// prompts off.
const REFUSED: &str = "-25293";
/// errSecInteractionNotAllowed, what it answers where no prompt can be shown.
const NO_SESSION: &str = "-25308";

/// Runs in `tiles` before its `main`. It leaves the environment `tiles` hands
/// on, since a hosted runner's macOS loads it into `/bin/sh` too, which is
/// arm64e and aborts on an arm64 library. With `TILES_TEST_NO_SESSION` a read
/// the Keychain refuses as [`REFUSED`] is refused as [`NO_SESSION`].
const LIBRARY: &str = r#"
#include <Security/Security.h>
#include <stdlib.h>
#include <unistd.h>
__attribute__((constructor)) static void start(void) {
  if (SecKeychainSetUserInteractionAllowed(0) != errSecSuccess) _exit(97);
  if (unsetenv("DYLD_INSERT_LIBRARIES") != 0) _exit(95);
  if (getenv("TILES_TEST_PROBE")) _exit(96);
  if (getenv("TILES_TEST_STORE_NOT_TEXT"))
    _exit(SecKeychainAddGenericPassword(NULL, 10, "tiles.omni", 3, "url", 1,
                                        "\xff", NULL) == errSecSuccess ? 0 : 98);
}
static OSStatus read_item(CFDictionaryRef query, CFTypeRef *result) {
  OSStatus status = SecItemCopyMatching(query, result);
  if (status == errSecAuthFailed && getenv("TILES_TEST_NO_SESSION"))
    return errSecInteractionNotAllowed;
  return status;
}
__attribute__((used, section("__DATA,__interpose"))) static struct {
  const void *with, *instead_of;
} interpose = {(const void *)read_item, (const void *)SecItemCopyMatching};
"#;

/// Why this machine may not run the test: anything but a hosted runner of
/// GitHub's, in the step that names this test.
fn refusal(macos: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if !macos {
        return Some("there is no macOS Keychain here".into());
    }
    [
        ("TILES_KEYCHAIN_TEST", "on-a-throwaway-runner"),
        ("CI", "true"),
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
    ]
    .into_iter()
    .find(|(key, want)| env(key).as_deref() != Some(want))
    .map(|(key, want)| format!("{key} is not {want}: only CI runs this test"))
}

#[test]
fn it_runs_only_on_a_hosted_runner_in_its_own_step() {
    let all = [
        ("TILES_KEYCHAIN_TEST", "on-a-throwaway-runner"),
        ("CI", "true"),
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
    ];
    let with = |set: &[(&str, &str)], macos| {
        refusal(macos, &|key| {
            set.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_string())
        })
    };
    assert_eq!(with(&all, true), None);
    assert!(with(&all, false).is_some(), "not macOS");
    for (i, (key, value)) in all.into_iter().enumerate() {
        let mut set = all.to_vec();
        set.remove(i);
        assert!(with(&set, true).is_some(), "without {key}");
        for other in ["", "1", "false", "self-hosted"] {
            set.push((key, other));
            assert!(with(&set, true).is_some(), "{key}={other}, not {value}");
            set.pop();
        }
    }
}

/// What a command printed and how it ended.
struct Done {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Done {
    fn all(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// Runs `command` as [`try_run`] does, and fails the test on no answer.
fn run(dir: &Path, command: &mut Command, stdin: &str) -> Done {
    try_run(dir, command, stdin).unwrap_or_else(|e| panic!("{e}: {command:?}"))
}

/// Runs `command` with `stdin`, its output in files under `dir`, and kills it
/// at [`LIMIT`].
fn try_run(dir: &Path, command: &mut Command, stdin: &str) -> std::io::Result<Done> {
    let file = |name: &str| dir.join(name);
    fs::write(file("stdin"), stdin)?;
    let mut child = command
        .stdin(fs::File::open(file("stdin"))?)
        .stdout(fs::File::create(file("stdout"))?)
        .stderr(fs::File::create(file("stderr"))?)
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let read =
        |name: &str| String::from_utf8_lossy(&fs::read(file(name)).unwrap_or_default()).into();
    Ok(Done {
        code: status.code(),
        out: read("stdout"),
        err: read("stderr"),
    })
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The quoted paths `security` prints, one per line.
fn paths(printed: &str) -> Vec<String> {
    printed
        .lines()
        .map(|l| l.trim().trim_matches('"').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// What the commands say of a login that cannot be read.
struct Says<'a> {
    there: &'a str,
    /// Why, as `tiles install` and `tiles setup` say it, with no host.
    why: &'a str,
    /// Why, as `tiles doctor` says it.
    doctor: &'a str,
    /// What finishes it, as `tiles setup` says it.
    finish: &'a str,
}

/// A temporary home whose only user keychain is one made here.
struct Lab {
    root: PathBuf,
    /// The runner's own home, its default keychain and its search list.
    real: PathBuf,
    default: String,
    list: String,
    keychains: Cell<u32>,
    keychain: RefCell<PathBuf>,
    /// Whether a refused read is refused as [`NO_SESSION`].
    no_session: Cell<bool>,
}

impl Lab {
    fn new() -> Self {
        let real = PathBuf::from(std::env::var_os("HOME").unwrap());
        let root = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("tiles-keychain-{}", std::process::id()));
        for dir in ["home/Library/Preferences", "path", "config"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let mut lab = Self {
            root,
            real: real.clone(),
            default: String::new(),
            list: String::new(),
            keychains: Cell::new(0),
            keychain: RefCell::default(),
            no_session: Cell::new(false),
        };
        // Nothing of Tiles' may be in the runner's own keychains.
        let login = lab.security(&real, &["login-keychain"]);
        let login = paths(&login.out).pop().unwrap();
        for keychain in [None, Some(login.as_str())] {
            let mut args = vec!["find-generic-password", "-s", "tiles.omni"];
            args.extend(keychain);
            assert_eq!(
                lab.security(&real, &args).code,
                Some(NOT_FOUND),
                "this machine holds a tiles.omni item, or cannot say it does not"
            );
        }
        lab.default = lab.security(&real, &["default-keychain", "-d", "user"]).out;
        lab.list = lab.security(&real, &["list-keychains", "-d", "user"]).out;
        lab.stand_ins();
        lab
    }

    /// The library, and stand-ins for the harnesses.
    fn stand_ins(&self) {
        let built = run(
            &self.root,
            Command::new("/usr/bin/cc")
                .args(["-dynamiclib", "-Wno-deprecated-declarations", "-x", "c"])
                .args(["-", "-framework", "Security", "-o"])
                .arg(self.root.join("quiet.dylib")),
            LIBRARY,
        );
        assert_eq!(built.code, Some(0), "{}", built.all());
        script(&self.root.join("path/opencode"), "echo 1.19.3");
        script(
            &self.root.join("path/codex"),
            "case \"$1 $2\" in
  \"--version \") echo 'codex-cli 0.172.0' ;;
  \"mcp add\")
    while [ \"$1\" != -- ]; do shift; done
    mkdir -p \"$CODEX_HOME\"
    printf '[mcp_servers.tiles]\\ncommand = \"%s\"\\nargs = [\"mcp\"]\\n\\n[mcp_servers.tiles.env]\\nTILES_DRAW = \"text\"\\n' \"$2\" > \"$CODEX_HOME/config.toml\" ;;
esac",
        );
        // The library is in, so nothing below can ask a person.
        let probe = run(
            &self.root,
            self.command().arg("version").env("TILES_TEST_PROBE", "1"),
            "",
        );
        assert_eq!(probe.code, Some(96), "{}", probe.all());
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// `security` as the owner of `home` runs it.
    fn security(&self, home: &Path, args: &[&str]) -> Done {
        self.try_security(home, args)
            .unwrap_or_else(|e| panic!("{e}: security {args:?}"))
    }

    fn try_security(&self, home: &Path, args: &[&str]) -> std::io::Result<Done> {
        let mut command = Command::new("/usr/bin/security");
        try_run(&self.root, command.args(args).env("HOME", home), "")
    }

    /// `security` in the temporary home, which must succeed.
    fn set(&self, args: &[&str]) {
        let done = self.security(&self.home(), args);
        assert_eq!(done.code, Some(0), "{args:?}: {}", done.all());
    }

    fn command(&self) -> Command {
        let mut command = Command::new(TILES);
        command
            .env_clear()
            .env("HOME", self.home())
            .env("XDG_CONFIG_HOME", self.home().join(".config"))
            .env("CODEX_HOME", self.home().join(".codex"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("path").display()),
            )
            .env("TILES_CONFIG_DIR", self.root.join("config"))
            .env("TILES_STATE_DIR", self.root.join("config"))
            .env("TILES_CACHE_DIR", self.root.join("cache"))
            .env("TILES_UPDATE_CHECK", "off")
            .env("TILES_DISPLAYS", "off")
            .env("TERM_PROGRAM", "WarpTerminal")
            .env("DYLD_INSERT_LIBRARIES", self.root.join("quiet.dylib"))
            .current_dir(&self.root)
            .stderr(Stdio::null());
        if self.no_session.get() {
            command.env("TILES_TEST_NO_SESSION", "1");
        }
        command
    }

    /// `tiles <args>`, which must succeed and print no key.
    fn tiles(&self, args: &[&str], stdin: &str) -> Done {
        let done = run(&self.root, self.command().args(args), stdin);
        assert_eq!(done.code, Some(0), "tiles {args:?}: {}", done.all());
        assert!(!done.all().contains(MADE_UP), "tiles {args:?}");
        done
    }

    /// A new unlocked keychain with nothing in it, the only one of the
    /// temporary home, and no install.
    fn fresh(&self) {
        let n = self.keychains.get() + 1;
        self.keychains.set(n);
        self.remove_keychain();
        let path = self.root.join(format!("tiles-test-{n}.keychain-db"));
        self.keychain.replace(path.clone());
        let path = path.to_str().unwrap();
        self.set(&["create-keychain", "-p", PASSWORD, path]);
        self.set(&["set-keychain-settings", path]);
        self.set(&["list-keychains", "-d", "user", "-s", path]);
        self.set(&["default-keychain", "-d", "user", "-s", path]);
        self.unlock();
        for what in ["default-keychain", "list-keychains"] {
            let now = self.security(&self.home(), &[what, "-d", "user"]).out;
            assert_eq!(paths(&now), [path], "{what}");
        }
        self.unset();
    }

    fn remove_keychain(&self) {
        let path = self.keychain.borrow().clone();
        if path.exists() {
            let path = path.to_str().unwrap();
            let _ = self.try_security(&self.home(), &["delete-keychain", path]);
        }
    }

    fn lock(&self) {
        self.set(&["lock-keychain", self.keychain.borrow().to_str().unwrap()]);
    }

    fn unlock(&self) {
        let path = self.keychain.borrow();
        self.set(&["unlock-keychain", "-p", PASSWORD, path.to_str().unwrap()]);
    }

    /// Stores the made-up login as a person does.
    fn set_key(&self) {
        self.tiles(
            &["omni", "set-key", &format!("https://{HOST}")],
            &format!("{MADE_UP}\n"),
        );
        let path = self.keychain.borrow();
        self.set(&[
            "find-generic-password",
            "-s",
            "tiles.omni",
            "-a",
            "url",
            path.to_str().unwrap(),
        ]);
    }

    /// Stores an item as another program, whose reads by Tiles macOS asks
    /// about.
    fn add(&self, account: &str, value: &str) {
        let args = ["add-generic-password", "-s", "tiles.omni", "-a", account];
        self.set(&[&args[..], &["-w", value, "-T", "/usr/bin/security"]].concat());
    }

    fn delete(&self, account: &str) {
        let path = self.keychain.borrow();
        let args = ["delete-generic-password", "-s", "tiles.omni", "-a", account];
        self.set(&[&args[..], &[path.to_str().unwrap()]].concat());
    }

    /// Removes what an install wrote.
    fn unset(&self) {
        for dir in [".config", ".codex"] {
            let _ = fs::remove_dir_all(self.home().join(dir));
        }
    }

    fn opencode(&self) -> PathBuf {
        self.home().join(".config/opencode/config.json")
    }

    fn codex(&self) -> PathBuf {
        self.home().join(".codex/config.toml")
    }

    fn permission(&self) -> serde_json::Value {
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(self.opencode()).unwrap()).unwrap();
        config["permission"].clone()
    }

    /// Takes the asking out of both installs, as an earlier one with no
    /// login left them.
    fn stop_asking(&self) {
        let mut config: serde_json::Value =
            serde_json::from_slice(&fs::read(self.opencode()).unwrap()).unwrap();
        config["permission"] = allows();
        fs::write(self.opencode(), config.to_string()).unwrap();
        let text = fs::read_to_string(self.codex()).unwrap();
        fs::write(self.codex(), text.replace(PROMPT, "")).unwrap();
    }

    /// `tiles install` of both harnesses: whether they ask, and what it said.
    fn install(&self) -> (bool, [String; 2]) {
        let said = ["opencode", "codex"].map(|h| {
            let done = self.tiles(&["install", h], "");
            assert!(!done.all().contains(HOST), "{}", done.all());
            done.err
        });
        let asks = self.permission() == asks();
        assert!(asks || self.permission() == allows());
        let codex = fs::read_to_string(self.codex()).unwrap();
        assert_eq!(codex.contains(PROMPT), asks, "{codex}");
        (asks, said)
    }

    fn setup(&self) -> String {
        self.tiles(&["setup", "--dry-run"], "").all()
    }

    fn doctor(&self) -> String {
        self.tiles(&["doctor"], "").all()
    }

    /// The `TILES_RUN_OMNI` a session `tiles run` starts gets, and that Omni's
    /// tools are in its plan only with it.
    fn run_omni(&self, omni: bool) {
        for (harness, sets) in [("opencode", "\":\""), ("codex", "=\"")] {
            let args = ["run", "--dry-run", "--terminal", "warp", harness];
            let plan = self.tiles(&args, "").out;
            let want = format!("TILES_RUN_OMNI{sets}{}\"", u8::from(omni));
            assert!(plan.contains(&want), "{want}: {plan}");
            assert_eq!(plan.contains("omni_topics"), omni, "{plan}");
        }
    }

    /// The commands with a login that reads.
    fn reads(&self) {
        let (asks, said) = self.install();
        assert!(asks, "{said:?}");
        assert!(!said.concat().contains("cannot be used"), "{said:?}");
        let doctor = self.doctor();
        let line = format!("omni: connected to {HOST}, API key set in the Keychain");
        assert!(doctor.contains(&line), "{doctor}");
        let setup = self.setup();
        assert!(
            setup.contains(&format!("set up for {HOST}, key in the Keychain")),
            "{setup}"
        );
        self.run_omni(true);
    }

    /// The commands with no login.
    fn absent(&self) {
        self.unset();
        let (asks, said) = self.install();
        assert!(!asks, "{said:?}");
        assert!(!said.concat().contains("cannot be used"), "{said:?}");
        let doctor = self.doctor();
        assert!(
            doctor.contains("omni: not connected (optional); "),
            "{doctor}"
        );
        let setup = self.setup();
        assert!(
            setup.lines().any(|l| l.trim_start().starts_with("Omni ")
                && l.ends_with(" (not connected; optional, see tiles omni --help)")),
            "{setup}"
        );
        self.run_omni(false);
    }

    /// The commands with a login that cannot be read, over no install, one
    /// that asks and one that does not.
    fn unreadable(&self, says: &Says<'_>) {
        let Says {
            there,
            why,
            doctor,
            finish,
        } = *says;
        self.unset();
        let installs = |over: &str| {
            let (asks, said) = self.install();
            assert!(asks, "over {over}: {said:?}");
            let note = format!("tiles: {there} an Omni login, but it cannot be used: {why}");
            for said in said {
                assert!(said.contains(&note), "over {over}: {said}");
                assert!(said.contains("ask before each call"), "{said}");
            }
        };
        let setup_says = |row: &str| {
            let setup = self.setup();
            for row in ["OpenCode       ", "Codex          "].map(|h| format!("  {h}({row})\n")) {
                assert!(setup.contains(&row), "{setup}");
            }
            assert!(setup.contains(why), "{setup}");
            assert!(setup.contains(&format!("to finish: {finish}")), "{setup}");
            assert!(!setup.contains(HOST), "{setup}");
        };
        installs("no install");
        installs("one that asks");
        setup_says("already set up");
        self.stop_asking();
        setup_says("would configure");
        let printed = self.doctor();
        let line = format!("omni: {there} a login, but it cannot be used: {doctor}");
        for line in [
            line.as_str(),
            "run tiles install opencode",
            "run tiles install codex",
        ] {
            assert!(printed.contains(line), "{line}: {printed}");
        }
        assert!(!printed.contains(HOST), "{printed}");
        installs("one that does not ask");
        self.run_omni(true);
    }

    /// [`Lab::unreadable`] for a read refused with `status`.
    fn refused(&self, account: &str, status: &str) {
        self.unreadable(&Says {
            there: "there may be",
            why: &format!("the Keychain refused to read Tiles' Omni login (status {status})"),
            doctor: &format!("the Keychain refused to read tiles.omni/{account} (status {status})"),
            finish: "unlock the login Keychain, or allow tiles in Keychain Access",
        });
    }

    /// The status `tiles install` names, `None` where it says nothing of one.
    fn status(&self) -> Option<String> {
        let said = self.install().1.concat();
        let after = said.split_once("(status ")?.1;
        Some(after.split_once(')').unwrap().0.to_string())
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.remove_keychain();
        // Nothing here panics before the settings are put back.
        let now = |what| {
            let done = self.try_security(&self.real, &[what, "-d", "user"]);
            done.map_or_else(|e| e.to_string(), |done| done.out)
        };
        let same = now("default-keychain") == self.default && now("list-keychains") == self.list;
        if !same && !self.list.is_empty() {
            let list = paths(&self.list);
            let mut args = vec!["list-keychains", "-d", "user", "-s"];
            args.extend(list.iter().map(String::as_str));
            let _ = self.try_security(&self.real, &args);
            for default in paths(&self.default) {
                let args = ["default-keychain", "-d", "user", "-s", &default];
                let _ = self.try_security(&self.real, &args);
            }
        }
        let _ = fs::remove_dir_all(&self.root);
        // A panic while another unwinds would abort.
        if !std::thread::panicking() {
            assert!(same, "the runner's own keychain settings were changed");
        }
    }
}

fn asks() -> serde_json::Value {
    with_pane(serde_json::json!({
        "tiles_chart": "ask",
        "tiles_theme": "ask",
        "tiles_omni_topics": "ask",
        "tiles_omni_fields": "ask",
    }))
}

fn allows() -> serde_json::Value {
    with_pane(serde_json::json!({ "tiles_chart": "allow", "tiles_theme": "allow" }))
}

/// `permission` with the pane's tools, which an install sets to `ask` in
/// every case where the build has them (ADR-073).
fn with_pane(mut permission: serde_json::Value) -> serde_json::Value {
    for tool in tiles_mcp::PANE_TOOLS {
        permission[format!("tiles_{tool}")] = "ask".into();
    }
    permission
}

#[test]
#[ignore = "CI's macOS job alone runs it, on a runner that is thrown away after"]
fn a_login_the_keychain_refuses_installs_to_ask() {
    if let Some(why) = refusal(cfg!(target_os = "macos"), &|key| std::env::var(key).ok()) {
        panic!("{why}");
    }
    let lab = Lab::new();

    lab.fresh();
    lab.absent();

    // With no Tiles item a locked keychain may say not found or refuse; an
    // install does as it says (ADR-074).
    lab.lock();
    match lab.status() {
        None => {
            println!("locked, no item: not found");
            lab.absent();
        }
        Some(status) => {
            println!("locked, no item: status {status}");
            // The URL, or the search for a key with none.
            let url = lab.doctor().contains("tiles.omni/url ");
            lab.refused(if url { "url" } else { "api-key" }, &status);
        }
    }

    lab.fresh();
    lab.set_key();
    lab.reads();
    lab.lock();
    for (no_session, status) in [(false, REFUSED), (true, NO_SESSION)] {
        lab.no_session.set(no_session);
        assert_eq!(lab.status().as_deref(), Some(status));
        lab.refused("url", status);
    }
    lab.no_session.set(false);
    lab.unlock();
    lab.reads();

    // An item that is not text.
    lab.fresh();
    let stored = run(
        &lab.root,
        lab.command()
            .arg("version")
            .env("TILES_TEST_STORE_NOT_TEXT", "1"),
        "",
    );
    assert_eq!(stored.code, Some(0), "{}", stored.all());
    lab.unreadable(&Says {
        there: "there is",
        why: "an item of Tiles' Omni login in the Keychain is not text",
        doctor: "the Keychain item tiles.omni/url is not text",
        finish: "tiles omni set-key <your Omni URL>",
    });

    // A key with no URL, as a set-key cut short between the two leaves it.
    lab.fresh();
    lab.set_key();
    lab.delete("url");
    lab.unreadable(&Says {
        there: "there is",
        why: "the Keychain holds an Omni API key but no Omni URL",
        doctor: "the Keychain holds an Omni API key but no Omni URL",
        finish: "tiles omni set-key <your Omni URL>",
    });
    // Its attributes are found while it is locked, or the search is refused.
    lab.lock();
    let (asks, said) = lab.install();
    assert!(asks, "{said:?}");
    println!("locked, a key with no URL: {said:?}");
    lab.unlock();

    // A key item another program made, which an install finds and does not
    // read, so macOS has nothing to ask.
    lab.fresh();
    lab.set_key();
    let account = format!("api-key@{HOST}");
    lab.delete(&account);
    lab.add(&account, MADE_UP);
    let (asks, said) = lab.install();
    assert!(asks, "{said:?}");
    assert!(!said.concat().contains("cannot be used"), "{said:?}");
    let doctor = run(&lab.root, lab.command().arg("doctor"), "").all();
    assert!(doctor.contains("omni: there may be a login"), "{doctor}");
    assert!(!doctor.contains(MADE_UP));

    // An item another program made, which macOS would ask a person about.
    lab.fresh();
    let url = format!("https://{HOST}");
    lab.add("url", &url);
    let status = lab.status().expect("the read is refused");
    println!("another program's item: status {status}");
    assert!([NO_SESSION, REFUSED].contains(&status.as_str()), "{status}");
    lab.refused("url", &status);

    // Nothing reached the runner's own keychains.
    let real = lab.real.clone();
    let found = lab.security(&real, &["find-generic-password", "-s", "tiles.omni"]);
    assert_eq!(found.code, Some(NOT_FOUND));
}
