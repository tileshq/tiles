//! ADR-256: columns, bars and areas drawn as a fill under a firm cap, the
//! fill set by the bar's role (Intensity = Role), a thin glow on the one line a card names, and a bar-line whose line the
//! call names writing no column values. Each scene check runs in every
//! theme the build carries (ADR-037), and the fill each mark takes is read
//! from the tokens, so a design pack and the plain theme meet the same
//! rules.

use std::path::{Path, PathBuf};

use skia_safe::Rect;
use tiles_engine::color::Rgba;
use tiles_engine::scene::{CAP_WIDTH, Corners, Emphasis, Finish, GLOW_REACH, Item, Part, Shape};
use tiles_engine::tokens::Tokens;
use tiles_engine::{Engine, Moment, Options, Scene, Theme};

fn engine() -> Engine {
    Engine::new().expect("the embedded assets should load")
}

fn fixture(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn scene_in(e: &Engine, v: &serde_json::Value, theme: Theme) -> Scene {
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let opts = Options {
        theme,
        ..Options::default()
    };
    e.scene(&intent, &opts).unwrap()
}

/// The fill a mark of `role` takes in `theme` (ADR-256): a categorical
/// slot's own fill where the theme gives one, the accent its first slot's,
/// and the tokens' fill opacity otherwise.
fn fill_of(t: &Tokens, theme: Theme, role: Emphasis) -> f32 {
    let pal = t.palette(theme);
    let default = t.marks.fill_opacity;
    match role {
        Emphasis::Series(i) => pal.fill_opacity(i, default),
        Emphasis::Accent => pal.fill_opacity(0, default),
        _ => default,
    }
}

/// Forms whose columns, bars or areas take a soft fill.
const SOFT_FORMS: [&str; 6] = [
    "column",
    "bar",
    "grouped-bar",
    "bar-line",
    "area",
    "area-labelled",
];

/// Fixtures of those forms, each drawn in every theme.
const SOFT_FIXTURES: [&str; 11] = [
    "column",
    "column-target",
    "gallery/column-highlight",
    "bar",
    "grouped-bar",
    "bar-line",
    "bar-line-combo",
    "area",
    "area-labelled",
    "worst-case/grouped-bar-worst",
    "worst-case/bar-line-worst",
];

#[test]
fn adr256_the_tokens_give_a_fill_opacity_the_plain_theme_sets_to_a_quarter() {
    let t = engine().tokens().clone();
    let f = t.marks.fill_opacity;
    assert!(
        f > 0.0 && f < 1.0,
        "ADR-256: a soft fill is translucent, {f}"
    );
    if tiles_engine::SEAL_SOURCE == "assets" {
        assert!(
            (f - 0.25).abs() < 1e-6,
            "ADR-256: the plain theme's fill is a quarter of the ink, {f}"
        );
    }
}

/// The embedded tokens as JSON, to change one value.
fn tokens_value() -> serde_json::Value {
    serde_json::from_str(&tiles_engine::embedded_tokens().unwrap()).unwrap()
}

/// The index of the theme named `dark` in the tokens' list.
fn dark_index(v: &serde_json::Value) -> usize {
    v["themes"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p["name"] == "dark")
        .expect("every build carries a dark theme")
}

#[test]
fn adr256_a_theme_may_give_each_categorical_slot_its_own_fill() {
    let mut v = tokens_value();
    let dark = dark_index(&v);
    v["marks"]
        .as_object_mut()
        .unwrap()
        .insert("fill_opacity".into(), 0.25.into());
    v["themes"]["list"][dark]["categorical_fill"] = serde_json::json!([0.38]);
    let t = Tokens::from_json(&v.to_string()).expect("a slot's own fill loads");
    let pal = t.palette(Theme::from_name("dark").unwrap());
    assert!((pal.fill_opacity(0, 0.25) - 0.38).abs() < 1e-6);
    assert!(
        (pal.fill_opacity(1, 0.25) - 0.25).abs() < 1e-6,
        "ADR-256: a slot the list does not reach takes the tokens' fill"
    );
}

#[test]
fn adr256_a_pack_written_before_fills_loads_with_a_quarter() {
    let mut v = tokens_value();
    v["marks"].as_object_mut().unwrap().remove("fill_opacity");
    for p in v["themes"]["list"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("categorical_fill");
    }
    let t = Tokens::from_json(&v.to_string()).expect("tokens without fills still load");
    assert!(
        (t.marks.fill_opacity - 0.25).abs() < 1e-6,
        "ADR-256: the fill opacity defaults to a quarter"
    );
    for p in t.themes.all() {
        assert!((p.fill_opacity(0, 0.25) - 0.25).abs() < 1e-6);
    }
}

#[test]
fn adr256_a_fill_outside_zero_to_one_is_refused() {
    for bad in [0.0, -0.2, 1.5] {
        let mut v = tokens_value();
        v["marks"]
            .as_object_mut()
            .unwrap()
            .insert("fill_opacity".into(), bad.into());
        let err = Tokens::from_json(&v.to_string()).expect_err("a fill outside 0 to 1 is refused");
        assert!(err.contains("fill_opacity"), "{bad}: {err}");

        let mut v = tokens_value();
        let dark = dark_index(&v);
        v["themes"]["list"][dark]["categorical_fill"] = serde_json::json!([bad]);
        let err =
            Tokens::from_json(&v.to_string()).expect_err("a slot fill outside 0 to 1 is refused");
        assert!(err.contains("categorical_fill"), "{bad}: {err}");
    }
    let mut v = tokens_value();
    let dark = dark_index(&v);
    let slots = v["themes"]["list"][dark]["categorical"]
        .as_array()
        .unwrap()
        .len();
    v["themes"]["list"][dark]["categorical_fill"] = serde_json::json!(vec![0.3; slots + 1]);
    let err = Tokens::from_json(&v.to_string()).expect_err("more fills than slots are refused");
    assert!(err.contains("categorical_fill"), "{err}");
}

#[test]
fn adr256_the_tokens_give_a_primary_fill_of_about_four_fifths() {
    let t = engine().tokens().clone();
    let p = t.marks.primary_fill_opacity;
    assert!(
        (0.75..=0.82).contains(&p),
        "ADR-256: a primary bar is a fuller fill, 75% to 82% of its ink, {p}"
    );
    assert!(p > t.marks.fill_opacity, "ADR-256: fuller than context");
    let mut v = tokens_value();
    v["marks"]
        .as_object_mut()
        .unwrap()
        .remove("primary_fill_opacity");
    let t = Tokens::from_json(&v.to_string()).expect("a pack without a primary fill loads");
    assert!(
        (t.marks.primary_fill_opacity - 0.78).abs() < 1e-6,
        "ADR-256: the primary fill defaults to 0.78"
    );
    for bad in [0.0, -0.2, 1.5] {
        let mut v = tokens_value();
        v["marks"]
            .as_object_mut()
            .unwrap()
            .insert("primary_fill_opacity".into(), bad.into());
        let err = Tokens::from_json(&v.to_string()).expect_err("a fill outside 0 to 1 is refused");
        assert!(err.contains("primary_fill_opacity"), "{bad}: {err}");
    }
    let mut v = tokens_value();
    v["marks"]
        .as_object_mut()
        .unwrap()
        .insert("primary_fill_opacity".into(), 0.8.into());
    let t = Tokens::from_json(&v.to_string()).expect("a pack's own primary fill loads");
    assert!((t.marks.primary_fill_opacity - 0.8).abs() < 1e-6);
}

/// The role a column or bar takes (ADR-256, Intensity = Role): bars are
/// context only beside a spotlight or hero bar in a ranked chart (the bar
/// form) and behind a hero line in a combo (a bar-line whose line the
/// highlight names); the hero bar itself, and every bar of a plain column,
/// bar or grouped-bar chart, is primary, a named grouped bar or column
/// included.
fn primary(s: &Scene, m: &Item) -> bool {
    let named_bar = s.form == "bar"
        && s.marks()
            .any(|b| b.highlighted && matches!(b.shape, Shape::Rect { .. }));
    let named_line = s.form == "bar-line"
        && s.marks()
            .any(|l| l.highlighted && matches!(l.shape, Shape::Line { .. }));
    m.highlighted || !(named_bar || named_line)
}

/// The finish a column, bar or area takes (ADR-256): an area its role's
/// fill; a column or bar red on a bad finding full, a primary one the
/// tokens' primary fill, and a context one its role's fill.
fn finish_of(t: &Tokens, theme: Theme, s: &Scene, m: &Item) -> Option<Finish> {
    match m.shape {
        Shape::Rect { .. } if m.emphasis == Emphasis::Bad => Some(Finish::Solid),
        Shape::Rect { .. } if primary(s, m) => Some(Finish::Soft(t.marks.primary_fill_opacity)),
        Shape::Area { .. } | Shape::Rect { .. } => {
            Some(Finish::Soft(fill_of(t, theme, m.emphasis)))
        }
        _ => None,
    }
}

/// M2 (ADR-256, Intensity = Role): every column, bar and area is drawn at a
/// fill under a firm cap: a primary column or bar at the tokens' primary
/// fill, a context one and every area at its role's fill, and one red on a
/// bad finding full, as before.
#[test]
fn m2_columns_bars_and_areas_take_the_fill_of_their_role() {
    let e = engine();
    let t = e.tokens();
    for name in SOFT_FIXTURES {
        let v = fixture(name);
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let mut soft = 0;
            for m in s.marks() {
                let Some(want) = finish_of(t, theme, &s, m) else {
                    continue;
                };
                assert_eq!(
                    m.finish, want,
                    "M2 {name} {theme:?}: {:?} mark {:?}",
                    m.emphasis, m.shape
                );
                if matches!(m.finish, Finish::Soft(_)) {
                    soft += 1;
                    assert_eq!(
                        m.color.a, 255,
                        "M2 {name} {theme:?}: a soft mark keeps its full ink for its cap"
                    );
                }
            }
            assert!(soft > 0, "M2 {name} {theme:?}: some mark is soft");
        }
    }
}

