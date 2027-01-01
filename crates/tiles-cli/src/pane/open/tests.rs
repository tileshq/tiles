//! Each opener's command, built from a terminal's own variables and run by a
//! fake that records it; nothing here starts a program.

use std::cell::RefCell;
use std::collections::HashMap;

use tiles_term::detect::Terminal;

use super::{
    Above, Cmd, ENV, GHOSTTY, GHOSTTY_MIN, ITERM2, NOT_SEEN, Opened, PS, Place, Start,
    ghostty_at_least, open, server_env, split,
};

const PID: u32 = 400;
const LINE: &str = "/opt/tiles pane a1b2c3 --agent /dev/pts/7";

fn start(program: &[&str]) -> Start {
    Start {
        vars: Vec::new(),
        program: program.iter().map(|w| (*w).to_string()).collect(),
        address: "/dev/pts/7".into(),
    }
}

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |k| map.get(k).cloned()
}

/// Opens with `pairs` as the environment, by the opener as built whether or
/// not [`open`] runs it there (ADR-197); `reply` answers each command.
/// Returns where, how it ended, and the commands run, `ps` left out.
fn opened(
    pairs: &[(&str, &str)],
    reply: impl Fn(&Cmd) -> Result<String, String>,
) -> (Place, Opened, Vec<Cmd>) {
    let env = env(pairs);
    let ran = RefCell::new(Vec::new());
    let run = |cmd: &Cmd| {
        if cmd.program != PS {
            ran.borrow_mut().push(cmd.clone());
        }
        reply(cmd)
    };
    let place = Place::of(&env).unwrap();
    let how = split(
        place,
        &start(&["/opt/tiles", "pane", "a1b2c3"]),
        &env,
        &run,
        PID,
    );
    (place, how, ran.into_inner())
}

#[allow(clippy::unnecessary_wraps)] // The type a command's runner has.
fn fine(_: &Cmd) -> Result<String, String> {
    Ok(String::new())
}

fn spelled(cmd: &Cmd) -> String {
    let mut out = cmd.program.clone();
    for a in &cmd.args {
        out.push_str(" | ");
        out.push_str(a);
    }
    out
}

/// A session with one ancestor, the wrapper's, on ttys003, and the
/// terminal's own shell on ttys001 under the program `top`.
fn processes(top: &str) -> impl Fn(&Cmd) -> Option<String> {
    let top = top.to_string();
    move |cmd: &Cmd| {
        if cmd.program != PS {
            return None;
        }
        Some(match cmd.args.last().map(String::as_str) {
            Some("400") => "  390 ??       /opt/tiles mcp\n".into(),
            Some("390") => "  380 ttys003  claude\n".into(),
            Some("380") => "  370 ttys001  /opt/tiles run claude\n".into(),
            Some("370") => "    9 ttys001  -zsh\n".into(),
            Some("9") => format!("    1 ??       {top}\n"),
            _ => String::new(),
        })
    }
}

const GHOSTTY_APP: &str = "/Applications/Ghostty.app/Contents/MacOS/ghostty";

fn by_hand(how: Opened) -> String {
    match how {
        Opened::ByHand(why) => why,
        Opened::Split | Opened::Kept(_) => panic!("a split opened"),
        Opened::Unanswered => panic!("the terminal did not answer"),
    }
}

#[test]
fn herdr_splits_its_own_pane_and_runs_the_command_in_the_new_one() {
    let herdr = [
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("HERDR_BIN_PATH", "/opt/herdr"),
    ];
    let reply = |cmd: &Cmd| {
        Ok(if cmd.args[1] == "split" {
            r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.to_string()
        } else {
            String::new()
        })
    };
    let (place, how, ran) = opened(&herdr, reply);
    assert_eq!((place, how), (Place::Herdr, Opened::Split));
    let ran: Vec<String> = ran.iter().map(spelled).collect();
    assert_eq!(
        ran,
        [
            "/opt/herdr | pane | split | --pane | w1:p1 | --direction | right | --no-focus".into(),
            format!("/opt/herdr | pane | run | w1:p2 | exec {LINE}"),
        ]
    );
}

#[test]
fn herdr_closes_a_split_it_cannot_use_and_trusts_no_id_that_is_not_one() {
    let herdr = [("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")];
    let (_, how, ran) = opened(&herdr, |cmd: &Cmd| match cmd.args[1].as_str() {
        "split" => Ok(r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.into()),
        "run" => Err("herdr failed: no".into()),
        _ => Ok(String::new()),
    });
    assert_eq!(by_hand(how), "herdr failed: no");
    assert_eq!(spelled(&ran[2]), "herdr | pane | close | w1:p2");
    for said in [
        "",
        "{}",
        "not json",
        r#"{"result":{"pane":{"pane_id":"--all"}}}"#,
        r#"{"result":{"pane":{"pane_id":"w1:p2; rm"}}}"#,
        // Its own pane: running there would type into the agent.
        r#"{"result":{"pane":{"pane_id":"w1:p1"}}}"#,
    ] {
        let (_, how, ran) = opened(&herdr, |_: &Cmd| Ok(said.to_string()));
        assert_eq!(
            by_hand(how),
            "herdr opened a split but did not say which, so it stays empty; close it"
        );
        assert_eq!(ran.len(), 1, "{said}");
    }
    let (_, how, ran) = opened(&[("TERM_PROGRAM", "herdr")], fine);
    assert_eq!(by_hand(how), "HERDR_PANE_ID is not set");
    assert_eq!(ran, []);
}

/// What a terminal sets for the sessions in it, and the opener it has.
const OUTER: [&[(&str, &str)]; 11] = [
    &[
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "1"),
        ("KITTY_LISTEN_ON", "unix:/k"),
    ],
    &[
        ("TERM", "xterm-ghostty"),
        ("TERM_PROGRAM", "ghostty"),
        ("TERM_PROGRAM_VERSION", "1.4.0"),
    ],
    &[
        ("TERM_PROGRAM", "iTerm.app"),
        ("ITERM_SESSION_ID", "w0t0p0:A"),
    ],
    &[("TERM_PROGRAM", "WezTerm"), ("WEZTERM_PANE", "1")],
    &[
        ("TERM", "xterm-rex"),
        ("TERM_PROGRAM", "rex"),
        ("REX_BLOCK", "b"),
    ],
    &[
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("HERDR_SOCKET_PATH", "/h"),
    ],
    &[("TERM_PROGRAM", "vscode")],
    &[("TERM_PROGRAM", "WarpTerminal"), ("WARP_SESSION_ID", "1")],
    &[("TERM_PROGRAM", "Apple_Terminal")],
    &[("TERM", "xterm"), ("XTERM_VERSION", "XTerm(390)")],
    &[("TERM", "xterm-kitty"), ("TILES_TERMINAL", "kitty")],
];

// tmux hands on the variables of the terminal it was started in, and its own
// over them.
#[test]
fn in_tmux_nothing_is_run_whatever_terminal_it_is_in() {
    const TMUX: [(&str, &str); 2] = [("TMUX", "/tmp/t,1,0"), ("TMUX_PANE", "%3")];
    // 3.2 and newer, whatever its default-terminal; and an older one, which
    // leaves TERM_PROGRAM as it found it.
    let own: [&[(&str, &str)]; 8] = [
        &[("TERM", "tmux-256color"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "screen-256color"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "xterm-ghostty"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "xterm-rex"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "wezterm"), ("TERM_PROGRAM", "tmux")],
        &[("TERM", "tmux-256color")],
        &[("TERM", "screen-256color")],
    ];
    for outer in OUTER {
        for inner in own {
            let pairs = [outer, &TMUX, inner].concat();
            let never = |_: &Cmd| -> Result<String, String> { panic!("ran in {pairs:?}") };
            let (place, how, ran) = opened(&pairs, never);
            assert_eq!(place, Place::Tmux, "{pairs:?}");
            assert!(by_hand(how).starts_with("tmux shows no pictures, so the pane would stay"));
            assert_eq!(ran, []);
        }
    }
    // Reached over ssh, TERM is all that is left of it.
    let far = env(&[("TERM", "tmux-256color")]);
    assert_eq!(Place::of(&far), Ok(Place::Tmux));
    // GNU screen names itself as an old tmux does, and has no TMUX.
    let screen = env(&[("TERM", "screen-256color"), ("STY", "1.pts")]);
    assert_eq!(Place::of(&screen), Ok(Place::Terminal(Terminal::Unknown)));
}

