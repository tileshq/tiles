//! Text: bundled Inter, shaped by Skia's paragraph module (`HarfBuzz`), drawn
//! as glyph outlines.
//!
//! The glyphs become paths filled by Skia's own rasterizer, so the platform's
//! font scaler (Core Text on macOS, `FreeType` on Linux) never touches a pixel
//! and the same intent draws the same text on every machine (ADR-002). Inter
//! sets every character it has a glyph for. On macOS a character it lacks
//! comes from one of four system fonts, [`SYSTEM_FAMILIES`], and from no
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
/// this order: Chinese and Japanese, then Arabic, then emoji, then Korean
/// (ADR-050). `PingFang SC` has no Hangul, and on some macOS releases no
/// kana, so those come from Apple SD Gothic Neo, tried last so that every
/// character an earlier font sets stays in that font.
pub const SYSTEM_FAMILIES: [&str; 4] = [
    "PingFang SC",
    "Geeza Pro",
    "Apple Color Emoji",
    "Apple SD Gothic Neo",
];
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
                let alone = |piece: &str| self.width(piece, style);
                pieces.extend(break_word(&word, &ends(&mut p, &word), &alone, max_width));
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
/// part of that width. Characters that all join, which no language writes so
/// long, are cut last, before a character that does not draw on the one
/// before it, then anywhere, and measured one by one with `alone`: their
/// widths are not in `ends`, where one may stand for all.
fn break_word(word: &str, ends: &[f32], alone: &dyn Fn(&str) -> f32, max_width: f32) -> Vec<Piece> {
    let width = |at: usize, text: &str, level: usize| {
        if level > 2 {
            alone(text)
        } else {
            ends[at + text.len()] - ends[at]
        }
    };
    let mut pieces = vec![(0, word.to_string(), 0)];
    let levels: [&Cut; 5] = [
        &|p| runs(p, true, |a, b| ideographic(a) || ideographic(b)),
        &|p| runs(p, true, |_, _| true),
        &|p| runs(p, false, |_, _| true),
        &|p| split(p, |c| !clings(c)),
        &|p| split(p, |_| true),
    ];
    for (level, cut) in levels.iter().enumerate() {
        pieces = pieces
            .into_iter()
            .flat_map(|(at, text, cut_at)| {
                if width(at, &text, cut_at) <= max_width {
                    return vec![(at, text, cut_at)];
                }
                let mut next = at;
                cut(&text)
                    .into_iter()
                    .map(|p| {
                        let start = next;
                        next += p.len();
                        (start, p, level)
                    })
                    .collect()
            })
            .collect();
    }
    pieces
        .into_iter()
        .map(|(at, text, level)| Piece {
            width: width(at, &text, level),
            glued: at > 0,
            reshaped: level > 0,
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

/// How many characters `word` shows as a reader sees them: [`runs`] with a
/// break allowed everywhere, so a mark, a joined emoji and a flag count once.
pub(crate) fn clusters(word: &str) -> usize {
    runs(word, false, |_, _| true).len()
}

/// `word` cut wherever `may_break` allows between two characters. A letter
/// and its marks, a conjunct, a Thai or Lao vowel and its consonant, a Korean
/// syllable in its letters, a joined emoji and a flag stay whole; with
/// `punctuation`, a closing mark stays with the character before it and an
/// opening one with the next.
fn runs(word: &str, punctuation: bool, may_break: impl Fn(char, char) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<char> = None;
    // The character before, mark or not: a virama joins what follows it.
    let mut before: Option<char> = None;
    // The regional indicators that end the last run: two are one flag.
    let mut flags = 0;
    for c in word.chars() {
        let joined = last.is_none_or(|l| {
            tiles_intent::text::is_mark(c)
                || matches!(c, '\u{E33}' | '\u{EB3}')
                || before.is_some_and(|b| (is_virama(b) && c.is_alphabetic()) || preposed(b))
                || c == '\u{200D}'
                || l == '\u{200D}'
                || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
                || (flag(l) && flag(c) && flags % 2 == 1)
                || one_syllable(l, c)
                || (punctuation && (CLOSING.contains(c) || OPENING.contains(l)))
                || !may_break(l, c)
        });
        flags = if flag(c) { flags + 1 } else { 0 };
        before = Some(c);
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

/// Whether `c` joins the consonant after it to the one before it: the
/// virama of the Indic scripts, Sinhala's, Burmese's and Khmer's.
fn is_virama(c: char) -> bool {
    let at = u32::from(c);
    ((0x0900..0x0D80).contains(&at) && at % 0x80 == 0x4D)
        || matches!(c, '\u{0DCA}' | '\u{1039}' | '\u{17D2}')
}

/// Whether `c` is a Thai or Lao vowel written before the consonant it is
/// read after, so it goes with that consonant.
fn preposed(c: char) -> bool {
    matches!(c, '\u{0E40}'..='\u{0E44}' | '\u{0EC0}'..='\u{0EC4}')
}

/// Whether `c` draws on the character before it, or joins two into one.
fn clings(c: char) -> bool {
    tiles_intent::text::is_mark(c)
        || matches!(
            c,
            '\u{E33}' | '\u{EB3}' | '\u{200D}' | '\u{1F3FB}'..='\u{1F3FF}'
        )
}

/// `word` cut before each character `may_start` allows to start a piece.
fn split(word: &str, may_start: impl Fn(char) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in word.chars() {
        match out.last_mut() {
            Some(last) if !may_start(c) => last.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

/// The most characters that join in what any language writes: a family of
/// emoji is ten, a syllable of Burmese or Tibetan fewer.
const CHAIN: usize = 16;

/// Where each character of `chars` ends, with all it is joined to
/// ([`runs`]), after a 0.
fn character_ends(chars: &[char]) -> Vec<usize> {
    let word: String = chars.iter().collect();
    let mut ends = vec![0];
    for run in runs(&word, false, |_, _| true) {
        ends.push(ends[ends.len() - 1] + run.chars().count());
    }
    ends
}

/// How many of the first `n` of `chars` a cut may keep: at most `n`, never
/// ending inside a character, such as a letter and its marks, a conjunct,
/// a joined emoji or a flag.
pub(crate) fn whole(chars: &[char], n: usize) -> usize {
    let n = n.min(chars.len());
    character_ends(chars)
        .into_iter()
        .take_while(|&end| end <= n)
        .last()
        .unwrap_or(0)
}

/// Where the character of `chars` at `start` ends, with all it is joined to.
pub(crate) fn first_end(chars: &[char], start: usize) -> usize {
    character_ends(chars)
        .into_iter()
        .find(|&end| end > start)
        .unwrap_or(chars.len())
}

/// Where a cut falls that keeps at most `n` of `chars` from `start`: never
/// inside a character ([`whole`]), even where that keeps nothing. A chain
/// longer than a language writes is cut all the same, before a character
/// that does not [`clings`] or, in a chain of marks, anywhere.
pub(crate) fn cut(chars: &[char], start: usize, n: usize) -> usize {
    let end = (start + n).min(chars.len());
    let kept = whole(chars, end).max(start);
    if kept > start || n == 0 || first_end(chars, start) - start <= CHAIN {
        return kept;
    }
    (start + 1..=end)
        .rev()
        .find(|&at| !clings(chars[at]))
        .unwrap_or(end)
}

/// Where the least [`cut`] of `chars` that keeps something ends: after its
/// first character, or within it where it is a chain longer than a language
/// writes. 0 only for no characters.
pub(crate) fn least_cut(chars: &[char]) -> usize {
    match cut(chars, 0, 1) {
        0 => first_end(chars, 0),
        end => end,
    }
}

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

/// Whether `after` goes on the Korean syllable `before` is of, both letters
/// or a syllable: a leading consonant before any, a vowel after no last
/// letter, and a last letter after a vowel (UAX 29, GB6 to GB8). Letters of
/// two syllables part, as two whole syllables do.
fn one_syllable(before: char, after: char) -> bool {
    let leading = |c| matches!(c, '\u{1100}'..='\u{115F}' | '\u{A960}'..='\u{A97C}');
    let vowel = |c| matches!(c, '\u{1160}'..='\u{11A7}' | '\u{D7B0}'..='\u{D7C6}');
    let last = |c| matches!(c, '\u{11A8}'..='\u{11FF}' | '\u{D7CB}'..='\u{D7FB}');
    let syllable = |c| matches!(c, '\u{AC00}'..='\u{D7A3}');
    let open = |c| syllable(c) && (u32::from(c) - 0xAC00) % 28 == 0;
    (leading(before) && (leading(after) || vowel(after) || syllable(after)))
        || ((vowel(before) || open(before)) && (vowel(after) || last(after)))
        || ((last(before) || syllable(before)) && last(after))
}

/// Whether `c` is of a right-to-left script: Hebrew, Arabic, Syriac,
/// Thaana, N'Ko and their presentation forms.
pub(crate) fn right_to_left(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Whether the first letter of `text` is of a right-to-left script
/// ([`right_to_left`]).
pub(crate) fn starts_right_to_left(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(right_to_left)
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

    /// Korean in its letters breaks after a syllable, as whole syllables do.
    #[test]
    fn korean_in_its_letters_breaks_after_a_syllable() {
        let word: String = "\u{1109}\u{1165}\u{110B}\u{116E}\u{11AF}".repeat(20);
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let s = Style::new(18.0, 600);
            let lines = fonts.wrap_balanced(&word, s, 246.0);
            assert!(lines.len() > 1, "{lines:?}");
            for line in &lines {
                assert!(fonts.width(line, s) <= 246.01, "{line}");
                assert!(line.starts_with('\u{1109}') || line.starts_with('\u{110B}'));
            }
            assert_eq!(lines.concat(), word);
        }
        // UAX 29's syllable rules, GB6 to GB8: a leading consonant before any
        // letter or syllable, a vowel or a syllable with no last letter before
        // a vowel or last letter, a last letter or a syllable with one before
        // a last letter. Anything else may part.
        let all = |w: &str| super::runs(w, true, |_, _| true);
        assert_eq!(
            all("\u{1100}\u{1100}\u{1161}가"),
            ["\u{1100}\u{1100}\u{1161}", "가"]
        );
        assert_eq!(all("가\u{11A8}가"), ["가\u{11A8}", "가"]);
        assert_eq!(
            all("각\u{11A8}\u{1100}\u{1161}"),
            ["각\u{11A8}", "\u{1100}\u{1161}"]
        );
        assert_eq!(
            all("\u{1103}\u{1161}\u{11AF}\u{11A8}\u{1103}"),
            ["\u{1103}\u{1161}\u{11AF}\u{11A8}", "\u{1103}"]
        );
        assert_eq!(
            all("\u{1161}\u{1100}\u{11A8}"),
            ["\u{1161}", "\u{1100}", "\u{11A8}"]
        );
    }

    /// `text` with each Korean syllable written in its letters, as macOS
    /// names files (Unicode NFD).
    fn decomposed(text: &str) -> String {
        let mut out = String::new();
        for c in text.chars() {
            let Some(at) = u32::from(c).checked_sub(0xAC00).filter(|a| *a < 11_172) else {
                out.push(c);
                continue;
            };
            let letters = [0x1100 + at / 588, 0x1161 + at % 588 / 28, 0x11A7 + at % 28];
            let last = if at % 28 == 0 { 2 } else { 3 };
            out.extend(letters[..last].iter().filter_map(|l| char::from_u32(*l)));
        }
        out
    }

    /// A Korean title in its letters wraps on the card, in a dashboard's
    /// heading and in the pane's: no line leaves the card, and no letter is
    /// lost.
    #[test]
    fn a_korean_title_in_its_letters_stays_on_the_card() {
        use crate::scene::{Part, Shape};
        let title = decomposed("서울특별시강남구청담동지점영업본부매출이작년보다늘었습니다");
        let json = serde_json::json!({
            "v": 1, "form": "column", "title": title,
            "claim": { "kind": "rank", "tone": "good" },
            "fields": { "x": "city", "y": "sales" },
            "data": { "rows": [{ "city": "a", "sales": 2 }, { "city": "b", "sales": 9 }] },
        });
        let intent = tiles_intent::parse(&json.to_string()).unwrap();
        let bare = crate::Engine::new().and_then(crate::Engine::inter_only);
        for engine in [crate::Engine::new().unwrap(), bare.unwrap()] {
            for width in [280.0, 640.0] {
                let opts = crate::Options {
                    width,
                    ..crate::Options::default()
                };
                for scene in [
                    engine.scene(&intent, &opts).unwrap(),
                    engine.heading(&title, None, &opts),
                    engine.pane_heading(&title, None, None, &opts),
                ] {
                    let mut kept = String::new();
                    for item in scene.part(Part::Title) {
                        let Shape::Text { text, x, style, .. } = &item.shape else {
                            continue;
                        };
                        let right = x + engine.fonts.width(text, *style);
                        assert!(right <= scene.card.right + 0.01, "{right} at {width}");
                        kept.push_str(text);
                    }
                    assert_eq!(kept, title, "at {width}");
                }
            }
        }
    }

    /// A cut keeps no part of a character: a letter and its marks, a
    /// conjunct, a Thai or Lao vowel and its consonant, a joined emoji, a
    /// flag, a Korean syllable.
    #[test]
    fn a_cut_keeps_characters_whole() {
        for (text, cuts) in [
            ("abc", vec![0, 1, 2, 3]),
            ("e\u{301}a", vec![0, 2, 3]),
            // ki, kSha: a vowel sign, a conjunct.
            ("किक्ष", vec![0, 2, 5]),
            ("বিক্রয়", vec![0, 2, 5, 7]),
            ("ක්\u{200D}රි", vec![0, 5]),
            ("กำที่", vec![0, 2, 5]),
            ("ກຳມ", vec![0, 2, 3]),
            // A digit is no part of a conjunct.
            ("क्1", vec![0, 2, 3]),
            ("เก", vec![0, 2]),
            ("ក្សា", vec![0, 4]),
            ("👩🏽\u{200D}💻x", vec![0, 4, 5]),
            ("🇩🇪🇫🇷", vec![0, 2, 4]),
            ("\u{1100}\u{1161}\u{11A8}가", vec![0, 3, 4]),
            // Korean in its letters: whole syllables (UAX 29, GB6 to GB8).
            ("\u{1109}\u{1165}\u{110B}\u{116E}\u{11AF}", vec![0, 2, 5]),
            ("\u{1100}\u{1100}\u{1161}\u{1100}\u{1161}", vec![0, 3, 5]),
            ("\u{1103}\u{1161}\u{11AF}\u{11A8}\u{1103}", vec![0, 4, 5]),
            ("שָׁלוֹם", vec![0, 3, 4, 6, 7]),
        ] {
            let chars: Vec<char> = text.chars().collect();
            let mut got: Vec<usize> = (0..=chars.len()).map(|n| super::whole(&chars, n)).collect();
            got.dedup();
            assert_eq!(got, cuts, "{text}");
        }
    }

    /// A cut keeps no part of a character, and something of a chain that is
    /// all one: up to a character that does not draw on the one before it.
    #[test]
    fn a_cut_of_a_chain_keeps_some() {
        let at = |text: &str, start, n| super::cut(&text.chars().collect::<Vec<_>>(), start, n);
        assert_eq!(at("abc", 0, 2), 2);
        assert_eq!(at("abc", 0, 0), 0);
        assert_eq!(at("abc", 1, 9), 3);
        assert_eq!(at("aक्षb", 0, 3), 1);
        assert_eq!(at("aक्षb", 1, 2), 1);
        assert_eq!(at("aक्षb", 1, 3), 4);
        assert_eq!(at("aक्षb", 1, 1), 1);
        assert_eq!(at("กำไร", 0, 1), 0);
        assert_eq!(super::first_end(&"aक्षb".chars().collect::<Vec<_>>(), 1), 4);
        assert_eq!(super::first_end(&"aक्ष".chars().collect::<Vec<_>>(), 1), 4);
        // The least cut that keeps something is the first whole character,
        // or one letter of a chain longer than a language writes.
        let least = |text: &str| super::least_cut(&text.chars().collect::<Vec<_>>());
        assert_eq!(least(""), 0);
        assert_eq!(least("Rent"), 1);
        assert_eq!(least("किराया"), 2);
        assert_eq!(least("क्षमा"), 3);
        assert_eq!(least(&format!("a{}", "\u{0301}".repeat(80))), 1);
        // Korean in its letters, short or longer than a chain, is cut after
        // a syllable, and keeps one wherever one fits.
        for word in ["보고서최종", "서울특별시강남구청담동지점"] {
            let chars: Vec<char> = decomposed(word).chars().collect();
            let ends: Vec<usize> = (0..=chars.len())
                .filter(|n| super::whole(&chars, *n) == *n)
                .collect();
            assert_eq!(ends.len(), word.chars().count() + 1, "{word}");
            for n in 0..=chars.len() {
                let kept = super::cut(&chars, 0, n);
                assert_eq!(
                    kept,
                    *ends.iter().rfind(|e| **e <= n).unwrap(),
                    "{word} {n}"
                );
            }
        }
        let chain = "क्".repeat(40);
        assert_eq!(at(&chain, 0, 9), 8);
        assert_eq!(at(&chain, 0, 2), 2);
        assert_eq!(at(&chain, 3, 5), 8);
        // A chain of marks alone.
        assert_eq!(at(&format!("\u{B95}{}", "\u{BBE}".repeat(80)), 0, 9), 9);
        for n in 1..20 {
            assert!(at(&chain, 0, n) > 0 && at(&chain, 0, n) <= n);
        }
    }

    /// Characters that all join, which no language writes so long, break
    /// where they must, between two that do not draw on each other while one
    /// such place is left: no line is too wide and no text is lost.
    #[test]
    fn a_chain_wider_than_its_line_breaks() {
        let word = "Donaudampfschifffahrtsgesellschaftskapitänsmütze";
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let s = Style::new(18.0, 600);
            for chain in [
                ["👩"; 21].join("\u{200D}"),
                ["👩"; 31].join("\u{200D}"),
                "\u{E40}".repeat(80),
                "\u{915}\u{94D}".repeat(40),
                "\u{1000}\u{1039}".repeat(40),
                "\u{1100}".repeat(80),
                format!("\u{B95}{}", "\u{BBE}".repeat(80)),
            ] {
                let text = format!("{chain} {word}");
                for width in [149.0, 180.0, 200.0, 246.0] {
                    let lines = fonts.wrap_balanced(&text, s, width);
                    let of = |text: &str| fonts.wrap_balanced(text, s, width).len();
                    let most = of(&chain) + of(word) + 1;
                    assert!(lines.len() <= most, "{lines:?} at {width}");
                    for line in &lines {
                        assert!(fonts.width(line, s) <= width + 0.01, "{line} at {width}");
                        let marks = chain.contains('\u{BBE}');
                        assert!(marks || !line.starts_with(super::clings), "{line}");
                    }
                    let whole = |t: &str| t.replace(' ', "");
                    assert_eq!(whole(&lines.concat()), whole(&text));
                }
            }
        }
    }

    /// A column card titled `title`.
    fn titled(title: &str) -> tiles_intent::Intent {
        let json = serde_json::json!({
            "v": 1, "form": "column", "title": title,
            "claim": { "kind": "rank", "tone": "good" },
            "fields": { "x": "city", "y": "sales" },
            "data": { "rows": [{ "city": "a", "sales": 2 }, { "city": "b", "sales": 9 }] },
        });
        tiles_intent::parse(&json.to_string()).unwrap()
    }

    /// No line of a title leaves the card, whatever joins its characters, on
    /// a card, in a dashboard's heading and in the pane's, and no letter is
    /// lost.
    #[test]
    fn no_line_of_a_title_leaves_the_card() {
        use crate::scene::{Part, Shape};
        let bare = crate::Engine::new().and_then(crate::Engine::inter_only);
        for engine in [crate::Engine::new().unwrap(), bare.unwrap()] {
            for title in [
                "\u{E40}".repeat(80),
                format!("{}\u{915}", "\u{915}\u{94D}".repeat(40)),
                format!("\u{B95}{}", "\u{BBE}".repeat(80)),
                "\u{1100}".repeat(80),
                ["\u{1F469}"; 40].join("\u{200D}"),
            ] {
                for width in [280.0, 640.0] {
                    let opts = crate::Options {
                        width,
                        ..crate::Options::default()
                    };
                    for scene in [
                        engine.scene(&titled(&title), &opts).unwrap(),
                        engine.heading(&title, None, &opts),
                        engine.pane_heading(&title, None, None, &opts),
                    ] {
                        let mut kept = String::new();
                        for item in scene.part(Part::Title) {
                            let Shape::Text { text, x, style, .. } = &item.shape else {
                                continue;
                            };
                            let right = x + engine.fonts.width(text, *style);
                            assert!(right <= scene.card.right + 0.01, "{right} at {width}");
                            kept.push_str(text);
                        }
                        assert_eq!(kept, title, "at {width}");
                    }
                }
            }
        }
    }

    /// A label cut to fit ends on a whole character, and keeps at least one.
    #[test]
    fn a_cut_label_ends_on_a_whole_character() {
        use crate::scene::{Part, Shape};
        let engine = crate::Engine::new().unwrap();
        let mut cut = 0;
        for name in [
            "किक्ष".repeat(10),
            "e\u{301}".repeat(40),
            "👩🏽\u{200D}💻".repeat(12),
            "🇩🇪🇫🇷".repeat(12),
            "เกกำที่".repeat(10),
            "\u{915}\u{94D}".repeat(40),
            decomposed("보고서최종"),
            decomposed("서울특별시강남구청담동지점영업본부"),
        ] {
            for width in (280_u16..=640).step_by(8) {
                let json = serde_json::json!({
                    "v": 1, "form": "bar", "title": "Sales",
                    "claim": { "kind": "rank", "tone": "good" },
                    "fields": { "x": "city", "y": "sales" },
                    "data": { "rows": [
                        { "city": name, "sales": 4 }, { "city": "a", "sales": 3 },
                    ] },
                });
                let intent = tiles_intent::parse(&json.to_string()).unwrap();
                let opts = crate::Options {
                    width: f32::from(width),
                    ..crate::Options::default()
                };
                let scene = engine.scene(&intent, &opts).unwrap();
                let shown = scene.part(Part::AxisLabel).find_map(|i| match &i.shape {
                    Shape::Text { text, .. } => Some(text.clone()),
                    _ => None,
                });
                let shown = shown.unwrap();
                let kept: Vec<char> = shown.trim_end_matches('…').chars().collect();
                if kept.len() == name.chars().count() {
                    continue;
                }
                cut += 1;
                let all: Vec<char> = name.chars().collect();
                assert!(all.starts_with(&kept), "{shown} of {name}");
                assert!(!kept.is_empty(), "{shown} at {width}");
                // A chain longer than any language writes is cut inside, before
                // a character that does not draw on the one before it.
                let n = kept.len();
                let whole = super::whole(&all, n) == n;
                let chain = super::first_end(&all, 0) > super::CHAIN && !super::clings(all[n]);
                assert!(whole || chain, "{shown} at {width}");
            }
        }
        assert!(cut > 50, "{cut} cuts");
    }

    /// A piece cut from a chain is as wide as it is drawn alone: the word
    /// shaped whole may give one glyph, at the chain's first byte, all its
    /// width, as a colour emoji font does for a family.
    #[test]
    fn a_piece_of_a_chain_is_as_wide_as_it_is_alone() {
        let word = ["👩"; 31].join("\u{200D}");
        let mut ends = vec![310.0; word.len() + 1];
        ends[0] = 0.0;
        let alone = |t: &str| {
            t.chars()
                .filter(|c| *c != '\u{200D}')
                .map(|_| 10.0)
                .sum::<f32>()
        };
        let pieces = super::break_word(&word, &ends, &alone, 50.0);
        assert!(pieces.len() > 1);
        for piece in &pieces {
            assert!(
                (piece.width - alone(&piece.text)).abs() < 0.01,
                "{}",
                piece.width
            );
            assert!(piece.width <= 50.0, "{}", piece.text);
        }
        let texts: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts.concat(), word);
    }

    /// Labels alike up to a character of several, each shown around where
    /// they differ: every part shown starts and ends on a whole character,
    /// and the two still differ.
    #[test]
    fn labels_shown_around_their_difference_keep_characters_whole() {
        use crate::scene::{Part, Shape};
        let engine = crate::Engine::new().unwrap();
        let start = "किक्ष".repeat(8);
        let words = "किक्षकि क्षकिक्ष किक्षकिक्ष क्षकि";
        let tail = "किक्ष".repeat(6);
        let pairs = [
            [format!("{start}क्षि"), format!("{start}क्षु")],
            [format!("{words} क्षिकि"), format!("{words} क्षुकि")],
            [format!("{start}क्षि{tail}"), format!("{start}क्षु{tail}")],
            [format!("{words} {start}क्षि"), format!("{words} {start}क्षु")],
            [
                decomposed("서울특별시강남구청담동지점"),
                decomposed("서울특별시강남구청담동본부"),
            ],
        ];
        let mut around = 0;
        for (names, width) in pairs
            .iter()
            .flat_map(|names| (280_u16..=640).step_by(8).map(move |w| (names, w)))
        {
            let json = serde_json::json!({
                "v": 1, "form": "bar", "title": "Sales",
                "claim": { "kind": "rank", "tone": "good" },
                "fields": { "x": "city", "y": "sales" },
                "data": { "rows": [
                    { "city": names[0], "sales": 4 }, { "city": names[1], "sales": 3 },
                ] },
            });
            let intent = tiles_intent::parse(&json.to_string()).unwrap();
            let opts = crate::Options {
                width: f32::from(width),
                ..crate::Options::default()
            };
            let scene = engine.scene(&intent, &opts).unwrap();
            let shown: Vec<String> = scene
                .part(Part::AxisLabel)
                .filter_map(|i| match &i.shape {
                    Shape::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(shown.len(), 2, "{shown:?}");
            assert_ne!(shown[0], shown[1], "at {width}");
            for (label, name) in shown.iter().zip(names.iter()) {
                let all: Vec<char> = name.chars().collect();
                around += usize::from(label.starts_with('…') || label.matches('…').count() > 1);
                for part in label.split('…').filter(|p| !p.is_empty()) {
                    let part: Vec<char> = part.chars().collect();
                    let whole_at = (0..=all.len() - part.len()).any(|at| {
                        let end = at + part.len();
                        all[at..end] == part[..]
                            && super::whole(&all, at) == at
                            && super::whole(&all, end) == end
                    });
                    assert!(whole_at, "{label} at {width}");
                }
            }
        }
        assert!(around > 30, "{around} labels shown around their difference");
    }

    /// The pane's cut text ends on a whole character.
    #[test]
    fn a_pane_cut_ends_on_a_whole_character() {
        let fonts = Fonts::new().unwrap();
        let s = Style::new(13.0, 400);
        let text = "किक्ष".repeat(10);
        let all: Vec<char> = text.chars().collect();
        for max in (20_u16..200).step_by(3) {
            let shown = crate::pane::fit(&fonts, &text, s, f32::from(max));
            let kept: Vec<char> = shown.trim_end_matches('…').chars().collect();
            assert!(all.starts_with(&kept), "{shown}");
            assert!(kept.len() < all.len(), "{shown}");
            assert_eq!(
                super::whole(&all, kept.len()),
                kept.len(),
                "{shown} in {max}"
            );
        }
    }

    /// A character wider than its line, which no cut helps, leaves the rest
    /// of the text as wide as it is without it.
    #[test]
    fn a_character_wider_than_its_line_narrows_nothing_else() {
        let word = "ilitfillfittilliffilltiliftilli";
        for fonts in [Fonts::new().unwrap(), Fonts::inter_only().unwrap()] {
            let s = Style::new(18.0, 600);
            for width in [13.0, 14.0, 16.0] {
                assert!(fonts.width("W", s) > width && fonts.width("m", s) > width);
                let mut lines = vec!["W".to_string(), "m".to_string()];
                lines.extend(fonts.wrap_balanced(word, s, width));
                let text = format!("W m {word}");
                assert_eq!(fonts.wrap_balanced(&text, s, width), lines, "{width}");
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

    /// The pane's title kept at the top of its window draws its words in the
    /// order its heading does: a right-to-left title from the right, its
    /// first word rightmost (UAX 9, rules P2 and P3), not flipped once the
    /// page scrolls.
    #[test]
    fn the_panes_kept_title_runs_as_its_heading() {
        use crate::scene::{Part, Shape};
        let engine = crate::Engine::new().unwrap();
        let opts = crate::Options {
            width: 800.0,
            ..crate::Options::default()
        };
        let line = |scene: &crate::scene::Scene| -> Vec<(String, Style)> {
            scene
                .part(Part::Title)
                .filter_map(|i| match &i.shape {
                    Shape::Text { text, style, .. } => Some((text.clone(), *style)),
                    _ => None,
                })
                .collect()
        };
        for title in ["הכנסות Q3 2026", "المبيعات حسب المدينة EUR 2026"] {
            let words: Vec<&str> = title.split(' ').collect();
            let order = |(text, style): &(String, Style)| -> Vec<&str> {
                let mut at: Vec<(f32, &str)> = words
                    .iter()
                    .map(|w| (x_of(&engine.fonts, text, w, *style), *w))
                    .collect();
                at.sort_by(|a, b| a.0.total_cmp(&b.0));
                at.into_iter().map(|a| a.1).collect()
            };
            let heading = line(&engine.pane_heading(title, None, None, &opts));
            let kept = line(&engine.pane_title(title, &opts));
            assert_eq!(heading.len(), 1, "{title}: {heading:?}");
            assert_eq!(kept.len(), 1, "{title}: {kept:?}");
            assert_eq!(heading[0].0, title);
            assert_eq!(kept[0].0, title);
            let drawn = order(&heading[0]);
            assert_eq!(drawn.last(), Some(&words[0]), "{title}: {drawn:?}");
            assert_eq!(order(&kept[0]), drawn, "{title}");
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

    /// The families `text` is drawn in, in order, each once.
    fn families_of(fonts: &Fonts, text: &str) -> Vec<String> {
        let mut p = fonts.paragraph(text, Style::new(12.0, 400), 100_000.0);
        let mut families: Vec<String> = Vec::new();
        p.visit(|_, info| {
            let Some(info) = info else { return };
            let family = info.font().typeface().family_name();
            if families.last() != Some(&family) {
                families.push(family);
            }
        });
        families
    }

    /// On macOS, Korean (syllables, conjoining letters and compatibility
    /// letters) is set in Apple SD Gothic Neo, since `PingFang SC` has no
    /// Hangul, while Chinese stays in `PingFang SC` (ADR-050). Kana stays in
    /// `PingFang SC` where it has them; the macOS 15 runner's has none, so
    /// there they are set in Apple SD Gothic Neo. Elsewhere no system font is
    /// loaded, and all of them draw as Inter's empty boxes, as before.
    #[test]
    fn korean_sets_in_apple_sd_gothic_neo_and_chinese_in_pingfang() {
        let fonts = Fonts::new().unwrap();
        let (korean, chinese) = if cfg!(target_os = "macos") {
            ("Apple SD Gothic Neo", "PingFang SC")
        } else {
            ("Inter", "Inter")
        };
        for text in ["강남구", "\u{1112}\u{1161}\u{11AB}", "ㅎㅏㄴ"] {
            assert!(fonts.beyond_inter(text), "{text}");
            assert_eq!(families_of(&fonts, text), [korean], "{text}");
        }
        for text in ["王秀英", "中文"] {
            assert_eq!(families_of(&fonts, text), [chinese], "{text}");
        }
        let kana = families_of(&fonts, "ひらがな");
        if cfg!(target_os = "macos") {
            assert!(
                kana == ["PingFang SC"] || kana == ["Apple SD Gothic Neo"],
                "{kana:?}"
            );
        } else {
            assert_eq!(kana, ["Inter"]);
        }
    }
}
