use std::collections::HashMap;

use super::{CUT, Choice, SIXEL, Sink, Switch, ask, on_by_default, pick, route};
use crate::compose::facts::{Facts, QUERIES};
use crate::detect::{Detected, Replies, Route, Terminal, detect};

const HARNESSES: [&str; 4] = ["opencode", "claude", "codex", "pi"];

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |k: &str| map.get(k).cloned()
}

fn found(pairs: &[(&str, &str)]) -> Detected {
    detect(&env(pairs), None).unwrap()
}

/// No variable set: a session on this machine.
fn here(_: &str) -> Option<String> {
    None
}

fn choose(pairs: &[(&str, &str)]) -> Choice {
    route("opencode", &found(pairs), &Facts::default())
}

const COMPOSED: &[(&[(&str, &str)], Sink)] = &[
    (&[("TERM", "xterm-kitty")], Sink::PlaceholderKitty),
    (&[("TERM_PROGRAM", "ghostty")], Sink::PlaceholderSteps),
    (&[("TERM_PROGRAM", "iTerm.app")], Sink::PlaceholderSteps),
    (&[("TERM_PROGRAM", "WarpTerminal")], Sink::Precut),
    (&[("TERM_PROGRAM", "WezTerm")], Sink::Precut),
    (&[("TERM_PROGRAM", "vscode")], Sink::Precut),
    (&[("TERM_PROGRAM", "rex")], Sink::Precut),
    (&[("TERM", "foot")], Sink::Sixel),
];

const REFUSED: &[(&[(&str, &str)], &str)] = &[
    (
        &[("WT_SESSION", "1")],
        "sixel pictures are not tried in Windows Terminal yet",
    ),
    (
        &[("TERM_PROGRAM", "Apple_Terminal")],
        "the terminal shows no pictures",
    ),
    (&[("TERM", "alacritty")], "the terminal shows no pictures"),
    (&[("VTE_VERSION", "7600")], "the terminal shows no pictures"),
    (
        &[("TERM", "xterm-256color")],
        "the terminal did not answer in time",
    ),
    (
        &[("TERM_PROGRAM", "tmux"), ("TMUX", "/t,1,0")],
        "tmux is between Tiles and the terminal",
    ),
    (
        &[("TERM_PROGRAM", "ghostty"), ("STY", "1.x")],
        "screen is between Tiles and the terminal",
    ),
    (
        &[("TERM_PROGRAM", "WarpTerminal"), ("HERDR_PANE_ID", "p")],
        "herdr is between Tiles and the terminal",
    ),
];

#[test]
fn every_terminal_by_harness_pair_of_the_scope() {
    for harness in HARNESSES {
        for (env, sink) in COMPOSED {
            let got = route(harness, &found(env), &Facts::default());
            assert_eq!(got, Choice::Compose(*sink), "{harness} {env:?}");
        }
        for (env, why) in REFUSED {
            let got = route(harness, &found(env), &Facts::default());
            assert_eq!(got, Choice::Refused(why), "{harness} {env:?}");
        }
    }
}

#[test]
fn a_multiplexer_is_refused_even_with_the_route_forced() {
    for name in ["TMUX", "STY", "HERDR_PANE_ID"] {
        for forced in Route::ALL {
            let got = choose(&[
                ("TERM_PROGRAM", "ghostty"),
                (name, "x"),
                ("TILES_ROUTE", forced.name()),
            ]);
            assert!(
                matches!(got, Choice::Refused(why) if why.ends_with("between Tiles and the terminal")),
                "{name} {forced:?} {got:?}"
            );
        }
    }
}

#[test]
fn a_forced_route_is_taken_only_where_the_terminal_can_draw_it() {
    let precut = ("TILES_ROUTE", "kitty-precut");
    let cells = ("TILES_ROUTE", "kitty-placeholders");
    for env in [
        ("TERM", "xterm-kitty"),
        ("TERM_PROGRAM", "ghostty"),
        ("TERM", "x"),
    ] {
        assert_eq!(
            choose(&[env, precut]),
            Choice::Compose(Sink::Precut),
            "{env:?}"
        );
    }
    // Warp has no placeholder cells: the marks would show as text.
    assert_eq!(
        choose(&[("TERM_PROGRAM", "WarpTerminal"), cells]),
        Choice::Refused("the terminal has no placeholder cells")
    );
    assert_eq!(
        choose(&[("TERM_PROGRAM", "Apple_Terminal"), precut]),
        Choice::Refused("the terminal has no kitty graphics")
    );
    assert_eq!(
        choose(&[("TERM_PROGRAM", "ghostty"), ("TILES_ROUTE", "text")]),
        Choice::Refused("the terminal shows no pictures")
    );
    // A terminal the person named takes its own route.
    assert_eq!(
        choose(&[("TERM", "x"), ("TILES_TERMINAL", "kitty")]),
        Choice::Compose(Sink::PlaceholderKitty)
    );
}

