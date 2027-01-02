//! Design tokens: the card's numbers and colours (ADR-002), sealed into the
//! build from a design pack or, without one, from the plain theme in
//! `assets/plain/tokens.json` (ADR-036, ADR-037). Sizes are CSS pixels at
//! scale 1.

use serde::Deserialize;

use crate::color::Rgba;

/// Every number and colour the card and marks use.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    /// Card chrome.
    pub card: CardTokens,
    /// Type sizes and weights.
    #[serde(rename = "type")]
    pub text: TypeTokens,
    /// Mark sizes.
    pub marks: MarkTokens,
    /// Colours per theme.
    pub themes: Themes,
    /// The entrance.
    pub motion: MotionTokens,
}

/// Card chrome (playbook C1 to C5).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)] // Each field is the playbook value of the same name.
pub struct CardTokens {
    pub radius: f32,
    pub padding: f32,
    pub border: f32,
    pub margin_x: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
}

/// Type (playbook T1 to T6).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)] // Each field is the playbook value of the same name.
pub struct TypeTokens {
    pub title_size: f32,
    pub title_line: f32,
    pub title_weight: u16,
    pub title_tracking_em: f32,
    pub subtitle_size: f32,
    pub subtitle_line: f32,
    pub subtitle_gap: f32,
    pub chart_gap: f32,
    pub label_size: f32,
    pub label_weight: u16,
    pub value_size: f32,
    pub value_weight: u16,
    pub row_value_weight: u16,
    pub legend_size: f32,
    pub big_size: f32,
    pub big_weight: u16,
    pub delta_size: f32,
    pub delta_weight: u16,
}

/// The default soft fill of a mark, when a pack gives none (ADR-256).
pub const FILL_OPACITY: f32 = 0.25;

fn default_fill_opacity() -> f32 {
    FILL_OPACITY
}

/// The default fill of a primary column or bar (ADR-256, Intensity = Role).
pub const PRIMARY_FILL_OPACITY: f32 = 0.78;

fn default_primary_fill_opacity() -> f32 {
    PRIMARY_FILL_OPACITY
}

/// Marks (playbook M1 to M5).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)] // Each field is the playbook value of the same name.
pub struct MarkTokens {
    pub plot_height: f32,
    pub band_padding_inner: f32,
    pub band_padding_outer: f32,
    pub row_step: f32,
    pub bar_band: f32,
    pub bar_radius: f32,
    pub value_offset: f32,
    pub row_value_offset: f32,
    pub label_padding: f32,
    pub line_width: f32,
    pub line_opacity: f32,
    pub line_width_named: f32,
    pub line_width_rest: f32,
    pub point_radius: f32,
    pub point_radius_highlight: f32,
    pub point_opacity: f32,
    /// No longer read (ADR-256): areas take `fill_opacity`; kept so packs
    /// that carry it still load.
    #[serde(default)]
    pub area_opacity: f32,
    /// The soft fill of a mark's body (ADR-256).
    #[serde(default = "default_fill_opacity")]
    pub fill_opacity: f32,
    /// The fuller fill of a primary column or bar (ADR-256, Intensity = Role).
    #[serde(default = "default_primary_fill_opacity")]
    pub primary_fill_opacity: f32,
    pub stem_width: f32,
    pub dot_radius: f32,
    pub head_radius: f32,
    pub grid_width: f32,
    pub legend_swatch: f32,
    pub legend_gap: f32,
    pub legend_height: f32,
    pub spark_height: f32,
    pub tick_spacing: f32,
}

/// Most themes one tokens file carries.
pub const MAX_THEMES: usize = 16;

/// Every theme the tokens carry (ADR-036): a design pack's, or the source
/// tree's.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Themes {
    /// The name of the theme a card is drawn in when the user picks none.
    pub default: String,
    /// The themes, in the order `tiles theme` lists them.
    pub list: Vec<Palette>,
}