// Each of these is a session in tmux or one in a terminal started from a tmux
// shell, which its variables do not tell apart.
#[test]
fn where_it_may_be_tmux_nothing_is_run_and_the_reason_says_so() {
    const TMUX: (&str, &str) = ("TMUX", "/tmp/t,1,0");
    for pairs in [
        &[("TERM", "xterm-kitty"), ("TERM_PROGRAM", "tmux"), TMUX][..],
        &[("TERM", "alacritty"), ("TERM_PROGRAM", "tmux"), TMUX],
        &[("TERM", "foot"), ("TERM_PROGRAM", "tmux"), TMUX],
        &[
            ("TERM", "xterm-kitty"),
            TMUX,
            ("KITTY_WINDOW_ID", "1"),
            ("KITTY_LISTEN_ON", "unix:/k"),
        ],
        &[("TERM", "alacritty"), TMUX],
        &[("TERM", "foot-direct"), TMUX],
        &[("TERM", "xterm-256color"), TMUX],
        &[
            ("TERM", "xterm-256color"),
            ("TERM_PROGRAM", "tmux"),
            ("ZELLIJ", "0"),
            TMUX,
        ],
    ] {
        let never = |_: &Cmd| -> Result<String, String> { panic!("ran in {pairs:?}") };
        let (place, how, _) = opened(pairs, never);
        assert_eq!(place, Place::Terminal(Terminal::Unknown), "{pairs:?}");
        let why = by_hand(how);
        assert!(
            why.contains("If this session is in tmux, the pane would stay blank there"),
            "{why}"
        );
    }
}

// Each of these names itself over the tmux whose shell it was started from.
#[test]
fn a_terminal_started_from_a_tmux_shell_is_not_called_tmux() {
    const TMUX: [(&str, &str); 2] = [("TMUX", "/tmp/t,1,0"), ("TMUX_PANE", "%3")];
    for own in [
        &[("TERM", "xterm-ghostty"), ("TERM_PROGRAM", "ghostty")][..],
        &[("TERM", "xterm-rex"), ("TERM_PROGRAM", "rex")],
        &[("TERM", "wezterm"), ("TERM_PROGRAM", "WezTerm")],
        &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "vscode")],
    ] {
        let (place, how, _) = opened(&[own, &TMUX].concat(), fine);
        assert_eq!(place, Place::Terminal(Terminal::Unknown), "{own:?}");
        assert!(!by_hand(how).contains("tmux shows no pictures"), "{own:?}");
    }
    let herdr = [&[("TERM_PROGRAM", "herdr")][..], &TMUX].concat();
    assert_eq!(Place::of(&env(&herdr)), Ok(Place::Herdr));
    // With no tmux around them they are named as ever.
    for (term, terminal) in [
        ("xterm-kitty", Terminal::Kitty),
        ("alacritty", Terminal::Alacritty),
        ("foot", Terminal::Foot),
    ] {
        let pairs = [("TERM", term)];
        assert_eq!(Place::of(&env(&pairs)), Ok(Place::Terminal(terminal)));
        let (_, how, _) = opened(&pairs, fine);
        assert!(!by_hand(how).contains("tmux"), "{term}");
    }
}

#[test]
fn rex_splits_its_own_block() {
    let (place, how, ran) = opened(
        &[
            ("TERM_PROGRAM", "rex"),
            ("REX_BLOCK", "block:1"),
            ("REX_BIN_DIR", "/Applications/Rex.app/bin/"),
        ],
        fine,
    );
    assert_eq!(
        (place, how),
        (Place::Terminal(Terminal::Rex), Opened::Split)
    );
    assert_eq!(
        spelled(&ran[0]),
        "/Applications/Rex.app/bin/rex | split | --block | block:1 | --split | right | -- | \
         /opt/tiles | pane | a1b2c3 | --agent | /dev/pts/7"
    );
    let (_, how, _) = opened(&[("TERM_PROGRAM", "rex")], fine);
    assert_eq!(by_hand(how), "REX_BLOCK is not set");
}

// The choice of 22 December 2026: the pane opens only as a split of the
// agent's own terminal, so Orca is never split and gets the command, whatever
// terminal it was started from.
#[test]
fn orca_gets_the_command() {
    for pairs in [
        &[("TERM_PROGRAM", "Orca"), ("ORCA_TERMINAL_HANDLE", "t")][..],
        &[
            ("TERM_PROGRAM", "Orca"),
            ("TILES_TERMINAL", "kitty"),
            ("KITTY_WINDOW_ID", "1"),
            ("KITTY_LISTEN_ON", "unix:/k"),
        ][..],
    ] {
        let (place, how, ran) = opened(pairs, fine);
        assert_eq!(place, Place::Terminal(Terminal::Unknown), "{pairs:?}");
        assert_eq!(by_hand(how), "it has no command that splits it");
        assert_eq!(ran, [], "{pairs:?}");
    }
}

const WEZTERM: [(&str, &str); 2] = [("TERM_PROGRAM", "WezTerm"), ("WEZTERM_PANE", "4")];

/// What `wezterm cli list --format json` prints, with this session in pane 4.
const WEZTERM_LIST: &str = r#"[
    {"window_id":0,"tab_id":0,"pane_id":3,"title":"zsh","tty_name":"/dev/ttys008"},
    {"window_id":0,"tab_id":1,"pane_id":4,"title":"claude","tty_name":"/dev/ttys001"}]"#;

#[test]
fn wezterm_splits_its_own_pane_and_gives_the_focus_back() {
    let tree = processes("wezterm-gui");
    let (place, how, ran) = opened(&WEZTERM, |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| WEZTERM_LIST.into()))
    });
    assert_eq!(
        (place, how),
        (Place::Terminal(Terminal::Wezterm), Opened::Split)
    );
    let ran: Vec<String> = ran.iter().map(spelled).collect();
    assert_eq!(
        ran,
        [
            "wezterm | cli | --no-auto-start | list | --format | json",
            "wezterm | cli | --no-auto-start | split-pane | --pane-id | 4 | --right | -- | \
             /opt/tiles | pane | a1b2c3 | --agent | /dev/pts/7",
            "wezterm | cli | --no-auto-start | activate-pane | --pane-id | 4",
        ]
    );
}

// kitty's `launch --help`: `--match` matches tabs, whose field for a window
// in them is `window_id`; `--next-to` matches windows, whose field is `id`.
#[test]
fn kitty_launches_over_its_socket_and_never_over_the_terminal() {
    let (place, how, ran) = opened(
        &[
            ("TERM", "xterm-kitty"),
            ("KITTY_WINDOW_ID", "2"),
            ("KITTY_LISTEN_ON", "unix:/tmp/kitty-9"),
        ],
        fine,
    );
    assert_eq!(
        (place, how),
        (Place::Terminal(Terminal::Kitty), Opened::Split)
    );
    assert_eq!(
        spelled(&ran[0]),
        "kitten | @ | --to | unix:/tmp/kitty-9 | launch | --match | window_id:2 | --next-to | \
         id:2 | --location=vsplit | --keep-focus | -- | /opt/tiles | pane | a1b2c3 | --agent | /dev/pts/7"
    );
    assert_eq!(ran.len(), 1);
    for off in [
        &[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "2")][..],
        &[("TERM", "xterm-kitty"), ("KITTY_LISTEN_ON", "fd:5")][..],
    ] {
        let (_, how, ran) = opened(off, fine);
        assert!(by_hand(how).contains("allow_remote_control socket-only"));
        assert_eq!(ran, []);
    }
    let (_, how, ran) = opened(
        &[("TERM", "xterm-kitty"), ("KITTY_LISTEN_ON", "unix:/k")],
        fine,
    );
    assert_eq!(by_hand(how), "KITTY_WINDOW_ID is not set");
    assert_eq!(ran, []);
}

