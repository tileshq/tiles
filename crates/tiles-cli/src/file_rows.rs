//! Rows from a file inside the working folder (ADR-170): `data.file`.
//!
//! The working folder is this process's current directory, the folder the
//! coding tool started Tiles in. A path names a file in it, relative or
//! absolute. Tiles resolves the path, symlinks and all, and refuses one
//! that ends outside the folder or whose resolved name has another
//! extension than the path named; then it opens the resolved path one
//! component at a time from the folder, following no symlink, so a
//! component swapped for a symlink after the check is refused, not
//! followed. Before it opens the file it refuses anything but a regular
//! file (a folder, a FIFO, a device, a socket) by a look that opens
//! nothing, and after it checks the file it opened is the one it looked
//! at. It reads at most [`MAX_FILE_BYTES`] and runs no command. A refusal
//! names the key and the fix, never the path, the folder or a value.

use std::ffi::OsStr;
use std::io::Read as _;
use std::os::fd::OwnedFd;
use std::path::{Component, Path};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat};
use tiles_intent::source::{
    DataError, FileFormat, FileSource, MAX_FILE_BYTES, Table, read_rows, too_big,
};
use tiles_mcp::card::Fetched;

/// The name a chart result gives the rows' origin: "The rows came from a
/// local file, so the values on the card stay on this machine".
pub const ORIGIN: &str = "a local file";

/// The key a refusal of the path names.
const PATH_KEY: &str = "data.file.path";

/// The rows `source` names, read from the working folder.
///
/// # Errors
///
/// The refusal, one line naming the key and the fix.
pub fn fetch(source: &FileSource) -> Result<Fetched, String> {
    let root = std::env::current_dir().map_err(|_| unreadable_folder().to_string())?;
    let table = read_in(&root, source).map_err(|e| e.to_string())?;
    Ok(Fetched {
        table,
        origin: ORIGIN.to_string(),
        notes: Vec::new(),
        label: None,
    })
}

fn unreadable_folder() -> DataError {
    DataError::new(
        PATH_KEY,
        "cannot be read because the working folder cannot be read",
        "start the coding tool in a folder you can read",
    )
}

fn outside() -> DataError {
    DataError::new(
        PATH_KEY,
        "is outside the working folder, or a symlink leads out of it",
        "copy the file into the working folder and name it there",
    )
}

fn changed() -> DataError {
    DataError::new(
        PATH_KEY,
        "changed while Tiles opened it",
        "leave the file in place, then ask for the chart again",
    )
}

/// The rows of `source`'s file in folder `root`.
///
/// # Errors
///
/// The refusal: the path's text, a file outside `root`, not a regular
/// file, over the size limit, changed while opened, or rows that break a
/// rule.
pub fn read_in(root: &Path, source: &FileSource) -> Result<Table, DataError> {
    let format = source.validate()?;
    let root = std::fs::canonicalize(root).map_err(|_| unreadable_folder())?;
    let named = Path::new(&source.path);
    let wanted = if named.is_absolute() {
        named.to_path_buf()
    } else {
        root.join(named)
    };
    let resolved = std::fs::canonicalize(&wanted).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => DataError::new(
            PATH_KEY,
            "names no file in the working folder",
            "write the rows to a file there first, then name it relative to the working folder",
        ),
        std::io::ErrorKind::PermissionDenied => DataError::new(
            PATH_KEY,
            "cannot be read: permission denied",
            "name a file you can read",
        ),
        _ => DataError::new(
            PATH_KEY,
            "cannot be resolved to a file",
            "name a regular file inside the working folder",
        ),
    })?;
    let inside = resolved.strip_prefix(&root).map_err(|_| outside())?;
    if resolved
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(FileFormat::of)
        != Some(format)
    {
        return Err(DataError::new(
            PATH_KEY,
            "is a symlink to a file whose extension says another format or none",
            "name the rows file itself, a .csv, .json or .jsonl file",
        ));
    }
    let parts = components(inside)?;
    let bytes = read_beneath(&root, &parts)?;
    read_rows(&bytes, format)
}

/// The names `inside` is made of, each a plain name: a resolved path holds
/// no `.` or `..`.
fn components(inside: &Path) -> Result<Vec<&OsStr>, DataError> {
    let parts: Vec<&OsStr> = inside
        .components()
        .map(|c| match c {
            Component::Normal(name) => Ok(name),
            _ => Err(outside()),
        })
        .collect::<Result<_, _>>()?;
    if parts.is_empty() {
        return Err(not_a_file(FileType::Directory));
    }
    Ok(parts)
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
    Some(DataError::new(PATH_KEY, what, fix))
}

fn not_a_file(kind: FileType) -> DataError {
    kind_refusal(kind).unwrap_or_else(changed)
}

/// Whether two looks saw the same file.
fn same_file(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

/// The bytes of the regular file at `parts` beneath folder `root`, opened
/// one component at a time with no symlink followed.
fn read_beneath(root: &Path, parts: &[&OsStr]) -> Result<Vec<u8>, DataError> {
    let directory = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let mut dir: OwnedFd =
        rustix::fs::open(root, directory, Mode::empty()).map_err(|_| unreadable_folder())?;
    let (name, folders) = parts.split_last().ok_or_else(changed)?;
    for folder in folders {
        dir = rustix::fs::openat(&dir, *folder, directory | OFlags::NOFOLLOW, Mode::empty())
            .map_err(|e| match e {
                rustix::io::Errno::ACCESS => DataError::new(
                    PATH_KEY,
                    "cannot be read: permission denied",
                    "name a file you can read",
                ),
                _ => changed(),
            })?;
    }
    // A look that opens nothing: a FIFO or a device is refused before any
    // open could block on it or wake it.
    let seen = rustix::fs::statat(&dir, *name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| changed())?;
    if let Some(refusal) = kind_refusal(FileType::from_raw_mode(seen.st_mode)) {
        return Err(refusal);
    }
    check_size(&seen)?;
    let file = rustix::fs::openat(
        &dir,
        *name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| match e {
        rustix::io::Errno::ACCESS => DataError::new(
            PATH_KEY,
            "cannot be read: permission denied",
            "name a file you can read",
        ),
        _ => changed(),
    })?;
    let opened = rustix::fs::fstat(&file).map_err(|_| changed())?;
    if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
        || !same_file(&seen, &opened)
    {
        return Err(changed());
    }
    check_size(&opened)?;
    let mut bytes = Vec::new();
    std::fs::File::from(file)
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            DataError::new(
                PATH_KEY,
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
