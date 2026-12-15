//! Cleans up an earlier `tiles install` or `tiles setup`'s `mcp.tiles` server
//! entry from `OpenCode`'s `config.json` on an `OpenCode` launcher (ADR-127):
//! removes only a provably Tiles-owned `mcp.tiles` entry, preserving every
//! other byte (key order, whitespace, comments) after writing a non-overwriting
//! backup beside the file, or moves the file aside when it holds nothing else.

use std::ffi::OsStr;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use crate::harness::Harness;

use super::{installed_draw, opencode_file_is_replaceable, parse_opencode_jsonc};

/// Maximum numbered backup suffix tried beside `config.json`.
const MAX_BACKUP_ATTEMPTS: u32 = 1000;

/// What cleaning up an old `tiles` server in `OpenCode`'s `config.json` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpencodeCleanup {
    /// The file holds only what an earlier `tiles install` wrote (plus
    /// optionally `OpenCode`'s `$schema`), so it may be moved aside.
    MoveAside,
    /// The file also holds other settings; removing only `mcp.tiles` yields
    /// these bytes, with every other byte kept.
    RemoveServer(Vec<u8>),
}

/// What cleaning up `OpenCode`'s `config.json` actually did on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanedOpencode {
    /// The file held only an earlier Tiles install and was moved aside to this
    /// path.
    MovedAside(PathBuf),
    /// Only `mcp.tiles` was removed from the file; a copy of the original is at
    /// this path.
    RemovedWithBackup(PathBuf),
    /// The file was already gone or no longer held `mcp.tiles`, so nothing
    /// changed.
    AlreadyClean,
}

/// Whether the `OpenCode` `mcp.tiles` entry `server` matches what an earlier
/// `tiles install` wrote: a `local` server whose `command` is `[<tiles>, "mcp"]`
/// (with `<tiles>` a `tiles` binary), optionally `enabled: true` and
/// `environment: {"TILES_DRAW": "text"}`, and no other keys.
pub(super) fn opencode_server_is_provably_tiles(server: &serde_json::Value) -> bool {
    let draw = installed_draw(Harness::OpenCode).name();
    let Some(s) = server.as_object() else {
        return false;
    };
    let has_type = s.get("type").is_some_and(|v| *v == "local");
    let has_command = s.get("command").is_some_and(|v| {
        v.as_array().is_some_and(|c| {
            c.len() == 2
                && c[0].as_str().is_some_and(|p| {
                    !p.ends_with('/')
                        && Path::new(p)
                            .file_name()
                            .is_some_and(|name| name == OsStr::new("tiles"))
                })
                && c[1] == "mcp"
        })
    });
    has_type
        && has_command
        && s.iter().all(|(k, v)| match k.as_str() {
            "type" | "command" => true,
            "enabled" => *v == true,
            "environment" => v.as_object().is_some_and(|e| {
                e.iter()
                    .all(|(name, value)| name == "TILES_DRAW" && *value == draw)
            }),
            _ => false,
        })
}

/// Whether `command.theme`, when present in `config`, looks like Tiles' own
/// `/theme` command rather than a custom user command.
fn opencode_theme_is_tiles(config: &serde_json::Value) -> bool {
    config.pointer("/command/theme").is_none_or(|theme| {
        theme
            .get("template")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|t| t.contains("tiles MCP server"))
    })
}

/// One key/value member of a JSON/JSONC object with exact byte spans in the
/// original UTF-8 text.
#[derive(Debug, Clone)]
struct Member {
    key: String,
    key_start: usize,
    val_start: usize,
    val_end: usize,
    comma_pos: Option<usize>,
}