/// Konsole 23.08.5's answers to the first round as it wrote them on
/// 1 December 2026 (a live run under Xvfb): kitty graphics and sixel both.
/// Its environment names nothing Tiles knows.
const KONSOLE: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;1;4c";
/// xterm 390's the same night: no picture, and its name.
const XTERM: &[u8] =
    b"\x1bP>|XTerm(390)\x1b\\\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?64;1;2;6;9;15;16;17;18;21;22;28c";

/// A terminal no variable names, as Konsole's and xterm's environment is.
const NAMELESS: &[(&str, &str)] = &[
    ("TERM", "xterm-256color"),
    ("KONSOLE_VERSION", "230805"),
    ("COLORTERM", "truecolor"),
];

/// The choice and the second round for a terminal of `NAMELESS` that
/// answered `bytes`, with the sixel sink built or not.
fn answered(bytes: &[u8], sixel: bool) -> (Choice, Option<&'static str>) {
    let r = Replies::parse(bytes);
    let map: HashMap<&str, &str> = NAMELESS.iter().copied().collect();
    let d = detect(&|k: &str| map.get(k).map(|v| (*v).to_string()), Some(&r)).unwrap();
    let got = pick("opencode", &d, &Facts::from_replies(&r), &[], sixel);
    (got, ask("opencode", &d, Some(&r)))
}

#[test]
fn konsole_takes_the_sink_of_the_pictures_it_answered() {
    for sixel in [false, true] {
        let (got, second) = answered(KONSOLE, sixel);
        assert_eq!(got, Choice::Compose(Sink::Precut), "sixel built {sixel}");
        assert_eq!(second, None, "never asked what main does not ask");
    }
}

#[test]
fn xterm_by_its_name_keeps_main_s_path_and_without_it_is_composed_as_text() {
    assert_eq!(
        answered(XTERM, true).0,
        Choice::Refused("the terminal shows no pictures")
    );
    // An xterm too old to say its name answers the rest the same.
    let at = XTERM.windows(2).position(|w| w == b"\x1b]").unwrap();
    let (got, second) = answered(&XTERM[at..], true);
    assert_eq!(got, Choice::Compose(Sink::Text));
    assert_eq!(second, None);
}

