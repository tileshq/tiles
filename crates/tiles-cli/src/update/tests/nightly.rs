//! The nightly track: `tiles update --channel`, the track file, the list of
//! newest releases, the nightly key and its namespace, and the notice and
//! doctor line per track. Against the fake releases directory, fake `gh`
//! and throwaway keys of [`super`], never the network.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use super::{Machine, TARGET, gh_log, public, release, scratch, sign, state_env};
use crate::update::{
    Args, Installed, RELEASES_HOST, State, Track, Version, doctor_line, keep_track,
    latest_from_list, nightly_key, notice, parse, read_state, reads_nightly, refresh, release_key,
    switch_line, track_of, track_path,
};

/// A nightly build of 9.9.9.
const NIGHTLY: &str = "9.9.9-nightly.20260102.7";

fn nightly() -> Version {
    Version::parse_release(NIGHTLY).unwrap()
}

fn args(a: &[&str]) -> Result<Args, String> {
    parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>())
}

/// A machine on the nightly track whose list of newest releases names
/// `newest`, the only build in its releases directory, signed as its kind
/// is: a nightly build by the nightly key under `tiles-nightly`, a release
/// by the release key under `tiles-release`.
fn on_nightly(name: &str, newest: &str) -> Machine {
    let mut m = Machine::new(name);
    let releases = m.root.join("releases");
    std::fs::remove_dir_all(&releases).unwrap();
    std::fs::create_dir_all(&releases).unwrap();
    release(&releases, newest, newest);
    let version = Version::parse_release(newest).unwrap();
    if version.is_nightly() {
        sign(&releases.join("SHA256SUMS"), "nightly", "tiles-nightly");
    }
    m.track = Track::Nightly;
    m.newest = Ok(version);
    m
}

fn updated(m: &Machine, from: &str, to: &str) -> String {
    format!(
        "updated tiles from {from} to {to} at {}",
        m.dest().display()
    )
}

#[test]
fn the_channel_and_a_nightly_tag_parse() {
    assert_eq!(
        args(&["--channel", "nightly"]).unwrap().channel,
        Some(Track::Nightly)
    );
    assert_eq!(
        args(&["--channel", "stable"]).unwrap().channel,
        Some(Track::Stable)
    );
    assert_eq!(args(&[]).unwrap().channel, None);
    assert_eq!(
        args(&["--channel"]).unwrap_err(),
        "--channel takes stable or nightly"
    );
    assert_eq!(
        args(&["--channel", "beta"]).unwrap_err(),
        "--channel takes stable or nightly, not \"beta\""
    );
    assert_eq!(
        args(&["--channel", "nightly", &format!("v{NIGHTLY}")]).unwrap(),
        Args {
            check: false,
            allow_older: false,
            tag: Some(nightly()),
            channel: Some(Track::Nightly),
        }
    );
    for bad in ["v0.4.0-rc.1", NIGHTLY, "v9.9.9-nightly.2026010.7"] {
        assert!(args(&[bad]).is_err(), "{bad:?}");
    }
    assert!(args(&["--check", "--channel", "nightly"]).unwrap().check);
}

#[test]
fn on_the_nightly_track_the_newest_nightly_installs_by_the_nightly_key() {
    let m = on_nightly("nightly-installs", NIGHTLY);
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(lines[0], updated(&m, "0.1.4", NIGHTLY));
    assert_eq!(m.installed_says(), format!("tiles {NIGHTLY}\n"));
    let asked = gh_log(&m.root);
    assert!(
        asked.contains(&format!("release download v{NIGHTLY} ")),
        "{asked}"
    );
    assert!(
        !asked.contains("release view"),
        "the list names the newest build, not gh: {asked}"
    );
    m.assert_clean();

    // At the newest build already, nothing is asked or downloaded.
    let mut m = on_nightly("nightly-already", NIGHTLY);
    m.current = NIGHTLY;
    assert_eq!(
        m.run(&Args::default()).unwrap(),
        [format!(
            "tiles is already {NIGHTLY}, the newest nightly build; nothing to do"
        )]
    );
    assert_eq!(gh_log(&m.root), "");
}

