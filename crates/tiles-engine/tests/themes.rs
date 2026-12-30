//! The colour checks of the design Obsidian was ported from, applied to
//! every theme the build carries (ADR-021, ADR-036): every categorical
//! colour stands at least 3:1 on the card, so none needs a label to be seen
//! ("Needs labels: none" for Obsidian in that design), with no exemption
//! (ADR-042); text stands at least 4.5:1; and every two
//! categorical colours stay apart for readers with deuteranopia or
//! protanopia. That design simulates both with Machado, Oliveira and
//! Fernandes (2009) at severity 1 in linear sRGB, and the pairs it flags as
//! too close measure 8.0 to 9.5 in CIEDE2000, so a pair here must measure 10
//! or more. The context greys of the lines beside a named line stand 3:1 too,
//! stay 8 apart and carry no colour (ADR-047); no house or plain category
//! reads as the bad red: a warm one stands 15 apart from it with normal
//! vision and each colour blindness (ADR-241). Each replaced category stays
//! 10 apart from its neighbours with tritanopia too, no category sits near
//! a context grey, and no series takes a text or axis colour. A value
//! written in a series colour stands 4.5:1 as text does, and the house
//! series after the accent keep out of yellow, lime, green and mint, the
//! line of a two-series bar-line apart from both its columns by hue, and at
//! every column count the line stands 10 apart from each of its columns in
//! three visions and apart from the accent by 40 degrees of hue or 15 of
//! lightness (ADR-163, ADR-241).
// The formulas keep the published papers' one-letter names and averages.
#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::manual_midpoint
)]

use tiles_engine::color::Rgba;
use tiles_engine::tokens::Palette;
use tiles_engine::{Engine, Theme, Tokens};

mod cvd;
use cvd::{
    MACHADO_DEUTAN, MACHADO_PROTAN, MACHADO_TRITAN, MIN_SEPARATION, ciede2000, contrast, lab, lch,
    linear, simulate,
};

/// Least CIEDE2000 distance between two context greys, with normal vision
/// and with each colour blindness (ADR-047).
const CONTEXT_SEPARATION: f64 = 8.0;
/// Most CIELAB chroma a context grey carries, so the accent alone has
/// colour.
const CONTEXT_CHROMA: f64 = 10.0;

#[test]
fn the_colour_maths_matches_published_values() {
    let white = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    assert!((contrast(white, black) - 21.0).abs() < 1e-9);
    // Sharma, Wu and Dalal's test pair 1.
    let d = ciede2000([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485]);
    assert!((d - 2.0425).abs() < 1e-4, "{d}");
}

/// Every way `p` misses the contrast checks.
fn contrast_failures(p: &Palette) -> Vec<String> {
    let theme = &p.name;
    let mut failures = Vec::new();
    for (i, c) in p.categorical.iter().enumerate() {
        let r = contrast(*c, p.card);
        if r < 3.0 {
            failures.push(format!("{theme}: cat_{} is {r:.2}:1 on the card", i + 1));
        }
    }
    for (i, c) in p.context.iter().enumerate() {
        let r = contrast(*c, p.card);
        if r < 3.0 {
            failures.push(format!(
                "{theme}: context_{} is {r:.2}:1 on the card",
                i + 1
            ));
        }
    }
    for (name, c) in [("accent", p.accent), ("bad", p.bad)] {
        let r = contrast(c, p.card);
        if r < 3.0 {
            failures.push(format!("{theme}: {name} is {r:.2}:1 on the card"));
        }
    }
    for (name, c) in [("ink", p.ink), ("muted", p.muted)] {
        let r = contrast(c, p.card);
        if r < 4.5 {
            failures.push(format!("{theme}: {name} text is {r:.2}:1 on the card"));
        }
    }
    failures
}

