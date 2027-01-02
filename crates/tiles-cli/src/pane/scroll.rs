//! Scrolling a dashboard taller than the pane: the page stands some rows
//! up from its top, every card and the heading move with it, and the
//! status line stays on the last row. Which rows of a card show, where a
//! pointer lands on the page, and how the terminal moves a picture it
//! already holds. Pure logic, no terminal.

use tiles_term::detect::Terminal;
use tiles_term::input::{Event, Key, MouseKind};
use tiles_term::kitty::Crop;

use super::board::{self, Slot};

/// Rows one wheel step moves a dashboard.
pub const WHEEL_ROWS: u16 = 3;

/// How far down its page a dashboard stands. It lives with what the pane
/// shows, so a new call shown in the pane starts at its top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Page {
    /// Rows of the page above the view.
    pub offset: u16,
    /// Whether it stands at its foot, its last row on the view's last,
    /// where a resize keeps it. A page at its foot that a resize shows
    /// whole is still at its foot once the view is shorter than it again.
    pub foot: bool,
}

impl Page {
    /// The furthest down a page `rows` tall stands in a view `view` rows
    /// tall: its last row on the view's last.
    #[must_use]
    pub fn most(rows: u16, view: u16) -> u16 {
        rows.saturating_sub(view)
    }

    /// Keeps the offset on the page after a resize, a page at its foot
    /// still at its foot. One the view holds whole stands at its top and
    /// stays at its foot, until a scroll says otherwise: a zoom out gives
    /// the window its new rows before its new cell size, and the page may
    /// fit between the two.
    pub fn clamp(&mut self, rows: u16, view: u16) {
        let most = Self::most(rows, view);
        self.offset = if self.foot {
            most
        } else {
            self.offset.min(most)
        };
        self.foot |= most > 0 && self.offset == most;
    }

    /// Moves `by` rows, down when positive, stopping at both ends; whether
    /// it moved.
    pub fn by(&mut self, by: isize, rows: u16, view: u16) -> bool {
        let most = i64::from(Self::most(rows, view));
        let by = i64::try_from(by).unwrap_or(if by < 0 { i64::MIN } else { i64::MAX });
        let next = i64::from(self.offset).saturating_add(by).clamp(0, most);
        let next = u16::try_from(next).unwrap_or(0);
        let moved = next != self.offset;
        self.offset = next;
        self.foot = most > 0 && i64::from(next) == most;
        moved
    }
}

/// The rows of a page that `slots` cover: down to the last one's foot.
#[must_use]
pub fn page_rows(slots: &[Slot]) -> u16 {
    slots
        .iter()
        .map(|s| s.at.1.saturating_add(s.cells.1))
        .max()
        .unwrap_or(0)
}

/// The part of a card the view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// The view row its first shown row lands on.
    pub row: u16,
    /// Its rows above the view, cut from its top.
    pub skip: u16,
    /// Its rows in the view.
    pub rows: u16,
}

/// The part shown of a card whose first row is `top` on the page and
/// which covers `rows` rows, at `offset`, in a view `view` rows tall;
/// `None` when no row of it is in the view.
#[must_use]
pub fn shown(top: u16, rows: u16, offset: u16, view: u16) -> Option<Shown> {
    let (top, foot) = (u32::from(top), u32::from(top) + u32::from(rows));
    let (first, last) = (u32::from(offset), u32::from(offset) + u32::from(view));
    let (from, to) = (top.max(first), foot.min(last));
    let at = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
    (from < to).then(|| Shown {
        row: at(from - first),
        skip: at(from - top),
        rows: at(to - from),
    })
}

/// The part of a card's picture, `size` pixels wide and tall, that shows
/// its rows `shown`, for cells `cell_height` pixels tall: the whole width,
/// from the first row in view, cut at the picture's foot; `None` when the
/// picture holds none of those rows.
#[must_use]
pub fn rect(shown: Shown, size: (u32, u32), cell_height: u16) -> Option<Crop> {
    let (width, height) = size;
    let ch = u32::from(cell_height);
    let top = u32::from(shown.skip) * ch;
    (top < height).then(|| Crop {
        x: 0,
        y: top,
        w: width,
        h: (u32::from(shown.rows) * ch).min(height - top),
    })
}