/// kitty 0.32.2's `kitten @ launch` exits 1 with this on its standard error
/// for an option it does not know (seen live under Xvfb).
const OLD_KITTEN: &str = "kitten failed: Error: Unknown option: --next-to";

#[test]
fn a_kitty_without_next_to_is_asked_again_without_it_and_nothing_else_is() {
    let kitty = [
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "2"),
        ("KITTY_LISTEN_ON", "unix:/tmp/kitty-9"),
    ];
    let old = |cmd: &Cmd| {
        if cmd.args.iter().any(|a| a == "--next-to") {
            Err(OLD_KITTEN.to_string())
        } else {
            Ok(String::new())
        }
    };
    let (_, how, ran) = opened(&kitty, old);
    assert_eq!(how, Opened::Split);
    assert_eq!(
        ran.iter().map(spelled).collect::<Vec<_>>(),
        [
            "kitten | @ | --to | unix:/tmp/kitty-9 | launch | --match | window_id:2 | --next-to | \
             id:2 | --location=vsplit | --keep-focus | -- | /opt/tiles | pane | a1b2c3 | --agent | /dev/pts/7",
            "kitten | @ | --to | unix:/tmp/kitty-9 | launch | --match | window_id:2 | \
             --location=vsplit | --keep-focus | -- | /opt/tiles | pane | a1b2c3 | --agent | /dev/pts/7",
        ]
    );
    // The second answer is the answer: a kitty that fails it too splits nothing.
    let (_, how, ran) = opened(&kitty, |cmd: &Cmd| {
        Err(if cmd.args.iter().any(|a| a == "--next-to") {
            OLD_KITTEN.to_string()
        } else {
            "kitten failed: Error: No matching windows".to_string()
        })
    });
    assert_eq!(by_hand(how), "kitten failed: Error: No matching windows");
    assert_eq!(ran.len(), 2);
    // Any other failure is the answer at once: no second launch.
    let (_, how, ran) = opened(&kitty, |_: &Cmd| {
        Err("kitten failed: Error: No matching windows".to_string())
    });
    assert_eq!(by_hand(how), "kitten failed: Error: No matching windows");
    assert_eq!(ran.len(), 1);
}

#[test]
fn iterm2_is_told_this_session_by_its_ttys_alone() {
    let iterm = [
        ("TERM_PROGRAM", "iTerm.app"),
        ("ITERM_SESSION_ID", "w0t1p0:ABC-1"),
    ];
    let tree = processes("iTerm2");
    let (place, how, ran) = opened(&iterm, |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| "ok\n".into()))
    });
    assert_eq!(
        (place, how),
        (Place::Terminal(Terminal::Iterm2), Opened::Split)
    );
    assert_eq!(ran[0].program, "/usr/bin/osascript");
    assert_eq!(ran[0].args[..2], ["-e", ITERM2]);
    assert_eq!(ran[0].args[2..], [LINE, "/dev/ttys003", "/dev/ttys001"]);
    let (_, how, _) = opened(&iterm, |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| "gone\n".into()))
    });
    assert!(by_hand(how).contains("no session on this terminal"));
}

#[test]
fn ghostty_splits_the_pane_on_this_sessions_tty() {
    let ghostty = [
        ("TERM_PROGRAM", "ghostty"),
        ("TERM_PROGRAM_VERSION", "1.4.0"),
    ];
    let tree = processes(GHOSTTY_APP);
    let (place, how, ran) = opened(&ghostty, |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| match cmd.args[5].as_str() {
            "list" => "A\t/dev/ttys008\nB\t/dev/ttys001\n".into(),
            _ => "ok\n".into(),
        }))
    });
    assert_eq!(
        (place, how),
        (Place::Terminal(Terminal::Ghostty), Opened::Split)
    );
    assert_eq!(ran[0].args[..4], ["-l", "JavaScript", "-e", GHOSTTY]);
    assert_eq!(ran[0].args[4..], ["9", "list"]);
    assert_eq!(ran[1].args[4..7], ["9", "split", "B"]);
    assert_eq!(
        ran[1].args[8..],
        [
            "/opt/tiles pane a1b2c3 --linked",
            "TILES_PANE_LINE=/dev/pts/7"
        ]
    );
}

/// Ghostty's id of the terminal a split of a test's is.
const GHOSTTY_SPLIT: &str = "5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77";

// ADR-224: Ghostty keeps a split that was given a command open after it
// ends, so the pane in it has to close it, and can only once it is told
// which terminal it is in: the one Ghostty named as it split, in the Ghostty
// that is this session's ancestor.
#[test]
fn a_ghostty_split_that_names_its_terminal_is_one_the_pane_closes() {
    let ghostty = [("TERM_PROGRAM", "ghostty")];
    let split = |said: &'static str| {
        let tree = processes(GHOSTTY_APP);
        opened(&ghostty, move |cmd: &Cmd| {
            Ok(tree(cmd).unwrap_or_else(|| match cmd.args[5].as_str() {
                "list" => "B\t/dev/ttys001\n".into(),
                _ => said.into(),
            }))
        })
        .1
    };
    let kept = super::Kept::new(9, GHOSTTY_SPLIT).unwrap();
    assert_eq!(
        (kept.ghostty, kept.terminal.as_str()),
        (9, GHOSTTY_SPLIT),
        "Ghostty's process and its terminal"
    );
    assert_eq!(
        split("ok\t5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77\n"),
        Opened::Kept(kept)
    );
    // A split whose terminal Ghostty did not name, or named by nothing an
    // id could be, is open all the same; Ghostty then keeps it after the
    // pane until a key is pressed.
    for unnamed in ["ok\n", "ok\t\n", "ok\ta b\n", "ok\t$(id)\n", "ok\t../x\n"] {
        assert_eq!(split(unnamed), Opened::Split, "{unnamed:?}");
    }
    assert!(by_hand(split("okay\tA\n")).contains("did not open the split"));
    assert!(by_hand(split("\n")).contains("did not open the split"));
}

#[test]
fn only_what_ghostty_could_have_named_is_a_split_to_close() {
    use super::Kept;
    assert!(Kept::new(9, GHOSTTY_SPLIT).is_some());
    assert!(Kept::new(9, &"a".repeat(64)).is_some());
    assert_eq!(Kept::new(9, &"a".repeat(65)), None, "longer than any id");
    assert_eq!(Kept::new(0, GHOSTTY_SPLIT), None, "no process");
    for bad in ["", " ", "a b", "a\tb", "a;b", "$(id)", "a/b", "\u{e9}"] {
        assert_eq!(Kept::new(9, bad), None, "{bad:?}");
    }
}

#[test]
fn closing_a_split_asks_ghostty_for_that_terminal_alone() {
    use super::{Kept, close};
    let kept = Kept::new(9, GHOSTTY_SPLIT).unwrap();
    let ran = RefCell::new(Vec::new());
    let closed = close(&kept, &|cmd: &Cmd| {
        ran.borrow_mut().push(cmd.clone());
        Ok("ok\n".into())
    });
    assert_eq!(closed, Ok(()));
    let ran = ran.into_inner();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].program, "/usr/bin/osascript");
    assert_eq!(ran[0].args[..4], ["-l", "JavaScript", "-e", GHOSTTY]);
    assert_eq!(ran[0].args[4..], ["9", "close", GHOSTTY_SPLIT]);
    // What the script says of a Ghostty that refused or did not answer is
    // handed on, and anything but its `ok` is no close.
    let refused =
        |_: &Cmd| -> Result<String, String> { Err("Ghostty refused the request (-1728)".into()) };
    assert_eq!(
        close(&kept, &refused),
        Err("Ghostty refused the request (-1728)".into())
    );
    let silent = |_: &Cmd| -> Result<String, String> { Ok(String::new()) };
    assert_eq!(
        close(&kept, &silent),
        Err("Ghostty did not close the split".into())
    );
}

