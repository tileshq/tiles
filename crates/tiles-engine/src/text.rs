//! Text: bundled Inter, shaped by Skia's paragraph module (`HarfBuzz`), drawn
//! as glyph outlines.
//!
//! The glyphs become paths filled by Skia's own rasterizer, so the platform's
//! font scaler (Core Text on macOS, `FreeType` on Linux) never touches a pixel
//! and the same intent draws the same text on every machine (ADR-002). Inter
//! sets every character it has a glyph for. On macOS a character it lacks
//! comes from one of three system fonts, [`SYSTEM_FAMILIES`], and from no
//! other: Skia's own fallback stays off (playbook T1, ADR-050). Their glyphs
//! are outlines too, except Apple Color Emoji's, which are pictures drawn as
//! they are. A line runs left to right, or as the whole text it was wrapped
//! from ([`Direction`]).

use skia_safe::textlayout::{
    FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextDirection,
    TextStyle as SkTextStyle, TypefaceFontProvider,
};
use skia_safe::{
    Data, Font, FontHinting, FontMgr, FontStyle, GlyphId, Path, PathBuilder, Point, Typeface,
    font_style,
};

const INTER_400: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_500: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_600: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const FAMILY: &str = "Inter";
/// The macOS fonts that set a character Inter has no glyph for, tried in
/// this order: Chinese, Japanese and Korean, then Arabic, then emoji
/// (ADR-050).
pub const SYSTEM_FAMILIES: [&str; 3] = ["PingFang SC", "Geeza Pro", "Apple Color Emoji"];
/// The one system font whose glyphs are colour pictures, not outlines.
const EMOJI_FAMILY: &str = "Apple Color Emoji";
/// Words that separate the parts of a title or subtitle, kept on the line of
/// the word before them.
const SEPARATORS: [&str; 4] = ["·", "•", "|", "—"];

/// Which way a line of text runs: where its first word stands, and on which
/// side a word of the other direction follows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    /// From left to right, whatever it holds: a label, and a later line of
    /// a left-to-right text that starts with a right-to-left word.
    #[default]
    LeftToRight,
    /// From right to left: a later line of a right-to-left text.
    RightToLeft,
}

impl Direction {
    /// The direction of the whole of `text`, for each line it is wrapped in:
    /// as its first letter runs (UAX 9, rules P2 and P3).
    #[must_use]
    pub fn of(text: &str) -> Self {
        if starts_right_to_left(text) {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

/// How a run of text is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Font size in CSS pixels.
    pub size: f32,
    /// Weight: 400, 500 or 600; anything heavier draws 600 (playbook T1).
    pub weight: u16,
    /// Tracking in em.
    pub tracking_em: f32,
    /// Tabular figures (playbook T6).
    pub tabular: bool,
    /// Which way the line runs.
    pub direction: Direction,
}

impl Style {
    /// A plain style at a size and weight.
    #[must_use]
    pub fn new(size: f32, weight: u16) -> Self {
        Self {
            size,
            weight,
            tracking_em: 0.0,
            tabular: false,
            direction: Direction::LeftToRight,
        }
    }

    /// The same style at another weight.
    #[must_use]
    pub fn with_weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }

    /// The same style with tabular figures.
    #[must_use]
    pub fn tabular(self) -> Self {
        Self {
            tabular: true,
            ..self
        }
    }

    /// The same style running as the whole of `text` runs, for the lines
    /// `text` is wrapped in.
    #[must_use]
    pub fn running_as(self, text: &str) -> Self {
        Self {
            direction: Direction::of(text),
            ..self
        }
    }

    /// The bundled weight this style draws with.
    #[must_use]
    pub fn drawn_weight(self) -> u16 {
        match self.weight {
            0..=449 => 400,
            450..=549 => 500,
            _ => 600,
        }
    }
}

/// One system font the engine draws with, named for the golden tests: its
/// family, the weight it was asked for, and a digest of its `head` table,
/// which changes with the font's version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFont {
    /// The family, one of [`SYSTEM_FAMILIES`].
    pub family: String,
    /// The weight asked for: 400, 500 or 600.
    pub weight: u16,
    /// Hex SHA-256 of the font's `head` table.
    pub head: String,
}

/// Colour glyphs of one font, placed relative to the text's start on the
/// baseline.
#[derive(Debug, Clone)]
pub struct ColourRun {
    /// The font at the text's size.
    pub font: Font,
    /// The glyphs.
    pub glyphs: Vec<GlyphId>,
    /// Where each glyph's origin goes.
    pub points: Vec<Point>,
}

/// One line of text ready to draw: the outline of every glyph that has one,
/// and the colour glyphs that do not.
#[derive(Debug, Clone)]
pub struct Shaped {
    /// The outlines, filled in the text's colour.
    pub outline: Path,
    /// Colour emoji, drawn in their own colours.
    pub colour: Vec<ColourRun>,
}

impl Shaped {
    /// The same text moved by `(dx, dy)`.
    #[must_use]
    pub fn with_offset(&self, (dx, dy): (f32, f32)) -> Self {
        Self {
            outline: self.outline.with_offset((dx, dy)),
            colour: self
                .colour
                .iter()
                .map(|r| ColourRun {
                    font: r.font.clone(),
                    glyphs: r.glyphs.clone(),
                    points: r.points.iter().map(|p| *p + Point::new(dx, dy)).collect(),
                })
                .collect(),
        }
    }
}