/// The columns or bars of a scene, with their finishes.
fn bar_finishes(s: &Scene) -> Vec<(bool, Emphasis, Finish)> {
    s.marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .map(|m| (m.highlighted, m.emphasis, m.finish))
        .collect()
}

/// `v` with nothing named: no highlight, and a title that names no mark.
fn naming_nothing(name: &str) -> serde_json::Value {
    let mut v = fixture(name);
    v.as_object_mut().unwrap().remove("highlight");
    v["title"] = "Totals by group".into();
    v
}

/// M2 (ADR-256, Intensity = Role): a column, bar, grouped-bar or bar-line
/// card whose call names nothing draws every bar as primary data, at the
/// tokens' primary fill.
#[test]
fn m2_bars_nothing_names_are_primary() {
    let e = engine();
    let p = e.tokens().marks.primary_fill_opacity;
    for name in ["column", "bar", "grouped-bar", "bar-line-combo"] {
        let v = naming_nothing(name);
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let bars = bar_finishes(&s);
            assert!(!bars.is_empty(), "{name}: some bar is drawn");
            for (_, role, f) in bars {
                assert_eq!(
                    f,
                    Finish::Soft(p),
                    "M2 {name} {theme:?}: a {role:?} bar nothing names is primary"
                );
            }
        }
    }
}

