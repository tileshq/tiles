//! Every refusal of a file source's path (ADR-170): outside the working
//! folder, a symlink out of it, a hidden part, the home folder, a folder
//! holding it or `/` as the working folder, no home folder known, a
//! folder, a FIFO, a socket, a device, a missing file, an oversized one, a
//! symlink loop or a chain past 40 links, and a component swapped after it
//! was looked at. None names the path or the folder.

use std::ffi::OsStr;
use std::io::Read as _;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;

use rustix::fs::{AtFlags, FileType, Mode};
use tiles_intent::source::{FileSource, MAX_FILE_BYTES};

use super::{
    FOLDER, Leaf, Scratch, beneath, kind_refusal, open_folder, read_capped, read_from, read_in,
    read_leaf,
};

const ROWS: &str = "week,signups\nW1,412\nW2,380\n";

fn source(path: &str) -> FileSource {
    FileSource { path: path.into() }
}

/// The refusal of `path` read in `root`, checked to name neither.
fn refused(root: &Path, path: &str) -> String {
    let e = read_in(root, &source(path)).expect_err(path).to_string();
    assert!(e.starts_with("data.file"), "{e}");
    assert!(
        !e.contains(&*root.to_string_lossy()),
        "names the folder: {e}"
    );
    let shown = Path::new(path).file_name().unwrap_or_default();
    assert!(
        !e.contains(&*shown.to_string_lossy()),
        "names the file: {e}"
    );
    e
}

#[test]
fn a_file_in_the_folder_is_read_by_a_relative_or_absolute_path() {
    let dir = Scratch::new("inside");
    std::fs::create_dir(dir.0.join("out")).unwrap();
    std::fs::write(dir.0.join("out/signups.csv"), ROWS).unwrap();
    let table = read_in(&dir.0, &source("out/signups.csv")).expect("relative");
    assert_eq!(table.rows().len(), 2);
    let absolute = dir.0.join("out/signups.csv");
    assert!(read_in(&dir.0, &source(absolute.to_str().unwrap())).is_ok());
    assert!(read_in(&dir.0, &source("out/../out/./signups.csv")).is_ok());
}

