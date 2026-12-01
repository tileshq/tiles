//! What an install and a session count of the Omni login (ADR-074): the one
//! rule that `tiles install`, `tiles setup`, `tiles doctor`'s setup hint and
//! `tiles run` follow. A login that is there but cannot be read, or is half
//! set, counts as Omni, so Tiles' tools ask before each call meanwhile.

use std::fmt::Write as _;

use tiles_omni::{BaseUrl, ConfigError, Keychain, Login, OmniConfig, Source, env_set};

use crate::harness::Harness;
use crate::install::{self, Dirs};
use crate::serve;

/// The tools an install with Omni asks before, beside Tiles' own.
pub const OMNI_TOOLS: [&str; 2] = [tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL];

/// The login found without reading its key ([`OmniConfig::find`]).
pub type Found = Login<(BaseUrl, Source)>;

/// This process's login.
pub(crate) fn here() -> Found {
    OmniConfig::find(&serve::env, &env_set, &Keychain)
}

/// What an install counts of a login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted {
    /// Whether Tiles' tools ask, as with Omni configured.
    pub omni: bool,
    /// Whether the model is told to use Omni: not while the login cannot be
    /// read, when the installed server offers none.
    pub described: bool,
    /// Whether Codex forwards the Omni CLI's variables (ADR-072).
    pub forward: bool,
}

/// What an install of `harness` counts of `login`. The Omni CLI's variables
/// count for Codex alone, whose installed server is the only one that uses
/// them, and are forwarded only when both are set.
#[must_use]
pub fn counted(login: &Found, harness: Harness) -> Counted {
    let codex = harness == Harness::Codex;
    let (omni, described, forward) = match login {
        Login::Absent => (false, false, false),
        Login::Found((_, Source::OmniCli)) => (codex, codex, codex),
        Login::Unreadable(Source::OmniCli, _) => (codex, false, false),
        Login::Found((_, Source::Environment | Source::Keychain)) => (true, true, false),
        Login::Unreadable(Source::Environment | Source::Keychain, _) => (true, false, false),
    };
    Counted {
        omni,
        described,
        forward,
    }
}

/// What a session `tiles run` starts counts of `login`: whether it is set up
/// with Omni, and whether Codex forwards the Omni CLI's variables.
#[must_use]
pub fn in_session(login: &Login<Source>) -> Counted {
    let omni = !matches!(login, Login::Absent);
    Counted {
        omni,
        described: omni,
        forward: matches!(login, Login::Found(Source::OmniCli)),
    }
}

/// How sure Tiles is that there is a login `e` says it cannot use: a Keychain
/// that refuses may hold none.
#[must_use]
pub fn there(e: &ConfigError) -> &'static str {
    match e {
        ConfigError::Keychain { code: Some(_), .. } => "there may be",
        _ => "there is",
    }
}

/// Why a login cannot be used, with no host and no secret: what it is said in
/// may be read by a model that ran the command.
#[must_use]
pub fn why(e: &ConfigError) -> String {
    serve::session_refusal(e, "Omni is not configured")
}

/// That there is a login `e` says it cannot use, and why.
fn unusable(e: &ConfigError) -> String {
    format!(
        "{} an Omni login, but it cannot be used: {}",
        there(e),
        why(e)
    )
}

/// What an install of `harness` says of a login it counts and cannot read:
/// why, and what the install did about it, or with `dry_run` would do. Claude
/// Code's install is the same whatever the login, and Pi's extension asks
/// before it fetches whatever the install wrote.
#[must_use]
pub fn note(login: &Found, harness: Harness, dry_run: bool) -> Option<String> {
    let Login::Unreadable(_, e) = login else {
        return None;
    };
    if !counted(login, harness).omni {
        return None;
    }
    let mut said = unusable(e);
    let (name, ask) = (harness.name(), if dry_run { "would ask" } else { "ask" });
    let asks = match harness {
        Harness::Claude => return Some(said),
        Harness::Pi => "Pi asks before it fetches from Omni".to_string(),
        Harness::OpenCode | Harness::Codex => {
            format!("Tiles' tools in {name} {ask} before each call")
        }
    };
    let _ = write!(
        said,
        ". {asks}; run tiles install {name} again once tiles doctor shows the login you want, or none"
    );
    Some(said)
}

