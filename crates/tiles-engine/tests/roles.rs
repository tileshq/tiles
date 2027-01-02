//! ADR-257's colour roles: the sibling line colour of each category, the
//! one context grey, which Other takes too, and the tonal ramp a theme may carry,
//! the checks each meets wherever a theme carries it, and where the engine
//! draws them: the lines beside a named line at two to four series and from
//! five, a lone ranked bar chart and its Other, and, in a theme without them,
//! the colours drawn before.
// The formulas keep the published papers' one-letter names.
#![allow(clippy::many_single_char_names, clippy::similar_names)]

use std::path::PathBuf;

use tiles_engine::color::Rgba;
use tiles_engine::scene::{Emphasis, Part, Shape};
use tiles_engine::tokens::Palette;
use tiles_engine::{Align, Engine, Options, Scene, Theme, Tokens};

mod cvd;
use cvd::{
    MACHADO_DEUTAN, MACHADO_PROTAN, MACHADO_TRITAN, ciede2000, contrast, lab, lch, linear, simulate,
};

fn engine() -> Engine {
    Engine::new().expect("the embedded assets should load")
}

fn fixture(form: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{form}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn plain_tokens() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/plain/tokens.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn parse(v: &serde_json::Value) -> tiles_intent::Intent {
    tiles_intent::parse(&v.to_string()).unwrap()
}

/// `v` drawn in `theme`.
fn scene_in(e: &Engine, v: &serde_json::Value, theme: Theme) -> Scene {
    let opts = Options {
        theme,
        ..Options::default()
    };
    e.scene(&parse(v), &opts).unwrap()
}

/// Each line mark's first row and its role and colour, by that row.
fn lines(s: &Scene) -> Vec<(usize, Emphasis, Rgba)> {
    let mut out: Vec<(usize, Emphasis, Rgba)> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Line { .. }))
        .filter_map(|m| m.datum.map(|d| (d, m.emphasis, Rgba { a: 255, ..m.color })))
        .collect();
    out.sort_by_key(|l| l.0);
    out
}

/// Each bar's category, role and colour.
fn bars(e: &Engine, s: &Scene, intent: &tiles_intent::Intent) -> Vec<(String, Emphasis, Rgba)> {
    let x = intent.column("x").unwrap();
    let _ = e;
    s.marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .filter_map(|m| {
            m.datum.map(|d| {
                (
                    intent.table.rows[d][x].label(),
                    m.emphasis,
                    Rgba { a: 255, ..m.color },
                )
            })
        })
        .collect()
}

/// A multi-line of `n` series over four months, the first named when
/// `named`.
fn lines_of(n: usize, named: bool) -> serde_json::Value {
    let names = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot"];
    let rows: Vec<serde_json::Value> = names[..n]
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            ["Q1", "Q2", "Q3", "Q4"].iter().enumerate().map(move |(k, q)| {
                serde_json::json!({"quarter": q, "team": s, "deals": 20 + 9 * i + 2 * k})
            })
        })
        .collect();
    let mut v = serde_json::json!({
        "v": 1,
        "form": "multi-line",
        "title": "Alpha closed the most deals",
        "claim": {"kind": "compare", "tone": "good"},
        "fields": {"x": "quarter", "y": "deals", "series": "team"},
        "data": {"rows": rows}
    });
    if named {
        v["highlight"] = serde_json::json!(["Alpha"]);
    } else {
        v["title"] = "Deals by team".into();
    }
    v
}

// ------------------------------------------------------------- the tokens

#[test]
fn adr257_the_plain_themes_carry_every_role() {
    if tiles_engine::SEAL_SOURCE != "assets" {
        return; // A design pack carries the keys it carries.
    }
    let e = engine();
    for p in e.tokens().themes.all() {
        assert_eq!(
            p.siblings.len(),
            p.categorical.len(),
            "{}: a sibling per category",
            p.name
        );
        assert!(p.context_grey.is_some(), "{}: a context grey", p.name);
        assert!(p.ramp.len() >= 2, "{}: a tonal ramp", p.name);
    }
}