/// The bundled fonts, any system fonts behind them, and a shaper over them.
pub struct Fonts {
    collection: FontCollection,
    // Inter, then each system family that loaded.
    families: Vec<&'static str>,
    system: Vec<SystemFont>,
    inter: Typeface,
    // Ascent and descent per em, from the font's own tables.
    ascent_em: f32,
    descent_em: f32,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts").finish_non_exhaustive()
    }
}

impl Fonts {
    /// Loads the bundled Inter weights and, on macOS, the system fonts in
    /// [`SYSTEM_FAMILIES`] that this machine has.
    ///
    /// # Errors
    ///
    /// When Skia cannot read a bundled font.
    pub fn new() -> Result<Self, String> {
        Self::load(cfg!(target_os = "macos"))
    }

    /// Loads the bundled Inter weights alone, as on a machine without the
    /// system fonts: a character Inter lacks draws as an empty box.
    ///
    /// # Errors
    ///
    /// When Skia cannot read a bundled font.
    pub fn inter_only() -> Result<Self, String> {
        Self::load(false)
    }

    fn load(system: bool) -> Result<Self, String> {
        let mgr = FontMgr::new();
        let mut provider = TypefaceFontProvider::new();
        let mut ascent_em = 0.0;
        let mut descent_em = 0.0;
        let mut inter = None;
        for (bytes, weight) in [(INTER_400, 400), (INTER_500, 500), (INTER_600, 600)] {
            let typeface = mgr
                .new_from_data(Data::new_copy(bytes), None)
                .ok_or_else(|| format!("the bundled Inter {weight} font could not be read"))?;
            if weight == 400 {
                let font = Font::from_typeface(&typeface, 1000.0);
                let (_, m) = font.metrics();
                ascent_em = -m.ascent / 1000.0;
                descent_em = m.descent / 1000.0;
                inter = Some(typeface.clone());
            }
            provider.register_typeface(typeface, Some(FAMILY));
        }
        let mut families = vec![FAMILY];
        let mut loaded = Vec::new();
        if system {
            for family in SYSTEM_FAMILIES {
                let mut seen = Vec::new();
                for weight in [400_u16, 500, 600] {
                    let style = FontStyle::new(
                        font_style::Weight::from(i32::from(weight)),
                        font_style::Width::NORMAL,
                        font_style::Slant::Upright,
                    );
                    // A font manager can answer with a stand-in family; only
                    // the named one is used.
                    let Some(typeface) = mgr
                        .match_family_style(family, style)
                        .filter(|t| t.family_name() == family)
                    else {
                        continue;
                    };
                    loaded.push(SystemFont {
                        family: family.to_string(),
                        weight,
                        head: head_digest(&typeface),
                    });
                    if !seen.contains(&typeface.unique_id()) {
                        seen.push(typeface.unique_id());
                        provider.register_typeface(typeface, Some(family));
                    }
                }
                if !seen.is_empty() {
                    families.push(family);
                }
            }
        }
        let mut collection = FontCollection::new();
        collection.set_asset_font_manager(Some(FontMgr::from(provider)));
        collection.disable_font_fallback();
        Ok(Self {
            collection,
            families,
            system: loaded,
            inter: inter.ok_or("the bundled Inter 400 font could not be read")?,
            ascent_em,
            descent_em,
        })
    }

    /// The system fonts loaded behind Inter, empty off macOS or with
    /// [`Fonts::inter_only`].
    #[must_use]
    pub fn system_fonts(&self) -> &[SystemFont] {
        &self.system
    }

    /// Whether `text` holds a character Inter has no glyph for.
    #[must_use]
    pub fn beyond_inter(&self, text: &str) -> bool {
        text.chars().any(|c| {
            !c.is_control() && !c.is_whitespace() && self.inter.unichar_to_glyph(c as i32) == 0
        })
    }

    fn paragraph(&self, text: &str, style: Style, max_width: f32) -> Paragraph {
        #[cfg(test)]
        tests::SHAPED.with(|n| n.set(n.get() + 1));
        let mut ts = SkTextStyle::new();
        ts.set_font_families(&self.families);
        ts.set_font_size(style.size);
        let weight = font_style::Weight::from(i32::from(style.drawn_weight()));
        ts.set_font_style(FontStyle::new(
            weight,
            font_style::Width::NORMAL,
            font_style::Slant::Upright,
        ));
        ts.set_letter_spacing(style.tracking_em * style.size);
        if style.tabular {
            ts.add_font_feature("tnum", 1);
        }
        let mut ps = ParagraphStyle::new();
        ps.set_text_style(&ts);
        ps.set_max_lines(1);
        if style.direction == Direction::RightToLeft {
            ps.set_text_direction(TextDirection::RTL);
        }
        // Where a line starts is the layout's to choose, not the shaper's.
        ps.set_text_align(TextAlign::Left);
        ps.set_apply_rounding_hack(false);
        // Unhinted advances: FreeType would otherwise snap them on Linux while
        // Core Text never does, and the glyphs would land differently.
        ps.turn_hinting_off();
        let mut builder = ParagraphBuilder::new(&ps, self.collection.clone());
        builder.add_text(text);
        let mut p = builder.build();
        p.layout(max_width);
        p
    }

