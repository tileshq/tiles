//! `tiles update` against a fake releases directory and a fake `gh`, never
//! the real repository or the network, and the daily check's gate, state
//! and notice (ADR-032).

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{
    Args, CURL, Context, Installed, RELEASES_HOST, RELEASES_REPO, SSH_KEYGEN, State, Track,
    Version, archive_version, doctor_line, due, elsewhere, expected_sum, installed, keep_track,
    kept_after, latest_from_metadata, left_in, metadata_url, newest_from_list, nightly_key,
    nightly_refused, notice, parse, read_state, refresh, release_key, repo, sha256, state_path,
    target_for, target_of, track, track_path, update,
};

const TARGET: &str = "aarch64-apple-darwin";

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes an executable script through a process of its own, so that this
/// one never holds it open for writing. Linux refuses to start a file open
/// for writing, and a child another test's thread forks while a handle is
/// open here keeps its copy until it execs. Writing under another name and
/// renaming would not help: the handle is on the file, not its name.
fn script(path: &Path, body: &str) {
    use std::io::Write as _;
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut text = writer.stdin.take().unwrap();
    text.write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
        .unwrap();
    drop(text);
    assert!(writer.wait().unwrap().success());
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// A throwaway release key, `key`, and another, `other`, made once for
/// this test process with the `ssh-keygen` `tiles update` runs. No test
/// reads the real release key's private half, which exists only in the
/// release workflow.
fn keys() -> &'static Path {
    static KEYS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        let dir = scratch("keys");
        for (name, comment) in [("key", "tiles-release"), ("other", "other")] {
            let made = Command::new(SSH_KEYGEN)
                .args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"])
                .arg(dir.join(name))
                .stdin(Stdio::null())
                .status()
                .unwrap();
            assert!(made.success());
        }
        dir
    })
}

/// The throwaway release key's public half, as `scripts/install.sh` pins
/// the real one.
fn test_key() -> String {
    std::fs::read_to_string(keys().join("key.pub"))
        .unwrap()
        .trim()
        .to_string()
}

/// The other throwaway key's public half, which the tests pin as the
/// nightly key.
fn other_key() -> String {
    std::fs::read_to_string(keys().join("other.pub"))
        .unwrap()
        .trim()
        .to_string()
}

/// `<sums>.sig`.
fn sig_of(sums: &Path) -> PathBuf {
    let mut sig = sums.as_os_str().to_owned();
    sig.push(".sig");
    PathBuf::from(sig)
}

/// Signs `sums` into `<sums>.sig` with `key` of [`keys`] for `namespace`.
fn sign(sums: &Path, key: &str, namespace: &str) {
    let _ = std::fs::remove_file(sig_of(sums));
    let signed = Command::new(SSH_KEYGEN)
        .args(["-q", "-Y", "sign", "-f"])
        .arg(keys().join(key))
        .args(["-n", namespace])
        .arg(sums)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(signed.success());
}

/// A release of `version` in `dir`: its archive, whose `tiles` answers
/// `--version` with `says`, `SHA256SUMS` and `SHA256SUMS.sig` by the test
/// release key.
fn release(dir: &Path, version: &str, says: &str) -> (PathBuf, PathBuf) {
    release_running(dir, version, &format!("echo \"tiles {says}\""))
}

/// [`release`] with a `tiles` that runs `body`.
fn release_running(dir: &Path, version: &str, body: &str) -> (PathBuf, PathBuf) {
    let name = format!("tiles-v{version}-{TARGET}");
    let stage = dir.join(format!("stage-{version}"));
    std::fs::create_dir_all(stage.join(&name)).unwrap();
    script(&stage.join(&name).join("tiles"), body);
    let archive = dir.join(format!("{name}.tar.gz"));
    let made = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&stage)
        .arg(&name)
        .status()
        .unwrap();
    assert!(made.success());
    let sums = dir.join("SHA256SUMS");
    std::fs::write(
        &sums,
        format!(
            "{}  {name}.tar.gz\n",
            hex(&sha256(&std::fs::read(&archive).unwrap()))
        ),
    )
    .unwrap();
    sign(&sums, "key", "tiles-release");
    std::fs::remove_dir_all(&stage).unwrap();
    (archive, sums)
}

/// A nightly build of `version` in `dir`, as [`release`], with
/// `SHA256SUMS.sig` by the test nightly key, the other key, under the
/// nightly namespace.
fn nightly(dir: &Path, version: &str) -> (PathBuf, PathBuf) {
    let (archive, sums) = release(dir, version, version);
    sign(&sums, "other", "tiles-nightly");
    (archive, sums)
}

/// A fake `gh` that logs its arguments, answers `auth status` with
/// `auth_exit`, names `latest` as the latest release and copies every file
/// in `releases` into a download's `--dir`.
fn fake_gh(dir: &Path, releases: &Path, latest: &str, auth_exit: u8) -> PathBuf {
    let gh = dir.join("gh");
    script(
        &gh,
        &format!(
            r#"echo "$*" >> "{log}"
case "$1 $2" in
  "auth status") exit {auth_exit} ;;
  "release view") echo {latest} ;;
  "release download")
    while [ $# -gt 0 ]; do [ "$1" = --dir ] && cp "{releases}/"* "$2/"; shift; done ;;
esac"#,
            log = dir.join("gh.log").display(),
            releases = releases.display(),
        ),
    );
    gh
}

fn gh_log(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("gh.log")).unwrap_or_default()
}

/// A loopback address nothing listens on: a download from it fails at
/// once.
const CLOSED: &str = "http://127.0.0.1:9";

/// A loopback HTTP server for the files in `dir`, as GitHub serves a public
/// release: `/<repo>/releases/latest` redirects to `.../tag/<latest>`, a
/// release file redirects to `/assets/<file>`, which serves the file, and
/// anything else is `404`. It logs each request's path and serves until the
/// test process ends.
struct Releases {
    host: String,
    server: tiles_net::loopback::Server,
}

impl Releases {
    fn serve(dir: &Path, latest: &str) -> Self {
        Self::failing(dir, latest, "", "")
    }

    /// [`Releases::serve`], but the release file `failed` is answered with
    /// `status`, such as GitHub's `403` rate limit or a `503`.
    fn failing(dir: &Path, latest: &str, failed: &str, status: &str) -> Self {
        use tiles_net::loopback::{Answer, Server};
        let (dir, latest) = (dir.to_path_buf(), latest.to_string());
        let (failed, status) = (failed.to_string(), status.to_string());
        let server = Server::start(move |path| {
            let file = path.rsplit('/').next().unwrap_or("");
            let here = dir.join(file);
            if !failed.is_empty() && path.contains("/releases/download/") && file == failed {
                Answer::new(&status, b"try again")
            } else if path.ends_with("/releases/latest") {
                Answer::redirect(
                    &path.replace("/releases/latest", &format!("/releases/tag/{latest}")),
                )
            } else if path.contains("/releases/tag/") {
                Answer::new("200 OK", b"a release page")
            } else if path.contains("/releases/download/") && here.is_file() {
                Answer::redirect(&format!("/assets/{file}"))
            } else if path.starts_with("/assets/") && here.is_file() {
                Answer::new("200 OK", &std::fs::read(here).unwrap())
            } else {
                Answer::new("404 Not Found", b"Not Found")
            }
        });
        Self {
            host: server.base.clone(),
            server,
        }
    }

    fn requests(&self) -> Vec<String> {
        self.server.requests()
    }
}

struct Machine {
    root: PathBuf,
    vars: HashMap<String, String>,
    gh: Option<PathBuf>,
    current: &'static str,
    /// The release key this `tiles` pins: the test key.
    key: String,
    /// The nightly key this `tiles` pins: the other test key.
    nightly_key: String,
    /// The track this machine follows unless `--channel` names one.
    track: Track,
    /// What the read of the release list answers on the nightly track.
    newest: Result<Version, String>,
    ssh_keygen: PathBuf,
    /// Where public release pages are served: by default a loopback port
    /// nothing listens on, so a test never reaches the network.
    host: String,
    /// The `tiles` running, when it is not [`Machine::dest`].
    running: Option<PathBuf>,
    /// `cargo` on `PATH`.
    cargo: Option<PathBuf>,
    /// The release build for this machine: [`TARGET`] by default.
    target: &'static str,
}

impl Machine {
    /// A machine with `tiles` 0.1.4 in `bin/` and a release v9.9.9 in
    /// `releases/`, offered by a signed-in fake `gh`.
    fn new(name: &str) -> Self {
        let root = scratch(name);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("work")).unwrap();
        std::fs::create_dir_all(root.join("releases")).unwrap();
        script(
            &root.join("bin/tiles"),
            "echo \"tiles 0.1.4 (intent schema 1)\"",
        );
        release(&root.join("releases"), "9.9.9", "9.9.9");
        let gh = fake_gh(&root, &root.join("releases"), "v9.9.9", 0);
        let mut vars = HashMap::new();
        vars.insert("PATH".to_string(), root.join("bin").display().to_string());
        Self {
            root,
            vars,
            gh: Some(gh),
            current: "0.1.4",
            key: test_key(),
            nightly_key: other_key(),
            track: Track::Stable,
            newest: Err("GitHub answered 404".into()),
            ssh_keygen: PathBuf::from(SSH_KEYGEN),
            host: CLOSED.to_string(),
            running: None,
            cargo: None,
            target: TARGET,
        }
    }

    fn dest(&self) -> PathBuf {
        self.root.join("bin/tiles")
    }

    fn run(&self, args: &Args) -> Result<Vec<String>, String> {
        let env = |k: &str| self.vars.get(k).cloned();
        update(
            args,
            &Context {
                env: &env,
                gh: self.gh.clone(),
                cargo: self.cargo.clone(),
                current: self.current,
                target: self.target,
                dest: self.dest(),
                running: Some(self.running.clone().unwrap_or_else(|| self.dest())),
                work: self.root.join("work"),
                latest: &|_| Err("GitHub answered 404".into()),
                release_key: &self.key,
                nightly_key: &self.nightly_key,
                track: self.track,
                newest: &|_| self.newest.clone(),
                ssh_keygen: &self.ssh_keygen,
                curl: Path::new(CURL),
                host: &self.host,
            },
        )
    }

    /// Nothing but `tiles` in `bin/` and nothing left in `work/`.
    fn assert_clean(&self) {
        let names = |d: &str| -> Vec<String> {
            std::fs::read_dir(self.root.join(d))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names("bin"), ["tiles"]);
        assert!(names("work").is_empty(), "{:?}", names("work"));
    }

    fn installed_says(&self) -> String {
        String::from_utf8(
            Command::new(self.dest())
                .arg("--version")
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    }
}

#[test]
fn the_releases_location_is_one_constant_with_an_override() {
    assert_eq!(RELEASES_REPO, "tileshq/tiles");
    assert_eq!(repo(&|_| None).unwrap(), RELEASES_REPO);
    let set = |v: &'static str| move |k: &str| (k == "TILES_RELEASES_REPO").then(|| v.to_string());
    assert_eq!(repo(&set("acme/tiles")).unwrap(), "acme/tiles");
    for bad in [
        "acme",
        "acme/",
        "/tiles",
        "a/b/c",
        "../x",
        "a/..",
        "a b/c",
        "acme/t\u{1b}[2J",
    ] {
        assert!(repo(&set(bad)).is_err(), "{bad:?}");
    }
    assert_eq!(
        metadata_url("tileshq/tiles"),
        "https://api.github.com/repos/tileshq/tiles/releases/latest"
    );
}

#[test]
fn versions_tags_and_archive_names_parse_strictly() {
    assert_eq!(Version::parse("v0.1.4"), Some(Version::release(0, 1, 4)));
    assert_eq!(Version::parse("0.10.0"), Some(Version::release(0, 10, 0)));
    assert!(Version::release(0, 10, 0) > Version::release(0, 9, 9));
    for bad in [
        "",
        "v",
        "1.2",
        "1.2.3.4",
        "1.2.x",
        "1..3",
        "v1.2.3-rc1",
        "1.2.3 ",
        "1234567890.0.0",
    ] {
        assert_eq!(Version::parse(bad), None, "{bad:?}");
    }
    let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert_eq!(
        args(&["v0.1.5", "--allow-older"]).unwrap(),
        Args {
            check: false,
            allow_older: true,
            tag: Some(Version::release(0, 1, 5)),
            channel: None,
        }
    );
    assert!(args(&["--check"]).unwrap().check);
    assert!(args(&["0.1.5"]).is_err(), "a tag carries its v");
    assert!(args(&["v0.1.5", "v0.1.6"]).is_err());
    assert!(args(&["--check", "v0.1.5"]).is_err());
    assert!(args(&["--force"]).is_err());
    assert_eq!(
        args(&["-"]).unwrap_err(),
        "\"-\" is not a release tag; use one such as v0.3.0"
    );
    assert_eq!(
        archive_version("tiles-v0.1.5-aarch64-apple-darwin.tar.gz", TARGET),
        Some(Version::release(0, 1, 5))
    );
    assert_eq!(
        archive_version("tiles-v0.1.5-x86_64-apple-darwin.tar.gz", TARGET),
        None
    );
    assert_eq!(
        archive_version("tiles-v0.1.5-aarch64-apple-darwin.zip", TARGET),
        None
    );
}

#[test]
fn a_nightly_version_parses_only_as_a_release_one_and_sorts_below_its_release() {
    let nightly = "v0.4.1-nightly.20260102.1234";
    // The parser every release path uses still reads X.Y.Z alone.
    assert_eq!(Version::parse(nightly), None);
    assert_eq!(Version::parse("0.4.1-nightly.20260102.1234"), None);
    let v = Version::parse_release(nightly).unwrap();
    assert!(v.is_nightly());
    assert_eq!(v.to_string(), "0.4.1-nightly.20260102.1234");
    assert_eq!(Version::parse_release(&v.to_string()), Some(v));
    assert_eq!(
        Version::parse_release("v0.4.1"),
        Some(Version::release(0, 4, 1))
    );
    assert!(!Version::release(0, 4, 1).is_nightly());
    // 0.4.0 < every 0.4.1 nightly < 0.4.1, nightlies by date, then run.
    let at = |s: &str| Version::parse_release(s).unwrap();
    let order = [
        "0.4.0",
        "0.4.1-nightly.20260101.9",
        "0.4.1-nightly.20260102.10",
        "0.4.1-nightly.20260102.1234",
        "0.4.1-nightly.20260103.2",
        "0.4.1",
        "0.4.2-nightly.20260101.1",
    ];
    for pair in order.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{pair:?}");
    }
    assert_eq!(
        at("0.4.1-nightly.00000001.7").to_string(),
        "0.4.1-nightly.00000001.7"
    );
    for bad in [
        "v0.4.0-rc.1",
        "v0.4.1-nightly",
        "v0.4.1-nightly.20260102",
        "v0.4.1-nightly.2026012.1",
        "v0.4.1-nightly.202601021.1",
        "v0.4.1-nightly.20260102.",
        "v0.4.1-nightly.20260102.1.2",
        "v0.4.1-nightly.2026O102.1",
        "v0.4.1-nightly.20260102.1234567890",
        "v0.4-nightly.20260102.1",
        "vv0.4.1-nightly.20260102.1",
        "v0.4.1-beta.20260102.1",
        "v0.4.1-nightly.20260102.1 ",
    ] {
        assert_eq!(Version::parse_release(bad), None, "{bad:?}");
    }
    assert_eq!(
        archive_version(
            "tiles-v0.4.1-nightly.20260102.1234-aarch64-apple-darwin.tar.gz",
            TARGET
        ),
        Some(v)
    );
    // The release list: the newest non-draft tag, a release's or a nightly's.
    let list = |tags: &[(&str, bool)]| {
        let body: Vec<serde_json::Value> = tags
            .iter()
            .map(|(t, draft)| serde_json::json!({"tag_name": t, "draft": draft}))
            .collect();
        newest_from_list(serde_json::Value::Array(body).to_string().as_bytes())
    };
    assert_eq!(
        list(&[
            ("v0.4.0", false),
            ("v0.4.1-nightly.20260102.1234", false),
            ("v0.4.1-nightly.20260103.1", true),
            ("v0.4.1-rc.1", false),
            ("0.9.0", false),
        ]),
        Some(v)
    );
    assert_eq!(
        list(&[("v0.4.1-nightly.20260102.1234", false), ("v0.4.1", false)]),
        Some(Version::release(0, 4, 1))
    );
    assert_eq!(list(&[]), None);
    assert_eq!(newest_from_list(b"{\"tag_name\": \"v0.4.1\"}"), None);
    // Latest-release metadata never names a nightly; one that did is read as none.
    assert_eq!(
        latest_from_metadata(br#"{"tag_name": "v0.4.1-nightly.20260102.1234"}"#),
        None
    );
}

