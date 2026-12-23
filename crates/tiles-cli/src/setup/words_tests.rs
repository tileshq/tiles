//! The words Tiles says of an Omni login it cannot use, compared with a
//! golden text: each error as `tiles doctor` and an Omni call say it, what a
//! session's server tells the model, and what `tiles setup`, `tiles install`
//! and `tiles run` say of a login that is there and cannot be used, each only
//! for an error it can meet. Reviews
//! kept finding these sentences half true or naming a command a user cannot
//! type as printed; with every one in one file, a change to any of them is a
//! diff a reviewer reads, and `scripts/check-words.py` lints each line.
//!
//! `TILES_BLESS=1 cargo test -p tiles-cli words` rewrites the file, for a
//! change of words you meant.

use std::fmt::Write as _;
use std::path::Path;

use tiles_omni::{
    BaseUrl, ConfigError, ENV_API_KEY, ENV_CLI_TOKEN, ENV_CLI_URL, ENV_MODEL_ID, ENV_URL, Endpoint,
    KEYCHAIN_MODEL_ID, KeyProblem, Login, OmniError, Source,
};

use super::data_row;
use crate::harness::Harness;
use crate::{login, serve};

/// The golden text, from the crate's directory.
const GOLDEN: &str = "tests/words/omni-login.txt";

/// The host the cases name.
const HOST: &str = "acme.omniapp.co";

/// The problem `BaseUrl::parse` gives a URL that is not https.
fn bad_url() -> &'static str {
    match BaseUrl::parse(&format!("http://{HOST}")) {
        Err(ConfigError::BadUrl(problem)) => problem,
        other => panic!("an http URL parsed as {other:?}"),
    }
}

/// Every kind of error, one of each and a model id that cannot be used from
/// both places it is read, with the source it comes from when a login can be
/// read with it unreadable (`None` for an error only a write or a missing
/// setting gives).
fn cases() -> Vec<(Option<Source>, ConfigError)> {
    let all = vec![
        (None, ConfigError::Missing("URL")),
        (None, ConfigError::Missing("API key")),
        (
            Some(Source::Environment),
            ConfigError::MixedSources(ENV_URL),
        ),
        (
            Some(Source::Environment),
            ConfigError::MixedSources(ENV_API_KEY),
        ),
        (
            Some(Source::OmniCli),
            ConfigError::MixedSources(ENV_CLI_URL),
        ),
        (
            Some(Source::OmniCli),
            ConfigError::MixedSources(ENV_CLI_TOKEN),
        ),
        (Some(Source::Keychain), ConfigError::NoKeyFor(HOST.into())),
        (Some(Source::Keychain), ConfigError::NoUrlForKey),
        (
            None,
            ConfigError::KeychainWrite {
                account: "url".into(),
                code: Some(-25308),
            },
        ),
        (
            None,
            ConfigError::KeychainWrite {
                account: "url".into(),
                code: None,
            },
        ),
        (Some(Source::Environment), ConfigError::BadUrl(bad_url())),
        (Some(Source::Keychain), ConfigError::BadUrl(bad_url())),
        (
            Some(Source::Environment),
            ConfigError::BadKey(KeyProblem::NotVisibleAscii),
        ),
        (
            Some(Source::Environment),
            ConfigError::BadModelId(ENV_MODEL_ID),
        ),
        (
            Some(Source::Keychain),
            ConfigError::BadModelId(KEYCHAIN_MODEL_ID),
        ),
        (
            Some(Source::Keychain),
            ConfigError::Keychain {
                account: "url".into(),
                code: Some(-25308),
            },
        ),
        (
            Some(Source::Keychain),
            ConfigError::Keychain {
                account: "api-key@acme.omniapp.co".into(),
                code: None,
            },
        ),
    ];
    for (_, e) in &all {
        // A new kind of error does not compile here until it has a case above.
        match e {
            ConfigError::Missing(_)
            | ConfigError::MixedSources(_)
            | ConfigError::NoKeyFor(_)
            | ConfigError::NoUrlForKey
            | ConfigError::KeychainWrite { .. }
            | ConfigError::BadUrl(_)
            | ConfigError::BadKey(_)
            | ConfigError::BadModelId(_)
            | ConfigError::Keychain { .. } => {}
        }
    }
    all
}