#[test]
fn on_the_nightly_track_a_newer_release_wins_and_needs_the_release_key() {
    let m = on_nightly("release-wins", "9.9.9");
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(lines[0], updated(&m, "0.1.4", "9.9.9"));
    m.assert_clean();

    // The same release signed by the nightly key is no release.
    for namespace in ["tiles-nightly", "tiles-release"] {
        let m = on_nightly("release-by-nightly-key", "9.9.9");
        sign(&m.root.join("releases/SHA256SUMS"), "nightly", namespace);
        assert_eq!(
            m.run(&Args::default()).unwrap_err(),
            "SHA256SUMS is not signed by the Tiles release key; nothing was replaced"
        );
        assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
        m.assert_clean();
    }
}

#[test]
fn a_nightly_build_counts_only_by_the_nightly_key_and_namespace() {
    for (name, key, namespace) in [
        ("nightly-by-release-key", "key", "tiles-nightly"),
        ("nightly-release-namespace", "nightly", "tiles-release"),
        ("nightly-release-signed", "key", "tiles-release"),
        ("nightly-other-key", "other", "tiles-nightly"),
    ] {
        let m = on_nightly(name, NIGHTLY);
        sign(&m.root.join("releases/SHA256SUMS"), key, namespace);
        assert_eq!(
            m.run(&Args::default()).unwrap_err(),
            "SHA256SUMS is not signed by the Tiles nightly key; nothing was replaced",
            "{name}"
        );
        assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
        m.assert_clean();
    }
    // The release key pinned as the nightly key still takes no release
    // signature: the namespace differs.
    let mut m = on_nightly("nightly-key-is-release-key", NIGHTLY);
    m.nightly_key = m.key.clone();
    sign(&m.root.join("releases/SHA256SUMS"), "key", "tiles-release");
    assert!(m.run(&Args::default()).is_err());
    m.assert_clean();
}

#[test]
fn with_no_nightly_key_pinned_no_nightly_build_is_downloaded() {
    let mut m = on_nightly("no-nightly-key", NIGHTLY);
    m.nightly_key = String::new();
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        format!(
            "v{NIGHTLY} is a nightly build, and this tiles pins no nightly key to check its signature with; nothing was replaced"
        )
    );
    assert!(!gh_log(&m.root).contains("release download"));
    m.assert_clean();
}

#[test]
fn the_stable_track_refuses_a_nightly_build_named_or_downloaded_by_hand() {
    let refused = format!(
        "v{NIGHTLY} is a nightly build, and tiles update follows releases; pass --channel nightly to install it and follow nightly builds"
    );
    let mut m = on_nightly("stable-refuses", NIGHTLY);
    m.track = Track::Stable;
    let tag = args(&[&format!("v{NIGHTLY}")]).unwrap();
    assert_eq!(m.run(&tag).unwrap_err(), refused);
    let releases = m.root.join("releases");
    m.vars.insert(
        "TILES_ARCHIVE".into(),
        releases
            .join(format!("tiles-v{NIGHTLY}-{TARGET}.tar.gz"))
            .display()
            .to_string(),
    );
    m.vars.insert(
        "TILES_SUMS".into(),
        releases.join("SHA256SUMS").display().to_string(),
    );
    assert_eq!(m.run(&Args::default()).unwrap_err(), refused);
    assert!(!gh_log(&m.root).contains("release download"));
    assert_eq!(m.installed_says(), "tiles 0.1.4 (intent schema 1)\n");
    m.assert_clean();

    // On the nightly track the same download by hand installs.
    m.track = Track::Nightly;
    let lines = m.run(&Args::default()).unwrap();
    assert_eq!(lines[0], updated(&m, "0.1.4", NIGHTLY));
}

#[test]
fn channel_stable_installs_the_latest_release_even_when_it_is_older() {
    let mut m = Machine::new("back-to-stable");
    m.current = "10.0.0-nightly.20260102.7";
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        "v9.9.9 is older than this tiles, 10.0.0-nightly.20260102.7; pass --allow-older to install it"
    );
    let lines = m.run(&args(&["--channel", "stable"]).unwrap()).unwrap();
    assert_eq!(lines[0], updated(&m, "10.0.0-nightly.20260102.7", "9.9.9"));
    m.assert_clean();
}