#[test]
fn adr257_tokens_refuse_a_sibling_list_of_another_length_a_one_step_ramp_or_a_ramp_without_its_grey()
 {
    let mut short = plain_tokens();
    let siblings = &mut short["themes"]["list"][0]["siblings"];
    siblings.as_array_mut().unwrap().pop();
    let err = Tokens::from_json(&short.to_string()).unwrap_err();
    assert!(err.contains("siblings"), "{err}");
    let mut one = plain_tokens();
    one["themes"]["list"][1]["ramp"] = serde_json::json!(["#2c7a75"]);
    let err = Tokens::from_json(&one.to_string()).unwrap_err();
    assert!(err.contains("ramp"), "{err}");
    // A ramp's Other is the one context grey, so a ramp needs one.
    let mut greyless = plain_tokens();
    greyless["themes"]["list"][0]
        .as_object_mut()
        .unwrap()
        .remove("context_grey");
    let err = Tokens::from_json(&greyless.to_string()).unwrap_err();
    assert!(
        err.contains("ramp") && err.contains("context_grey"),
        "{err}"
    );
    // A theme with none of the keys still loads, as a pack sealed before them.
    let mut none = plain_tokens();
    for t in none["themes"]["list"].as_array_mut().unwrap() {
        for k in ["siblings", "context_grey", "ramp"] {
            t.as_object_mut().unwrap().remove(k);
        }
    }
    let t = Tokens::from_json(&none.to_string()).unwrap();
    let p = t.themes.default_palette();
    assert!(p.siblings.is_empty() && p.ramp.is_empty());
    assert!(p.context_grey.is_none());
    // Other is the one context grey: a theme carrying a grey of its own is
    // refused.
    let mut other = plain_tokens();
    other["themes"]["list"][0]["other"] = serde_json::json!("#787774");
    let err = Tokens::from_json(&other.to_string()).unwrap_err();
    assert!(err.contains("other"), "{err}");
}

/// How `c` is seen with each vision.
const VISIONS: [(&str, Option<&[[f64; 3]; 3]>); 4] = [
    ("normal vision", None),
    ("deuteranopia", Some(&MACHADO_DEUTAN)),
    ("protanopia", Some(&MACHADO_PROTAN)),
    ("tritanopia", Some(&MACHADO_TRITAN)),
];

fn distance(a: Rgba, b: Rgba, m: Option<&[[f64; 3]; 3]>) -> f64 {
    let seen = |c: Rgba| lab(m.map_or_else(|| linear(c), |m| simulate(c, m)));
    ciede2000(seen(a), seen(b))
}