/// Pretend terminals that no variable names, by what they answer.
const ANSWERS: &[(&str, &[u8], Choice, Choice)] = &[
    (
        "kitty graphics",
        b"\x1b_Gi=31;OK\x1b\\\x1b[?62;22c",
        Choice::Compose(Sink::Precut),
        Choice::Compose(Sink::Precut),
    ),
    (
        "sixel",
        b"\x1b]11;rgb:0000/0000/0000\x1b\\\x1b[?62;4;22c",
        Choice::Refused("sixel pictures are off in this build"),
        Choice::Compose(Sink::Sixel),
    ),
    (
        "both",
        b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c",
        Choice::Compose(Sink::Precut),
        Choice::Compose(Sink::Precut),
    ),
    (
        "kitty graphics refused",
        b"\x1b_Gi=31;ENOTSUPPORTED:no\x1b\\\x1b[?62c",
        Choice::Compose(Sink::Text),
        Choice::Compose(Sink::Text),
    ),
    (
        "neither",
        b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07\x1b[?1;2c",
        Choice::Compose(Sink::Text),
        Choice::Compose(Sink::Text),
    ),
    (
        "silent",
        b"",
        Choice::Refused("the terminal did not answer in time"),
        Choice::Refused("the terminal did not answer in time"),
    ),
    (
        "late: the time-out cut it before its device attributes",
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t",
        Choice::Refused("the terminal did not answer in time"),
        Choice::Refused("the terminal did not answer in time"),
    ),
    (
        "garbage",
        b"\x1b[?6x;4c\x1b_Gi=31;OK\xff\xfe\x1b[?;;c\x1b]11;rgb:zz/zz/zz\x07",
        Choice::Refused("the terminal did not answer in time"),
        Choice::Refused("the terminal did not answer in time"),
    ),
    (
        "keys typed among the answers",
        b"ls\r\x1b_Gi=31;OK\x1b\\q\x1b[?62c",
        Choice::Compose(Sink::Precut),
        Choice::Compose(Sink::Precut),
    ),
];

#[test]
fn an_unknown_terminal_takes_the_sink_its_answers_name() {
    for (what, bytes, without, with) in ANSWERS {
        let (got, second) = answered(bytes, false);
        assert_eq!(got, *without, "{what}, no sixel sink");
        assert_eq!(answered(bytes, true).0, *with, "{what}, sixel sink");
        assert_eq!(second, None, "{what}: no second round");
        // Every refusal says why, in words.
        for c in [got, *with] {
            assert!(
                !matches!(c, Choice::Refused(w) if w.trim().is_empty()),
                "{what}"
            );
        }
    }
}

#[test]
fn an_unknown_terminal_inside_a_multiplexer_keeps_main_s_path() {
    for (name, why) in [
        ("TMUX", "tmux is between Tiles and the terminal"),
        ("STY", "screen is between Tiles and the terminal"),
    ] {
        let r = Replies::parse(KONSOLE);
        let d = detect(&|k: &str| (k == name).then(|| "x".to_string()), Some(&r)).unwrap();
        assert_eq!(d.terminal, Terminal::Unknown);
        let got = pick("opencode", &d, &Facts::from_replies(&r), &[], true);
        assert_eq!(got, Choice::Refused(why));
    }
}

#[test]
fn a_known_terminal_routes_as_before_whatever_it_answered() {
    let late = Replies::parse(b"\x1b_Gi=31;OK\x1b\\");
    for (env, sink) in COMPOSED {
        let d = found(env);
        for r in [Replies::default(), late.clone()] {
            let got = route("opencode", &d, &Facts::from_replies(&r));
            assert_eq!(got, Choice::Compose(*sink), "{env:?} {r:?}");
        }
    }
}

#[test]
fn a_route_forced_on_an_unknown_terminal_is_tried_and_asked_as_before() {
    let whole = Replies::parse(b"\x1b[?62c");
    let d = found(&[("TERM", "x"), ("TILES_ROUTE", "kitty-precut")]);
    assert_eq!(
        route("opencode", &d, &Facts::default()),
        Choice::Compose(Sink::Precut)
    );
    assert_eq!(ask("opencode", &d, Some(&whole)), Some(QUERIES));
    let d = found(&[("TERM", "x"), ("TILES_ROUTE", "text")]);
    assert_eq!(
        route("opencode", &d, &Facts::from_replies(&whole)),
        Choice::Refused("the terminal shows no pictures")
    );
}

#[test]
fn a_cut_pair_keeps_main_s_path_and_says_why() {
    let warp = found(&[("TERM_PROGRAM", "WarpTerminal")]);
    let ghostty = found(&[("TERM_PROGRAM", "ghostty")]);
    let f = Facts::default();
    let pi = [(Some("pi"), None, "Pi is late")];
    assert_eq!(
        pick("pi", &warp, &f, &pi, SIXEL),
        Choice::Refused("Pi is late")
    );
    assert_eq!(
        pick("pi", &ghostty, &f, &pi, SIXEL),
        Choice::Refused("Pi is late")
    );
    assert_eq!(
        pick("codex", &warp, &f, &pi, SIXEL),
        Choice::Compose(Sink::Precut)
    );
    let all = [(None, Some(Terminal::Warp), "by bytes only")];
    for harness in HARNESSES {
        assert_eq!(
            pick(harness, &warp, &f, &all, SIXEL),
            Choice::Refused("by bytes only")
        );
        assert!(matches!(
            pick(harness, &ghostty, &f, &all, SIXEL),
            Choice::Compose(_)
        ));
    }
    // A pair that could not be composed keeps its own reason.
    let tmux = found(&[("TERM_PROGRAM", "tmux")]);
    assert_eq!(
        pick("pi", &tmux, &f, &pi, SIXEL),
        Choice::Refused("tmux is between Tiles and the terminal")
    );
    for (harness, _, why) in CUT {
        assert!(!why.is_empty() && harness.is_none_or(|h| HARNESSES.contains(&h)));
    }
}

#[test]
fn sixel_is_taken_where_it_is_native_once_its_sink_is_in() {
    let f = Facts::default();
    for env in [[("TERM", "foot")], [("WT_SESSION", "1")]] {
        let got = pick("opencode", &found(&env), &f, &[], true);
        assert_eq!(got, Choice::Compose(Sink::Sixel));
    }
    let d = found(&[("TERM_PROGRAM", "ghostty"), ("TILES_ROUTE", "sixel")]);
    assert_eq!(
        pick("opencode", &d, &f, &[], true),
        Choice::Refused("the terminal does not say it draws sixel")
    );
    let says = Facts {
        sixel: true,
        ..Facts::default()
    };
    assert_eq!(
        pick("opencode", &d, &says, &[], true),
        Choice::Compose(Sink::Sixel)
    );
}

#[test]
fn the_second_round_is_asked_only_where_composed_and_answered() {
    let whole = Replies::parse(b"\x1b[?62c");
    let d = found(&[("TERM_PROGRAM", "ghostty")]);
    assert_eq!(ask("opencode", &d, Some(&whole)), Some(QUERIES));
    assert_eq!(ask("opencode", &d, None), None);
    assert_eq!(ask("opencode", &d, Some(&Replies::default())), None);
    // Terminal.app prints a question it does not know.
    for (env, _) in REFUSED {
        assert_eq!(ask("opencode", &found(env), Some(&whole)), None, "{env:?}");
    }
}

#[test]
fn the_switch_reads_one_as_on_zero_as_off_and_unset_as_the_default() {
    use std::ffi::OsStr;
    assert_eq!(Switch::read(None), Switch::Default);
    assert_eq!(Switch::read(Some(OsStr::new("1"))), Switch::On);
    assert_eq!(Switch::read(Some(OsStr::new("0"))), Switch::Off);
    // Anything else is off: a word that is not one of the two turns
    // nothing on by surprise.
    for other in ["", "yes", "true", "on", "2"] {
        assert_eq!(
            Switch::read(Some(OsStr::new(other))),
            Switch::Off,
            "{other}"
        );
    }
}

#[test]
fn unset_turns_it_on_only_for_the_pairs_proved_on_linux() {
    let kitty = Sink::PlaceholderKitty;
    assert!(on_by_default("claude", Terminal::Kitty, kitty, "linux"));
    assert!(on_by_default(
        "claude",
        Terminal::Foot,
        Sink::Sixel,
        "linux"
    ));
    // Proved on Linux only: macOS waits for its own live run.
    assert!(!on_by_default("claude", Terminal::Kitty, kitty, "macos"));
    assert!(!on_by_default(
        "claude",
        Terminal::Foot,
        Sink::Sixel,
        "macos"
    ));
    // Only with the sink each was proved by.
    assert!(!on_by_default(
        "claude",
        Terminal::Kitty,
        Sink::Precut,
        "linux"
    ));
    assert!(!on_by_default(
        "claude",
        Terminal::Foot,
        Sink::Text,
        "linux"
    ));
    for (harness, terminal, sink) in [
        ("codex", Terminal::Kitty, kitty),
        ("opencode", Terminal::Kitty, kitty),
        ("pi", Terminal::Kitty, kitty),
        ("codex", Terminal::Foot, Sink::Sixel),
        ("claude", Terminal::Ghostty, Sink::PlaceholderSteps),
        ("claude", Terminal::WindowsTerminal, Sink::Sixel),
        ("claude", Terminal::Unknown, Sink::Text),
        ("claude", Terminal::AppleTerminal, Sink::Text),
    ] {
        for os in ["linux", "macos"] {
            assert!(
                !on_by_default(harness, terminal, sink, os),
                "{harness} {terminal:?} {os}"
            );
        }
    }
}

#[test]
fn one_and_zero_ask_the_same_on_every_system() {
    let kitty = Choice::Compose(Sink::PlaceholderKitty);
    let precut = Choice::Compose(Sink::Precut);
    let sixel = Choice::Compose(Sink::Sixel);
    let (in_kitty, in_foot) = (
        found(&[("TERM", "xterm-kitty")]),
        found(&[("TERM", "foot")]),
    );
    let unknown = found(&[("TERM", "x"), ("TILES_ROUTE", "kitty-precut")]);
    for os in ["linux", "macos"] {
        assert!(Switch::On.wants("claude", &in_kitty, None, &here, kitty, os));
        assert!(Switch::On.wants("codex", &unknown, None, &here, precut, os));
        assert!(!Switch::Off.wants("claude", &in_kitty, None, &here, kitty, os));
        assert!(!Switch::Off.wants("claude", &in_foot, None, &here, sixel, os));
    }
}

#[test]
fn every_pair_on_by_default_is_composed_by_its_route_with_its_sink() {
    // A pair the default turns on that its route refuses, or draws by
    // another sink, would be on in name only.
    for &(harness, terminal, os, sink) in super::PROVED {
        let env: &[(&str, &str)] = match terminal {
            Terminal::Kitty => &[("TERM", "xterm-kitty")],
            Terminal::Foot => &[("TERM", "foot")],
            Terminal::Ghostty => &[("TERM_PROGRAM", "ghostty")],
            Terminal::Iterm2 => &[("TERM_PROGRAM", "iTerm.app")],
            other => panic!("no environment for {other:?}"),
        };
        let detected = found(env);
        let choice = route(harness, &detected, &Facts::default());
        assert_eq!(choice, Choice::Compose(sink), "{harness} {terminal:?}");
        assert!(
            Switch::Default.wants(harness, &detected, None, &here, choice, os),
            "{harness} {terminal:?} {os}"
        );
    }
}

#[test]
fn a_forced_route_in_a_proved_terminal_is_not_composed_by_default() {
    let kitty = found(&[("TERM", "xterm-kitty"), ("TILES_ROUTE", "kitty-precut")]);
    let choice = route("claude", &kitty, &Facts::default());
    assert_eq!(choice, Choice::Compose(Sink::Precut));
    assert!(!Switch::Default.wants("claude", &kitty, None, &here, choice, "linux"));
    assert!(Switch::On.wants("claude", &kitty, None, &here, choice, "linux"));
}

#[test]
fn a_named_terminal_is_not_composed_by_default_where_the_same_one_found_is() {
    // Konsole or any terminal never proved can be named foot or kitty: only
    // the terminal Tiles found itself counts as proved.
    for (by_itself, name, sink) in [
        (("TERM", "xterm-kitty"), "kitty", Sink::PlaceholderKitty),
        (("TERM", "foot"), "foot", Sink::Sixel),
    ] {
        let found_it = found(&[by_itself]);
        let choice = route("claude", &found_it, &Facts::default());
        assert!(
            Switch::Default.wants("claude", &found_it, None, &here, choice, "linux"),
            "{name}"
        );
        for named in [
            found(&[("TILES_TERMINAL", name)]),
            found(&[by_itself, ("TILES_TERMINAL", name)]),
            found(&[
                ("TILES_TERMINAL", name),
                ("TILES_ROUTE", found_it.route.name()),
            ]),
        ] {
            assert_eq!(named.terminal, found_it.terminal, "{named}");
            let choice = route("claude", &named, &Facts::default());
            assert_eq!(choice, Choice::Compose(sink), "{named}");
            assert!(
                !Switch::Default.wants("claude", &named, None, &here, choice, "linux"),
                "{named}"
            );
            assert!(
                Switch::On.wants("claude", &named, None, &here, choice, "linux"),
                "{named}"
            );
        }
    }
    // The terminal by its own answers counts as found.
    let r = Replies::parse(b"\x1bP>|foot(1.16.2)\x1b\\\x1b[?62;4;22c");
    let d = detect(&|_: &str| None, Some(&r)).unwrap();
    assert_eq!(d.terminal, Terminal::Foot, "{d}");
    let choice = route("claude", &d, &Facts::from_replies(&r));
    assert_eq!(choice, Choice::Compose(Sink::Sixel));
    assert!(Switch::Default.wants("claude", &d, Some(&r), &here, choice, "linux"));
}

#[test]
fn a_refused_route_is_never_composed_by_default() {
    let tmux = found(&[("TERM", "xterm-kitty"), ("TMUX", "/t,1,0")]);
    let choice = route("claude", &tmux, &Facts::default());
    assert!(matches!(choice, Choice::Refused(_)), "{choice:?}");
    assert!(!Switch::Default.wants("claude", &tmux, None, &here, choice, "linux"));
}

/// Whether `harness` in the terminal `pairs` names, which answered
/// `answer` (nothing where it is empty), is composed by `switch` on Linux.
fn on_linux(switch: Switch, harness: &str, pairs: &[(&str, &str)], answer: &[u8]) -> bool {
    let r = (!answer.is_empty()).then(|| Replies::parse(answer));
    let d = detect(&env(pairs), r.as_ref()).unwrap();
    let facts = r.as_ref().map(Facts::from_replies).unwrap_or_default();
    let choice = route(harness, &d, &facts);
    switch.wants(harness, &d, r.as_ref(), &env(pairs), choice, "linux")
}

#[test]
fn a_terminal_that_answers_as_another_is_not_composed_by_default() {
    // Konsole and VS Code opened from a shell in kitty keep its
    // KITTY_WINDOW_ID, so their variables name kitty; their own XTVERSION
    // answers name themselves.
    let konsole: &[(&str, &str)] = &[("KITTY_WINDOW_ID", "1"), ("TERM", "xterm-256color")];
    let vscode: &[(&str, &str)] = &[("KITTY_WINDOW_ID", "1"), ("TERM_PROGRAM", "vscode")];
    for (pairs, answer) in [
        (konsole, &b"\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1;4c"[..]),
        (vscode, b"\x1bP>|xterm.js(5.5.0)\x1b\\\x1b[?1;2c"),
    ] {
        let d = detect(&env(pairs), Some(&Replies::parse(answer))).unwrap();
        assert_eq!(d.terminal, Terminal::Kitty, "{d}");
        assert!(!on_linux(Switch::Default, "claude", pairs, answer), "{d}");
        assert!(on_linux(Switch::On, "claude", pairs, answer), "{d}");
    }
}

#[test]
fn a_terminal_that_answers_without_its_name_is_not_composed_by_default() {
    // urxvt and st opened from a shell in kitty keep its KITTY_WINDOW_ID and
    // answer device attributes but never XTVERSION; kitty and foot name
    // themselves, so complete answers with no name are not theirs.
    let urxvt: &[(&str, &str)] = &[("KITTY_WINDOW_ID", "1"), ("TERM", "rxvt-unicode-256color")];
    let st: &[(&str, &str)] = &[("KITTY_WINDOW_ID", "1"), ("TERM", "st-256color")];
    let foot: &[(&str, &str)] = &[("TERM", "foot")];
    for (pairs, answer, terminal) in [
        (urxvt, &b"\x1b[?1;2c"[..], Terminal::Kitty),
        (st, b"\x1b[?6c", Terminal::Kitty),
        (foot, b"\x1b[?62;4;22c", Terminal::Foot),
    ] {
        let r = Replies::parse(answer);
        assert!(r.complete && r.xtversion.is_none(), "{r:?}");
        let d = detect(&env(pairs), Some(&r)).unwrap();
        assert_eq!(d.terminal, terminal, "{d}");
        assert!(
            matches!(
                route("claude", &d, &Facts::from_replies(&r)),
                Choice::Compose(_)
            ),
            "{d}"
        );
        assert!(!on_linux(Switch::Default, "claude", pairs, answer), "{d}");
        assert!(on_linux(Switch::On, "claude", pairs, answer), "{d}");
    }
}

#[test]
fn over_ssh_nothing_is_composed_by_default() {
    // kitty or foot on another machine: the pair was proved here.
    for (terminal, answer) in [
        (("KITTY_WINDOW_ID", "1"), &b""[..]),
        (
            ("TERM", "xterm-kitty"),
            b"\x1bP>|kitty(0.35.2)\x1b\\\x1b[?62;c",
        ),
        (("TERM", "foot"), b""),
        (("TERM", "foot"), b"\x1bP>|foot(1.16.2)\x1b\\\x1b[?62;4;22c"),
    ] {
        for ssh in [
            ("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22"),
            ("SSH_CLIENT", "10.0.0.2 50000 22"),
            ("SSH_TTY", "/dev/pts/3"),
        ] {
            let pairs = [terminal, ssh];
            assert!(
                !on_linux(Switch::Default, "claude", &pairs, answer),
                "{pairs:?}"
            );
            assert!(on_linux(Switch::On, "claude", &pairs, answer), "{pairs:?}");
        }
    }
}

#[test]
fn kitty_and_foot_found_here_are_composed_by_default_answered_or_not() {
    for (pairs, answer) in [
        (&[("KITTY_WINDOW_ID", "1")][..], &b""[..]),
        (
            &[("TERM", "xterm-kitty")],
            b"\x1bP>|kitty(0.35.2)\x1b\\\x1b[?62;c",
        ),
        (&[("TERM", "foot")], b""),
        (
            &[("TERM", "foot")],
            b"\x1bP>|foot(1.16.2)\x1b\\\x1b[?62;4;22c",
        ),
        (&[("TERM", "foot"), ("SSH_TTY", "")], b""),
    ] {
        assert!(
            on_linux(Switch::Default, "claude", pairs, answer),
            "{pairs:?}"
        );
        assert!(!on_linux(Switch::Off, "claude", pairs, answer), "{pairs:?}");
    }
}