#[test]
fn a_path_outside_the_folder_is_refused() {
    let dir = Scratch::new("root");
    let other = Scratch::new("other");
    std::fs::create_dir(dir.0.join("work")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    std::fs::write(other.0.join("rows.csv"), ROWS).unwrap();
    let work = dir.0.join("work");
    assert!(refused(&work, "../rows.csv").contains("outside the working folder"));
    let elsewhere = other.0.join("rows.csv");
    assert!(refused(&work, elsewhere.to_str().unwrap()).contains("outside the working folder"));
}

#[test]
fn a_symlink_out_of_the_folder_is_refused_and_one_within_it_is_followed() {
    let dir = Scratch::new("links");
    let other = Scratch::new("links-out");
    std::fs::write(other.0.join("secret.csv"), ROWS).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    symlink(other.0.join("secret.csv"), dir.0.join("out.csv")).unwrap();
    symlink(&other.0, dir.0.join("away")).unwrap();
    symlink(dir.0.join("rows.csv"), dir.0.join("in.csv")).unwrap();
    assert!(refused(&dir.0, "out.csv").contains("symlink leads out"));
    assert!(refused(&dir.0, "away/secret.csv").contains("outside"));
    assert!(read_in(&dir.0, &source("in.csv")).is_ok());
}

#[test]
fn a_folder_a_fifo_and_a_socket_are_refused_without_being_opened() {
    let dir = Scratch::new("kinds");
    std::fs::create_dir(dir.0.join("folder.csv")).unwrap();
    assert!(refused(&dir.0, "folder.csv").contains("is a folder"));
    // `mkfifo` makes the pipe in the test only: Tiles runs no command.
    let made = std::process::Command::new("mkfifo")
        .arg(dir.0.join("pipe.csv"))
        .status()
        .unwrap();
    assert!(made.success());
    // Opening a FIFO with no writer would block; the look before the open
    // refuses it first, so this returns.
    assert!(refused(&dir.0, "pipe.csv").contains("named pipe"));
    let _listener = std::os::unix::net::UnixListener::bind(dir.0.join("sock.jsonl")).unwrap();
    assert!(refused(&dir.0, "sock.jsonl").contains("socket"));
}

#[test]
fn a_device_is_refused_by_kind() {
    // Making a device node needs root, so the kind itself is checked; the
    // look that decides it is the same `statat` the FIFO test passes.
    for kind in [FileType::CharacterDevice, FileType::BlockDevice] {
        let e = kind_refusal(kind).expect("refused").to_string();
        assert!(e.contains("is a device"), "{e}");
    }
    assert!(kind_refusal(FileType::RegularFile).is_none());
    assert!(
        kind_refusal(FileType::Unknown)
            .unwrap()
            .to_string()
            .contains("not a regular file")
    );
}

#[test]
fn a_missing_file_and_a_bad_extension_say_what_to_do() {
    let dir = Scratch::new("missing");
    assert!(refused(&dir.0, "nowhere.csv").contains("write the rows to a file there first"));
    std::fs::write(dir.0.join("rows.txt"), ROWS).unwrap();
    assert!(refused(&dir.0, "rows.txt").contains(".csv, .json or .jsonl"));
    std::fs::write(dir.0.join(".env"), "KEY=value\n").unwrap();
    let e = refused(&dir.0, ".env");
    assert!(!e.contains("KEY"), "{e}");
}

/// The extension of the file a symlink resolves to must give the format the
/// named path gives, so a link named like rows never reads notes or a key,
/// or reads JSON as CSV; a link to a hidden file is refused as hidden.
#[test]
fn a_symlink_to_a_file_of_another_extension_is_refused() {
    let dir = Scratch::new("ext-links");
    std::fs::write(dir.0.join(".env"), "API_KEY=sk-secret\n").unwrap();
    std::fs::write(dir.0.join("notes.txt"), "API_KEY=sk-secret\n").unwrap();
    std::fs::write(dir.0.join("rows.json"), r#"[{"a": "x", "b": 1}]"#).unwrap();
    for folder in ["env", "txt", "json"] {
        std::fs::create_dir(dir.0.join(folder)).unwrap();
    }
    symlink(dir.0.join(".env"), dir.0.join("env/rows.csv")).unwrap();
    symlink(dir.0.join("notes.txt"), dir.0.join("txt/rows.csv")).unwrap();
    symlink("../rows.json", dir.0.join("json/rows.csv")).unwrap();
    for path in ["txt/rows.csv", "json/rows.csv"] {
        let e = refused(&dir.0, path);
        assert!(e.starts_with("data.file.path "), "{e}");
        assert!(e.contains("another format"), "{e}");
        assert!(!e.contains("API_KEY") && !e.contains("secret"), "{e}");
        assert!(!e.contains("notes.txt") && !e.contains("rows.json"), "{e}");
    }
    let e = refused(&dir.0, "env/rows.csv");
    assert!(e.contains("starts with a dot"), "{e}");
    assert!(!e.contains("API_KEY") && !e.contains(".env"), "{e}");
    assert!(read_in(&dir.0, &source("rows.json")).is_ok());
}

#[test]
fn an_oversized_file_is_refused_before_it_is_read() {
    let dir = Scratch::new("big");
    let mut big = String::from("n\n");
    while big.len() <= MAX_FILE_BYTES {
        big.push_str("1\n");
    }
    std::fs::write(dir.0.join("big.csv"), &big).unwrap();
    assert!(refused(&dir.0, "big.csv").contains("byte limit"));
    big.truncate(MAX_FILE_BYTES);
    std::fs::write(dir.0.join("big.csv"), &big).unwrap();
    // At the limit it is read, and refused only for its rows.
    let e = refused(&dir.0, "big.csv");
    assert!(e.contains("over 10000 rows"), "{e}");
}

/// A look at `name` in folder `root`, as the walk takes it before it opens.
fn look(root: &Path, name: &str) -> Leaf {
    let folder = rustix::fs::open(root, FOLDER, Mode::empty()).unwrap();
    let seen = rustix::fs::statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW).unwrap();
    Leaf {
        folder,
        name: name.into(),
        seen,
    }
}

/// A component swapped after the walk looked at it, for a symlink out of the
/// folder or for another file: the open follows no symlink and must find
/// the file it looked at, so it refuses and never reads the other.
#[test]
fn a_component_swapped_after_the_look_is_refused_not_followed() {
    let dir = Scratch::new("swap");
    let other = Scratch::new("swap-out");
    std::fs::write(other.0.join("rows.csv"), "secret,leak\nX,1\n").unwrap();
    std::fs::create_dir(dir.0.join("sub")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    let file = look(&dir.0, "rows.csv");
    let folder = look(&dir.0, "sub");
    // Each swapped for a symlink leading out. The file looked at is kept
    // under another name, so its inode is not reused by the file that
    // replaces it below.
    std::fs::rename(dir.0.join("rows.csv"), dir.0.join("kept.csv")).unwrap();
    symlink(other.0.join("rows.csv"), dir.0.join("rows.csv")).unwrap();
    std::fs::remove_dir(dir.0.join("sub")).unwrap();
    symlink(&other.0, dir.0.join("sub")).unwrap();
    let e = read_leaf(&file)
        .expect_err("followed a symlink")
        .to_string();
    assert!(e.contains("changed while Tiles opened it"), "{e}");
    let e = open_folder(&folder.folder, OsStr::new("sub"), &folder.seen)
        .expect_err("followed a symlink")
        .to_string();
    assert!(e.contains("changed while Tiles opened it"), "{e}");
    // The file swapped for another regular file: refused as changed.
    std::fs::remove_file(dir.0.join("rows.csv")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), "secret,leak\nX,1\n").unwrap();
    let e = read_leaf(&file).expect_err("read another file").to_string();
    assert!(e.contains("changed while Tiles opened it"), "{e}");
    assert!(read_leaf(&look(&dir.0, "rows.csv")).is_ok());
}

#[test]
fn rows_that_break_a_rule_are_refused_by_the_reader() {
    let dir = Scratch::new("rules");
    std::fs::write(dir.0.join("rows.csv"), "a,b\nx,1\ny,secret\n").unwrap();
    let e = refused(&dir.0, "rows.csv");
    assert!(!e.contains("secret"), "{e}");
    std::fs::write(dir.0.join("rows.jsonl"), b"{\"a\": \"\xff\"}\n").unwrap();
    assert!(refused(&dir.0, "rows.jsonl").contains("not UTF-8"));
}

/// Whether a file outside the folder exists must not show in the refusal,
/// so a model cannot probe for files there: both get the one refusal.
#[test]
fn a_path_outside_the_folder_is_refused_alike_whether_or_not_it_exists() {
    let dir = Scratch::new("probe");
    let other = Scratch::new("probe-out");
    std::fs::create_dir(dir.0.join("sub")).unwrap();
    std::fs::write(dir.0.join("exists.csv"), ROWS).unwrap();
    std::fs::write(other.0.join("exists.csv"), ROWS).unwrap();
    let sub = dir.0.join("sub");
    let existing = refused(&sub, "../exists.csv");
    assert!(
        existing.contains("outside the working folder"),
        "{existing}"
    );
    assert_eq!(refused(&sub, "../missing.csv"), existing);
    let absent = other.0.join("missing.csv");
    let present = other.0.join("exists.csv");
    assert_eq!(refused(&sub, absent.to_str().unwrap()), existing);
    assert_eq!(refused(&sub, present.to_str().unwrap()), existing);
    // A missing target reached through a symlink out of the folder, a
    // folder link or a dangling file link, is refused the same way.
    symlink(&other.0, sub.join("away")).unwrap();
    symlink(other.0.join("missing.csv"), sub.join("gone.csv")).unwrap();
    assert_eq!(refused(&sub, "away/missing.csv"), existing);
    assert_eq!(refused(&sub, "gone.csv"), existing);
    // A missing file inside the folder still says to write it first.
    assert!(refused(&sub, "missing.csv").contains("write the rows to a file there first"));
}

/// The read-only security finding on 22 Dec: a dangling symlink whose target
/// climbs through a folder link out of the working folder. Resolved by text,
/// `b/../x.csv` lands back inside and gave "names no file" while the file
/// outside was missing and "outside" once it existed. The walk follows `b`
/// as the kernel does and refuses it as outside, never looking there.
#[test]
fn a_dangling_link_through_a_folder_link_out_tells_nothing_of_outside() {
    let dir = Scratch::new("oracle");
    let other = Scratch::new("oracle-out");
    std::fs::create_dir_all(other.0.join("deep/dir")).unwrap();
    symlink(other.0.join("deep/dir"), dir.0.join("b")).unwrap();
    symlink("b/../x.csv", dir.0.join("a.csv")).unwrap();
    let absent = refused(&dir.0, "a.csv");
    assert!(absent.contains("outside the working folder"), "{absent}");
    std::fs::write(other.0.join("deep/x.csv"), ROWS).unwrap();
    assert_eq!(refused(&dir.0, "a.csv"), absent);
    // A file of that name inside changes nothing either.
    std::fs::write(dir.0.join("x.csv"), ROWS).unwrap();
    assert_eq!(refused(&dir.0, "a.csv"), absent);
}

/// `..` after a symlink steps back from where the link led, as the kernel
/// walks it, not from the link's own folder.
#[test]
fn a_dotdot_after_a_symlink_steps_back_from_where_it_led() {
    let dir = Scratch::new("dotdot");
    std::fs::create_dir_all(dir.0.join("deep/inner")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    std::fs::write(dir.0.join("deep/rows.csv"), "deep,n\nA,1\n").unwrap();
    symlink("deep/inner", dir.0.join("away")).unwrap();
    let table = read_in(&dir.0, &source("away/../rows.csv")).expect("read");
    assert_eq!(table.columns()[0].name, "deep");
    // A relative link that climbs above the folder is outside.
    symlink("../../elsewhere.csv", dir.0.join("deep/up.csv")).unwrap();
    assert!(refused(&dir.0, "deep/up.csv").contains("outside"));
}

/// A path is judged outside by its text before anything is looked at.
#[test]
fn beneath_judges_the_path_by_its_text() {
    let root = Path::new("/work/project");
    let inside = |p: &str| beneath(root, Path::new(p)).map(Path::to_path_buf);
    assert_eq!(inside("out/rows.csv"), Some("out/rows.csv".into()));
    assert_eq!(inside("out/../rows.csv"), Some("out/../rows.csv".into()));
    assert_eq!(inside("/work/project/rows.csv"), Some("rows.csv".into()));
    for outside in [
        "/link/project/rows.csv",
        "../rows.csv",
        "out/../../rows.csv",
        "./../project/rows.csv",
        "/work/other/rows.csv",
        "/work/project/../other/rows.csv",
        "/etc/passwd.csv",
    ] {
        assert_eq!(inside(outside), None, "{outside}");
    }
}

/// The working folder is the one the system resolves, so an absolute path
/// written through a symlinked parent folder names a place outside it, and
/// the refusal says to name the file relative to the working folder, which
/// reads it.
#[test]
fn an_absolute_path_through_a_symlinked_parent_is_outside_and_the_fix_reads_it() {
    let dir = Scratch::new("parent-link");
    std::fs::create_dir_all(dir.0.join("real/project")).unwrap();
    std::fs::write(dir.0.join("real/project/rows.csv"), ROWS).unwrap();
    symlink(dir.0.join("real"), dir.0.join("link")).unwrap();
    let work = dir.0.join("real/project");
    let through = dir.0.join("link/project/rows.csv");
    let e = refused(&work, through.to_str().unwrap());
    assert!(e.contains("is outside the working folder"), "{e}");
    assert!(
        e.contains("name the file by its path relative to the working folder"),
        "{e}"
    );
    assert!(!e.contains(&*dir.0.to_string_lossy()), "{e}");
    let table = read_in(&work, &source("rows.csv")).expect("relative");
    assert_eq!(table.rows().len(), 2);
}

/// Hidden parts are refused before they are looked at, a dotted folder too.
#[test]
fn a_hidden_file_or_folder_is_refused() {
    let dir = Scratch::new("hidden");
    std::fs::create_dir(dir.0.join(".config")).unwrap();
    std::fs::write(dir.0.join(".config/rows.csv"), ROWS).unwrap();
    std::fs::write(dir.0.join(".rows.csv"), ROWS).unwrap();
    for path in [".config/rows.csv", ".rows.csv", "./.config/rows.csv"] {
        assert!(
            refused(&dir.0, path).contains("starts with a dot"),
            "{path}"
        );
    }
    assert!(refused(&dir.0, ".missing/rows.csv").contains("starts with a dot"));
}

/// The home folder, a folder holding it, or `/` as the working folder holds
/// every file of the user's, so nothing is read there; a project folder
/// inside home is read.
#[test]
fn the_home_folder_or_the_root_is_no_working_folder() {
    let dir = Scratch::new("home");
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    let e = read_from(&dir.0, Some(&dir.0), &source("rows.csv"))
        .expect_err("read at home")
        .to_string();
    assert!(e.contains("home folder"), "{e}");
    let home = dir.0.join("a/home");
    std::fs::create_dir_all(home.join("project")).unwrap();
    std::fs::write(dir.0.join("a/rows.csv"), ROWS).unwrap();
    let e = read_from(&dir.0.join("a"), Some(&home), &source("rows.csv"))
        .expect_err("read above home")
        .to_string();
    assert!(e.contains("home folder"), "{e}");
    let e = read_from(&dir.0, Some(&home), &source("rows.csv"))
        .expect_err("read two above home")
        .to_string();
    assert!(e.contains("home folder"), "{e}");
    std::fs::write(home.join("project/rows.csv"), ROWS).unwrap();
    assert!(read_from(&home.join("project"), Some(&home), &source("rows.csv")).is_ok());
    let other = Scratch::new("home-other");
    assert!(read_from(&dir.0, Some(&other.0), &source("rows.csv")).is_ok());
    let e = read_from(Path::new("/"), Some(&home), &source("rows.csv"))
        .expect_err("read at the root")
        .to_string();
    assert!(e.contains("root"), "{e}");
}

/// A home folder reached through a symlink is judged by the folder it
/// leads to, so a link to the working folder, or to a folder inside it, is
/// the home folder there.
#[test]
fn a_symlinked_home_is_judged_by_where_it_leads() {
    let dir = Scratch::new("home-link");
    let links = Scratch::new("home-link-from");
    std::fs::create_dir_all(dir.0.join("sub")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    symlink(&dir.0, links.0.join("at")).unwrap();
    symlink(dir.0.join("sub"), links.0.join("below")).unwrap();
    for link in ["at", "below"] {
        let e = read_from(&dir.0, Some(&links.0.join(link)), &source("rows.csv"))
            .expect_err(link)
            .to_string();
        assert!(
            e.contains("is the home folder, a folder that holds it"),
            "{link}: {e}"
        );
    }
    let elsewhere = Scratch::new("home-link-elsewhere");
    symlink(&elsewhere.0, links.0.join("away")).unwrap();
    assert!(read_from(&dir.0, Some(&links.0.join("away")), &source("rows.csv")).is_ok());
}

/// With `HOME` unset or empty (`None`), or naming no folder, Tiles cannot
/// tell whether the working folder holds the home folder, so it reads
/// nothing.
#[test]
fn no_home_folder_refuses_every_read() {
    let dir = Scratch::new("no-home");
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    for home in [None, Some(dir.0.join("nowhere"))] {
        let e = read_from(&dir.0, home.as_deref(), &source("rows.csv"))
            .expect_err("read with no home")
            .to_string();
        assert!(
            e.starts_with("data.file.path is not read while the home folder is unknown"),
            "{home:?}: {e}"
        );
        assert!(!e.contains(&*dir.0.to_string_lossy()), "{e}");
    }
}

/// A symlink loop, or a chain of more than 40 links, cannot be resolved,
/// and the refusal comes at once; a chain of exactly 40 links to a file is
/// read, as the kernel would.
#[test]
fn a_symlink_loop_or_a_chain_past_forty_links_cannot_be_resolved() {
    let dir = Scratch::new("loops");
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    symlink("loop.csv", dir.0.join("loop.csv")).unwrap();
    symlink("pong.csv", dir.0.join("ping.csv")).unwrap();
    symlink("ping.csv", dir.0.join("pong.csv")).unwrap();
    // `kN.csv` leads to `k{N+1}.csv`, and the last to the rows: a read of
    // `k1.csv` passes through `count` links.
    let chain = |prefix: &str, count: usize| {
        for n in 1..=count {
            let next = if n == count {
                "rows.csv".to_string()
            } else {
                format!("{prefix}{}.csv", n + 1)
            };
            symlink(next, dir.0.join(format!("{prefix}{n}.csv"))).unwrap();
        }
    };
    chain("forty", 40);
    chain("over", 41);
    // On a thread, so a walk that never ends fails the test instead of
    // hanging it.
    let root = dir.0.clone();
    let (done, refusals) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for path in ["loop.csv", "ping.csv", "over1.csv"] {
            let _ = done.send((path, refused(&root, path)));
        }
    });
    for _ in 0..3 {
        let (path, e) = refusals
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("a loop's refusal comes at once");
        assert!(e.contains("cannot be resolved to a file"), "{path}: {e}");
    }
    let table = read_in(&dir.0, &source("forty1.csv")).expect("40 links");
    assert_eq!(table.rows().len(), 2);
}

/// A reader without end that fails the test once it is read past one byte
/// over the limit.
struct Endless(usize);

impl std::io::Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0 += buf.len();
        assert!(self.0 <= MAX_FILE_BYTES + 1, "read past the limit");
        buf.fill(b'a');
        Ok(buf.len())
    }
}

/// The read stops one byte past the limit, whatever the reader holds.
#[test]
fn the_read_stops_one_byte_past_the_limit() {
    let e = read_capped(Endless(0))
        .expect_err("read without end")
        .to_string();
    assert!(e.contains("byte limit"), "{e}");
    let at_limit = read_capped(std::io::repeat(b'a').take(MAX_FILE_BYTES as u64)).unwrap();
    assert_eq!(at_limit.len(), MAX_FILE_BYTES);
}

/// An oversized file is refused by its size from the look alone: one that
/// cannot even be opened still gets the size refusal, not "permission
/// denied".
#[test]
fn an_oversized_file_is_refused_by_its_size_without_an_open() {
    let dir = Scratch::new("sparse");
    let path = dir.0.join("huge.csv");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(10 * 1024 * 1024 * 1024)
        .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let e = refused(&dir.0, "huge.csv");
    assert!(e.contains("10737418240 bytes"), "{e}");
}