fn hue_gap(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The fill a ranked chart's unnamed bars draw at: ADR-256's primary fill
/// (Intensity = Role). Pull request 541 owns this constant; the copy here
/// checks the ramp as it is drawn.
const PRIMARY_FILL: f32 = 0.78;

/// `c` drawn at the primary fill over the card `card`.
fn drawn(c: Rgba, card: Rgba) -> Rgba {
    card.mix(c, PRIMARY_FILL)
}

/// Every way `p`'s role colours miss ADR-257's checks.
fn role_failures(p: &Palette) -> Vec<String> {
    let theme = &p.name;
    let mut out = Vec::new();
    for (i, (s, ink)) in p.siblings.iter().zip(&p.categorical).enumerate() {
        let r = contrast(*s, p.card);
        if r < 3.0 {
            out.push(format!(
                "{theme}: sibling_{} is {r:.2}:1 on the card",
                i + 1
            ));
        }
        let d = distance(*s, *ink, None);
        if d < 3.0 {
            out.push(format!(
                "{theme}: sibling_{} is {d:.1} from its ink, no colour of its own",
                i + 1
            ));
        }
        let (_, sc, sh) = lch(*s);
        let (_, ic, ih) = lch(*ink);
        if sc >= 10.0 && ic >= 10.0 && hue_gap(sh, ih) > 30.0 {
            out.push(format!(
                "{theme}: sibling_{} is {:.0} degrees of hue from its ink",
                i + 1,
                hue_gap(sh, ih)
            ));
        }
    }
    if let Some(g) = p.context_grey {
        let name = "context_grey";
        let r = contrast(g, p.card);
        if r < 3.0 {
            out.push(format!("{theme}: {name} is {r:.2}:1 on the card"));
        }
        let (_, chroma, _) = lch(g);
        if chroma >= 10.0 {
            out.push(format!(
                "{theme}: {name} carries colour, chroma {chroma:.1}"
            ));
        }
        for (k, c) in std::iter::once(p.accent)
            .chain(p.categorical.iter().copied())
            .enumerate()
        {
            for (kind, m) in VISIONS {
                let d = distance(g, c, m);
                if d < 8.0 {
                    out.push(format!(
                        "{theme}: {name} is {d:.1} from {} with {kind}",
                        if k == 0 {
                            "the accent".to_string()
                        } else {
                            format!("cat_{k}")
                        }
                    ));
                }
            }
        }
    }
    ramp_failures(p, &mut out);
    out
}

/// Every way `p`'s tonal ramp misses ADR-257's checks, pushed onto `out`.
fn ramp_failures(p: &Palette, out: &mut Vec<String>) {
    let theme = &p.name;
    if !p.ramp.is_empty() {
        let (_, _, accent_hue) = lch(p.accent);
        for (k, s) in p.ramp.iter().enumerate() {
            let (_, c, h) = lch(*s);
            if c >= 10.0 && hue_gap(h, accent_hue) > 10.0 {
                out.push(format!(
                    "{theme}: ramp step {} is {:.0} degrees of hue from the accent",
                    k + 1,
                    hue_gap(h, accent_hue)
                ));
            }
        }
        let from_card: Vec<f64> = p.ramp.iter().map(|s| distance(*s, p.card, None)).collect();
        if from_card.windows(2).any(|w| w[1] >= w[0]) {
            out.push(format!(
            "{theme}: each ramp step stands nearer the card than the one before: {from_card:.1?}"
        ));
        }
        // As drawn: a ranked chart's bars take the primary fill over the card.
        for (k, w) in p.ramp.windows(2).enumerate() {
            let r = contrast(drawn(w[0], p.card), drawn(w[1], p.card));
            if r < 1.1 {
                out.push(format!(
                    "{theme}: ramp steps {} and {} drawn at the primary fill are {r:.3}:1 apart",
                    k + 1,
                    k + 2
                ));
            }
        }
        // With a highlight the unnamed bars take only the steps that stand
        // apart from the named bar's accent, so a ramp needs three of them.
        let apart = p
            .ramp
            .iter()
            .filter(|s| contrast(drawn(**s, p.card), drawn(p.accent, p.card)) >= 1.1)
            .count();
        if apart < 3 {
            out.push(format!(
                "{theme}: only {apart} ramp steps stand 1.1:1 from the accent as drawn"
            ));
        }
        for (k, s) in p.ramp.iter().enumerate() {
            let r = contrast(drawn(*s, p.card), p.card);
            if r < 3.0 {
                out.push(format!(
                    "{theme}: ramp step {} drawn at the primary fill is {r:.2}:1 on the card",
                    k + 1
                ));
            }
            if let Some(o) = p.context_grey {
                let d = distance(o, *s, None);
                if d < 8.0 {
                    out.push(format!("{theme}: Other is {d:.1} from ramp step {}", k + 1));
                }
            }
        }
    }
}

#[test]
fn adr257_every_themes_roles_stand_on_the_card_and_apart() {
    let e = engine();
    for p in e.tokens().themes.all() {
        let failures = role_failures(p);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

#[test]
fn adr257_a_faint_sibling_a_tinted_grey_or_a_ramp_that_turns_back_fails() {
    let e = engine();
    let good = e.tokens().themes.default_palette().clone();
    let mut faint = good.clone();
    faint.siblings = vec![faint.card; faint.categorical.len()];
    assert!(
        role_failures(&faint)
            .iter()
            .any(|f| f.contains("sibling_1"))
    );
    let mut tinted = good.clone();
    tinted.context_grey = Some(tinted.accent);
    assert!(
        role_failures(&tinted)
            .iter()
            .any(|f| f.contains("context_grey"))
    );
    let mut back = good.clone();
    back.ramp = vec![back.accent, back.card, back.accent];
    assert!(role_failures(&back).iter().any(|f| f.contains("ramp step")));
    let mut fading = good;
    fading.ramp = [
        "#41cacf", "#3aa5a8", "#358688", "#306f6f", "#2d5a5a", "#294a48",
    ]
    .iter()
    .map(|h| Rgba::parse(h).unwrap())
    .collect();
    fading.ramp[0] = fading.accent;
    let failures = role_failures(&fading);
    assert!(
        failures
            .iter()
            .any(|f| f.contains("ramp step 6 drawn") && f.ends_with(":1 on the card")),
        "{failures:?}"
    );
    // Two steps a reader cannot tell apart once drawn, and a step off the
    // accent's hue.
    let mut close = e.tokens().themes.default_palette().clone();
    close.ramp[2] = close.ramp[1];
    let failures = role_failures(&close);
    assert!(
        failures.iter().any(|f| f.contains("ramp steps 2 and 3")),
        "{failures:?}"
    );
    let mut near = e.tokens().themes.default_palette().clone();
    near.ramp = vec![near.accent; near.ramp.len()];
    let failures = role_failures(&near);
    assert!(
        failures
            .iter()
            .any(|f| f.contains("ramp steps stand 1.1:1 from the accent")),
        "{failures:?}"
    );
    let mut off = e.tokens().themes.default_palette().clone();
    off.ramp[1] = off.categorical[4];
    let failures = role_failures(&off);
    assert!(
        failures
            .iter()
            .any(|f| f.contains("ramp step 2 is") && f.contains("degrees of hue")),
        "{failures:?}"
    );
}

// ---------------------------------------------- lines beside a named line

#[test]
fn adr257_lines_beside_a_named_line_take_their_siblings_at_two_to_four_series() {
    let e = engine();
    for &theme in Theme::all() {
        let p = e.tokens().palette(theme);
        for n in 2..=4 {
            let s = scene_in(&e, &lines_of(n, true), theme);
            let drawn = lines(&s);
            assert_eq!(drawn.len(), n, "{theme:?} {n}: a line a series");
            assert_eq!(
                drawn[0].1,
                Emphasis::Accent,
                "{theme:?} {n}: the named line"
            );
            for (k, (_, emphasis, colour)) in drawn.iter().enumerate().skip(1) {
                assert_eq!(
                    (*emphasis, *colour),
                    (Emphasis::Sibling(k), p.siblings[k]),
                    "{theme:?} {n}: the {k}-th line beside the named one takes its sibling"
                );
            }
        }
    }
    // The multi-line fixture: its two lines beside the named one.
    let s = scene_in(&e, &fixture("multi-line"), Theme::default());
    let roles: Vec<Emphasis> = lines(&s).iter().map(|l| l.1).collect();
    assert!(roles.contains(&Emphasis::Sibling(1)) && roles.contains(&Emphasis::Sibling(2)));
}

#[test]
fn adr257_from_five_series_every_line_beside_the_named_one_takes_the_one_grey() {
    let e = engine();
    for &theme in Theme::all() {
        let p = e.tokens().palette(theme);
        for n in [5, 6] {
            let s = scene_in(&e, &lines_of(n, true), theme);
            let drawn = lines(&s);
            assert_eq!(drawn[0].1, Emphasis::Accent);
            for (_, emphasis, colour) in &drawn[1..] {
                assert_eq!(
                    (*emphasis, *colour),
                    (Emphasis::ContextGrey, p.context_grey.unwrap()),
                    "{theme:?} {n}: every line beside the named one is the one grey"
                );
            }
        }
    }
}

#[test]
fn adr257_with_nothing_named_lines_keep_the_categorical_order() {
    let e = engine();
    for n in [2, 4, 5] {
        let s = scene_in(&e, &lines_of(n, false), Theme::default());
        let roles: Vec<Emphasis> = lines(&s).iter().map(|l| l.1).collect();
        let want: Vec<Emphasis> = (0..n).map(Emphasis::Series).collect();
        assert_eq!(roles, want, "{n} series, none named");
    }
}

#[test]
fn adr257_hiding_a_series_on_the_pane_recolours_no_line() {
    let e = engine();
    for n in [4, 5] {
        let all = parse(&lines_of(n, true));
        let whole = lines(&e.scene(&all, &Options::default()).unwrap());
        let sc = all.column("series").unwrap();
        let mut left = all.clone();
        left.table.rows.retain(|r| r[sc].label() != "Delta");
        let kept = e
            .scene_keeping(&left, &all, &Options::default(), Align::default())
            .unwrap();
        // Rows renumber once Delta's go: compare by series name.
        let name = |i: &tiles_intent::Intent, row: usize| i.table.rows[row][sc].label();
        let want: Vec<(String, Emphasis)> = whole
            .iter()
            .filter(|l| name(&all, l.0) != "Delta")
            .map(|l| (name(&all, l.0), l.1))
            .collect();
        let got: Vec<(String, Emphasis)> = lines(&kept)
            .iter()
            .map(|l| (name(&left, l.0), l.1))
            .collect();
        assert_eq!(got, want, "{n} series less Delta keep their colours");
    }
}

#[test]
fn adr257_slope_and_bump_lines_beside_a_named_line_take_siblings() {
    let e = engine();
    for form in ["slope", "bump"] {
        let v = fixture(form);
        assert!(
            v.get("highlight").is_some(),
            "{form}: the fixture names a line"
        );
        let s = scene_in(&e, &v, Theme::default());
        let roles: Vec<Emphasis> = s.marks().map(|m| m.emphasis).collect();
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, Emphasis::Sibling(_) | Emphasis::ContextGrey)),
            "{form}: the lines beside the named one take a sibling or the grey"
        );
        assert!(
            !roles.iter().any(|r| matches!(r, Emphasis::Context(_))),
            "{form}: no context grey of ADR-047 where the theme has siblings"
        );
    }
}