#[test]
fn check_on_the_nightly_track_reads_the_list() {
    let check = Args {
        check: true,
        ..Args::default()
    };
    let mut m = on_nightly("check-nightly", NIGHTLY);
    assert_eq!(
        m.run(&check).unwrap(),
        [format!("Tiles v{NIGHTLY} is available; run tiles update")]
    );
    m.current = NIGHTLY;
    assert_eq!(
        m.run(&check).unwrap(),
        [format!(
            "tiles {NIGHTLY} is the newest nightly build of tileshq/tiles"
        )]
    );
    m.current = "10.0.0";
    assert_eq!(
        m.run(&check).unwrap(),
        [format!(
            "tiles 10.0.0 is newer than the newest nightly build of tileshq/tiles, v{NIGHTLY}"
        )]
    );
    assert!(!gh_log(&m.root).contains("release view"));
    m.newest = Err("GitHub answered 403".into());
    assert_eq!(
        m.run(&check).unwrap_err(),
        "cannot read the newest builds of tileshq/tiles from api.github.com: GitHub answered 403; nothing was replaced"
    );
    assert_eq!(
        m.run(&Args::default()).unwrap_err(),
        "cannot read the newest builds of tileshq/tiles from api.github.com: GitHub answered 403; nothing was replaced"
    );
    m.assert_clean();
}