impl Themes {
    /// Every theme's palette.
    pub fn all(&self) -> impl Iterator<Item = &Palette> {
        self.list.iter()
    }

    /// The theme of this name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Palette> {
        self.list.iter().find(|p| p.name == name)
    }

    /// The default theme's palette, which [`Tokens::from_json`] checks is
    /// in the list.
    #[must_use]
    pub fn default_palette(&self) -> &Palette {
        self.get(&self.default).unwrap_or(&self.list[0])
    }
}

/// One theme: its name, a few words on its look, and its colours (playbook
/// K1 to K6, C3, C4, C6).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)] // Each colour is the playbook colour of the same name.
pub struct Palette {
    /// The name `tiles theme` and `--theme` take: lowercase letters,
    /// digits and dashes.
    pub name: String,
    /// What the theme looks like, for the theme list.
    pub about: String,
    pub card: Rgba,
    /// The page behind the cards on a surface that fills a window, the
    /// interactive pane (ADR-070); a theme without one takes
    /// [`Palette::page`]'s fallback, so a design pack written before it
    /// still loads.
    #[serde(default)]
    pub page: Option<Rgba>,
    pub line: Rgba,
    pub ink: Rgba,
    pub muted: Rgba,
    pub grey: Rgba,
    pub accent: Rgba,
    pub bad: Rgba,
    pub bad_soft: Rgba,
    pub grid: Rgba,
    pub track: Rgba,
    pub categorical: Vec<Rgba>,
    /// The body opacity of each categorical slot's soft marks, in slot
    /// order; a slot the list does not reach takes `marks.fill_opacity`
    /// (ADR-256).
    #[serde(default)]
    pub categorical_fill: Vec<f32>,
    pub neutrals: Vec<Rgba>,
    /// The ordered greys of the lines beside a named line (K1, ADR-047):
    /// the first unnamed line takes the first, and every line past the
    /// list takes the last.
    pub context: Vec<Rgba>,
    /// The categorical slots, counted from 1, that the design means to sit
    /// within 8 in CIEDE2000 of a context grey, such as ADR-042's greys;
    /// every other slot stands at least 8 from all of them (ADR-047). A
    /// design that colours every slot lists none.
    #[serde(default)]
    pub near_context: Vec<usize>,
    /// One sibling line colour per categorical slot, in the same order, for
    /// a line beside a named line (ADR-257).
    #[serde(default)]
    pub siblings: Vec<Rgba>,
    /// The one context grey every line beside a named line takes from five
    /// lines, and a ranked bar chart's Other (ADR-257).
    #[serde(default)]
    pub context_grey: Option<Rgba>,
    /// The tonal ramp of a ranked bar chart, accent first (ADR-257).
    #[serde(default)]
    pub ramp: Vec<Rgba>,
    pub shadows: Vec<Shadow>,
    /// Most series told apart by colour: the shortest categorical list of
    /// any theme, so a chart one theme draws every theme draws (ADR-021).
    /// Set by [`Tokens::from_json`]; colours past it in a longer list stay
    /// unused.
    #[serde(skip)]
    pub series: usize,
}

impl Palette {
    /// The page behind the cards: the theme's own, or the card colour
    /// moved a third of the way to black on a dark theme and a twentieth
    /// on a light one.
    #[must_use]
    pub fn page(&self) -> Rgba {
        self.page.unwrap_or_else(|| {
            let t = if self.card.is_light() {
                0.05
            } else {
                1.0 / 3.0
            };
            self.card.mix(Rgba::black(1.0), t)
        })
    }

    /// A surface raised over the card, such as a tooltip: the card a
    /// little towards the ink.
    #[must_use]
    pub fn raised(&self) -> Rgba {
        self.card.mix(self.ink, 0.04)
    }

    /// The hairline round a raised surface.
    #[must_use]
    pub fn raised_line(&self) -> Rgba {
        self.card.mix(self.ink, 0.13)
    }