#[test]
fn adr257_a_donuts_parts_beside_a_named_part_keep_the_context_greys() {
    let e = engine();
    let v = fixture("donut");
    assert!(v.get("highlight").is_some());
    let s = scene_in(&e, &v, Theme::default());
    assert!(
        s.marks()
            .any(|m| matches!(m.emphasis, Emphasis::Context(_))),
        "M28: a donut keeps its greys"
    );
    assert!(
        !s.marks()
            .any(|m| matches!(m.emphasis, Emphasis::Sibling(_)))
    );
}

// ---------------------------------------------------- a ranked bar chart

/// Six accounts' revenue, in the call's order, and an Other row when
/// `other`.
fn accounts(named: Option<&str>, other: bool, reversed: bool) -> serde_json::Value {
    let mut rows = vec![
        ("Acme", 184.0),
        ("Northwind", 412.5),
        ("Globex", 226.3),
        ("Initech", 97.4),
        ("Umbrella", 151.9),
        ("Hooli", 73.2),
    ];
    if other {
        rows.push(("Other", 260.0));
    }
    if reversed {
        rows.reverse();
    }
    let rows: Vec<serde_json::Value> = rows
        .iter()
        .map(|(a, v)| serde_json::json!({"account": a, "revenue": v}))
        .collect();
    let mut v = serde_json::json!({
        "v": 1,
        "form": "bar",
        "title": "New revenue by account",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "account", "y": "revenue"},
        "unit": "usd",
        "data": {"rows": rows}
    });
    if let Some(n) = named {
        v["highlight"] = serde_json::json!([n]);
        v["title"] = format!("{n} leads new revenue").into();
    }
    v
}

