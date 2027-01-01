//! Tiles' local settings file (ADR-021): the theme the user picked with
//! `tiles theme <name>` or the `theme` tool, the display scale saved with
//! `tiles setup --scale` (ADR-179), that `tiles shell off` turned the shell
//! wiring off (ADR-192), that `tiles hover off` turned the hover bubble off
//! (ADR-173), and a data source's own settings under its key
//! (`warehouse`, ADR-033), kept in one small JSON file on this machine.
//! Nothing in it leaves the machine.
//!
//! A card's theme is, first to last: the card's own `--theme` (`tiles
//! render`), `TILES_THEME` for a session, this file, then the design
//! tokens' default theme.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use tiles_engine::Theme;

use crate::failure::Failure;

/// The environment variable that moves the settings directory.
pub const ENV_CONFIG_DIR: &str = "TILES_CONFIG_DIR";
/// Largest settings file read.
const MAX_BYTES: u64 = 64 * 1024;

/// Where the theme in force came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `TILES_THEME`, for this session only.
    Env,
    /// The settings file.
    Saved,
    /// Nothing chose one.
    Default,
}

/// The settings file: `$TILES_CONFIG_DIR/config.json`, else
/// `$XDG_CONFIG_HOME/tiles/config.json` or `~/.config/tiles/config.json`.
#[must_use]
pub fn path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = set(ENV_CONFIG_DIR).or_else(|| {
        set("XDG_CONFIG_HOME")
            .or_else(|| set("HOME").map(|h| h.join(".config")))
            .map(|c| c.join("tiles"))
    })?;
    Some(dir.join("config.json"))
}

fn read(path: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    match serde_json::from_slice(&bytes).ok()? {
        serde_json::Value::Object(o) => Some(o),
        _ => None,
    }
}

/// The theme the settings file names; `None` when it names none or cannot
/// be read.
#[must_use]
pub fn saved_theme(env: &dyn Fn(&str) -> Option<String>) -> Option<Theme> {
    let settings = read(&path(env)?)?;
    Theme::from_name(settings.get("theme")?.as_str()?)
}

/// The display scale saved with `tiles setup --scale`, device pixels a CSS
/// pixel, a whole number from 1 to 4; `None` when none is saved or the file
/// cannot be read. `tiles run` draws at it only where neither the terminal
/// nor the Mac's displays prove a scale (ADR-179).
#[must_use]
pub fn saved_scale(env: &dyn Fn(&str) -> Option<String>) -> Option<f32> {
    let settings = read(&path(env)?)?;
    let n = settings.get(SCALE_KEY)?.as_u64()?;
    #[allow(clippy::cast_precision_loss)] // 1 to 4.
    (1..=4).contains(&n).then_some(n as f32)
}

/// Saves `scale`, a whole number from 1 to 4, as [`saved_scale`], or
/// removes it for `None`, keeping the other keys.
///
/// # Errors
///
/// For a scale outside 1 to 4, when there is no home to keep the file
/// under, or when it cannot be written.
pub fn save_scale(
    env: &dyn Fn(&str) -> Option<String>,
    scale: Option<u8>,
) -> Result<PathBuf, Failure> {
    match scale {
        Some(n) if !(1..=4).contains(&n) => Err(Failure::from(
            format!("scale {n} is not 1, 2, 3 or 4").as_str(),
        )),
        Some(n) => save(env, SCALE_KEY, n.into()),
        None => save(env, SCALE_KEY, serde_json::Value::Null),
    }
}

/// The settings file's key for [`saved_scale`].
const SCALE_KEY: &str = "scale";

/// Whether `tiles shell off` turned the shell wiring off and no `tiles shell
/// on` turned it back on since (ADR-192): `tiles setup --auto`, which every
/// install and update runs, then adds no harness line to a startup file.
/// `false` when the file says nothing of it or cannot be read.
#[must_use]
pub fn shell_off(env: &dyn Fn(&str) -> Option<String>) -> bool {
    path(env)
        .and_then(|p| read(&p))
        .is_some_and(|s| s.get(SHELL_KEY).and_then(serde_json::Value::as_str) == Some(SHELL_OFF))
}