/// What `tiles run` says, as it starts `harness`, of a login it counts and
/// cannot read; `allowed` says `--allow-omni` was passed and `settings` names
/// the variables Claude Code's settings set, which no other process sees.
#[must_use]
pub fn run_note(
    login: &Login<Source>,
    harness: Harness,
    allowed: bool,
    settings: &[&str],
) -> Option<String> {
    let Login::Unreadable(_, e) = login else {
        return None;
    };
    let mut said = unusable(e);
    if let ConfigError::MixedSources(var) = e
        && settings.contains(var)
    {
        let _ = write!(said, ". Claude Code's settings name {var}");
    }
    let name = harness.name();
    let then = if settings.is_empty() {
        "start it again once tiles doctor shows the login you want, or none".to_string()
    } else {
        format!("fix it, start {name} again, and !tiles doctor in the session shows the login")
    };
    match harness {
        _ if allowed => {}
        Harness::Pi => said.push_str(". Pi asks before it fetches from Omni"),
        Harness::OpenCode | Harness::Claude | Harness::Codex => {
            let _ = write!(
                said,
                ". Tiles' tools in {name} ask before each call; {then}"
            );
        }
    }
    Some(said)
}

/// What became of an install looked at again.
#[derive(Debug, PartialEq, Eq)]
pub struct Changed {
    /// The login there is now.
    pub login: Found,
    /// What was set to ask, if the install did not ask already, or why it
    /// could not be.
    pub asked: Result<Option<String>, String>,
}

/// How an install of `harness` ended whose steps ended as `applied` and whose
/// second look as `asked`: the first error, and after a failed step also why
/// the install could not be set to ask, if it may now run a tool unasked.
///
/// # Errors
///
/// When either failed.
pub fn ended(
    applied: Result<(), String>,
    asked: Result<(), String>,
    dirs: &Dirs,
    harness: Harness,
) -> Result<(), String> {
    match (applied, asked) {
        (Err(step), Err(why)) if install::may_run_unasked(harness, dirs, &OMNI_TOOLS) => {
            Err(format!("{step}; {why}"))
        }
        (applied, asked) => applied.and(asked),
    }
}

/// After the steps that install `harness` with what `before` counts, looks at
/// the login again with `now` and sets the install to ask if it counts as Omni
/// by then. `tiles omni set-key` sets, stores and sets again, so whichever of
/// the two finishes last leaves the install asking (ADR-074). With steps that
/// did not all run, `applied` false, nothing is taken for asking: a step may
/// have written the server and a later one, such as the prompt, not run. No
/// key is read, and no login is read again where `before` counts.
#[must_use]
pub fn look_again(
    before: &Found,
    now: &dyn Fn() -> Found,
    dirs: &Dirs,
    harness: Harness,
    applied: bool,
) -> Option<Changed> {
    let counts = counted(before, harness).omni;
    if !matches!(harness, Harness::OpenCode | Harness::Codex) || (counts && applied) {
        return None;
    }
    let login = if counts { before.clone() } else { now() };
    if !counted(&login, harness).omni {
        return None;
    }
    let asking = install::make_ask(harness, dirs, &OMNI_TOOLS);
    let asked = asking.result().map_err(|e| {
        let there = match &login {
            Login::Unreadable(_, e) => there(e),
            Login::Absent | Login::Found(_) => "there is",
        };
        format!(
            "{there} an Omni login now, and Tiles could not set {} to ask before each call: {e}",
            harness.name()
        )
    });
    Some(Changed { login, asked })
}

#[cfg(test)]
mod tests;
