//! The scene: every mark and text on the card, positioned in CSS pixels
//! (ADR-002). It stays in memory, so the raster, the entrance frames, the
//! hover hit map and the craft-rule tests all read the same thing.

use skia_safe::Rect;

use crate::Theme;
use crate::color::Rgba;
use crate::text::Style;

/// What an item is for. Rule tests select on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The headline.
    Title,
    /// The line under it.
    Subtitle,
    /// A faint horizontal gridline.
    Grid,
    /// A category or tick label on an axis.
    AxisLabel,
    /// A data mark: bar, point, line, area, dot, stem.
    Mark,
    /// A value written on or beside its mark.
    Value,
    /// A legend swatch or label.
    Legend,
    /// A connector, track or target tick that supports the marks.
    Guide,
    /// A patch of card colour behind a note's line, so no gridline, guide
    /// or fill crosses its letters (playbook M9).
    Knockout,
    /// An undrawn hover target over a value its mark draws without a point.
    Hit,
}

/// The colour role an item takes (playbook K1 to K6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emphasis {
    /// The accent: what the title names, or every mark when nothing is named.
    Accent,
    /// The red accent for a bad finding.
    Bad,
    /// Grey: marks the title does not name.
    Grey,
    /// Muted text.
    Muted,
    /// Ink text.
    Ink,
    /// The n-th colour of the fixed categorical order.
    Series(usize),
    /// The n-th neutral shade, for series the title does not name.
    Neutral(usize),
    /// The n-th context grey, for a line beside a named line (K1).
    Context(usize),
    /// The sibling colour of the n-th categorical slot, for a line beside a
    /// named line (ADR-257).
    Sibling(usize),
    /// The one context grey every line beside a named line takes from five
    /// lines, and a ranked bar chart's Other (ADR-257).
    ContextGrey,
    /// The n-th step of the tonal ramp, for a ranked bar (ADR-257).
    Ramp(usize),
    /// Gridlines.
    Grid,
    /// Tracks behind marks.
    Track,
    /// The card's own colour, for a knockout.
    Card,
}

/// Where text hangs from its anchor point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The point is the left end of the baseline.
    Start,
    /// The point is the middle of the baseline.
    Middle,
    /// The point is the right end of the baseline.
    End,
}

/// How a mark's body is drawn beyond its colour (ADR-256).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Finish {
    /// In its colour, as every item was drawn before.
    Solid,
    /// Its colour at this opacity, under a solid cap `CAP_WIDTH` deep in
    /// the full colour at its value end: a column's top (a negative one's
    /// bottom), a bar's right end (a negative one's left end), an area's top
    /// edge.
    Soft(f32),
    /// A line over a thin glow of its own colour.
    Glow,
}

/// How deep a soft mark's cap is, in CSS px (ADR-256).
pub const CAP_WIDTH: f32 = 2.0;

/// How far a glow reaches past its line's edge, in CSS px (ADR-256).
pub const GLOW_REACH: f32 = 6.0;

/// A rectangle's softened corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corners {
    /// Only the end away from the baseline is rounded (playbook M2).
    Top,
    /// Only the bottom end (a negative column).
    Bottom,
    /// Only the right end (a horizontal bar).
    Right,
    /// Only the left end (a negative horizontal bar).
    Left,
    /// All four.
    All,
}

/// One step of a [`Shape::Path`] outline, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathOp {
    /// Starts an outline at a point.
    Move(f32, f32),
    /// A straight edge to a point.
    Line(f32, f32),
    /// A cubic curve to the last point, pulled toward the first two.
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    /// An arc of the circle about (`cx`, `cy`) with radius `r`, from
    /// `start` degrees, turning `sweep` degrees: 0 points right and a
    /// positive sweep turns clockwise on the card. A straight edge joins
    /// it to the outline's current point, so a donut's part is an outer
    /// arc, an inner arc swept back, and a close.
    Arc {
        /// Centre x.
        cx: f32,
        /// Centre y.
        cy: f32,
        /// Radius.
        r: f32,
        /// Start angle in degrees.
        start: f32,
        /// Turn in degrees, clockwise when positive.
        sweep: f32,
    },
    /// Closes the outline with a straight edge to its start.
    Close,
}

impl PathOp {
    /// The step moved by `dx`, `dy`.
    #[must_use]
    pub fn shifted(self, dx: f32, dy: f32) -> Self {
        let at = |(x, y): (f32, f32)| (x + dx, y + dy);
        match self {
            PathOp::Move(x, y) => PathOp::Move(x + dx, y + dy),
            PathOp::Line(x, y) => PathOp::Line(x + dx, y + dy),
            PathOp::Cubic(a, b, p) => PathOp::Cubic(at(a), at(b), at(p)),
            PathOp::Arc {
                cx,
                cy,
                r,
                start,
                sweep,
            } => PathOp::Arc {
                cx: cx + dx,
                cy: cy + dy,
                r,
                start,
                sweep,
            },
            PathOp::Close => PathOp::Close,
        }
    }