/// The accounts in rank order, largest first, Other left out.
const RANKED: [&str; 6] = [
    "Northwind",
    "Globex",
    "Acme",
    "Umbrella",
    "Initech",
    "Hooli",
];

#[test]
fn adr257_a_lone_ranked_bar_chart_takes_the_ramp_by_rank() {
    let e = engine();
    for &theme in Theme::all() {
        let p = e.tokens().palette(theme);
        let step = |r: usize| p.ramp[r.min(p.ramp.len() - 1)];
        for reversed in [false, true] {
            let v = accounts(None, false, reversed);
            let intent = parse(&v);
            let s = scene_in(&e, &v, theme);
            for (name, emphasis, colour) in bars(&e, &s, &intent) {
                let r = RANKED.iter().position(|n| *n == name).unwrap();
                assert_eq!(
                    (emphasis, colour),
                    (Emphasis::Ramp(r), step(r)),
                    "{theme:?}: {name}, rank {r}, takes its ramp step (reversed {reversed})"
                );
            }
        }
        // Named: the named bar takes the accent, the rest, in rank order,
        // the ramp steps that stand 1.1:1 from the accent as drawn, the last
        // of them past the end.
        let apart: Vec<usize> = (0..p.ramp.len())
            .filter(|&i| contrast(drawn(p.ramp[i], p.card), drawn(p.accent, p.card)) >= 1.1)
            .collect();
        let v = accounts(Some("Globex"), false, false);
        let intent = parse(&v);
        let s = scene_in(&e, &v, theme);
        let unnamed: Vec<&str> = RANKED.iter().copied().filter(|n| *n != "Globex").collect();
        for (name, emphasis, colour) in bars(&e, &s, &intent) {
            if name == "Globex" {
                assert_eq!(
                    (emphasis, colour),
                    (Emphasis::Accent, p.accent),
                    "{theme:?}"
                );
            } else {
                let k = unnamed.iter().position(|n| *n == name).unwrap();
                let q = apart[k.min(apart.len() - 1)];
                assert_eq!(
                    (emphasis, colour),
                    (Emphasis::Ramp(q), p.ramp[q]),
                    "{theme:?}: {name}, the {k}-th unnamed bar, takes the {k}-th step apart from the accent {apart:?}"
                );
            }
        }
    }
}