    /// The advance width of one line of text.
    #[must_use]
    pub fn width(&self, text: &str, style: Style) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        self.paragraph(text, style, 100_000.0).max_intrinsic_width()
    }

    /// Distance from a line box's top to its baseline, as Chrome sets it:
    /// ascent and descent each rounded to whole pixels, and the leading split
    /// above and below with the odd pixel going below.
    #[must_use]
    pub fn baseline_in_line(&self, size: f32, line_height: f32) -> f32 {
        let ascent = (self.ascent_em * size).round();
        let content = ascent + (self.descent_em * size).round();
        ((line_height - content) / 2.0).floor() + ascent
    }

    /// One line of text as glyph outlines and colour glyphs, with the
    /// baseline at y = 0 and the left edge at x = 0.
    #[must_use]
    pub fn outline(&self, text: &str, style: Style) -> Shaped {
        let mut out = PathBuilder::new();
        let mut colour = Vec::new();
        if text.is_empty() {
            return Shaped {
                outline: out.detach(),
                colour,
            };
        }
        let mut p = self.paragraph(text, style, 100_000.0);
        let baseline = p.alphabetic_baseline();
        p.visit(|_, info| {
            let Some(info) = info else { return };
            let mut font = info.font().clone();
            // Unhinted outlines at the exact size: no scaler-specific adjustment.
            font.set_hinting(FontHinting::None);
            font.set_subpixel(true);
            font.set_linear_metrics(true);
            let origin = info.origin();
            let at = |pos: &Point| Point::new(origin.x + pos.x, origin.y + pos.y - baseline);
            if font.typeface().family_name() == EMOJI_FAMILY {
                colour.push(ColourRun {
                    glyphs: info.glyphs().to_vec(),
                    points: info.positions().iter().map(at).collect(),
                    font,
                });
                return;
            }
            for (glyph, pos) in info.glyphs().iter().zip(info.positions()) {
                if let Some(path) = font.get_path(*glyph) {
                    out.add_path_with_offset(&path, at(pos), None);
                }
            }
        });
        Shaped {
            outline: out.detach(),
            colour,
        }
    }

    /// Wraps text to `max_width` in as few lines as a greedy fill needs, then
    /// narrows the measure until the lines are as even as that count allows
    /// (CSS `text-wrap: balance`). A word wider than `max_width`, such as a
    /// Chinese or Japanese sentence, breaks between characters, so no line
    /// is too wide and no text is lost; only a lone character wider than
    /// `max_width` is.
    #[must_use]
    pub fn wrap_balanced(&self, text: &str, style: Style, max_width: f32) -> Vec<String> {
        // A separator stays with the word before it, so no line starts with
        // one: "data ·" / "Nov 2025", never "data" / "· Nov 2025".
        let mut words: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match words.last_mut() {
                Some(last) if SEPARATORS.contains(&word) => {
                    last.push(' ');
                    last.push_str(word);
                }
                _ => words.push(word.to_string()),
            }
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for word in words {
            let mut p = self.paragraph(&word, style, 100_000.0);
            let width = p.max_intrinsic_width();
            if width <= max_width {
                pieces.push(Piece {
                    text: word,
                    width,
                    glued: false,
                    reshaped: false,
                });
            } else {
                pieces.extend(break_word(&word, &ends(&mut p, &word), max_width));
            }
        }
        let space = self.width("a a", style) - self.width("aa", style);
        let mut lines = balance(&pieces, space, max_width);
        if pieces.iter().all(|p| !p.reshaped) {
            return texts(lines);
        }
        // A cut can change the letters beside it (Arabic), so a line of them
        // is measured as it is drawn. A line of one piece is not: no cut
        // makes it narrower.
        let widest = |lines: &[Line]| {
            lines
                .iter()
                .filter(|l| l.pieces > 1)
                .map(|l| self.width(&l.text, style))
                .fold(0.0, f32::max)
        };
        // A line's last letter is measured with its kerning to the next one,
        // which is not drawn, so a line that fits can look too wide.
        let fewer = balance(&pieces, space, max_width + KERNING_EM * style.size);
        if fewer.len() < lines.len() && widest(&fewer) <= max_width {
            return texts(fewer);
        }
        let mut room = max_width;
        loop {
            let over = widest(&lines) - max_width;
            if over <= 0.0 || room < max_width / 2.0 {
                return texts(lines);
            }
            room -= over.max(0.5);
            lines = balance(&pieces, space, room);
        }
    }
}

/// The pieces of a word too wide for a line: the runs a line may end
/// after ([`runs`]), and the characters of a run that is too wide itself.
/// `ends` is the word shaped whole ([`ends`]), and each piece takes its
/// part of that width.
fn break_word(word: &str, ends: &[f32], max_width: f32) -> Vec<Piece> {
    let width = |at: usize, text: &str| ends[at + text.len()] - ends[at];
    let mut pieces = vec![(0, word.to_string(), false)];
    let levels: [&Cut; 3] = [
        &|p| runs(p, true, |a, b| ideographic(a) || ideographic(b)),
        &|p| runs(p, true, |_, _| true),
        &|p| runs(p, false, |_, _| true),
    ];
    for (level, cut) in levels.iter().enumerate() {
        pieces = pieces
            .into_iter()
            .flat_map(|(at, text, reshaped)| {
                if width(at, &text) <= max_width {
                    return vec![(at, text, reshaped)];
                }
                let mut next = at;
                cut(&text)
                    .into_iter()
                    .map(|p| {
                        let start = next;
                        next += p.len();
                        (start, p, level > 0)
                    })
                    .collect()
            })
            .collect();
    }
    pieces
        .into_iter()
        .map(|(at, text, reshaped)| Piece {
            width: width(at, &text),
            glued: at > 0,
            reshaped,
            text,
        })
        .collect()
}

