//! Rows from a file inside the working folder (ADR-170): `data.file`.
//!
//! The working folder is this process's current directory, the folder the
//! coding tool started Tiles in; Tiles reads no file when that folder is
//! the home folder, a folder that holds it, or `/`, nor when `HOME` is unset,
//! empty or names no folder, as then it cannot tell. A path names a file in
//! it, relative or absolute. Tiles first refuses, by the path's text alone,
//! one that names a place outside the folder. Then it walks the path from
//! the folder one component at a time, as the kernel would, but itself:
//! each folder is opened with no symlink followed, and a symlink is read
//! and its target walked in its place. The walk never leaves the folder: a
//! `..` that would climb above it, or a symlink whose target is an absolute
//! path elsewhere, is refused as outside before anything there is looked
//! at, so nothing outside is stat'ed, read or opened, and whether a file
//! out there exists never shows. A component whose name starts with a dot
//! (`.env`, `.ssh`) is refused. The file the walk ends on must carry the
//! extension the path named. Before it opens the file Tiles refuses
//! anything but a regular file (a folder, a FIFO, a device, a socket) by a
//! look that opens nothing, and after it checks the file it opened is the
//! one it looked at. It reads at most [`MAX_FILE_BYTES`] and runs no
//! command. A refusal names the key and the fix, never the path, the folder
//! or a value.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat};
use tiles_intent::IntentError;
use tiles_intent::source::{
    DataError, FileFormat, FileSource, MAX_FILE_BYTES, Table, read_rows, too_big,
};
use tiles_mcp::card::Fetched;

/// The name a chart result gives the rows' origin: "The rows came from a
/// local file, so the values on the card stay on this machine".
pub const ORIGIN: &str = "a local file";

/// The key a refusal of the path names.
const PATH_KEY: &str = "data.file.path";

/// The most symlinks one path may pass through, the kernel's own limit.
const MAX_LINKS: usize = 40;

/// How a folder on the way is opened: following no symlink, and on Linux
/// only as a place to look from (`O_PATH`), which needs no read permission.
#[cfg(any(target_os = "linux", target_os = "android"))]
const FOLDER: OFlags = OFlags::PATH
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// The rows `source` names, read from the working folder.
///
/// # Errors
///
/// The refusal, one line naming the key and the fix, in the shape every
/// other refusal of a chart call has (`key: problem; fix`).
pub fn fetch(source: &FileSource) -> Result<Fetched, String> {
    let shaped = |e: DataError| IntentError::new(e.key(), e.problem(), e.fix()).to_string();
    let root = std::env::current_dir().map_err(|_| shaped(unreadable_folder()))?;
    let table = read_in(&root, source).map_err(shaped)?;
    Ok(Fetched {
        table,
        origin: ORIGIN.to_string(),
        notes: Vec::new(),
        label: None,
    })
}

fn refusal(problem: &str, fix: &str) -> DataError {
    DataError::new(PATH_KEY, problem, fix)
}

fn unreadable_folder() -> DataError {
    refusal(
        "cannot be read because the working folder cannot be read",
        "start the coding tool in a folder you can read",
    )
}

fn outside() -> DataError {
    refusal(
        "is outside the working folder, or a symlink leads out of it",
        "copy the file into the working folder and name it there",
    )
}

fn changed() -> DataError {
    refusal(
        "changed while Tiles opened it",
        "leave the file in place, then ask for the chart again",
    )
}

fn no_file() -> DataError {
    refusal(
        "names no file in the working folder",
        "write the rows to a file there first, then name it relative to the working folder",
    )
}

fn denied() -> DataError {
    refusal(
        "cannot be read: permission denied",
        "name a file you can read",
    )
}

fn cannot_resolve() -> DataError {
    refusal(
        "cannot be resolved to a file",
        "name a regular file inside the working folder",
    )
}

fn hidden() -> DataError {
    refusal(
        "has a part whose name starts with a dot, and hidden files and folders are not read",
        "write the rows to a file whose path has no part starting with a dot",
    )
}

fn no_home() -> DataError {
    refusal(
        "is not read while the home folder is unknown: HOME is unset, empty or names no folder",
        "set HOME to your home folder, then start the coding tool in the project's folder",
    )
}

fn too_wide() -> DataError {
    refusal(
        "is not read while the working folder is the home folder, a folder that holds it, or the file system's root",
        "start the coding tool in the project's folder",
    )
}