#[test]
fn every_theme_passes_the_contrast_checks() {
    let e = Engine::new().unwrap();
    for p in e.tokens().themes.all() {
        let failures = contrast_failures(p);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

#[test]
fn a_light_with_a_grey_under_three_to_one_fails() {
    let e = Engine::new().unwrap();
    let mut light = e.tokens().themes.get("light").unwrap().clone();
    light.categorical[2] = Rgba::parse("#a0a8b2").unwrap();
    let r = contrast(light.categorical[2], light.card);
    assert!(r < 3.0);
    assert_eq!(
        contrast_failures(&light),
        [format!("light: cat_3 is {r:.2}:1 on the card")]
    );
}

#[test]
fn a_context_grey_under_three_to_one_fails() {
    let e = Engine::new().unwrap();
    let mut light = e.tokens().themes.get("light").unwrap().clone();
    let last = light.context.len() - 1;
    light.context[last] = Rgba::parse("#a0a8b2").unwrap();
    let r = contrast(light.context[last], light.card);
    assert!(r < 3.0);
    assert_eq!(
        contrast_failures(&light),
        [format!(
            "light: context_{} is {r:.2}:1 on the card",
            last + 1
        )]
    );
}

/// ADR-042: no theme lists colours the contrast check lets pass.
#[test]
fn tokens_refuse_a_list_of_colours_under_three_to_one() {
    let mut json: serde_json::Value =
        serde_json::from_str(&tiles_engine::embedded_tokens().unwrap()).unwrap();
    let first = json["themes"]["list"][0]["categorical"][0].clone();
    json["themes"]["list"][0]["under_three_to_one"] =
        serde_json::json!([{"slot": 1, "colour": first}]);
    let err = Tokens::from_json(&json.to_string()).unwrap_err();
    assert!(err.contains("under_three_to_one"), "{err}");
}

#[test]
fn a_theme_with_one_category_is_refused() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/plain/tokens.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let first = json["themes"]["list"][0].as_object_mut().unwrap();
    let name = first["name"].as_str().unwrap().to_string();
    first["categorical"].as_array_mut().unwrap().truncate(1);
    let err = Tokens::from_json(&json.to_string()).unwrap_err();
    assert_eq!(
        err,
        format!("tokens.json: theme {name} needs at least 2 categorical colours")
    );
}

#[test]
fn every_themes_categories_stay_apart_for_colour_blind_readers() {
    let e = Engine::new().unwrap();
    for p in e.tokens().themes.all() {
        let cat = &p.categorical;
        for (kind, m) in [
            ("deuteranopia", &MACHADO_DEUTAN),
            ("protanopia", &MACHADO_PROTAN),
        ] {
            for i in 0..cat.len() {
                for j in i + 1..cat.len() {
                    let d = ciede2000(lab(simulate(cat[i], m)), lab(simulate(cat[j], m)));
                    assert!(
                        d >= MIN_SEPARATION,
                        "{}: cat_{} and cat_{} are {d:.1} apart with {kind}",
                        p.name,
                        i + 1,
                        j + 1
                    );
                }
            }
        }
    }
}

/// The themes of a tokens file under `assets/`, or none when the tree lacks
/// it: the house file leaves the public tree at the split (ADR-037).
fn themes_in(file: &str) -> Vec<Palette> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(file);
    std::fs::read_to_string(path).map_or_else(
        |_| Vec::new(),
        |json| Tokens::from_json(&json).unwrap().themes.list,
    )
}