    /// The soft fill of categorical slot `slot`: its own where
    /// `categorical_fill` reaches it, else `default` (ADR-256).
    #[must_use]
    pub fn fill_opacity(&self, slot: usize, default: f32) -> f32 {
        self.categorical_fill.get(slot).copied().unwrap_or(default)
    }

    /// A lighter tint of the accent: the accent moved part of the way to
    /// the card, as `bad_soft` is red's, for a waterfall's falls beside its
    /// rises in the accent (ADR-175). It moves [`ACCENT_TINT`] of the way,
    /// or less where that would leave it under [`TINT_CONTRAST`] against the
    /// card, so a fall stays a mark that can be seen.
    #[must_use]
    pub fn accent_tint(&self) -> Rgba {
        let at = |t: f32| self.accent.mix(self.card, t);
        if at(ACCENT_TINT).contrast(self.card) >= TINT_CONTRAST {
            return at(ACCENT_TINT);
        }
        // Contrast falls as the tint nears the card: find the furthest move
        // that keeps the floor.
        let (mut lo, mut hi) = (0.0_f32, ACCENT_TINT);
        for _ in 0..24 {
            let mid = f32::midpoint(lo, hi);
            if at(mid).contrast(self.card) >= TINT_CONTRAST {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        at(lo)
    }
}

/// How far [`Palette::accent_tint`] moves the accent to the card.
pub const ACCENT_TINT: f32 = 0.45;

/// The least contrast [`Palette::accent_tint`] keeps against the card, the
/// floor for a mark that must be seen (WCAG 1.4.11).
pub const TINT_CONTRAST: f32 = 3.0;

/// One shadow layer under the card.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    /// Vertical offset.
    pub dy: f32,
    /// CSS blur radius.
    pub blur: f32,
    /// Opacity of black.
    pub alpha: f32,
}

/// The entrance (playbook N1) and its reduced form (N2).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)] // Each field is the playbook value of the same name.
pub struct MotionTokens {
    /// Milliseconds from one entrance frame to the next.
    pub frame_ms: f32,
    pub duration_ms: f32,
    pub fade_ms: f32,
    /// The fade's `cubic-bezier`, which the float and the scale settle on
    /// too (ADR-251).
    pub fade_ease: [f32; 4],
    pub float_ms: f32,
    pub float_px: f32,
    pub start_scale: f32,
    pub marks_start_ms: f32,
    pub marks_end_ms: f32,
    pub labels_start_ms: f32,
    pub labels_end_ms: f32,
    /// The value labels' `cubic-bezier`.
    pub labels_ease: [f32; 4],
    /// How long the reduced entrance's fade takes.
    pub reduce_ms: f32,
    /// The reduced fade's `cubic-bezier`: gentler than the full
    /// entrance's, so its few frames show a fade rather than a pop.
    pub reduce_ease: [f32; 4],
}

impl MotionTokens {
    /// A one-line reason when a value is out of range.
    fn check(&self) -> Result<(), String> {
        let positive = [
            self.duration_ms,
            self.fade_ms,
            self.float_ms,
            self.reduce_ms,
            self.marks_end_ms - self.marks_start_ms,
            self.labels_end_ms - self.labels_start_ms,
        ];
        let curves = [self.fade_ease, self.labels_ease, self.reduce_ease];
        if !(10.0..=1000.0).contains(&self.frame_ms) {
            return Err("tokens.json: motion.frame_ms must be 10 to 1000".into());
        }
        if positive.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err("tokens.json: motion times and spans must be positive".into());
        }
        if curves.iter().flatten().any(|v| !v.is_finite())
            || curves
                .iter()
                .any(|c| !(0.0..=1.0).contains(&c[0]) || !(0.0..=1.0).contains(&c[2]))
        {
            return Err("tokens.json: a motion curve's x values must be 0 to 1".into());
        }
        Ok(())
    }
}