/// The part of a card's tile in view, in device pixels from the tile's
/// top: a tile `rows` tall standing `top` rows below the view's top
/// (above it when negative), in a view `view` rows tall of cells
/// `cell_height` pixels tall; `None` when none of it shows.
#[must_use]
pub fn band(top: i64, rows: u16, view: u16, cell_height: u16) -> Option<(i64, i64)> {
    let ch = i64::from(cell_height);
    let first = (-top).max(0);
    let last = (i64::from(view) - top).min(i64::from(rows));
    (first < last).then_some((first * ch, last * ch))
}

/// Where a tooltip `height` pixels tall, placed at `top` by the engine,
/// goes to show whole in its tile's `band` in view: where it is when it
/// fits there; else above the ring spanning `ring`, `gap` pixels clear of
/// it, or below it, inside the card's border spanning `inside`; else at
/// the foot of the band inside the border; else above or below the ring
/// in the band; else at the foot of the band, or at its top when taller
/// than the band. Pixels from the tile's top.
#[must_use]
pub fn tip_top(
    top: i64,
    height: i64,
    ring: (i64, i64),
    band: (i64, i64),
    inside: (i64, i64),
    gap: i64,
) -> i64 {
    first_whole(top, height, ring, (band, inside), gap, true)
        .unwrap_or((band.1 - height).max(band.0))
}

/// Where a tooltip goes on its tile, as [`tip_top`] places it, so it
/// moves with the page: where it is, else above the ring or below it
/// inside the card's border spanning `inside`, else at the border's foot
/// when the band reaches past it, else above or below the ring past the
/// border; `None` when it fits whole at none of them, where [`tip_top`]
/// holds it to the view's edge.
#[must_use]
pub fn tip_spot(
    top: i64,
    height: i64,
    ring: (i64, i64),
    band: (i64, i64),
    inside: (i64, i64),
    gap: i64,
) -> Option<i64> {
    first_whole(top, height, ring, (band, inside), gap, inside.1 < band.1)
}

/// The first of [`tip_top`]'s places where a tooltip `height` pixels tall
/// shows whole, the foot of the border's inside in view tried only when
/// `foot`.
fn first_whole(
    top: i64,
    height: i64,
    ring: (i64, i64),
    (band, inside): ((i64, i64), (i64, i64)),
    gap: i64,
    foot: bool,
) -> Option<i64> {
    let shown = (band.0.max(inside.0), band.1.min(inside.1));
    let near = [ring.0 - gap - height, ring.1 + gap];
    [(top, band)]
        .into_iter()
        .chain(near.map(|t| (t, shown)))
        .chain(foot.then_some((shown.1 - height, shown)))
        .chain(near.map(|t| (t, band)))
        .find(|&(t, span)| shows_whole(t, height, span))
        .map(|(t, _)| t)
}

/// Whether a tooltip `height` pixels tall at `top` shows whole in its
/// tile's `band` in view. Pixels from the tile's top.
#[must_use]
pub fn shows_whole(top: i64, height: i64, band: (i64, i64)) -> bool {
    top >= band.0 && top + height <= band.1
}

/// The slot under device pixel `x`, `y` of a view `view` rows tall at
/// `page`, and the pixel inside it; `None` on the status line under it.
#[must_use]
pub fn slot_at(
    slots: &[Slot],
    cell: (u16, u16),
    page: Page,
    view: u16,
    x: u32,
    y: u32,
) -> Option<(usize, (i32, i32))> {
    if y >= u32::from(view) * u32::from(cell.1) {
        return None;
    }
    board::slot_at(slots, cell, page.offset, x, y)
}

/// The slot and the hover target under device pixel `x`, `y`, as
/// [`slot_at`] finds the slot.
#[must_use]
pub fn hit(
    slots: &[Slot],
    cell: (u16, u16),
    page: Page,
    view: u16,
    x: u32,
    y: u32,
) -> Option<(usize, usize)> {
    slot_at(slots, cell, page, view, x, y)
        .and_then(|(s, (dx, dy))| board::hit_index(&slots[s].hits, dx, dy).map(|h| (s, h)))
}