/// The house and the plain themes, both checked whichever one the build
/// seals. A build that took a design pack, in a tree without the house
/// file, checks the pack's own themes as the house ones.
fn house_and_plain_themes() -> Vec<(&'static str, Palette)> {
    let mut themes: Vec<(&'static str, Palette)> = ["tokens.json", "plain/tokens.json"]
        .into_iter()
        .flat_map(|file| themes_in(file).into_iter().map(move |p| (file, p)))
        .collect();
    if tiles_engine::SEAL_SOURCE != "assets" && themes_in("tokens.json").is_empty() {
        let e = Engine::new().unwrap();
        themes.extend(e.tokens().themes.all().map(|p| ("tokens.json", p.clone())));
    }
    themes
}

/// ADR-047, ADR-163, ADR-241: the categorical slots, counted from 1, that
/// took a new colour, by tokens file and theme. The house themes keep only
/// the accent in slot 1 from before ADR-163's palette.
const REPLACED_SLOTS: [(&str, &str, &[usize]); 5] = [
    ("tokens.json", "obsidian", &[2, 3, 4, 5, 6]),
    ("tokens.json", "light", &[2, 3, 4, 5, 6]),
    ("tokens.json", "dark", &[2, 3, 4, 5, 6]),
    ("plain/tokens.json", "dark", &[3, 4, 6]),
    ("plain/tokens.json", "light", &[3, 4, 6]),
];

/// ADR-047: a replaced slot stays apart from the two slots beside it for
/// readers with tritanopia too.
#[test]
fn each_replaced_category_stays_apart_from_its_neighbours_with_tritanopia() {
    for (file, p) in house_and_plain_themes() {
        let (_, _, slots) = REPLACED_SLOTS
            .iter()
            .find(|(f, name, _)| *f == file && *name == p.name)
            .unwrap_or_else(|| panic!("{file}: {} lists no replaced slots", p.name));
        let cat = &p.categorical;
        for &s in *slots {
            assert!(
                s <= cat.len(),
                "{file} {}: slot {s} was replaced but the theme has {} categories",
                p.name,
                cat.len()
            );
            for n in [s - 1, s + 1] {
                if n == 0 || n > cat.len() {
                    continue;
                }
                let d = ciede2000(
                    lab(simulate(cat[s - 1], &MACHADO_TRITAN)),
                    lab(simulate(cat[n - 1], &MACHADO_TRITAN)),
                );
                assert!(
                    d >= MIN_SEPARATION,
                    "{file} {}: cat_{s} and cat_{n} are {d:.1} apart with tritanopia",
                    p.name
                );
            }
        }
    }
}

/// ADR-241: least CIEDE2000 distance between a warm category and the
/// theme's bad red, with normal vision and with each colour blindness.
const BAD_SEPARATION: f64 = 15.0;

/// ADR-241: the hues, in degrees of `CIELCh`, outside which a category is
/// warm: red, orange, apricot, rose or magenta. ADR-047 kept every category
/// inside them.
const COOL_HUES: std::ops::RangeInclusive<f64> = 78.0..=312.0;

/// Every warm category of `p` that reads as its bad red (ADR-047, ADR-241):
/// one of hue outside `COOL_HUES` that carries colour and stands under
/// `BAD_SEPARATION` from `bad` with normal vision or a colour blindness.
fn bad_red_failures(p: &Palette) -> Vec<String> {
    let mut failures = Vec::new();
    for (i, c) in p.categorical.iter().enumerate() {
        let (_, chroma, hue) = lch(*c);
        if chroma < CONTEXT_CHROMA || COOL_HUES.contains(&hue) {
            continue;
        }
        for (kind, d) in [
            (
                "normal vision",
                ciede2000(lab(linear(*c)), lab(linear(p.bad))),
            ),
            (
                "deuteranopia",
                ciede2000(
                    lab(simulate(*c, &MACHADO_DEUTAN)),
                    lab(simulate(p.bad, &MACHADO_DEUTAN)),
                ),
            ),
            (
                "protanopia",
                ciede2000(
                    lab(simulate(*c, &MACHADO_PROTAN)),
                    lab(simulate(p.bad, &MACHADO_PROTAN)),
                ),
            ),
            (
                "tritanopia",
                ciede2000(
                    lab(simulate(*c, &MACHADO_TRITAN)),
                    lab(simulate(p.bad, &MACHADO_TRITAN)),
                ),
            ),
        ] {
            if d < BAD_SEPARATION {
                failures.push(format!(
                    "{}: cat_{} is {d:.1} from bad with {kind}",
                    p.name,
                    i + 1
                ));
            }
        }
    }
    failures
}

/// ADR-047, ADR-241: red means a bad finding (K2), so no house or plain
/// category reads as red: a category of hue under 78 degrees or over 312
/// (red, orange, apricot, rose, magenta) stands at least `BAD_SEPARATION`
/// from the theme's bad red with normal vision and each colour blindness.
#[test]
fn no_category_reads_as_the_bad_red() {
    for (file, p) in house_and_plain_themes() {
        let failures = bad_red_failures(&p);
        assert!(failures.is_empty(), "{file} {}", failures.join("\n"));
    }
}

#[test]
fn a_warm_category_near_the_bad_red_fails() {
    let mut p = themes_in("plain/tokens.json")
        .into_iter()
        .find(|p| p.name == "light")
        .unwrap();
    assert_eq!(bad_red_failures(&p), Vec::<String>::new());
    // A plum far from the red, then an orange-red beside it.
    p.categorical[4] = Rgba::parse("#6b2a5c").unwrap();
    assert_eq!(bad_red_failures(&p), Vec::<String>::new());
    p.categorical[4] = Rgba::parse("#b8321c").unwrap();
    let failures = bad_red_failures(&p);
    assert!(
        failures.iter().any(
            |f| f.starts_with("light: cat_5 is ") && f.ends_with("from bad with normal vision")
        ),
        "{failures:?}"
    );
}

/// ADR-047: why a theme's categories break the context-grey rule. A slot
/// the theme lists in `near_context` (ADR-042's greys) must sit within
/// `CONTEXT_SEPARATION` of a context grey; every other slot must stand at
/// least that far from all of them. The list is the design's own, so the
/// rule follows whichever tokens file is under test.
fn near_context_failures(file: &str, p: &Palette) -> Vec<String> {
    let mut failures: Vec<String> = p
        .near_context
        .iter()
        .filter(|s| !(1..=p.categorical.len()).contains(s))
        .map(|s| {
            format!(
                "{file} {}: near_context lists slot {s}, which has no category",
                p.name
            )
        })
        .collect();
    for (i, c) in p.categorical.iter().enumerate() {
        let d = p
            .context
            .iter()
            .map(|g| ciede2000(lab(linear(*c)), lab(linear(*g))))
            .fold(f64::INFINITY, f64::min);
        let listed = p.near_context.contains(&(i + 1));
        if listed && d >= CONTEXT_SEPARATION {
            failures.push(format!(
                "{file} {}: cat_{} stands {d:.1} from the context greys; drop it from near_context",
                p.name,
                i + 1
            ));
        } else if !listed && d < CONTEXT_SEPARATION {
            failures.push(format!(
                "{file} {}: cat_{} is {d:.1} from a context grey",
                p.name,
                i + 1
            ));
        }
    }
    failures
}

/// ADR-047: a category stands apart from every context grey of its theme,
/// so it never reads as a line beside a named one; only the slots the
/// theme's tokens list may not, and each of them still does not.
#[test]
fn no_category_reads_as_a_context_grey() {
    let failures: Vec<String> = house_and_plain_themes()
        .iter()
        .flat_map(|(file, p)| near_context_failures(file, p))
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The plain themes list no near slot, so each of their categories must
/// stand apart from the context greys.
#[test]
fn the_plain_themes_list_no_category_near_a_context_grey() {
    for p in themes_in("plain/tokens.json") {
        assert!(p.near_context.is_empty(), "plain {}", p.name);
    }
}

/// The check fails a category moved onto a context grey, and a listed slot
/// that stands apart from them.
#[test]
fn a_category_on_a_context_grey_or_a_listed_slot_apart_fails() {
    let plain = themes_in("plain/tokens.json");
    let mut p = plain.into_iter().find(|p| p.name == "light").unwrap();
    assert_eq!(near_context_failures("t", &p), Vec::<String>::new());
    p.categorical[2] = p.context[0];
    assert_eq!(
        near_context_failures("t", &p),
        ["t light: cat_3 is 0.0 from a context grey"]
    );
    p.near_context = vec![2, 3];
    let failures = near_context_failures("t", &p);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures[0].starts_with("t light: cat_2 stands "),
        "{failures:?}"
    );
}

/// The check fails a listed slot that names no category: slot 0, or one
/// past the theme's last category.
#[test]
fn a_near_context_slot_past_the_categories_fails() {
    let plain = themes_in("plain/tokens.json");
    let mut p = plain.into_iter().find(|p| p.name == "light").unwrap();
    let n = p.categorical.len();
    p.near_context = vec![0, n + 1];
    assert_eq!(
        near_context_failures("t", &p),
        [
            "t light: near_context lists slot 0, which has no category".to_string(),
            format!(
                "t light: near_context lists slot {}, which has no category",
                n + 1
            ),
        ]
    );
}

/// The theme's last category is a slot `near_context` may list: moved onto a
/// context grey and listed, it passes the check.
#[test]
fn the_last_category_may_be_listed_near_a_context_grey() {
    let plain = themes_in("plain/tokens.json");
    let mut p = plain.into_iter().find(|p| p.name == "light").unwrap();
    let n = p.categorical.len();
    p.categorical[n - 1] = p.context[0];
    p.near_context = vec![n];
    assert_eq!(near_context_failures("t", &p), Vec::<String>::new());
}

/// Least contrast of a value written in a series colour on its card: the
/// text floor `ink` and `muted` meet (ADR-163). A bar-line writes its line's
/// values and right-hand axis in the line's colour.
const LABEL_CONTRAST: f64 = 4.5;

/// ADR-163: the categories, counted from 1, that stand under
/// `LABEL_CONTRAST` on their card, by tokens file and theme. Obsidian's is
/// its accent (4.05:1, ADR-047), left to a call of its own; plain's are
/// colours ADR-037 and ADR-047 chose to meet 3:1 as marks.
const CATEGORIES_UNDER_LABEL_CONTRAST: [(&str, &str, &[usize]); 3] = [
    ("tokens.json", "obsidian", &[1]),
    ("plain/tokens.json", "dark", &[3]),
    ("plain/tokens.json", "light", &[3, 5]),
];

/// The slots `list` names for `theme` of `file`, or none.
fn listed(list: &[(&str, &str, &'static [usize])], file: &str, theme: &str) -> &'static [usize] {
    list.iter()
        .find(|(f, name, _)| *f == file && *name == theme)
        .map_or(&[], |(_, _, slots)| slots)
}

/// Every way the categories of `p` miss the label floor, where `under` lists
/// the slots that stand under it.
fn label_failures(p: &Palette, under: &[usize]) -> Vec<String> {
    let mut failures = Vec::new();
    for (i, c) in p.categorical.iter().enumerate() {
        let r = contrast(*c, p.card);
        match (under.contains(&(i + 1)), r >= LABEL_CONTRAST) {
            (true, true) => failures.push(format!(
                "{}: cat_{} stands {r:.2}:1 on the card; drop it from the list",
                p.name,
                i + 1
            )),
            (false, false) => failures.push(format!(
                "{}: a value in cat_{} is {r:.2}:1 on the card",
                p.name,
                i + 1
            )),
            _ => {}
        }
    }
    failures
}

/// ADR-163: a value written in a series colour reads as text does, at 4.5:1
/// on the card, but for the listed categories, each of which still does not.
#[test]
fn a_value_in_a_series_colour_stands_four_and_a_half_to_one() {
    for (file, p) in house_and_plain_themes() {
        let under = listed(&CATEGORIES_UNDER_LABEL_CONTRAST, file, &p.name);
        let failures = label_failures(&p, under);
        assert!(failures.is_empty(), "{file} {}", failures.join("\n"));
    }
}

#[test]
fn a_series_under_four_and_a_half_to_one_fails_unless_listed() {
    let mut light = themes_in("plain/tokens.json")
        .into_iter()
        .find(|p| p.name == "light")
        .unwrap();
    let under = listed(
        &CATEGORIES_UNDER_LABEL_CONTRAST,
        "plain/tokens.json",
        "light",
    );
    assert_eq!(label_failures(&light, under), Vec::<String>::new());
    light.categorical[1] = Rgba::parse("#3a7fb8").unwrap();
    light.categorical[2] = Rgba::parse("#2a5a73").unwrap();
    let (blue, slate) = (
        contrast(light.categorical[1], light.card),
        contrast(light.categorical[2], light.card),
    );
    assert!(blue < LABEL_CONTRAST && slate >= LABEL_CONTRAST);
    assert_eq!(
        label_failures(&light, under),
        [
            format!("light: a value in cat_2 is {blue:.2}:1 on the card"),
            format!("light: cat_3 stands {slate:.2}:1 on the card; drop it from the list"),
        ]
    );
}

/// ADR-163, ADR-241: the house themes, whose series after the accent keep
/// out of the owner's vetoed hues.
const BAND_THEMES: [(&str, &str); 3] = [
    ("tokens.json", "obsidian"),
    ("tokens.json", "light"),
    ("tokens.json", "dark"),
];
/// ADR-241: the `CIELCh` hues no house series after the accent takes when
/// it carries colour: yellow, lime, green and mint.
const VETOED_HUES: std::ops::RangeInclusive<f64> = 78.0..=212.0;
/// ADR-163: least hue angle between a two-series bar-line's line (`cat_3`,
/// ADR-240) and each of the columns it crosses (`cat_1`, `cat_2`).
const LINE_HUE_GAP: f64 = 60.0;
/// ADR-241: least `CIELCh` hue gap from the accent that keeps a bar-line's
/// line apart from it when the two stand under `LINE_ACCENT_LIGHTNESS_GAP`
/// in lightness.
const LINE_ACCENT_HUE_GAP: f64 = 40.0;
/// ADR-241: least `CIELCh` lightness gap from the accent that keeps a
/// bar-line's line apart from it when the two stand under
/// `LINE_ACCENT_HUE_GAP` in hue.
const LINE_ACCENT_LIGHTNESS_GAP: f64 = 15.0;

/// Every way the series of `p` after the accent leave ADR-241's limits.
fn band_failures(p: &Palette) -> Vec<String> {
    let mut failures = Vec::new();
    let cat = &p.categorical;
    for (i, c) in cat.iter().enumerate().skip(1) {
        let (_, chroma, hue) = lch(*c);
        if chroma >= CONTEXT_CHROMA && VETOED_HUES.contains(&hue) {
            failures.push(format!("{}: cat_{} has hue {hue:.0}", p.name, i + 1));
        }
    }
    for column in [0, 1] {
        let gap = (lch(cat[2]).2 - lch(cat[column]).2).abs();
        let gap = gap.min(360.0 - gap);
        if gap < LINE_HUE_GAP {
            failures.push(format!(
                "{}: cat_3 is {gap:.0} degrees from cat_{}",
                p.name,
                column + 1
            ));
        }
    }
    failures
}

/// Every way `p`'s bar-line line, at each column count `n`, misses
/// ADR-241's limits against its columns and the accent.
fn line_failures(p: &Palette) -> Vec<String> {
    let mut failures = Vec::new();
    let cat = &p.categorical;
    let (accent_lightness, _, accent_hue) = lch(cat[0]);
    for n in 1..cat.len() {
        let line = cat[n.max(2)];
        for (j, column) in cat[..n].iter().enumerate() {
            for (vision, d) in [
                (
                    "normal vision",
                    ciede2000(lab(linear(line)), lab(linear(*column))),
                ),
                (
                    "deuteranopia",
                    ciede2000(
                        lab(simulate(line, &MACHADO_DEUTAN)),
                        lab(simulate(*column, &MACHADO_DEUTAN)),
                    ),
                ),
                (
                    "protanopia",
                    ciede2000(
                        lab(simulate(line, &MACHADO_PROTAN)),
                        lab(simulate(*column, &MACHADO_PROTAN)),
                    ),
                ),
            ] {
                if d < MIN_SEPARATION {
                    failures.push(format!(
                        "{}: at {n} column series the line cat_{} is {d:.1} from cat_{} with {vision}",
                        p.name,
                        n.max(2) + 1,
                        j + 1
                    ));
                }
            }
        }
        let (line_lightness, _, line_hue) = lch(line);
        let hue_gap = (line_hue - accent_hue).abs();
        let hue_gap = hue_gap.min(360.0 - hue_gap);
        let lightness_gap = (line_lightness - accent_lightness).abs();
        if hue_gap < LINE_ACCENT_HUE_GAP && lightness_gap < LINE_ACCENT_LIGHTNESS_GAP {
            failures.push(format!(
                "{}: at {n} column series the line cat_{} is {hue_gap:.0} degrees of hue and {lightness_gap:.1} of lightness from the accent",
                p.name,
                n.max(2) + 1
            ));
        }
    }
    failures
}

#[test]
fn the_house_series_keep_out_of_yellow_to_mint_and_the_line_stands_apart() {
    for (file, p) in house_and_plain_themes() {
        if BAND_THEMES.contains(&(file, p.name.as_str())) {
            let failures = band_failures(&p);
            assert!(failures.is_empty(), "{file} {}", failures.join("\n"));
        }
    }
}

#[test]
fn a_mint_series_or_a_line_near_its_columns_leaves_the_band_limits() {
    let mut p = themes_in("plain/tokens.json")
        .into_iter()
        .find(|p| p.name == "light")
        .unwrap();
    for (i, hex) in ["#1d6f8f", "#6b2a5c", "#2a5a73", "#3d4f9a"]
        .into_iter()
        .enumerate()
    {
        p.categorical[i + 1] = Rgba::parse(hex).unwrap();
    }
    assert!(band_failures(&p).is_empty(), "{:?}", band_failures(&p));
    let mut mint = p.clone();
    mint.categorical[3] = Rgba::parse("#3f8f80").unwrap();
    assert_eq!(band_failures(&mint), ["light: cat_4 has hue 179"]);
    let mut blue_line = p;
    blue_line.categorical[2] = Rgba::parse("#2b6a9a").unwrap();
    let failures = band_failures(&blue_line);
    assert!(
        failures.iter().any(|f| f.contains("degrees from cat_2")),
        "{failures:?}"
    );
}

#[test]
fn the_bar_line_line_stands_apart_from_its_columns_at_every_count() {
    for (file, p) in house_and_plain_themes() {
        let failures = line_failures(&p);
        assert!(failures.is_empty(), "{file} {}", failures.join("\n"));
    }
}

#[test]
fn a_line_near_its_column_or_the_accent_fails() {
    let p = themes_in("plain/tokens.json")
        .into_iter()
        .find(|p| p.name == "light")
        .unwrap();
    assert_eq!(line_failures(&p), Vec::<String>::new());
    let mut near_column = p.clone();
    near_column.categorical[2] = Rgba::parse("#2d7b76").unwrap();
    let failures = line_failures(&near_column);
    assert!(
        failures.iter().any(|f| {
            f.starts_with("light: at 1 column series")
                && f.contains("with normal vision")
                && f.contains("from cat_1")
        }),
        "{failures:?}"
    );
    let mut near_accent = p;
    near_accent.categorical[2] = Rgba::parse("#5f7270").unwrap();
    let failures = line_failures(&near_accent);
    assert!(
        failures
            .iter()
            .any(|f| f.starts_with("light: at 1 column series") && f.contains("from the accent")),
        "{failures:?}"
    );
}

/// ADR-047: a series never draws in its theme's text or axis colour, so a
/// line is not read as a tick or a label.
#[test]
fn no_series_colour_is_a_text_or_axis_colour() {
    for (file, p) in house_and_plain_themes() {
        let text_and_axis = [
            ("ink", p.ink),
            ("muted", p.muted),
            ("grid", p.grid),
            ("line", p.line),
            ("track", p.track),
        ];
        let series = [p.accent, p.grey]
            .into_iter()
            .chain(p.categorical.iter().copied())
            .chain(p.neutrals.iter().copied())
            .chain(p.context.iter().copied());
        for c in series {
            for (name, t) in text_and_axis {
                assert_ne!(c, t, "{file} {}: a series draws in {name}", p.name);
            }
        }
    }
}

#[test]
fn every_themes_context_greys_stay_apart_and_carry_no_colour() {
    let e = Engine::new().unwrap();
    for p in e.tokens().themes.all() {
        let ctx = &p.context;
        assert!(
            ctx.len() >= 4,
            "{}: a five-line chart's four context lines",
            p.name
        );
        for (i, c) in ctx.iter().enumerate() {
            let (_, chroma, _) = lch(*c);
            assert!(
                chroma < CONTEXT_CHROMA,
                "{}: context_{} has chroma {chroma:.1}",
                p.name,
                i + 1
            );
        }
        assert!(
            lch(p.accent).1 >= 2.0 * CONTEXT_CHROMA,
            "{}: the accent has colour to lead the greys",
            p.name
        );
        for (kind, m) in [
            ("normal vision", None),
            ("deuteranopia", Some(&MACHADO_DEUTAN)),
            ("protanopia", Some(&MACHADO_PROTAN)),
            ("tritanopia", Some(&MACHADO_TRITAN)),
        ] {
            let seen = |c: Rgba| lab(m.map_or_else(|| linear(c), |m| simulate(c, m)));
            for i in 0..ctx.len() {
                for j in i + 1..ctx.len() {
                    let d = ciede2000(seen(ctx[i]), seen(ctx[j]));
                    assert!(
                        d >= CONTEXT_SEPARATION,
                        "{}: context_{} and context_{} are {d:.1} apart with {kind}",
                        p.name,
                        i + 1,
                        j + 1
                    );
                }
            }
        }
    }
}

#[test]
fn every_theme_is_listed_once_and_the_default_is_one_of_them() {
    let e = Engine::new().unwrap();
    let names: Vec<&str> = Theme::all().iter().map(|t| t.name()).collect();
    let listed: Vec<&str> = e.tokens().themes.all().map(|p| p.name.as_str()).collect();
    assert_eq!(names, listed);
    assert!(names.contains(&Theme::default().name()));
    assert_eq!(Theme::default().name(), e.tokens().themes.default);
}

/// ADR-037: the plain theme's colours were written fresh, so none of them is
/// a house colour. The house tokens leave the public tree at the split, and
/// the test with them.
#[test]
fn the_plain_theme_shares_no_colour_with_the_house_tokens() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let Ok(house) = std::fs::read_to_string(assets.join("tokens.json")) else {
        return;
    };
    let plain = std::fs::read_to_string(assets.join("plain/tokens.json")).unwrap();
    let colours = |json: &str| -> Vec<Rgba> {
        let tokens = Tokens::from_json(json).unwrap();
        tokens
            .themes
            .all()
            .flat_map(|p| {
                [
                    p.card, p.line, p.ink, p.muted, p.grey, p.accent, p.bad, p.bad_soft, p.grid,
                    p.track,
                ]
                .into_iter()
                .chain(p.categorical.iter().copied())
                .chain(p.neutrals.iter().copied())
                .chain(p.context.iter().copied())
                .collect::<Vec<_>>()
            })
            .collect()
    };
    let house = colours(&house);
    let shared: Vec<String> = colours(&plain)
        .into_iter()
        .filter(|c| house.contains(c))
        .map(Rgba::hex)
        .collect();
    assert!(
        shared.is_empty(),
        "plain colours from the house file: {shared:?}"
    );
}

/// ADR-037: a build from source carries the plain theme's dark and light,
/// and draws in dark unless the user picks light.
#[test]
fn a_build_from_source_carries_plain_dark_and_light_with_dark_the_default() {
    if tiles_engine::SEAL_SOURCE != "assets" {
        return; // Built from a design pack: its themes are the pack's.
    }
    let names: Vec<&str> = Theme::all().iter().map(|t| t.name()).collect();
    assert_eq!(names, ["dark", "light"]);
    assert_eq!(Theme::default().name(), "dark");
}