/// Opens `start` in a Ghostty with one pane, on this session's tty, `pairs`
/// being the environment; returns how it ended, and the command its split is
/// given and the variables it is to be started with.
fn ghostty_split(
    pairs: &[(&str, &str)],
    start: &Start,
) -> (Opened, Option<String>, Option<Vec<String>>) {
    let tree = processes(GHOSTTY_APP);
    let split = RefCell::new(None);
    let run = |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| {
            if cmd.args[5] == "list" {
                return "B\t/dev/ttys001\n".into();
            }
            *split.borrow_mut() = Some(cmd.args[8..].to_vec());
            "ok\n".into()
        }))
    };
    let place = Place::Terminal(Terminal::Ghostty);
    let how = open(place, start, &env(pairs), &run, PID);
    let mut given = split.into_inner();
    let typed = given.as_mut().map(|g: &mut Vec<String>| g.remove(0));
    (how, typed, given)
}

fn ghostty_typed(pairs: &[(&str, &str)], program: &[&str]) -> (Opened, Option<String>) {
    let (how, typed, _) = ghostty_split(pairs, &start(program));
    (how, typed)
}

// The split's command, which `ps` shows while the pane starts, holds the
// card id and where tiles is, and nothing that names the line or a directory
// of the user's: those are in its environment. No shell is typed a line, so
// none is `exec`ed from and none keeps one in its history (ADR-224).
#[test]
fn a_ghostty_split_is_given_a_command_with_no_token_and_no_directory() {
    let vars = [
        "TILES_CACHE_DIR=/Users/jos\u{e9}/My \"Cards\"/a=b/it's",
        "TILES_CONFIG_DIR=/Users/jos\u{e9}/settings",
        "TILES_RUN_OMNI=0",
    ];
    let start = Start {
        vars: vars.map(String::from).to_vec(),
        program: ["/opt/tiles", "pane", "a1b2c3"].map(String::from).to_vec(),
        address: "/dev/ttys009:0102030405060708".into(),
    };
    let (how, typed, given) = ghostty_split(&[], &start);
    assert_eq!(how, Opened::Split);
    let typed = typed.unwrap();
    for hidden in ["0102030405060708", "/dev/", "/Users", "Cards", "settings"] {
        assert!(!typed.contains(hidden), "{hidden} in {typed}");
    }
    assert_eq!(typed, "/opt/tiles pane a1b2c3 --linked");
    let address = "TILES_PANE_LINE=/dev/ttys009:0102030405060708";
    assert_eq!(given.unwrap(), [&[address], &vars[..]].concat());
}