/// Where each byte of `text`, laid out as `p`, ends on one line in reading
/// order, after a 0: the advances of the glyphs drawn for it and for all
/// before it, tracking included. A character's whole advance is at its
/// cluster's first byte.
fn ends(p: &mut Paragraph, text: &str) -> Vec<f32> {
    let mut ends = vec![0.0; text.len() + 1];
    // Every glyph from left to right: where it starts on the line, and
    // the first byte of the characters it draws.
    let mut glyphs: Vec<(f32, usize)> = Vec::new();
    p.visit(|_, info| {
        let Some(info) = info else { return };
        let starts = info.positions().iter().zip(info.utf8_starts());
        glyphs.extend(starts.map(|(at, &byte)| (info.origin().x + at.x, byte as usize)));
    });
    let width = p.max_intrinsic_width();
    for (i, &(x, byte)) in glyphs.iter().enumerate() {
        let next = glyphs.get(i + 1).map_or(width, |g| g.0);
        if let Some(end) = ends.get_mut(byte + 1) {
            *end += next - x;
        }
    }
    for i in 1..ends.len() {
        ends[i] += ends[i - 1];
    }
    ends
}

/// A way to cut a word into smaller pieces.
type Cut = dyn Fn(&str) -> Vec<String>;

/// A part of a text that stays on one line: a word, or a piece of one too
/// wide for a line.
struct Piece {
    text: String,
    width: f32,
    /// Whether it follows the piece before it with no space.
    glued: bool,
    /// Whether a cut beside it may change how its letters draw, so its width
    /// in a line is not the width it had in its word. A cut beside a Chinese
    /// or Japanese character changes nothing.
    reshaped: bool,
}

/// The kerning at a line's end a second fill allows for, in ems. Most pairs
/// are kerned less. A pair kerned more, such as `7_` or `=>`, can cost the
/// line it cost without the second fill.
const KERNING_EM: f32 = 0.1;

/// A line of a wrapped text, and how many pieces it holds.
#[derive(Default)]
struct Line {
    text: String,
    pieces: usize,
}

fn texts(lines: Vec<Line>) -> Vec<String> {
    lines.into_iter().map(|l| l.text).collect()
}