/// The rows of `source`'s file in folder `root`.
///
/// # Errors
///
/// The refusal: the path's text, no home folder, the folder is or holds
/// home, or is `/`, a file outside `root`, a hidden part, not a regular
/// file, over the size limit, changed while opened, or rows that break a
/// rule.
pub fn read_in(root: &Path, source: &FileSource) -> Result<Table, DataError> {
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    read_from(root, home.as_deref(), source)
}

/// [`read_in`] with the home folder given, so a test can name one; `None`
/// is a `HOME` unset or empty.
fn read_from(given: &Path, home: Option<&Path>, source: &FileSource) -> Result<Table, DataError> {
    let format = source.validate()?;
    let root = std::fs::canonicalize(given).map_err(|_| unreadable_folder())?;
    // With no home folder to compare, the working folder might be or hold
    // it, so nothing is read.
    let home = home
        .and_then(|home| std::fs::canonicalize(home).ok())
        .ok_or_else(no_home)?;
    if home.starts_with(&root) || root.parent().is_none() {
        return Err(too_wide());
    }
    // The outside case is decided by the path's text before anything is
    // looked at.
    let rest = beneath(given, &root, Path::new(&source.path)).ok_or_else(outside)?;
    let leaf = walk(given, &root, rest)?;
    if leaf.name.to_str().and_then(FileFormat::of) != Some(format) {
        return Err(refusal(
            "is a symlink to a file whose extension says another format or none",
            "name the rows file itself, a .csv, .json or .jsonl file",
        ));
    }
    let bytes = read_leaf(&leaf)?;
    read_rows(&bytes, format)
}

/// The part of `named` beneath folder `root` (resolved; `given` is the same
/// folder as named), by its text alone: nothing is looked at. `None` when it
/// is outside: an absolute path that does not start with the folder, or a
/// `..` that climbs above it.
fn beneath<'a>(given: &Path, root: &Path, named: &'a Path) -> Option<&'a Path> {
    let rest = if named.is_absolute() {
        named
            .strip_prefix(root)
            .or_else(|_| named.strip_prefix(given))
            .ok()?
    } else {
        named
    };
    let mut depth = 0_usize;
    for part in rest.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => depth = depth.checked_sub(1)?,
            Component::Normal(_) => depth += 1,
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(rest)
}