/// Saves that the shell wiring is off, as [`shell_off`] reads it, or with
/// `off` false removes that, keeping the other keys.
///
/// # Errors
///
/// When there is no home to keep the file under, or it cannot be written.
pub fn save_shell_off(env: &dyn Fn(&str) -> Option<String>, off: bool) -> Result<PathBuf, Failure> {
    let value = if off {
        SHELL_OFF.into()
    } else {
        serde_json::Value::Null
    };
    save(env, SHELL_KEY, value)
}

/// The settings file's key for [`shell_off`], and its value.
const SHELL_KEY: &str = "shell";
const SHELL_OFF: &str = "off";

/// Whether `tiles hover off` turned the hover bubble over cards in the chat
/// off and no `tiles hover on` turned it back on since (ADR-173). `false`
/// when the file says nothing of it or cannot be read.
#[must_use]
pub fn hover_off(env: &dyn Fn(&str) -> Option<String>) -> bool {
    path(env)
        .and_then(|p| read(&p))
        .is_some_and(|s| s.get(HOVER_KEY) == Some(&serde_json::Value::Bool(false)))
}

/// Saves that the hover bubble is off, as [`hover_off`] reads it, or with
/// `off` false removes that, keeping the other keys: on is the default.
///
/// # Errors
///
/// When there is no home to keep the file under, or it cannot be written.
pub fn save_hover_off(env: &dyn Fn(&str) -> Option<String>, off: bool) -> Result<PathBuf, Failure> {
    let value = if off {
        serde_json::Value::Bool(false)
    } else {
        serde_json::Value::Null
    };
    save(env, HOVER_KEY, value)
}

/// The settings file's key for [`hover_off`].
const HOVER_KEY: &str = "hover";

/// The theme in force for a card that names none, and where it came from.
#[must_use]
pub fn theme(env: &dyn Fn(&str) -> Option<String>) -> (Theme, Source) {
    if let Some(t) = env("TILES_THEME").as_deref().and_then(Theme::from_name) {
        return (t, Source::Env);
    }
    saved_theme(env).map_or((Theme::default(), Source::Default), |t| (t, Source::Saved))
}

/// The whole settings file as JSON; `Null` when there is none or it cannot
/// be read, so a source reads its own key from it.
#[must_use]
pub fn all(env: &dyn Fn(&str) -> Option<String>) -> serde_json::Value {
    path(env)
        .and_then(|p| read(&p))
        .map_or(serde_json::Value::Null, serde_json::Value::Object)
}

/// Saves `theme` in the settings file, keeping its other keys, owner-only
/// and through a fresh temporary file so a planted symlink is replaced,
/// never followed.
///
/// # Errors
///
/// When there is no home to keep the file under, or it cannot be written.
pub fn save_theme(env: &dyn Fn(&str) -> Option<String>, theme: Theme) -> Result<PathBuf, Failure> {
    save(env, "theme", theme.name().into())
}