/// M2 (ADR-256, Intensity = Role): in a ranked chart, the bar the
/// highlight names is the hero, at the primary fill under its cap, and the
/// bars beside it are context, each at its role's fill.
#[test]
fn m2_a_ranked_charts_hero_bar_is_primary_and_the_bars_beside_it_are_context() {
    let e = engine();
    let t = e.tokens();
    for (name, v) in [("bar", fixture("bar"))] {
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let bars = bar_finishes(&s);
            assert!(
                bars.iter().any(|b| b.0) && bars.iter().any(|b| !b.0),
                "{name}: a named bar and bars beside it"
            );
            for (named, role, f) in bars {
                let want = if named {
                    Finish::Soft(t.marks.primary_fill_opacity)
                } else {
                    Finish::Soft(fill_of(t, theme, role))
                };
                assert_eq!(f, want, "M2 {name} {theme:?}: {role:?} named {named}");
            }
        }
    }
}

/// M2 (ADR-256, Intensity = Role): grouped bars and the columns of a
/// column chart are primary even when the highlight names one of them: the
/// named one keeps its emphasis as before, and every bar takes the primary
/// fill.
/// Neither is a ranked chart, so no bar there is context.
#[test]
fn m2_named_grouped_bars_and_columns_stay_primary() {
    let e = engine();
    let p = e.tokens().marks.primary_fill_opacity;
    let mut grouped = fixture("grouped-bar");
    grouped["highlight"] = serde_json::json!(["East"]);
    grouped["title"] = "East closed the most deals in both years".into();
    let mut column = fixture("column");
    column["highlight"] = serde_json::json!(["W6"]);
    column["title"] = "Weekly signups".into();
    column["claim"]["tone"] = "good".into();
    for (name, v) in [
        ("grouped-bar named East", grouped),
        ("column named W6", column),
        ("grouped-bar titled 2026", fixture("grouped-bar")),
    ] {
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let bars = bar_finishes(&s);
            assert!(
                bars.iter().any(|b| b.0) && bars.iter().any(|b| !b.0),
                "{name}: a named bar and bars beside it"
            );
            for (named, role, f) in bars {
                assert_eq!(
                    f,
                    Finish::Soft(p),
                    "M2 {name} {theme:?}: a {role:?} bar, named {named}, is primary"
                );
            }
        }
    }
}