#[test]
fn sums_are_read_by_name_and_a_conflict_is_refused() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let name = "tiles-v1.0.0-aarch64-apple-darwin.tar.gz";
    assert_eq!(
        expected_sum(&format!("{b}  other.tar.gz\n{a}  {name}\n"), name).unwrap(),
        [0xaa; 32]
    );
    assert_eq!(
        expected_sum(&format!("{a} *{name}\n"), name).unwrap(),
        [0xaa; 32]
    );
    assert!(
        expected_sum(&format!("{b}  other.tar.gz\n"), name)
            .unwrap_err()
            .contains("no line for")
    );
    assert!(
        expected_sum(&format!("{a}  {name}\n{b}  {name}\n"), name)
            .unwrap_err()
            .contains("two sums")
    );
    assert!(expected_sum(&format!("xyz  {name}\n"), name).is_err());
}

#[test]
fn gh_downloads_the_latest_release_and_it_replaces_tiles_in_one_rename() {
    let m = Machine::new("gh");
    let mut old = std::fs::File::open(m.dest()).unwrap();
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(
        lines,
        [format!(
            "updated tiles from 0.1.4 to 9.9.9 at {}",
            m.dest().display()
        )]
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
    let mut was = String::new();
    std::io::Read::read_to_string(&mut old, &mut was).unwrap();
    assert!(
        was.contains("0.1.4"),
        "the old file is untouched, only renamed over: {was}"
    );
    let log = gh_log(&m.root);
    assert!(log.contains("auth status\n"), "{log}");
    assert!(
        log.contains("release view --repo tileshq/tiles --json tagName --jq .tagName\n"),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "release download v9.9.9 --repo tileshq/tiles --dir {}",
            m.root.join("work").display()
        )),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "--pattern tiles-v9.9.9-{TARGET}.tar.gz --pattern SHA256SUMS --pattern SHA256SUMS.sig\n"
        )),
        "{log}"
    );
    m.assert_clean();
}

#[test]
fn a_tampered_sum_or_archive_is_refused_and_nothing_is_replaced() {
    let m = Machine::new("tampered-sum");
    let sums = m.root.join("releases/SHA256SUMS");
    let text = std::fs::read_to_string(&sums).unwrap();
    let flipped = if text.starts_with('0') { "1" } else { "0" };
    std::fs::write(&sums, format!("{flipped}{}", &text[1..])).unwrap();
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(
        e, "SHA256SUMS is not signed by the Tiles release key; nothing was replaced",
        "a sum changed after signing"
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();

    let m = Machine::new("tampered-archive");
    let archive = m
        .root
        .join(format!("releases/tiles-v9.9.9-{TARGET}.tar.gz"));
    let mut bytes = std::fs::read(&archive).unwrap();
    bytes.push(0);
    std::fs::write(&archive, bytes).unwrap();
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!("tiles-v9.9.9-{TARGET}.tar.gz does not match SHA256SUMS; nothing was replaced")
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();

    let m = Machine::new("no-sum");
    std::fs::write(m.root.join("releases/SHA256SUMS"), "").unwrap();
    sign(&m.root.join("releases/SHA256SUMS"), "key", "tiles-release");
    assert!(
        m.run(&Args::default())
            .unwrap_err()
            .contains("SHA256SUMS has no line for")
    );
    m.assert_clean();
}

/// A machine whose release v9.9.9 holds a `tiles` that leaves a mark when
/// it runs, and the mark's path.
fn marked(name: &str) -> (Machine, PathBuf) {
    let m = Machine::new(name);
    let mark = m.root.join("ran");
    let releases = m.root.join("releases");
    std::fs::remove_dir_all(&releases).unwrap();
    std::fs::create_dir_all(&releases).unwrap();
    release_running(&releases, "9.9.9", &leaves(&mark));
    (m, mark)
}

/// The body of a `tiles` 9.9.9 that leaves `mark` when it runs.
fn leaves(mark: &Path) -> String {
    format!("touch \"{}\"\necho \"tiles 9.9.9\"", mark.display())
}

/// `m` refuses its release with `why`: the new `tiles` never ran, the
/// installed one is untouched and nothing is left behind.
fn assert_refused(m: &Machine, mark: &Path, why: &str) {
    assert_eq!(m.run(&Args::default()).unwrap_err(), why);
    assert!(!mark.exists(), "the refused release's tiles ran");
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

const NOT_SIGNED: &str = "SHA256SUMS is not signed by the Tiles release key; nothing was replaced";

/// `scripts/install.sh` refuses each of these releases, and so does
/// `tiles update`, before its `tiles` runs (ADR-056, ADR-129).
#[test]
fn only_a_release_the_release_key_signed_runs_or_is_installed() {
    let (m, mark) = marked("unsigned");
    std::fs::remove_file(m.root.join("releases/SHA256SUMS.sig")).unwrap();
    assert_refused(
        &m,
        &mark,
        "release v9.9.9 of tileshq/tiles has no SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; nothing was replaced",
    );

    let (m, mark) = marked("wrong-key");
    sign(
        &m.root.join("releases/SHA256SUMS"),
        "other",
        "tiles-release",
    );
    assert_refused(&m, &mark, NOT_SIGNED);

    let (m, mark) = marked("wrong-namespace");
    sign(&m.root.join("releases/SHA256SUMS"), "key", "file");
    assert_refused(&m, &mark, NOT_SIGNED);

    let (m, mark) = marked("damaged");
    std::fs::write(m.root.join("releases/SHA256SUMS.sig"), "not a signature\n").unwrap();
    assert_refused(&m, &mark, NOT_SIGNED);

    // The wrong file: an honest release's signature beside a SHA256SUMS
    // rewritten for another archive.
    let m = Machine::new("wrong-file");
    let releases = m.root.join("releases");
    let honest = std::fs::read(releases.join("SHA256SUMS.sig")).unwrap();
    let mark = m.root.join("ran");
    release_running(&releases, "9.9.9", &leaves(&mark));
    std::fs::write(releases.join("SHA256SUMS.sig"), honest).unwrap();
    assert_refused(&m, &mark, NOT_SIGNED);

    // A tiles whose install.sh pinned no key checks nothing out.
    let (mut m, mark) = marked("no-key");
    m.key = String::new();
    assert_refused(&m, &mark, NOT_SIGNED);

    let (mut m, mark) = marked("no-ssh-keygen");
    m.ssh_keygen = m.root.join("ssh-keygen");
    assert_refused(
        &m,
        &mark,
        &format!(
            "cannot run {} to check the signature of SHA256SUMS: No such file or directory (os error 2); nothing was replaced",
            m.root.join("ssh-keygen").display()
        ),
    );
}

/// The key `tiles update` checks with is the one `scripts/install.sh` pins,
/// read from it, and the release key of ADR-124.
#[test]
fn the_release_key_is_the_one_install_sh_pins() {
    let script = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install.sh"),
    )
    .unwrap();
    assert!(
        script
            .lines()
            .any(|l| l == format!("signing_key='{}'", release_key())),
        "{}",
        release_key()
    );
    let dir = scratch("pinned");
    std::fs::write(dir.join("pinned.pub"), format!("{}\n", release_key())).unwrap();
    let fingerprint = Command::new(SSH_KEYGEN)
        .arg("-l")
        .arg("-f")
        .arg(dir.join("pinned.pub"))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&fingerprint.stdout),
        "256 SHA256:YFAW2h5ejCHXIXfesiMBPviN1ZSHN7OplGiuVal3W3M tiles-release (ED25519)\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_binary_that_does_not_say_its_version_is_not_installed() {
    let m = Machine::new("liar");
    std::fs::remove_dir_all(m.root.join("releases")).unwrap();
    std::fs::create_dir_all(m.root.join("releases")).unwrap();
    release(&m.root.join("releases"), "9.9.9", "6.6.6");
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(
        e,
        "the new binary's --version does not say 9.9.9; nothing was replaced"
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

/// A new binary's first launch can take more than 5 s on a slow Mac, so
/// one that answers `--version` after 6 s is still installed.
#[test]
fn a_new_binary_slow_to_say_its_version_is_installed() {
    let m = Machine::new("slow-new");
    let releases = m.root.join("releases");
    std::fs::remove_dir_all(&releases).unwrap();
    std::fs::create_dir_all(&releases).unwrap();
    release_running(&releases, "9.9.9", "sleep 6\necho \"tiles 9.9.9\"");
    assert!(m.run(&Args::default()).is_ok());
    assert!(m.installed_says().starts_with("tiles 9.9.9"));
    m.assert_clean();
    let _ = std::fs::remove_dir_all(&m.root);
}

/// A new binary that never answers `--version` is refused once the wait
/// is over, not waited on for ever.
#[test]
fn a_new_binary_that_never_says_its_version_is_refused_in_time() {
    let m = Machine::new("silent-new");
    let releases = m.root.join("releases");
    std::fs::remove_dir_all(&releases).unwrap();
    std::fs::create_dir_all(&releases).unwrap();
    release_running(&releases, "9.9.9", "exec sleep 600");
    let started = std::time::Instant::now();
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        "the new binary's --version does not say 9.9.9; nothing was replaced"
    );
    assert!(
        started.elapsed() < super::NEW_PATIENCE + std::time::Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn an_older_release_needs_allow_older_and_the_same_one_is_left() {
    let mut m = Machine::new("older");
    m.current = "10.0.0";
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(
        e,
        "v9.9.9 is older than this tiles, 10.0.0; pass --allow-older to install it"
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    // A release from before `tiles --version` dropped the schema.
    release(&m.root.join("releases"), "9.9.9", "9.9.9 (chart schema 1)");
    let lines = m
        .run(&Args {
            allow_older: true,
            ..Args::default()
        })
        .unwrap();
    assert!(
        lines[0].starts_with("updated tiles from 10.0.0 to 9.9.9"),
        "{lines:?}"
    );
    m.current = "9.9.9";
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        ["tiles is already 9.9.9, the latest release; nothing to do"]
    );
    m.assert_clean();
}

#[test]
fn a_tiles_already_at_the_latest_public_release_stops_before_gh_or_a_download() {
    // One read of the public release page says v9.9.9, this tiles' own
    // version: nothing else runs, though gh is signed in.
    let mut m = Machine::new("current");
    m.current = "9.9.9";
    let releases = Releases::serve(&m.root.join("releases"), "v9.9.9");
    m.host.clone_from(&releases.host);
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        ["tiles is already 9.9.9, the latest release; nothing to do"]
    );
    assert_eq!(gh_log(&m.root), "", "gh was asked");
    // One request: the tag is read from the redirect, and the release's
    // page, a whole HTML page on GitHub, is never downloaded.
    assert_eq!(releases.requests(), ["/tileshq/tiles/releases/latest"]);
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

#[test]
fn a_renamed_releases_repository_is_followed_to_its_latest_tag() {
    // GitHub sends a renamed repository's pages to the new name: its
    // releases/latest redirects to the new releases/latest, which
    // redirects to the tag. Each is asked once, and no page is downloaded.
    use tiles_net::loopback::{Answer, Server};
    let server = Server::start(|path| match path {
        "/acme/old/releases/latest" => Answer::redirect("/acme/new/releases/latest"),
        "/acme/new/releases/latest" => Answer::redirect("/acme/new/releases/tag/v9.9.8"),
        "/acme/loop/releases/latest" => Answer::redirect("/acme/loop/releases/latest"),
        "/acme/page/releases/latest" => Answer::new("200 OK", b"a page"),
        _ => Answer::new("404 Not Found", b"Not Found"),
    });
    let host = server.base.clone();
    let curl = Path::new(CURL);
    assert_eq!(
        super::latest_by_page(curl, &host, "acme/old"),
        Ok(Version::release(9, 9, 8))
    );
    assert_eq!(
        server.requests(),
        ["/acme/old/releases/latest", "/acme/new/releases/latest"]
    );
    assert_eq!(
        super::latest_by_page(curl, &host, "acme/loop"),
        Err(format!(
            "{host}/acme/loop/releases/latest did not redirect to a release tag in {} requests",
            super::MAX_HOPS
        ))
    );
    assert_eq!(
        super::latest_by_page(curl, &host, "acme/page"),
        Err("the latest release of acme/page has the tag \"latest\", not vX.Y.Z".into())
    );
    let e = super::latest_by_page(curl, &host, "acme/none").unwrap_err();
    assert_eq!(e, format!("{host}/acme/none/releases/latest is not there"));
}

#[test]
fn a_curlrc_that_follows_redirects_does_not_hide_the_latest_tag() {
    // `location` in ~/.curlrc is curl's -L: the read of releases/latest
    // must still stop at its redirect and read the tag from it, not land on
    // the tag's page.
    use tiles_net::loopback::{Answer, Server};
    let server = Server::start(|path| match path {
        "/acme/x/releases/latest" => Answer::redirect("/acme/x/releases/tag/v9.9.7"),
        "/acme/x/releases/tag/v9.9.7" => Answer::new("200 OK", b"a release page"),
        _ => Answer::new("404 Not Found", b"Not Found"),
    });
    let root = scratch("curlrc-location");
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".curlrc"), "location\n").unwrap();
    let curl = root.join("curl");
    script(
        &curl,
        &format!(
            "unset CURL_HOME XDG_CONFIG_HOME\nHOME='{}' exec {CURL} \"$@\"",
            home.display()
        ),
    );
    assert_eq!(
        super::latest_by_page(&curl, &server.base, "acme/x"),
        Ok(Version::release(9, 9, 7))
    );
    assert_eq!(server.requests(), ["/acme/x/releases/latest"]);
    let _ = std::fs::remove_dir_all(&root);
}

/// A curl that reads a `.curlrc` of `curlrc`, in a home of its own under
/// `root`, as the user's curl reads their `~/.curlrc`.
fn curl_with_curlrc(root: &Path, curlrc: &str) -> PathBuf {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".curlrc"), curlrc).unwrap();
    let curl = root.join("curl");
    script(
        &curl,
        &format!(
            "unset CURL_HOME XDG_CONFIG_HOME\nHOME='{}' exec {CURL} \"$@\"",
            home.display()
        ),
    );
    curl
}

#[test]
fn a_curlrc_that_includes_headers_does_not_write_them_into_a_download() {
    // `include` in ~/.curlrc is curl's -i: the response's headers would be
    // written into the file ahead of its body, and SHA256SUMS would then
    // not be the file its signature is for.
    use tiles_net::loopback::{Answer, Server};
    let server = Server::start(|path| match path {
        "/acme/x/releases/download/v9.9.7/SHA256SUMS" => Answer::new("200 OK", b"sums\n"),
        _ => Answer::new("404 Not Found", b"Not Found"),
    });
    let root = scratch("curlrc-include");
    let curl = curl_with_curlrc(&root, "include\n");
    let url = format!("{}/acme/x/releases/download/v9.9.7/SHA256SUMS", server.base);
    let to = root.join("SHA256SUMS");
    let got = super::curl(&curl, &server.base, &url, Some(&to)).map_err(|e| e.said(&url));
    assert_eq!(got, Ok(url));
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "sums\n");
    let _ = std::fs::remove_dir_all(&root);
}

/// Serves `sums\n` over TLS from `root` for any path, with a certificate
/// for github.com that `root/cert.pem` alone vouches for, logging each path
/// to `root/requests.log`; it stops by itself after 120 s.
const TLS_SERVE: &str = r#"
import http.server, os, socketserver, ssl, sys, threading, time
root = sys.argv[1]
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *args):
        pass
    def do_GET(self):
        with open(os.path.join(root, "requests.log"), "a") as log:
            log.write(self.path + "\n")
        self.send_response(200)
        self.send_header("Content-Length", "5")
        self.end_headers()
        self.wfile.write(b"sums\n")
class Server(http.server.ThreadingHTTPServer):
    def server_bind(self):
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = "localhost", self.server_address[1]
    def handle_error(self, request, address):
        pass
server = Server(("127.0.0.1", 0), Handler)
server.daemon_threads = True
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(os.path.join(root, "cert.pem"), os.path.join(root, "key.pem"))
server.socket = context.wrap_socket(server.socket, server_side=True)
with open(os.path.join(root, "port.tmp"), "w") as port:
    port.write(str(server.server_address[1]))
os.rename(os.path.join(root, "port.tmp"), os.path.join(root, "port"))
threading.Thread(target=server.serve_forever, daemon=True).start()
time.sleep(120)
"#;