/// The rows `event` scrolls a dashboard in a view `view` rows tall, down
/// when positive: three a wheel step, one an arrow, a view less one row a
/// page key; `None` for any other event.
#[must_use]
pub fn rows_of(event: &Event, view: u16) -> Option<isize> {
    let rows = |r: u16| isize::try_from(r).unwrap_or(isize::MAX);
    let (page, wheel) = (rows(view.saturating_sub(1).max(1)), rows(WHEEL_ROWS));
    match *event {
        Event::Mouse(m) => match m.kind {
            MouseKind::ScrollDown => Some(wheel),
            MouseKind::ScrollUp => Some(-wheel),
            _ => None,
        },
        Event::Key(Key::Down) => Some(1),
        Event::Key(Key::Up) => Some(-1),
        Event::Key(Key::PageDown) => Some(page),
        Event::Key(Key::PageUp) => Some(-page),
        _ => None,
    }
}

/// How a scroll shows a card moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    /// Each card's whole picture is sent once, and a scroll places part of
    /// it again with a kitty source rectangle: no pixels are sent again.
    Place,
    /// A scroll cuts each moved card's rows in view and sends them as a
    /// new picture, for a terminal not known to honour source rectangles.
    Recut,
}

impl Moves {
    /// How `terminal` is scrolled: by placing again in kitty and Ghostty,
    /// which honour a placement's source rectangle; by sending again
    /// anywhere else (Warp ignores it, ADR-004).
    #[must_use]
    pub fn of(terminal: Terminal) -> Self {
        match terminal {
            Terminal::Kitty | Terminal::Ghostty => Self::Place,
            _ => Self::Recut,
        }
    }
}

/// Whether `terminal` frees every picture left with no placement when it
/// is told to free one (`a=d,d=I`): kitty does (0.32.2), and Ghostty keeps
/// them (1.4.0). A terminal not known to keep them is taken to free them:
/// a picture sent again costs its bytes, and one placed after it is gone
/// shows nothing.
#[must_use]
pub fn frees_unplaced(terminal: Terminal) -> bool {
    terminal != Terminal::Ghostty
}

#[cfg(test)]
mod tests {
    use super::{Moves, Page, Shown, frees_unplaced, page_rows, rows_of, shown, slot_at};
    use tiles_term::detect::Terminal;
    use tiles_term::input::{Event, Key, Mouse, MouseKind};

    #[test]
    fn a_page_stops_at_both_ends() {
        let mut page = Page::default();
        assert!(!page.by(-5, 100, 40), "nothing above the top");
        assert!(page.by(25, 100, 40));
        assert_eq!(page.offset, 25);
        assert!(page.by(isize::MAX, 100, 40));
        assert_eq!(page.offset, 60, "the last row on the view's last");
        assert!(!page.by(1, 100, 40));
        assert!(page.by(isize::MIN, 100, 40));
        assert_eq!(page.offset, 0);
        // A page that fits never moves.
        assert!(!page.by(3, 30, 40));
        assert_eq!(Page::most(30, 40), 0);
    }

    #[test]
    fn a_resize_keeps_the_page_in_range() {
        let mut page = Page {
            offset: 60,
            foot: false,
        };
        page.clamp(100, 70);
        assert_eq!(page.offset, 30);
        page.clamp(100, 200);
        assert_eq!(page.offset, 0);
    }

    #[test]
    fn a_page_at_its_foot_stays_there_when_the_view_shrinks() {
        let mut page = Page::default();
        page.by(isize::MAX, 100, 40);
        assert_eq!((page.offset, page.foot), (60, true));
        page.clamp(100, 20);
        assert_eq!(page.offset, 80, "the last row on the view's last");
        page.clamp(100, 70);
        assert_eq!(page.offset, 30);
        // Off the foot, a shrink keeps the rows at the top of the view.
        page.by(-5, 100, 70);
        page.clamp(100, 20);
        assert_eq!((page.offset, page.foot), (25, false));
        // A page that fits stands at its top, and stays there.
        page.clamp(100, 200);
        page.clamp(100, 20);
        assert_eq!(page.offset, 0);
    }

    // A page at its foot that a resize shows whole, as a zoom out's new
    // rows may before its new cell size arrives, is at its foot again once
    // the view is shorter than it; a scroll in between ends that.
    #[test]
    fn a_page_at_its_foot_shown_whole_for_a_moment_returns_to_its_foot() {
        let mut page = Page::default();
        page.by(isize::MAX, 100, 40);
        page.clamp(100, 200);
        assert_eq!(page.offset, 0, "the whole page from its top");
        page.clamp(100, 40);
        assert_eq!((page.offset, page.foot), (60, true));
        page.clamp(100, 200);
        assert!(!page.by(isize::MIN, 100, 200), "nothing to scroll");
        page.clamp(100, 40);
        assert_eq!((page.offset, page.foot), (0, false));
    }

