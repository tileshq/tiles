use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use super::{
    Edit, Found, Kind, Places, Undone, answers_as_pi, apply, block, fish, follow, installed,
    lost_tiles, off_line, on_lines, plan, refresh, script, status_line, steps_aside, undo,
    wired_tiles,
};
use crate::harness::Harness;
use crate::install::Dirs;

/// A home of its own under the temporary directory.
fn home(name: &str) -> (PathBuf, Places) {
    let root = std::env::temp_dir().join(format!("tiles-shell-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let dirs = Dirs {
        home: root.clone(),
        config_home: root.join(".config"),
        codex_home: root.join(".codex"),
    };
    let places = Places::new(&dirs, &|_| None);
    (root, places)
}

/// `name` as the login shell, with Homebrew's folder, which holds
/// [`TILES`], on `PATH`, as on a Mac.
fn shell_is(name: &'static str) -> impl Fn(&str) -> Option<String> {
    move |k: &str| match k {
        "SHELL" => Some(format!("/bin/{name}")),
        "PATH" => Some("/opt/homebrew/bin:/usr/bin:/bin".to_string()),
        _ => None,
    }
}

/// What [`super::found`] finds when each of `harnesses` is on `PATH` and a
/// `pi` among them answers as Pi.
fn of(harnesses: &[Harness]) -> Found {
    Found {
        harnesses: harnesses.to_vec(),
        ..Found::default()
    }
}

/// The `tiles` the tests' scripts run.
const TILES: &str = "/opt/homebrew/bin/tiles";

/// [`plan`] for scripts that run [`TILES`], with `name` as the login shell.
fn plan_for(places: &Places, name: &'static str) -> Option<super::Plan> {
    plan(
        places,
        &shell_is(name),
        Path::new(TILES),
        &of(&Harness::ALL),
    )
}

#[test]
fn places_follow_the_tiles_config_dir_and_zdotdir() {
    let dirs = Dirs {
        home: "/h".into(),
        config_home: "/h/.config".into(),
        codex_home: "/h/.codex".into(),
    };
    let p = Places::new(&dirs, &|k| match k {
        "HOME" => Some("/h".into()),
        "ZDOTDIR" => Some("/z".into()),
        _ => None,
    });
    assert_eq!(p.script, Path::new("/h/.config/tiles/shell.sh"));
    assert_eq!(p.zshrc, Path::new("/z/.zshrc"));
    assert_eq!(p.fish, Path::new("/h/.config/fish/conf.d/tiles.fish"));
    let moved = Places::new(&dirs, &|k| (k == "TILES_CONFIG_DIR").then(|| "/t".into()));
    assert_eq!(moved.script, Path::new("/t/shell.sh"));
    assert_eq!(moved.zshrc, Path::new("/h/.zshrc"));
}

#[test]
fn the_block_reads_the_script_only_when_it_is_there_and_quotes_its_path() {
    let b = block(Path::new("/Users/o'neil/.config/tiles/shell.sh"), false);
    assert_eq!(
        b,
        "# Added by tiles setup: plain claude, codex, opencode and pi draw cards; tiles shell off removes it\n\
         if [ -r '/Users/o'\\''neil/.config/tiles/shell.sh' ]; then . '/Users/o'\\''neil/.config/tiles/shell.sh'; fi\n"
    );
    assert_eq!(b.lines().count(), 2);
    let only_bash = block(Path::new("/h/shell.sh"), true);
    assert!(
        only_bash.ends_with(
            "\nif [ -n \"$BASH_VERSION\" ] && [ -r '/h/shell.sh' ]; then . '/h/shell.sh'; fi\n"
        ),
        "{only_bash}"
    );
}

#[test]
fn no_shell_found_means_no_plan() {
    let (root, places) = home("none");
    assert_eq!(
        plan(&places, &|_| None, Path::new(TILES), &of(&Harness::ALL)),
        None
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn zsh_as_the_login_shell_gets_its_zshrc_and_the_script() {
    let (root, places) = home("zsh");
    let p = plan_for(&places, "zsh").unwrap();
    assert_eq!(p.shells, [Kind::Zsh]);
    assert_eq!(p.files, std::slice::from_ref(&places.zshrc));
    assert_eq!(
        p.edits,
        [
            Edit::Write(
                places.script.clone(),
                script(Path::new(TILES), &Harness::ALL, None)
            ),
            Edit::Append(places.zshrc.clone(), block(&places.script, false)),
        ]
    );
    assert_eq!(
        p.edits.iter().map(Edit::describe).collect::<Vec<_>>(),
        [
            format!("write {}", places.script.display()),
            format!("add 2 lines to the end of {}", places.zshrc.display()),
        ]
    );
    let _ = fs::remove_dir_all(root);
}

/// The bash startup files a plan wires on a home holding `files`, with
/// `login` as the login shell.
fn bash_files(name: &str, login: &'static str, files: &[&str]) -> Vec<String> {
    let (root, places) = home(name);
    for f in files {
        fs::write(root.join(f), "export A=1\n").unwrap();
    }
    let p = plan_for(&places, login).unwrap();
    let out = p
        .files
        .iter()
        .map(|f| f.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    let _ = fs::remove_dir_all(root);
    out
}

/// As bash the login shell, a `.bashrc` too, made if there is none: a
/// terminal that starts bash as no login shell, such as GNOME Terminal,
/// reads only that one.
#[test]
fn bash_gets_its_bashrc_and_the_login_file_a_login_bash_reads() {
    let cases: [(&str, &[&str], &[&str]); 7] = [
        ("none", &[], &[".bashrc", ".bash_profile"]),
        ("profile", &[".profile"], &[".bashrc", ".profile"]),
        ("bashrc", &[".bashrc"], &[".bashrc", ".bash_profile"]),
        (
            "both",
            &[".bashrc", ".bash_profile", ".profile"],
            &[".bashrc", ".bash_profile"],
        ),
        (
            "login",
            &[".bash_login", ".profile"],
            &[".bashrc", ".bash_login"],
        ),
        (
            "first",
            &[".bash_profile", ".bash_login"],
            &[".bashrc", ".bash_profile"],
        ),
        (
            "rc-and-profile",
            &[".bashrc", ".profile"],
            &[".bashrc", ".profile"],
        ),
    ];
    for (name, files, wired) in cases {
        assert_eq!(
            bash_files(&format!("bash-{name}"), "bash", files),
            wired,
            "{name}"
        );
    }
    assert_eq!(
        bash_files("bash-zsh", "zsh", &[".bashrc"]),
        [".zshrc", ".bashrc", ".bash_profile"],
        "a bash file wires bash too"
    );
    assert_eq!(
        bash_files("bash-zsh-profile", "zsh", &[".profile"]),
        [".zshrc"],
        ".profile alone is not bash's"
    );
    assert_eq!(
        bash_files("bash-zsh-login", "zsh", &[".bash_profile"]),
        [".zshrc", ".bash_profile"],
        "no .bashrc is made for a bash that is not the login shell"
    );
}

#[test]
fn a_bashrc_setup_created_holds_only_the_block_and_undo_deletes_it() {
    let (root, places) = home("bashrc-created");
    apply(&plan_for(&places, "bash").unwrap().edits).unwrap();
    assert_eq!(
        fs::read_to_string(&places.bashrc).unwrap(),
        block(&places.script, false)
    );
    let done = undo(&places, false).unwrap();
    assert!(
        done.contains(&Undone::Deleted(places.bashrc.clone())),
        "{done:?}"
    );
    assert!(!places.bashrc.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn profile_gets_a_block_only_bash_reads_and_undo_gives_every_file_back() {
    let (root, places) = home("profile");
    let profile = root.join(".profile");
    let rc = root.join(".bashrc");
    fs::write(&profile, "export B=2").unwrap();
    fs::write(&rc, "alias l=ls\n").unwrap();
    let p = plan_for(&places, "bash").unwrap();
    assert_eq!(
        p.edits[1..],
        [
            Edit::Append(rc.clone(), block(&places.script, false)),
            Edit::Append(profile.clone(), block(&places.script, true)),
        ]
    );
    apply(&p.edits).unwrap();
    assert_eq!(plan_for(&places, "bash").unwrap().edits, Vec::<Edit>::new());
    let done = undo(&places, false).unwrap();
    assert!(done.contains(&Undone::Removed(profile.clone())), "{done:?}");
    assert_eq!(fs::read_to_string(&profile).unwrap(), "export B=2");
    assert_eq!(fs::read_to_string(&rc).unwrap(), "alias l=ls\n");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_bash_profile_setup_created_is_deleted_by_undo() {
    let (root, places) = home("created");
    let made = root.join(".bash_profile");
    apply(&plan_for(&places, "bash").unwrap().edits).unwrap();
    assert_eq!(
        fs::read_to_string(&made).unwrap(),
        block(&places.script, false)
    );
    assert!(
        undo(&places, false)
            .unwrap()
            .contains(&Undone::Deleted(made.clone()))
    );
    assert!(!made.exists());
    let _ = fs::remove_dir_all(root);
}

/// A startup file setup created in an empty home, with `tiles` in a folder
/// off `PATH`, holds the block, then the lines that put `tiles` on `PATH`
/// after one newline. `tiles shell off` keeps only those lines, as they
/// were written, with no empty line above them.
#[test]
fn a_startup_file_setup_created_keeps_only_its_path_lines_after_shell_off() {
    let (root, places) = home("created-path");
    let tiles = root.join(".local/bin/tiles");
    let env = |k: &str| match k {
        "SHELL" => Some("/bin/zsh".to_string()),
        "PATH" => Some("/usr/bin:/bin".to_string()),
        _ => None,
    };
    let p = plan(&places, &env, &tiles, &of(&[Harness::Pi])).unwrap();
    apply(&p.edits).unwrap();
    let path_block = places.path_block(&places.zshrc);
    assert_eq!(
        fs::read_to_string(&places.zshrc).unwrap(),
        format!("{}\n{path_block}", block(&places.script, false))
    );
    assert!(
        undo(&places, false)
            .unwrap()
            .contains(&Undone::Removed(places.zshrc.clone()))
    );
    assert_eq!(fs::read_to_string(&places.zshrc).unwrap(), path_block);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn fish_gets_a_file_of_tiles_own_and_no_startup_file_changes() {
    let (root, places) = home("fish");
    let p = plan_for(&places, "fish").unwrap();
    assert_eq!(p.shells, [Kind::Fish]);
    let wanted = fish(Path::new(TILES), &Harness::ALL, None);
    assert_eq!(p.edits, [Edit::Write(places.fish.clone(), wanted.clone())]);
    apply(&p.edits).unwrap();
    assert_eq!(fs::read_to_string(&places.fish).unwrap(), wanted);
    assert_eq!(plan_for(&places, "fish").unwrap().edits, Vec::<Edit>::new());
    let _ = fs::remove_dir_all(root);
}

/// Wires zsh over `before` (`None`: no `.zshrc`), checks a second plan has
/// nothing to do, then undoes it and returns the `.zshrc` left.
fn round_trip(name: &str, before: Option<&[u8]>) -> Option<Vec<u8>> {
    let (root, places) = home(name);
    if let Some(bytes) = before {
        fs::write(&places.zshrc, bytes).unwrap();
    }
    let p = plan_for(&places, "zsh").unwrap();
    apply(&p.edits).unwrap();
    let wired = fs::read_to_string(&places.zshrc).unwrap();
    assert!(wired.ends_with(&block(&places.script, false)), "{wired}");
    assert_eq!(
        fs::read_to_string(&places.script).unwrap(),
        script(Path::new(TILES), &Harness::ALL, None)
    );
    let again = plan_for(&places, "zsh").unwrap();
    assert!(again.edits.is_empty(), "{again:?}");
    assert!(status_line(Some(&again)).starts_with("shell: Tiles is in zsh ("));
    let done = undo(&places, false).unwrap();
    assert!(done.contains(&Undone::Deleted(places.script.clone())));
    assert!(!places.script.exists());
    let left = fs::read(&places.zshrc).ok();
    let _ = fs::remove_dir_all(root);
    left
}

#[test]
fn undo_restores_a_startup_file_byte_for_byte() {
    for (name, before) in [
        ("newline", &b"export PATH=/x:$PATH\n"[..]),
        ("no-newline", &b"alias ll='ls -l'"[..]),
        ("empty", &b""[..]),
        ("blank-lines", &b"a\n\n\n"[..]),
        ("crlf", &b"a\r\nb\r\n"[..]),
    ] {
        assert_eq!(
            round_trip(name, Some(before)).as_deref(),
            Some(before),
            "{name}"
        );
    }
    assert_eq!(round_trip("missing", None), None, "a file setup made goes");
}

#[test]
fn undo_keeps_lines_the_user_added_after_the_block() {
    let (root, places) = home("after");
    fs::write(&places.zshrc, "a\n").unwrap();
    apply(&plan_for(&places, "zsh").unwrap().edits).unwrap();
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(&places.zshrc)
        .unwrap();
    std::io::Write::write_all(&mut f, b"b\n").unwrap();
    assert_eq!(
        undo(&places, false).unwrap()[0],
        Undone::Removed(places.zshrc.clone())
    );
    assert_eq!(fs::read_to_string(&places.zshrc).unwrap(), "a\nb\n");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_linked_startup_file_stays_a_link() {
    let (root, places) = home("link");
    let real = root.join("dotfiles-zshrc");
    fs::write(&real, "a\n").unwrap();
    std::os::unix::fs::symlink(&real, &places.zshrc).unwrap();
    apply(&plan_for(&places, "zsh").unwrap().edits).unwrap();
    assert!(fs::symlink_metadata(&places.zshrc).unwrap().is_symlink());
    assert!(fs::read_to_string(&real).unwrap().contains("tiles setup"));
    undo(&places, false).unwrap();
    assert!(fs::symlink_metadata(&places.zshrc).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), "a\n");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn changed_tiles_lines_are_left_by_setup_and_by_undo() {
    let (root, places) = home("changed");
    let changed = "a\n# Added by tiles setup: mine now\nsource ~/elsewhere.sh\n";
    fs::write(&places.zshrc, changed).unwrap();
    let p = plan_for(&places, "zsh").unwrap();
    assert_eq!(p.left, std::slice::from_ref(&places.zshrc));
    assert!(
        p.edits.is_empty(),
        "nothing reads the script, so it is not written"
    );
    assert!(
        status_line(Some(&p)).contains("holds changed Tiles lines"),
        "{p:?}"
    );
    assert_eq!(
        undo(&places, false).unwrap(),
        [Undone::Left(places.zshrc.clone())]
    );
    assert_eq!(fs::read_to_string(&places.zshrc).unwrap(), changed);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_dry_run_undo_changes_nothing() {
    let (root, places) = home("dry");
    fs::write(&places.zshrc, "a\n").unwrap();
    apply(&plan_for(&places, "zsh").unwrap().edits).unwrap();
    let wired = fs::read(&places.zshrc).unwrap();
    let said = undo(&places, true).unwrap();
    assert_eq!(
        said[0].describe(true),
        format!(
            "would remove the Tiles lines from {}",
            places.zshrc.display()
        )
    );
    assert_eq!(fs::read(&places.zshrc).unwrap(), wired);
    assert!(places.script.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_status_line_says_what_is_wired_and_what_is_not() {
    let (root, places) = home("status");
    let tiles = root.join("bin/tiles");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(&tiles, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tiles, fs::Permissions::from_mode(0o755)).unwrap();
    let p = plan(&places, &shell_is("zsh"), &tiles, &of(&Harness::ALL)).unwrap();
    assert_eq!(
        status_line(Some(&p)),
        "shell: Tiles is not in zsh yet, so a coding tool typed there starts without it; run tiles setup"
    );
    apply(&p.edits).unwrap();
    let p = plan(&places, &shell_is("zsh"), &tiles, &of(&Harness::ALL)).unwrap();
    assert_eq!(p.recorded.as_deref(), Some(tiles.as_path()));
    assert_eq!(
        status_line(Some(&p)),
        format!(
            "shell: Tiles is in zsh ({}): pi, opencode, claude and codex typed in a new terminal tab start with Tiles",
            places.zshrc.display()
        )
    );
    let other = plan_for(&places, "zsh").unwrap();
    assert!(
        status_line(Some(&other)).ends_with(&format!(
            "start with {}; tiles setup points them at this tiles",
            tiles.display()
        )),
        "{other:?}"
    );
    fs::remove_file(&tiles).unwrap();
    let gone = plan(&places, &shell_is("zsh"), &tiles, &of(&Harness::ALL)).unwrap();
    assert_eq!(
        status_line(Some(&gone)),
        format!(
            "shell: Tiles is in zsh ({}), but {} is missing, so pi, opencode, claude and codex typed in a new terminal tab start without Tiles; run tiles setup",
            places.zshrc.display(),
            tiles.display()
        )
    );
    assert!(status_line(None).starts_with("shell: no zsh, bash or fish found"));
    let _ = fs::remove_dir_all(root);
}

/// A runnable stub `tiles` under `root`.
fn stub_tiles(root: &Path) -> std::path::PathBuf {
    let tiles = root.join("bin/tiles");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(&tiles, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tiles, fs::Permissions::from_mode(0o755)).unwrap();
    tiles
}

#[test]
fn a_wired_shell_reads_as_wired_while_another_waits_for_its_lines() {
    let (root, places) = home("partial");
    let tiles = stub_tiles(&root);
    let zsh = |h: &[Harness]| plan(&places, &shell_is("zsh"), &tiles, &of(h)).unwrap();
    apply(&zsh(&Harness::ALL).edits).unwrap();
    fs::write(&places.bashrc, "export N=1\n").unwrap();
    let p = zsh(&Harness::ALL);
    assert_eq!(p.to_wire(), [Kind::Bash]);
    assert_eq!(
        status_line(Some(&p)),
        format!(
            "shell: Tiles is in zsh ({}): pi, opencode, claude and codex typed in a new terminal tab start with Tiles; Tiles is not in bash yet: run tiles setup",
            places.zshrc.display()
        )
    );
    fs::remove_file(&tiles).unwrap();
    assert_eq!(
        status_line(Some(&zsh(&Harness::ALL))),
        format!(
            "shell: Tiles is in zsh ({}), but {} is missing, so pi, opencode, claude and codex typed in a new terminal tab start without Tiles; run tiles setup; Tiles is not in bash yet: run tiles setup",
            places.zshrc.display(),
            tiles.display()
        )
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_scripts_follow_the_harnesses_on_path() {
    let (root, places) = home("found");
    fs::create_dir_all(&places.fish_dir).unwrap();
    let tiles = stub_tiles(&root);
    let zsh = |h: &[Harness]| plan(&places, &shell_is("zsh"), &tiles, &of(h)).unwrap();
    apply(&zsh(&[Harness::Pi]).edits).unwrap();
    let p = zsh(&[Harness::Pi]);
    assert_eq!(p.edits, Vec::<Edit>::new());
    assert_eq!(p.commands, [Harness::Pi]);
    assert!(
        status_line(Some(&p)).ends_with(": pi typed in a new terminal tab starts with Tiles"),
        "{p:?}"
    );
    let more = zsh(&[Harness::Pi, Harness::Claude]);
    assert_eq!(
        more.edits,
        [
            Edit::Write(
                places.script.clone(),
                script(&tiles, &[Harness::Pi, Harness::Claude], None)
            ),
            Edit::Write(
                places.fish.clone(),
                fish(&tiles, &[Harness::Pi, Harness::Claude], None)
            ),
        ]
    );
    assert_eq!(more.to_wire(), [Kind::Zsh, Kind::Fish]);
    assert!(
        status_line(Some(&more)).ends_with(
            ": pi typed in a new terminal tab starts with Tiles; claude typed there does not start with Tiles yet: run tiles setup"
        ),
        "{more:?}"
    );
    apply(&more.edits).unwrap();
    let p = zsh(&[Harness::Pi, Harness::Claude]);
    assert_eq!(p.commands, [Harness::Pi, Harness::Claude]);
    assert!(
        status_line(Some(&p))
            .ends_with(": pi and claude typed in a new terminal tab start with Tiles"),
        "{p:?}"
    );
    let fewer = zsh(&[Harness::Claude]);
    assert!(
        status_line(Some(&fewer)).ends_with(
            ": pi and claude typed in a new terminal tab start with Tiles; tiles setup removes the function for pi, no longer on PATH"
        ),
        "{fewer:?}"
    );
    apply(&fewer.edits).unwrap();
    assert_eq!(zsh(&[Harness::Claude]).commands, [Harness::Claude]);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_pi_is_wired_unless_it_answers_as_another_program() {
    for answer in ["1.4.0\n", "Debugger attached.\n1.4.0\n"] {
        assert!(answers_as_pi(answer), "{answer:?}");
    }
    for answer in [
        "pi (cln) 1.3\n",
        "",
        "3.14159265358979323846\n",
        "2.1.332 (Claude Code)\n",
    ] {
        assert!(!answers_as_pi(answer), "{answer:?}");
    }
    let (root, places) = home("others");
    let tiles = stub_tiles(&root);
    let wired = |found: &Found| {
        apply(
            &plan(&places, &shell_is("zsh"), &tiles, found)
                .unwrap()
                .edits,
        )
        .unwrap();
        plan(&places, &shell_is("zsh"), &tiles, found).unwrap()
    };
    let p = wired(&Found {
        harnesses: vec![Harness::Claude],
        others: vec![Harness::Pi],
        ..Found::default()
    });
    assert_eq!(p.commands, [Harness::Claude]);
    assert!(
        status_line(Some(&p)).ends_with(
            ": claude typed in a new terminal tab starts with Tiles; the pi on PATH answered --version as another program, so tiles setup leaves pi as it is"
        ),
        "{p:?}"
    );
    let p = wired(&Found {
        harnesses: vec![Harness::Pi, Harness::Claude],
        unanswered: vec![Harness::Pi],
        ..Found::default()
    });
    assert_eq!(p.commands, [Harness::Pi, Harness::Claude]);
    assert!(
        status_line(Some(&p)).ends_with(
            ": pi and claude typed in a new terminal tab start with Tiles; the pi on PATH gave no --version answer in time, so tiles setup sets up pi anyway"
        ),
        "{p:?}"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn each_script_records_its_tiles_however_the_path_is_quoted() {
    for (name, tiles) in [
        ("plain", "/Users/me/.local/bin/tiles"),
        ("quote", "/Users/o'neil/bin/tiles"),
        ("backslash", "/opt/a\\b'\\/tiles"),
        ("space", "/Users/me/my bin/tiles"),
    ] {
        let (root, places) = home(&format!("record-{name}"));
        fs::create_dir_all(&places.fish_dir).unwrap();
        let tiles = Path::new(tiles);
        apply(
            &plan(&places, &shell_is("zsh"), tiles, &of(&Harness::ALL))
                .unwrap()
                .edits,
        )
        .unwrap();
        assert_eq!(
            plan(&places, &shell_is("zsh"), tiles, &of(&Harness::ALL))
                .unwrap()
                .recorded
                .as_deref(),
            Some(tiles),
            "{name}"
        );
        fs::remove_file(&places.script).unwrap();
        fs::remove_file(&places.zshrc).unwrap();
        assert_eq!(
            plan(&places, &shell_is("fish"), tiles, &of(&Harness::ALL))
                .unwrap()
                .recorded
                .as_deref(),
            Some(tiles),
            "{name}: fish"
        );
        let _ = fs::remove_dir_all(root);
    }
}

#[test]
fn the_recorded_tiles_is_the_one_path_names_not_the_file_it_links_to() {
    let (root, _) = home("installed");
    let cellar = root.join("Cellar/tiles/0.2.0/bin");
    let bin = root.join("bin");
    let old = root.join("old");
    for d in [&cellar, &bin, &old] {
        fs::create_dir_all(d).unwrap();
    }
    let real = cellar.join("tiles");
    fs::write(&real, "new").unwrap();
    fs::write(old.join("tiles"), "old").unwrap();
    std::os::unix::fs::symlink(&real, bin.join("tiles")).unwrap();
    let path = std::env::join_paths([&old, &bin]).unwrap();
    assert_eq!(installed(&path, &real), bin.join("tiles"));
    assert_eq!(installed(&path, &bin.join("tiles")), bin.join("tiles"));
    let elsewhere = root.join("elsewhere/tiles");
    assert_eq!(installed(&path, &elsewhere), elsewhere);
    let off_path = std::env::join_paths([&old]).unwrap();
    assert_eq!(installed(&off_path, &real), real);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_update_points_the_scripts_at_the_new_tiles() {
    let (root, places) = home("follow");
    fs::create_dir_all(&places.fish_dir).unwrap();
    let old = Path::new("/opt/homebrew/bin/tiles");
    let new = root.join(".local/bin/tiles");
    apply(
        &plan(&places, &shell_is("zsh"), old, &of(&Harness::ALL))
            .unwrap()
            .edits,
    )
    .unwrap();
    // The new folder is on PATH, so no file needs to put it there.
    let path = format!("{}:/usr/bin:/bin", new.parent().unwrap().display());
    assert_eq!(
        follow(&places, &new, OsStr::new(&path)).unwrap(),
        [(places.script.clone(), true), (places.fish.clone(), true)]
    );
    assert_eq!(
        fs::read_to_string(&places.script).unwrap(),
        script(&new, &Harness::ALL, None)
    );
    assert_eq!(
        fs::read_to_string(&places.fish).unwrap(),
        fish(&new, &Harness::ALL, None)
    );
    // Setup there has nothing left to do.
    let env = |k: &str| match k {
        "SHELL" => Some("/bin/zsh".to_string()),
        "PATH" => Some(path.clone()),
        _ => None,
    };
    assert_eq!(
        plan(&places, &env, &new, &of(&Harness::ALL)).unwrap().edits,
        Vec::<Edit>::new()
    );
    assert_eq!(
        follow(&places, &new, OsStr::new(&path)).unwrap(),
        Vec::<(PathBuf, bool)>::new()
    );
    let _ = fs::remove_dir_all(root);
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn an_interactive_session_goes_through_tiles() {
    for (h, args) in [
        (Harness::Claude, ""),
        (Harness::Claude, "--resume"),
        (Harness::Claude, "-c --model fast"),
        (Harness::Claude, "fix the tests"),
        (Harness::Codex, ""),
        (Harness::Codex, "resume --last"),
        (Harness::Codex, "fork"),
        (Harness::Codex, "-m quick explain"),
        (Harness::Codex, "-c model=o3"),
        (Harness::OpenCode, ""),
        (Harness::OpenCode, "./project"),
        (Harness::OpenCode, "-c"),
        (Harness::Pi, ""),
        (Harness::Pi, "-c"),
        (Harness::Pi, "--mode text"),
        (Harness::Pi, "explain"),
        (Harness::Pi, "-- -p"),
    ] {
        assert!(!steps_aside(h, &words(args)), "{} {args}", h.name());
    }
    // A quoted prompt is one argument, never a subcommand.
    for h in Harness::ALL {
        assert!(
            !steps_aside(h, &["list the mcp servers".to_string()]),
            "{}",
            h.name()
        );
    }
}

#[test]
fn one_shot_scripted_and_management_uses_start_the_harness_untouched() {
    for (h, args) in [
        (Harness::Claude, "-p hi"),
        (Harness::Claude, "--print hi"),
        (Harness::Claude, "--output-format=json -p hi"),
        (Harness::Claude, "mcp list"),
        (Harness::Claude, "update"),
        (Harness::Claude, "accept-program /usr/bin/git"),
        (Harness::Claude, "--version"),
        (Harness::Claude, "-v"),
        (Harness::Claude, "--help"),
        (Harness::Codex, "exec fix it"),
        (Harness::Codex, "e fix it"),
        (Harness::Codex, "mcp add x"),
        (Harness::Codex, "login"),
        (Harness::Codex, "-V"),
        (Harness::OpenCode, "run hello"),
        (Harness::OpenCode, "serve"),
        (Harness::OpenCode, "auth login"),
        (Harness::OpenCode, "-v"),
        (Harness::Pi, "-p hi"),
        (Harness::Pi, "--mode json"),
        (Harness::Pi, "--mode=rpc"),
        (Harness::Pi, "install npm:x"),
        (Harness::Pi, "--list-models"),
        (Harness::Pi, "--export out.html"),
    ] {
        assert!(steps_aside(h, &words(args)), "{} {args}", h.name());
    }
}

#[test]
fn each_path_file_puts_the_folder_of_its_tiles_on_path_once_and_quoted() {
    let tiles = Path::new("/Users/o'neil/.local/bin/tiles");
    let dir = super::folder(tiles).unwrap();
    let sh = "case \":$PATH:\" in *:'/Users/o'\\''neil/.local/bin':*) ;; *) export PATH='/Users/o'\\''neil/.local/bin'\":$PATH\" ;; esac\n";
    let fished = "contains -- '/Users/o\\'neil/.local/bin' $PATH; or set -gx PATH '/Users/o\\'neil/.local/bin' $PATH\n";
    assert!(super::path_file(dir).ends_with(&format!(".\n{sh}")));
    assert!(super::fish_path_file(dir).ends_with(&format!(".\n{fished}")));
    // A v0.3.0 script refresh brings up carries the line itself.
    assert!(script(tiles, &[], Some(dir)).contains(&format!("\n{sh}function __tiles_start {{")));
    assert!(fish(tiles, &[], Some(dir)).contains(&format!("\n{fished}function __tiles_start")));
    assert!(!script(tiles, &[], None).contains("PATH="));
    // PATH cannot name a folder with a colon, nor a relative one.
    for tiles in ["/Users/a:b/bin/tiles", "tiles", "bin/tiles"] {
        assert_eq!(super::folder(Path::new(tiles)), None, "{tiles}");
    }
}

#[test]
fn the_plan_names_the_folder_only_when_path_does_not() {
    let (root, places) = home("path-folder");
    let tiles = root.join("bin/tiles");
    let env = |path: String| {
        move |k: &str| match k {
            "SHELL" => Some("/bin/zsh".to_string()),
            "PATH" => Some(path.clone()),
            _ => None,
        }
    };
    let off = plan(&places, &env("/usr/bin:/bin".into()), &tiles, &of(&[])).unwrap();
    assert_eq!(off.path, Some(root.join("bin")));
    let on = format!("/usr/bin:{}:/bin", root.join("bin").display());
    let on = plan(&places, &env(on), &tiles, &of(&[])).unwrap();
    assert_eq!(on.path, None);
    let _ = fs::remove_dir_all(&root);
}

/// The `shell.sh` a Tiles from before the PATH line wrote for `tiles`, a
/// path with no quote in it, and `harnesses`: wired, with no line that puts
/// the folder of `tiles` on `PATH`.
fn older_script(tiles: &Path, harnesses: &[&str]) -> String {
    let mut out = format!(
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
"#,
        tiles.display()
    );
    out.extend(
        harnesses
            .iter()
            .map(|h| format!("function {h} {{ __tiles_start {h} \"$@\"; }}\n")),
    );
    out
}

/// Where `command -v tiles` finds `tiles` in a new login shell of each zsh
/// and bash here, as a new terminal tab starts it, with `root` as `HOME`.
/// The shell prints a line of its own once its startup files are read, and
/// what follows it is what `command -v` found. What comes before it must be
/// what the same shell prints with a `HOME` that holds no Tiles files (an
/// empty `.zshrc` only, so zsh starts no new-user setup): what the machine
/// prints by itself, such as the sudo hint Ubuntu's `/etc/bash.bashrc`
/// gives a user in the sudo group, passes, and a line of Tiles' own fails.
fn new_tab_finds(root: &Path) -> Vec<(&'static str, String)> {
    const STARTED: &str = "tiles test: startup files read";
    let bare = PathBuf::from(format!("{}-bare", root.display()));
    fs::create_dir_all(&bare).unwrap();
    fs::write(bare.join(".zshrc"), "").unwrap();
    let out = ["/bin/zsh", "/bin/bash"]
        .into_iter()
        .filter(|s| Path::new(s).exists())
        .map(|shell| {
            let run = |home: &Path, line: &str| {
                let out = std::process::Command::new(shell)
                    .args([
                        "-l",
                        "-i",
                        "-c",
                        &format!("printf '%s\\n' '{STARTED}'; {line}"),
                    ])
                    .env_clear()
                    .env("HOME", home)
                    .env("PATH", "/usr/bin:/bin")
                    .env("TERM", "dumb")
                    .stdin(std::process::Stdio::null())
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let Some((before, after)) = stdout.split_once(&format!("{STARTED}\n")) else {
                    panic!("{shell} never ran {line}: {stdout:?}");
                };
                (before.to_string(), after.to_string())
            };
            let (host, _) = run(&bare, ":");
            let (before, found) = run(root, "command -v tiles");
            assert_eq!(
                before, host,
                "{shell}: the startup files printed this, beyond what the machine's own print"
            );
            (shell, found.trim().to_string())
        })
        .collect();
    let _ = fs::remove_dir_all(&bare);
    out
}

#[test]
fn an_update_rewrites_a_script_an_older_tiles_wrote_so_a_new_tab_finds_tiles() {
    let (root, places) = home("follow-older");
    let tiles = root.join(".local/bin/tiles");
    fs::create_dir_all(tiles.parent().unwrap()).unwrap();
    fs::write(&tiles, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tiles, fs::Permissions::from_mode(0o755)).unwrap();
    let rcs = [places.zshrc.clone(), places.bash_login[0].clone()];
    for rc in &rcs {
        fs::write(rc, block(&places.script, false)).unwrap();
    }
    fs::create_dir_all(places.script.parent().unwrap()).unwrap();
    fs::write(&places.script, older_script(&tiles, &["pi", "claude"])).unwrap();
    let shells = new_tab_finds(&root);
    assert!(!shells.is_empty(), "no zsh or bash here");
    for (shell, found) in &shells {
        assert_eq!(found, "", "{shell}, before the update");
    }

    assert_eq!(
        follow(&places, &tiles, OsStr::new("/usr/bin:/bin")).unwrap(),
        [(places.script.clone(), false)]
    );
    assert_eq!(
        fs::read_to_string(&places.script).unwrap(),
        script(&tiles, &[Harness::Pi, Harness::Claude], tiles.parent())
    );
    for (shell, found) in new_tab_finds(&root) {
        assert_eq!(found, tiles.display().to_string(), "{shell}");
    }
    for rc in &rcs {
        assert_eq!(
            fs::read_to_string(rc).unwrap(),
            block(&places.script, false)
        );
    }
    assert_eq!(
        follow(&places, &tiles, OsStr::new("/usr/bin:/bin")).unwrap(),
        Vec::<(PathBuf, bool)>::new()
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_update_leaves_a_file_tiles_did_not_write_where_its_scripts_go() {
    let (root, places) = home("follow-theirs");
    let tiles = root.join(".local/bin/tiles");
    let theirs = "# my own shell.sh\nexport EDITOR=vi\n";
    for path in [&places.script, &places.fish] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, theirs).unwrap();
    }
    assert_eq!(
        follow(&places, &tiles, OsStr::new("/usr/bin:/bin")).unwrap(),
        Vec::<(PathBuf, bool)>::new()
    );
    for path in [&places.script, &places.fish] {
        assert_eq!(fs::read_to_string(path).unwrap(), theirs);
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_refresh_leaves_a_script_for_another_tiles_and_a_file_tiles_did_not_write() {
    let (root, places) = home("refresh-others");
    let this = root.join(".local/bin/tiles");
    let other = root.join("old/tiles");
    for t in [&this, &other] {
        fs::create_dir_all(t.parent().unwrap()).unwrap();
        fs::write(t, "#!/bin/sh\n").unwrap();
    }
    fs::create_dir_all(places.script.parent().unwrap()).unwrap();
    fs::create_dir_all(places.fish.parent().unwrap()).unwrap();
    let theirs = "# my own fish file\nset -gx EDITOR vi\n";
    fs::write(&places.script, older_script(&other, &["pi"])).unwrap();
    fs::write(&places.fish, theirs).unwrap();
    assert_eq!(
        refresh(&places, &this, OsStr::new("/usr/bin:/bin")).unwrap(),
        Vec::<PathBuf>::new()
    );
    assert_eq!(
        fs::read_to_string(&places.script).unwrap(),
        older_script(&other, &["pi"])
    );
    assert_eq!(fs::read_to_string(&places.fish).unwrap(), theirs);
    assert_eq!(
        refresh(&places, &other, OsStr::new("/usr/bin:/bin")).unwrap(),
        std::slice::from_ref(&places.script)
    );
    // Its folder is off PATH and no Tiles file keeps it there, so the
    // script gets the line that does.
    assert_eq!(
        fs::read_to_string(&places.script).unwrap(),
        script(&other, &[Harness::Pi], other.parent())
    );
    // A v0.3.0 script whose folder is on PATH, as Homebrew's is, is
    // already as this version writes it.
    fs::write(&places.script, older_script(&other, &["pi"])).unwrap();
    let path = format!("{}:/usr/bin", other.parent().unwrap().display());
    assert_eq!(
        refresh(&places, &other, OsStr::new(&path)).unwrap(),
        Vec::<PathBuf>::new()
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn shell_off_names_tiles_shell_on_by_name_unless_tiles_leaves_path() {
    let (root, places) = home("off-line");
    let start = "Open a new terminal tab: claude, codex, opencode and pi start plain there. \
                 Installs and updates leave them so;";
    let bare = format!("{start} tiles shell on wires them again.");
    let tiles = root.join(".local/bin/tiles");
    let dir = tiles.parent().unwrap();
    let off_path = OsStr::new("/usr/bin:/bin");
    assert_eq!(wired_tiles(&places), None);
    assert_eq!(off_line(None, &root), bare);
    // A file at that place Tiles did not write names nothing.
    fs::create_dir_all(places.script.parent().unwrap()).unwrap();
    fs::write(
        &places.script,
        format!("export PATH={}:$PATH\n", dir.display()),
    )
    .unwrap();
    assert_eq!(wired_tiles(&places), None);
    // A script v0.3.0 wrote, brought up with the line that puts the folder
    // on PATH, which no startup file reads, so shell off keeps nothing in
    // its place: tiles by its full path, under the home folder named with
    // `~`, though this tab's PATH names the folder.
    fs::write(&places.script, script(&tiles, &[Harness::Pi], Some(dir))).unwrap();
    let wired = wired_tiles(&places).unwrap();
    assert_eq!(wired, (tiles.clone(), true));
    undo(&places, false).unwrap();
    let here = format!("{}:/usr/bin", dir.display());
    assert_eq!(
        lost_tiles(&places, wired, Some(Kind::Zsh), OsStr::new(&here)),
        Some(tiles.clone())
    );
    assert_eq!(
        off_line(Some(&tiles), &root),
        format!("{start} ~/.local/bin/tiles shell on wires them again.")
    );
    // Setup's own files keep the folder on PATH: tiles shell on by name.
    fs::write(&places.path_sh, super::path_file(dir)).unwrap();
    fs::write(&places.zshrc, super::path_block(&places.path_sh, false)).unwrap();
    assert_eq!(
        lost_tiles(&places, (tiles.clone(), false), Some(Kind::Zsh), off_path),
        None
    );
    // A tcsh or other login shell Tiles does not wire, or $SHELL unset,
    // reads none of those files: tiles by its full path.
    assert_eq!(
        lost_tiles(&places, (tiles.clone(), false), None, off_path),
        Some(tiles.clone())
    );
    // A script with no PATH line, its folder on PATH without Tiles, as
    // Homebrew's is: by name too.
    fs::remove_file(&places.path_sh).unwrap();
    let brew = Path::new("/opt/homebrew/bin/tiles");
    fs::write(&places.script, script(brew, &[Harness::Pi], None)).unwrap();
    let wired = wired_tiles(&places).unwrap();
    assert_eq!(wired, (brew.to_path_buf(), false));
    assert_eq!(
        lost_tiles(
            &places,
            wired,
            Some(Kind::Zsh),
            OsStr::new("/opt/homebrew/bin:/usr/bin")
        ),
        None
    );
    let _ = fs::remove_dir_all(&root);
}

/// `tiles shell off` after a v0.3.0 script was brought up with the line
/// that puts the folder of `tiles` on `PATH`: the line moves to setup's
/// PATH files, which shell off keeps, read in place of each harness block,
/// so a new tab, and setup run again in this one, still find `tiles`. A
/// dry run changes nothing.
#[test]
fn shell_off_keeps_the_path_line_a_refreshed_v0_3_0_script_held() {
    let (root, places) = home("off-v030");
    let tiles = root.join(".local/bin/tiles");
    let dir = tiles.parent().unwrap();
    fs::create_dir_all(places.script.parent().unwrap()).unwrap();
    fs::create_dir_all(places.fish.parent().unwrap()).unwrap();
    fs::write(&places.script, script(&tiles, &[Harness::Pi], Some(dir))).unwrap();
    fs::write(&places.fish, fish(&tiles, &[Harness::Pi], Some(dir))).unwrap();
    let mine = "export EDITOR=vi\n";
    fs::write(
        &places.zshrc,
        format!("{mine}\n{}", block(&places.script, false)),
    )
    .unwrap();
    fs::write(&places.bash_login[2], block(&places.script, true)).unwrap();
    let d = dir.display();
    let sh = places.path_sh.display();
    let read = |guard: &str| {
        format!(
            "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it\nif {guard}[ -r '{sh}' ]; then . '{sh}'; fi\n"
        )
    };
    // A .bashrc that already reads the PATH file only loses its block.
    let bashrc = format!("{mine}\n{}\n{}", read(""), block(&places.script, false));
    fs::write(&places.bashrc, &bashrc).unwrap();

    let (zshrc, profile, rc) = (
        places.zshrc.display(),
        places.bash_login[2].display(),
        places.bashrc.display(),
    );
    let said = |done: &[Undone], dry_run: bool| -> Vec<String> {
        done.iter().map(|u| u.describe(dry_run)).collect()
    };
    let dry = undo(&places, true).unwrap();
    assert_eq!(
        said(&dry, true),
        [
            format!("would write {sh}, which keeps tiles on PATH"),
            format!(
                "would write {}, which keeps tiles on PATH",
                places.path_fish.display()
            ),
            format!("would replace the Tiles lines in {zshrc} with two that keep tiles on PATH"),
            format!("would remove the Tiles lines from {rc}"),
            format!("would replace the Tiles lines in {profile} with two that keep tiles on PATH"),
            format!("would delete {}", places.script.display()),
            format!("would delete {}", places.fish.display()),
        ]
    );
    assert!(!places.path_sh.exists() && !places.path_fish.exists());

    let done = undo(&places, false).unwrap();
    assert_eq!(
        said(&done, false),
        [
            format!("wrote {sh}, which keeps tiles on PATH"),
            format!(
                "wrote {}, which keeps tiles on PATH",
                places.path_fish.display()
            ),
            format!("replaced the Tiles lines in {zshrc} with two that keep tiles on PATH"),
            format!("removed the Tiles lines from {rc}"),
            format!("replaced the Tiles lines in {profile} with two that keep tiles on PATH"),
            format!("deleted {}", places.script.display()),
            format!("deleted {}", places.fish.display()),
        ]
    );
    assert_eq!(
        fs::read_to_string(&places.bashrc).unwrap(),
        format!("{mine}\n{}", read(""))
    );
    assert_eq!(
        fs::read_to_string(&places.path_sh).unwrap(),
        format!(
            "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it.\n# The case line puts the folder of tiles on PATH when PATH does not name it.\ncase \":$PATH:\" in *:'{d}':*) ;; *) export PATH='{d}'\":$PATH\" ;; esac\n"
        )
    );
    assert_eq!(
        fs::read_to_string(&places.path_fish).unwrap(),
        format!(
            "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it.\n# The contains line puts the folder of tiles on PATH.\ncontains -- '{d}' $PATH; or set -gx PATH '{d}' $PATH\n"
        )
    );
    assert_eq!(
        fs::read_to_string(&places.zshrc).unwrap(),
        format!("{mine}\n{}", read(""))
    );
    assert_eq!(
        fs::read_to_string(&places.bash_login[2]).unwrap(),
        read("[ -n \"$BASH_VERSION\" ] && ")
    );

    // Setup run again in the tab whose PATH names the folder only through
    // the deleted script keeps it there, for every shell.
    let here = format!("{d}:/usr/bin:/bin");
    let env = |k: &str| match k {
        "SHELL" => Some("/bin/zsh".to_string()),
        "PATH" => Some(here.clone()),
        _ => None,
    };
    let p = plan(&places, &env, &tiles, &of(&[Harness::Pi])).unwrap();
    apply(&p.edits).unwrap();
    for shell in [Kind::Zsh, Kind::Bash, Kind::Fish] {
        assert!(places.keeps(dir, Some(shell)), "{shell:?}");
    }
    let _ = fs::remove_dir_all(&root);
}

/// ADR-192: the plan `tiles setup --auto` makes after `tiles shell off`
/// keeps only what puts `tiles` on `PATH`, which `tiles shell off` keeps
/// too: no startup file gets the harness lines and no script is written.
#[test]
fn a_plan_for_a_shell_turned_off_only_puts_tiles_on_path() {
    let (root, places) = home("plan-off");
    fs::write(&places.zshrc, "export EDITOR=vi\n").unwrap();
    let tiles = root.join(".local/bin/tiles");
    let env = |k: &str| match k {
        "SHELL" => Some("/bin/zsh".to_string()),
        "PATH" => Some("/usr/bin:/bin".to_string()),
        _ => None,
    };
    let full = plan(&places, &env, &tiles, &of(&[Harness::Pi])).unwrap();
    assert_eq!(full.edits.len(), 4, "{:?}", full.edits);
    let off = full.off();
    let dir = tiles.parent().unwrap();
    assert_eq!(
        off.edits,
        vec![
            Edit::Write(places.path_sh.clone(), super::path_file(dir)),
            Edit::Append(
                places.zshrc.clone(),
                super::path_block(&places.path_sh, false)
            ),
        ]
    );
    assert_eq!(off.files, std::slice::from_ref(&places.zshrc));
    assert_eq!(off.wired, vec![]);
    assert_eq!(off.path.as_deref(), Some(dir));
    apply(&off.edits).unwrap();
    let zshrc = fs::read_to_string(&places.zshrc).unwrap();
    assert!(zshrc.contains(&super::path_block(&places.path_sh, false)));
    assert!(!zshrc.contains(super::MARK), "{zshrc}");
    assert!(!places.script.exists());
    let _ = fs::remove_dir_all(root);
    // With tiles on PATH and nothing kept, nothing is left to do.
    let (root, places) = home("plan-off-on-path");
    fs::write(&places.zshrc, "export EDITOR=vi\n").unwrap();
    assert_eq!(plan_for(&places, "zsh").unwrap().off().edits, vec![]);
    let _ = fs::remove_dir_all(root);
}

/// ADR-192: `tiles shell on` says each change, or with `--dry-run` each
/// it would make, then how to use it; with nothing to change, that Tiles is
/// already there.
#[test]
fn shell_on_says_each_change_then_how_to_use_it() {
    let (root, places) = home("on-lines");
    fs::write(&places.zshrc, "export EDITOR=vi\n").unwrap();
    let wire = plan_for(&places, "zsh").unwrap();
    let writes = format!("{}", places.script.display());
    let adds = format!("2 lines to the end of {}", places.zshrc.display());
    assert_eq!(
        on_lines(Some(&wire), true),
        vec![format!("would write {writes}"), format!("would add {adds}")]
    );
    assert_eq!(
        on_lines(Some(&wire), false),
        vec![
            format!("wrote {writes}"),
            format!("added {adds}"),
            "Added Tiles to zsh. Open a new terminal tab: claude, codex, opencode and pi, typed there, start with Tiles."
                .to_string(),
        ]
    );
    apply(&wire.edits).unwrap();
    assert_eq!(
        on_lines(plan_for(&places, "zsh").as_ref(), false),
        vec!["Nothing to add: Tiles is already in zsh.".to_string()]
    );
    let none = plan(&places, &shell_is("zsh"), Path::new(TILES), &of(&[])).unwrap();
    assert_eq!(
        on_lines(Some(&none), false).last().unwrap(),
        "Added Tiles to zsh. No coding tool Tiles supports is on PATH yet; tiles setup adds one installed later."
    );
    assert_eq!(
        on_lines(None, false),
        vec![
            "No zsh, bash or fish found: start each session with tiles run, such as tiles run claude."
                .to_string()
        ]
    );
    let _ = fs::remove_dir_all(root);
}