#[test]
fn a_curlrc_that_turns_off_certificate_checks_does_not_take_effect() {
    // A local server stands in for github.com, as a user's ~/.curlrc could
    // point it there, with a certificate only that curlrc's `cacert` names.
    // The curlrc is still read, so the certificate it names is trusted, as
    // a company's own authority must be; its `insecure`, curl's -k, is not.
    let root = scratch("curlrc-insecure");
    std::fs::write(
        root.join("cert.cnf"),
        "[req]\ndistinguished_name = dn\nx509_extensions = ext\nprompt = no\n[dn]\nCN = github.com\n[ext]\nsubjectAltName = DNS:github.com\nbasicConstraints = critical,CA:TRUE\n",
    )
    .unwrap();
    let made = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        ])
        .arg("-config")
        .arg(root.join("cert.cnf"))
        .arg("-keyout")
        .arg(root.join("key.pem"))
        .arg("-out")
        .arg(root.join("cert.pem"))
        .stdin(Stdio::null())
        .output()
        .expect("openssl makes the test certificate");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    std::fs::write(root.join("serve.py"), TLS_SERVE).unwrap();
    let mut server = Command::new("python3")
        .arg("-I")
        .arg(root.join("serve.py"))
        .arg(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("python3 serves TLS locally");
    let port = root.join("port");
    for _ in 0..300 {
        if port.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let port = std::fs::read_to_string(&port).expect("the local TLS server started");
    let connect = format!("connect-to = \"github.com:443:127.0.0.1:{port}\"\n");
    let url = "https://github.com/acme/x/releases/download/v9.9.7/SHA256SUMS";
    let host = "https://github.com";

    let trusted = curl_with_curlrc(
        &root.join("trusted"),
        &format!(
            "{connect}cacert = \"{}\"\n",
            root.join("cert.pem").display()
        ),
    );
    let to = root.join("trusted.txt");
    let got = super::curl(&trusted, host, url, Some(&to)).map_err(|e| e.said(url));
    assert_eq!(got, Ok(url.to_string()), "the curlrc's cacert was not used");
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "sums\n");

    let insecure = curl_with_curlrc(&root.join("insecure"), &format!("{connect}insecure\n"));
    let to = root.join("insecure.txt");
    let got = super::curl(&insecure, host, url, Some(&to));
    let requests = std::fs::read_to_string(root.join("requests.log")).unwrap_or_default();
    let _ = server.kill();
    let _ = server.wait();
    assert!(
        matches!(got, Err(super::Curl::Failed(_))),
        "a curlrc's insecure took the certificate check off: {:?}",
        got.map_err(|e| e.said(url))
    );
    assert!(
        !to.exists(),
        "a file was written past an untrusted certificate"
    );
    assert_eq!(requests, "/acme/x/releases/download/v9.9.7/SHA256SUMS\n");
    let _ = std::fs::remove_dir_all(&root);
}

/// [`elsewhere`]'s line for the macOS package's `tiles`.
fn package_line() -> String {
    elsewhere(&Args::default(), Installed::Package).unwrap()
}

#[test]
fn the_packages_tiles_at_the_latest_release_has_nothing_to_do() {
    // The next package replaces the package's tiles, so tiles update names
    // it, unless this tiles already is the latest release.
    let at = |v: Option<Version>| super::by_package(package_line(), &move || v, "9.9.9");
    assert_eq!(
        at(Some(Version::release(9, 9, 9))),
        Ok(vec![
            "tiles is already 9.9.9, the latest release; nothing to do".to_string()
        ])
    );
    assert_eq!(at(Some(Version::release(9, 9, 10))), Err(package_line()));
    assert_eq!(at(None), Err(package_line()));
}

#[test]
fn a_release_named_by_tag_or_by_hand_reads_no_latest_release_first() {
    // ADR-186: with a tag or TILES_ARCHIVE named, the package and Homebrew
    // paths read the latest release no more than the update in place.
    let none = |_: &str| None;
    assert!(super::reads_latest(&Args::default(), &none));
    let tagged = Args {
        tag: Some(Version::release(9, 9, 9)),
        ..Args::default()
    };
    assert!(!super::reads_latest(&tagged, &none));
    for set in [
        &["TILES_ARCHIVE", "TILES_SUMS"][..],
        &["TILES_ARCHIVE"],
        &["TILES_SUMS"],
    ] {
        let env = |k: &str| set.contains(&k).then(|| "/tmp/x".to_string());
        assert!(!super::reads_latest(&Args::default(), &env), "{set:?}");
    }
}

#[test]
fn a_named_tag_is_downloaded_without_asking_for_the_latest() {
    let m = Machine::new("tag");
    m.run(&Args {
        tag: Some(Version::release(9, 9, 9)),
        ..Args::default()
    })
    .unwrap();
    let log = gh_log(&m.root);
    assert!(!log.contains("release view"), "{log}");
    assert!(log.contains("release download v9.9.9 "), "{log}");
}

#[test]
fn check_only_reports() {
    let m = Machine::new("check");
    let check = Args {
        check: true,
        ..Args::default()
    };
    assert_eq!(
        m.run(&check).unwrap(),
        ["Tiles v9.9.9 is available; run tiles update"]
    );
    assert!(!gh_log(&m.root).contains("release download"));
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    let mut m = m;
    m.current = "9.9.9";
    assert_eq!(
        m.run(&check).unwrap(),
        ["tiles 9.9.9 is the latest release of tileshq/tiles"]
    );
    // A gh that is signed out is named as such, with no claim that the
    // public release needs an account to read.
    m.gh = Some(fake_gh(&m.root, &m.root.join("releases"), "v9.9.9", 1));
    let e = m.run(&check).unwrap_err();
    assert_eq!(
        e,
        "cannot read the latest release of tileshq/tiles: GitHub answered 404; gh is not signed in"
    );
    m.gh = None;
    let e = m.run(&check).unwrap_err();
    assert_eq!(
        e,
        "cannot read the latest release of tileshq/tiles: GitHub answered 404; gh is not on PATH"
    );
    m.assert_clean();
}

/// What curl says of [`CLOSED`], whose words differ by version.
fn refused_by(e: &str, url: &str) -> bool {
    e.starts_with(&format!("cannot download {url}: curl exited 7 ("))
}