// Ghostty runs a split's command as `bash --noprofile --norc -c "exec -l
// <command>"` under `login` (its `src/termio/Exec.zig`), so the command is
// read once, by that bash, which the pane then replaces.
#[test]
fn bash_reads_what_ghostty_is_given_as_one_command_and_is_gone_after_it() {
    let given = [
        "/bin/echo",
        "/My Apps/ti'les",
        "/a \"b\"/it's",
        "$(id)",
        "`id`",
        "a;b",
        "!!",
        "é",
    ];
    let (how, typed) = ghostty_typed(
        &[
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.4.0"),
        ],
        &given,
    );
    assert_eq!(how, Opened::Split);
    let typed = typed.unwrap();
    assert_eq!(typed.lines().count(), 1);
    let said = std::process::Command::new("/bin/bash")
        .args(["--noprofile", "--norc", "-c"])
        .arg(format!("exec -l {typed}\necho a shell is left"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
        .stdout;
    assert_eq!(
        String::from_utf8(said).unwrap(),
        format!("{} --linked\n", given[1..].join(" "))
    );
}

#[test]
fn ghostty_is_given_nothing_bash_could_misread_and_a_long_command_whole() {
    for bad in ["a\nb", "a\rb", "a\x1b[2Jb", "a\x03b", "a\\b", "a\u{202e}b"] {
        let (how, typed) = ghostty_typed(&[], &["/opt/tiles", bad]);
        assert!(by_hand(how).contains("typed safely"), "{bad:?}");
        assert_eq!(typed, None, "{bad:?}");
    }
    // Nothing is typed, so no tty holds the command and none cuts it: the
    // 1000 bytes a typed line was kept under are no limit (ADR-224).
    let long = "a".repeat(5000);
    let (how, typed) = ghostty_typed(&[], &["/opt/tiles", &long]);
    assert_eq!(how, Opened::Split);
    assert_eq!(typed.unwrap(), format!("/opt/tiles {long} --linked"));
}

// Ghostty 1.3 types two bytes for each one outside ASCII, so a typed line
// was refused there. A command is handed over as it is by every Ghostty that
// can be split (`embedded.zig` at 1.3.0, 1.3.1 and 1.4.0), whatever version
// it says or leaves unsaid (ADR-224).
#[test]
fn every_ghostty_is_given_a_command_outside_ascii_as_it_is() {
    const PLAIN: [&str; 3] = ["/Users/jose/tiles", "pane", "a1b2c3"];
    const ACCENTED: [&str; 3] = ["/Users/jos\u{e9}/tiles", "pane", "a1b2c3"];
    let ghostty = |version| {
        [
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", version),
        ]
    };
    for version in ["1.4.0", "1.4.1", "1.10.0", "2.0.0"] {
        let (how, typed) = ghostty_typed(&ghostty(version), &ACCENTED);
        assert_eq!(how, Opened::Split, "{version}");
        assert!(typed.unwrap().contains("/Users/jos\u{e9}"), "{version}");
    }
    let unsure = [
        ghostty("1.3.0").to_vec(),
        ghostty("1.3.1").to_vec(),
        ghostty("1.4.0-main+9f2c1ab").to_vec(),
        ghostty("").to_vec(),
        vec![("TERM_PROGRAM", "ghostty")],
        vec![
            ("TERM_PROGRAM", "vscode"),
            ("TERM_PROGRAM_VERSION", "1.104.0"),
        ],
        vec![],
    ];
    let whole = ghostty_typed(&ghostty("1.4.0"), &ACCENTED).1.unwrap();
    assert!(
        whole.ends_with("\u{e9}/tiles' pane a1b2c3 --linked"),
        "{whole}"
    );
    for pairs in unsure {
        let (how, typed) = ghostty_typed(&pairs, &ACCENTED);
        assert_eq!(how, Opened::Split, "{pairs:?}");
        assert_eq!(typed.unwrap(), whole, "{pairs:?}");
        assert_eq!(ghostty_typed(&pairs, &PLAIN).0, Opened::Split, "{pairs:?}");
    }
}

#[test]
fn ghostty_never_guesses_which_pane_to_split() {
    let ghostty = [("TERM_PROGRAM", "ghostty")];
    let listed = |list: &'static str| {
        let tree = processes(GHOSTTY_APP);
        opened(&ghostty, move |cmd: &Cmd| {
            Ok(tree(cmd).unwrap_or_else(|| match cmd.args[5].as_str() {
                "list" => list.into(),
                _ => "ok\n".into(),
            }))
        })
    };
    // Without ttys, only a lone pane is certain.
    assert_eq!(listed("A\t\n").1, Opened::Split);
    for unsure in ["A\t\nB\t\n", "A\t/dev/ttys008\n", ""] {
        let (_, how, ran) = listed(unsure);
        assert!(by_hand(how).contains("which of its panes"), "{unsure:?}");
        assert_eq!(ran.len(), 1, "{unsure:?}");
    }
    let (_, how, ran) = opened(&ghostty, |cmd: &Cmd| {
        Ok(processes("sshd")(cmd).unwrap_or_default())
    });
    assert!(by_hand(how).contains("under no Ghostty process"));
    assert_eq!(ran, []);
}

#[test]
fn an_old_ghostty_is_refused_by_its_version() {
    for (v, new) in [
        ("1.3.0", true),
        ("1.10", true),
        ("2.0.1", true),
        ("1.4.0-dev", true),
        ("1.2.9", false),
        ("", false),
        ("tip", false),
    ] {
        assert_eq!(ghostty_at_least(v, GHOSTTY_MIN), new, "{v}");
    }
    let (_, how, ran) = opened(
        &[
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.2.3"),
        ],
        fine,
    );
    assert!(by_hand(how).contains("1.3 and newer"));
    assert_eq!(ran, []);
}

#[test]
fn a_terminal_with_no_split_command_is_never_run() {
    for (program, name) in [
        ("vscode", "VS Code"),
        ("WarpTerminal", "Warp"),
        ("Apple_Terminal", "Terminal.app"),
        ("something", "this terminal"),
        ("screen", "this terminal"),
    ] {
        let (place, how, ran) = opened(&[("TERM_PROGRAM", program)], fine);
        assert_eq!(place.name(), name);
        assert!(by_hand(how).contains("no command that splits"), "{program}");
        assert_eq!(ran, [], "{program}");
    }
    let (_, how, ran) = opened(
        &[
            ("KITTY_WINDOW_ID", "1"),
            ("STY", "1.pts"),
            ("TERM", "screen"),
        ],
        fine,
    );
    assert!(by_hand(how).contains("no command that splits"));
    assert_eq!(ran, [], "kitty outside screen is not split from inside it");
}

#[test]
fn the_innermost_program_is_split() {
    for (pairs, place) in [
        (
            &[
                ("TERM_PROGRAM", "tmux"),
                ("KITTY_WINDOW_ID", "1"),
                ("HERDR_PANE_ID", "w1:p1"),
            ][..],
            Place::Tmux,
        ),
        (
            &[("TERM_PROGRAM", "herdr"), ("TMUX", "/tmp/t,1,0")][..],
            Place::Herdr,
        ),
        (
            &[("TERM_PROGRAM", "Orca"), ("HERDR_PANE_ID", "w1:p1")][..],
            Place::Terminal(Terminal::Unknown),
        ),
        (
            &[("TERM_PROGRAM", "vscode"), ("TILES_TERMINAL", "wezterm")][..],
            Place::Terminal(Terminal::Wezterm),
        ),
    ] {
        assert_eq!(Place::of(&env(pairs)), Ok(place), "{pairs:?}");
    }
    assert!(Place::of(&env(&[("TILES_TERMINAL", "nope")])).is_err());
}

// A terminal hands its variables to every program started from its shell, so
// a session in one program often holds another's.
#[test]
fn a_variable_another_program_left_behind_splits_nothing() {
    const KITTY: [(&str, &str); 2] = [("KITTY_WINDOW_ID", "1"), ("KITTY_LISTEN_ON", "unix:/k")];
    const TMUX: [(&str, &str); 2] = [("TMUX", "/tmp/t,1,0"), ("TMUX_PANE", "%1")];
    const HERDR: [(&str, &str); 1] = [("HERDR_PANE_ID", "w1:p1")];
    const WEZTERM: [(&str, &str); 1] = [("WEZTERM_PANE", "1")];
    let vscode = ("TERM_PROGRAM", "vscode");
    let here = |own: &[(&'static str, &'static str)], left: &[(&'static str, &'static str)]| {
        [own, left].concat()
    };
    for pairs in [
        here(&[vscode], &KITTY),
        here(&[vscode], &WEZTERM),
        here(&[vscode], &[("ITERM_SESSION_ID", "w0t1p0:ABC-1")]),
        here(&[vscode], &TMUX),
        here(&[vscode], &HERDR),
        here(&[("TERM", "xterm-kitty")], &TMUX),
        here(&[("TERM", "xterm-kitty"), ("TERM_PROGRAM", "tmux")], &TMUX),
        here(
            &[("TERM", "xterm-kitty"), ("TERM_PROGRAM", "herdr")],
            &HERDR,
        ),
        here(
            &[("TERM", "xterm-ghostty"), ("TERM_PROGRAM", "ghostty")],
            &TMUX,
        ),
        here(&[("TERM", "alacritty")], &KITTY),
        here(
            &[("TERM", "alacritty"), ("TERM_PROGRAM", "WezTerm")],
            &WEZTERM,
        ),
        here(&[("TERM", "xterm-256color")], &KITTY),
        here(&[("TERM_PROGRAM", "zed")], &KITTY),
        // GNU screen keeps the variables of everything around it.
        here(
            &[("STY", "1.pts"), ("TERM", "screen")],
            &[("TERM_PROGRAM", "Orca"), ("ORCA_TERMINAL_HANDLE", "t")],
        ),
        here(
            &[("STY", "1.pts"), ("TERM", "screen")],
            &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")],
        ),
        here(
            &[("STY", "1.pts"), ("TERM", "screen-256color")],
            &here(&[("TERM_PROGRAM", "tmux")], &TMUX),
        ),
        here(
            &[("TERM", "screen")],
            &[("TERM_PROGRAM", "Orca"), ("ORCA_TERMINAL_HANDLE", "t")],
        ),
    ] {
        let (_, how, ran) = opened(&pairs, |_: &Cmd| Ok("gone\n".into()));
        by_hand(how);
        assert_eq!(ran, [], "{pairs:?}");
    }
    for (pairs, place) in [
        (
            here(&[("TERM_PROGRAM", "WezTerm")], &KITTY),
            Place::Terminal(Terminal::Wezterm),
        ),
        (
            here(&[("TERM_PROGRAM", "ghostty")], &KITTY),
            Place::Terminal(Terminal::Ghostty),
        ),
        (
            here(
                &[
                    ("TERM", "tmux-256color"),
                    ("TERM_PROGRAM", "tmux"),
                    ("STY", "1.pts"),
                ],
                &TMUX,
            ),
            Place::Tmux,
        ),
        // A tmux older than 3.2 leaves TERM_PROGRAM and sets TERM.
        (
            here(
                &[("TERM", "screen-256color"), ("TERM_PROGRAM", "WezTerm")],
                &TMUX,
            ),
            Place::Tmux,
        ),
        // The user's own word on it.
        (
            here(
                &[
                    ("TERM", "xterm-256color"),
                    (tiles_term::detect::ENV_TERMINAL, "kitty"),
                ],
                &KITTY,
            ),
            Place::Terminal(Terminal::Kitty),
        ),
    ] {
        assert_eq!(Place::of(&env(&pairs)), Ok(place), "{pairs:?}");
    }
}

// Zellij keeps the variables of the terminal its session was started in.
#[test]
fn nothing_outside_zellij_is_split_from_inside_it() {
    let kitty = [
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "1"),
        ("KITTY_LISTEN_ON", "unix:/k"),
    ];
    let plain = ("TERM", "xterm-256color");
    for outer in [
        &kitty[..],
        &[plain, ("TILES_TERMINAL", "kitty"), kitty[1], kitty[2]],
        &[plain, ("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")],
        &[plain, ("TERM_PROGRAM", "rex"), ("REX_BLOCK", "b")],
        &[("TERM", "xterm-rex"), ("REX_BLOCK", "b")],
        &[plain, WEZTERM[0], WEZTERM[1]],
    ] {
        let inside = [outer, &[("ZELLIJ", "0")]].concat();
        let (_, how, ran) = opened(&inside, fine);
        by_hand(how);
        assert_eq!(ran, [], "{inside:?}");
        let (_, _, ran) = opened(outer, fine);
        assert_ne!(ran, [], "{outer:?} alone is asked");
    }
    let tmux = [
        ("ZELLIJ", "0"),
        ("TERM", "tmux-256color"),
        ("TERM_PROGRAM", "tmux"),
        ("TMUX", "t"),
    ];
    assert_eq!(Place::of(&env(&tmux)), Ok(Place::Tmux));
}