#[test]
fn the_list_names_the_newest_release_or_nightly_build_and_nothing_else() {
    let at = |date, run| Version::parse_release(&format!("0.4.1-nightly.{date}.{run}")).unwrap();
    let nightlies = r#"{"tag_name":"v0.4.1-nightly.20260102.9","draft":false,"prerelease":true},
        {"tag_name":"v0.4.0","prerelease":false},
        {"tag_name":"v0.4.1-nightly.20260102.10","body":"v9.9.9"},
        {"tag_name":"v0.5.0-rc.1"},
        {"tag_name":"v9.0.0","draft":true},
        {"tag_name":"0.4.2"},
        {"tag_name":"v0.4.1-nightly.20260101.99"},
        {"name":"no tag"}"#;
    assert_eq!(
        latest_from_list(format!("[{nightlies}]").as_bytes()),
        Some(at(20_260_102, 10))
    );
    assert_eq!(
        latest_from_list(format!(r#"[{nightlies},{{"tag_name":"v0.4.1"}}]"#).as_bytes()),
        Some(Version::parse("0.4.1").unwrap()),
        "a release newer than every nightly build wins"
    );
    for nothing in [
        &b"[]"[..],
        br#"{"message":"Not Found"}"#,
        br#"[{"tag_name":5}]"#,
        br#"[{"tag_name":"v0.5.0-rc.1"}]"#,
        b"<html>",
    ] {
        assert_eq!(
            latest_from_list(nothing),
            None,
            "{}",
            String::from_utf8_lossy(nothing)
        );
    }
}

#[test]
fn the_nightly_key_is_its_own_and_read_from_install_sh() {
    let script = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install.sh"),
    )
    .unwrap();
    let key = nightly_key();
    assert_ne!(key, release_key());
    if key.is_empty() {
        assert!(
            !script
                .lines()
                .any(|l| l.starts_with("nightly_signing_key='ssh")),
            "a pinned key that is not read"
        );
    } else {
        assert!(key.starts_with("ssh-ed25519 "), "{key}");
        assert!(
            script
                .lines()
                .any(|l| l == format!("nightly_signing_key='{key}'"))
        );
    }
    assert_ne!(public("nightly"), public("key"));
}

#[test]
fn the_track_file_beside_the_state_and_the_running_build_set_the_track() {
    let state = |k: &str| (k == "TILES_STATE_DIR").then(|| "/s".to_string());
    assert_eq!(
        track_path(&state).unwrap(),
        PathBuf::from("/s/update-track")
    );
    let home = |k: &str| (k == "HOME").then(|| "/Users/u".to_string());
    assert_eq!(
        track_path(&home).unwrap(),
        PathBuf::from("/Users/u/.local/state/tiles/update-track")
    );
    assert_eq!(track_path(&|_| None), None);

    let dir = scratch("track");
    let file = dir.join("update-track");
    assert_eq!(track_of(None, "0.1.4", Installed::InPlace), Track::Stable);
    assert_eq!(
        track_of(Some(&file), "0.1.4", Installed::InPlace),
        Track::Stable,
        "no file"
    );
    for (text, nightly) in [
        ("nightly\n", true),
        ("nightly", true),
        (" nightly \n", true),
        ("stable\n", false),
        ("nightlyx\n", false),
        ("NIGHTLY\n", false),
        ("", false),
    ] {
        std::fs::write(&file, text).unwrap();
        assert_eq!(reads_nightly(&file), nightly, "{text:?}");
        let want = if nightly {
            Track::Nightly
        } else {
            Track::Stable
        };
        assert_eq!(
            track_of(Some(&file), "0.1.4", Installed::InPlace),
            want,
            "{text:?}"
        );
    }
    std::fs::write(&file, "nightly\n".repeat(100)).unwrap();
    assert!(!reads_nightly(&file), "an oversized file is no track");
    assert_eq!(
        track_of(None, NIGHTLY, Installed::InPlace),
        Track::Nightly,
        "a nightly build follows nightly builds"
    );
    std::fs::write(&file, "nightly\n").unwrap();
    for installed in [Installed::Homebrew, Installed::Cargo, Installed::Package] {
        assert_eq!(
            track_of(Some(&file), NIGHTLY, installed),
            Track::Stable,
            "{installed:?} installs releases only"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn channel_writes_or_removes_the_track_once_the_update_is_done() {
    let dir = scratch("keep-track");
    let file = dir.join("state/update-track");
    let lines = || Ok(vec!["done".to_string()]);
    let to = |track| Args {
        channel: Some(track),
        ..Args::default()
    };
    assert_eq!(
        keep_track(Err("no".into()), &to(Track::Nightly), Some(&file)),
        Err("no".into())
    );
    assert!(!file.exists(), "a failed update keeps the track");
    let check = Args {
        check: true,
        ..to(Track::Nightly)
    };
    assert_eq!(keep_track(lines(), &check, Some(&file)), lines());
    assert!(!file.exists(), "--check changes nothing");
    assert_eq!(keep_track(lines(), &Args::default(), Some(&file)), lines());
    assert!(!file.exists());

    assert_eq!(
        keep_track(lines(), &to(Track::Nightly), Some(&file)).unwrap(),
        [
            "done",
            "tiles update follows nightly builds from now on; tiles update --channel stable goes back to releases"
        ]
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "nightly\n");
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(file.parent().unwrap()), 0o700);
    assert_eq!(
        keep_track(lines(), &to(Track::Nightly), Some(&file)),
        lines(),
        "already on it"
    );
    assert_eq!(
        keep_track(lines(), &to(Track::Stable), Some(&file)).unwrap(),
        ["done", "tiles update follows releases again"]
    );
    assert!(!file.exists());
    assert_eq!(
        keep_track(lines(), &to(Track::Stable), Some(&file)),
        lines()
    );

    // A planted link is replaced, never followed.
    let elsewhere = dir.join("elsewhere");
    std::fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    keep_track(lines(), &to(Track::Nightly), Some(&file)).unwrap();
    assert!(std::fs::symlink_metadata(&file).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "kept\n");

    assert_eq!(
        keep_track(lines(), &to(Track::Nightly), None).unwrap(),
        [
            "done",
            "there is no HOME or TILES_STATE_DIR to keep the track in, so tiles update follows nightly builds only while this tiles is one"
        ]
    );
    assert_eq!(keep_track(lines(), &to(Track::Stable), None), lines());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tiles_homebrew_cargo_or_the_package_keeps_names_how_to_switch() {
    let none = |_: &str| None;
    let install = format!(
        "curl -fsSL {RELEASES_HOST}/tileshq/tiles/releases/latest/download/install.sh | sh -s nightly"
    );
    assert_eq!(
        switch_line(
            Path::new("/opt/homebrew/bin/tiles"),
            Installed::Homebrew,
            &none
        ),
        format!(
            "Homebrew keeps this machine's tiles, /opt/homebrew/bin/tiles, and installs releases only, so tiles update cannot follow nightly builds with it. To follow them, run brew uninstall tileshq/tap/tiles, then {install}; to stay on releases, run tiles update --channel stable"
        )
    );
    assert!(
        switch_line(Path::new("/nowhere/tiles"), Installed::Cargo, &none)
            .contains("To follow them, run cargo uninstall tiles-cli, then ")
    );
    assert!(
        switch_line(Path::new("/usr/local/bin/tiles"), Installed::Package, &none)
            .starts_with("the Tiles package keeps this machine's tiles, /usr/local/bin/tiles, and installs releases only")
    );
    let other = |k: &str| (k == "TILES_RELEASES_REPO").then(|| "acme/tiles".to_string());
    assert!(
        switch_line(
            Path::new("/opt/homebrew/bin/tiles"),
            Installed::Homebrew,
            &other
        )
        .contains(&format!(
            "{RELEASES_HOST}/acme/tiles/releases/latest/download/install.sh"
        ))
    );
}

#[test]
fn the_notice_and_the_check_follow_the_track() {
    let t = 1_792_436_886;
    let seen_nightly = State {
        checked: Some(t),
        latest: Some(nightly()),
    };
    assert_eq!(
        notice("0.1.4", &seen_nightly, Installed::InPlace, Track::Stable),
        None,
        "a nightly build left in the state is no release"
    );
    assert_eq!(
        notice("0.1.4", &seen_nightly, Installed::InPlace, Track::Nightly).as_deref(),
        Some(format!("Tiles v{NIGHTLY} is available; run tiles update").as_str())
    );
    assert_eq!(
        notice(NIGHTLY, &seen_nightly, Installed::InPlace, Track::Nightly),
        None
    );
    let seen_release = State {
        checked: Some(t),
        latest: Some(Version::parse("9.9.9").unwrap()),
    };
    assert_eq!(
        notice(NIGHTLY, &seen_release, Installed::InPlace, Track::Nightly).as_deref(),
        Some("Tiles v9.9.9 is available; run tiles update"),
        "the release after a nightly build"
    );

    // A nightly build runs the daily check and keeps the nightly it saw.
    let dir = scratch("nightly-check");
    let vars = state_env(&dir, &[]);
    let env = |k: &str| vars.get(k).cloned();
    let newer = Version::parse_release("9.9.9-nightly.20260103.8").unwrap();
    let state = refresh(&env, NIGHTLY, t, &|_| Ok(newer)).unwrap();
    assert_eq!(state.latest, Some(newer));
    assert_eq!(read_state(&dir.join("state/update-check.json")), state);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_names_the_track() {
    let none = |_: &str| None;
    let t = 1_792_436_886;
    let on = "update check: on (TILES_UPDATE_CHECK unset; off, 0, false or no turns it off)";
    let back = "track: nightly (tiles update --channel stable goes back to releases)";
    let ran = State {
        checked: Some(t),
        latest: Some(nightly()),
    };
    assert_eq!(
        doctor_line(&none, "0.1.4", Some(&ran), t + 60, Track::Nightly),
        format!("{on}, last run 1 min ago, newest build of tileshq/tiles seen v{NIGHTLY}; {back}")
    );
    assert_eq!(
        doctor_line(&none, "0.1.4", Some(&ran), t + 60, Track::Stable),
        format!(
            "{on}, last run 1 min ago, latest release of tileshq/tiles seen none yet; track: stable"
        )
    );
    assert_eq!(
        doctor_line(&none, NIGHTLY, Some(&State::default()), t, Track::Nightly),
        format!(
            "{on}, not run yet; at most once a day it asks api.github.com for tileshq/tiles's newest builds; {back}"
        )
    );
    let off = |k: &str| (k == "TILES_UPDATE_CHECK").then(|| "off".to_string());
    assert_eq!(
        doctor_line(&off, NIGHTLY, None, t, Track::Nightly),
        format!(
            "update check: off (TILES_UPDATE_CHECK=off); tiles update still installs a release from tileshq/tiles; {back}"
        )
    );
}