#[test]
fn adr257_other_takes_the_one_context_grey_in_the_ramp() {
    let e = engine();
    for &theme in Theme::all() {
        let p = e.tokens().palette(theme);
        let v = accounts(None, true, false);
        let intent = parse(&v);
        let s = scene_in(&e, &v, theme);
        let drawn = bars(&e, &s, &intent);
        let other = drawn.iter().find(|b| b.0 == "Other").expect("Other's bar");
        assert_eq!(
            (other.1, other.2),
            (Emphasis::ContextGrey, p.context_grey.unwrap()),
            "{theme:?}: Other is grey"
        );
        // Other takes no rank: Northwind, the largest, is still ramp step 1.
        let top = drawn.iter().find(|b| b.0 == "Northwind").unwrap();
        assert_eq!(top.1, Emphasis::Ramp(0), "{theme:?}");
        let globex = drawn.iter().find(|b| b.0 == "Globex").unwrap();
        assert_eq!(
            globex.1,
            Emphasis::Ramp(1),
            "{theme:?}: Other's 260 takes no rank"
        );
    }
}

#[test]
fn adr257_bars_whose_categories_recur_across_cards_keep_their_category_colours() {
    let e = engine();
    let p = e.tokens().palette(Theme::default());
    let keyed = |v: &serde_json::Value, call: &[&str]| {
        let intent = parse(v);
        let align = Align {
            hues: Some(call.iter().map(|n| (*n).to_string()).collect()),
            ..Align::default()
        };
        let s = e
            .scene_aligned(&intent, &Options::default(), align)
            .unwrap();
        bars(&e, &s, &intent)
    };
    // Five accounts, Hooli left out, so the call's order fits the slots
    // after the accent.
    let five = |named: Option<&str>, other: bool| {
        let mut v = accounts(named, other, false);
        let rows = v["data"]["rows"].as_array_mut().unwrap();
        rows.retain(|r| r["account"] != "Hooli");
        v
    };
    let call = ["Umbrella", "Acme", "Initech", "Northwind", "Globex"];
    // ADR-257: the call's first category takes the first slot after the
    // accent, the rest the slots after it; with nothing named no bar takes
    // the accent, and Other takes the one context grey.
    for (named, other) in [(None, false), (None, true), (Some("Acme"), false)] {
        for (name, emphasis, colour) in keyed(&five(named, other), &call) {
            let want = if Some(name.as_str()) == named {
                (Emphasis::Accent, p.accent)
            } else if name == "Other" {
                (Emphasis::ContextGrey, p.context_grey.unwrap())
            } else {
                let i = call.iter().position(|n| *n == name).unwrap();
                (Emphasis::Series(1 + i), p.categorical[1 + i])
            };
            assert_eq!(
                (emphasis, colour),
                want,
                "{name}, named {named:?}, Other {other}"
            );
        }
    }
    // Six accounts outnumber the five slots after the accent: the card keeps
    // its own ramp rather than wrapping two accounts onto one colour.
    let six = keyed(&accounts(None, false, false), &RANKED);
    assert!(
        six.iter().all(|(_, e, _)| matches!(e, Emphasis::Ramp(_))),
        "{six:?}"
    );
}

#[test]
fn adr257_columns_and_lollipops_keep_their_colours() {
    let e = engine();
    for form in ["column", "lollipop"] {
        let s = scene_in(&e, &fixture(form), Theme::default());
        assert!(
            !s.marks()
                .any(|m| matches!(m.emphasis, Emphasis::Ramp(_) | Emphasis::ContextGrey)),
            "{form}: no ramp"
        );
    }
}

