use std::collections::HashMap;

use super::{CUT, Choice, SIXEL, Sink, ask, pick, places_again, route, source_rect, unplaces};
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

fn found_with(pairs: &[(&str, &str)], r: &Replies) -> Detected {
    detect(&env(pairs), Some(r)).unwrap()
}

fn choose(pairs: &[(&str, &str)]) -> Choice {
    route("opencode", &found(pairs), &Facts::default())
}

const COMPOSED: &[(&[(&str, &str)], Sink)] = &[
    (&[("WT_SESSION", "1")], Sink::Sixel),
    (&[("TERM", "xterm-kitty")], Sink::PlaceholderKitty),
    (&[("TERM_PROGRAM", "ghostty")], Sink::PlaceholderSteps),
    (&[("TERM_PROGRAM", "iTerm.app")], Sink::PlaceholderSteps),
    (&[("TERM_PROGRAM", "WarpTerminal")], Sink::Precut),
    (&[("TERM_PROGRAM", "WezTerm")], Sink::Precut),
    (&[("TERM_PROGRAM", "vscode")], Sink::Precut),
    (&[("TERM_PROGRAM", "rex")], Sink::Precut),
    (&[("TERM", "foot")], Sink::Sixel),
    (
        &[("TERM_PROGRAM", "WarpTerminal"), ("HERDR_PANE_ID", "p")],
        Sink::Precut,
    ),
    (
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
        Sink::Precut,
    ),
];

/// Composed as text, and why.
const AS_TEXT: &[(&[(&str, &str)], &str)] = &[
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
        &[
            ("TERM_PROGRAM", "herdr"),
            ("__CFBundleIdentifier", "com.apple.Terminal"),
        ],
        "the terminal herdr runs in shows no pictures",
    ),
    (
        &[("TERM_PROGRAM", "herdr"), ("VTE_VERSION", "7600")],
        "the terminal herdr runs in shows no pictures",
    ),
];

#[test]
fn every_terminal_by_harness_pair_of_the_scope() {
    for harness in HARNESSES {
        for (env, sink) in COMPOSED {
            let got = route(harness, &found(env), &Facts::default());
            assert_eq!(got, Choice::Compose(*sink), "{harness} {env:?}");
        }
        for (env, why) in AS_TEXT {
            let got = route(harness, &found(env), &Facts::default());
            assert_eq!(got, Choice::Text(why), "{harness} {env:?}");
        }
    }
}

#[test]
fn a_multiplexer_is_drawn_as_text_even_with_the_route_forced() {
    for name in ["TMUX", "STY"] {
        for forced in Route::ALL {
            let got = choose(&[
                ("TERM_PROGRAM", "ghostty"),
                (name, "x"),
                ("TILES_ROUTE", forced.name()),
            ]);
            assert!(
                matches!(got, Choice::Text(why) if why.ends_with("between Tiles and the terminal")),
                "{name} {forced:?} {got:?}"
            );
        }
    }
}