/// Minimal JSONC byte-span scanner over valid UTF-8 text.
struct JsoncScanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsoncScanner<'a> {
    fn new(src: &'a str, start: usize) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: start,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws_and_comments(&mut self) -> Result<(), ()> {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                b'/' if self.bytes.get(self.pos + 1) == Some(&b'/') => {
                    self.pos += 2;
                    while let Some(c) = self.peek() {
                        if c == b'\n' || c == b'\r' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                b'/' if self.bytes.get(self.pos + 1) == Some(&b'*') => {
                    self.pos += 2;
                    let mut closed = false;
                    while self.pos + 1 < self.bytes.len() {
                        if self.bytes[self.pos] == b'*' && self.bytes[self.pos + 1] == b'/' {
                            self.pos += 2;
                            closed = true;
                            break;
                        }
                        self.pos += 1;
                    }
                    if !closed {
                        return Err(());
                    }
                }
                _ => break,
            }
        }
        Ok(())
    }

    fn skip_string(&mut self) -> Result<(usize, usize), ()> {
        if self.peek() != Some(b'"') {
            return Err(());
        }
        let start = self.pos;
        self.pos += 1;
        while let Some(b) = self.peek() {
            match b {
                b'\\' => {
                    self.pos += 1;
                    let escaped = self.src[self.pos..].chars().next().ok_or(())?;
                    self.pos += escaped.len_utf8();
                }
                b'"' => {
                    self.pos += 1;
                    return Ok((start, self.pos));
                }
                _ => self.pos += 1,
            }
        }
        Err(())
    }

    fn skip_array(&mut self) -> Result<(usize, usize), ()> {
        if self.peek() != Some(b'[') {
            return Err(());
        }
        let start = self.pos;
        self.pos += 1;
        loop {
            self.skip_ws_and_comments()?;
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok((start, self.pos));
            }
            self.skip_value()?;
            self.skip_ws_and_comments()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok((start, self.pos));
                }
                _ => return Err(()),
            }
        }
    }

    fn skip_value(&mut self) -> Result<(usize, usize), ()> {
        self.skip_ws_and_comments()?;
        let start = self.pos;
        match self.peek() {
            Some(b'"') => self.skip_string(),
            Some(b'{') => {
                let (_, end) = self.parse_object_members()?;
                Ok((start, end))
            }
            Some(b'[') => self.skip_array(),
            Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9') => {
                while let Some(b) = self.peek() {
                    if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b',' | b'}' | b']' | b'/') {
                        break;
                    }
                    self.pos += 1;
                }
                Ok((start, self.pos))
            }
            _ => Err(()),
        }
    }

    fn parse_object_members(&mut self) -> Result<(Vec<Member>, usize), ()> {
        if self.peek() != Some(b'{') {
            return Err(());
        }
        self.pos += 1;
        let mut members = Vec::new();
        loop {
            self.skip_ws_and_comments()?;
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok((members, self.pos));
            }
            let (key_start, key_end) = self.skip_string()?;
            let key: String =
                serde_json::from_str(&self.src[key_start..key_end]).map_err(|_| ())?;
            self.skip_ws_and_comments()?;
            if self.peek() != Some(b':') {
                return Err(());
            }
            self.pos += 1;
            let (val_start, val_end) = self.skip_value()?;
            self.skip_ws_and_comments()?;
            let comma_pos = match self.peek() {
                Some(b',') => {
                    let c = self.pos;
                    self.pos += 1;
                    Some(c)
                }
                Some(b'}') => None,
                _ => return Err(()),
            };
            members.push(Member {
                key,
                key_start,
                val_start,
                val_end,
                comma_pos,
            });
        }
    }
}

fn has_duplicate_keys(members: &[Member]) -> bool {
    for (i, m) in members.iter().enumerate() {
        if members[i + 1..].iter().any(|other| other.key == m.key) {
            return true;
        }
    }
    false
}

fn object_member_has_no_duplicate_keys(src: &str, member: &Member) -> bool {
    let mut scanner = JsoncScanner::new(src, member.val_start);
    let Ok((members, end)) = scanner.parse_object_members() else {
        return false;
    };
    end == member.val_end && !has_duplicate_keys(&members)
}

/// If `start..end` sits alone on its line(s) (only spaces/tabs before `start`
/// since the preceding `\n`, and only spaces/tabs after `end` until `\n` or
/// `\r\n`), returns the full line-aligned deletion span including the trailing
/// newline.
fn line_deletion_span(bytes: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let mut ls = start;
    while ls > 0 && matches!(bytes[ls - 1], b' ' | b'\t') {
        ls -= 1;
    }
    if ls > 0 && bytes[ls - 1] != b'\n' {
        return None;
    }
    let mut le = end;
    while le < bytes.len() && matches!(bytes[le], b' ' | b'\t') {
        le += 1;
    }
    match bytes.get(le) {
        Some(b'\n') => Some((ls, le + 1)),
        Some(b'\r') if bytes.get(le + 1) == Some(&b'\n') => Some((ls, le + 2)),
        _ => None,
    }
}