impl Themes {
    /// A one-line reason when the list is empty or too long, a name is not a theme name
    /// or comes twice, the default is not in the list, a theme has fewer
    /// than two categorical colours or no neutral or context colours, its
    /// siblings are not one per categorical colour, or its ramp has fewer
    /// than two steps.
    fn check(&self) -> Result<(), String> {
        if !(1..=MAX_THEMES).contains(&self.list.len()) {
            return Err(format!(
                "tokens.json: themes.list needs 1 to {MAX_THEMES} themes"
            ));
        }
        for (i, p) in self.list.iter().enumerate() {
            let name = &p.name;
            if !valid_name(name) {
                return Err(format!(
                    "tokens.json: theme name \"{name}\" must be 1 to 24 lowercase letters, digits and dashes"
                ));
            }
            if self.list[..i].iter().any(|q| q.name == *name) {
                return Err(format!("tokens.json: theme \"{name}\" is listed twice"));
            }
            if p.categorical.len() < 2 {
                return Err(format!(
                    "tokens.json: theme {name} needs at least 2 categorical colours"
                ));
            }
            if p.neutrals.is_empty() || p.context.is_empty() {
                return Err(format!(
                    "tokens.json: theme {name} needs neutrals and context colours"
                ));
            }
            if p.categorical_fill.len() > p.categorical.len() {
                return Err(format!(
                    "tokens.json: theme {name} categorical_fill is longer than its categorical colours"
                ));
            }
            if p.categorical_fill
                .iter()
                .any(|v| !v.is_finite() || *v <= 0.0 || *v > 1.0)
            {
                return Err(format!(
                    "tokens.json: theme {name} categorical_fill entries must be over 0 and at most 1"
                ));
            }
            if !p.siblings.is_empty() && p.siblings.len() != p.categorical.len() {
                return Err(format!(
                    "tokens.json: theme {name} needs one siblings colour per categorical colour"
                ));
            }
            if p.ramp.len() == 1 {
                return Err(format!(
                    "tokens.json: theme {name} needs a ramp of at least 2 steps"
                ));
            }
        }
        if self.get(&self.default).is_none() {
            return Err(format!(
                "tokens.json: themes.default \"{}\" is not in themes.list",
                self.default
            ));
        }
        Ok(())
    }
}

/// Whether `name` can name a theme: 1 to 24 lowercase letters, digits and
/// dashes, so it is safe to print and to use in a file name.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    (1..=24).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Tokens {
    /// Parses and checks a tokens file.
    ///
    /// # Errors
    ///
    /// A one-line reason when the JSON does not match or a value is out of range.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut t: Tokens = serde_json::from_str(json).map_err(|e| format!("tokens.json: {e}"))?;
        t.themes.check()?;
        t.motion.check()?;
        if t.marks.plot_height <= 0.0 || t.marks.row_step <= 0.0 || t.marks.tick_spacing <= 0.0 {
            return Err("tokens.json: marks sizes must be positive".into());
        }
        if !t.marks.fill_opacity.is_finite()
            || t.marks.fill_opacity <= 0.0
            || t.marks.fill_opacity > 1.0
        {
            return Err("tokens.json: marks.fill_opacity must be over 0 and at most 1".into());
        }
        if !t.marks.primary_fill_opacity.is_finite()
            || t.marks.primary_fill_opacity <= 0.0
            || t.marks.primary_fill_opacity > 1.0
        {
            return Err(
                "tokens.json: marks.primary_fill_opacity must be over 0 and at most 1".into(),
            );
        }
        let series = t
            .themes
            .all()
            .map(|p| p.categorical.len())
            .min()
            .unwrap_or(1);
        for p in &mut t.themes.list {
            p.series = series;
        }
        Ok(t)
    }

    /// The palette for a theme; the default theme's when these tokens
    /// carry no theme of that name, as a `$TILES_DEV_ASSETS` directory may
    /// not.
    #[must_use]
    pub fn palette(&self, theme: crate::Theme) -> &Palette {
        self.themes
            .get(theme.name())
            .unwrap_or_else(|| self.themes.default_palette())
    }
}