    #[test]
    fn a_card_shows_the_rows_in_view_cut_from_its_top() {
        // In view whole, cut at the foot, cut at the top, gone above and
        // below.
        assert_eq!(
            shown(10, 5, 0, 40),
            Some(Shown {
                row: 10,
                skip: 0,
                rows: 5
            })
        );
        assert_eq!(
            shown(38, 5, 0, 40),
            Some(Shown {
                row: 38,
                skip: 0,
                rows: 2
            })
        );
        assert_eq!(
            shown(10, 5, 12, 40),
            Some(Shown {
                row: 0,
                skip: 2,
                rows: 3
            })
        );
        assert_eq!(shown(10, 5, 15, 40), None);
        assert_eq!(shown(60, 5, 15, 40), None);
        assert_eq!(shown(55, 5, 15, 40), None);
        // Taller than the view: the view's rows of it.
        assert_eq!(
            shown(0, 200, 30, 40),
            Some(Shown {
                row: 0,
                skip: 30,
                rows: 40
            })
        );
        assert_eq!(shown(0, 0, 0, 40), None, "no rows, nothing shown");
        assert_eq!(
            shown(u16::MAX, u16::MAX, u16::MAX, u16::MAX).map(|s| s.row),
            Some(0)
        );
    }

    #[test]
    fn a_card_cut_from_its_top_shows_that_part_of_its_picture() {
        let shown = |skip, rows| Shown { row: 0, skip, rows };
        let crop = |y, h| Some(super::Crop { x: 0, y, w: 640, h });
        assert_eq!(super::rect(shown(0, 3), (640, 300), 32), crop(0, 96));
        assert_eq!(super::rect(shown(2, 3), (640, 300), 32), crop(64, 96));
        // Its last row is part of a cell: cut at the picture's foot.
        assert_eq!(super::rect(shown(8, 2), (640, 300), 32), crop(256, 44));
        assert_eq!(super::rect(shown(10, 1), (640, 300), 32), None);
    }

    #[test]
    fn a_tile_cut_by_the_view_shows_the_pixels_of_its_rows_in_view() {
        // Six rows of 32 px: in view whole, cut at the foot, cut at the
        // top, and out of view.
        assert_eq!(super::band(2, 6, 10, 32), Some((0, 192)));
        assert_eq!(super::band(7, 6, 10, 32), Some((0, 96)));
        assert_eq!(super::band(-4, 6, 10, 32), Some((128, 192)));
        assert_eq!(super::band(10, 6, 10, 32), None);
        assert_eq!(super::band(-6, 6, 10, 32), None);
    }

    #[test]
    fn a_tooltip_that_falls_out_of_view_goes_where_it_shows_whole() {
        let band = (0, 300);
        // Below the ring and in view: where the engine put it.
        assert_eq!(super::tip_top(200, 80, (100, 190), band, band, 8), 200);
        // Below the view's foot: above the ring.
        assert_eq!(super::tip_top(260, 80, (150, 250), band, band, 8), 62);
        // No room above, cut at the top: below the ring.
        assert_eq!(super::tip_top(-90, 80, (20, 100), (40, 300), band, 8), 108);
        // Room on neither side: at the band's foot, or its top.
        assert_eq!(super::tip_top(300, 80, (60, 290), band, band, 8), 220);
        assert_eq!(super::tip_top(300, 400, (60, 290), band, band, 8), 0);
        // Those two hold it to the view's edge, off any place on the tile.
        assert_eq!(
            super::tip_spot(260, 80, (150, 250), band, band, 8),
            Some(62)
        );
        assert_eq!(super::tip_spot(300, 80, (60, 290), band, band, 8), None);
        assert_eq!(super::tip_spot(300, 400, (60, 290), band, band, 8), None);
    }