/// Behind herdr a forced route is tried where herdr passes it: cut
/// pictures, and no placeholder cells or sixel.
#[test]
fn a_route_forced_behind_a_multiplexer_is_taken_where_it_passes() {
    for pane in [
        &[("TERM_PROGRAM", "herdr")][..],
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
        &[("TERM_PROGRAM", "ghostty"), ("HERDR_PANE_ID", "p")],
    ] {
        let with = |route: &'static str| {
            let mut vars = pane.to_vec();
            vars.push(("TILES_ROUTE", route));
            choose(&vars)
        };
        assert_eq!(
            with("kitty-precut"),
            Choice::Compose(Sink::Precut),
            "{pane:?}"
        );
        assert_eq!(
            with("kitty-placeholders"),
            Choice::Text("herdr ignores the placeholder cells' row mark"),
            "{pane:?}"
        );
        assert_eq!(
            with("sixel"),
            Choice::Text("herdr passes no sixel"),
            "{pane:?}"
        );
        assert_eq!(
            with("text"),
            Choice::Text("the terminal shows no pictures"),
            "{pane:?}"
        );
    }
    // A terminal named behind it is drawn as that terminal draws, cut.
    assert_eq!(
        choose(&[("TERM_PROGRAM", "herdr"), ("TILES_TERMINAL", "kitty")]),
        Choice::Compose(Sink::Precut)
    );
    assert_eq!(
        choose(&[("TERM_PROGRAM", "herdr"), ("TILES_TERMINAL", "foot")]),
        Choice::Text("herdr passes no sixel")
    );
    assert_eq!(
        choose(&[
            ("TERM_PROGRAM", "herdr"),
            ("TILES_TERMINAL", "apple-terminal")
        ]),
        Choice::Text("the terminal herdr runs in shows no pictures")
    );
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
        Choice::Text("the terminal has no placeholder cells")
    );
    assert_eq!(
        choose(&[("TERM_PROGRAM", "Apple_Terminal"), precut]),
        Choice::Text("the terminal has no kitty graphics")
    );
    assert_eq!(
        choose(&[("TERM_PROGRAM", "ghostty"), ("TILES_ROUTE", "text")]),
        Choice::Text("the terminal shows no pictures")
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
fn xterm_with_or_without_its_name_is_composed_as_text() {
    assert_eq!(
        answered(XTERM, true).0,
        Choice::Text("the terminal shows no pictures")
    );
    // An xterm too old to say its name answers the rest the same.
    let at = XTERM.windows(2).position(|w| w == b"\x1b]").unwrap();
    let (got, second) = answered(&XTERM[at..], true);
    assert_eq!(
        got,
        Choice::Text("the terminal answered no picture protocol")
    );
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
        Choice::Text("sixel pictures are off in this build"),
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
        Choice::Text("the terminal answered no picture protocol"),
        Choice::Text("the terminal answered no picture protocol"),
    ),
    (
        "neither",
        b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07\x1b[?1;2c",
        Choice::Text("the terminal answered no picture protocol"),
        Choice::Text("the terminal answered no picture protocol"),
    ),
    (
        "silent",
        b"",
        Choice::Text("the terminal did not answer in time"),
        Choice::Text("the terminal did not answer in time"),
    ),
    (
        "late: the time-out cut it before its device attributes",
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t",
        Choice::Text("the terminal did not answer in time"),
        Choice::Text("the terminal did not answer in time"),
    ),
    (
        "garbage",
        b"\x1b[?6x;4c\x1b_Gi=31;OK\xff\xfe\x1b[?;;c\x1b]11;rgb:zz/zz/zz\x07",
        Choice::Text("the terminal did not answer in time"),
        Choice::Text("the terminal did not answer in time"),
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
        // Every text choice says why, in words.
        for c in [got, *with] {
            assert!(
                !matches!(c, Choice::Text(w) if w.trim().is_empty()),
                "{what}"
            );
        }
    }
}

#[test]
fn an_unknown_terminal_inside_a_multiplexer_is_drawn_as_text() {
    for (name, why) in [
        ("TMUX", "tmux is between Tiles and the terminal"),
        ("STY", "screen is between Tiles and the terminal"),
    ] {
        let r = Replies::parse(KONSOLE);
        let d = detect(&|k: &str| (k == name).then(|| "x".to_string()), Some(&r)).unwrap();
        assert_eq!(d.terminal, Terminal::Unknown);
        let got = pick("opencode", &d, &Facts::from_replies(&r), &[], true);
        assert_eq!(got, Choice::Text(why));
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
        Choice::Text("the terminal shows no pictures")
    );
}

#[test]
fn a_cut_pair_is_drawn_as_text_and_says_why() {
    let warp = found(&[("TERM_PROGRAM", "WarpTerminal")]);
    let ghostty = found(&[("TERM_PROGRAM", "ghostty")]);
    let f = Facts::default();
    let pi = [(Some("pi"), None, "Pi is late")];
    assert_eq!(
        pick("pi", &warp, &f, &pi, SIXEL),
        Choice::Text("Pi is late")
    );
    assert_eq!(
        pick("pi", &ghostty, &f, &pi, SIXEL),
        Choice::Text("Pi is late")
    );
    assert_eq!(
        pick("codex", &warp, &f, &pi, SIXEL),
        Choice::Compose(Sink::Precut)
    );
    let all = [(None, Some(Terminal::Warp), "by bytes only")];
    for harness in HARNESSES {
        assert_eq!(
            pick(harness, &warp, &f, &all, SIXEL),
            Choice::Text("by bytes only")
        );
        assert!(matches!(
            pick(harness, &ghostty, &f, &all, SIXEL),
            Choice::Compose(_)
        ));
    }
    // A pair drawn as text for another reason keeps its own.
    let tmux = found(&[("TERM_PROGRAM", "tmux")]);
    assert_eq!(
        pick("pi", &tmux, &f, &pi, SIXEL),
        Choice::Text("tmux is between Tiles and the terminal")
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
        Choice::Text("the terminal does not say it draws sixel")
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
fn the_second_round_is_asked_only_where_pictures_show_and_answered() {
    let whole = Replies::parse(b"\x1b[?62c");
    let d = found(&[("TERM_PROGRAM", "ghostty")]);
    assert_eq!(ask("opencode", &d, Some(&whole)), Some(QUERIES));
    assert_eq!(ask("opencode", &d, None), None);
    assert_eq!(ask("opencode", &d, Some(&Replies::default())), None);
    // Terminal.app prints a question it does not know.
    for (env, _) in AS_TEXT {
        assert_eq!(ask("opencode", &found(env), Some(&whole)), None, "{env:?}");
    }
}

/// How a card is drawn, as the table in `docs/surfaces.md` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawn {
    Placeholders,
    Cut,
    Sixel,
    Text,
}

fn drawn(choice: Choice) -> Drawn {
    match choice.sink() {
        Sink::PlaceholderKitty | Sink::PlaceholderSteps => Drawn::Placeholders,
        Sink::Precut => Drawn::Cut,
        Sink::Sixel => Drawn::Sixel,
        Sink::Text => Drawn::Text,
    }
}

/// Each terminal of the table in `docs/surfaces.md`, by its variables.
/// Variables, as a terminal sets them.
type Vars = &'static [(&'static str, &'static str)];

const TABLE: &[(&str, Vars, Drawn)] = &[
    ("kitty", &[("TERM", "xterm-kitty")], Drawn::Placeholders),
    (
        "Ghostty",
        &[("TERM_PROGRAM", "ghostty")],
        Drawn::Placeholders,
    ),
    (
        "iTerm2",
        &[("TERM_PROGRAM", "iTerm.app")],
        Drawn::Placeholders,
    ),
    ("Warp", &[("TERM_PROGRAM", "WarpTerminal")], Drawn::Cut),
    ("WezTerm", &[("TERM_PROGRAM", "WezTerm")], Drawn::Cut),
    ("VS Code", &[("TERM_PROGRAM", "vscode")], Drawn::Cut),
    ("Rex", &[("TERM_PROGRAM", "rex")], Drawn::Cut),
    ("foot", &[("TERM", "foot")], Drawn::Sixel),
    ("Windows Terminal", &[("WT_SESSION", "1")], Drawn::Sixel),
    (
        "Terminal.app",
        &[("TERM_PROGRAM", "Apple_Terminal")],
        Drawn::Text,
    ),
    ("Alacritty", &[("TERM", "alacritty")], Drawn::Text),
    ("GNOME Terminal", &[("VTE_VERSION", "7600")], Drawn::Text),
    (
        "kitty inside tmux",
        &[("KITTY_WINDOW_ID", "1"), ("TMUX", "/t,1,0")],
        Drawn::Text,
    ),
    (
        "Ghostty inside GNU screen",
        &[("TERM_PROGRAM", "ghostty"), ("STY", "1.x")],
        Drawn::Text,
    ),
    (
        "WezTerm inside herdr",
        &[("TERM_PROGRAM", "herdr"), ("WEZTERM_UNIX_SOCKET", "/w")],
        Drawn::Cut,
    ),
    (
        "Rex inside herdr",
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
        Drawn::Cut,
    ),
    (
        "Ghostty inside herdr",
        &[("TERM_PROGRAM", "herdr"), ("GHOSTTY_RESOURCES_DIR", "/g")],
        Drawn::Cut,
    ),
    (
        "kitty inside herdr",
        &[("TERM_PROGRAM", "herdr"), ("KITTY_PID", "42")],
        Drawn::Cut,
    ),
    (
        "Terminal.app inside herdr",
        &[
            ("TERM_PROGRAM", "herdr"),
            ("__CFBundleIdentifier", "com.apple.Terminal"),
        ],
        Drawn::Text,
    ),
    (
        "Rex inside tmux",
        &[
            ("TERM_PROGRAM", "tmux"),
            ("TMUX", "/t,1,0"),
            ("REX_BLOCK", "b"),
        ],
        Drawn::Text,
    ),
];

/// Konsole 23.08.5's first round with kitty graphics and sixel, with sixel
/// alone, and with neither.
const KONSOLE_ANSWERS: [(&[u8], Drawn); 3] = [
    (KONSOLE, Drawn::Cut),
    (b"\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1;4c", Drawn::Sixel),
    (b"\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1c", Drawn::Text),
];

#[test]
fn each_terminal_draws_a_card_as_the_documentation_says() {
    for harness in HARNESSES {
        for (name, env, how) in TABLE {
            let got = route(harness, &found(env), &Facts::default());
            assert_eq!(drawn(got), *how, "{harness} in {name}: {got:?}");
        }
        // Konsole, which Tiles does not know, by what it answers; and so
        // when it was opened from a shell in kitty and kept its variables.
        let inherited: &[(&str, &str)] = &[
            ("TERM", "xterm-256color"),
            ("KITTY_WINDOW_ID", "1"),
            ("KONSOLE_VERSION", "230805"),
        ];
        for env in [NAMELESS, inherited] {
            for (bytes, how) in KONSOLE_ANSWERS {
                let r = Replies::parse(bytes);
                let map: HashMap<&str, &str> = env.iter().copied().collect();
                let d = detect(&|k: &str| map.get(k).map(|v| (*v).to_string()), Some(&r)).unwrap();
                let got = route(harness, &d, &Facts::from_replies(&r));
                assert_eq!(drawn(got), how, "{harness} {env:?} {r:?}: {got:?}");
                assert_eq!(ask(harness, &d, Some(&r)), None, "{env:?}");
            }
        }
        // VS Code opened from a shell in kitty keeps KITTY_WINDOW_ID; its
        // xterm.js answers kitty graphics, so it draws cut pictures.
        let vscode = [("TERM_PROGRAM", "vscode"), ("KITTY_WINDOW_ID", "1")];
        let r = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|xterm.js(5.5.0)\x1b\\\x1b[?62;22c");
        let d = found_with(&vscode, &r);
        let got = route(harness, &d, &Facts::from_replies(&r));
        assert_eq!(
            drawn(got),
            Drawn::Cut,
            "{harness} VS Code in kitty: {got:?}"
        );
    }
}

/// VS Code's xterm.js with `terminal.integrated.enableImages` off, its
/// default, answers the whole first round and names neither kitty graphics
/// nor sixel; turned on, it answers both (xterm.js 6.1.0-beta in VS Code
/// 1.150 on a Mac). A picture sent with it off is never shown: each card's
/// block stayed blank.
#[test]
fn vs_code_with_images_off_draws_each_card_as_text() {
    let env = [("TERM_PROGRAM", "vscode"), ("TERM", "xterm-256color")];
    let off = Replies::parse(b"\x1bP>|xterm.js(6.1.0-beta.337)\x1b\\\x1b[?1;2c");
    assert!(off.complete && !off.kitty_graphics && !off.sixel, "{off:?}");
    let on =
        Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|xterm.js(6.1.0-beta.337)\x1b\\\x1b[?1;2;4c");
    for harness in HARNESSES {
        let d = found_with(&env, &off);
        assert_eq!(d.terminal, Terminal::Vscode);
        assert_eq!(d.route, Route::Text, "{}", d.reason);
        assert_eq!(
            route(harness, &d, &Facts::from_replies(&off)),
            Choice::Text("the terminal shows no pictures"),
            "{harness}"
        );
        assert_eq!(ask(harness, &d, Some(&off)), None, "{harness}");
        let d = found_with(&env, &on);
        assert_eq!(d.route, Route::KittyPrecut, "{}", d.reason);
        assert_eq!(
            route(harness, &d, &Facts::from_replies(&on)),
            Choice::Compose(Sink::Precut),
            "{harness}"
        );
    }
    // Kitty graphics alone keeps the cut-picture route, and sixel alone
    // takes the sixel route; a first round cut short, or none, proves
    // nothing, as for every known terminal.
    for bytes in [
        &b"\x1b_Gi=31;OK\x1b\\\x1b[?1;2c"[..],
        b"\x1bP>|xterm.js(6.1.0-beta.337)\x1b\\",
    ] {
        let r = Replies::parse(bytes);
        let d = found_with(&env, &r);
        assert_eq!(d.route, Route::KittyPrecut, "{bytes:?}");
    }
    let sixel = Replies::parse(b"\x1b[?1;2;4c");
    let d = found_with(&env, &sixel);
    assert_eq!(d.route, Route::Sixel, "{}", d.reason);
    for harness in HARNESSES {
        assert_eq!(
            route(harness, &d, &Facts::from_replies(&sixel)),
            Choice::Compose(Sink::Sixel),
            "{harness}"
        );
    }
    assert_eq!(found(&env).route, Route::KittyPrecut);
    // Named by the person, VS Code keeps its route whatever it answered.
    let named = found_with(&[("TILES_TERMINAL", "vscode")], &off);
    assert_eq!(named.route, Route::KittyPrecut);
    // Under GNU screen it is screen that answers, and the reason names it.
    let screen = [
        ("TERM_PROGRAM", "vscode"),
        ("TERM", "screen"),
        ("STY", "1.pts-0.host"),
    ];
    let d = found_with(&screen, &off);
    assert_eq!(d.terminal, Terminal::Vscode);
    assert_eq!(d.route, Route::Text);
    assert!(
        d.reason.contains("the multiplexer passes no graphics"),
        "{}",
        d.reason
    );
    assert!(!d.reason.contains("enableImages"), "{}", d.reason);
}

/// What a herdr 0.9.5 pane answered the first round in a lab on
/// 29 December 2026, with nothing answering on the terminal's side: herdr
/// answers XTVERSION as libghostty and the kitty graphics query itself, so
/// neither names the terminal it runs in.
const HERDR: &[u8] = b"\x1bP>|libghostty\x1b\\\x1b_Gi=31;OK\x1b\\\x1b[6;16;8t\x1b[?62;22c";

/// A herdr pane's variables: herdr sets `TERM` and `TERM_PROGRAM` and takes
/// out `KITTY_WINDOW_ID`, `WEZTERM_PANE` and `ITERM_SESSION_ID`, and leaves
/// the terminal's others, as the same lab read them.
fn pane(outer: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut vars = vec![
        ("TERM", "xterm-256color"),
        ("TERM_PROGRAM", "herdr"),
        ("TERM_PROGRAM_VERSION", "0.9.5"),
        ("HERDR_ENV", "1"),
        ("HERDR_PANE_ID", "w1:p1"),
    ];
    vars.extend_from_slice(outer);
    vars
}

#[test]
fn pictures_pass_a_multiplexer_that_carries_kitty_graphics_to_a_terminal_that_draws_them() {
    let r = Replies::parse(HERDR);
    for (name, outer) in [
        ("Rex", &[("REX_BLOCK", "b1"), ("REX_BIN_DIR", "/r")][..]),
        ("Ghostty", &[("GHOSTTY_RESOURCES_DIR", "/g")]),
        ("kitty", &[("KITTY_PID", "42"), ("KITTY_PUBLIC_KEY", "k")]),
        ("WezTerm", &[("WEZTERM_UNIX_SOCKET", "/w")]),
        ("Warp", &[("WARP_SESSION_ID", "w")]),
    ] {
        for harness in HARNESSES {
            let d = found_with(&pane(outer), &r);
            let got = route(harness, &d, &Facts::from_replies(&r));
            assert_eq!(
                got,
                Choice::Compose(Sink::Precut),
                "{harness} in {name}: {d}"
            );
            // And with no answers, as `tiles doctor` run by a tool sees it.
            let d = found(&pane(outer));
            let got = route(harness, &d, &Facts::default());
            assert_eq!(
                got,
                Choice::Compose(Sink::Precut),
                "{harness} in {name}: {d}"
            );
        }
    }
    // A terminal nothing names behind it is drawn as herdr draws, once
    // herdr has answered, as v0.3.3 drew there.
    for harness in HARNESSES {
        let d = found_with(&pane(&[("TERM_SESSION_ID", "t")]), &r);
        let got = route(harness, &d, &Facts::from_replies(&r));
        assert_eq!(got, Choice::Compose(Sink::Precut), "{harness}: {d}");
    }
}

/// Pictures are held back behind herdr only where they cannot pass: a
/// terminal that draws none or only sixel, or herdr's own kitty graphics off.
#[test]
fn a_multiplexer_that_carries_kitty_graphics_holds_them_back_only_where_they_cannot_pass() {
    let r = Replies::parse(HERDR);
    let off = Replies::parse(b"\x1bP>|libghostty\x1b\\\x1b[6;16;8t\x1b[?62;22c");
    for (outer, answers, why) in [
        (
            &[("__CFBundleIdentifier", "com.apple.Terminal")][..],
            &r,
            "the terminal herdr runs in shows no pictures",
        ),
        (
            &[("ALACRITTY_WINDOW_ID", "5")],
            &r,
            "the terminal herdr runs in shows no pictures",
        ),
        (
            &[("VTE_VERSION", "7600")],
            &r,
            "the terminal herdr runs in shows no pictures",
        ),
        (
            &[("REX_BLOCK", "b1")],
            &off,
            "herdr's own kitty graphics are off",
        ),
        (&[], &off, "herdr's own kitty graphics are off"),
    ] {
        let d = found_with(&pane(outer), answers);
        let got = route("opencode", &d, &Facts::from_replies(answers));
        assert_eq!(got, Choice::Text(why), "{outer:?}: {d}");
    }
}

#[test]
fn source_rect_is_kept_where_the_terminal_cuts_a_picture_to_it() {
    for env in [
        &[("TERM_PROGRAM", "rex")][..],
        &[("TERM_PROGRAM", "WezTerm")],
        &[("TERM_PROGRAM", "vscode")],
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
    ] {
        assert!(source_rect(&found(env)), "{env:?}");
    }
    for env in [
        &[("TERM_PROGRAM", "WarpTerminal")][..],
        &[("TERM", "xterm-kitty")],
        &[("TERM_PROGRAM", "ghostty")],
    ] {
        assert!(!source_rect(&found(env)), "{env:?}");
    }
}

#[test]
fn places_again_only_on_rex_with_nothing_between() {
    assert!(places_again(&found(&[("TERM_PROGRAM", "rex")])));
    for env in [
        &[("TERM_PROGRAM", "WezTerm")][..],
        &[("TERM_PROGRAM", "vscode")],
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
        &[("TERM_PROGRAM", "WarpTerminal")],
        &[("TERM", "xterm-kitty")],
        &[("TERM_PROGRAM", "ghostty")],
    ] {
        assert!(!places_again(&found(env)), "{env:?}");
    }
}

#[test]
fn unplaces_only_where_a_multiplexer_passes_pictures_on() {
    for env in [
        &[("TERM_PROGRAM", "herdr")][..],
        &[("TERM_PROGRAM", "herdr"), ("REX_BLOCK", "b")],
        &[("HERDR_PANE_ID", "p"), ("TERM", "xterm-256color")],
    ] {
        assert!(unplaces(&found(env)), "{env:?}");
    }
    for env in [
        &[("TERM_PROGRAM", "rex")][..],
        &[("TERM_PROGRAM", "WezTerm")],
        &[("TERM_PROGRAM", "vscode")],
        &[("TERM_PROGRAM", "WarpTerminal")],
        &[("TERM", "xterm-kitty")],
        &[("TERM_PROGRAM", "ghostty")],
        &[("TERM_PROGRAM", "tmux"), ("TERM", "xterm-kitty")],
    ] {
        assert!(!unplaces(&found(env)), "{env:?}");
    }
}