/// The variables a case's environment sets: both URLs, so a half-set pair
/// is the key missing beside a URL that parses.
fn env(name: &str) -> Option<String> {
    [ENV_URL, ENV_CLI_URL]
        .contains(&name)
        .then(|| format!("https://{HOST}"))
}

/// Whether `tiles setup` and `tiles install` can meet `e`: they find the login
/// without reading its key or model id ([`tiles_omni::OmniConfig::find`]).
fn found_without_reading(e: &ConfigError) -> bool {
    match e {
        ConfigError::BadKey(_) | ConfigError::BadModelId(_) => false,
        ConfigError::Missing(_)
        | ConfigError::MixedSources(_)
        | ConfigError::NoKeyFor(_)
        | ConfigError::NoUrlForKey
        | ConfigError::KeychainWrite { .. }
        | ConfigError::BadUrl(_)
        | ConfigError::Keychain { .. } => true,
    }
}

/// Everything the cases say, as the golden text holds it.
fn said() -> String {
    let mut out = String::from(
        "# What Tiles says of an Omni login it cannot use. Written by\n\
         # crates/tiles-cli/src/setup/words_tests.rs; scripts/check-words.py lints each line.\n",
    );
    for (source, e) in cases() {
        let _ = match source {
            Some(source) => write!(out, "\n## {e:?} from {source:?}\n"),
            None => write!(out, "\n## {e:?}\n"),
        };
        let _ = writeln!(out, "error: {e}");
        let _ = writeln!(out, "session: {}", serve::session_refusal(&e, "no login"));
        let Some(source) = source else {
            continue;
        };
        let found: login::Found = Login::Unreadable(source, e.clone());
        let found = found_without_reading(&e).then_some(found);
        if let Some(found) = &found {
            let row = data_row(&super::omni(&env, found));
            let _ = writeln!(out, "setup: {}", row.state);
        }
        for harness in Harness::ALL {
            let name = harness.name();
            if let Some(found) = &found {
                let note = login::note(found, harness, false);
                if let Some(note) = &note {
                    let _ = writeln!(out, "install {name}: {note}");
                }
                let dry_run = login::note(found, harness, true);
                if let Some(said) = dry_run.filter(|said| Some(said) != note.as_ref()) {
                    let _ = writeln!(out, "install --dry-run {name}: {said}");
                }
            }
            let session = Login::Unreadable(source, e.clone());
            if let Some(note) = login::run_note(&session, harness, false, &[]) {
                let _ = writeln!(out, "run {name}: {note}");
            }
        }
        if let ConfigError::MixedSources(var) = e {
            let session = Login::Unreadable(source, e.clone());
            if let Some(note) = login::run_note(&session, Harness::Claude, false, &[var]) {
                let _ = writeln!(out, "run claude, {var} in its settings: {note}");
            }
        }
    }
    out.push_str("\n## What an Omni call says of an error status\n");
    for status in [401, 403, 404, 429] {
        let e = OmniError::Status {
            endpoint: Endpoint::RunQuery,
            status,
            detail: None,
        };
        let _ = writeln!(out, "omni {status}: {e}");
    }
    out
}

#[test]
fn the_words_of_an_omni_login_match_the_golden_text() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let now = said();
    if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(&path).unwrap_or_default();
    if golden != now {
        let first = golden
            .lines()
            .zip(now.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(golden.lines().count().min(now.lines().count()));
        panic!(
            "{GOLDEN} differs from what Tiles says, first at line {}:\n  golden: {:?}\n  now:    {:?}\n\
             Run TILES_BLESS=1 cargo test -p tiles-cli words for a change of words you meant.",
            first + 1,
            golden.lines().nth(first).unwrap_or(""),
            now.lines().nth(first).unwrap_or(""),
        );
    }
}