#[test]
fn without_gh_signed_in_the_public_release_is_downloaded_checked_and_installed() {
    // No gh at all, then one that is signed out: both download the public
    // release with curl, by the URLs scripts/install.sh uses.
    for gh in [false, true] {
        let mut m = Machine::new(if gh { "public-signed-out" } else { "public" });
        let releases = Releases::serve(&m.root.join("releases"), "v9.9.9");
        m.host.clone_from(&releases.host);
        m.gh = gh.then(|| fake_gh(&m.root, &m.root.join("releases"), "v9.9.9", 1));
        let lines = m.run(&Args::default()).unwrap();
        assert_eq!(
            lines[0],
            format!(
                "updated tiles from 0.1.4 to 9.9.9 at {}",
                m.dest().display()
            )
        );
        assert_eq!(m.installed_says(), "tiles 9.9.9\n");
        let name = format!("tiles-v9.9.9-{TARGET}.tar.gz");
        assert_eq!(
            releases.requests(),
            [
                "/tileshq/tiles/releases/latest".to_string(),
                format!("/tileshq/tiles/releases/download/v9.9.9/{name}"),
                format!("/assets/{name}"),
                "/tileshq/tiles/releases/download/v9.9.9/SHA256SUMS".into(),
                "/assets/SHA256SUMS".into(),
                "/tileshq/tiles/releases/download/v9.9.9/SHA256SUMS.sig".into(),
                "/assets/SHA256SUMS.sig".into(),
            ]
        );
        assert_eq!(gh_log(&m.root), if gh { "auth status\n" } else { "" });
        m.assert_clean();
    }
    // A named release is downloaded without asking for the latest.
    let mut m = Machine::new("public-tag");
    let releases = Releases::serve(&m.root.join("releases"), "v9.9.9");
    m.host.clone_from(&releases.host);
    m.gh = None;
    m.run(&Args {
        tag: Some(Version::release(9, 9, 9)),
        ..Args::default()
    })
    .unwrap();
    assert!(
        !releases.requests().iter().any(|r| r.ends_with("/latest")),
        "{:?}",
        releases.requests()
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
}

#[test]
fn a_public_release_that_is_tampered_or_not_signed_by_the_release_key_is_refused() {
    let refused = |name: &str, spoil: &dyn Fn(&Path), why: &str| {
        let mut m = Machine::new(name);
        spoil(&m.root.join("releases"));
        let releases = Releases::serve(&m.root.join("releases"), "v9.9.9");
        m.host.clone_from(&releases.host);
        m.gh = None;
        let e = m.run(&Args::default()).unwrap_err();
        assert_eq!(e, why, "{name}");
        assert_eq!(
            m.installed_says(),
            "tiles 0.1.4 (intent schema 1)\n",
            "{name}"
        );
        m.assert_clean();
    };
    let archive = format!("tiles-v9.9.9-{TARGET}.tar.gz");
    refused(
        "public-tampered",
        &|dir| {
            let mut bytes = std::fs::read(dir.join(&archive)).unwrap();
            bytes.extend_from_slice(b"tampered");
            std::fs::write(dir.join(&archive), bytes).unwrap();
        },
        &format!("{archive} does not match SHA256SUMS; nothing was replaced"),
    );
    refused(
        "public-other-key",
        &|dir| sign(&dir.join("SHA256SUMS"), "other", "tiles-release"),
        "SHA256SUMS is not signed by the Tiles release key; nothing was replaced",
    );
    refused(
        "public-rewritten-sums",
        &|dir| {
            // Another first digit of the sum, under the old signature.
            let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
            let other = if sums.starts_with('0') { "1" } else { "0" };
            std::fs::write(dir.join("SHA256SUMS"), format!("{other}{}", &sums[1..])).unwrap();
        },
        "SHA256SUMS is not signed by the Tiles release key; nothing was replaced",
    );
    refused(
        "public-unsigned",
        &|dir| std::fs::remove_file(dir.join("SHA256SUMS.sig")).unwrap(),
        "release v9.9.9 of tileshq/tiles has no SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; nothing was replaced",
    );
}

#[test]
fn a_server_error_is_named_with_its_status_never_as_a_missing_signature() {
    // GitHub's rate limit or an outage answers the signature with an HTTP
    // error that is not 404: the release is not called unsigned, and
    // nothing is written.
    for status in ["403 Forbidden", "503 Service Unavailable"] {
        let code = &status[..3];
        let mut m = Machine::new(&format!("public-{code}"));
        let releases =
            Releases::failing(&m.root.join("releases"), "v9.9.9", "SHA256SUMS.sig", status);
        m.host.clone_from(&releases.host);
        m.gh = None;
        let e = m.run(&Args::default()).unwrap_err();
        assert_eq!(
            e,
            format!(
                "cannot download {}/tileshq/tiles/releases/download/v9.9.9/SHA256SUMS.sig: the server answered HTTP {code}; try again later; nothing was replaced",
                releases.host
            )
        );
        assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
        m.assert_clean();
    }
}

#[test]
fn offline_without_gh_the_steps_for_a_download_by_hand_are_printed() {
    let mut m = Machine::new("steps");
    m.gh = None;
    let e = m.run(&Args::default()).unwrap_err();
    let url = format!("{CLOSED}/tileshq/tiles/releases/latest");
    assert!(refused_by(&e, &url), "{e}");
    let (first, rest) = e.split_once('\n').unwrap();
    assert!(
        first.ends_with(
            "), so tiles update cannot download the release itself. Download it by hand:"
        ),
        "{first}"
    );
    assert_eq!(
        rest,
        format!(
            "  1. open https://github.com/tileshq/tiles/releases/latest in a browser
  2. download tiles-<tag>-{TARGET}.tar.gz, SHA256SUMS and SHA256SUMS.sig
  3. run TILES_ARCHIVE=~/Downloads/tiles-<tag>-{TARGET}.tar.gz TILES_SUMS=~/Downloads/SHA256SUMS tiles update
     with <tag> the release's tag, such as v0.1.5
tiles update checks SHA256SUMS.sig against the Tiles release key and the archive against SHA256SUMS, then removes the quarantine flag the browser adds"
        )
    );
    // A named release that cannot be downloaded names its own page.
    let mut m = Machine::new("signed-out");
    m.gh = Some(fake_gh(&m.root, &m.root.join("releases"), "v9.9.9", 1));
    let e = m
        .run(&Args {
            tag: Some(Version::release(9, 9, 9)),
            ..Args::default()
        })
        .unwrap_err();
    let url =
        format!("{CLOSED}/tileshq/tiles/releases/download/v9.9.9/tiles-v9.9.9-{TARGET}.tar.gz");
    assert!(refused_by(&e, &url), "{e}");
    assert!(e.contains("releases/tag/v9.9.9 in a browser"), "{e}");
    assert!(e.contains(&format!(
        "TILES_ARCHIVE=~/Downloads/tiles-v9.9.9-{TARGET}.tar.gz "
    )));
    assert!(!gh_log(&m.root).contains("release "));
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
}

#[test]
fn the_public_release_is_fetched_over_https_only_from_the_releases_host() {
    assert_eq!(RELEASES_HOST, "https://github.com");
    assert_eq!(CURL, "/usr/bin/curl");
    let mut m = Machine::new("https-only");
    m.gh = None;
    m.host = RELEASES_HOST.into();
    let curl = m.root.join("curl");
    script(
        &curl,
        &format!(
            "echo \"$*\" >> \"{}\"\necho 'curl: (6) Could not resolve host: github.com' >&2\nexit 6",
            m.root.join("curl.log").display()
        ),
    );
    let env = |k: &str| m.vars.get(k).cloned();
    let e = update(
        &Args::default(),
        &Context {
            env: &env,
            gh: None,
            cargo: None,
            current: m.current,
            target: TARGET,
            dest: m.dest(),
            running: Some(m.dest()),
            work: m.root.join("work"),
            latest: &|_| Err(String::new()),
            release_key: &m.key,
            nightly_key: &m.nightly_key,
            track: m.track,
            newest: &|_| m.newest.clone(),
            ssh_keygen: &m.ssh_keygen,
            curl: &curl,
            host: &m.host,
        },
    )
    .unwrap_err();
    assert!(
        e.starts_with("cannot download https://github.com/tileshq/tiles/releases/latest: curl exited 6 (Could not resolve host: github.com), so tiles update"),
        "{e}"
    );
    assert_eq!(
        std::fs::read_to_string(m.root.join("curl.log")).unwrap(),
        "--no-insecure --no-include -fsS --no-location --connect-timeout 10 --speed-limit 1024 --speed-time 30 --max-filesize 268435456 --proto =https --proto-redir =https --tlsv1.2 -w %{http_code} %{redirect_url} -o /dev/null https://github.com/tileshq/tiles/releases/latest\n",
        "the latest release is read from its redirect alone, following none"
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

/// `update` and `--check` on `m`, whose `gh` cannot be started, say `why`
/// and no path of the machine's, and the steps by hand follow.
fn assert_cannot_run_gh(m: &Machine, why: &str) {
    // Without gh, the release comes from the public page, offline here.
    let e = m.run(&Args::default()).unwrap_err();
    assert!(
        refused_by(&e, &format!("{CLOSED}/tileshq/tiles/releases/latest")),
        "{e}"
    );
    assert!(
        e.contains(", so tiles update cannot download the release itself. Download it by hand:\n  1. open https://github.com/tileshq/tiles/releases/latest in a browser"),
        "{e}"
    );
    assert!(
        e.contains(&format!(
            "  3. run TILES_ARCHIVE=~/Downloads/tiles-<tag>-{TARGET}.tar.gz TILES_SUMS=~/Downloads/SHA256SUMS tiles update\n"
        )),
        "{e}"
    );
    let check = m
        .run(&Args {
            check: true,
            ..Args::default()
        })
        .unwrap_err();
    assert_eq!(
        check,
        format!(
            "cannot read the latest release of tileshq/tiles: GitHub answered 404; cannot run gh: {why}"
        )
    );
    for said in [e, check] {
        assert!(!said.contains("not signed in"), "{said}");
        assert!(!said.contains(&m.root.display().to_string()), "{said}");
    }
    assert_eq!(gh_log(&m.root), "", "gh never started");
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

#[test]
fn a_gh_that_cannot_be_started_is_named_with_its_error_not_called_signed_out() {
    let m = Machine::new("gh-no-permission");
    let gh = m.gh.clone().unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_cannot_run_gh(&m, "Permission denied (os error 13)");

    let m = Machine::new("gh-directory");
    let gh = m.gh.clone().unwrap();
    std::fs::remove_file(&gh).unwrap();
    std::fs::create_dir(&gh).unwrap();
    assert_cannot_run_gh(&m, "Permission denied (os error 13)");
}

/// Linux refuses to start a file that any process holds open for writing,
/// so only there is the start made to fail. A rename does not help: the
/// handle is on the file, not its name.
#[cfg(target_os = "linux")]
#[test]
fn a_gh_another_process_holds_open_for_writing_is_named_with_its_error() {
    use std::io::Read as _;
    use std::process::Stdio;
    let mut m = Machine::new("gh-busy");
    let gh = m.gh.clone().unwrap();
    // Opens `gh` itself, so no other fork holds it too, says so, and keeps
    // it until its input closes.
    let mut holder = Command::new("/bin/sh")
        .args(["-c", "exec 3>>\"$0\" && echo held && exec cat"])
        .arg(&gh)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut held = [0; 5];
    let mut says = holder.stdout.take().unwrap();
    says.read_exact(&mut held).unwrap();
    assert_eq!(&held, b"held\n");
    assert_cannot_run_gh(&m, "Text file busy (os error 26)");
    let renamed = m.root.join("gh-renamed");
    std::fs::rename(&gh, &renamed).unwrap();
    m.gh = Some(renamed);
    assert_cannot_run_gh(&m, "Text file busy (os error 26)");
    drop(holder.stdin.take());
    assert!(holder.wait().unwrap().success());
    m.run(&Args::default()).unwrap();
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
}

/// The handles this process holds on `path` that can write.
#[cfg(target_os = "linux")]
fn write_handles(path: &Path) -> Vec<String> {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|e| {
            let fd = e.ok()?.file_name().into_string().ok()?;
            let on = std::fs::read_link(format!("/proc/self/fd/{fd}")).ok()?;
            let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{fd}")).ok()?;
            let flags = info.lines().find_map(|l| l.strip_prefix("flags:"))?;
            let access = u32::from_str_radix(flags.trim(), 8).ok()? & 0o3;
            (on == path && access != 0).then_some(fd)
        })
        .collect()
}

/// A child that another thread forks gets a copy of every handle this
/// process holds and keeps it until it execs, so a script held here for
/// writing, for however short a time, can be unstartable after [`script`]
/// returns. A pipe in the script's place stops `script` halfway through its
/// write, where the handles are counted. Linux only: the handles are read
/// from `/proc`, and macOS has none.
#[cfg(target_os = "linux")]
#[test]
fn a_script_is_never_open_for_writing_in_the_process_that_starts_it() {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let dir = scratch("script").canonicalize().unwrap();
    let path = dir.join("gh");
    let made = Command::new("mkfifo").arg(&path).status().unwrap();
    assert!(made.success());
    let body = "#".repeat(1 << 20); // More than every pipe on the way holds.
    std::thread::scope(|s| {
        let writer = s.spawn(|| script(&path, &body));
        // Opens without waiting for a writer, so one that never opens the
        // pipe fails here instead of stopping the test.
        let first = std::fs::File::options()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(&path)
            .unwrap();
        let mut ready = [rustix::event::PollFd::new(
            &first,
            rustix::event::PollFlags::IN,
        )];
        let limit = rustix::event::Timespec {
            tv_sec: 30,
            tv_nsec: 0,
        };
        let begun = rustix::event::poll(&mut ready, Some(&limit)).unwrap();
        assert_eq!(begun, 1, "nothing was written to {}", path.display());
        let held = write_handles(&path);
        let mut got = Vec::new();
        std::fs::File::open(&path)
            .unwrap()
            .read_to_end(&mut got)
            .unwrap();
        writer.join().unwrap();
        assert_eq!(got, format!("#!/bin/sh\n{body}\n").into_bytes());
        assert!(
            held.is_empty(),
            "a fork would inherit the script's write handle {held:?}"
        );
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_download_by_hand_is_checked_unquarantined_and_installed() {
    let mut m = Machine::new("by-hand");
    m.gh = None;
    let downloads = m.root.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let (archive, sums) = release(&downloads, "9.9.9", "9.9.9");
    quarantine(&archive);
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(e, "set TILES_SUMS to the release's SHA256SUMS file too");
    m.vars
        .insert("TILES_SUMS".into(), sums.display().to_string());
    let e = m
        .run(&Args {
            tag: Some(Version::release(9, 9, 8)),
            ..Args::default()
        })
        .unwrap_err();
    assert_eq!(e, "TILES_ARCHIVE holds v9.9.9, not the v9.9.8 named");

    // SHA256SUMS.sig is read beside SHA256SUMS, and the download keeps its
    // flag until it checks out.
    let sig = sig_of(&sums);
    let kept = std::fs::read(&sig).unwrap();
    std::fs::remove_file(&sig).unwrap();
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(
        e,
        format!(
            "no signature {} for {}; download SHA256SUMS.sig from the same release beside it; nothing was replaced",
            sig.display(),
            sums.display()
        )
    );
    sign(&sums, "other", "tiles-release");
    quarantine(&sums);
    quarantine(&sig);
    let e = m.run(&Args::default()).unwrap_err();
    assert_eq!(
        e,
        "SHA256SUMS is not signed by the Tiles release key; nothing was replaced"
    );
    for file in [&archive, &sums, &sig] {
        assert_eq!(quarantined(file), cfg!(target_os = "macos"), "{file:?}");
    }
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();

    std::fs::write(&sig, kept).unwrap();
    quarantine(&sig);
    let lines = m.run(&Args::default()).unwrap();
    assert!(
        lines[0].starts_with("updated tiles from 0.1.4 to 9.9.9 at "),
        "{lines:?}"
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
    for file in [&archive, &sums, &sig] {
        assert!(!quarantined(file), "{file:?} keeps its flag");
    }
    m.assert_clean();

    m.vars.insert(
        "TILES_ARCHIVE".into(),
        downloads.join("tiles.tar.gz").display().to_string(),
    );
    assert!(
        m.run(&Args::default())
            .unwrap_err()
            .contains("not a tiles-vX.Y.Z-")
    );
}

#[test]
fn a_download_by_hand_at_this_version_does_not_claim_the_latest_release() {
    // The archive is this tiles' own 9.9.9; the release page, which names the
    // latest release, is never read, so the line says only that it already is.
    let mut m = Machine::new("by-hand-same");
    m.gh = None;
    m.current = "9.9.9";
    let downloads = m.root.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let (archive, sums) = release(&downloads, "9.9.9", "9.9.9");
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    m.vars
        .insert("TILES_SUMS".into(), sums.display().to_string());
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        ["tiles is already 9.9.9; nothing to do"]
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
}

#[test]
fn another_releases_location_is_read_from_the_override() {
    let mut m = Machine::new("override");
    m.vars
        .insert("TILES_RELEASES_REPO".into(), "acme/tiles".into());
    m.run(&Args::default()).unwrap();
    let log = gh_log(&m.root);
    assert!(
        log.contains("release download v9.9.9 --repo acme/tiles "),
        "{log}"
    );
    assert!(!log.contains("tileshq"), "{log}");
}

#[test]
fn a_tiles_off_path_or_run_from_elsewhere_is_named() {
    let mut m = Machine::new("path");
    m.vars.insert("PATH".into(), "/usr/bin".into());
    m.vars.insert("SHELL".into(), "/bin/zsh".into());
    let lines = m.run(&Args::default()).unwrap();
    let dir = m.root.join("bin").display().to_string();
    assert_eq!(
        lines[1],
        format!("add {dir} to PATH, for example: echo 'export PATH=\"{dir}:$PATH\"' >> ~/.zshrc")
    );
    let env = |k: &str| m.vars.get(k).cloned();
    let lines = update(
        &Args {
            allow_older: true,
            ..Args::default()
        },
        &Context {
            env: &env,
            gh: m.gh.clone(),
            cargo: None,
            current: "10.0.0",
            target: TARGET,
            dest: m.dest(),
            running: Some(PathBuf::from("/opt/homebrew/bin/tiles")),
            work: m.root.join("work"),
            latest: &|_| Err(String::new()),
            release_key: &m.key,
            nightly_key: &m.nightly_key,
            track: m.track,
            newest: &|_| m.newest.clone(),
            ssh_keygen: &m.ssh_keygen,
            curl: Path::new(CURL),
            host: &m.host,
        },
    )
    .unwrap();
    assert_eq!(
        lines.last().unwrap(),
        "this tiles runs from /opt/homebrew/bin/tiles, which still holds 10.0.0"
    );
}

/// The `shell.sh` a Tiles from before the PATH line wrote for `tiles`,
/// wired for pi and claude.
fn older_script(tiles: &Path) -> String {
    format!(
        r#"# Added by tiles setup: each harness below, typed at an interactive
# prompt, starts through `tiles run`, which draws chart cards in this terminal.
# `command claude` skips Tiles once; `tiles shell off` removes this file and
# the lines that read it.
function __tiles_start {{
  local tiles='{}'
  if [ -t 0 ] && [ -t 1 ] && [ -z "${{TILES_RUN-}}" ] && [ -f "$tiles" ] && [ -x "$tiles" ]; then
    "$tiles" run --from-shell "$@"
  else
    command "$@"
  fi
}}
function pi {{ __tiles_start pi "$@"; }}
function claude {{ __tiles_start claude "$@"; }}
"#,
        tiles.display()
    )
}

#[test]
fn an_update_refreshes_the_shell_script_for_the_harnesses_it_wired() {
    use crate::harness::Harness;
    let mut m = Machine::new("shell");
    let home = m.root.join("home");
    let sh = home.join(".config/tiles/shell.sh");
    std::fs::create_dir_all(sh.parent().unwrap()).unwrap();
    m.vars.insert("HOME".into(), home.display().to_string());
    m.vars.insert("SHELL".into(), "/bin/bash".into());
    m.vars.insert("PATH".into(), "/usr/bin".into());
    // The folder of tiles is off PATH and no Tiles file keeps it there, so
    // the script gets the line that does.
    let dest = m.dest();
    let wired = crate::shell::script(&dest, &[Harness::Pi, Harness::Claude], dest.parent());

    std::fs::write(&sh, older_script(&m.dest())).unwrap();
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(
        lines[1..],
        [format!(
            "updated {} so new terminals find tiles",
            sh.display()
        )]
    );
    assert_eq!(std::fs::read_to_string(&sh).unwrap(), wired);

    let other = Path::new("/opt/homebrew/bin/tiles");
    std::fs::write(
        &sh,
        crate::shell::script(other, &[Harness::Pi, Harness::Claude], None),
    )
    .unwrap();
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(
        lines[1..],
        [format!(
            "pointed {} at {}",
            sh.display(),
            m.dest().display()
        )]
    );
    assert_eq!(std::fs::read_to_string(&sh).unwrap(), wired);

    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(
        lines[1..],
        [] as [String; 0],
        "a script that puts the folder on PATH needs no hint"
    );
    std::fs::remove_file(&sh).unwrap();
    let lines = m.run(&Args::default()).unwrap();
    let dir = m.root.join("bin").display().to_string();
    assert_eq!(
        lines[1..],
        [format!(
            "add {dir} to PATH, for example: echo 'export PATH=\"{dir}:$PATH\"' >> ~/.bash_profile"
        )],
        "with no Tiles file to put the folder on PATH, the hint for the shell running update"
    );
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn the_path_hint_names_the_startup_file_of_the_login_shell() {
    let mut m = Machine::new("hint");
    let home = m.root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    m.vars.insert("HOME".into(), home.display().to_string());
    m.vars.insert("PATH".into(), "/usr/bin".into());
    let dir = m.root.join("bin").display().to_string();
    let echo = |rc: &str| {
        format!("add {dir} to PATH, for example: echo 'export PATH=\"{dir}:$PATH\"' >> {rc}")
    };
    for (shell, made, said) in [
        ("/bin/zsh", None, echo("~/.zshrc")),
        ("/bin/bash", None, echo("~/.bash_profile")),
        ("/bin/bash", Some(".profile"), echo("~/.profile")),
        ("/bin/bash", Some(".bash_login"), echo("~/.bash_login")),
        ("/bin/bash", Some(".bash_profile"), echo("~/.bash_profile")),
        (
            "/opt/homebrew/bin/fish",
            None,
            format!("add {dir} to PATH, for example: fish_add_path '{dir}'"),
        ),
        (
            "/bin/tcsh",
            None,
            format!("add {dir} to PATH in your shell's startup file"),
        ),
        (
            "",
            None,
            format!("add {dir} to PATH in your shell's startup file"),
        ),
    ] {
        if let Some(f) = made {
            std::fs::write(home.join(f), "").unwrap();
        }
        m.vars.insert("SHELL".into(), shell.into());
        let lines = m.run(&Args::default()).unwrap();
        assert_eq!(lines[1], said, "{shell} {made:?}");
    }
    // zsh reads the .zshrc in ZDOTDIR, the one tiles setup writes.
    m.vars.insert("SHELL".into(), "/bin/zsh".into());
    let away = m.root.join("my zsh");
    for (zdotdir, said) in [
        (home.join(".config/zsh"), echo("~/.config/zsh/.zshrc")),
        (
            away.clone(),
            echo(&format!("'{}'", away.join(".zshrc").display())),
        ),
        (home.clone(), echo("~/.zshrc")),
    ] {
        m.vars
            .insert("ZDOTDIR".into(), zdotdir.display().to_string());
        let lines = m.run(&Args::default()).unwrap();
        assert_eq!(lines[1], said, "{zdotdir:?}");
    }
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn the_path_hint_stays_for_a_login_shell_the_zsh_and_bash_files_miss() {
    // Tiles' own files put the folder on PATH for zsh and bash, which a new
    // tab of tcsh, or of a shell $SHELL does not name, never reads.
    let mut m = Machine::new("hint-unwired");
    let home = m.root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    m.vars.insert("HOME".into(), home.display().to_string());
    m.vars.insert("PATH".into(), "/usr/bin".into());
    let vars = m.vars.clone();
    let env = |k: &str| vars.get(k).cloned();
    let places = crate::shell::Places::new(&crate::install::Dirs::from_env(&env).unwrap(), &env);
    let dir = m.root.join("bin");
    std::fs::create_dir_all(places.path_sh.parent().unwrap()).unwrap();
    std::fs::write(&places.path_sh, crate::shell::path_file(&dir)).unwrap();
    std::fs::write(
        &places.zshrc,
        crate::shell::path_block(&places.path_sh, false),
    )
    .unwrap();
    let shown = dir.display().to_string();
    for (shell, hint) in [
        ("/bin/zsh", None),
        (
            "/bin/tcsh",
            Some(format!("add {shown} to PATH in your shell's startup file")),
        ),
        (
            "",
            Some(format!("add {shown} to PATH in your shell's startup file")),
        ),
    ] {
        m.vars.insert("SHELL".into(), shell.into());
        let lines = m.run(&Args::default()).unwrap();
        assert_eq!(lines.get(1), hint.as_ref(), "{shell}: {lines:?}");
    }
    let _ = std::fs::remove_dir_all(&m.root);
}

#[cfg(target_os = "macos")]
fn quarantine(path: &Path) {
    rustix::fs::lsetxattr(
        path,
        "com.apple.quarantine",
        b"0083;00000000;Safari;",
        rustix::fs::XattrFlags::empty(),
    )
    .unwrap();
    assert!(quarantined(path));
}

#[cfg(target_os = "macos")]
fn quarantined(path: &Path) -> bool {
    let mut buf = [0u8; 256];
    rustix::fs::lgetxattr(path, "com.apple.quarantine", &mut buf[..]).is_ok()
}

#[cfg(not(target_os = "macos"))]
fn quarantine(_: &Path) {}

#[cfg(not(target_os = "macos"))]
fn quarantined(_: &Path) -> bool {
    false
}

#[test]
fn the_quarantine_flag_is_removed_and_a_file_without_one_is_left() {
    let dir = scratch("quarantine");
    let file = dir.join("tiles");
    script(&file, "true");
    quarantine(&file);
    super::strip_quarantine(&file).unwrap();
    assert!(!quarantined(&file));
    super::strip_quarantine(&file).unwrap();
    assert!(file.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The launch notice on the stable track, which names no nightly.
fn stable_notice(current: &str, state: &State, installed: Installed) -> Option<String> {
    notice(
        current,
        state,
        installed,
        Track::Stable,
        "tileshq/tiles",
        "",
    )
}

fn state_env(dir: &Path, extra: &[(&str, &str)]) -> HashMap<String, String> {
    let mut vars: HashMap<String, String> = extra
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    vars.insert(
        "TILES_STATE_DIR".into(),
        dir.join("state").display().to_string(),
    );
    vars
}

#[test]
fn the_check_runs_at_most_once_a_day_and_never_when_off() {
    let dir = scratch("daily");
    let vars = state_env(&dir, &[]);
    let env = |k: &str| vars.get(k).cloned();
    let asked = std::cell::RefCell::new(Vec::new());
    let fetch = |repo: &str| {
        asked.borrow_mut().push(repo.to_string());
        Ok(Version::release(0, 1, 5))
    };
    let t = 1_792_436_886;
    let state = refresh(&env, "0.1.4", t, &fetch).unwrap();
    assert_eq!(
        state,
        State {
            checked: Some(t),
            latest: Some(Version::release(0, 1, 5))
        }
    );
    assert_eq!(*asked.borrow(), ["tileshq/tiles"]);
    assert_eq!(read_state(&dir.join("state/update-check.json")), state);
    refresh(&env, "0.1.4", t + 3_600, &fetch).unwrap();
    refresh(&env, "0.1.4", t + 86_399, &fetch).unwrap();
    assert_eq!(asked.borrow().len(), 1, "once a day");
    refresh(&env, "0.1.4", t + 86_400, &fetch).unwrap();
    assert_eq!(asked.borrow().len(), 2);
    refresh(&env, "0.1.4", t, &fetch).unwrap();
    assert_eq!(asked.borrow().len(), 3, "a clock set back checks again");
    assert_eq!(
        stable_notice("0.1.4", &state, Installed::InPlace).as_deref(),
        Some("Tiles v0.1.5 is available; run tiles update")
    );
    assert_eq!(
        stable_notice("0.1.4", &state, Installed::Package).as_deref(),
        Some(
            "Tiles v0.1.5 is available; download tiles-v0.1.5-macos.pkg from its release and open it"
        )
    );
    assert_eq!(
        stable_notice("0.1.4", &state, Installed::Homebrew).as_deref(),
        Some("Tiles v0.1.5 is available; run brew upgrade tileshq/tap/tiles"),
        "never the tiles update that would write a second copy"
    );
    for (current, installed) in [
        ("0.1.5", Installed::InPlace),
        ("0.1.5", Installed::Homebrew),
        ("0.2.0", Installed::Package),
    ] {
        assert_eq!(stable_notice(current, &state, installed), None);
    }

    for off in ["off", "OFF", " off ", "0", "false", "False", "no", "NO"] {
        let other = scratch("daily-off");
        let vars = state_env(&other, &[("TILES_UPDATE_CHECK", off)]);
        let env = |k: &str| vars.get(k).cloned();
        assert_eq!(refresh(&env, "0.1.4", t, &fetch), None, "{off:?}");
        assert!(!other.join("state").exists(), "off writes nothing");
        let line = doctor_line(&env, "0.1.4", None, t);
        assert!(
            line.starts_with(&format!(
                "update check: off (TILES_UPDATE_CHECK={}); ",
                off.trim()
            )),
            "{line}"
        );
    }
    for on in ["on", "1", "yes", "offline"] {
        let other = scratch("daily-on");
        let vars = state_env(&other, &[("TILES_UPDATE_CHECK", on)]);
        let env = |k: &str| vars.get(k).cloned();
        assert!(refresh(&env, "0.1.4", t, &fetch).is_some(), "{on:?}");
        let line = doctor_line(&env, "0.1.4", Some(&State::default()), t);
        assert!(
            line.starts_with(&format!(
                "update check: on (TILES_UPDATE_CHECK={on}; off, 0, false or no turns it off), "
            )),
            "{line}"
        );
        let _ = std::fs::remove_dir_all(&other);
    }
    let asked_before = asked.borrow().len();
    let bad = state_env(&dir, &[("TILES_RELEASES_REPO", "acme")]);
    let bad = |k: &str| bad.get(k).cloned();
    assert_eq!(
        refresh(&bad, "0.1.4", t + 3_600, &fetch),
        None,
        "a malformed releases location: no check, and no notice from an older one"
    );
    assert_eq!(asked.borrow().len(), asked_before);
    assert_eq!(
        refresh(&env, "0.0.0", t + 10 * 86_400, &fetch),
        None,
        "a development build never asks"
    );
    assert_eq!(
        refresh(&|_| None, "0.1.4", t, &fetch),
        None,
        "no home, no check"
    );
    assert_eq!(asked.borrow().len(), asked_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_check_counts_and_is_silent() {
    let dir = scratch("failed");
    let vars = state_env(&dir, &[]);
    let env = |k: &str| vars.get(k).cloned();
    let t = 1_792_436_886;
    let state = refresh(&env, "0.1.4", t, &|_| Err("GitHub answered 404".into())).unwrap();
    assert_eq!(
        state,
        State {
            checked: Some(t),
            latest: None
        }
    );
    assert_eq!(stable_notice("0.1.4", &state, Installed::InPlace), None);
    assert!(!due(&state, t + 60));
    let ok = refresh(&env, "0.1.4", t + 86_400, &|_| {
        Ok(Version::release(0, 2, 0))
    })
    .unwrap();
    let again = refresh(&env, "0.1.4", t + 2 * 86_400, &|_| Err(String::new())).unwrap();
    assert_eq!(
        again.latest, ok.latest,
        "a failure keeps the release seen before"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_state_lives_outside_the_cache() {
    let home = |k: &str| (k == "HOME").then(|| "/Users/u".to_string());
    assert_eq!(
        state_path(&home).unwrap(),
        PathBuf::from("/Users/u/.local/state/tiles/update-check.json")
    );
    let xdg = |k: &str| match k {
        "HOME" => Some("/Users/u".to_string()),
        "XDG_STATE_HOME" => Some("/s".to_string()),
        _ => None,
    };
    assert_eq!(
        state_path(&xdg).unwrap(),
        PathBuf::from("/s/tiles/update-check.json")
    );
    let cache = tiles_mcp::cache::default_dir(&home).unwrap();
    assert!(!state_path(&home).unwrap().starts_with(cache));
}

#[test]
fn the_metadata_tag_is_read_and_nothing_else_trusted() {
    assert_eq!(
        latest_from_metadata(br#"{"tag_name":"v0.1.5","name":"Tiles v0.1.5","body":"notes"}"#),
        Some(Version::release(0, 1, 5))
    );
    assert_eq!(latest_from_metadata(br#"{"message":"Not Found"}"#), None);
    assert_eq!(latest_from_metadata(b"<html>"), None);
}

#[test]
fn doctor_names_the_setting_and_the_last_run() {
    let none = |_: &str| None;
    let t = 1_792_436_886;
    let ran = State {
        checked: Some(t),
        latest: Some(Version::release(0, 1, 4)),
    };
    assert_eq!(
        doctor_line(&none, "0.1.4", Some(&ran), t + 3 * 3_600 + 59),
        "update check: on (TILES_UPDATE_CHECK unset; off, 0, false or no turns it off), last run 3 h ago, latest release of tileshq/tiles seen v0.1.4"
    );
    for (later, ago) in [
        (0, "0 min ago"),
        (59 * 60 + 59, "59 min ago"),
        (3_600, "1 h ago"),
        (86_399, "23 h ago"),
        (86_400, "1 d ago"),
        (9 * 86_400 + 5, "9 d ago"),
    ] {
        let line = doctor_line(&none, "0.1.4", Some(&ran), t + later);
        assert!(
            line.contains(&format!(", last run {ago}, ")),
            "{later}: {line}"
        );
    }
    assert_eq!(
        doctor_line(&none, "0.1.4", Some(&State::default()), t),
        "update check: on (TILES_UPDATE_CHECK unset; off, 0, false or no turns it off), not run yet; at most once a day it asks api.github.com for tileshq/tiles's latest release"
    );
    assert!(doctor_line(&none, "0.0.0", None, t).starts_with("update check: none for a build"));
    assert!(doctor_line(&none, "0.1.4", None, t).contains("no HOME or TILES_STATE_DIR"));
    let bad = |k: &str| (k == "TILES_RELEASES_REPO").then(|| "acme".to_string());
    for state in [None, Some(&ran), Some(&State::default())] {
        assert_eq!(
            doctor_line(&bad, "0.1.4", state, t),
            "update check: TILES_RELEASES_REPO=\"acme\" is not <owner>/<repo>, so it does not run"
        );
    }
}

#[test]
fn hostile_text_never_reaches_the_notice_or_the_doctor_line() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let dir = scratch("hostile");
    let file = dir.join("update-check.json");
    let safe = |s: &str| !s.chars().any(tiles_intent::text::is_unsafe_char);
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        let metadata = serde_json::json!({ "tag_name": e }).to_string();
        let latest = latest_from_metadata(metadata.as_bytes());
        assert!(latest.is_none() || Version::parse(e).is_some(), "{e:?}");
        std::fs::write(
            &file,
            serde_json::json!({ "checked": 1, "latest": e }).to_string(),
        )
        .unwrap();
        let state = read_state(&file);
        if let Some(n) = stable_notice("0.0.1", &state, Installed::InPlace) {
            assert!(safe(&n), "{n:?}");
        }
        for vars in [
            state_env(
                &dir,
                &[("TILES_RELEASES_REPO", e), ("TILES_UPDATE_CHECK", e)],
            ),
            state_env(&dir, &[("TILES_UPDATE_CHECK", e)]),
        ] {
            let env = |k: &str| vars.get(k).cloned();
            let line = doctor_line(&env, "0.1.4", Some(&state), 2);
            assert!(safe(&line), "{e:?}: {line:?}");
        }
        let refused = parse(&[e.to_string()]).err().unwrap_or_default();
        assert!(safe(&refused), "{e:?}: {refused:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tiles_the_package_installed_is_updated_by_the_next_package() {
    let update = Args::default();
    let check = Args {
        check: true,
        ..Args::default()
    };
    let dir = scratch("from-package");
    let package = dir.join("tiles");
    std::fs::write(&package, "x").unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(&package, &link).unwrap();
    assert_eq!(
        installed(false, Some(&link), &package, None),
        Installed::Package
    );
    assert_eq!(
        installed(true, Some(&link), &package, None),
        Installed::InPlace,
        "TILES_BIN_DIR names where tiles update writes"
    );
    let other = dir.join("other");
    std::fs::write(&other, "x").unwrap();
    assert_eq!(
        installed(false, Some(&other), &package, None),
        Installed::InPlace
    );
    assert_eq!(installed(false, None, &package, None), Installed::InPlace);
    let why = elsewhere(&update, Installed::Package).expect("refused");
    assert!(
        why.contains("the Tiles package in /usr/local/bin/tiles"),
        "{why}"
    );
    assert!(why.contains("download tiles-<tag>-macos.pkg"), "{why}");
    assert_eq!(elsewhere(&check, Installed::Package), None);
    assert_eq!(elsewhere(&update, Installed::InPlace), None);
    let (old, new) = (Version::parse("0.1.4"), Version::parse("0.1.5").unwrap());
    assert_eq!(
        super::check_line(
            old,
            new,
            "acme/tiles",
            Installed::Package,
            Track::Stable,
            ""
        ),
        "Tiles v0.1.5 is available; download tiles-v0.1.5-macos.pkg from its release and open it",
        "never the tiles update it refuses"
    );
    assert_eq!(
        super::check_line(
            old,
            new,
            "acme/tiles",
            Installed::InPlace,
            Track::Stable,
            ""
        ),
        "Tiles v0.1.5 is available; run tiles update"
    );
    assert_eq!(
        super::PACKAGE_BIN,
        "/usr/local/bin/tiles",
        "where scripts/package-macos.sh installs it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Homebrew's layout under `prefix` in `root`: the binary in
/// `Cellar/tiles/0.3.1/bin/tiles`, and `bin/tiles` and `opt/tiles` linked
/// to it, as `brew install tileshq/tap/tiles` leaves them. Returns
/// `bin/tiles`.
fn brewed(root: &Path, prefix: &str) -> PathBuf {
    let prefix = root.join(prefix);
    let keg = prefix.join("Cellar/tiles/0.3.1");
    std::fs::create_dir_all(keg.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join("opt")).unwrap();
    std::fs::write(keg.join("bin/tiles"), "x").unwrap();
    let bin = prefix.join("bin/tiles");
    std::os::unix::fs::symlink("../Cellar/tiles/0.3.1/bin/tiles", &bin).unwrap();
    std::os::unix::fs::symlink("../Cellar/tiles/0.3.1", prefix.join("opt/tiles")).unwrap();
    bin
}

#[test]
fn a_tiles_in_homebrews_cellar_is_homebrews_under_any_prefix() {
    let dir = scratch("from-homebrew");
    let package = dir.join("usr/local/bin/tiles");
    // Apple silicon's and Intel's default prefixes, a custom one and
    // Linuxbrew's, each found by its Cellar's shape. Intel's link is at the
    // package's path, and is still Homebrew's.
    for prefix in [
        "opt/homebrew",
        "usr/local",
        "custom/brew",
        "home/linuxbrew/.linuxbrew",
    ] {
        let bin = brewed(&dir, prefix);
        for running in [
            bin.clone(),
            dir.join(prefix).join("opt/tiles/bin/tiles"),
            dir.join(prefix).join("Cellar/tiles/0.3.1/bin/tiles"),
        ] {
            assert_eq!(
                installed(false, Some(&running), &package, None),
                Installed::Homebrew,
                "{}",
                running.display()
            );
            assert_eq!(
                installed(true, Some(&running), &package, None),
                Installed::InPlace,
                "TILES_BIN_DIR names where tiles update writes"
            );
        }
    }

    // Not Homebrew's: install.sh's, a tiles in a prefix's bin that is a
    // file of its own (as the package's is under /usr/local), another
    // formula's keg, and a tiles that does not exist.
    let local = dir.join("home/.local/bin");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("tiles"), "x").unwrap();
    let own = dir.join("plain/bin");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("tiles"), "x").unwrap();
    let other = dir.join("opt/homebrew/Cellar/other/1.0.0/bin");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("tiles"), "x").unwrap();
    // A Cellar's shape under a folder of another name is not a Cellar.
    let not_cellar = dir.join("opt/homebrew/notcellar/tiles/1.0/bin");
    std::fs::create_dir_all(&not_cellar).unwrap();
    std::fs::write(not_cellar.join("tiles"), "x").unwrap();
    // A tiles in Homebrew's own keg for tiles, but outside its bin, is not
    // the one Homebrew links and upgrades.
    let not_bin = dir.join("opt/homebrew/Cellar/tiles/0.3.1/libexec");
    std::fs::create_dir_all(&not_bin).unwrap();
    std::fs::write(not_bin.join("tiles"), "x").unwrap();
    // Nor is a file of another name in that keg's bin.
    let not_tiles = dir.join("opt/homebrew/Cellar/tiles/0.3.1/bin/other");
    std::fs::write(&not_tiles, "x").unwrap();
    for running in [
        local.join("tiles"),
        own.join("tiles"),
        other.join("tiles"),
        not_cellar.join("tiles"),
        not_bin.join("tiles"),
        not_tiles,
    ] {
        assert_eq!(
            installed(false, Some(&running), &package, None),
            Installed::InPlace,
            "{}",
            running.display()
        );
    }
    assert_eq!(
        installed(false, Some(&dir.join("gone/tiles")), &package, None),
        Installed::InPlace
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn homebrews_tiles_is_told_brew_upgrade_and_tiles_update_runs_it() {
    let update = Args::default();
    let check = Args {
        check: true,
        ..Args::default()
    };
    // tiles update runs brew itself (one::by_brew), so it refuses nothing.
    assert_eq!(elsewhere(&update, Installed::Homebrew), None);
    assert_eq!(elsewhere(&check, Installed::Homebrew), None);
    let (old, new) = (Version::parse("0.3.0"), Version::parse("0.3.1").unwrap());
    assert_eq!(
        super::check_line(
            old,
            new,
            "acme/tiles",
            Installed::Homebrew,
            Track::Stable,
            ""
        ),
        "Tiles v0.3.1 is available; run brew upgrade tileshq/tap/tiles"
    );
}

#[test]
fn check_and_doctor_keep_the_running_tiles_when_it_is_newer_than_the_one_updated_in_place() {
    // The latest tiles runs from ~/bin, first on PATH; an older
    // ~/.local/bin/tiles, where tiles update writes with TILES_BIN_DIR unset,
    // is later. tiles update has nothing to install, keeps the running one
    // and moves the older one aside, so check and doctor say so and never
    // name the running one's mv.
    use std::os::unix::fs::MetadataExt as _;
    let root = scratch("running-latest");
    for d in ["home/bin", "home/.local/bin"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let bin = root.join("home/bin/tiles");
    let local = root.join("home/.local/bin/tiles");
    script(&bin, "echo 'tiles 0.3.3 (intent schema 1)'");
    script(&local, "echo 'tiles 0.3.1 (intent schema 1)'");
    let path = std::env::join_paths([root.join("home/bin"), root.join("home/.local/bin")]).unwrap();
    let uid = std::fs::metadata(&bin).unwrap().uid();
    let ask =
        |p: &Path| crate::opencode::ask_with(p, &["--version"], std::time::Duration::from_secs(30));
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let copies = crate::copies::find(&path, &bin, "0.3.3", uid, &ask);
    let (left, behind) = left_in(&copies, &env, &path, uid);
    assert!(left.is_empty() && behind.is_none(), "{left:?}");
    let check = copies.check(&left, None).unwrap();
    assert!(
        check.ends_with("; run tiles update to leave one"),
        "{check}"
    );
    assert!(!check.contains("mv -n"), "{check}");
    let doctor = copies.doctor(&left, None);
    assert!(
        doctor[0].ends_with("; tiles update leaves one tiles on PATH"),
        "{doctor:?}"
    );
    // A newer tiles in ~/.local/bin is the one tiles update keeps there, so
    // the running one is named with its mv.
    script(&local, "echo 'tiles 0.3.4 (intent schema 1)'");
    let copies = crate::copies::find(&path, &bin, "0.3.3", uid, &ask);
    let (left, _) = left_in(&copies, &env, &path, uid);
    assert_eq!(
        left.iter().map(|o| o.path.clone()).collect::<Vec<_>>(),
        [bin]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn after_a_no_op_update_a_tiles_off_path_beside_another_dest_is_never_kept() {
    // The latest tiles runs by its full path from a folder off PATH, and
    // ~/.local/bin/tiles, where tiles update writes, is another file: the
    // update installs nothing, so nothing is settled and no shell script
    // is pointed at the one off PATH.
    let root = scratch("kept-after");
    for d in ["off", "home/.local/bin", "on"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let running = root.join("off/tiles");
    let dest = root.join("home/.local/bin/tiles");
    script(&running, "echo 'tiles 0.3.3 (intent schema 1)'");
    script(&dest, "echo 'tiles 0.3.1 (intent schema 1)'");
    let before = [super::file_id(&dest), super::file_id(&running)];
    let off = std::env::join_paths([root.join("home/.local/bin")]).unwrap();
    assert_eq!(kept_after(false, &dest, &running, before, &off), None);
    // On PATH, the running one is kept, unchanged.
    let on = std::env::join_paths([root.join("off"), root.join("home/.local/bin")]).unwrap();
    assert_eq!(
        kept_after(false, &dest, &running, before, &on),
        Some((running.as_path(), false))
    );
    // The same file as dest, off PATH, is kept, unchanged.
    let link = root.join("on/tiles");
    std::fs::hard_link(&dest, &link).unwrap();
    assert_eq!(
        kept_after(false, &dest, &link, before, &off),
        Some((link.as_path(), false))
    );
    // Replaced by the update, dest is kept, changed.
    let new = root.join("home/.local/bin/tiles.new");
    script(&new, "echo 'tiles 0.3.3 (intent schema 1)'");
    std::fs::rename(&new, &dest).unwrap();
    assert_eq!(
        kept_after(false, &dest, &running, before, &off),
        Some((dest.as_path(), true))
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn after_a_cargo_update_cargos_tiles_is_kept_changed_only_when_cargo_replaced_it() {
    // cargo's tiles ran tiles update, and ~/.local/bin/tiles, where an
    // update in place writes, is another file that stays as it was.
    let mut m = Machine::new("cargo-kept");
    let home = m.root.join("cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    script(&cargos, "echo 'tiles 0.0.0 (intent schema 1)'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.0.0";
    m.cargo = Some(fake_cargo(&m, &home, false));
    let dest = m.dest();
    let off = std::env::join_paths([m.root.join("elsewhere")]).unwrap();
    let before = [super::file_id(&dest), super::file_id(&cargos)];
    m.run(&Args::default()).unwrap();
    assert_eq!(
        kept_after(true, &dest, &cargos, before, &off),
        Some((cargos.as_path(), true)),
        "cargo built the release over its tiles, which was not set up"
    );
    // Nothing to install: cargo does not run, and nothing is set up.
    m.current = "9.9.9";
    let before = [super::file_id(&dest), super::file_id(&cargos)];
    m.run(&Args::default()).unwrap();
    assert_eq!(
        kept_after(true, &dest, &cargos, before, &off),
        Some((cargos.as_path(), false))
    );
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn a_tiles_cargo_installed_is_cargos_by_its_home_or_its_record() {
    let dir = scratch("from-cargo");
    let package = dir.join("usr/local/bin/tiles");
    // cargo install's default: <cargo home>/bin/tiles, and a link to it.
    let home = dir.join("home/.cargo");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::write(home.join("bin/tiles"), "x").unwrap();
    std::fs::create_dir_all(dir.join("links")).unwrap();
    std::os::unix::fs::symlink(home.join("bin/tiles"), dir.join("links/tiles")).unwrap();
    for running in [home.join("bin/tiles"), dir.join("links/tiles")] {
        assert_eq!(
            installed(false, Some(&running), &package, Some(&home)),
            Installed::Cargo,
            "{}",
            running.display()
        );
        assert_eq!(
            installed(true, Some(&running), &package, Some(&home)),
            Installed::InPlace,
            "TILES_BIN_DIR names where tiles update writes"
        );
    }
    // cargo install --root: a root whose .crates2.json lists tiles-cli with
    // its tiles binary, whatever cargo's home is.
    let root = dir.join("tools");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/tiles"), "x").unwrap();
    std::fs::write(
        root.join(".crates2.json"),
        r#"{"installs":{"tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.3.2#0123abcd)":{"bins":["tiles"]}}}"#,
    )
    .unwrap();
    assert_eq!(
        installed(false, Some(&root.join("bin/tiles")), &package, Some(&home)),
        Installed::Cargo
    );
    // Not cargo's: a record of another package, a tiles beside no record,
    // and one in a cargo home's bin under another name.
    let other = dir.join("other");
    std::fs::create_dir_all(other.join("bin")).unwrap();
    std::fs::write(other.join("bin/tiles"), "x").unwrap();
    std::fs::write(
        other.join(".crates2.json"),
        r#"{"installs":{"ripgrep 14.1.0 (registry+https://github.com/rust-lang/crates.io-index)":{"bins":["rg"]}}}"#,
    )
    .unwrap();
    let plain = dir.join("plain/bin");
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("tiles"), "x").unwrap();
    std::fs::write(home.join("bin/tiles-old"), "x").unwrap();
    for running in [
        other.join("bin/tiles"),
        plain.join("tiles"),
        home.join("bin/tiles-old"),
    ] {
        assert_eq!(
            installed(false, Some(&running), &package, Some(&home)),
            Installed::InPlace,
            "{}",
            running.display()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A root with `bin/tiles` and a `.crates2.json` that lists one install,
/// `id` with `bins`, as `cargo install --root` leaves it.
fn cargo_root_listing(dir: &Path, id: &str, bins: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin/tiles"), "x").unwrap();
    std::fs::write(
        dir.join(".crates2.json"),
        format!(r#"{{"installs":{{"{id}":{{"bins":{bins}}}}}}}"#),
    )
    .unwrap();
    dir.join("bin/tiles")
}

#[test]
fn a_record_of_another_package_with_a_tiles_binary_is_not_cargos_tiles() {
    // Another package that also installs a binary named tiles: its record
    // lists a tiles bin, but not the package Tiles is built from, so the
    // tiles beside it is not one tiles update may rebuild with cargo.
    let dir = scratch("cargo-other-pkg");
    let package = dir.join("usr/local/bin/tiles");
    let other = cargo_root_listing(
        &dir.join("other"),
        "other-pkg 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)",
        r#"["tiles"]"#,
    );
    let ours = cargo_root_listing(
        &dir.join("ours"),
        "tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.3.2#0123abcd)",
        r#"["tiles"]"#,
    );
    assert_eq!(
        installed(false, Some(&other), &package, None),
        Installed::InPlace
    );
    assert_eq!(
        installed(false, Some(&ours), &package, None),
        Installed::Cargo
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_record_of_tiles_cli_without_its_tiles_binary_is_not_cargos_tiles() {
    // A record of the package Tiles is built from that lists no tiles
    // binary (installed with --bin of another one): the tiles beside it
    // was not put there by that install.
    let dir = scratch("cargo-other-bin");
    let package = dir.join("usr/local/bin/tiles");
    let id = "tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.3.2#0123abcd)";
    let other = cargo_root_listing(&dir.join("other"), id, r#"["tiles-x"]"#);
    let ours = cargo_root_listing(&dir.join("ours"), id, r#"["tiles-x","tiles"]"#);
    assert_eq!(
        installed(false, Some(&other), &package, None),
        Installed::InPlace
    );
    assert_eq!(
        installed(false, Some(&ours), &package, None),
        Installed::Cargo
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fake `cargo` in `m.root/tools` that logs what it is given to
/// `cargo.log` and, as `cargo install` does, builds a `tiles` reporting
/// the `TILES_VERSION` it was built with into `<root>/bin`, the `--root`
/// named, else `home`, as cargo's home.
fn fake_cargo(m: &Machine, home: &Path, old_form: bool) -> PathBuf {
    let tail = if old_form { " (chart schema 1)" } else { "" };
    let cargo = m.root.join("tools/cargo");
    std::fs::create_dir_all(m.root.join("tools")).unwrap();
    script(
        &cargo,
        &format!(
            "echo \"TILES_VERSION=$TILES_VERSION $*\" >> '{log}'\nroot='{home}'\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = --root ]; then root=\"$2\"; fi\n  shift\ndone\nmkdir -p \"$root/bin\"\nprintf '#!/bin/sh\\necho \"tiles %s{tail}\"\\n' \"$TILES_VERSION\" > \"$root/bin/tiles.new\"\nchmod 755 \"$root/bin/tiles.new\"\nmv \"$root/bin/tiles.new\" \"$root/bin/tiles\"",
            log = m.root.join("cargo.log").display(),
            home = home.display(),
        ),
    );
    cargo
}

#[test]
fn tiles_update_from_cargos_tiles_runs_cargo_once_and_writes_no_second_copy() {
    // cargo's tiles, built by a cargo install without TILES_VERSION, so it
    // reports 0.0.0, and install.sh's copy where an update in place writes.
    let mut m = Machine::new("cargo");
    let home = m.root.join("cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    script(&cargos, "echo 'tiles 0.0.0 (intent schema 1)'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.0.0";
    let local = std::fs::read(m.dest()).unwrap();
    let log = m.root.join("cargo.log");
    let cargo = fake_cargo(&m, &home, false);
    let root = std::fs::canonicalize(&home).unwrap();
    let install = format!(
        "TILES_VERSION=9.9.9 cargo install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli",
        root.display()
    );
    let switch = format!(
        "nothing was changed. Run {install} to update it, or TILES_BIN_DIR=~/.local/bin tiles update v9.9.9, then cargo uninstall --root {} tiles-cli, to switch to the release build",
        root.display()
    );

    // No cargo on PATH: nothing changes, and the line names the command.
    let before = std::fs::read(&cargos).unwrap();
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!(
            "cargo installed this tiles, {}, but cargo is not on PATH; {switch}",
            cargos.display()
        )
    );
    // A cargo that fails: the old tiles stays byte for byte.
    let failing = m.root.join("tools/failing-cargo");
    script(&failing, "exit 101");
    m.cargo = Some(failing);
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!("cargo install failed (exit 101); {switch}")
    );
    assert_eq!(std::fs::read(&cargos).unwrap(), before);

    // --check and the daily notice send it to tiles update, which runs cargo.
    let check = Args {
        check: true,
        ..Args::default()
    };
    assert_eq!(
        m.run(&check).unwrap(),
        ["Tiles v9.9.9 is available; run tiles update"]
    );
    assert_eq!(
        super::available(
            Version::parse("0.4.0").unwrap(),
            Installed::Cargo,
            "tileshq/tiles",
            ""
        ),
        "Tiles v0.4.0 is available; run tiles update"
    );

    // cargo builds the release over cargo's copy, reporting its tag.
    m.cargo = Some(cargo);
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!("tiles at {} is version 9.9.9", cargos.display())]
    );
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!(
            "TILES_VERSION=9.9.9 install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli\n",
            root.display()
        )
    );
    assert_eq!(
        std::fs::read(m.dest()).unwrap(),
        local,
        "a second copy was written"
    );
    m.assert_clean();
    // The build now reports the release, so tiles update runs cargo no more.
    m.current = "9.9.9";
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        ["tiles is already 9.9.9, the latest release; nothing to do"]
    );
    assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
    let _ = std::fs::remove_dir_all(&m.root);
}

/// cargo's `tiles` 0.0.0 in `m.root/cargo/bin`, running, with cargo's
/// home set; returns it and cargo's root.
fn cargos_running(m: &mut Machine) -> (PathBuf, PathBuf) {
    let home = m.root.join("cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    script(&cargos, "echo 'tiles 0.0.0 (intent schema 1)'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.0.0";
    let root = std::fs::canonicalize(&home).unwrap();
    (cargos, root)
}

/// The arguments of the `tiles update` that `advice`'s switch to the
/// release build runs first, read as `tiles update` reads its own.
fn first_step(advice: &str) -> Args {
    let Some((_, rest)) = advice.split_once("TILES_BIN_DIR=~/.local/bin tiles update") else {
        panic!("no switch to the release build in {advice}");
    };
    let Some((words, _)) = rest.split_once(", then cargo uninstall ") else {
        panic!("no cargo uninstall after the switch in {advice}");
    };
    let words: Vec<String> = words.split_whitespace().map(String::from).collect();
    parse(&words).unwrap_or_else(|why| panic!("tiles update {words:?}: {why}"))
}

#[test]
fn a_switch_from_cargos_tiles_to_the_release_build_never_leaves_no_tiles() {
    // No cargo on PATH. The way to the release build must not start with
    // cargo uninstall and then need the tiles it took away.
    let mut m = Machine::new("cargo-switch");
    let (cargos, root) = cargos_running(&mut m);
    let before = std::fs::read(&cargos).unwrap();
    let uninstall = format!("cargo uninstall --root {} tiles-cli", root.display());
    let e = m.run(&Args::default()).unwrap_err();
    assert!(
        e.ends_with(&format!(
            " to update it, or TILES_BIN_DIR=~/.local/bin tiles update v9.9.9, then {uninstall}, to switch to the release build"
        )),
        "{e}"
    );
    assert!(
        !e.contains(&format!("{uninstall}, then tiles update")),
        "{e}"
    );

    // Its first step, run from cargo's tiles as it reads, installs the
    // release build where TILES_BIN_DIR names, with no cargo, and leaves
    // cargo's copy for the cargo uninstall after it.
    m.vars.insert(
        "TILES_BIN_DIR".into(),
        m.root.join("bin").display().to_string(),
    );
    let lines = m.run(&first_step(&e)).unwrap();
    assert_eq!(
        lines[0],
        format!(
            "updated tiles from 0.0.0 to 9.9.9 at {}",
            m.dest().display()
        )
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
    assert_eq!(std::fs::read(&cargos).unwrap(), before);
    assert!(!m.root.join("cargo.log").exists(), "cargo ran");
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn a_switch_from_cargos_tiles_on_a_downgrade_names_the_older_release() {
    // cargo's tiles is newer than the release asked for, the latest. A
    // bare tiles update would find nothing newer and install nothing, so
    // the switch names that release and --allow-older.
    let mut m = Machine::new("cargo-switch-older");
    let (cargos, root) = cargos_running(&mut m);
    script(&cargos, "echo 'tiles 10.0.0 (intent schema 1)'");
    m.current = "10.0.0";
    let before = std::fs::read(&cargos).unwrap();
    let older = Args {
        tag: Some(Version::release(9, 9, 9)),
        allow_older: true,
        ..Args::default()
    };
    let e = m.run(&older).unwrap_err();
    assert!(
        e.ends_with(&format!(
            " to update it, or TILES_BIN_DIR=~/.local/bin tiles update v9.9.9 --allow-older, then cargo uninstall --root {} tiles-cli, to switch to the release build",
            root.display()
        )),
        "{e}"
    );

    // Followed as it reads, it installs v9.9.9 before cargo's goes.
    m.vars.insert(
        "TILES_BIN_DIR".into(),
        m.root.join("bin").display().to_string(),
    );
    let lines = m.run(&first_step(&e)).unwrap();
    assert_eq!(
        lines[0],
        format!(
            "updated tiles from 10.0.0 to 9.9.9 at {}",
            m.dest().display()
        )
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
    assert_eq!(std::fs::read(&cargos).unwrap(), before);
    assert!(!m.root.join("cargo.log").exists(), "cargo ran");
    let _ = std::fs::remove_dir_all(&m.root);
}

/// cargo's `tiles` 0.0.0, put by `cargo install --root ~/.local` at
/// `~/.local/bin/tiles`, the very file the release build goes to: `HOME`
/// is `m.root/home`, whose `.local` links to `m.root`, so cargo's copy is
/// [`Machine::dest`]. Returns cargo's root.
fn cargos_in_local(m: &mut Machine) -> PathBuf {
    let home = m.root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::os::unix::fs::symlink(&m.root, home.join(".local")).unwrap();
    std::fs::write(
        m.root.join(".crates2.json"),
        r#"{"installs":{"tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.0.0#0123abcd)":{"bins":["tiles"]}}}"#,
    )
    .unwrap();
    script(&m.dest(), "echo 'tiles 0.0.0 (intent schema 1)'");
    let cargo_home = m.root.join("cargo-home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    m.vars
        .insert("CARGO_HOME".into(), cargo_home.display().to_string());
    m.vars.insert("HOME".into(), home.display().to_string());
    m.running = Some(home.join(".local/bin/tiles"));
    m.current = "0.0.0";
    std::fs::canonicalize(&m.root).unwrap()
}

/// Follows the steps `advice` names after `from` and before `, to switch
/// to the release build` on [`cargos_in_local`]'s machine, as each reads:
/// `cargo uninstall` deletes every bin cargo's record of the root lists,
/// whatever the file now holds, as cargo does; `install.sh` from a
/// release page installs that release, or the archive it is given, at
/// `~/.local/bin/tiles`, as `scripts/test_install.sh` shows it does.
fn follow_switch(m: &mut Machine, root: &Path, advice: &str, from: &str) {
    let Some((_, rest)) = advice.split_once(from) else {
        panic!("no {from:?} in {advice}");
    };
    let Some((steps, _)) = rest.split_once(", to switch to the release build") else {
        panic!("no switch to the release build in {advice}");
    };
    let local_bin = m.root.join("home/.local/bin");
    for step in steps.split(", then ") {
        let step = step.strip_prefix("run ").unwrap_or(step);
        if let Some(args) = step.strip_prefix("TILES_BIN_DIR=~/.local/bin tiles update") {
            let words: Vec<String> = args.split_whitespace().map(String::from).collect();
            let args = parse(&words).unwrap_or_else(|why| panic!("{step}: {why}"));
            assert!(m.dest().exists(), "{step}: no tiles is left to run");
            m.vars
                .insert("TILES_BIN_DIR".into(), local_bin.display().to_string());
            m.run(&args).unwrap_or_else(|e| panic!("{step}: {e}"));
        } else if step == "also set TILES_BIN_DIR=~/.local/bin to install the archive there" {
            assert!(m.dest().exists(), "{step}: no tiles is left to run");
            m.vars
                .insert("TILES_BIN_DIR".into(), local_bin.display().to_string());
            m.run(&Args::default())
                .unwrap_or_else(|e| panic!("{step}: {e}"));
        } else if step == format!("cargo uninstall --root {} tiles-cli", root.display()) {
            let _ = std::fs::remove_file(root.join("bin/tiles"));
        } else if let Some(rest) =
            step.strip_prefix("curl -fsSL https://github.com/tileshq/tiles/releases/download/v")
        {
            let Some((tag, how)) = rest.split_once("/install.sh | ") else {
                panic!("{step}: no install.sh");
            };
            let says = if how == format!("sh -s v{tag}") {
                tag.to_string()
            } else {
                let archive = m.vars["TILES_ARCHIVE"].clone();
                let sums = m.vars["TILES_SUMS"].clone();
                assert_eq!(
                    how,
                    format!("TILES_ARCHIVE={archive} TILES_SUMS={sums} sh"),
                    "{step}"
                );
                let name = Path::new(&archive).file_name().unwrap().to_str().unwrap();
                archive_version(name, m.target).unwrap().to_string()
            };
            script(&m.dest(), &format!("echo 'tiles {says}'"));
        } else {
            panic!("{step}: not a step this test knows, in {advice}");
        }
    }
}

#[test]
fn a_switch_from_cargos_tiles_in_a_root_of_local_never_leaves_no_tiles() {
    // cargo install --root ~/.local: cargo's tiles is ~/.local/bin/tiles.
    // The release build installed there first goes over cargo's file, and
    // the cargo uninstall after it then deletes it, leaving no tiles. The
    // switch named must leave the release build, followed as it reads.
    let mut m = Machine::new("cargo-local-root");
    let root = cargos_in_local(&mut m);
    let e = m.run(&Args::default()).unwrap_err();
    assert!(
        e.starts_with(&format!(
            "cargo installed this tiles, {}, but cargo is not on PATH; nothing was changed.",
            m.root.join("home/.local/bin/tiles").display()
        )),
        "{e}"
    );
    follow_switch(&mut m, &root, &e, " to update it, or ");
    assert!(m.dest().exists(), "no tiles is left after {e}");
    assert_eq!(m.installed_says(), "tiles 9.9.9\n", "{e}");
    let _ = std::fs::remove_dir_all(&m.root);

    // The same with a release downloaded by hand, which cargo's tiles
    // refuses.
    let mut m = Machine::new("cargo-local-root-by-hand");
    m.gh = None;
    let root = cargos_in_local(&mut m);
    let downloads = m.root.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let (archive, sums) = release(&downloads, "9.9.9", "9.9.9");
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    m.vars
        .insert("TILES_SUMS".into(), sums.display().to_string());
    let e = m.run(&Args::default()).unwrap_err();
    assert!(
        e.contains("so it does not install TILES_ARCHIVE; nothing was changed."),
        "{e}"
    );
    follow_switch(&mut m, &root, &e, " to rebuild it with cargo, or ");
    assert!(m.dest().exists(), "no tiles is left after {e}");
    assert_eq!(m.installed_says(), "tiles 9.9.9\n", "{e}");
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn tiles_update_from_cargos_tiles_refuses_a_release_archive_it_would_not_install() {
    // On a Mac with cargo on PATH and a signed release downloaded by hand:
    // cargo's tiles rebuilds with cargo, so the archive is refused, never
    // passed over in silence for a cargo build.
    let mut m = Machine::new("cargo-by-hand");
    m.gh = None;
    let (cargos, root) = cargos_running(&mut m);
    let before = std::fs::read(&cargos).unwrap();
    let local = std::fs::read(m.dest()).unwrap();
    m.cargo = Some(fake_cargo(&m, &m.root.join("cargo"), false));
    let downloads = m.root.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let (archive, sums) = release(&downloads, "9.9.9", "9.9.9");
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    m.vars
        .insert("TILES_SUMS".into(), sums.display().to_string());
    let refusal = format!(
        "cargo installed this tiles, {}, and tiles update rebuilds it with cargo, so it does not install TILES_ARCHIVE; nothing was changed. Unset TILES_ARCHIVE and TILES_SUMS to rebuild it with cargo, or also set TILES_BIN_DIR=~/.local/bin to install the archive there, then run cargo uninstall --root {} tiles-cli, to switch to the release build",
        cargos.display(),
        root.display()
    );
    let check = Args {
        check: true,
        ..Args::default()
    };
    for args in [Args::default(), check] {
        assert_eq!(m.run(&args).unwrap_err(), refusal);
    }
    assert!(!m.root.join("cargo.log").exists(), "cargo ran");
    assert_eq!(std::fs::read(&cargos).unwrap(), before);
    assert_eq!(std::fs::read(m.dest()).unwrap(), local);

    // An archive of this tiles' own release would install nothing, so it
    // is not refused, and no switch is offered that ends with no tiles.
    let same = downloads.join("same");
    std::fs::create_dir_all(&same).unwrap();
    let (archive_same, sums_same) = release(&same, "0.0.0", "0.0.0");
    m.vars
        .insert("TILES_ARCHIVE".into(), archive_same.display().to_string());
    m.vars
        .insert("TILES_SUMS".into(), sums_same.display().to_string());
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        ["tiles is already 0.0.0; nothing to do"]
    );
    assert_eq!(
        m.run(&Args {
            check: true,
            ..Args::default()
        })
        .unwrap(),
        ["tiles 0.0.0 is the latest release of tileshq/tiles"]
    );
    assert!(!m.root.join("cargo.log").exists(), "cargo ran");
    assert_eq!(std::fs::read(&cargos).unwrap(), before);
    assert_eq!(std::fs::read(m.dest()).unwrap(), local);
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    m.vars
        .insert("TILES_SUMS".into(), sums.display().to_string());

    // With TILES_BIN_DIR too, the archive is checked and installed there.
    m.vars.insert(
        "TILES_BIN_DIR".into(),
        m.root.join("bin").display().to_string(),
    );
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(
        lines[0],
        format!(
            "updated tiles from 0.0.0 to 9.9.9 at {}",
            m.dest().display()
        )
    );
    assert_eq!(m.installed_says(), "tiles 9.9.9\n");
    assert_eq!(std::fs::read(&cargos).unwrap(), before);
    assert!(!m.root.join("cargo.log").exists(), "cargo ran");
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn cargos_tiles_updates_with_cargo_where_tiles_ships_no_release() {
    // Linux has no release build: only cargo's tiles goes on, with none.
    let linux = || target_of("linux", "x86_64");
    let refusal =
        "no release build for linux x86_64; Tiles ships for macOS on Apple Silicon and Intel";
    assert_eq!(linux(), Err(refusal.to_string()));
    assert_eq!(target_for(Installed::Cargo, linux()), Ok(""));
    for other in [Installed::InPlace, Installed::Package, Installed::Homebrew] {
        assert_eq!(
            target_for(other, linux()),
            Err(refusal.to_string()),
            "{other:?}"
        );
    }
    for kind in [
        Installed::InPlace,
        Installed::Package,
        Installed::Homebrew,
        Installed::Cargo,
    ] {
        assert_eq!(target_for(kind, target_of("macos", "aarch64")), Ok(TARGET));
    }

    let mut m = Machine::new("cargo-no-release");
    m.target = target_for(Installed::Cargo, linux()).unwrap();
    let home = m.root.join("cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    script(&cargos, "echo 'tiles 0.3.3 (intent schema 1)'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.3.3";
    let local = std::fs::read(m.dest()).unwrap();
    let log = m.root.join("cargo.log");
    let cargo = fake_cargo(&m, &home, false);
    let root = std::fs::canonicalize(&home).unwrap();
    let install = format!(
        "TILES_VERSION=9.9.9 cargo install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli",
        root.display()
    );

    // With no release build to switch to, a failure names only cargo's
    // command, never cargo uninstall.
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!(
            "cargo installed this tiles, {}, but cargo is not on PATH; nothing was changed. Run {install} to update it",
            cargos.display()
        )
    );
    // No release page read and no gh: no archive to download by hand.
    let gh = m.gh.take();
    let unread = m.run(&Args::default()).unwrap_err();
    assert!(unread.ends_with("; nothing was changed"), "{unread}");
    assert!(!unread.contains("by hand"), "{unread}");
    m.gh = gh;

    // A release archive by hand, even one named for no target, is refused
    // before cargo runs: there is no release build for this machine.
    m.cargo = Some(cargo);
    let archive = m.root.join("tiles-v9.9.9-.tar.gz");
    std::fs::write(&archive, b"not a release").unwrap();
    std::fs::write(m.root.join("SHA256SUMS"), b"").unwrap();
    m.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    m.vars.insert(
        "TILES_SUMS".into(),
        m.root.join("SHA256SUMS").display().to_string(),
    );
    let no_archive = "Tiles ships no release archive for this machine, so TILES_ARCHIVE has nothing to install; unset TILES_ARCHIVE and TILES_SUMS, and tiles update builds the release with cargo";
    let check = Args {
        check: true,
        ..Args::default()
    };
    for args in [Args::default(), check] {
        assert_eq!(m.run(&args).unwrap_err(), no_archive);
    }
    assert!(!log.exists(), "cargo ran for a release archive");
    m.vars.remove("TILES_ARCHIVE");
    m.vars.remove("TILES_SUMS");
    std::fs::remove_file(&archive).unwrap();
    std::fs::remove_file(m.root.join("SHA256SUMS")).unwrap();

    // cargo builds the release over cargo's copy, as on a Mac.
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!("tiles at {} is version 9.9.9", cargos.display())]
    );
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!(
            "TILES_VERSION=9.9.9 install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli\n",
            root.display()
        )
    );
    assert_eq!(
        std::fs::read(m.dest()).unwrap(),
        local,
        "a second copy was written"
    );
    m.assert_clean();
    let _ = std::fs::remove_dir_all(&m.root);
}

/// The `tiles` cargo just built can take more than 5 s to answer
/// `--version` on its first launch; that is still a success.
#[test]
fn a_cargo_build_slow_to_say_its_version_is_a_success() {
    let mut m = Machine::new("cargo-slow");
    let home = m.root.join("cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    script(&cargos, "echo 'tiles 0.3.1'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.3.1";
    let cargo = m.root.join("tools/cargo");
    std::fs::create_dir_all(m.root.join("tools")).unwrap();
    script(
        &cargo,
        &format!(
            "printf '#!/bin/sh\\nsleep 6\\necho \"tiles %s\"\\n' \"$TILES_VERSION\" > '{new}'\nchmod 755 '{new}'\nmv '{new}' '{tiles}'",
            new = home.join("bin/tiles.new").display(),
            tiles = cargos.display(),
        ),
    );
    m.cargo = Some(cargo);
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!("tiles at {} is version 9.9.9", cargos.display())]
    );
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn a_cargo_home_whose_bin_links_elsewhere_is_the_root_cargo_is_given() {
    // ~/.cargo/bin is a link to another folder, so the running tiles' real
    // path is that folder's tiles; cargo still installs into its home.
    let mut m = Machine::new("cargo-linked-bin");
    let home = m.root.join("cargo");
    let stuff = m.root.join("data/stuff");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&stuff).unwrap();
    std::os::unix::fs::symlink(&stuff, home.join("bin")).unwrap();
    let cargos = home.join("bin/tiles");
    script(&stuff.join("tiles"), "echo 'tiles 0.3.1 (intent schema 1)'");
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(cargos.clone());
    m.current = "0.3.1";
    m.cargo = Some(fake_cargo(&m, &home, true));
    let root = std::fs::canonicalize(&home).unwrap();
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!("tiles at {} is version 9.9.9", cargos.display())]
    );
    assert_eq!(
        std::fs::read_to_string(m.root.join("cargo.log")).unwrap(),
        format!(
            "TILES_VERSION=9.9.9 install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli\n",
            root.display()
        )
    );
    assert!(
        !m.root.join("data/bin").exists(),
        "cargo wrote beside the link's target"
    );
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn tiles_update_builds_a_cargo_install_root_copy_in_its_own_root() {
    // cargo install --root ~/tools: tiles-cli recorded in the root's
    // .crates2.json, and cargo's home elsewhere, empty.
    let mut m = Machine::new("cargo-root");
    let tools = m.root.join("tools-root");
    let rooted = tools.join("bin/tiles");
    std::fs::create_dir_all(tools.join("bin")).unwrap();
    script(&rooted, "echo 'tiles 0.3.1 (intent schema 1)'");
    std::fs::write(
        tools.join(".crates2.json"),
        r#"{"installs":{"tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.3.1#0123abcd)":{"bins":["tiles"]}}}"#,
    )
    .unwrap();
    let home = m.root.join("cargo-home");
    std::fs::create_dir_all(&home).unwrap();
    m.vars
        .insert("CARGO_HOME".into(), home.display().to_string());
    m.running = Some(rooted.clone());
    m.current = "0.3.1";
    let local = std::fs::read(m.dest()).unwrap();
    let root = std::fs::canonicalize(&tools).unwrap();

    // A cargo that exits 0 but leaves the old build is no success.
    let idle = m.root.join("tools/idle-cargo");
    std::fs::create_dir_all(m.root.join("tools")).unwrap();
    script(&idle, "exit 0");
    m.cargo = Some(idle);
    let before = std::fs::read(&rooted).unwrap();
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!(
            "cargo install finished, but {} still says version 0.3.1, not 9.9.9. Run TILES_VERSION=9.9.9 cargo install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {r} tiles-cli to update it, or TILES_BIN_DIR=~/.local/bin tiles update v9.9.9, then cargo uninstall --root {r} tiles-cli, to switch to the release build",
            rooted.display(),
            r = root.display()
        )
    );
    assert_eq!(std::fs::read(&rooted).unwrap(), before);

    // cargo, given that root, rebuilds the copy there and nowhere else.
    m.cargo = Some(fake_cargo(&m, &home, true));
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!("tiles at {} is version 9.9.9", rooted.display())]
    );
    assert!(
        std::fs::read_to_string(m.root.join("cargo.log"))
            .unwrap()
            .contains(&format!(" --root {} tiles-cli", root.display()))
    );
    assert!(!home.join("bin").exists(), "cargo's home got a copy");
    assert_eq!(std::fs::read(m.dest()).unwrap(), local);
    let _ = std::fs::remove_dir_all(&m.root);
}

#[test]
fn a_folder_tiles_update_cannot_write_names_the_next_step_and_keeps_the_old_tiles() {
    use std::os::unix::fs::PermissionsExt as _;
    let m = Machine::new("unwritable");
    let bin = m.root.join("bin");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o555)).unwrap();
    let got = m.run(&Args::default());
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = got.unwrap_err();
    assert!(
        err.starts_with(&format!("cannot write beside {}: ", m.dest().display()))
            && err.ends_with(
                "; set TILES_BIN_DIR to a folder you can write, then run tiles update again"
            ),
        "{err}"
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();
    let _ = std::fs::remove_dir_all(&m.root);
}

const NIGHTLY: &str = "9.9.10-nightly.20260102.7";

/// [`Machine::new`] with a nightly build, [`NIGHTLY`], in `nightly/`,
/// signed with the nightly key, offered by a signed-in fake `gh` and named
/// by the release list.
fn nightly_machine(name: &str) -> Machine {
    let mut m = Machine::new(name);
    let dir = m.root.join("nightly");
    std::fs::create_dir_all(&dir).unwrap();
    nightly(&dir, NIGHTLY);
    m.gh = Some(fake_gh(&m.root, &dir, "v9.9.9", 0));
    m.newest = Ok(Version::parse_release(NIGHTLY).unwrap());
    m.vars.insert(
        "TILES_STATE_DIR".into(),
        m.root.join("state").display().to_string(),
    );
    m
}

#[test]
fn channel_is_stable_or_nightly_and_a_nightly_tag_parses() {
    let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert_eq!(
        args(&["--channel", "nightly"]).unwrap().channel,
        Some(Track::Nightly)
    );
    assert_eq!(
        args(&["--channel", "stable"]).unwrap().channel,
        Some(Track::Stable)
    );
    assert_eq!(args(&["--check"]).unwrap().channel, None);
    // Only `--channel <word>`, as the usage line spells it.
    for joined in ["--channel=stable", "--channel=nightly", "--channel="] {
        assert_eq!(
            args(&[joined]).unwrap_err(),
            format!("update has no option \"{joined}\""),
        );
    }
    for bad in [
        &["--channel"][..],
        &["--channel", "beta"],
        &["--channel", ""],
    ] {
        assert!(
            args(bad)
                .unwrap_err()
                .starts_with("--channel takes stable or nightly"),
            "{bad:?}"
        );
    }
    let tagged = args(&["--channel", "nightly", "v0.4.1-nightly.20260102.1234"]).unwrap();
    assert_eq!(
        tagged.tag,
        Version::parse_release("0.4.1-nightly.20260102.1234")
    );
    assert!(args(&["v0.4.1-rc.1"]).is_err());
}

#[test]
fn the_nightly_track_installs_the_newest_build_signed_with_the_nightly_key() {
    let m = nightly_machine("nightly-installs");
    let lines = m
        .run(&Args {
            channel: Some(Track::Nightly),
            ..Args::default()
        })
        .unwrap();
    assert_eq!(
        lines[0],
        format!(
            "updated tiles from 0.1.4 to {NIGHTLY} at {}",
            m.dest().display()
        )
    );
    assert_eq!(m.installed_says(), format!("tiles {NIGHTLY}\n"));
    let log = gh_log(&m.root);
    assert!(
        log.contains(&format!("release download v{NIGHTLY} ")),
        "{log}"
    );
    assert!(
        !log.contains("release view"),
        "the nightly track reads the list: {log}"
    );
    // --channel nightly is kept for the next update and the notice.
    let file = track_path(&|k| m.vars.get(k).cloned()).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "nightly\n");
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions())
            & 0o777,
        0o600
    );
    m.assert_clean();
    // Run again, it is already the newest on the track.
    let mut again = m;
    again.current = NIGHTLY;
    again.track = Track::Nightly;
    assert_eq!(
        again.run(&Args::default()).unwrap(),
        [format!(
            "tiles is already {NIGHTLY}, the newest on the nightly track; nothing to do"
        )]
    );
    // --check on the track names the newest build on it, not a release.
    let check = Args {
        check: true,
        ..Args::default()
    };
    assert_eq!(
        again.run(&check).unwrap(),
        [format!(
            "tiles {NIGHTLY} is the newest build on the nightly track of tileshq/tiles"
        )]
    );
    again.newest = Ok(Version::parse_release("9.9.10-nightly.20260101.1").unwrap());
    assert_eq!(
        again.run(&check).unwrap(),
        [format!(
            "tiles {NIGHTLY} is newer than the newest build on the nightly track of tileshq/tiles, v9.9.10-nightly.20260101.1"
        )]
    );
    // A newer nightly is named with tiles update only by a tiles that pins
    // a nightly key; one that pins none names the ways that check it, as
    // the notice does.
    again.newest = Ok(Version::parse_release("9.9.10-nightly.20260103.8").unwrap());
    assert_eq!(
        again.run(&check).unwrap(),
        ["Tiles v9.9.10-nightly.20260103.8 is available; run tiles update"]
    );
    again.nightly_key = String::new();
    assert_eq!(
        again.run(&check).unwrap(),
        [
            "Tiles v9.9.10-nightly.20260103.8 is available, a nightly build this tiles pins no key to check; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v9.9.10-nightly.20260103.8/install.sh | sh -s v9.9.10-nightly.20260103.8, or run tiles update --channel stable for the latest release"
        ]
    );
}

#[test]
fn a_nightly_signed_with_the_release_key_or_another_namespace_is_refused() {
    for (key, namespace) in [
        ("key", "tiles-nightly"),
        ("key", "tiles-release"),
        ("other", "tiles-release"),
    ] {
        let m = nightly_machine(&format!("nightly-wrong-{key}-{namespace}"));
        sign(&m.root.join("nightly/SHA256SUMS"), key, namespace);
        let e = m
            .run(&Args {
                channel: Some(Track::Nightly),
                ..Args::default()
            })
            .unwrap_err();
        assert_eq!(
            e, "SHA256SUMS is not signed by the Tiles nightly key; nothing was replaced",
            "{key} {namespace}"
        );
        assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
        assert!(track_path(&|k| m.vars.get(k).cloned()).is_some_and(|p| !p.exists()));
    }
    // With no nightly key pinned, a nightly is refused in one line before
    // any of its files is downloaded.
    let mut m = nightly_machine("nightly-no-key");
    m.nightly_key = String::new();
    assert_eq!(
        m.run(&Args {
            channel: Some(Track::Nightly),
            ..Args::default()
        })
        .unwrap_err(),
        format!(
            "v{NIGHTLY} is a nightly build, and this tiles pins no nightly key to check its signature with; nothing was replaced; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v{NIGHTLY}/install.sh | sh -s v{NIGHTLY}, or run tiles update --channel stable for the latest release"
        )
    );
    assert!(
        !gh_log(&m.root).contains("release download"),
        "{}",
        gh_log(&m.root)
    );
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
}

#[test]
fn the_stable_track_never_installs_or_names_a_nightly() {
    // A nightly tag or archive on the stable track is refused before
    // anything is downloaded.
    let m = nightly_machine("stable-refuses-nightly");
    let tag = Version::parse_release(NIGHTLY);
    let e = m
        .run(&Args {
            tag,
            ..Args::default()
        })
        .unwrap_err();
    assert_eq!(
        e,
        format!(
            "v{NIGHTLY} is a nightly build, which only the nightly track installs; run tiles update --channel nightly v{NIGHTLY} to switch to it"
        )
    );
    assert_eq!(gh_log(&m.root), "");
    let mut hand = nightly_machine("stable-refuses-nightly-archive");
    let archive = hand
        .root
        .join(format!("nightly/tiles-v{NIGHTLY}-{TARGET}.tar.gz"));
    hand.vars
        .insert("TILES_ARCHIVE".into(), archive.display().to_string());
    hand.vars.insert(
        "TILES_SUMS".into(),
        hand.root.join("nightly/SHA256SUMS").display().to_string(),
    );
    assert!(
        hand.run(&Args::default())
            .unwrap_err()
            .contains("is a nightly build")
    );
    // The stable track reads the latest release, never the list, even with
    // a newer nightly out.
    let mut stable = Machine::new("stable-ignores-list");
    stable.newest = Ok(Version::parse_release(NIGHTLY).unwrap());
    stable.run(&Args::default()).unwrap();
    assert_eq!(stable.installed_says(), "tiles 9.9.9\n");
    // A nightly signed under the nightly namespace never passes the stable
    // check: the release key's namespace is tiles-release.
    let mut swapped = Machine::new("stable-nightly-namespace");
    sign(
        &swapped.root.join("releases/SHA256SUMS"),
        "key",
        "tiles-nightly",
    );
    swapped.nightly_key = test_key();
    assert_eq!(
        swapped.run(&Args::default()).unwrap_err(),
        "SHA256SUMS is not signed by the Tiles release key; nothing was replaced"
    );
}

#[test]
fn channel_stable_leaves_the_nightly_track_for_the_latest_release_even_older() {
    let mut m = nightly_machine("back-to-stable");
    m.current = NIGHTLY;
    m.track = Track::Nightly;
    let vars = m.vars.clone();
    let env = |k: &str| vars.get(k).cloned();
    keep_track(&env, Track::Nightly).unwrap();
    // On the track, an older release is not installed over a nightly.
    m.gh = Some(fake_gh(&m.root, &m.root.join("releases"), "v9.9.9", 0));
    m.newest = Ok(Version::release(9, 9, 9));
    assert!(
        m.run(&Args::default())
            .unwrap_err()
            .contains("is older than this tiles")
    );
    // --channel stable installs the latest release, 9.9.9, below the nightly.
    let lines = m
        .run(&Args {
            channel: Some(Track::Stable),
            ..Args::default()
        })
        .unwrap();
    assert!(
        lines[0].starts_with(&format!("updated tiles from {NIGHTLY} to 9.9.9")),
        "{lines:?}"
    );
    assert!(!track_path(&env).unwrap().exists());
    // --channel stable with no file is no error.
    assert!(keep_track(&env, Track::Stable).is_ok());
}

#[test]
fn the_track_is_nightly_only_by_the_file_or_a_nightly_build_updated_in_place() {
    let root = scratch("track-file");
    let vars: HashMap<String, String> =
        HashMap::from([("TILES_STATE_DIR".into(), root.display().to_string())]);
    let env = |k: &str| vars.get(k).cloned();
    assert_eq!(track(&env, "0.4.0", Installed::InPlace), Track::Stable);
    assert_eq!(track(&env, NIGHTLY, Installed::InPlace), Track::Nightly);
    std::fs::write(root.join("update-track"), "nightly\n").unwrap();
    assert_eq!(track(&env, "0.4.0", Installed::InPlace), Track::Nightly);
    for other in [Installed::Homebrew, Installed::Cargo, Installed::Package] {
        assert_eq!(track(&env, "0.4.0", other), Track::Stable, "{other:?}");
        assert_eq!(track(&env, NIGHTLY, other), Track::Stable, "{other:?}");
    }
    for word in ["stable", "", "nightly please", "NIGHTLY"] {
        std::fs::write(root.join("update-track"), word).unwrap();
        assert_eq!(
            track(&env, "0.4.0", Installed::InPlace),
            Track::Stable,
            "{word:?}"
        );
    }
    std::fs::write(root.join("update-track"), "x".repeat(200)).unwrap();
    assert_eq!(track(&env, "0.4.0", Installed::InPlace), Track::Stable);
    assert_eq!(track(&|_| None, "0.4.0", Installed::InPlace), Track::Stable);
    // Only a tiles updated in place takes the track; the others say how to
    // switch, with the install.sh on a nightly's own release page, which
    // pins the nightly key even while the latest release's pins none.
    let nightly = Version::parse_release(NIGHTLY);
    assert_eq!(
        nightly_refused(Installed::InPlace, "tileshq/tiles", nightly),
        None
    );
    for (installed, first) in [
        (Installed::Homebrew, "brew uninstall tiles"),
        (Installed::Cargo, "cargo uninstall tiles-cli"),
        (Installed::Package, "sudo rm /usr/local/bin/tiles"),
    ] {
        for tag in [None, Some(Version::release(9, 9, 10))] {
            let why = nightly_refused(installed, "tileshq/tiles", tag).unwrap();
            assert!(why.contains(&format!("run {first}")), "{why}");
            assert!(why.ends_with("then curl -fsSL https://github.com/tileshq/tiles/releases/download/<tag>/install.sh | sh -s nightly, with <tag> a nightly's from https://github.com/tileshq/tiles/releases"), "{why}");
        }
        let why = nightly_refused(installed, "tileshq/tiles", nightly).unwrap();
        assert!(why.ends_with(&format!("then curl -fsSL https://github.com/tileshq/tiles/releases/download/v{NIGHTLY}/install.sh | sh -s v{NIGHTLY}")), "{why}");
    }
}

#[test]
fn the_notice_names_a_nightly_only_on_the_nightly_track() {
    let state = State {
        checked: Some(1),
        latest: Version::parse_release(NIGHTLY),
    };
    assert_eq!(stable_notice("9.9.9", &state, Installed::InPlace), None);
    assert_eq!(
        notice(
            "9.9.9",
            &state,
            Installed::InPlace,
            Track::Nightly,
            "tileshq/tiles",
            &test_key()
        )
        .as_deref(),
        Some(format!("Tiles v{NIGHTLY} is available; run tiles update").as_str())
    );
    // A tiles that pins no nightly key never sends a nightly to the tiles
    // update that would refuse it, but to the install.sh on the nightly's
    // own release page, as the nightly's release notes do.
    assert_eq!(
        notice("9.9.9", &state, Installed::InPlace, Track::Nightly, "tileshq/tiles", "").as_deref(),
        Some(format!("Tiles v{NIGHTLY} is available, a nightly build this tiles pins no key to check; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v{NIGHTLY}/install.sh | sh -s v{NIGHTLY}, or run tiles update --channel stable for the latest release").as_str())
    );
    // A nightly build gets the daily check, and a newer release is named
    // on either track, with a nightly key pinned or not.
    let newer = State {
        checked: Some(1),
        latest: Some(Version::release(9, 9, 10)),
    };
    for t in [Track::Stable, Track::Nightly] {
        for key in [String::new(), test_key()] {
            assert_eq!(
                notice(
                    NIGHTLY,
                    &newer,
                    Installed::InPlace,
                    t,
                    "tileshq/tiles",
                    &key
                )
                .as_deref(),
                Some("Tiles v9.9.10 is available; run tiles update"),
                "{t:?}"
            );
        }
    }
    let root = scratch("nightly-state");
    let vars: HashMap<String, String> =
        HashMap::from([("TILES_STATE_DIR".into(), root.display().to_string())]);
    let env = |k: &str| vars.get(k).cloned();
    let seen = refresh(&env, NIGHTLY, 10 * 86_400, &|_| {
        Ok(Version::parse_release("9.9.10-nightly.20260103.8").unwrap())
    })
    .unwrap();
    assert_eq!(
        seen.latest,
        Version::parse_release("9.9.10-nightly.20260103.8")
    );
    assert_eq!(read_state(&root.join("update-check.json")), seen);
    let line = doctor_line(&env, NIGHTLY, Some(&seen), 10 * 86_400 + 60);
    assert!(
        line.ends_with(", last run 1 min ago, the newest build on the nightly track of tileshq/tiles seen v9.9.10-nightly.20260103.8; on the nightly track (tiles update --channel stable leaves it)"),
        "{line}"
    );
    // Back on the stable track, the nightly the last check saw is not
    // named as a release.
    let line = doctor_line(&env, "9.9.9", Some(&seen), 10 * 86_400 + 60);
    assert!(
        line.ends_with(", last run 1 min ago, latest release of tileshq/tiles seen none yet"),
        "{line}"
    );
}

#[test]
fn the_shipped_nightly_key_takes_no_other_signature() {
    // install.sh pins no nightly key yet, so a nightly signed by any key is
    // refused before its download; once it pins one, these throwaway keys
    // still are, by the signature.
    let refused = if nightly_key().is_empty() {
        format!(
            "v{NIGHTLY} is a nightly build, and this tiles pins no nightly key to check its signature with; nothing was replaced; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v{NIGHTLY}/install.sh | sh -s v{NIGHTLY}, or run tiles update --channel stable for the latest release"
        )
    } else {
        "SHA256SUMS is not signed by the Tiles nightly key; nothing was replaced".to_string()
    };
    for (key, namespace) in [
        ("other", "tiles-nightly"),
        ("key", "tiles-nightly"),
        ("key", "tiles-release"),
    ] {
        let mut m = nightly_machine(&format!("shipped-nightly-{key}-{namespace}"));
        m.nightly_key = nightly_key().to_string();
        sign(&m.root.join("nightly/SHA256SUMS"), key, namespace);
        assert_eq!(
            m.run(&Args {
                channel: Some(Track::Nightly),
                ..Args::default()
            })
            .unwrap_err(),
            refused,
            "{key} {namespace}"
        );
        assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    }
    // A release-key signature under tiles-release is no nightly's, even
    // with that key pinned as the nightly key too.
    let mut m = nightly_machine("shipped-nightly-release-namespace");
    m.nightly_key = test_key();
    sign(&m.root.join("nightly/SHA256SUMS"), "key", "tiles-release");
    assert_eq!(
        m.run(&Args {
            channel: Some(Track::Nightly),
            ..Args::default()
        })
        .unwrap_err(),
        "SHA256SUMS is not signed by the Tiles nightly key; nothing was replaced"
    );
}