/// The names `path` is made of, `..` kept as a name, `.` dropped.
fn parts(path: &Path) -> Vec<OsString> {
    path.components()
        .filter_map(|part| match part {
            Component::ParentDir => Some(OsString::from("..")),
            Component::Normal(name) => Some(name.to_os_string()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => None,
        })
        .collect()
}

/// Where a walk ended: the folder it ended in, the last name, and the look
/// at that name, which opened nothing.
struct Leaf {
    folder: OwnedFd,
    name: OsString,
    seen: Stat,
}

/// Walks `rest` from folder `root` (`given` is the same folder as named),
/// as the kernel would resolve it but never leaving the folder: each folder
/// on the way is opened with no symlink followed, a symlink is read and its
/// target walked in its place, a `..` steps back to the folder the walk came
/// from, and both a `..` above the folder and a symlink to an absolute path
/// elsewhere are refused as outside before anything there is looked at.
fn walk(given: &Path, root: &Path, rest: &Path) -> Result<Leaf, DataError> {
    let first = rustix::fs::open(root, FOLDER, Mode::empty()).map_err(|_| unreadable_folder())?;
    // The folders the walk has entered, the working folder first.
    let mut folders = vec![first];
    let mut queue: VecDeque<OsString> = parts(rest).into();
    let mut links = 0;
    while let Some(name) = queue.pop_front() {
        if name == ".." {
            if folders.len() == 1 {
                return Err(outside());
            }
            folders.pop();
            continue;
        }
        if name.as_bytes().first() == Some(&b'.') {
            return Err(hidden());
        }
        let folder = folders.last().ok_or_else(changed)?;
        let seen =
            rustix::fs::statat(folder, &name, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| match e {
                rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR => no_file(),
                rustix::io::Errno::ACCESS => denied(),
                _ => cannot_resolve(),
            })?;
        match FileType::from_raw_mode(seen.st_mode) {
            FileType::Symlink => {
                links += 1;
                if links > MAX_LINKS {
                    return Err(cannot_resolve());
                }
                let target =
                    rustix::fs::readlinkat(folder, &name, Vec::new()).map_err(|_| changed())?;
                let target = Path::new(OsStr::from_bytes(target.as_bytes()));
                let next = if target.is_absolute() {
                    folders.truncate(1);
                    target
                        .strip_prefix(root)
                        .or_else(|_| target.strip_prefix(given))
                        .map_err(|_| outside())?
                } else {
                    target
                };
                for part in parts(next).into_iter().rev() {
                    queue.push_front(part);
                }
            }
            FileType::Directory if !queue.is_empty() => {
                let next = open_folder(folder, &name, &seen)?;
                folders.push(next);
            }
            _ if queue.is_empty() => {
                let folder = folders.pop().ok_or_else(changed)?;
                return Ok(Leaf { folder, name, seen });
            }
            // A file where the path goes on as if it were a folder.
            _ => return Err(no_file()),
        }
    }
    // The path ended on a folder, such as `sub/..`.
    Err(not_a_file(FileType::Directory))
}

/// Folder `name` in `folder`, opened with no symlink followed, checked to be
/// the folder `seen` looked at.
fn open_folder(folder: &OwnedFd, name: &OsStr, seen: &Stat) -> Result<OwnedFd, DataError> {
    let next = rustix::fs::openat(folder, name, FOLDER, Mode::empty()).map_err(|e| match e {
        rustix::io::Errno::ACCESS => denied(),
        _ => changed(),
    })?;
    let opened = rustix::fs::fstat(&next).map_err(|_| changed())?;
    if !same_file(seen, &opened) {
        return Err(changed());
    }
    Ok(next)
}

/// The refusal of a path whose last component is of `kind`, `None` for a
/// regular file.
fn kind_refusal(kind: FileType) -> Option<DataError> {
    let (what, fix) = match kind {
        FileType::RegularFile => return None,
        FileType::Directory => ("is a folder", "name a file inside it"),
        FileType::Fifo => (
            "is a named pipe (FIFO), not a regular file",
            "write the rows to a regular file and name it",
        ),
        FileType::CharacterDevice | FileType::BlockDevice => (
            "is a device, not a regular file",
            "write the rows to a regular file and name it",
        ),
        FileType::Socket => (
            "is a socket, not a regular file",
            "write the rows to a regular file and name it",
        ),
        FileType::Symlink => return Some(changed()),
        FileType::Unknown => (
            "is not a regular file",
            "write the rows to a regular file and name it",
        ),
    };
    Some(refusal(what, fix))
}

fn not_a_file(kind: FileType) -> DataError {
    kind_refusal(kind).unwrap_or_else(changed)
}

/// Whether two looks saw the same file.
fn same_file(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

/// The bytes of the regular file the walk ended on: its kind and size are
/// judged by the look that opened nothing, then it is opened with no
/// symlink followed and read up to the limit.
fn read_leaf(leaf: &Leaf) -> Result<Vec<u8>, DataError> {
    // A FIFO or a device is refused before any open could block on it or
    // wake it, and an oversized file before a byte of it is read.
    if let Some(refused) = kind_refusal(FileType::from_raw_mode(leaf.seen.st_mode)) {
        return Err(refused);
    }
    check_size(&leaf.seen)?;
    let file = rustix::fs::openat(
        &leaf.folder,
        &leaf.name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| match e {
        rustix::io::Errno::ACCESS => denied(),
        _ => changed(),
    })?;
    let opened = rustix::fs::fstat(&file).map_err(|_| changed())?;
    // Defence in depth: the open follows no symlink from the folder the look
    // came from, so only a rename within that folder between the two can
    // put another file here; this keeps the file read the one whose kind and
    // size were judged.
    if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
        || !same_file(&leaf.seen, &opened)
    {
        return Err(changed());
    }
    check_size(&opened)?;
    read_capped(std::fs::File::from(file))
}

/// Everything `reader` holds, refused once it passes [`MAX_FILE_BYTES`]: the
/// read stops one byte past the limit, so a file that grows is never read
/// whole.
fn read_capped(reader: impl Read) -> Result<Vec<u8>, DataError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            refusal(
                "could not be read to its end",
                "check the file can be read, then ask for the chart again",
            )
        })?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_big(bytes.len()));
    }
    Ok(bytes)
}

fn check_size(stat: &Stat) -> Result<(), DataError> {
    let size = usize::try_from(stat.st_size).unwrap_or(usize::MAX);
    if size > MAX_FILE_BYTES {
        return Err(too_big(size));
    }
    Ok(())
}

/// A folder of its own for one test, removed when dropped.
#[cfg(test)]
pub(crate) struct Scratch(pub(crate) std::path::PathBuf);

#[cfg(test)]
impl Scratch {
    pub(crate) fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tiles-file-rows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

#[cfg(test)]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests;