    /// The points that bound the step: its end points and control points,
    /// and for an arc its ends and every quarter turn it passes.
    fn extent(self) -> Vec<(f32, f32)> {
        match self {
            PathOp::Move(x, y) | PathOp::Line(x, y) => vec![(x, y)],
            PathOp::Cubic(a, b, p) => vec![a, b, p],
            PathOp::Arc {
                cx,
                cy,
                r,
                start,
                sweep,
            } => {
                let at = |deg: f32| {
                    let rad = deg.to_radians();
                    (cx + r * rad.cos(), cy + r * rad.sin())
                };
                let (lo, hi) = if sweep < 0.0 {
                    (start + sweep, start)
                } else {
                    (start, start + sweep)
                };
                let mut out = vec![at(lo), at(hi)];
                let mut quarter = (lo / 90.0).ceil() * 90.0;
                while quarter < hi && out.len() < 8 {
                    out.push(at(quarter));
                    quarter += 90.0;
                }
                out
            }
            PathOp::Close => Vec::new(),
        }
    }
}

/// The geometry of an item.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A rectangle with optionally rounded ends.
    Rect {
        /// Its box.
        rect: Rect,
        /// Corner radius.
        radius: f32,
        /// Which corners are rounded.
        corners: Corners,
    },
    /// A filled circle.
    Circle {
        /// Centre x.
        cx: f32,
        /// Centre y.
        cy: f32,
        /// Radius.
        r: f32,
    },
    /// A stroked polyline.
    Line {
        /// The points in order.
        points: Vec<(f32, f32)>,
        /// Stroke width.
        width: f32,
    },
    /// A stroked polyline in dashes `dash` long with `gap` between them,
    /// butt-ended, such as a target or a today rule.
    Dashed {
        /// The points in order.
        points: Vec<(f32, f32)>,
        /// Stroke width.
        width: f32,
        /// Length of each dash.
        dash: f32,
        /// Length of each gap.
        gap: f32,
    },
    /// A filled outline of straight edges, curves and arcs, such as a
    /// flow's ribbon or a donut's part.
    Path {
        /// The outline's steps in order; it starts with a move.
        ops: Vec<PathOp>,
    },
    /// A filled area from a polyline down to a baseline.
    Area {
        /// The top edge.
        points: Vec<(f32, f32)>,
        /// The baseline y.
        base: f32,
    },
    /// One line of text.
    Text {
        /// The text.
        text: String,
        /// Anchor x.
        x: f32,
        /// Baseline y.
        y: f32,
        /// How it is set.
        style: Style,
        /// How it hangs from x.
        anchor: Anchor,
    },
}

/// How a mark enters (playbook N1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grow {
    /// Shown with the card.
    Still,
    /// Grows vertically from the baseline at this y.
    FromY(f32),
    /// Grows horizontally from the baseline at this x.
    FromX(f32),
    /// Revealed left to right across the plot.
    Wipe,
    /// Fades in as the marks land.
    Fade,
}

/// One thing drawn on the card.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it is for.
    pub part: Part,
    /// Its geometry.
    pub shape: Shape,
    /// Its colour role.
    pub emphasis: Emphasis,
    /// Its colour, resolved from the theme.
    pub color: Rgba,
    /// How its body is drawn beyond its colour (ADR-256).
    pub finish: Finish,
    /// The row it draws, if any.
    pub datum: Option<usize>,
    /// Whether the intent's highlight names it.
    pub highlighted: bool,
    /// How it enters.
    pub grow: Grow,
    /// The hover text for a data mark.
    pub tip: Option<String>,
    /// Painted above every item that is not, without moving in the list,
    /// whose order decides which of two marks at one place is clicked.
    pub lifted: bool,
    /// The box hover and click find it by, where that is not the box drawn.
    pub reach: Option<Rect>,
    /// Its CSS blur radius, as a soft shadow's; none at 0.
    pub blur: f32,
}

impl Item {
    /// A static item with no datum.
    #[must_use]
    pub fn new(part: Part, shape: Shape, emphasis: Emphasis, color: Rgba) -> Self {
        Self {
            part,
            shape,
            emphasis,
            color,
            finish: Finish::Solid,
            datum: None,
            highlighted: false,
            grow: Grow::Still,
            tip: None,
            lifted: false,
            reach: None,
            blur: 0.0,
        }
    }

    /// The same item drawing row `row`, with hover text.
    #[must_use]
    pub fn datum(mut self, row: usize, tip: String) -> Self {
        self.datum = Some(row);
        self.tip = Some(tip);
        self
    }

    /// The same item, marked as named by the highlight.
    #[must_use]
    pub fn highlighted(mut self, on: bool) -> Self {
        self.highlighted = on;
        self
    }

    /// The same item with a finish.
    #[must_use]
    pub fn finish(mut self, finish: Finish) -> Self {
        self.finish = finish;
        self
    }

    /// The same item, painted above the rest.
    #[must_use]
    pub fn lifted(mut self, on: bool) -> Self {
        self.lifted = on;
        self
    }