/// A session on ttys009 of a terminal that was started, as `top`, from the
/// shell on ttys001 and kept that shell's tty.
fn started_from_a_shell(top: &str) -> impl Fn(&Cmd) -> Option<String> {
    let top = top.to_string();
    move |cmd: &Cmd| {
        if cmd.program != PS {
            return None;
        }
        Some(match cmd.args.last().map(String::as_str) {
            Some("400") => "  390 ??       /opt/tiles mcp\n".into(),
            Some("390") => "  380 ttys009  claude\n".into(),
            Some("380") => format!("  370 ttys001  {top}\n"),
            Some("370") => "    1 ttys001  -zsh\n".into(),
            _ => String::new(),
        })
    }
}

// A terminal that sets no TERM_PROGRAM passes on the one it was started
// under, with its pane's id.
#[test]
fn a_pane_the_session_is_not_on_the_tty_of_is_never_split() {
    for top in [
        "xterm",
        "emacs",
        "/opt/idea/bin/idea .",
        "xterm -e /opt/tiles run claude",
    ] {
        let tree = started_from_a_shell(top);
        let (_, how, ran) = opened(&WEZTERM, |cmd: &Cmd| {
            Ok(tree(cmd).unwrap_or_else(|| WEZTERM_LIST.into()))
        });
        assert!(
            by_hand(how).contains("WEZTERM_PANE is not the one"),
            "{top}"
        );
        assert_eq!(ran.len(), 1, "{top}: {ran:?}");
        let (_, _, ran) = opened(&[("TERM_PROGRAM", "iTerm.app")], |cmd: &Cmd| {
            Ok(tree(cmd).unwrap_or_else(|| "gone\n".into()))
        });
        assert_eq!(ran[0].args[2..], [LINE, "/dev/ttys009"], "{top}");
        let app = processes(GHOSTTY_APP);
        // Ghostty naming the shell's tty, and a lone pane it names no tty of.
        for listed in ["B\t/dev/ttys001\n", "A\t\n"] {
            let (_, how, ran) = opened(&[("TERM_PROGRAM", "ghostty")], |cmd: &Cmd| {
                Ok(match cmd.args.last().map(String::as_str) {
                    Some("370") => "    9 ttys001  -zsh\n".into(),
                    Some("9") => app(cmd).unwrap_or_default(),
                    _ => tree(cmd).unwrap_or_else(|| listed.into()),
                })
            });
            assert!(by_hand(how).contains("which of its panes"), "{top}");
            assert_eq!(ran.len(), 1, "{top}: {ran:?}");
        }
    }
    // A session on no tty is in no pane, a lone one included.
    let (_, how, ran) = opened(&[("TERM_PROGRAM", "ghostty")], |cmd: &Cmd| {
        Ok(
            match (cmd.program == PS, cmd.args.last().map(String::as_str)) {
                (true, Some("400")) => "    9 ??       /opt/tiles mcp\n".into(),
                (true, _) => format!("    1 ??       {GHOSTTY_APP}\n"),
                (false, _) => "A\t\n".into(),
            },
        )
    });
    assert!(by_hand(how).contains("which of its panes"));
    assert_eq!(ran.len(), 1, "{ran:?}");
    // Nothing that says no tty of this session's is taken for one.
    let tree = processes("sh");
    for said in ["", "\n", "/dev/ttys008\n", "not json", "[]", "{}"] {
        let (_, how, ran) = opened(&WEZTERM, |cmd: &Cmd| {
            Ok(tree(cmd).unwrap_or_else(|| said.into()))
        });
        assert!(by_hand(how).contains("is not the one"), "{said:?}");
        assert_eq!(ran.len(), 1, "{said:?}");
    }
    let no_tty = r#"[{"pane_id":4,"tty_name":null},{"pane_id":3,"tty_name":"/dev/ttys001"}]"#;
    let (_, how, _) = opened(&WEZTERM, |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| no_tty.into()))
    });
    by_hand(how);
}

// What a terminal command answers when nothing is wrong with it.
fn healthy(cmd: &Cmd) -> String {
    match (cmd.program.as_str(), cmd.args[0].as_str()) {
        ("wezterm", _) => WEZTERM_LIST.into(),
        (_, "-l") => "B\t/dev/ttys001\n".into(),
        _ => "gone\n".into(),
    }
}

#[test]
fn where_ps_cannot_run_the_reason_is_ps_and_not_another_pane() {
    let places = [
        &WEZTERM[..],
        &[("TERM_PROGRAM", "iTerm.app")][..],
        &[("TERM_PROGRAM", "ghostty")][..],
    ];
    for pairs in places {
        for (said, why) in [
            (Err("ps could not be run"), "since ps could not be run"),
            (Ok(""), "since ps did not list its processes"),
            (Ok("PID TTY CMD\n"), "since ps did not list its processes"),
        ] {
            let (_, how, ran) = opened(pairs, |cmd: &Cmd| {
                if cmd.program == PS {
                    return said.map(String::from).map_err(String::from);
                }
                Ok(healthy(cmd))
            });
            let reason = by_hand(how);
            assert!(reason.contains(why), "{pairs:?}: {reason}");
            assert!(!reason.contains("is not the one"), "{reason}");
            assert!(ran.len() <= 1, "{pairs:?}: {ran:?}");
        }
    }
    // A system may hide the processes of other users above this session's
    // own, which does not change the tty it is on.
    let tree = processes("login");
    let (_, how, _) = opened(places[0], |cmd: &Cmd| {
        if cmd.program == PS && cmd.args.last().is_some_and(|pid| pid == "9") {
            return Err("ps failed".into());
        }
        Ok(tree(cmd).unwrap_or_else(|| healthy(cmd)))
    });
    assert_eq!(how, Opened::Split);
}

#[test]
fn this_systems_ps_lists_this_process_and_its_parent() {
    let above = Above::of(&super::super::agent::run, std::process::id());
    let pids: Vec<u32> = above.chain.iter().take(2).map(|a| a.pid).collect();
    assert_eq!(
        pids,
        [std::process::id(), std::os::unix::process::parent_id()],
        "{:?}",
        above.failed
    );
}

#[test]
fn herdr_and_rex_are_not_split_from_another_emulator_started_in_them() {
    let places = [
        [("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")],
        [("TERM_PROGRAM", "rex"), ("REX_BLOCK", "b")],
    ];
    let emulators = [
        ("TERMINAL_EMULATOR", "JetBrains-JediTerm"),
        ("INSIDE_EMACS", "30.1,vterm"),
        ("XTERM_VERSION", "XTerm(390)"),
    ];
    for place in places {
        for emulator in emulators {
            let pairs = [&place[..], &[("TERM", "xterm-256color"), emulator]].concat();
            let (_, how, ran) = opened(&pairs, fine);
            by_hand(how);
            assert_eq!(ran, [], "{pairs:?}");
            assert!(ENV.contains(&emulator.0), "the server sees {}", emulator.0);
        }
        let (_, _, ran) = opened(&[&place[..], &[("TERM", "xterm-256color")]].concat(), fine);
        assert_eq!(ran.len(), 1, "{place:?} alone is split");
    }
    let rex = [("TERM", "xterm-rex"), ("TERM_PROGRAM", "rex"), emulators[0]];
    assert_eq!(
        Place::of(&env(&rex)),
        Ok(Place::Terminal(Terminal::Rex)),
        "Rex set its own TERM"
    );
}