/// M2 (ADR-256, Intensity = Role): beside a red column a bad finding
/// names, the other columns of a column chart are primary; the red one is
/// drawn full (K2).
#[test]
fn m2_columns_beside_a_bad_named_column_stay_primary() {
    let e = engine();
    let p = e.tokens().marks.primary_fill_opacity;
    for name in ["column", "gallery/column-highlight"] {
        let v = fixture(name);
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let bars = bar_finishes(&s);
            assert!(
                bars.iter().any(|b| b.1 != Emphasis::Bad),
                "{name}: other columns"
            );
            for (_, role, f) in bars {
                let want = if role == Emphasis::Bad {
                    Finish::Solid
                } else {
                    Finish::Soft(p)
                };
                assert_eq!(f, want, "M2 {name} {theme:?}: a {role:?} column");
            }
        }
    }
}

/// M2 (ADR-256, Intensity = Role): a bar-line whose highlight names a
/// column but not its line has no hero line, so its columns are primary.
#[test]
fn m2_a_bar_lines_columns_are_primary_when_no_line_is_named() {
    let e = engine();
    let p = e.tokens().marks.primary_fill_opacity;
    let mut v = combo_naming_nothing();
    v["highlight"] = serde_json::json!(["orders"]);
    for &theme in Theme::all() {
        let s = scene_in(&e, &v, theme);
        let bars = bar_finishes(&s);
        assert!(bars.iter().any(|b| b.0), "a named column series");
        assert!(
            !s.marks()
                .any(|l| l.highlighted && matches!(l.shape, Shape::Line { .. })),
            "the line is not named"
        );
        for (named, role, f) in bars {
            assert_eq!(
                f,
                Finish::Soft(p),
                "M2 {theme:?}: a {role:?} column, named {named}, with no hero line"
            );
        }
    }
}

/// M2 (ADR-256, Intensity = Role): behind a bar-line's line the call
/// names, every column is context, at its role's fill.
#[test]
fn m2_a_bar_lines_columns_are_context_behind_the_named_line() {
    let e = engine();
    let t = e.tokens();
    for v in [combo_naming_the_line(), fixture("bar-line")] {
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let bars = bar_finishes(&s);
            assert!(!bars.is_empty(), "{}: some column is drawn", v["title"]);
            for (_, role, f) in bars {
                assert_eq!(
                    f,
                    Finish::Soft(fill_of(t, theme, role)),
                    "M2 {} {theme:?}: a {role:?} column behind the named line",
                    v["title"]
                );
            }
        }
    }
}

#[test]
fn k2_a_bad_named_column_stays_full_red() {
    let e = engine();
    for name in ["column", "gallery/column-highlight"] {
        let v = fixture(name);
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            let pal = e.tokens().palette(theme);
            let bad: Vec<&Item> = s.marks().filter(|m| m.emphasis == Emphasis::Bad).collect();
            assert!(!bad.is_empty(), "K2 {name}: the named column is red");
            for m in bad {
                assert_eq!(m.finish, Finish::Solid, "K2 {name} {theme:?}: full red");
                assert_eq!(m.color, pal.bad, "K2 {name} {theme:?}: the theme's red");
            }
        }
    }
}