/// Saves `value` under `key` in the settings file, as [`save_theme`] does,
/// keeping the other keys; `Null` removes the key. A save in another
/// process waits for this one, so neither drops the other's key.
///
/// # Errors
///
/// When there is no home to keep the file under, or it cannot be written.
pub fn save(
    env: &dyn Fn(&str) -> Option<String>,
    key: &str,
    value: serde_json::Value,
) -> Result<PathBuf, Failure> {
    let path = path(env).ok_or_else(|| {
        Failure::from(format!("no HOME to keep settings under; set {ENV_CONFIG_DIR}").as_str())
    })?;
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| {
                Failure::at_path("the settings folder", &path, |p| {
                    format!("cannot create {p}: {e}")
                })
            })?;
    }
    // Held from the read to the rename, so a save in another process, such
    // as `tiles theme` racing `tiles shell off`, never writes back a file
    // read before this one landed and drops its key. The kernel ends the
    // lock when the file closes, or with the process.
    let _held = lock(&path)?;
    let mut settings = read(&path).unwrap_or_default();
    if value.is_null() {
        settings.remove(key);
    } else {
        settings.insert(key.into(), value);
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut text = serde_json::Value::Object(settings).to_string();
    text.push('\n');
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&tmp, &path));
    written.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        Failure::at_path("the settings file", &path, |p| {
            format!("cannot save {p}: {e}")
        })
    })?;
    Ok(path)
}

/// The lock file beside the settings file at `path`, opened owner-only and
/// locked for this process alone until it is dropped; it is never written,
/// and stays for the next save. A symlink planted at its name is removed,
/// never followed. On a disk that cannot lock it is returned unlocked, so
/// the save goes on as it did before the lock.
fn lock(path: &Path) -> Result<fs::File, Failure> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".lock");
    let at = path.with_file_name(name);
    let fail = |e: io::Error| {
        Failure::at_path("the settings lock file", &at, |p| {
            format!("cannot lock {p}: {e}")
        })
    };
    if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&at).map_err(fail)?;
    }
    // Opened to write, which a disk on the network may ask of a lock.
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&at)
        .map_err(fail)?;
    match take(&file) {
        Ok(()) => Ok(file),
        Err(e) if cannot_lock(&e) => Ok(file),
        Err(e) => Err(fail(e)),
    }
}

/// Whether `e` says the disk keeps no locks at all, as an NFS mount without
/// lock support or some SMB and AFP mounts do, rather than that this lock
/// failed.
fn cannot_lock(e: &io::Error) -> bool {
    // ENOLCK, and ENOTSUP and EOPNOTSUPP where std leaves them uncategorised.
    let codes: &[i32] = if cfg!(target_os = "macos") {
        &[77, 45, 102]
    } else if cfg!(target_os = "linux") {
        &[37, 95]
    } else {
        &[]
    };
    e.kind() == io::ErrorKind::Unsupported || e.raw_os_error().is_some_and(|c| codes.contains(&c))
}