#[test]
fn adr257_a_bad_findings_named_bar_stays_red() {
    let e = engine();
    let mut v = accounts(Some("Hooli"), false, false);
    v["claim"]["tone"] = "bad".into();
    v["title"] = "Hooli fell furthest behind".into();
    let intent = parse(&v);
    let s = scene_in(&e, &v, Theme::default());
    let hooli = bars(&e, &s, &intent)
        .into_iter()
        .find(|b| b.0 == "Hooli")
        .unwrap();
    assert_eq!(
        hooli.1,
        Emphasis::Bad,
        "K2: the named bar of a bad finding is red"
    );
}

// ------------------------------------------- a theme without the new keys

/// An engine on the plain tokens without ADR-257's keys, as a design pack
/// sealed before them.
fn engine_without_roles() -> Engine {
    // One folder per call: tests run side by side and each removes its own.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut none = plain_tokens();
    for t in none["themes"]["list"].as_array_mut().unwrap() {
        for k in ["siblings", "context_grey", "ramp"] {
            t.as_object_mut().unwrap().remove(k);
        }
    }
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tiles-roles-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tokens.json"), none.to_string()).unwrap();
    let e = Engine::with_assets(Some(&dir)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    e
}

#[test]
fn adr257_a_theme_without_the_keys_draws_as_before() {
    let e = engine_without_roles();
    for n in [3, 5] {
        let s = scene_in(&e, &lines_of(n, true), Theme::default());
        let roles: Vec<Emphasis> = lines(&s).iter().skip(1).map(|l| l.1).collect();
        let want: Vec<Emphasis> = (0..n - 1).map(Emphasis::Context).collect();
        assert_eq!(roles, want, "{n} lines: ADR-047's ordered greys");
    }
    let v = accounts(None, true, false);
    let intent = parse(&v);
    let s = scene_in(&e, &v, Theme::default());
    assert!(
        bars(&e, &s, &intent)
            .iter()
            .all(|b| matches!(b.1, Emphasis::Series(_))),
        "ADR-240's category colours, Other among them"
    );
}

/// ADR-257: in a theme that carries no tonal ramp (the house pack until it
/// takes the keys), a bar card whose categories recur across the call's bar
/// cards draws its bars, accent and Other exactly as a lone one does, in
/// ADR-240's category colours, not the call's slots after the accent.
#[test]
fn adr257_recurring_bars_in_a_theme_without_the_keys_draw_as_before() {
    let e = engine_without_roles();
    let call: Vec<String> = ["Umbrella", "Acme", "Initech", "Northwind", "Globex"]
        .iter()
        .map(|n| (*n).to_string())
        .collect();
    for (named, other) in [(None, false), (None, true), (Some("Acme"), false)] {
        let mut v = accounts(named, other, false);
        v["data"]["rows"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["account"] != "Hooli");
        let intent = parse(&v);
        let draw = |hues: Option<Vec<String>>| {
            let align = Align {
                hues,
                ..Align::default()
            };
            let s = e
                .scene_aligned(&intent, &Options::default(), align)
                .unwrap();
            bars(&e, &s, &intent)
        };
        let before = draw(None);
        assert_eq!(
            draw(Some(call.clone())),
            before,
            "named {named:?}, Other {other}: the bars draw as before"
        );
        if named.is_none() {
            assert!(
                before
                    .iter()
                    .any(|(n, e, _)| n == "Acme" && *e == Emphasis::Series(0)),
                "the card's first category keeps the accent: {before:?}"
            );
        }
    }
}

#[test]
fn adr257_every_role_is_drawn_in_its_own_colour_in_every_theme() {
    // The scene of each theme places the same items, each in its role's
    // colour from that theme's palette.
    let e = engine();
    let role = |p: &Palette, r: Emphasis| match r {
        Emphasis::Sibling(k) => Some(p.siblings[k]),
        Emphasis::ContextGrey => p.context_grey,
        Emphasis::Ramp(k) => Some(p.ramp[k.min(p.ramp.len() - 1)]),
        _ => None,
    };
    for v in [
        lines_of(3, true),
        lines_of(5, true),
        accounts(None, true, false),
    ] {
        for &theme in Theme::all() {
            let p = e.tokens().palette(theme);
            let s = scene_in(&e, &v, theme);
            for m in s.items.iter().filter(|i| i.part != Part::Hit) {
                if let Some(c) = role(p, m.emphasis) {
                    assert_eq!(Rgba { a: 255, ..m.color }, c, "{theme:?}: {m:?}");
                }
            }
        }
    }
}