    /// The same dot, found by hover and click as if its radius were `r`.
    #[must_use]
    pub fn reaching(mut self, r: f32) -> Self {
        if let Shape::Circle { cx, cy, r: drawn } = self.shape
            && drawn.to_bits() != r.to_bits()
        {
            self.reach = Some(Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r));
        }
        self
    }

    /// The same item blurred by a CSS blur radius `r`, as a soft shadow.
    #[must_use]
    pub fn blurred(mut self, r: f32) -> Self {
        self.blur = r;
        self
    }

    /// The same item with an entrance.
    #[must_use]
    pub fn grow(mut self, grow: Grow) -> Self {
        self.grow = grow;
        self
    }

    /// The text of a text item.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match &self.shape {
            Shape::Text { text, .. } => Some(text),
            _ => None,
        }
    }

    /// Moves the item by `dx`, `dy`.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        match &mut self.shape {
            Shape::Rect { rect, .. } => *rect = rect.with_offset((dx, dy)),
            Shape::Text { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Shape::Circle { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
            Shape::Line { points, .. } | Shape::Dashed { points, .. } => {
                for p in points {
                    p.0 += dx;
                    p.1 += dy;
                }
            }
            Shape::Path { ops } => {
                for op in ops {
                    *op = op.shifted(dx, dy);
                }
            }
            Shape::Area { points, base } => {
                for p in points {
                    p.0 += dx;
                    p.1 += dy;
                }
                *base += dy;
            }
        }
        match &mut self.grow {
            Grow::FromY(base) => *base += dy,
            Grow::FromX(base) => *base += dx,
            _ => {}
        }
    }

    /// The item's box, without stroke width or text extent.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        match &self.shape {
            Shape::Rect { rect, .. } => *rect,
            Shape::Circle { cx, cy, r } => Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r),
            Shape::Path { ops } => {
                let mut r = Rect::from_ltrb(f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (x, y) in ops.iter().flat_map(|op| op.extent()) {
                    r.left = r.left.min(x);
                    r.right = r.right.max(x);
                    r.top = r.top.min(y);
                    r.bottom = r.bottom.max(y);
                }
                r
            }
            Shape::Line { points, .. }
            | Shape::Dashed { points, .. }
            | Shape::Area { points, .. } => {
                let mut r = Rect::from_ltrb(f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (x, y) in points {
                    r.left = r.left.min(*x);
                    r.right = r.right.max(*x);
                    r.top = r.top.min(*y);
                    r.bottom = r.bottom.max(*y);
                }
                if let Shape::Area { base, .. } = &self.shape {
                    r.bottom = r.bottom.max(*base);
                }
                r
            }
            Shape::Text { x, y, style, .. } => Rect::from_ltrb(*x, y - style.size, *x, *y),
        }
    }
}

/// How a card met the height it was asked for ([`crate::Align::height`],
/// ADR-211).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The card is the height asked for, rounded as any card's height is.
    Met,
    /// The card is taller than asked: its plot is at the form's least, or
    /// the shortest the search found over a plot the form refuses (a note
    /// that no longer fits beside its mark). In that case a plot shorter
    /// than the refused one may still draw.
    Least,
    /// The card is shorter than asked: its plot is at the form's most, or
    /// the tallest the search found under a plot the form refuses. In that
    /// case a plot taller than the refused one may still draw, the card's
    /// own among them where it was asked to be shorter.
    Most,
}

/// A laid-out card.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// The form drawn.
    pub form: String,
    /// The theme.
    pub theme: Theme,
    /// Tile width, margins included.
    pub width: f32,
    /// Tile height, margins included.
    pub height: f32,
    /// The card's box inside the tile.
    pub card: Rect,
    /// Whether the card's box, border and shadow are drawn; the pane's
    /// heading is text alone ([`crate::Engine::pane_heading`]).
    pub boxed: bool,
    /// The plot area the marks sit in.
    pub plot: Rect,
    /// Whether the chart draws a y axis with tick labels.
    pub y_axis: bool,
    /// How the card met the height it was asked for; `None` when none was
    /// asked, and the card is the height its form draws.
    pub fit: Option<Fit>,
    /// Everything on the card. Of two items a hover or click finds equally,
    /// the list's order decides which it takes. The items that are not
    /// lifted are painted first and the lifted ones over them, each in the
    /// list's order ([`Item::lifted`]).
    pub items: Vec<Item>,
}

impl Scene {
    /// The data marks.
    pub fn marks(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.part == Part::Mark)
    }

    /// Items of one part.
    pub fn part(&self, part: Part) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.part == part)
    }
}

/// Several laid-out cards on one picture, such as a row of scorecards.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// Picture width in CSS pixels.
    pub width: f32,
    /// Picture height in CSS pixels.
    pub height: f32,
    /// The cards, each at its offset.
    pub tiles: Vec<Placed>,
}

/// One card on a [`Board`].
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The card.
    pub scene: Scene,
    /// Its left edge on the board, in CSS pixels.
    pub x: f32,
    /// Its top edge on the board, in CSS pixels.
    pub y: f32,
}