    #[test]
    fn a_tooltip_on_a_card_cut_at_its_top_stays_inside_its_border() {
        // A tile 704 px tall cut 288 px from its top, its card's border
        // ending at 674 px, above the tile's margin.
        let (band, inside) = ((288, 704), (2, 674));
        // Below a tall column's ring: there when that stays inside the
        // border, else at the foot inside it, never in the margin.
        assert_eq!(super::tip_top(100, 80, (250, 580), band, inside, 8), 588);
        assert_eq!(super::tip_top(100, 80, (250, 600), band, inside, 8), 594);
        assert_eq!(
            super::tip_spot(100, 80, (250, 580), band, inside, 8),
            Some(588)
        );
        // Held at the band's foot: the foot of the border.
        assert_eq!(super::tip_top(100, 198, (140, 590), band, inside, 8), 476);
        // Too tall for the card's inside in view: the band as before.
        assert_eq!(super::tip_top(100, 400, (140, 590), band, inside, 8), 304);
        // After a scroll, no room by the ring inside the border: the
        // border's foot, which is in view and so moves with the page.
        assert_eq!(
            super::tip_spot(100, 80, (250, 600), band, inside, 8),
            Some(594)
        );
        // The border's foot out of view: nowhere, as a tooltip held to the
        // view's foot would not move with the page.
        assert_eq!(
            super::tip_spot(100, 80, (250, 610), (288, 690), (2, 700), 8),
            None
        );
    }

    #[test]
    fn keys_and_the_wheel_scroll_by_rows_and_pages() {
        let wheel = |kind| Event::Mouse(Mouse { kind, x: 0, y: 0 });
        assert_eq!(rows_of(&wheel(MouseKind::ScrollDown), 40), Some(3));
        assert_eq!(rows_of(&wheel(MouseKind::ScrollUp), 40), Some(-3));
        assert_eq!(rows_of(&wheel(MouseKind::Move { held: None }), 40), None);
        assert_eq!(rows_of(&wheel(MouseKind::Move { held: Some(0) }), 40), None);
        assert_eq!(rows_of(&Event::Key(Key::Left), 40), None);
        assert_eq!(rows_of(&Event::Key(Key::Right), 40), None);
        assert_eq!(rows_of(&Event::Key(Key::Down), 40), Some(1));
        assert_eq!(rows_of(&Event::Key(Key::Up), 40), Some(-1));
        assert_eq!(rows_of(&Event::Key(Key::PageDown), 40), Some(39));
        assert_eq!(rows_of(&Event::Key(Key::PageUp), 40), Some(-39));
        assert_eq!(rows_of(&Event::Key(Key::PageDown), 1), Some(1));
        assert_eq!(rows_of(&Event::Key(Key::Home), 40), None);
        assert_eq!(rows_of(&Event::Key(Key::Char('j')), 40), None);
    }

    #[test]
    fn kitty_and_ghostty_place_again_and_the_rest_send_again() {
        assert_eq!(Moves::of(Terminal::Kitty), Moves::Place);
        assert_eq!(Moves::of(Terminal::Ghostty), Moves::Place);
        for t in [
            Terminal::Warp,
            Terminal::Wezterm,
            Terminal::Iterm2,
            Terminal::Unknown,
        ] {
            assert_eq!(Moves::of(t), Moves::Recut, "{t:?}");
        }
    }

    #[test]
    fn only_ghostty_is_known_to_keep_a_picture_with_no_placement() {
        assert!(!frees_unplaced(Terminal::Ghostty));
        for t in [
            Terminal::Kitty,
            Terminal::Warp,
            Terminal::Wezterm,
            Terminal::Iterm2,
            Terminal::Unknown,
        ] {
            assert!(frees_unplaced(t), "{t:?}");
        }
    }

    #[test]
    fn the_status_line_is_no_card() {
        let slots = [super::Slot {
            intent: None,
            align: None,
            at: (0, 0),
            cells: (10, 50),
            scene: tiles_engine::Engine::new().unwrap().heading(
                "t",
                None,
                &tiles_engine::Options::default(),
            ),
            hits: Vec::new(),
            legend: Vec::new(),
        }];
        assert_eq!(page_rows(&slots), 50);
        let page = Page {
            offset: 5,
            foot: false,
        };
        // A view of 40 rows of 16 by 32 pixels: row 40 is the status line.
        assert_eq!(
            slot_at(&slots, (16, 32), page, 40, 5, 39 * 32 + 3),
            Some((0, (5, 44 * 32 + 3)))
        );
        assert_eq!(slot_at(&slots, (16, 32), page, 40, 5, 40 * 32), None);
    }
}