#[test]
fn a_command_that_fails_leaves_the_user_the_command() {
    for pairs in [
        &[("TERM_PROGRAM", "rex"), ("REX_BLOCK", "b")][..],
        &[("TERM_PROGRAM", "WezTerm"), ("WEZTERM_PANE", "1")][..],
        &[
            ("TERM", "xterm-kitty"),
            ("KITTY_WINDOW_ID", "2"),
            ("KITTY_LISTEN_ON", "unix:/k"),
        ][..],
        &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")][..],
        &[("TERM_PROGRAM", "iTerm.app")][..],
        &[("TERM_PROGRAM", "ghostty")][..],
    ] {
        let tree = processes(GHOSTTY_APP);
        let (_, how, ran) = opened(pairs, |cmd: &Cmd| {
            tree(cmd).ok_or_else(|| "it could not be run".to_string())
        });
        assert_eq!(by_hand(how), "it could not be run", "{pairs:?}");
        assert_eq!(ran.len(), 1, "{pairs:?}");
    }
}

// On a Mac, iTerm2 split behind a sheet of its own and answered too late. A
// command that did not answer may have split, so it does not leave the user
// the command the way one that failed does; the pane, if it starts, says so.
#[test]
fn a_command_that_did_not_answer_may_have_split() {
    for pairs in [
        &[("TERM_PROGRAM", "rex"), ("REX_BLOCK", "b")][..],
        &[
            ("TERM", "xterm-kitty"),
            ("KITTY_WINDOW_ID", "2"),
            ("KITTY_LISTEN_ON", "unix:/k"),
        ][..],
        &[("TERM_PROGRAM", "iTerm.app")][..],
        &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")][..],
    ] {
        let tree = processes("iTerm2");
        let (_, how, ran) = opened(pairs, |cmd: &Cmd| {
            tree(cmd).ok_or_else(|| "osascript did not answer".to_string())
        });
        assert_eq!(how, Opened::Unanswered, "{pairs:?}");
        assert_eq!(ran.len(), 1, "{pairs:?}");
    }
    // Ghostty's own script, of a split it asked for and got no reply to.
    let tree = processes(GHOSTTY_APP);
    let (_, how, ran) = opened(&[("TERM_PROGRAM", "ghostty")], |cmd: &Cmd| {
        tree(cmd).map_or_else(
            || match cmd.args[5].as_str() {
                "list" => Ok("B\t/dev/ttys001\n".into()),
                _ => Err(
                    "osascript failed: Error: Ghostty did not answer: AppleEvent timed out."
                        .to_string(),
                ),
            },
            Ok,
        )
    });
    assert_eq!(how, Opened::Unanswered);
    assert_eq!(ran[1].args[4..6], ["9", "split"]);
    // WezTerm's split-pane, and a kitty too old for --next-to asked again.
    let tree = processes("wezterm-gui");
    let (_, how, ran) = opened(&WEZTERM, |cmd: &Cmd| {
        tree(cmd).map_or_else(
            || match cmd.args[2].as_str() {
                "list" => Ok(WEZTERM_LIST.into()),
                _ => Err("wezterm did not answer".into()),
            },
            Ok,
        )
    });
    assert_eq!(how, Opened::Unanswered);
    assert_eq!(ran[1].args[2], "split-pane");
    let kitty = [
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "2"),
        ("KITTY_LISTEN_ON", "unix:/k"),
    ];
    let (_, how, ran) = opened(&kitty, |cmd: &Cmd| {
        Err(if cmd.args.iter().any(|a| a == "--next-to") {
            OLD_KITTEN.into()
        } else {
            "kitten did not answer".into()
        })
    });
    assert_eq!(how, Opened::Unanswered);
    assert_eq!(ran.len(), 2);
}

// A step before the split is asked for, or after it was closed, that did not
// answer opened no split: the user is left the command with that reason.
#[test]
fn a_step_that_did_not_answer_around_the_split_opened_none() {
    // ps, before WezTerm, iTerm2 or Ghostty is asked for a split.
    for pairs in [
        &WEZTERM[..],
        &[("TERM_PROGRAM", "iTerm.app")][..],
        &[("TERM_PROGRAM", "ghostty")][..],
    ] {
        let (_, how, _) = opened(pairs, |cmd: &Cmd| {
            if cmd.program == PS {
                return Err("ps did not answer".into());
            }
            Ok(healthy(cmd))
        });
        let reason = by_hand(how);
        assert!(
            reason.contains("since ps did not answer"),
            "{pairs:?}: {reason}"
        );
    }
    // WezTerm's list.
    let tree = processes("wezterm-gui");
    let (_, how, ran) = opened(&WEZTERM, |cmd: &Cmd| {
        tree(cmd).ok_or_else(|| "wezterm did not answer".to_string())
    });
    assert_eq!(by_hand(how), "wezterm did not answer");
    assert_eq!(ran.len(), 1);
    // Ghostty's list, by its script or by osascript's wait.
    for said in [
        "osascript failed: Error: Ghostty did not answer: AppleEvent timed out.",
        "osascript did not answer",
    ] {
        let tree = processes(GHOSTTY_APP);
        let (_, how, ran) = opened(&[("TERM_PROGRAM", "ghostty")], |cmd: &Cmd| {
            tree(cmd).ok_or_else(|| said.to_string())
        });
        assert_eq!(by_hand(how), said);
        assert_eq!(ran.len(), 1);
        assert_eq!(ran[0].args[5], "list");
    }
    // herdr's run, after which the split is closed.
    let herdr = [("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")];
    let (_, how, ran) = opened(&herdr, |cmd: &Cmd| match cmd.args[1].as_str() {
        "split" => Ok(r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.into()),
        "run" => Err("herdr did not answer".into()),
        _ => Ok(String::new()),
    });
    assert_eq!(by_hand(how), "herdr did not answer");
    assert_eq!(spelled(&ran[2]), "herdr | pane | close | w1:p2");
}