#[test]
fn adr256_a_themes_own_slot_fill_reaches_its_context_bars() {
    let fills = [0.38, 0.3, 0.33, 0.36, 0.31, 0.34];
    let mut v = tokens_value();
    let dark = dark_index(&v);
    v["themes"]["list"][dark]["categorical_fill"] = serde_json::json!(fills);
    // A lone ranked bar chart takes the theme's tonal ramp, not its slots
    // (ADR-257); without a ramp its bars keep their category slots.
    v["themes"]["list"][dark]["ramp"] = serde_json::json!([]);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("adr256-slot-fill");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tokens.json"), v.to_string()).unwrap();
    let e = Engine::with_assets(Some(&dir)).unwrap();
    let dark = Theme::from_name("dark").unwrap();
    // The bars beside a ranked chart's hero bar and the columns behind a
    // combo's hero line are context, and take their slot's fill
    // (Intensity = Role).
    for (name, intent) in [
        ("bar", fixture("bar")),
        ("bar-line", combo_naming_the_line()),
    ] {
        let s = scene_in(&e, &intent, dark);
        let mut slots = Vec::new();
        for m in s.marks() {
            let Emphasis::Series(i) = m.emphasis else {
                continue;
            };
            if m.highlighted || !matches!(m.shape, Shape::Rect { .. }) || i >= fills.len() {
                continue;
            }
            assert_eq!(m.finish, Finish::Soft(fills[i]), "{name}: slot {i}");
            slots.push(i);
        }
        slots.sort_unstable();
        slots.dedup();
        assert!(
            !slots.is_empty(),
            "{name}: some context bar takes a slot's fill"
        );
        if name == "bar" {
            assert!(slots.len() >= 2, "bar: two slots' fills, {slots:?}");
        }
    }
}