/// `pieces` in as few lines of at most `limit` as a greedy fill needs, the
/// lines then as even as that count allows.
fn balance(pieces: &[Piece], space: f32, limit: f32) -> Vec<Line> {
    let greedy = |limit: f32| -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut current = Line::default();
        let mut w = 0.0;
        for piece in pieces {
            let (gap, join) = if piece.glued { (0.0, "") } else { (space, " ") };
            if current.pieces > 0 && w + gap + piece.width > limit {
                lines.push(std::mem::take(&mut current));
                w = 0.0;
            }
            if current.pieces > 0 {
                current.text.push_str(join);
                w += gap;
            }
            current.text.push_str(&piece.text);
            current.pieces += 1;
            w += piece.width;
        }
        if current.pieces > 0 {
            lines.push(current);
        }
        lines
    };
    let lines = greedy(limit);
    if lines.len() <= 1 {
        return lines;
    }
    let (mut lo, mut hi) = (0.0_f32, limit);
    for _ in 0..14 {
        let mid = f32::midpoint(lo, hi);
        if greedy(mid).len() <= lines.len() {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    greedy(hi)
}

/// `word` cut wherever `may_break` allows between two characters. A mark, a
/// joined emoji and a flag stay whole; with `punctuation`, a closing mark
/// stays with the character before it and an opening one with the next.
fn runs(word: &str, punctuation: bool, may_break: impl Fn(char, char) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<char> = None;
    // The regional indicators that end the last run: two are one flag.
    let mut flags = 0;
    for c in word.chars() {
        let joined = last.is_none_or(|l| {
            tiles_intent::text::is_mark(c)
                || c == '\u{200D}'
                || l == '\u{200D}'
                || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
                || (flag(l) && flag(c) && flags % 2 == 1)
                || (jamo(l) && jamo(c))
                || (punctuation && (CLOSING.contains(c) || OPENING.contains(l)))
                || !may_break(l, c)
        });
        flags = if flag(c) { flags + 1 } else { 0 };
        // A mark takes its base's side in the next choice.
        if !tiles_intent::text::is_mark(c) || last.is_none() {
            last = Some(c);
        }
        match out.last_mut() {
            Some(run) if joined => run.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

/// What never starts a line: closing punctuation, small kana and the marks
/// that lengthen or repeat the character before them, and the Thai and Lao
/// vowels written after their consonant. A space is a separator's, which
/// stays with its word ([`SEPARATORS`]).
const CLOSING: &str = " ·•|—,.:;!?%)]}»”’…、。，．：；！？％）］｝〉》」』】〕〗〙〛\
    ‐–〜～ー々〻ゝゞヽヾ・ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶ\
    \u{E30}\u{E32}\u{E33}\u{E45}\u{E46}\u{EB0}\u{EB2}\u{EB3}\u{EC6}";
/// What never ends a line: opening punctuation, currency signs, and the Thai
/// and Lao vowels written before their consonant.
const OPENING: &str = "([{«“‘（［｛〈《「『【〔〖〘〚$€£¥￥＄\
    \u{E40}\u{E41}\u{E42}\u{E43}\u{E44}\u{EC0}\u{EC1}\u{EC2}\u{EC3}\u{EC4}";

/// Whether a line may end beside `c` with no space: the Chinese, Japanese
/// and Yi characters, and their punctuation.
fn ideographic(c: char) -> bool {
    matches!(
        c,
        '\u{2E80}'..='\u{312F}'
            | '\u{3190}'..='\u{A4CF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FF9F}'
            | '\u{1B000}'..='\u{1B16F}'
            | '\u{20000}'..='\u{3FFFF}'
    )
}

/// Whether `c` is a regional indicator: two of them are one flag.
fn flag(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Whether `c` is a conjoining Hangul letter, several of which are one
/// syllable.
fn jamo(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{A960}'..='\u{A97F}' | '\u{D7B0}'..='\u{D7FF}')
}

/// Whether the first letter of `text` is of a right-to-left script: Hebrew,
/// Arabic, Syriac, Thaana, N'Ko and their presentation forms.
fn starts_right_to_left(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| {
        matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
    })
}

/// Hex SHA-256 of a typeface's `head` table, or of nothing when it has none.
fn head_digest(typeface: &Typeface) -> String {
    let tag = u32::from_be_bytes(*b"head");
    let mut table = vec![0; typeface.get_table_size(tag).unwrap_or(0)];
    let n = typeface.get_table_data(tag, &mut table);
    table.truncate(n);
    crate::sha256::hex(&crate::sha256::digest(&table))
}

#[cfg(test)]
mod tests {
    use super::{Fonts, Style};

    #[test]
    fn a_separator_never_starts_a_line() {
        let fonts = Fonts::new().unwrap();
        let s = Style::new(11.5, 400);
        let text = "Made-up example data · Nov 2025–Oct 2026";
        let mut wrapped = 0;
        for width in [120.0, 150.0, 180.0, 200.0, 240.0] {
            let lines = fonts.wrap_balanced(text, s, width);
            wrapped += usize::from(lines.len() > 1);
            for line in &lines {
                assert!(!line.starts_with('·'), "{width}: {lines:?}");
            }
        }
        assert!(wrapped >= 3, "the widths wrap the subtitle");
    }

    #[test]
    fn heavier_weights_draw_semibold() {
        assert_eq!(Style::new(15.0, 650).drawn_weight(), 600);
        assert_eq!(Style::new(15.0, 400).drawn_weight(), 400);
        assert_eq!(Style::new(15.0, 500).drawn_weight(), 500);
    }

    #[test]
    fn tabular_figures_have_equal_widths() {
        let fonts = Fonts::new().unwrap();
        let s = Style::new(11.0, 600).tabular();
        let one = fonts.width("1111", s);
        let eight = fonts.width("8888", s);
        assert!((one - eight).abs() < 0.01, "{one} vs {eight}");
        let p = Style::new(11.0, 600);
        assert!(fonts.width("1111", p) < fonts.width("8888", p));
    }

    #[test]
    fn balanced_wrap_evens_the_lines() {
        let fonts = Fonts::new().unwrap();
        let s = Style::new(15.0, 600);
        let text = "Enterprise signups grew fastest in the north region while the south fell";
        let lines = fonts.wrap_balanced(text, s, 400.0);
        assert_eq!(lines.len(), 2);
        let w: Vec<f32> = lines.iter().map(|l| fonts.width(l, s)).collect();
        assert!((w[0] - w[1]).abs() < 80.0, "{lines:?} {w:?}");
        assert_eq!(lines.join(" "), text);
    }

    thread_local! {
        /// Texts this thread has shaped, what wrapping costs.
        pub(super) static SHAPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Shaping one text of 90 characters costs up to 0.6 ms, so a word too
    /// wide for its line is shaped a few times and never per character.
    #[test]
    fn breaking_a_long_word_shapes_few_texts() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            for (text, most) in [
                ("第二四半期の売上高は前年同期比で増加し、", 3),
                ("Donaudampfschifffahrtsgesellschaft", 24),
                ("รายได้ไตรมาสที่สองเพิ่มขึ้น", 24),
                ("الإيراداتفيالربعالثانيارتفعت", 24),
                (".", 24),
            ] {
                let text: String = text.chars().cycle().take(90).collect();
                for width in [200.0, 246.0, 500.0, 800.0] {
                    let before = SHAPED.get();
                    let lines = fonts.wrap_balanced(&text, Style::new(18.0, 600), width);
                    let shaped = SHAPED.get() - before;
                    assert!(shaped <= most, "{shaped} at {width}: {lines:?}");
                }
            }
        }
    }

    /// One cluster wider than its line, which no cut helps, leaves the rest
    /// of the text as wide as it is without it.
    #[test]
    fn a_cluster_wider_than_its_line_narrows_nothing_else() {
        let word = "Donaudampfschifffahrtsgesellschaftskapitänsmütze";
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let s = Style::new(18.0, 600);
            for joined in [21, 31] {
                let chain = vec!["👩"; joined].join("\u{200D}");
                for width in [149.0, 180.0, 200.0] {
                    let mut lines = vec![chain.clone()];
                    lines.extend(fonts.wrap_balanced(word, s, width));
                    let text = format!("{chain} {word}");
                    assert_eq!(fonts.wrap_balanced(&text, s, width), lines, "{width}");
                }
            }
        }
    }

    /// A word of one letter takes as few lines as fit it: the kerning at a
    /// line's end, with a letter on the next line, is not counted.
    #[test]
    fn kerning_past_a_lines_end_costs_no_line() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            for size in [15.0, 18.0] {
                let s = Style::new(size, 600);
                for letter in ["W", "T", "A", "y"] {
                    for step in 0..60_u8 {
                        let width = 150.0 + f32::from(step) * 2.5;
                        let most = (1..90)
                            .take_while(|n| fonts.width(&letter.repeat(*n), s) <= width)
                            .count();
                        let lines = fonts.wrap_balanced(&letter.repeat(90), s, width);
                        let at = format!("{letter} of {size} in {width}");
                        assert_eq!(lines.len(), 90_usize.div_ceil(most), "{at}");
                    }
                }
            }
        }
    }

    /// A cut that widens the letters beside it, between two kerned letters
    /// or in an arrow the font draws as one, still leaves no line too wide.
    #[test]
    fn a_line_is_measured_as_it_is_drawn() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let s = Style::new(18.0, 600);
            for part in ["AV", "-->", "To"] {
                let text = part.repeat(20);
                for step in 0..200_u8 {
                    let width = 30.0 + f32::from(step);
                    let lines = fonts.wrap_balanced(&text, s, width);
                    for line in &lines {
                        let drawn = fonts.width(line, s);
                        assert!(drawn <= width + 0.01, "{line} in {width}: {drawn}");
                    }
                    assert_eq!(lines.concat(), text);
                }
            }
        }
    }

    /// The advances a broken word's pieces are cut from add up to its width,
    /// in the order it is read: left to right, right to left, joined, with
    /// marks, and in more than one font. A character with no advance of its
    /// own, such as a joiner in a font that cannot join, still takes the
    /// style's tracking, so an end may step back by that much inside a piece:
    /// 0.15 px in the tracked style here, nothing in the plain theme, whose
    /// title has no tracking. No piece has a width below zero.
    #[test]
    fn a_words_advances_add_up_to_its_width() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            advances_add_up(&fonts);
        }
    }

    fn advances_add_up(fonts: &Fonts) {
        for text in [
            "Donaudampfschiff",
            "第二四半期の売上高は2026年に更新",
            "분기매출이전년대비증가했습니다",
            "रिपोर्टक्षेत्र",
            "รายได้ไตรมาสที่สอง",
            "الإيراداتارتفعت",
            "הכנסותהרבעון",
            "a👩🏽\u{200D}💻b",
            "ffiABCالإيe\u{301}",
        ] {
            for s in [
                Style::new(18.0, 600),
                Style {
                    tracking_em: -0.01,
                    ..Style::new(15.0, 600)
                },
            ] {
                let ends = super::ends(&mut fonts.paragraph(text, s, 100_000.0), text);
                let total = *ends.last().unwrap();
                let width = fonts.width(text, s);
                assert!((total - width).abs() < 0.1, "{text}: {total} and {width}");
                let back = 0.01 - (s.tracking_em * s.size).min(0.0);
                assert!(
                    ends.windows(2).all(|e| e[0] <= e[1] + back),
                    "{text}: {ends:?}"
                );
                let mut at = 0;
                for piece in super::runs(text, true, |_, _| true) {
                    let width = ends[at + piece.len()] - ends[at];
                    assert!(width >= 0.0, "{piece} of {text}: {width}");
                    at += piece.len();
                }
            }
        }
    }

    /// A word wider than its line, a Japanese sentence or a German compound,
    /// breaks between characters: no line is too wide and no text is lost.
    #[test]
    fn a_word_wider_than_its_line_breaks_between_characters() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            for text in [
                "第二四半期の売上高は前年同期比で十八パーセント増加し、過去最高を更新しました。",
                "2026年第2四半期 売上高（EUR）は「過去最高」を更新しました",
                "季度收入同比增长百分之十八创历史新高主要来自海外市场与新客户",
                "Donaudampfschifffahrtsgesellschaftskapitänsmütze",
                "Sales in Donaudampfschifffahrtsgesellschaftskapitänsmütze rose",
                "👩🏽\u{200D}💻👨\u{200D}👩\u{200D}👧\u{200D}👦🇩🇪🇫🇷👩🏽\u{200D}💻👨\u{200D}👩\u{200D}👧\u{200D}👦🇩🇪🇫🇷👩🏽\u{200D}💻👨\u{200D}👩\u{200D}👧\u{200D}👦",
                "الإيراداتفيالربعالثانيارتفعتبنسبةثمانيةعشربالمئة",
                "รายได้ไตรมาสที่สองเพิ่มขึ้นสิบแปดเปอร์เซ็นต์จากปีก่อนหน้า",
            ] {
                for s in [
                    Style::new(18.0, 600),
                    Style {
                        tracking_em: -0.01,
                        ..Style::new(15.0, 600)
                    },
                    Style::new(11.5, 400),
                ] {
                    for width in [120.0, 200.0, 246.0, 400.0] {
                        let lines = fonts.wrap_balanced(text, s, width);
                        let at = format!("{s:?} in {width}: {lines:?}");
                        for line in &lines {
                            assert!(fonts.width(line, s) <= width + 0.01, "{at}");
                            assert!(
                                !line.starts_with(['、', '。', '）', '」', 'ー', 'っ']),
                                "{at}"
                            );
                            assert!(!line.ends_with(['（', '「', '\u{200D}']), "{at}");
                            assert!(!line.starts_with(['\u{200D}', '🏽']), "{at}");
                        }
                        let no_spaces = |t: &str| t.replace(' ', "");
                        assert_eq!(no_spaces(&lines.concat()), no_spaces(text), "{at}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_broken_word_keeps_its_characters_whole() {
        let all = |w: &str| super::runs(w, true, |_, _| true);
        assert_eq!(all("e\u{301}a"), ["e\u{301}", "a"]);
        assert_eq!(all("👩🏽\u{200D}💻x"), ["👩🏽\u{200D}💻", "x"]);
        assert_eq!(all("🇩🇪🇫🇷"), ["🇩🇪", "🇫🇷"]);
        assert_eq!(
            all("\u{1100}\u{1161}\u{11A8}가"),
            ["\u{1100}\u{1161}\u{11A8}", "가"]
        );
        let cjk = |w: &str| {
            super::runs(w, true, |a, b| {
                super::ideographic(a) || super::ideographic(b)
            })
        };
        assert_eq!(cjk("売上2026年"), ["売", "上", "2026", "年"]);
        assert_eq!(cjk("（€5）増"), ["（€5）", "増"]);
        // A Thai vowel stays with the consonant it is read with, on either side.
        assert_eq!(
            all("\u{E40}\u{E01}\u{E01}\u{E32}"),
            ["\u{E40}\u{E01}", "\u{E01}\u{E32}"]
        );
        // A run of nothing but punctuation still breaks.
        let fonts = Fonts::new().unwrap();
        let s = Style::new(18.0, 600);
        let dots = ".".repeat(90);
        let lines = fonts.wrap_balanced(&dots, s, 246.0);
        assert!(
            lines.iter().all(|l| fonts.width(l, s) <= 246.01),
            "{lines:?}"
        );
        assert_eq!(lines.concat(), dots);
    }

    /// Where each glyph of `text` is drawn, by the first byte it draws.
    fn starts(fonts: &Fonts, text: &str, style: Style) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        let mut p = fonts.paragraph(text, style, 100_000.0);
        p.visit(|_, info| {
            let Some(info) = info else { return };
            for (byte, at) in info.utf8_starts().iter().zip(info.positions()) {
                out.push((*byte as usize, info.origin().x + at.x));
            }
        });
        out
    }

    /// Where the first glyph of `part` of `text` is drawn.
    fn x_of(fonts: &Fonts, text: &str, part: &str, style: Style) -> f32 {
        let byte = text.find(part).unwrap();
        let drawn = starts(fonts, text, style);
        drawn.iter().find(|d| d.0 == byte).unwrap().1
    }

    /// Whether `line` is drawn left to right: its first character left of
    /// its last.
    fn drawn_left_to_right(fonts: &Fonts, line: &str, style: Style) -> bool {
        let drawn = starts(fonts, line, style);
        let first = drawn.iter().find(|d| d.0 == 0).unwrap().1;
        let last = drawn.iter().max_by_key(|d| d.0).unwrap().1;
        first < last
    }

    /// A label runs left to right whatever its first letter, and a style
    /// running as a right-to-left text runs from the right (UAX 9, rules P2
    /// and P3). The order needs no font: a box stands where its letter would.
    #[test]
    fn a_label_runs_left_to_right_and_a_right_to_left_text_from_the_right() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let label = |t: &str, part: &str| x_of(&fonts, t, part, Style::new(18.0, 400));
            let running =
                |t: &str, part: &str| x_of(&fonts, t, part, Style::new(18.0, 400).running_as(t));
            for (text, first, second) in [
                ("הכנסות Q3 2026", "ה", "Q3"),
                ("الإيرادات Q3 2026", "ا", "Q3"),
            ] {
                assert!(label(text, first) < label(text, second), "{text}");
                assert!(running(text, first) > running(text, second), "{text}");
            }
            // The digits of a year stay in order.
            let text = "הכנסות Q3 2026";
            assert!(running(text, "2026") > running(text, "Q3"));
            let text = "Q3 הכנסות 2026 EUR";
            for x in [&label as &dyn Fn(&str, &str) -> f32, &running] {
                assert!(x(text, "Q3") < x(text, "ה"));
                assert!(x(text, "ה") < x(text, "EUR"));
            }
        }
    }

    /// A line runs the way its style says: left to right as a label, or as
    /// the whole text it was wrapped from, whatever the line itself holds.
    #[test]
    fn a_line_runs_as_its_style_says() {
        use super::Direction;
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let x = |text, part, direction| {
                let style = Style {
                    direction,
                    ..Style::new(18.0, 400)
                };
                x_of(&fonts, text, part, style)
            };
            let line = "Q3 2026 הכנסות";
            let whole = Direction::of("הכנסות Q3 2026 הכנסות");
            assert_eq!(whole, Direction::RightToLeft);
            assert!(x(line, "Q3", whole) > x(line, "ה", whole));
            let label = Direction::default();
            assert!(x(line, "Q3", label) < x(line, "ה", label));
            let left = Direction::of("Sales in תל אביב");
            assert_eq!(left, Direction::LeftToRight);
            assert!(x("הכנסות Q3", "ה", left) < x("הכנסות Q3", "Q3", left));
            let right = Direction::RightToLeft;
            assert!(x("Q3 הכנסות", "Q3", right) > x("Q3 הכנסות", "ה", right));
            // A text with no letter runs left to right.
            assert_eq!(Direction::of("2026 · 18%"), Direction::LeftToRight);
        }
    }

    /// A cut label draws its ellipsis on the side it is written on: before
    /// a right-to-left label's kept start, on its left where the cut is,
    /// and after a left-to-right one, on its right.
    #[test]
    fn a_cut_labels_ellipsis_is_drawn_on_the_side_it_is_written() {
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            for (text, rest, left) in [
                ("…عبد الرحمن", "ع", true),
                ("…הכנסות Q3", "Q3", true),
                ("Aleksandra…", "A", false),
                ("Q3 הכנסות…", "Q3", false),
            ] {
                let x = |part| x_of(&fonts, text, part, Style::new(18.0, 400));
                assert_eq!(x("…") < x(rest), left, "{text}");
            }
        }
    }

    /// The outline of a line lies in the width measured for it, whichever
    /// way it runs, so nothing hangs past the card's edge.
    #[test]
    fn a_right_to_left_line_stays_in_its_width() {
        let fonts = Fonts::new().unwrap();
        for text in [
            "הכנסות Q3 2026",
            "נטו EUR (Q3)",
            "الإيرادات Q3 2026",
            "Q3 הכנסות",
            "הכנסות",
        ] {
            for weight in [400, 600] {
                let s = Style {
                    direction: super::Direction::RightToLeft,
                    ..Style::new(18.0, weight)
                };
                let b = *fonts.outline(text, s).outline.bounds();
                let w = fonts.width(text, s);
                assert!(b.left >= -2.0 && b.right <= w + 2.0, "{text}: {b:?} in {w}");
            }
        }
    }

    /// A column card with `title`, and `subtitle` or `note`.
    fn noted(title: &str, subtitle: Option<&str>, note: Option<&str>) -> tiles_intent::Intent {
        let mut json = serde_json::json!({
            "v": 1, "form": "column", "title": title,
            "claim": { "kind": "rank", "tone": "good" }, "highlight": ["c"],
            "fields": { "x": "city", "y": "sales" },
            "data": { "rows": [
                { "city": "a", "sales": 2 }, { "city": "b", "sales": 2 },
                { "city": "c", "sales": 9 }, { "city": "d", "sales": 2 },
                { "city": "e", "sales": 2 },
            ] },
        });
        for (key, text) in [("subtitle", subtitle), ("note", note)] {
            if let Some(text) = text {
                json[key] = text.into();
            }
        }
        tiles_intent::parse(&json.to_string()).unwrap()
    }

    /// Every line of a wrapped title, subtitle or note runs as the whole
    /// text does: a right-to-left note's line that starts with EUR still
    /// runs right to left, and a left-to-right note's line that starts with
    /// a Hebrew or Arabic name still runs left to right. On a card, in a
    /// dashboard's heading and in the pane's.
    #[test]
    fn a_wrapped_texts_lines_run_as_the_whole_text() {
        use crate::scene::{Part, Shape};
        let engine = crate::Engine::new().unwrap();
        for (text, second, left_to_right) in [
            ("Strong sales in spring, תל אביב 18% (EUR) up", "תל", true),
            (
                "Strong sales in spring, الرياض 18% (EUR) up",
                "الرياض",
                true,
            ),
            (
                "الربع الأفضل لنا حتى الآن EUR 2026 مقارنة بالعام",
                "EUR",
                false,
            ),
            ("הרבעון הטוב ביותר שלנו EUR 2026 ברבעון השני", "EUR", false),
        ] {
            let (mut wrapped, mut notes) = (0, 0);
            for width in [280.0, 420.0, 640.0] {
                let opts = crate::Options {
                    width,
                    ..crate::Options::default()
                };
                let mut scenes = vec![
                    engine.scene(&noted(text, None, None), &opts).unwrap(),
                    engine
                        .scene(&noted("Sales", Some(text), None), &opts)
                        .unwrap(),
                    engine.heading(text, Some(text), &opts),
                    engine.pane_heading(text, Some(text), None, &opts),
                ];
                // A note of two lines stands beside its mark where there is
                // room for it.
                if let Ok(scene) = engine.scene(&noted("Sales", None, Some(text)), &opts) {
                    scenes.push(scene);
                }
                for scene in &scenes {
                    for part in [Part::Title, Part::Subtitle, Part::Value] {
                        let lines: Vec<_> = scene
                            .part(part)
                            .filter_map(|i| match &i.shape {
                                Shape::Text {
                                    text: line, style, ..
                                } if text.contains(line.as_str()) && line.contains(' ') => {
                                    Some((line.as_str(), *style))
                                }
                                _ => None,
                            })
                            .collect();
                        if lines.len() < 2 {
                            continue;
                        }
                        // A later line that starts with a word of the other
                        // direction is the case this is about.
                        let case = lines[1..].iter().any(|l| l.0.starts_with(second));
                        wrapped += usize::from(case);
                        notes += usize::from(case && part == Part::Value);
                        for (line, style) in &lines {
                            let drawn = drawn_left_to_right(&engine.fonts, line, *style);
                            assert_eq!(drawn, left_to_right, "{part:?} at {width}: {line}");
                        }
                    }
                }
            }
            assert!(
                wrapped >= 3 && notes > 0,
                "{text}: {wrapped} wrapped, {notes} notes"
            );
        }
    }

    #[test]
    fn outlines_are_non_empty_and_start_near_zero() {
        let fonts = Fonts::new().unwrap();
        let path = fonts.outline("W3", Style::new(11.0, 400)).outline;
        let b = path.bounds();
        assert!(
            b.width() > 5.0 && b.left >= -1.0 && b.bottom <= 1.0 && b.top < -5.0,
            "{b:?}"
        );
    }
}