#[cfg(test)]
thread_local! {
    static LOCK_FAILS: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

fn take(file: &fs::File) -> io::Result<()> {
    #[cfg(test)]
    if let Some(code) = LOCK_FAILS.get() {
        return Err(io::Error::from_raw_os_error(code));
    }
    file.lock()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use tiles_engine::Theme;

    use super::{
        LOCK_FAILS, Source, all, hover_off, path, save, save_hover_off, save_scale, save_shell_off,
        save_theme, saved_scale, saved_theme, shell_off, theme,
    };

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tiles-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_file_follows_the_override_then_xdg_then_home() {
        let env = |k: &str| (k == "HOME").then(|| "/home/u".to_string());
        assert_eq!(
            path(&env).unwrap(),
            std::path::PathBuf::from("/home/u/.config/tiles/config.json")
        );
        let xdg = |k: &str| match k {
            "HOME" => Some("/home/u".to_string()),
            "XDG_CONFIG_HOME" => Some("/x".to_string()),
            _ => None,
        };
        assert_eq!(
            path(&xdg).unwrap(),
            std::path::PathBuf::from("/x/tiles/config.json")
        );
        let over = |k: &str| (k == "TILES_CONFIG_DIR").then(|| "/o".to_string());
        assert_eq!(
            path(&over).unwrap(),
            std::path::PathBuf::from("/o/config.json")
        );
        assert!(path(&|_| None).is_none());
    }

    #[test]
    fn the_default_until_a_theme_is_saved_and_the_session_variable_wins() {
        let dir = temp("order");
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        assert_eq!(theme(&env), (Theme::default(), Source::Default));
        let saved = save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        assert_eq!(
            theme(&env),
            (Theme::from_name("light").unwrap(), Source::Saved)
        );
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&saved), 0o600);
        assert_eq!(mode(&dir), 0o700);
        let session = |k: &str| match k {
            "TILES_CONFIG_DIR" => Some(d.clone()),
            "TILES_THEME" => Some("dark".to_string()),
            _ => None,
        };
        assert_eq!(
            theme(&session),
            (Theme::from_name("dark").unwrap(), Source::Env)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_keys_survive_and_a_bad_file_is_ignored() {
        let dir = temp("keys");
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        std::fs::write(dir.join("config.json"), r#"{"theme": "neon", "other": 1}"#).unwrap();
        assert_eq!(saved_theme(&env), None, "an unknown theme is ignored");
        save_theme(&env, Theme::from_name("dark").unwrap()).unwrap();
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"theme": "dark", "other": 1}));
        save(
            &env,
            "warehouse",
            serde_json::json!({ "billing_project": "acme-dev" }),
        )
        .unwrap();
        assert_eq!(all(&env)["theme"], "dark");
        assert_eq!(all(&env)["warehouse"]["billing_project"], "acme-dev");
        save(&env, "warehouse", serde_json::Value::Null).unwrap();
        assert!(all(&env).get("warehouse").is_none());
        std::fs::write(dir.join("config.json"), b"not json").unwrap();
        assert_eq!(theme(&env).1, Source::Default);
        assert_eq!(all(&env), serde_json::Value::Null);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_scale_is_a_whole_number_from_one_to_four_and_keeps_the_other_keys() {
        let dir = temp("scale");
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        assert_eq!(saved_scale(&env), None);
        save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        save_scale(&env, Some(1)).unwrap();
        assert_eq!(saved_scale(&env), Some(1.0));
        assert_eq!(all(&env)["theme"], "light");
        assert!(save_scale(&env, Some(5)).is_err());
        assert!(save_scale(&env, Some(0)).is_err());
        assert_eq!(
            saved_scale(&env),
            Some(1.0),
            "a refused scale changes nothing"
        );
        save_scale(&env, None).unwrap();
        assert_eq!(saved_scale(&env), None);
        assert_eq!(all(&env)["theme"], "light");
        for bad in [r#"{"scale": 1.5}"#, r#"{"scale": 9}"#, r#"{"scale": "1"}"#] {
            std::fs::write(dir.join("config.json"), bad).unwrap();
            assert_eq!(saved_scale(&env), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hover_stays_off_until_turned_on_and_keeps_the_other_keys() {
        let dir = temp("hover");
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        assert!(!hover_off(&env), "no file: on");
        save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        save_hover_off(&env, true).unwrap();
        assert!(hover_off(&env));
        assert_eq!(all(&env)["hover"], false);
        assert_eq!(all(&env)["theme"], "light");
        save_hover_off(&env, false).unwrap();
        assert!(!hover_off(&env));
        assert!(all(&env).get("hover").is_none(), "on is the default");
        assert_eq!(all(&env)["theme"], "light");
        for (text, off) in [
            (r#"{"hover": false}"#, true),
            (r#"{"hover": true}"#, false),
            (r#"{"hover": "off"}"#, false),
            ("not json", false),
        ] {
            std::fs::write(dir.join("config.json"), text).unwrap();
            assert_eq!(hover_off(&env), off, "{text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shell_stays_off_until_turned_on_and_keeps_the_other_keys() {
        let dir = temp("shell");
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        assert!(!shell_off(&env), "no file: on");
        save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        save_shell_off(&env, true).unwrap();
        assert!(shell_off(&env));
        assert_eq!(all(&env)["theme"], "light");
        assert_eq!(all(&env)["shell"], "off");
        save_shell_off(&env, false).unwrap();
        assert!(!shell_off(&env));
        assert!(all(&env).get("shell").is_none());
        assert_eq!(all(&env)["theme"], "light");
        for other in [r#"{"shell": "on"}"#, r#"{"shell": false}"#, "not json"] {
            std::fs::write(dir.join("config.json"), other).unwrap();
            assert!(!shell_off(&env), "{other}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Saves each worker makes in the race below.
    const ROUNDS: u64 = 400;

    /// One side of the race below, in a process of its own, as `tiles
    /// theme` and `tiles shell off` are: it saves `TILES_RACE_KEY` as 0, 1,
    /// 2 and on in `TILES_RACE_DIR`, and before each save reads back the one
    /// it made last, which only a save that wrote back an older file can
    /// have changed. Run alone, it does nothing.
    #[test]
    #[ignore = "a worker the race test starts"]
    fn race_worker() {
        let (Ok(d), Ok(key)) = (
            std::env::var("TILES_RACE_DIR"),
            std::env::var("TILES_RACE_KEY"),
        ) else {
            return;
        };
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        let mut lost = Vec::new();
        for i in 0..ROUNDS {
            if i > 0 && all(&env)[&key] != i - 1 {
                lost.push(i - 1);
            }
            save(&env, &key, i.into()).unwrap();
        }
        assert!(lost.is_empty(), "{key}: lost the saves of {lost:?}");
    }

    /// Two processes saving different keys at once, each many times: no save
    /// drops the other's key.
    #[test]
    fn saves_racing_in_two_processes_keep_each_others_keys() {
        let dir = temp("race");
        std::fs::create_dir_all(&dir).unwrap();
        let workers: Vec<_> = ["theme", "shell"]
            .map(|key| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "settings::tests::race_worker", "--ignored"])
                    .env("TILES_RACE_DIR", &dir)
                    .env("TILES_RACE_KEY", key)
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .into_iter()
            .map(|w| w.wait_with_output().unwrap())
            .collect();
        for out in &workers {
            assert!(
                out.status.success(),
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                String::from_utf8_lossy(&out.stdout).contains("1 passed"),
                "the worker ran"
            );
        }
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        assert_eq!(
            all(&env),
            serde_json::json!({"theme": ROUNDS - 1, "shell": ROUNDS - 1})
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_planted_symlink_is_replaced_not_followed() {
        let dir = temp("link");
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("config.json")).unwrap();
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(saved_theme(&env), Some(Theme::from_name("light").unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_planted_lock_symlink_is_replaced_not_followed() {
        let dir = temp("locklink");
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("config.json.lock")).unwrap();
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        save_theme(&env, Theme::from_name("light").unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        let mode = std::fs::metadata(&victim).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        let lock = std::fs::symlink_metadata(dir.join("config.json.lock")).unwrap();
        assert!(lock.file_type().is_file());
        assert_eq!(lock.permissions().mode() & 0o777, 0o600);
        assert_eq!(saved_theme(&env), Some(Theme::from_name("light").unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ENOLCK from `errno.h`: 37 on Linux, 77 on macOS; EACCES is 13 on both.
    #[test]
    fn a_disk_without_locks_still_saves_and_another_lock_error_fails() {
        let dir = temp("nolock");
        let d = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
        save_shell_off(&env, true).unwrap();
        let enolck = if cfg!(target_os = "macos") { 77 } else { 37 };
        LOCK_FAILS.set(Some(enolck));
        let saved = save_theme(&env, Theme::from_name("light").unwrap());
        LOCK_FAILS.set(Some(13));
        let refused = save_scale(&env, Some(2));
        LOCK_FAILS.set(None);
        let file = saved.unwrap();
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(saved_theme(&env), Some(Theme::from_name("light").unwrap()));
        assert!(shell_off(&env));
        let e = refused.unwrap_err().to_person();
        assert!(e.contains("cannot lock"), "{e}");
        assert_eq!(saved_scale(&env), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