/// Every fixture's file, recursively.
fn every_fixture(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            every_fixture(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

/// ADR-256: a soft fill goes only on a column, bar or area of those forms,
/// and a glow only on a named line of a line, multi-line or bar-line card;
/// every other item, text and guides included, is drawn as before.
#[test]
fn adr256_no_other_form_or_part_changes_its_finish() {
    let e = engine();
    let mut paths = Vec::new();
    every_fixture(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents"),
        &mut paths,
    );
    let mut checked = 0;
    for p in paths {
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        let Ok(intent) = tiles_intent::parse(&text) else {
            continue;
        };
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let Ok(s) = e.scene(&intent, &opts) else {
                continue;
            };
            checked += 1;
            for i in &s.items {
                match i.finish {
                    Finish::Solid => {}
                    Finish::Soft(_) => assert!(
                        i.part == Part::Mark
                            && SOFT_FORMS.contains(&s.form.as_str())
                            && matches!(i.shape, Shape::Rect { .. } | Shape::Area { .. }),
                        "ADR-256 {}: only a column, bar or area is soft: {i:?}",
                        p.display()
                    ),
                    Finish::Glow => assert!(
                        i.part == Part::Mark
                            && i.highlighted
                            && ["line", "multi-line", "bar-line"].contains(&s.form.as_str())
                            && matches!(i.shape, Shape::Line { .. }),
                        "ADR-256 {}: only a named line glows: {i:?}",
                        p.display()
                    ),
                }
            }
        }
    }
    assert!(checked > 100, "{checked} cards drawn");
}

fn glowing(s: &Scene) -> Vec<&Item> {
    s.items
        .iter()
        .filter(|i| i.finish == Finish::Glow)
        .collect()
}

/// M4 (ADR-256): the line the title or highlight names carries a thin glow,
/// and no other line or mark does.
#[test]
fn m4_the_named_line_alone_glows() {
    let e = engine();
    for &theme in Theme::all() {
        let s = scene_in(&e, &fixture("multi-line"), theme);
        let glow = glowing(&s);
        assert_eq!(glow.len(), 1, "M4 multi-line {theme:?}: one line glows");
        let Shape::Line { width, .. } = glow[0].shape else {
            panic!("M4: the glow is on a line: {:?}", glow[0])
        };
        assert!(glow[0].highlighted, "M4 multi-line: the named line");
        assert!(
            (width - e.tokens().marks.line_width_named).abs() < 1e-6,
            "M4 multi-line: the glowing line is the firm one"
        );

        let s = scene_in(&e, &fixture("bar-line-combo"), theme);
        let glow = glowing(&s);
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("M22: a line");
        if line.emphasis == Emphasis::Bad {
            assert!(
                glow.is_empty(),
                "K2 combo {theme:?}: a red line keeps no glow"
            );
        } else {
            assert_eq!(glow.len(), 1, "M4 combo {theme:?}: the named line glows");
            assert!(
                std::ptr::eq(glow[0], line),
                "M4 combo: the line, not a mark"
            );
        }

        // Nothing named: no glow.
        assert!(
            glowing(&scene_in(&e, &fixture("line"), theme)).is_empty(),
            "M4 {theme:?}: a line nothing names keeps no glow"
        );
        let mut v = fixture("multi-line");
        v.as_object_mut().unwrap().remove("highlight");
        v["title"] = "Win rate by channel".into();
        assert!(
            glowing(&scene_in(&e, &v, theme)).is_empty(),
            "M4 {theme:?}: no line is named, none glows"
        );
    }
}

#[test]
fn k2_a_line_red_for_a_bad_finding_keeps_no_glow() {
    let e = engine();
    for name in ["multi-line", "bar-line-combo"] {
        let mut v = fixture(name);
        v["claim"]["tone"] = "bad".into();
        for &theme in Theme::all() {
            let s = scene_in(&e, &v, theme);
            for i in &s.items {
                if i.emphasis == Emphasis::Bad {
                    assert_eq!(i.finish, Finish::Solid, "K2 {name} {theme:?}: {i:?}");
                }
            }
        }
    }
}

/// The combo with the line named by the call itself, so a focus keeps it
/// as the call's lead (ADR-078).
fn combo_naming_the_line() -> serde_json::Value {
    let mut v = fixture("bar-line-combo");
    v["highlight"] = serde_json::json!(["contact rate"]);
    v
}

/// The combo whose title and highlight name nothing.
fn combo_naming_nothing() -> serde_json::Value {
    let mut v = fixture("bar-line-combo");
    v["title"] = "Monthly totals for 2026".into();
    v.as_object_mut().unwrap().remove("highlight");
    v
}

/// The values written on the card that stand on no knockout patch: the
/// column values, since every line value sits on a patch (M22).
fn column_values(e: &Engine, s: &Scene) -> Vec<String> {
    let patches: Vec<Rect> = s
        .part(Part::Knockout)
        .map(|k| match k.shape {
            Shape::Rect { rect, .. } => rect,
            _ => k.bounds(),
        })
        .collect();
    s.part(Part::Value)
        .filter(|v| {
            let Shape::Text {
                text,
                x,
                y,
                style,
                anchor,
            } = &v.shape
            else {
                return false;
            };
            let w = e.text_width(text, *style);
            let left = match anchor {
                tiles_engine::scene::Anchor::Start => *x,
                tiles_engine::scene::Anchor::Middle => x - w / 2.0,
                tiles_engine::scene::Anchor::End => x - w,
            };
            let mid = (left + w / 2.0, y - style.size * 0.35);
            !patches
                .iter()
                .any(|p| p.left <= mid.0 && mid.0 <= p.right && p.top <= mid.1 && mid.1 <= p.bottom)
        })
        .filter_map(|v| v.text().map(str::to_string))
        .collect()
}

fn with_lead(v: &serde_json::Value, value: &str) -> tiles_intent::Intent {
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    intent.lead = Some(tiles_intent::Lead {
        highlight: std::mem::replace(&mut intent.highlight, vec![value.to_string()]),
        tone: intent.claim.tone,
    });
    intent.claim.tone = tiles_intent::Tone::Good;
    intent
}

fn rects(s: &Scene) -> Vec<Rect> {
    s.marks()
        .filter_map(|m| match m.shape {
            Shape::Rect { rect, .. } => Some(rect),
            _ => None,
        })
        .collect()
}

/// M22 (ADR-256): where the call names a bar-line's line, the line carries
/// the claim and the columns carry no values: a left axis reads them, and
/// the line's key values are still written (ADR-257). A focus on the pane moves none of it
/// (ADR-078).
#[test]
fn m22_a_bar_line_whose_line_the_call_names_writes_no_column_value() {
    let e = engine();
    for &theme in Theme::all() {
        for v in [
            fixture("bar-line-combo"),
            combo_naming_the_line(),
            fixture("bar-line"),
        ] {
            let s = scene_in(&e, &v, theme);
            assert_eq!(
                column_values(&e, &s),
                Vec::<String>::new(),
                "M22 {theme:?} {}: no column value",
                v["title"]
            );
            assert!(s.y_axis, "M22 {theme:?}: a left axis reads the columns");
            assert!(
                s.part(Part::Value).count() >= 2,
                "M22 {theme:?}: the line's key values are still written"
            );
        }
        // Nothing named: every column keeps its value.
        let s = scene_in(&e, &combo_naming_nothing(), theme);
        assert!(
            !column_values(&e, &s).is_empty(),
            "M22 {theme:?}: a line nothing names leaves the columns their values"
        );
    }
    // A focus on a month keeps the call's line named: still no column value,
    // and no column moves.
    let opts = Options::default();
    let call = e
        .scene(
            &tiles_intent::parse(&combo_naming_the_line().to_string()).unwrap(),
            &opts,
        )
        .unwrap();
    let focused = e
        .scene(&with_lead(&combo_naming_the_line(), "2026-03"), &opts)
        .unwrap();
    assert!(
        column_values(&e, &focused).is_empty(),
        "ADR-078: still none"
    );
    assert_eq!(rects(&focused), rects(&call), "ADR-078: no column moves");
    // A focus on the line the call does not name writes every value still.
    let call = e
        .scene(
            &tiles_intent::parse(&combo_naming_nothing().to_string()).unwrap(),
            &opts,
        )
        .unwrap();
    let focused = e
        .scene(&with_lead(&combo_naming_nothing(), "contact rate"), &opts)
        .unwrap();
    assert_eq!(
        column_values(&e, &focused),
        column_values(&e, &call),
        "ADR-078: a focus on the line moves no column value"
    );
}

const INK: Rgba = Rgba {
    r: 40,
    g: 90,
    b: 200,
    a: 255,
};

/// A bare 200 by 100 px scene with no card drawn, holding `items`.
fn bare(items: Vec<Item>) -> Scene {
    Scene {
        form: "fills".into(),
        theme: Theme::default(),
        width: 200.0,
        height: 100.0,
        card: Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
        boxed: false,
        plot: Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
        y_axis: false,
        fit: None,
        items,
    }
}

/// The alpha of each device pixel, row by row, at `scale`.
struct Alpha {
    width: usize,
    a: Vec<u8>,
}

impl Alpha {
    fn of(s: &Scene, scale: f32) -> Self {
        let f = engine().frame_at(s, scale, Moment::FINAL).unwrap();
        Self {
            width: usize::try_from(f.width).unwrap(),
            a: f.rgba.chunks(4).map(|p| p[3]).collect(),
        }
    }

    fn at(&self, x: usize, y: usize) -> u8 {
        self.a[y * self.width + x]
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Device pixels on a 200 by 100 px picture.
fn device(v: f32, scale: f32) -> usize {
    (v * scale).round() as usize
}

/// M2, M6 (ADR-256): a soft column's body is its ink at the fill, and its
/// cap is a firm band of the full ink `CAP_WIDTH` deep at its value end,
/// whole device rows at every scale, on every side a mark can end.
#[test]
fn m2_a_soft_mark_draws_a_firm_cap_at_its_value_end() {
    let body = Rect::from_ltrb(40.0, 20.0, 160.0, 80.0);
    let fill = 0.25_f32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let want = (fill * 255.0).round() as i32;
    for corners in [Corners::Top, Corners::Bottom, Corners::Right, Corners::Left] {
        let item = Item::new(
            Part::Mark,
            Shape::Rect {
                rect: body,
                radius: 1.0,
                corners,
            },
            Emphasis::Series(0),
            INK,
        )
        .finish(Finish::Soft(fill));
        let s = bare(vec![item]);
        for scale in [1.0_f32, 1.5, 2.0, 3.0] {
            let px = Alpha::of(&s, scale);
            let depth = device(CAP_WIDTH, scale);
            // Walk inward from the value end, across the middle of the mark.
            let (cx, cy) = (device(100.0, scale), device(50.0, scale));
            let walk: Vec<u8> = match corners {
                Corners::Top => (device(20.0, scale)..device(80.0, scale))
                    .map(|y| px.at(cx, y))
                    .collect(),
                Corners::Bottom => (device(20.0, scale)..device(80.0, scale))
                    .rev()
                    .map(|y| px.at(cx, y))
                    .collect(),
                Corners::Right => (device(40.0, scale)..device(160.0, scale))
                    .rev()
                    .map(|x| px.at(x, cy))
                    .collect(),
                _ => (device(40.0, scale)..device(160.0, scale))
                    .map(|x| px.at(x, cy))
                    .collect(),
            };
            assert!(
                walk[..depth].iter().all(|a| *a == 255),
                "M2 {corners:?} at {scale}: the cap is {depth} firm device rows: {:?}",
                &walk[..depth + 2]
            );
            assert!(
                walk[depth..]
                    .iter()
                    .all(|a| (i32::from(*a) - want).abs() <= 2),
                "M6 {corners:?} at {scale}: past the cap the body is the fill, no soft row: {:?}",
                &walk[depth..(depth + 4)]
            );
        }
    }
}

/// M2 (ADR-256): an area's body is its ink at the fill, under a firm edge
/// along its top.
#[test]
fn m2_a_soft_area_draws_a_firm_edge_along_its_top() {
    let item = Item::new(
        Part::Mark,
        Shape::Area {
            points: vec![(20.0, 30.0), (180.0, 30.0)],
            base: 90.0,
        },
        Emphasis::Accent,
        INK,
    )
    .finish(Finish::Soft(0.25));
    let s = bare(vec![item]);
    for scale in [1.0_f32, 2.0] {
        let px = Alpha::of(&s, scale);
        let x = device(100.0, scale);
        assert_eq!(
            px.at(x, device(30.5, scale)),
            255,
            "M2 at {scale}: the edge is firm"
        );
        let mid = i32::from(px.at(x, device(60.0, scale)));
        assert!(
            (mid - 64).abs() <= 2,
            "M2 at {scale}: the body is the fill, {mid}"
        );
    }
}

/// M4 (ADR-256): a glowing line spills a faint light of its ink just past
/// its stroke, gone within `GLOW_REACH`; a solid line spills nothing.
#[test]
fn m4_a_glow_is_thin_and_only_on_the_glowing_line() {
    let line = |finish: Finish| {
        Item::new(
            Part::Mark,
            Shape::Line {
                points: vec![(20.0, 50.0), (180.0, 50.0)],
                width: 2.5,
            },
            Emphasis::Series(2),
            INK,
        )
        .finish(finish)
    };
    for scale in [1.0_f32, 2.0] {
        let glow = Alpha::of(&bare(vec![line(Finish::Glow)]), scale);
        let plain = Alpha::of(&bare(vec![line(Finish::Solid)]), scale);
        let x = device(100.0, scale);
        let near = device(50.0 + 1.25 + 1.0, scale);
        let far = device(50.0 + 1.25 + GLOW_REACH + 1.5, scale);
        assert!(
            glow.at(x, near) >= 20,
            "M4 at {scale}: the glow shows just past the stroke, {}",
            glow.at(x, near)
        );
        assert!(
            glow.at(x, near) < 200,
            "M4 at {scale}: the glow is faint, {}",
            glow.at(x, near)
        );
        assert_eq!(
            plain.at(x, near),
            0,
            "M4 at {scale}: a solid line spills nothing"
        );
        assert_eq!(glow.at(x, far), 0, "M4 at {scale}: the glow is thin");
        assert_eq!(
            glow.at(x, device(50.0, scale)),
            255,
            "M4 at {scale}: the line itself is drawn over its glow"
        );
    }
}

/// The pane's hover wash (ADR-070) over a context bar, drawn at its
/// translucent fill under a cap: a wash of white at 0.12 in the bar's
/// shape, as even over the bar's body as over its cap, not the bar's own
/// soft fill under a cap of white.
#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Device pixels in the ring's picture.
fn a_hover_wash_over_a_soft_bar_is_drawn_solid() {
    let e = engine();
    let scale = 2.0_f32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let want = (0.12_f32 * 255.0).round() as i32;
    for &theme in Theme::all() {
        let s = scene_in(&e, &fixture("bar"), theme);
        let bar = s
            .marks()
            .find(|m| {
                !m.highlighted
                    && matches!(m.shape, Shape::Rect { .. })
                    && matches!(m.finish, Finish::Soft(f) if f < 0.5)
            })
            .expect("a context bar beside the named one");
        let Shape::Rect { rect, .. } = bar.shape else {
            unreachable!()
        };
        let hit = tiles_engine::hit::hit_map(&s, scale)
            .into_iter()
            .find(|h| h.row == bar.datum)
            .expect("the context bar's hit");
        let ring = e
            .hover(&s, &hit, scale, tiles_engine::pane::Cue::default())
            .ring;
        let f = e.frame_at(&ring.scene, scale, Moment::FINAL).unwrap();
        let alpha = |x: f32, y: f32| {
            let px = (x * scale).floor() as i32 - ring.left;
            let py = (y * scale).floor() as i32 - ring.top;
            assert!(px >= 0 && py >= 0 && px < f.width && py < f.height);
            i32::from(f.rgba[((py * f.width + px) * 4 + 3) as usize])
        };
        let cy = rect.center_y();
        let body = alpha(rect.left + rect.width() / 3.0, cy);
        let cap = alpha(rect.right - CAP_WIDTH / 2.0, cy);
        assert!(
            (body - want).abs() <= 2,
            "{theme:?}: the wash over the bar's body is white at 0.12, alpha {body}"
        );
        assert!(
            (cap - want).abs() <= 2,
            "{theme:?}: the wash over the bar's cap is the same, alpha {cap}"
        );
    }
}