fn is_ascii_ws(slice: &[u8]) -> bool {
    slice
        .iter()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

fn is_horizontal_ws(slice: &[u8]) -> bool {
    slice.iter().all(|b| matches!(b, b' ' | b'\t'))
}

/// Deletion span(s) for removing `m` itself (and its trailing comma when
/// present), leaving comments untouched.
fn member_self_spans(bytes: &[u8], m: &Member, consume_inline_ws: bool) -> Vec<(usize, usize)> {
    if let Some(comma) = m.comma_pos {
        if is_ascii_ws(&bytes[m.val_end..comma]) {
            let end = comma + 1;
            if let Some(line_span) = line_deletion_span(bytes, m.key_start, end) {
                return vec![line_span];
            }
            let mut inline_end = end;
            if consume_inline_ws {
                while inline_end < bytes.len() && matches!(bytes[inline_end], b' ' | b'\t') {
                    inline_end += 1;
                }
            }
            return vec![(m.key_start, inline_end)];
        }
        return vec![(m.key_start, m.val_end), (comma, comma + 1)];
    }
    if let Some(line_span) = line_deletion_span(bytes, m.key_start, m.val_end) {
        vec![line_span]
    } else {
        vec![(m.key_start, m.val_end)]
    }
}

/// Removes `members[idx]` from `text`, keeping every other byte outside the
/// removed entry and its separator comma unchanged.
fn remove_member(text: &str, members: &[Member], idx: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let m = members.get(idx)?;
    let spans = if idx + 1 < members.len() {
        member_self_spans(bytes, m, true)
    } else if idx == 0 || m.comma_pos.is_some() {
        member_self_spans(bytes, m, false)
    } else {
        let prev_comma = members[idx - 1].comma_pos?;
        let mut self_spans = member_self_spans(bytes, m, false);
        if self_spans.len() == 1
            && prev_comma < self_spans[0].0
            && is_horizontal_ws(&bytes[prev_comma + 1..self_spans[0].0])
        {
            self_spans[0].0 = prev_comma;
            self_spans
        } else {
            let mut all = Vec::with_capacity(1 + self_spans.len());
            all.push((prev_comma, prev_comma + 1));
            all.extend(self_spans);
            all
        }
    };
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for &(start, end) in &spans {
        if start < cursor || end < start || end > text.len() {
            return None;
        }
        out.push_str(&text[cursor..start]);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    Some(out)
}

/// Plans cleaning up an earlier `tiles install`'s `mcp.tiles` server from
/// `existing`, the raw bytes of `OpenCode`'s `config.json`. Returns `None`
/// when the file does not parse, has no `mcp.tiles`, its `mcp.tiles` is not
/// provably Tiles' own, has duplicate keys that make editing ambiguous, or the
/// entry cannot be removed cleanly without altering any other key.
#[must_use]
pub fn plan_opencode_cleanup(existing: &[u8]) -> Option<OpencodeCleanup> {
    let parsed = parse_opencode_jsonc(existing).ok()?;
    let server = parsed.pointer("/mcp/tiles")?;
    if !opencode_server_is_provably_tiles(server) {
        return None;
    }
    let text = std::str::from_utf8(existing).ok()?;
    let bom = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut top_scanner = JsoncScanner::new(text, bom);
    top_scanner.skip_ws_and_comments().ok()?;
    let (top_members, _) = top_scanner.parse_object_members().ok()?;
    top_scanner.skip_ws_and_comments().ok()?;
    if top_scanner.pos != text.len() || has_duplicate_keys(&top_members) {
        return None;
    }
    let mcp = top_members.iter().find(|m| m.key == "mcp")?;
    let mut mcp_scanner = JsoncScanner::new(text, mcp.val_start);
    let (mcp_members, mcp_end) = mcp_scanner.parse_object_members().ok()?;
    if mcp_end != mcp.val_end || has_duplicate_keys(&mcp_members) {
        return None;
    }
    let tiles_idx = mcp_members.iter().position(|m| m.key == "tiles")?;

    let no_dup_tiles_sections = top_members
        .iter()
        .filter(|m| matches!(m.key.as_str(), "permission" | "command"))
        .all(|m| object_member_has_no_duplicate_keys(text, m));
    if opencode_file_is_replaceable(Some(existing)).is_ok()
        && opencode_theme_is_tiles(&parsed)
        && no_dup_tiles_sections
    {
        return Some(OpencodeCleanup::MoveAside);
    }

    let edited = remove_member(text, &mcp_members, tiles_idx)?;
    let edited_bytes = edited.into_bytes();
    let after = parse_opencode_jsonc(&edited_bytes).ok()?;
    let mut expected = parsed;
    expected.get_mut("mcp")?.as_object_mut()?.remove("tiles");
    if after != expected || after.pointer("/mcp/tiles").is_some() {
        return None;
    }
    // Never turn strict JSON into non-strict JSON (e.g. via a trailing comma).
    if serde_json::from_slice::<serde_json::Value>(existing).is_ok()
        && serde_json::from_slice::<serde_json::Value>(&edited_bytes).is_err()
    {
        return None;
    }
    Some(OpencodeCleanup::RemoveServer(edited_bytes))
}

fn show_path(path: &Path) -> String {
    tiles_term::sanitize::line(&path.display().to_string(), 200)
}

fn backup_candidates(path: &Path, suffix: &str) -> Option<impl Iterator<Item = PathBuf>> {
    let dir = path.parent()?.to_path_buf();
    let base = path.file_name()?.to_os_string();
    let suffix = suffix.to_string();
    Some((1u32..=MAX_BACKUP_ATTEMPTS).map(move |n| {
        let mut name = base.clone();
        if n == 1 {
            name.push(format!(".{suffix}"));
        } else {
            name.push(format!(".{suffix}-{n}"));
        }
        dir.join(name)
    }))
}

/// Writes `bytes` to a fresh non-existing backup path beside `path` using
/// `O_CREAT | O_EXCL`, never overwriting an existing file or symlink.
fn write_backup(path: &Path, suffix: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let candidates = backup_candidates(path, suffix)
        .ok_or_else(|| format!("cannot choose a backup path beside {}", show_path(path)))?;
    for candidate in candidates {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    let _ = fs::remove_file(&candidate);
                    return Err(format!("cannot back up {}: {e}", show_path(path)));
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot back up {}: {e}", show_path(path))),
        }
    }
    Err(format!(
        "every .{suffix} backup name beside {} is taken",
        show_path(path)
    ))
}

/// Moves `path` aside to a fresh `.aside` (or `.aside-N`) path beside it
/// without ever overwriting an existing file, returning the path created.
fn move_opencode_aside(path: &Path, is_symlink: bool, original: &[u8]) -> Result<PathBuf, String> {
    let candidates = backup_candidates(path, "aside")
        .ok_or_else(|| format!("cannot choose a backup path beside {}", show_path(path)))?;
    if is_symlink {
        for candidate in candidates {
            if fs::symlink_metadata(&candidate).is_ok() {
                continue;
            }
            fs::rename(path, &candidate)
                .map_err(|e| format!("cannot move {} aside: {e}", show_path(path)))?;
            return Ok(candidate);
        }
        return Err(format!(
            "every .aside name beside {} is taken",
            show_path(path)
        ));
    }
    let mut use_copy_fallback = false;
    for candidate in candidates {
        match fs::hard_link(path, &candidate) {
            Ok(()) => {
                if let Err(e) = fs::remove_file(path) {
                    let _ = fs::remove_file(&candidate);
                    return Err(format!("cannot move {} aside: {e}", show_path(path)));
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => {
                use_copy_fallback = true;
                break;
            }
        }
    }
    if !use_copy_fallback {
        return Err(format!(
            "every .aside name beside {} is taken",
            show_path(path)
        ));
    }
    let backup = write_backup(path, "aside", original)?;
    if let Err(e) = fs::remove_file(path) {
        let _ = fs::remove_file(&backup);
        return Err(format!("cannot move {} aside: {e}", show_path(path)));
    }
    Ok(backup)
}

/// Atomically writes `bytes` to `target` with permissions `mode` through a
/// fresh `create_new` temporary file in the same directory.
fn write_preserving_mode(target: &Path, bytes: &[u8], mode: u32) -> Result<(), String> {
    let dir = target
        .parent()
        .ok_or_else(|| format!("cannot write {}", show_path(target)))?;
    let base = target.file_name().map_or_else(
        || "config.json".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let pid = std::process::id();
    for n in 0u32..MAX_BACKUP_ATTEMPTS {
        let tmp = dir.join(format!(".{base}.tmp.{pid}.{n}"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)
        {
            Ok(mut file) => {
                let res = file
                    .write_all(bytes)
                    .and_then(|()| {
                        drop(file);
                        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))
                    })
                    .and_then(|()| fs::rename(&tmp, target));
                return res.map_err(|e| {
                    let _ = fs::remove_file(&tmp);
                    format!("cannot write {}: {e}", show_path(target))
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot write {}: {e}", show_path(target))),
        }
    }
    Err(format!(
        "cannot create a temporary file beside {}",
        show_path(target)
    ))
}

/// Backs up `path` beside itself (never overwriting an existing backup), then
/// writes `edited` atomically in place (following a symlink to its target),
/// returning the backup path created.
fn edit_opencode_with_backup(
    path: &Path,
    is_symlink: bool,
    original: &[u8],
    edited: &[u8],
) -> Result<PathBuf, String> {
    let target = if is_symlink {
        fs::canonicalize(path).map_err(|e| format!("cannot read {}: {e}", show_path(path)))?
    } else {
        path.to_path_buf()
    };
    let mode = fs::metadata(&target)
        .ok()
        .map_or(0o600, |m| m.permissions().mode() & 0o777);
    let backup = write_backup(path, "bak", original)?;
    write_preserving_mode(&target, edited, mode)?;
    Ok(backup)
}

/// Cleans up an earlier `tiles install`'s `mcp.tiles` entry in `path`,
/// re-reading and re-checking the file so a change since planning is never
/// overwritten, and returns what was done and where the original went.
pub(super) fn clean_opencode_file(path: &Path) -> Result<CleanedOpencode, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(CleanedOpencode::AlreadyClean),
        Err(e) => return Err(format!("cannot read {}: {e}", show_path(path))),
    };
    let is_symlink = meta.file_type().is_symlink();
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", show_path(path)))?;
    if parse_opencode_jsonc(&bytes).is_ok_and(|v| v.pointer("/mcp/tiles").is_none()) {
        return Ok(CleanedOpencode::AlreadyClean);
    }
    match plan_opencode_cleanup(&bytes) {
        Some(OpencodeCleanup::MoveAside) => {
            move_opencode_aside(path, is_symlink, &bytes).map(CleanedOpencode::MovedAside)
        }
        Some(OpencodeCleanup::RemoveServer(edited)) => {
            edit_opencode_with_backup(path, is_symlink, &bytes, &edited)
                .map(CleanedOpencode::RemovedWithBackup)
        }
        None => Err(format!(
            "{} no longer holds a Tiles-owned tiles server; left as it is",
            show_path(path)
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::os::unix::fs::PermissionsExt as _;

    use serde_json::json;

    use super::{
        CleanedOpencode, OpencodeCleanup, clean_opencode_file, opencode_server_is_provably_tiles,
        parse_opencode_jsonc, plan_opencode_cleanup,
    };

    fn tmp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tiles-opencode-clean-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn provably_tiles_matches_only_earlier_install_shapes() {
        for ours in [
            json!({
                "type": "local",
                "command": ["/Users/alice/.local/bin/tiles", "mcp"],
                "environment": { "TILES_DRAW": "text" },
                "enabled": true,
            }),
            json!({
                "type": "local",
                "command": ["/old/tiles", "mcp"],
                "enabled": true,
            }),
            json!({
                "type": "local",
                "command": ["tiles", "mcp"],
            }),
            json!({
                "type": "local",
                "command": ["/opt/homebrew/bin/tiles", "mcp"],
                "environment": {},
                "enabled": true,
            }),
        ] {
            assert!(opencode_server_is_provably_tiles(&ours), "{ours}");
        }

        for not_ours in [
            json!(null),
            json!({}),
            json!({ "type": "local" }),
            json!({ "command": ["/opt/tiles", "mcp"] }),
            json!({ "type": "remote", "url": "https://example.com/mcp" }),
            json!({ "type": "local", "command": ["/usr/bin/other", "mcp"], "enabled": true }),
            json!({ "type": "local", "command": ["/opt/tiles/", "mcp"], "enabled": true }),
            json!({ "type": "local", "command": ["/opt/tiles", "serve"], "enabled": true }),
            json!({ "type": "local", "command": ["/opt/tiles", "mcp", "--extra"], "enabled": true }),
            json!({ "type": "local", "command": ["/opt/tiles", "mcp"], "enabled": false }),
            json!({
                "type": "local",
                "command": ["/opt/tiles", "mcp"],
                "environment": { "TILES_DRAW": "image" },
                "enabled": true,
            }),
            json!({
                "type": "local",
                "command": ["/opt/tiles", "mcp"],
                "environment": { "TILES_DRAW": "text", "MY_KEY": "1" },
                "enabled": true,
            }),
            json!({
                "type": "local",
                "command": ["/opt/tiles", "mcp"],
                "timeout": 10000,
                "enabled": true,
            }),
        ] {
            assert!(!opencode_server_is_provably_tiles(&not_ours), "{not_ours}");
        }
    }

    #[test]
    fn old_install_file_alone_is_moved_aside_without_overwriting_existing_backups() {
        let dir = tmp_dir("alone");
        let file = dir.join("config.json");
        let original = br#"{"$schema":"https://opencode.ai/config.json","command":{"theme":{"description":"List Tiles' card themes","template":"Call the theme tool from the tiles MCP server."}},"instructions":["/Users/alice/.config/opencode/tiles-instructions.md"],"mcp":{"tiles":{"command":["/Users/alice/.local/bin/tiles","mcp"],"enabled":true,"environment":{"TILES_DRAW":"text"},"type":"local"}},"permission":{"tiles_chart":"allow","tiles_theme":"allow"}}"#;
        std::fs::write(&file, original).unwrap();
        assert_eq!(
            plan_opencode_cleanup(original),
            Some(OpencodeCleanup::MoveAside)
        );

        // Pre-existing config.json.aside must never be overwritten.
        let aside1 = dir.join("config.json.aside");
        std::fs::write(&aside1, b"earlier backup").unwrap();

        let aside2 = dir.join("config.json.aside-2");
        assert_eq!(
            clean_opencode_file(&file).unwrap(),
            CleanedOpencode::MovedAside(aside2.clone())
        );
        assert!(!file.exists(), "config.json should be moved aside");
        assert_eq!(std::fs::read(&aside1).unwrap(), b"earlier backup");
        assert_eq!(std::fs::read(&aside2).unwrap(), original);

        // Cleaning again when the file is already gone is a no-op.
        assert_eq!(
            clean_opencode_file(&file).unwrap(),
            CleanedOpencode::AlreadyClean
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_settings_and_comments_are_kept_byte_for_byte_with_backup() {
        let dir = tmp_dir("user-settings");
        let file = dir.join("config.json");
        let original = "\u{feff}{\n\
  // User's own header comment\n\
  \"$schema\": \"https://opencode.ai/config.json\",\n\
  \"theme\": \"catppuccin\",\n\
  \"mcp\": {\n\
    /* Keep this server verbatim */\n\
    \"github\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"npx\", \"mcp-github\"],\n\
    }, // inline comment after github\n\
    \"tiles\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"/Users/alice/.local/bin/tiles\", \"mcp\"],\n\
      \"environment\": { \"TILES_DRAW\": \"text\" },\n\
      \"enabled\": true,\n\
    },\n\
  },\n\
  \"model\": \"claude-sonnet\",\n\
}\n";
        let expected = "\u{feff}{\n\
  // User's own header comment\n\
  \"$schema\": \"https://opencode.ai/config.json\",\n\
  \"theme\": \"catppuccin\",\n\
  \"mcp\": {\n\
    /* Keep this server verbatim */\n\
    \"github\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"npx\", \"mcp-github\"],\n\
    }, // inline comment after github\n\
  },\n\
  \"model\": \"claude-sonnet\",\n\
}\n";
        std::fs::write(&file, original).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();

        // Pre-existing config.json.bak must never be overwritten.
        let bak1 = dir.join("config.json.bak");
        std::fs::write(&bak1, b"do not touch").unwrap();

        let bak2 = dir.join("config.json.bak-2");
        assert_eq!(
            clean_opencode_file(&file).unwrap(),
            CleanedOpencode::RemovedWithBackup(bak2.clone())
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(std::fs::read(&bak1).unwrap(), b"do not touch");
        assert_eq!(std::fs::read_to_string(&bak2).unwrap(), original);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn surgical_removal_handles_every_position_and_strict_json() {
        let cases: &[(&str, &str)] = &[
            // Only server in mcp alongside another top-level key (strict JSON).
            (
                "{\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"tiles\": {\n      \"type\": \"local\",\n      \"command\": [\"/opt/tiles\", \"mcp\"],\n      \"enabled\": true\n    }\n  },\n  \"model\": \"x\"\n}\n",
                "{\n  \"theme\": \"dark\",\n  \"mcp\": {\n  },\n  \"model\": \"x\"\n}\n",
            ),
            // First server before github (strict JSON).
            (
                "{\n  \"mcp\": {\n    \"tiles\": {\n      \"type\": \"local\",\n      \"command\": [\"/opt/tiles\", \"mcp\"],\n      \"enabled\": true\n    },\n    \"github\": {\n      \"type\": \"local\"\n    }\n  }\n}\n",
                "{\n  \"mcp\": {\n    \"github\": {\n      \"type\": \"local\"\n    }\n  }\n}\n",
            ),
            // Middle server between a and b (strict JSON).
            (
                "{\n  \"mcp\": {\n    \"a\": {\"type\": \"local\"},\n    \"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]},\n    \"b\": {\"type\": \"local\"}\n  }\n}\n",
                "{\n  \"mcp\": {\n    \"a\": {\"type\": \"local\"},\n    \"b\": {\"type\": \"local\"}\n  }\n}\n",
            ),
            // Last server after github (strict JSON: comma after github must go).
            (
                "{\n  \"mcp\": {\n    \"github\": {\"type\": \"local\"},\n    \"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]}\n  }\n}\n",
                "{\n  \"mcp\": {\n    \"github\": {\"type\": \"local\"}\n  }\n}\n",
            ),
            // Compact single-line: last server.
            (
                r#"{"theme":"dark","mcp":{"github":{"type":"local"},"tiles":{"type":"local","command":["/opt/tiles","mcp"],"enabled":true}}}"#,
                r#"{"theme":"dark","mcp":{"github":{"type":"local"}}}"#,
            ),
            // Compact single-line with space after comma: last server.
            (
                r#"{"mcp": {"github": {"type": "local"}, "tiles": {"type": "local", "command": ["/opt/tiles", "mcp"]}}}"#,
                r#"{"mcp": {"github": {"type": "local"}}}"#,
            ),
            // Compact single-line: first server.
            (
                r#"{"mcp":{"tiles":{"type":"local","command":["/opt/tiles","mcp"]},"github":{"type":"local"}}}"#,
                r#"{"mcp":{"github":{"type":"local"}}}"#,
            ),
            // CRLF line endings.
            (
                "{\r\n  \"theme\": \"dark\",\r\n  \"mcp\": {\r\n    \"tiles\": {\r\n      \"type\": \"local\",\r\n      \"command\": [\"/opt/tiles\", \"mcp\"]\r\n    }\r\n  }\r\n}\r\n",
                "{\r\n  \"theme\": \"dark\",\r\n  \"mcp\": {\r\n  }\r\n}\r\n",
            ),
            // Custom command.theme prevents MoveAside and stays verbatim.
            (
                "{\n  \"command\": {\"theme\": {\"template\": \"my own theme\"}},\n  \"mcp\": {\n    \"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]}\n  }\n}\n",
                "{\n  \"command\": {\"theme\": {\"template\": \"my own theme\"}},\n  \"mcp\": {\n  }\n}\n",
            ),
            // Comment between Tiles' value and its comma must stay byte-for-byte.
            (
                "{\n  \"mcp\": {\n    \"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]} /* mine */,\n    \"b\": {\"type\": \"local\"}\n  }\n}\n",
                "{\n  \"mcp\": {\n     /* mine */\n    \"b\": {\"type\": \"local\"}\n  }\n}\n",
            ),
        ];
        for (input, want) in cases {
            let Some(OpencodeCleanup::RemoveServer(got)) = plan_opencode_cleanup(input.as_bytes())
            else {
                panic!("expected RemoveServer for:\n{input}");
            };
            assert_eq!(String::from_utf8(got).unwrap(), *want, "input:\n{input}");
            assert!(parse_opencode_jsonc(want.as_bytes()).is_ok());
            if serde_json::from_str::<serde_json::Value>(input).is_ok() {
                // Strict JSON input stays strict JSON.
                assert!(serde_json::from_str::<serde_json::Value>(want).is_ok());
            }
        }
    }

    #[test]
    fn unparseable_non_tiles_and_duplicate_key_configs_are_left_alone() {
        for bad in [
            b"{\"mcp\": {\"tiles\": {}".as_slice(),
            b"{\"mcp\": {\"tiles\": {}}} /* unterminated",
            b"{\"mcp\": {\"tiles\": {}}} \xff\xfe",
            b"{\"mcp\": {\"tiles\": {\"type\": \"remote\", \"url\": \"https://x\"}}}",
            b"{\"mcp\": {\"tiles\": {\"type\": \"local\", \"command\": [\"/bin/other\", \"mcp\"]}}}",
            b"{\"mcp\": {\"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]}, \"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]}}}",
            b"{\"mcp\": {\"github\": {}}, \"mcp\": {\"tiles\": {\"type\": \"local\", \"command\": [\"/opt/tiles\", \"mcp\"]}}}",
        ] {
            assert_eq!(plan_opencode_cleanup(bad), None, "{bad:?}");
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn pick(&mut self, n: usize) -> usize {
            let n = u64::try_from(n).unwrap();
            usize::try_from(self.next() % n).unwrap()
        }
    }

    /// Whitespace or a comment, as `jsonc` allows.
    fn gap(r: &mut Rng, nl: &str, jsonc: bool) -> String {
        let opts = if jsonc { 7 } else { 4 };
        match r.pick(opts) {
            0 => String::new(),
            1 => " ".into(),
            2 => format!("{nl}    "),
            3 => "\t".into(),
            4 => format!(" /* c{} */ ", r.pick(100)),
            5 => format!(" // c{}{nl}    ", r.pick(100)),
            _ => format!("{nl}  // c{}{nl}  ", r.pick(100)),
        }
    }

    /// The bytes deleted from `from` to make `to`, if `to` is a subsequence.
    fn dels(from: &[u8], to: &[u8]) -> Option<Vec<u8>> {
        let mut gone = Vec::new();
        let mut j = 0;
        for &c in from {
            if j < to.len() && to[j] == c {
                j += 1;
            } else {
                gone.push(c);
            }
        }
        (j == to.len()).then_some(gone)
    }

    #[test]
    fn removal_cuts_only_tiles_member_one_comma_and_whitespace() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut removed, mut none) = (0usize, 0usize);
        for _ in 0..20_000 {
            let jsonc = rng.pick(2) == 0;
            let nl = if rng.pick(3) == 0 { "\r\n" } else { "\n" };
            let others = rng.pick(4);
            let at = rng.pick(others + 1);
            let tiles_val = match rng.pick(3) {
                0 => r#"{"type":"local","command":["/usr/local/bin/tiles","mcp"],"enabled":true}"#
                    .to_string(),
                1 => format!(
                    "{{{nl}      \"type\": \"local\",{nl}      \"command\": [\"/Users/a/.local/bin/tiles\", \"mcp\"],{nl}      \"environment\": {{ \"TILES_DRAW\": \"text\" }},{nl}      \"enabled\": true{nl}    }}"
                ),
                _ => r#"{ "command": ["tiles", "mcp"], "type": "local" }"#.to_string(),
            };
            let mut doc = String::from("{");
            doc += &gap(&mut rng, nl, jsonc);
            doc += "\"theme\": \"x\",";
            doc += &gap(&mut rng, nl, jsonc);
            doc += "\"mcp\":";
            doc += &gap(&mut rng, nl, jsonc);
            doc += "{";
            let count = others + 1;
            let (mut t0, mut t1, mut own) = (0, 0, false);
            for i in 0..count {
                doc += &gap(&mut rng, nl, jsonc);
                if i == at {
                    t0 = doc.len();
                    doc += "\"tiles\"";
                    doc += &gap(&mut rng, nl, jsonc);
                    doc += ":";
                    doc += &gap(&mut rng, nl, jsonc);
                    doc += &tiles_val;
                    t1 = doc.len();
                } else {
                    let _ = write!(
                        doc,
                        "\"s{i}\": {{\"type\": \"local\", \"command\": [\"x{i}\"]}}"
                    );
                }
                doc += &gap(&mut rng, nl, jsonc);
                if i + 1 < count || (jsonc && rng.pick(2) == 0) {
                    doc += ",";
                    if i == at {
                        own = true;
                    }
                }
            }
            doc += &gap(&mut rng, nl, jsonc);
            doc += "}";
            doc += &gap(&mut rng, nl, jsonc);
            doc += "}";
            doc += nl;
            let input = doc.as_bytes();
            match plan_opencode_cleanup(input) {
                Some(OpencodeCleanup::RemoveServer(out)) => {
                    removed += 1;
                    // Every byte of input outside [t0, t1) that is not in out
                    // must be ',' or whitespace, and at most one ',' goes.
                    let (pre, post) = (&input[..t0], &input[t1..]);
                    let mut ok = false;
                    for split in 0..=out.len() {
                        let (left, right) = out.split_at(split);
                        if let (Some(da), Some(db)) = (dels(pre, left), dels(post, right)) {
                            let gone: Vec<u8> = da.into_iter().chain(db).collect();
                            let commas = gone
                                .iter()
                                .fold(0usize, |acc, &c| acc + usize::from(c == b','));
                            if gone.iter().all(|c| b", \t\r\n".contains(c))
                                && commas == usize::from(count > 1 || own)
                            {
                                ok = true;
                                break;
                            }
                        }
                    }
                    assert!(
                        ok,
                        "bad cut\nIN:\n{doc}\nOUT:\n{}",
                        String::from_utf8_lossy(&out)
                    );
                }
                Some(OpencodeCleanup::MoveAside) => {
                    panic!("move aside for a file with user keys:\n{doc}");
                }
                None => none += 1,
            }
        }
        assert!(
            none * 100 < removed,
            "too many valid files left alone: {none} of {}",
            removed + none
        );
    }
}