#[test]
fn a_command_that_cannot_be_typed_safely_runs_nothing() {
    let env = env(&[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1:p1")]);
    let run = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let how = open(
        Place::Herdr,
        &start(&["/opt/a\x1b[2Jb", "pane"]),
        &env,
        &run,
        PID,
    );
    assert!(by_hand(how).contains("typed safely"));
}

#[test]
fn a_server_with_only_the_handed_variables_opens_what_the_terminals_own_would() {
    const KITTY: [(&str, &str); 3] = [
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "2"),
        ("KITTY_LISTEN_ON", "unix:/tmp/kitty-9"),
    ];
    let herdr = [
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("HERDR_BIN_PATH", "/opt/herdr"),
    ];
    let rex = [
        ("TERM_PROGRAM", "rex"),
        ("REX_BLOCK", "block:1"),
        ("REX_BIN_DIR", "/Applications/Rex.app/bin"),
    ];
    let tmux = [
        ("TERM_PROGRAM", "tmux"),
        ("TMUX", "/tmp/t,1,0"),
        ("TMUX_PANE", "%3"),
    ];
    let with = |own: &[(&'static str, &'static str)], more: (&'static str, &'static str)| {
        [own, &[more]].concat()
    };
    for (pairs, split) in [
        (herdr.to_vec(), true),
        (rex.to_vec(), true),
        (tmux.to_vec(), false),
        (WEZTERM.to_vec(), true),
        (KITTY.to_vec(), true),
        (
            vec![
                ("TERM_PROGRAM", "ghostty"),
                ("TERM_PROGRAM_VERSION", "1.4.0"),
            ],
            true,
        ),
        (
            vec![
                ("TERM_PROGRAM", "ghostty"),
                ("TERM_PROGRAM_VERSION", "1.2.3"),
            ],
            false,
        ),
        (
            vec![
                ("TERM", "xterm-256color"),
                ("TILES_TERMINAL", "kitty"),
                KITTY[1],
                KITTY[2],
            ],
            true,
        ),
        (with(&KITTY, ("STY", "1.pts")), false),
        (with(&KITTY, ("ZELLIJ", "0")), false),
        (
            with(&rex, ("TERMINAL_EMULATOR", "JetBrains-JediTerm")),
            false,
        ),
        (with(&herdr, ("XTERM_VERSION", "XTerm(390)")), false),
    ] {
        let handed = server_env(&env(&pairs));
        let handed: Vec<(&str, &str)> = handed
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let tree = processes(GHOSTTY_APP);
        let reply = |cmd: &Cmd| {
            Ok(
                tree(cmd).unwrap_or_else(|| match cmd.args.get(1).map(String::as_str) {
                    Some("split") => r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.into(),
                    _ if cmd.args.iter().any(|a| a == "split") => "ok\n".into(),
                    _ => healthy(cmd),
                }),
            )
        };
        let own = opened(&pairs, reply);
        assert_eq!(own.1 == Opened::Split, split, "{pairs:?}: {own:?}");
        assert_eq!(opened(&handed, reply), own, "{pairs:?}");
    }
    let odd = [("TILES_ROUTE", "nope")];
    assert!(Place::of(&env(&odd)).is_err());
    let handed = server_env(&env(&odd));
    assert_eq!(handed, [("TILES_ROUTE".to_string(), "nope".to_string())]);
}

#[test]
fn the_server_gets_what_a_terminals_own_command_reads_and_no_secret() {
    let all = |k: &str| Some(format!("value-of-{k}"));
    let given = server_env(&all);
    let names: Vec<&str> = given.iter().map(|(k, _)| k.as_str()).collect();
    // `wezterm cli` and `herdr` find their server by these, and tmux is named
    // by TMUX.
    for read in [
        "WEZTERM_UNIX_SOCKET",
        "HERDR_SOCKET_PATH",
        "HERDR_SESSION",
        "TMUX",
    ] {
        assert!(names.contains(&read), "{read}");
    }
    for secret in ["TOKEN", "KEY", "SECRET", "PASS", "OMNI"] {
        assert!(names.iter().all(|n| !n.contains(secret)), "{secret}");
    }
    let odd = |k: &str| match k {
        "TMUX" => Some(String::new()),
        "HERDR_PANE_ID" => Some("w1:p1\x1b[2J".into()),
        "TERM_PROGRAM" => Some("tmux".into()),
        _ => None,
    };
    assert_eq!(server_env(&odd), [("TERM_PROGRAM".into(), "tmux".into())]);
}

#[test]
fn the_ported_scripts_carry_their_notice() {
    for script in [GHOSTTY, ITERM2] {
        assert!(script.contains("Copyright 2026 Zenbu Labs, Inc."));
        assert!(script.contains("Permission is hereby granted, free of charge"));
    }
}

// ADR-197: Tiles splits only the terminals whose split was seen working
// live: herdr, kitty, Ghostty, iTerm2 and, since its amendment of 29 December
// 2026, Rex. WezTerm, whose opener splits under the same environment, gets
// the command and is asked nothing, `ps` included; every other place runs
// nothing, as before. Each place is opened under one environment in which
// every opener splits.
#[test]
fn only_the_terminals_seen_splitting_live_are_split() {
    let pairs = [
        ("TERM_PROGRAM", "ghostty"),
        ("TERM_PROGRAM_VERSION", "1.4.0"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("KITTY_WINDOW_ID", "2"),
        ("KITTY_LISTEN_ON", "unix:/tmp/kitty-9"),
        ("WEZTERM_PANE", "4"),
        ("REX_BLOCK", "block:1"),
    ];
    let env = env(&pairs);
    let tree = processes(GHOSTTY_APP);
    let reply = |cmd: &Cmd| {
        Ok(tree(cmd).unwrap_or_else(|| match cmd.program.as_str() {
            "herdr" if cmd.args[1] == "split" => {
                r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.into()
            }
            "wezterm" => WEZTERM_LIST.into(),
            "/usr/bin/osascript" if cmd.args.get(5).map(String::as_str) == Some("list") => {
                "B\t/dev/ttys001\n".into()
            }
            "/usr/bin/osascript" => "ok\n".into(),
            _ => String::new(),
        }))
    };
    let start = start(&["/opt/tiles", "pane", "a1b2c3"]);
    let places = [Place::Herdr, Place::Tmux]
        .into_iter()
        .chain(Terminal::ALL.into_iter().map(Place::Terminal));
    let mut seen = Vec::new();
    for place in places {
        let ran = RefCell::new(Vec::new());
        let run = |cmd: &Cmd| {
            ran.borrow_mut().push(cmd.clone());
            reply(cmd)
        };
        let how = open(place, &start, &env, &run, PID);
        if how == Opened::Split {
            assert!(!ran.borrow().is_empty(), "{place:?}");
            seen.push(place);
            continue;
        }
        assert!(matches!(how, Opened::ByHand(_)), "{place:?}: {how:?}");
        assert_eq!(*ran.borrow(), [], "{place:?} ran a command");
        if place == Place::Terminal(Terminal::Wezterm) {
            assert_eq!(by_hand(how), NOT_SEEN, "{place:?}");
            assert_eq!(
                split(place, &start, &env, &run, PID),
                Opened::Split,
                "{place:?}: its opener as built splits here"
            );
        } else {
            assert_ne!(by_hand(how), NOT_SEEN, "{place:?}");
        }
    }
    assert_eq!(
        seen,
        [
            Place::Herdr,
            Place::Terminal(Terminal::Kitty),
            Place::Terminal(Terminal::Ghostty),
            Place::Terminal(Terminal::Iterm2),
            Place::Terminal(Terminal::Rex),
        ]
    );
}

// ADR-197's amendment of 29 December 2026: Rex was seen splitting live, so
// `open` runs its opener, and the session gets the split and no command. On
// macOS Rex names in `REX_BIN_DIR` a folder of its server's bundle, whose
// path holds spaces: the program is that folder's `rex`, as one word.
// WezTerm, not seen live, still gets the command and is asked nothing.
#[test]
fn rex_is_split_by_itself_and_wezterm_still_gets_the_command() {
    const DIR: &str = "/Library/Application Support/Rex/Rex Server.app/Contents/MacOS";
    let start = start(&["/opt/tiles", "pane", "a1b2c3"]);
    let ran = RefCell::new(Vec::new());
    let run = |cmd: &Cmd| {
        ran.borrow_mut().push(cmd.clone());
        Ok(String::new())
    };
    let rex = env(&[
        ("TERM_PROGRAM", "rex"),
        ("REX_BLOCK", "block:1"),
        ("REX_BIN_DIR", DIR),
    ]);
    let place = Place::of(&rex).unwrap();
    assert_eq!(place, Place::Terminal(Terminal::Rex));
    assert_eq!(open(place, &start, &rex, &run, PID), Opened::Split);
    let asked: Vec<String> = ran.take().iter().map(spelled).collect();
    assert_eq!(
        asked,
        [format!(
            "{DIR}/rex | split | --block | block:1 | --split | right | -- | /opt/tiles | pane | \
             a1b2c3 | --agent | /dev/pts/7"
        )]
    );
    let wezterm = env(&WEZTERM);
    let place = Place::of(&wezterm).unwrap();
    assert_eq!(place, Place::Terminal(Terminal::Wezterm));
    assert_eq!(by_hand(open(place, &start, &wezterm, &run, PID)), NOT_SEEN);
    assert_eq!(*ran.borrow(), [], "WezTerm was asked");
}

// A long path of the terminal's program or of `tiles run` is listed whole:
// ps cuts a command at the window's width wherever one of its streams is a
// terminal or COLUMNS is set, unless it is asked for as many columns as it
// takes, and a cut command hides the terminal or the wrapper, so the split
// is refused.
#[test]
fn ps_is_asked_for_every_command_whole() {
    let asked = RefCell::new(Vec::new());
    let tree = processes(GHOSTTY_APP);
    let run = |cmd: &Cmd| {
        assert_eq!(cmd.program, PS);
        asked.borrow_mut().push(cmd.args.clone());
        Ok(tree(cmd).unwrap_or_default())
    };
    let above = Above::of(&run, PID);
    assert_eq!(above.failed, None);
    let asked = asked.into_inner();
    assert_eq!(asked.len(), 5);
    for args in asked {
        assert_eq!(args[..3], ["-ww", "-o", "ppid=,tty=,command="], "{args:?}");
    }
}
