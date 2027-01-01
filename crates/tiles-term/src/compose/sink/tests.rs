use super::placeholder::{FIRST_IMAGE, LAST_IMAGE, Placeholder};
use super::precut::{self, Precut};
use super::{Ids, MAX_PICTURE, make, make_for};
use crate::compose::facts::Facts;
use crate::compose::route::Sink;
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};
use crate::kitty;
use std::collections::BTreeSet;
use std::time::Duration;

const CARD: CardId = 0x0a_0b_0d;

/// The picture session 0's placeholder sink names [`CARD`] by: the first of
/// the session's run (ADR-130).
fn card_image() -> u32 {
    kitty::CardImages::new(0).id(&format!("{CARD:06x}"))
}

/// The colour cells name picture `id` by.
fn rgb(id: u32) -> Colour {
    let [_, r, g, b] = id.to_be_bytes();
    Colour::Rgb(r, g, b)
}

/// The first picture of its own session 0's placeholder sink sends.
fn entrance() -> u32 {
    super::session_start(0, FIRST_IMAGE, LAST_IMAGE)
}
const STEPS: u8 = 8;
/// The engine frames those steps are of: a blank first and a settled last
/// beside them.
const FRAMES: u8 = 10;

/// Pictures that name what they are of: `f<frame>r<first>n<count>`.
#[derive(Default)]
struct Fake {
    none: bool,
    /// The only frame there is a picture of.
    missing: Option<u8>,
    asked: usize,
}

impl Art for Fake {
    fn png(&mut self, _: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.asked += 1;
        if self.none || self.missing == Some(step) {
            return None;
        }
        Some(format!("f{step}r{first}n{count}").into_bytes())
    }

    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        (!self.none).then_some((10, 4))
    }
}

fn band(row: u16, step: u8) -> Band {
    Band {
        card: CARD,
        row,
        col: 2,
        rows: 4,
        cols: 10,
        first: 0,
        card_rows: 4,
        card_cols: 10,
        step,
        steps: 9,
        surround: Colour::Default,
    }
}

/// The settled card.
fn settled(row: u16) -> Band {
    band(row, 9)
}

fn prepare(sink: &mut dyn BandSink, art: &mut Fake) -> Vec<u8> {
    let mut out = Vec::new();
    sink.prepare(CARD, art, &mut out);
    out
}

/// A draw as the loop writes it: the pictures replaced whose time is up go
/// before it ([`BandSink::expired`]), and the terminal takes it in at once
/// ([`BandSink::landed`] at no later time than the draw's own).
fn draw(sink: &mut dyn BandSink, next: &[Band], art: &mut Fake) -> Vec<u8> {
    let mut first = Vec::new();
    sink.expired(&mut first);
    sink.draw(&[], next, art, &mut first);
    sink.landed(Duration::ZERO);
    first
}

/// [`draw`] at `ms` on the loop's clock.
fn draw_at(sink: &mut dyn BandSink, ms: u64, next: &[Band], art: &mut Fake) -> Vec<u8> {
    sink.at(Duration::from_millis(ms));
    draw(sink, next, art)
}

fn leave(sink: &mut dyn BandSink) -> Vec<u8> {
    let mut out = Vec::new();
    sink.leave(&mut out);
    out
}

/// The key `name` of every command of `bytes` that has it.
fn keys(bytes: &[u8], name: &str) -> Vec<String> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    text.split("\x1b_G")
        .skip(1)
        .filter_map(|c| {
            let head = c.split([';', '\x1b']).next()?;
            head.split(',')
                .find_map(|k| k.strip_prefix(&format!("{name}=")))
                .map(str::to_string)
        })
        .collect()
}

/// Image ids made and not yet deleted, over one session's bytes.
#[derive(Default)]
struct Alive(BTreeSet<String>);

impl Alive {
    fn read(&mut self, bytes: &[u8]) {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        for command in text.split("\x1b_G").skip(1) {
            let head = command.split([';', '\x1b']).next().unwrap();
            let Some(id) = head.split(',').find_map(|k| k.strip_prefix("i=")) else {
                continue;
            };
            if head.starts_with("a=d") {
                self.0.remove(id);
            } else {
                self.0.insert(id.to_string());
            }
        }
    }
}

#[test]
fn a_prepared_card_goes_up_whole_with_its_entrance_behind_it() {
    let mut sink = Placeholder::new(true, STEPS);
    let out = prepare(&mut sink, &mut Fake::default());
    let mut want = kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4);
    want.extend(kitty::transmit_png(entrance(), b"f1r0n4"));
    for n in 2..=8 {
        let png = format!("f{n}r0n4");
        want.extend(kitty::frame_png(entrance(), png.as_bytes(), 40));
    }
    want.extend(kitty::virtual_place(entrance(), 10, 4));
    assert_eq!(out, want);
}

#[test]
fn without_kittys_animation_each_step_is_a_picture_of_its_own() {
    let mut sink = Placeholder::new(false, STEPS);
    let out = prepare(&mut sink, &mut Fake::default());
    let mut want = kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4);
    for n in 1..=8u32 {
        let png = format!("f{n}r0n4");
        let id = entrance() + 2 * (n - 1);
        want.extend(kitty::virtual_png(id, png.as_bytes(), 10, 4));
    }
    assert_eq!(out, want);
}

#[test]
fn no_entrance_sends_the_card_alone() {
    let mut sink = Placeholder::new(true, 0);
    let out = prepare(&mut sink, &mut Fake::default());
    assert_eq!(
        out,
        kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4)
    );
    assert_eq!(sink.steps(), 0);
}

#[test]
fn an_entrance_with_a_frame_missing_is_not_sent_at_all() {
    let mut art = Fake {
        missing: Some(5),
        ..Fake::default()
    };
    let mut sink = Placeholder::new(false, STEPS);
    let out = prepare(&mut sink, &mut art);
    assert_eq!(
        out,
        kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4)
    );
    let (colour, _) = sink.cells(&band(3, 1), 0).unwrap();
    assert_eq!(colour, rgb(card_image()), "settled instead");
}

#[test]
fn a_bands_cells_name_the_picture_and_their_own_place() {
    let mut sink = Placeholder::new(true, STEPS);
    prepare(&mut sink, &mut Fake::default());
    let whole = kitty::placeholder_rows(card_image(), 10, 4);
    for row in 0..4u16 {
        let (colour, text) = sink.cells(&settled(3), row).unwrap();
        assert_eq!(colour, rgb(card_image()));
        let [_, r, g, b] = card_image().to_be_bytes();
        let want = whole[usize::from(row)]
            .trim_start_matches(&format!("\x1b[38;2;{r};{g};{b}m"))
            .trim_end_matches("\x1b[39m");
        assert_eq!(text, want);
    }
    assert_eq!(draw(&mut sink, &[settled(3)], &mut Fake::default()), [0; 0]);
}

#[test]
fn a_clipped_bands_cells_start_at_its_first_row_and_stop_at_its_width() {
    let mut sink = Placeholder::new(true, STEPS);
    prepare(&mut sink, &mut Fake::default());
    let cut = Band {
        first: 2,
        rows: 2,
        cols: 4,
        ..settled(0)
    };
    let (_, text) = sink.cells(&cut, 1).unwrap();
    let want: String = kitty::placeholder_rows(card_image(), 10, 4)[3]
        .chars()
        .skip_while(|c| *c != kitty::PLACEHOLDER)
        .take(12)
        .collect();
    assert_eq!(text, want);
    // A row past the card is blank, as wide as the band.
    assert_eq!(sink.cells(&cut, 9).unwrap().1, "    ");
}

#[test]
fn a_moved_band_costs_no_picture_byte() {
    let mut sink = Placeholder::new(true, STEPS);
    let mut art = Fake::default();
    prepare(&mut sink, &mut art);
    draw(&mut sink, &[settled(3)], &mut art);
    draw(&mut sink, &[settled(3)], &mut art);
    assert_eq!(draw(&mut sink, &[settled(9)], &mut art), [0; 0]);
}

#[test]
fn a_step_in_kitty_is_one_command_and_the_cells_stay() {
    let mut sink = Placeholder::new(true, STEPS);
    let mut art = Fake::default();
    prepare(&mut sink, &mut art);
    assert_eq!(
        draw(&mut sink, &[band(3, 1)], &mut art),
        [0; 0],
        "it shows frame 1"
    );
    let before = sink.cells(&band(3, 1), 0);
    assert_eq!(
        draw(&mut sink, &[band(3, 4)], &mut art),
        kitty::show_frame(entrance(), 4)
    );
    assert_eq!(draw(&mut sink, &[band(3, 4)], &mut art), [0; 0]);
    assert_eq!(sink.cells(&band(3, 4), 0), before);
    // Settled: the card's own picture, and the entrance goes a draw later.
    assert_eq!(draw(&mut sink, &[settled(3)], &mut art), [0; 0]);
    assert_eq!(
        draw(&mut sink, &[settled(3)], &mut art),
        kitty::delete(entrance())
    );
    assert_eq!(draw(&mut sink, &[settled(3)], &mut art), [0; 0]);
}

#[test]
fn a_step_in_ghostty_is_the_next_pictures_colour() {
    let mut sink = Placeholder::new(false, STEPS);
    let mut art = Fake::default();
    prepare(&mut sink, &mut art);
    for step in 1..=8u8 {
        let (colour, _) = sink.cells(&band(3, step), 0).unwrap();
        assert_eq!(colour, rgb(entrance() + 2 * u32::from(step - 1)));
        assert_eq!(draw(&mut sink, &[band(3, step)], &mut art), [0; 0]);
    }
    draw(&mut sink, &[settled(3)], &mut art);
    let gone = keys(&draw(&mut sink, &[settled(3)], &mut art), "i");
    assert_eq!(gone.len(), 8);
}

#[test]
fn a_settled_card_never_plays_its_entrance_again() {
    let mut sink = Placeholder::new(false, STEPS);
    let mut art = Fake::default();
    prepare(&mut sink, &mut art);
    draw(&mut sink, &[settled(3)], &mut art);
    let (colour, _) = sink.cells(&band(3, 2), 0).unwrap();
    assert_eq!(colour, rgb(card_image()));
}

#[test]
fn a_card_never_prepared_goes_up_settled_in_its_first_draw() {
    let mut sink = Placeholder::new(true, STEPS);
    let (colour, text) = sink.cells(&band(3, 1), 0).unwrap();
    assert_eq!(colour, rgb(card_image()));
    assert_eq!(text.chars().count(), 30);
    let out = draw(&mut sink, &[band(3, 1)], &mut Fake::default());
    assert_eq!(
        out,
        kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4)
    );
}

#[test]
fn a_card_with_no_picture_is_blank_and_asked_for_once() {
    let mut art = Fake {
        none: true,
        ..Fake::default()
    };
    let mut sink = Placeholder::new(true, STEPS);
    assert_eq!(draw(&mut sink, &[settled(3)], &mut art), [0; 0]);
    assert_eq!(sink.cells(&settled(3), 0), None);
    let asked = art.asked;
    draw(&mut sink, &[settled(4)], &mut art);
    assert_eq!(art.asked, asked);
    assert_eq!(leave(&mut sink), [0; 0]);
    // It is made later: prepare sends it.
    let late = prepare(&mut sink, &mut Fake::default());
    assert!(late.starts_with(&kitty::virtual_png_fitted(card_image(), b"f255r0n4", 10, 4)));
}

#[test]
fn a_card_drawn_anew_is_sent_again() {
    let mut sink = Placeholder::new(false, STEPS);
    let mut art = Fake::default();
    let mut alive = Alive::default();
    alive.read(&prepare(&mut sink, &mut art));
    alive.read(&prepare(&mut sink, &mut art));
    assert_eq!(alive.0.len(), 9, "the old entrance went");
    alive.read(&draw(&mut sink, &[settled(3)], &mut art));
    alive.read(&draw(&mut sink, &[settled(3)], &mut art));
    alive.read(&prepare(&mut sink, &mut art));
    assert_eq!(alive.0.len(), 2, "the one on screen stays until a frame");
    alive.read(&draw(&mut sink, &[settled(3)], &mut art));
    assert_eq!(alive.0.len(), 1, "a card that has shown gets no entrance");
    alive.read(&leave(&mut sink));
    assert_eq!(alive.0.len(), 0);
}

#[test]
fn a_band_of_another_width_fits_the_last_picture_to_it() {
    for which in [true, false] {
        let mut sink = Placeholder::new(which, 0);
        let mut art = Fake::default();
        prepare(&mut sink, &mut art);
        draw(&mut sink, &[settled(3)], &mut art);
        let at = |cols: u16| Band {
            cols,
            card_cols: cols,
            ..settled(3)
        };
        for cols in [8, 6, 9, 10] {
            let out = draw(&mut sink, &[at(cols)], &mut art);
            assert_eq!(out, kitty::virtual_fit(card_image(), cols, 4));
            assert!(out.len() < 60, "no picture byte");
            assert_eq!(draw(&mut sink, &[at(cols)], &mut art), [0; 0]);
            let (_, text) = sink.cells(&at(cols), 0).unwrap();
            let want: String = kitty::placeholder_rows(card_image(), cols, 4)[0]
                .chars()
                .skip_while(|c| *c != kitty::PLACEHOLDER)
                .take_while(|c| *c != '\x1b')
                .collect();
            assert_eq!(text, want);
        }
    }
}

#[test]
fn a_newer_picture_takes_the_old_ones_place_in_one_draw() {
    let mut sink = Placeholder::new(true, STEPS);
    let mut art = Fake::default();
    prepare(&mut sink, &mut art);
    draw(&mut sink, &[settled(3)], &mut art);
    draw(&mut sink, &[settled(3)], &mut art);
    let narrow = Band {
        cols: 8,
        card_cols: 8,
        ..settled(3)
    };
    draw(&mut sink, &[narrow], &mut art);
    // Sent, and nowhere placed: the cells on screen name the old one.
    let sent = prepare(&mut sink, &mut art);
    assert_eq!(keys(&sent, "a"), ["t"]);
    let id: u32 = keys(&sent, "i")[0].parse().unwrap();
    assert_ne!(id, card_image());
    // Drawn anew once more before a frame: the one between never shows.
    let again = prepare(&mut sink, &mut art);
    assert_eq!(keys(&again, "a"), ["d", "t"]);
    let last: u32 = keys(&again, "i")[1].parse().unwrap();
    assert_eq!(keys(&again, "i")[0], id.to_string());
    // A frame that does not show the card leaves both.
    assert_eq!(draw(&mut sink, &[], &mut art), [0; 0]);
    let [_, r, g, b] = last.to_be_bytes();
    assert_eq!(sink.cells(&narrow, 0).unwrap().0, Colour::Rgb(r, g, b));
    let out = draw(&mut sink, &[narrow], &mut art);
    let want = [kitty::virtual_fit(last, 8, 4), kitty::delete(card_image())].concat();
    assert_eq!(out, want);
    assert_eq!(draw(&mut sink, &[narrow], &mut art), [0; 0]);
    assert_eq!(leave(&mut sink), kitty::delete(last));
}

#[test]
fn an_entrance_of_another_width_is_settled() {
    let mut sink = Placeholder::new(true, STEPS);
    prepare(&mut sink, &mut Fake::default());
    let narrow = Band {
        cols: 8,
        card_cols: 8,
        ..band(3, 2)
    };
    let [_, r, g, b] = card_image().to_be_bytes();
    assert_eq!(sink.cells(&narrow, 0).unwrap().0, Colour::Rgb(r, g, b));
}

#[test]
fn a_card_that_cannot_be_drawn_again_before_it_shows_is_still_taken_away() {
    for which in [true, false] {
        let mut sink = Placeholder::new(which, STEPS);
        let mut alive = Alive::default();
        alive.read(&prepare(&mut sink, &mut Fake::default()));
        assert!(!alive.0.is_empty());
        let mut gone = Fake {
            none: true,
            ..Fake::default()
        };
        alive.read(&prepare(&mut sink, &mut gone));
        assert_eq!(alive.0.len(), 1, "the card that was sent, no entrance");
        // It is what a frame shows, and is asked for no more.
        assert!(sink.cells(&settled(3), 0).is_some());
        assert_eq!(draw(&mut sink, &[settled(3)], &mut gone), [0; 0]);
        // Drawn at last: it is there to be renewed.
        alive.read(&prepare(&mut sink, &mut Fake::default()));
        alive.read(&draw(&mut sink, &[settled(3)], &mut gone));
        assert_eq!(alive.0.len(), 1);
        alive.read(&leave(&mut sink));
        assert_eq!(alive.0.len(), 0, "nothing stays in the terminal");
    }
}

#[test]
fn a_cut_picture_goes_up_at_its_cell_under_an_id_of_the_sessions() {
    let mut sink = Precut::new(STEPS);
    let out = draw(&mut sink, &[settled(3)], &mut Fake::default());
    let id: u32 = keys(&out, "i")[0].parse().unwrap();
    assert!(id >= 0x0100_0000 && id.is_multiple_of(2));
    let mut want = b"\x1b[4;3H".to_vec();
    want.extend(kitty::show_png_over(id, b"f255r0n4", 10, 4, None, 1));
    assert_eq!(out, want);
    assert_eq!(draw(&mut sink, &[settled(3)], &mut Fake::default()), [0; 0]);
    assert_eq!(sink.cells(&settled(3), 0), None);
}

/// A card is never left over text that moved: a moved card whose picture
/// shows just what it showed goes up at its new cell under a new id in the
/// draw that moves its text, the picture it had sent again and never cut
/// again, and its old id goes in that update. Warp keeps the old copy of
/// a picture placed again (ADR-004).
#[test]
fn a_moved_cut_picture_goes_up_under_a_new_id_in_its_own_draw() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let first = keys(&draw_at(&mut sink, 1000, &[settled(3)], &mut art), "i")[0].clone();
    assert!(!sink.pending());
    let out = draw_at(&mut sink, 1100, &[settled(2)], &mut art);
    assert_eq!(keys(&out, "a"), ["T", "d"], "sent anew, the old one freed");
    let ids = keys(&out, "i");
    assert_ne!(ids[0], first, "a new id");
    assert_eq!(ids[1], first);
    assert_eq!(keys(&out, "z"), ["2"]);
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("\x1b[3;3H\x1b_Ga=T"),
        "at its new cell: {text:?}"
    );
    assert!(text.contains(&crate::b64::encode(b"f255r0n4")));
    assert!(!sink.pending(), "nothing waits");
    assert_eq!(art.asked, 1, "a moved card's picture is not cut again");
    // A slow terminal that takes the move in long after changes nothing.
    sink.at(Duration::from_millis(1200));
    let mut slow = Vec::new();
    sink.expired(&mut slow);
    sink.draw(&[], &[settled(1)], &mut art, &mut slow);
    sink.landed(Duration::from_millis(1450));
    assert_eq!(keys(&slow, "a"), ["T", "d"]);
    assert_eq!(keys(&slow, "i")[1], ids[0]);
}

/// A card redrawn where it stands with the same rows, as when the colour
/// behind it changes, goes up again under a new id over its copy, which
/// stays until the new one has been in the terminal a tick (ADR-122):
/// deleted in the same update, the card would show nowhere on Warp while
/// it decodes the new one, though nothing moved.
#[test]
fn a_card_redrawn_in_place_keeps_its_copy_under_it_a_tick() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let first = keys(&draw_at(&mut sink, 1000, &[settled(3)], &mut art), "i")[0].clone();
    let recoloured = Band {
        surround: Colour::Rgb(1, 2, 3),
        ..settled(3)
    };
    let out = draw_at(&mut sink, 1100, &[recoloured], &mut art);
    assert_eq!(keys(&out, "a"), ["T"], "the copy stays under it");
    assert_ne!(keys(&out, "i")[0], first, "a new id");
    assert!(sink.pending());
    assert_eq!(draw_at(&mut sink, 1149, &[recoloured], &mut art), [0; 0]);
    let next = draw_at(&mut sink, 1150, &[recoloured], &mut art);
    assert_eq!(next, kitty::delete(first.parse().unwrap()));
    assert!(!sink.pending());
}

/// A card cut shorter where it stands, as it leaves past the top edge, is
/// never in two pieces nor over text that moved: its shorter picture goes
/// up in the draw that cuts it, and the taller copy goes in that update.
/// Kept under the shorter one, its lower rows would show below it.
#[test]
fn a_card_cut_shorter_where_it_stands_replaces_its_copy_in_one_draw() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let first = keys(&draw_at(&mut sink, 1000, &[settled(0)], &mut art), "i")[0].clone();
    let short = Band {
        first: 2,
        rows: 2,
        ..settled(0)
    };
    let out = draw_at(&mut sink, 1100, &[short], &mut art);
    assert_eq!(
        keys(&out, "a"),
        ["T", "d"],
        "placed, the taller one deleted"
    );
    assert_eq!(keys(&out, "i")[1], first);
    assert!(!sink.pending());
}

/// A card scrolled under its own spot shows other card rows there: its
/// copy goes in the update that places the new rows, never kept under them
/// for a tick, where it would show rows that are no longer the card's
/// there until the terminal shows the new picture.
#[test]
fn a_card_scrolled_at_its_spot_keeps_no_rows_of_its_old_place_under_it() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let top = Band {
        rows: 3,
        ..settled(0)
    };
    let first = keys(&draw_at(&mut sink, 1000, &[top], &mut art), "i")[0].clone();
    let scrolled = Band { first: 1, ..top };
    let out = draw_at(&mut sink, 1100, &[scrolled], &mut art);
    assert_eq!(keys(&out, "a"), ["T", "d"]);
    assert_eq!(keys(&out, "i")[1], first);
    assert!(!sink.pending());
}

/// A card drawn in two bands changes both in one draw, the draw that moves
/// its text: each band goes up and its copy goes in that update. A band at
/// a time, or a copy kept, would show some of the card's rows twice, or
/// over text that moved. As `OpenCode` draws a card with its own lines
/// between, each band keeps the picture of its own cut while it moves.
#[test]
fn a_card_in_two_bands_changes_them_in_one_draw() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let first = keys(&draw_at(&mut sink, 1000, &[settled(0)], &mut art), "i")[0].clone();
    let top = Band {
        rows: 2,
        ..settled(0)
    };
    let rest = Band {
        row: 3,
        first: 2,
        rows: 2,
        ..settled(0)
    };
    let out = draw_at(&mut sink, 1100, &[top, rest], &mut art);
    assert_eq!(
        keys(&out, "a"),
        ["T", "T", "d"],
        "both placed, the copy deleted"
    );
    assert_eq!(keys(&out, "i")[2], first);
    assert!(!sink.pending());
    // Both bands moved down a row with their text, twice, a thread making
    // pictures: each goes up under a new id with the picture of its own
    // cut it had, never cut again nor owed, and both copies go in that
    // update.
    let asked = art.asked;
    sink.owing(true);
    let mut was: BTreeSet<String> = keys(&out, "i")[..2].iter().cloned().collect();
    for (ms, down) in [(1120, 1), (1140, 2)] {
        let moved = [
            Band {
                row: top.row + down,
                ..top
            },
            Band {
                row: rest.row + down,
                ..rest
            },
        ];
        let next = draw_at(&mut sink, ms, &moved, &mut art);
        let sent: Vec<(String, String)> =
            keys(&next, "a").into_iter().zip(keys(&next, "i")).collect();
        let of = |a: &str| -> BTreeSet<String> {
            sent.iter()
                .filter(|s| s.0 == a)
                .map(|s| s.1.clone())
                .collect()
        };
        assert_eq!(sent.len(), 4, "at {ms} ms: {sent:?}");
        assert_eq!(of("d"), was, "both copies freed at {ms} ms");
        let new = of("T");
        assert_eq!(new.len(), 2, "at {ms} ms: {sent:?}");
        assert!(new.is_disjoint(&was), "new ids at {ms} ms: {sent:?}");
        assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed at {ms} ms");
        assert!(!sink.pending());
        was = new;
    }
    assert_eq!(art.asked, asked, "each band's cut was cut once");
}

/// A card whose cut changes at every frame, as it moves past the screen's
/// edge, goes up with the cut each frame shows, in that frame, and its
/// copy goes in the same update: never a frame behind, where it stood.
#[test]
fn a_cut_that_changes_at_every_frame_goes_up_in_that_frame() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let first = keys(&draw_at(&mut sink, 1000, &[settled(3)], &mut art), "i")[0].clone();
    for (ms, rows) in [(1016, 3), (1032, 2), (1048, 1)] {
        let clipped = Band {
            first: 4 - rows,
            rows,
            ..settled(0)
        };
        let out = draw_at(&mut sink, ms, &[clipped], &mut art);
        assert_eq!(keys(&out, "a"), ["T", "d"], "at {ms} ms");
        assert_eq!(keys(&out, "r"), [rows.to_string()], "the rows it shows");
        assert!(String::from_utf8(out).unwrap().starts_with("\x1b[1;3H"));
    }
    let gone = keys(&draw_at(&mut sink, 1064, &[], &mut art), "i");
    assert_eq!(gone.len(), 1);
    assert_ne!(gone[0], first);
}

/// A card that moves and comes back keeps one picture in the terminal: at
/// each cell it goes up under a new id and the one before goes, and none
/// is cut again for the move.
#[test]
fn a_card_that_moves_and_comes_back_keeps_one_picture() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut alive = Alive::default();
    let out = draw_at(&mut sink, 1000, &[settled(10)], &mut art);
    alive.read(&out);
    let mut was = keys(&out, "i")[0].clone();
    for (ms, row) in [(1100, 12), (1120, 10), (1140, 11)] {
        let out = draw_at(&mut sink, ms, &[settled(row)], &mut art);
        alive.read(&out);
        assert_eq!(keys(&out, "a"), ["T", "d"], "at {ms} ms");
        let ids = keys(&out, "i");
        assert_ne!(ids[0], was);
        assert_eq!(ids[1], was);
        was.clone_from(&ids[0]);
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains(&format!("\x1b[{};3H", row + 1))
        );
    }
    assert_eq!(alive.0.len(), 1);
    assert_eq!(art.asked, 1);
    assert!(!sink.pending());
}

#[test]
fn a_scroll_every_frame_keeps_no_old_picture_past_its_tick() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut alive = Alive::default();
    for n in 0..40 {
        let row = u16::try_from(40 - n).unwrap();
        alive.read(&draw_at(&mut sink, 8 * n, &[settled(row)], &mut art));
        assert!(alive.0.len() <= 8, "{} up in frame {n}", alive.0.len());
    }
    alive.read(&draw_at(&mut sink, 8 * 39 + 50, &[settled(1)], &mut art));
    assert_eq!(alive.0.len(), 1);
}

#[test]
fn a_card_that_leaves_the_screen_goes_at_once() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let id = keys(&draw(&mut sink, &[settled(3)], &mut art), "i")[0].clone();
    assert_eq!(
        draw(&mut sink, &[], &mut art),
        kitty::delete(id.parse().unwrap())
    );
    assert!(!sink.pending());
}

#[test]
fn two_copies_of_a_card_each_keep_a_picture() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut alive = Alive::default();
    alive.read(&draw(&mut sink, &[settled(1), settled(10)], &mut art));
    assert_eq!(alive.0.len(), 2);
    let out = draw(&mut sink, &[settled(10)], &mut art);
    assert_eq!(keys(&out, "a"), ["d"], "the copy that stays is left alone");
}

#[test]
fn a_clipped_cut_picture_is_of_its_own_rows() {
    let mut sink = Precut::new(STEPS);
    let cut = Band {
        first: 1,
        rows: 3,
        ..settled(0)
    };
    let out = draw(&mut sink, &[cut], &mut Fake::default());
    let png = b"f255r1n3";
    let payload = crate::b64::encode(png);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains(&format!(",m=0;{payload}"))
    );
}

#[test]
fn a_cut_picture_steps_and_a_missing_step_is_settled() {
    let mut sink = Precut::new(STEPS);
    assert_eq!(sink.steps(), STEPS);
    let mut art = Fake {
        missing: Some(4),
        ..Fake::default()
    };
    let one = draw(&mut sink, &[band(3, 1)], &mut art);
    assert!(
        String::from_utf8(one)
            .unwrap()
            .contains(&crate::b64::encode(b"f1r0n4"))
    );
    let two = draw(&mut sink, &[band(3, 4)], &mut art);
    assert!(
        String::from_utf8(two)
            .unwrap()
            .contains(&crate::b64::encode(b"f255r0n4"))
    );
}

#[test]
fn a_cut_picture_with_no_art_is_asked_for_once_a_band() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake {
        none: true,
        ..Fake::default()
    };
    assert_eq!(draw(&mut sink, &[settled(3)], &mut art), [0; 0]);
    let asked = art.asked;
    assert_eq!(draw(&mut sink, &[settled(3)], &mut art), [0; 0]);
    assert_eq!(art.asked, asked);
    assert_eq!(leave(&mut sink), [0; 0]);
}

#[test]
fn after_a_reset_every_picture_goes_up_again_and_the_old_ones_go_later() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let old = keys(&draw_at(&mut sink, 0, &[settled(3)], &mut art), "i")[0].clone();
    // A reset an age later: the tick runs from the draw that puts the
    // pictures back, not from the reset before it.
    let mut out = Vec::new();
    sink.reset(&mut out);
    assert_eq!(out, [0; 0]);
    let out = draw_at(&mut sink, 9000, &[settled(3)], &mut art);
    assert_eq!(keys(&out, "a"), ["T"]);
    assert_eq!(draw_at(&mut sink, 9049, &[settled(3)], &mut art), [0; 0]);
    assert_eq!(
        draw_at(&mut sink, 9050, &[settled(3)], &mut art),
        kitty::delete(old.parse().unwrap())
    );
}

#[test]
fn a_cut_picture_drawn_anew_goes_up_again() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    draw(&mut sink, &[settled(3)], &mut art);
    assert_eq!(prepare(&mut sink, &mut art), [0; 0]);
    assert!(sink.pending());
    assert_eq!(keys(&draw(&mut sink, &[settled(3)], &mut art), "a"), ["T"]);
}

#[test]
fn two_sessions_number_their_pictures_apart() {
    let mut one = Precut::of_session(STEPS, 1);
    let mut two = Precut::of_session(STEPS, 2);
    let id = |s: &mut Precut| keys(&draw(s, &[settled(3)], &mut Fake::default()), "i")[0].clone();
    assert_ne!(id(&mut one), id(&mut two));
    // A session's run of ids, thousands long, never meets its neighbour's.
    let run = |session: u64| {
        let start = super::session_start(session, precut::FIRST_IMAGE, precut::LAST_IMAGE);
        let mut ids = Ids::new(start, precut::FIRST_IMAGE, precut::LAST_IMAGE);
        (0..5000).map(|_| ids.take()).collect::<BTreeSet<u32>>()
    };
    for session in 0..64 {
        assert!(run(session).is_disjoint(&run(session + 1)), "{session}");
    }
}

/// The highest picture id Konsole draws: it draws nothing under an id
/// above 2^31 - 1 (ADR-044).
const KONSOLE_LAST: u32 = 0x7fff_ffff;

#[test]
fn every_id_a_precut_session_can_take_is_one_konsole_draws() {
    // Where each session starts, read from the picture it sends.
    for session in (0..2048).chain([1 << 31, 1 << 63, u64::MAX - 1, u64::MAX]) {
        let mut sink = Precut::of_session(STEPS, session);
        for id in keys(&draw(&mut sink, &[settled(3)], &mut Fake::default()), "i") {
            let id: u32 = id.parse().unwrap();
            assert!(
                id <= KONSOLE_LAST,
                "session {session:#x} sent picture {id:#x}"
            );
        }
    }
    // A session's ids count up from there by 2 and wrap at the range's
    // last, never past it: both ends are even, so a run reaches the last
    // and wraps from it. Walked from an even id below the top, so an odd
    // last would be stepped over.
    assert!(precut::FIRST_IMAGE.is_multiple_of(2) && precut::LAST_IMAGE.is_multiple_of(2));
    let mut ids = Ids::new(
        (precut::LAST_IMAGE & !1) - 2,
        precut::FIRST_IMAGE,
        precut::LAST_IMAGE,
    );
    let walked: Vec<u32> = (0..3).map(|_| ids.take()).collect();
    assert!(walked.iter().all(|id| *id <= KONSOLE_LAST), "{walked:x?}");
    assert_eq!(walked[2], precut::FIRST_IMAGE, "{walked:x?}");
}

#[test]
fn a_precut_session_that_starts_at_the_top_wraps_to_the_first_id() {
    // The first two pictures of a session from each token: one starting at
    // the range's last wraps to its first (a bound set higher would step
    // past it), one starting two below steps up to the last (a bound set
    // lower would wrap early). Each token is splitmix64's finaliser
    // inverted at that start.
    for (session, want) in [
        (
            0xc3eb_f066_2191_22cf,
            [precut::LAST_IMAGE, precut::FIRST_IMAGE],
        ),
        (
            0x2ef4_deb6_1d08_4cc7,
            [precut::LAST_IMAGE - 2, precut::LAST_IMAGE],
        ),
    ] {
        let mut sink = Precut::of_session(STEPS, session);
        let mut ids: Vec<u32> = Vec::new();
        // Two cuts of the card, each a picture of its own.
        let clipped = Band {
            first: 1,
            rows: 3,
            ..settled(3)
        };
        for band in [settled(3), clipped] {
            let out = draw(&mut sink, &[band], &mut Fake::default());
            let sent = keys(&out, "a").into_iter().zip(keys(&out, "i"));
            ids.extend(
                sent.filter(|(a, _)| a == "T")
                    .map(|(_, i)| i.parse::<u32>().unwrap()),
            );
        }
        assert_eq!(ids, want, "{session:#x}: {ids:x?}");
    }
}

#[test]
fn after_leave_no_picture_of_any_sink_remains() {
    for which in [Sink::PlaceholderKitty, Sink::PlaceholderSteps, Sink::Precut] {
        let mut sink = make_for(which, FRAMES, 7, &Facts::default());
        let mut art = Fake::default();
        let mut alive = Alive::default();
        alive.read(&prepare(sink.as_mut(), &mut art));
        for bands in [
            vec![band(3, 1)],
            vec![band(3, 2), settled(12)],
            vec![settled(2), settled(11)],
            vec![settled(1)],
        ] {
            alive.read(&draw(sink.as_mut(), &bands, &mut art));
        }
        assert!(!alive.0.is_empty());
        alive.read(&leave(sink.as_mut()));
        assert_eq!(alive.0.len(), 0, "{}: {:?}", sink.name(), alive.0);
        assert_eq!(leave(sink.as_mut()), [0; 0], "once");
    }
}

#[test]
fn a_session_zero_sink_is_make() {
    let mut a = make(Sink::Precut, FRAMES, &Facts::default());
    let mut b = Precut::new(STEPS);
    let mut art = Fake::default();
    assert_eq!(
        draw(a.as_mut(), &[settled(3)], &mut art),
        draw(&mut b, &[settled(3)], &mut art)
    );
}

#[test]
fn ids_wrap_inside_their_range() {
    let mut ids = Ids::new(4, 2, 6);
    assert_eq!([ids.take(), ids.take(), ids.take()], [4, 6, 2]);
}

/// A settled picture with a real header, 100 by 40 pixels.
struct Sized;

impl Art for Sized {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&100u32.to_be_bytes());
        png.extend_from_slice(&40u32.to_be_bytes());
        Some(png)
    }

    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((10, 4))
    }
}

#[test]
fn a_band_narrower_than_its_card_shows_its_left_part() {
    let mut sink = Precut::new(STEPS);
    let narrow = Band {
        cols: 6,
        ..settled(0)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[narrow], &mut Sized, &mut out);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains(",c=6,r=4,z=1,x=0,y=0,w=60,h=40,")
    );
}

#[test]
fn a_sink_has_a_step_for_every_frame_but_the_blank_and_the_settled() {
    let steps = |which, frames| make(which, frames, &Facts::default()).steps();
    for which in [Sink::PlaceholderKitty, Sink::PlaceholderSteps] {
        assert_eq!(
            [10, 4, 3, 2, 1, 0].map(|f| steps(which, f)),
            [8, 2, 1, 0, 0, 0]
        );
    }
    assert_eq!(
        [10, 4, 2, 0].map(|f| steps(Sink::Precut, f)),
        [8, 2, 0, 0],
        "main's entrance on the cut-picture route too (ADR-030)"
    );
}

/// The cut-picture route's entrance as main plays it (ADR-030): its frames
/// go ahead without a place, each is placed over the whole card when its
/// time comes, once, over the one before, which goes a tick later.
#[test]
fn a_cut_pictures_entrance_goes_ahead_and_each_frame_is_placed_once() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let ahead = prepare(&mut sink, &mut art);
    assert_eq!(keys(&ahead, "a"), ["t"; 9], "sent, not placed");
    assert!(
        String::from_utf8(ahead.clone())
            .unwrap()
            .contains(&crate::b64::encode(b"f255r0n4")),
        "the settled card goes ahead with the frames"
    );
    let images = keys(&ahead, "i");
    assert!(
        String::from_utf8(ahead)
            .unwrap()
            .contains(&crate::b64::encode(b"f1r0n4")),
        "frame 1 first; frame 0 is never sent"
    );
    let one = draw_at(&mut sink, 0, &[band(3, 1)], &mut art);
    assert_eq!(keys(&one, "a"), ["p"]);
    assert_eq!(keys(&one, "i"), [images[0].clone()]);
    let two = draw_at(&mut sink, 50, &[band(3, 2)], &mut art);
    assert_eq!(keys(&two, "a"), ["p"], "placed, nothing sent");
    assert_eq!(keys(&two, "i"), [images[1].clone()]);
    // Frame 1 leaves the screen a tick after frame 2 is over it, and its
    // free waits while the entrance still has pictures sent ahead unplaced:
    // a free now would take them too.
    let next = draw_at(&mut sink, 100, &[band(3, 2)], &mut art);
    assert_eq!(keys(&next, "a"), ["d"]);
    assert_eq!(keys(&next, "d"), ["i"], "taken off the screen, not freed");
    assert_eq!(keys(&next, "i"), [images[0].clone()]);
    // Moved mid-entrance: frame 2 was placed, so it goes up with its rows
    // under a new id in the draw that moves its text, and frame 2 goes in
    // that update: never at two places, nor placed again. Frame 1 waits no
    // longer than the copy over it, and the free takes the frames sent
    // ahead: the reel is lost.
    let moved = draw_at(&mut sink, 120, &[band(5, 2)], &mut art);
    assert_eq!(keys(&moved, "a")[..2], ["T", "d"]);
    let new = keys(&moved, "i");
    assert!(!images.contains(&new[0]), "a new id: {new:?}");
    assert_eq!(new[1], images[1]);
    assert_eq!(new[2], images[0], "the covered frame freed with it");
    // The free that takes frame 2 loses the reel and frees its pictures sent
    // ahead by their ids: frames 3 to 8 and the settled card, unplaced.
    for at in [2, 3, 4, 5, 6, 7, 8] {
        assert!(new.contains(&images[at]), "{at} freed");
    }
    assert!(
        String::from_utf8(moved)
            .unwrap()
            .contains(&crate::b64::encode(b"f2r0n4"))
    );
    // A late tick skips to frame 5: the lost reel sends it and the settled
    // card again under new ids with `a=T`.
    let five = draw_at(&mut sink, 260, &[band(5, 5)], &mut art);
    assert_eq!(keys(&five, "a"), ["T"]);
    assert!(
        String::from_utf8(five)
            .unwrap()
            .contains(&crate::b64::encode(b"f5r0n4"))
    );
    let end = draw_at(&mut sink, 400, &[settled(5)], &mut art);
    let gone = keys(&end, "i");
    for at in [2, 3, 4, 5, 6, 7, 8] {
        assert!(!gone.contains(&images[at]), "{at} freed once");
    }
    // The lost reel holds nothing unplaced, so the copy frame 5 covers goes
    // before the frame, as any covered copy does.
    let actions = keys(&end, "a");
    assert_eq!(actions[..2], ["d", "T"], "the settled card sent again");
    assert_eq!(gone[0], new[0], "the moved frame 2 under frame 5");
    assert!(!actions.contains(&"p".to_string()));
    assert!(
        String::from_utf8(end)
            .unwrap()
            .contains(&crate::b64::encode(b"f255r0n4")),
        "the settled card sent again"
    );
}

#[test]
fn a_cut_picture_shown_before_its_entrance_went_ahead_shows_its_frame_cut() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let one = draw(&mut sink, &[band(3, 1)], &mut art);
    assert_eq!(keys(&one, "a"), ["T"]);
    // Drawn anew once shown: no entrance of the old picture goes ahead.
    assert_eq!(prepare(&mut sink, &mut art), [0; 0]);
}

#[test]
fn leaving_mid_entrance_deletes_every_frame_sent_ahead() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let images = keys(&prepare(&mut sink, &mut art), "i");
    let placed = keys(&draw_at(&mut sink, 0, &[band(3, 1)], &mut art), "i");
    let gone = keys(&leave(&mut sink), "i");
    for image in images.iter().chain(&placed) {
        assert!(gone.contains(image), "{image}");
    }
}

/// What kitty 0.32.2 shows of a sink's bytes: the pictures it holds by id,
/// and each placement's cell and stacking order. A placement of a picture
/// it does not hold shows nothing, a picture sent again under its id loses
/// its placements, and a free (`d=I`) frees every other picture with no
/// placement with it ([`kitty::delete`]), as kitty 0.32.2 does, unless
/// `by_id`; a `d=i` takes the picture's placements away and keeps it.
#[derive(Default)]
struct Kitty {
    /// A free frees only the picture it names, as a terminal on the same
    /// route may (Warp, Rex): nothing else goes with it. And `d=i` takes no
    /// placement away, as Warp's does not (ADR-237); what Rex's does is not
    /// recorded, so a test that names Rex here models Warp's `d=i`.
    by_id: bool,
    /// Row and column of the cursor, from 0.
    at: (u16, u16),
    /// Each picture held, by id: its PNG as base64.
    held: std::collections::BTreeMap<String, String>,
    /// Each placement: its image id, cell and stacking order.
    placed: Vec<(String, (u16, u16), i32)>,
}

impl Kitty {
    fn read(&mut self, bytes: &[u8]) {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let mut rest = text.as_str();
        while let Some(esc) = rest.find('\x1b') {
            rest = &rest[esc..];
            if let Some(body) = rest.strip_prefix("\x1b_G") {
                let end = body.find("\x1b\\").expect("a whole command");
                self.command(&body[..end]);
                rest = &body[end + 2..];
            } else if let Some(body) = rest.strip_prefix("\x1b[") {
                let end = body.find(|c: char| c.is_ascii_alphabetic()).unwrap();
                if body[end..].starts_with('H') {
                    let mut it = body[..end].split(';').map(|n| n.parse().unwrap_or(1));
                    let row: u16 = it.next().unwrap_or(1);
                    let col: u16 = it.next().unwrap_or(1);
                    self.at = (row - 1, col - 1);
                }
                rest = &body[end + 1..];
            } else {
                rest = &rest[1..];
            }
        }
    }

    fn command(&mut self, body: &str) {
        let (head, payload) = body.split_once(';').unwrap_or((body, ""));
        let key = |name: &str| {
            head.split(',')
                .find_map(|k| k.strip_prefix(&format!("{name}=")))
                .map(str::to_string)
        };
        let Some(id) = key("i") else {
            panic!("a command with no image id: {head}");
        };
        assert_ne!(key("m").as_deref(), Some("1"), "a picture in one chunk");
        match key("a").as_deref().unwrap_or("t") {
            "t" | "T" => {
                self.placed.retain(|p| p.0 != id);
                self.held.insert(id.clone(), payload.to_string());
                if key("a").as_deref() == Some("T") {
                    let z = key("z").map_or(0, |z| z.parse().unwrap());
                    self.placed.push((id, self.at, z));
                }
            }
            "p" if self.held.contains_key(&id) => {
                let z = key("z").map_or(0, |z| z.parse().unwrap());
                self.placed.push((id, self.at, z));
            }
            "p" => {}
            "d" if self.by_id && key("d").as_deref() == Some("i") => {}
            "d" => {
                self.placed.retain(|p| p.0 != id);
                if key("d").as_deref() == Some("I") && self.by_id {
                    self.held.remove(&id);
                } else if key("d").as_deref() == Some("I") {
                    let placed = &self.placed;
                    self.held.retain(|i, _| placed.iter().any(|p| p.0 == *i));
                }
            }
            other => panic!("an action not modelled: {other}"),
        }
    }

    /// The PNG of the topmost picture placed at `cell`, if any.
    fn shows(&self, cell: (u16, u16)) -> Option<Vec<u8>> {
        let top = self
            .placed
            .iter()
            .filter(|p| p.1 == cell)
            .max_by_key(|p| p.2)?;
        let png = self.held.get(&top.0)?;
        Some(png.as_bytes().to_vec())
    }

    /// How many placements stand at `cell`.
    fn placed_at(&self, cell: (u16, u16)) -> usize {
        self.placed.iter().filter(|p| p.1 == cell).count()
    }

    /// The ids of the pictures held with no placement.
    fn unplaced(&self) -> Vec<String> {
        let placed = |id: &String| self.placed.iter().any(|p| p.0 == *id);
        self.held.keys().filter(|id| !placed(id)).cloned().collect()
    }
}

/// kitty 0.32.2 frees every picture with no placement when it frees one
/// (`d=I`): an entrance's frames sent ahead and not placed yet go with the
/// first picture freed mid-entrance, a frame it covered or another card's
/// copy, and a frame merely placed after that shows nothing; seen live in
/// kitty, the card went blank mid-entrance until the block landed. Every
/// draw shows its own step's picture there, from the first frame to the
/// settled card, and the settled card stays.
#[test]
fn a_cut_pictures_entrance_shows_every_step_where_a_free_takes_pictures_not_placed() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut kitty = Kitty::default();
    // Another card on screen, which goes in the draw the entrance starts.
    let other = Band {
        card: 7,
        ..settled(20)
    };
    kitty.read(&draw_at(&mut sink, 0, &[other], &mut art));
    kitty.read(&prepare(&mut sink, &mut art));
    let mut ms = 100;
    for step in 1..=12u8 {
        let (shown, png) = match step {
            1..=8 => (band(3, step), format!("f{step}r0n4")),
            _ => (settled(3), "f255r0n4".to_string()),
        };
        // Two draws a step, so the copy each covers goes as it would.
        for _ in 0..2 {
            kitty.read(&draw_at(&mut sink, ms, &[shown], &mut art));
            assert_eq!(
                kitty.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(png.as_bytes()))),
                "step {step} at {ms} ms"
            );
            ms += 25;
        }
    }
    assert_eq!(kitty.placed.len(), 1, "the settled card alone");
}

/// An entrance's steps are drawn on a clear ground and faded (ADR-030), so
/// a covered step still placed under the next shows through it. Once the
/// copy over it has been in the terminal a tick, a covered step leaves the
/// screen (`d=i`) even while its free waits for the pictures sent ahead:
/// on kitty, at every draw the card's cell holds the current step and at
/// most one covered copy, and the settled card alone at the end.
#[test]
fn a_cut_pictures_entrance_leaves_no_covered_step_placed_once_its_tick_has_passed() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut kitty = Kitty::default();
    kitty.read(&prepare(&mut sink, &mut art));
    let mut ms = 100;
    for step in 1..=10u8 {
        let shown = match step {
            1..=8 => band(3, step),
            _ => settled(3),
        };
        for _ in 0..2 {
            kitty.read(&draw_at(&mut sink, ms, &[shown], &mut art));
            let placed = kitty.placed_at((3, 2));
            assert!(placed <= 2, "step {step} at {ms} ms: {placed} placed");
            ms += 25;
        }
    }
    assert_eq!(kitty.placed_at((3, 2)), 1, "the settled card alone");
}

/// The same where each step is a frame heavy enough to be kept until the
/// copies it replaces may go ([`BandSink::holds`]): the covered copies whose
/// tick has passed by then ([`BandSink::freed`]) are taken off the screen
/// before it (`d=i`), not freed, so on kitty the card's cell holds the
/// current step and at most one covered copy. On Warp, whose free frees
/// only the picture it names and whose `d=i` takes no placement away
/// (ADR-237), every covered step stays under the current one until the
/// entrance ends. Either way the settled card stands alone after.
#[test]
fn a_kept_entrance_frame_takes_covered_steps_off_the_screen_but_warp_keeps_them() {
    for by_id in [false, true] {
        let mut sink = Precut::new(STEPS);
        let mut art = Fake::default();
        let mut term = Kitty {
            by_id,
            ..Kitty::default()
        };
        term.read(&prepare(&mut sink, &mut art));
        let mut ms = 100;
        let mut freed = 0;
        for step in 1..=8u8 {
            // A frame made at `ms` and kept, as the pipe keeps a heavy one.
            let now = Duration::from_millis(ms);
            sink.at(now);
            let mut out = Vec::new();
            sink.expired(&mut out);
            let mut frame = Vec::new();
            sink.draw(&[], &[band(3, step)], &mut art, &mut frame);
            let until = sink.holds().filter(|t| *t > now).unwrap_or(now);
            sink.at(until);
            let mut gone = Vec::new();
            sink.freed(&mut gone);
            let at = format!("by_id {by_id}: step {step} at {ms} ms");
            if !gone.is_empty() {
                freed += 1;
                assert!(
                    keys(&gone, "d").iter().all(|d| d == "i"),
                    "{at}: taken off the screen, not freed"
                );
            }
            out.extend(gone);
            sink.expired(&mut out);
            out.extend(frame);
            sink.landed(until);
            term.read(&out);
            assert_eq!(
                term.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(format!("f{step}r0n4").as_bytes()))),
                "{at}"
            );
            let placed = term.placed_at((3, 2));
            if by_id {
                assert_eq!(placed, usize::from(step), "{at}: covered steps stay");
            } else {
                assert!(placed <= 2, "{at}: {placed} placed");
            }
            ms += 40;
        }
        assert!(
            freed > 0,
            "by_id {by_id}: a kept frame took a covered copy off"
        );
        for _ in 0..3 {
            term.read(&draw_at(&mut sink, ms, &[settled(3)], &mut art));
            ms += 40;
        }
        assert_eq!(
            term.shows((3, 2)).map(String::from_utf8),
            Some(Ok(crate::b64::encode(b"f255r0n4"))),
            "by_id {by_id}: settled"
        );
        assert_eq!(
            term.placed_at((3, 2)),
            1,
            "by_id {by_id}: the settled card alone"
        );
    }
}

/// Another card's copy forced off mid-entrance frees every picture sent
/// ahead and not placed, so each later step and the settled card are sent
/// again under new ids and still show at the entrance's cell.
#[test]
fn a_forced_free_mid_entrance_sends_the_rest_again() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut kitty = Kitty::default();
    let other = Band {
        card: 7,
        ..settled(20)
    };
    kitty.read(&draw_at(&mut sink, 0, &[other], &mut art));
    kitty.read(&prepare(&mut sink, &mut art));
    let mut ms = 100;
    for step in 1..=3u8 {
        for _ in 0..2 {
            kitty.read(&draw_at(&mut sink, ms, &[other, band(3, step)], &mut art));
            assert_eq!(
                kitty.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(format!("f{step}r0n4").as_bytes()))),
                "step {step} at {ms} ms"
            );
            ms += 25;
        }
    }
    // The other card moves after step 3 is placed: its old copy goes now.
    let moved = Band { row: 21, ..other };
    kitty.read(&draw_at(&mut sink, ms, &[moved, band(3, 3)], &mut art));
    ms += 25;
    assert_eq!(kitty.shows((20, 2)), None, "nothing left at its old cell");
    for step in 4..=8u8 {
        for _ in 0..2 {
            kitty.read(&draw_at(&mut sink, ms, &[moved, band(3, step)], &mut art));
            assert_eq!(
                kitty.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(format!("f{step}r0n4").as_bytes()))),
                "step {step} at {ms} ms"
            );
            ms += 25;
        }
    }
    for _ in 0..2 {
        kitty.read(&draw_at(&mut sink, ms, &[moved, settled(3)], &mut art));
        assert_eq!(
            kitty.shows((3, 2)).map(String::from_utf8),
            Some(Ok(crate::b64::encode(b"f255r0n4"))),
            "settled card at {ms} ms"
        );
        ms += 25;
    }
    assert_eq!(kitty.shows((20, 2)), None);
}

/// On a terminal whose free frees only the picture it names (Warp, Rex), a
/// forced free mid-entrance still leaves none of the pictures sent ahead:
/// the reel's frames not placed and its settled card, sent again under new
/// ids, are freed by their own ids, so no full-card picture is kept for the
/// session. Every step still shows. Its `d=i` is Warp's, which takes no
/// placement away (ADR-237); Rex's is not recorded.
#[test]
fn a_forced_free_mid_entrance_frees_the_pictures_sent_ahead_by_their_ids() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut term = Kitty {
        by_id: true,
        ..Kitty::default()
    };
    let other = Band {
        card: 7,
        ..settled(20)
    };
    term.read(&draw_at(&mut sink, 0, &[other], &mut art));
    term.read(&prepare(&mut sink, &mut art));
    let mut ms = 100;
    for step in 1..=3u8 {
        for _ in 0..2 {
            term.read(&draw_at(&mut sink, ms, &[other, band(3, step)], &mut art));
            ms += 25;
        }
    }
    // The other card moves after step 3 is placed: a forced free.
    let moved = Band { row: 21, ..other };
    term.read(&draw_at(&mut sink, ms, &[moved, band(3, 3)], &mut art));
    ms += 25;
    for step in 4..=8u8 {
        for _ in 0..2 {
            term.read(&draw_at(&mut sink, ms, &[moved, band(3, step)], &mut art));
            assert_eq!(
                term.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(format!("f{step}r0n4").as_bytes()))),
                "step {step} at {ms} ms"
            );
            ms += 25;
        }
    }
    for _ in 0..3 {
        term.read(&draw_at(&mut sink, ms, &[moved, settled(3)], &mut art));
        ms += 25;
    }
    assert_eq!(
        term.shows((3, 2)).map(String::from_utf8),
        Some(Ok(crate::b64::encode(b"f255r0n4")))
    );
    assert_eq!(
        term.unplaced(),
        Vec::<String>::new(),
        "nothing kept unplaced"
    );
    assert_eq!(term.placed.len(), 2, "the moved card and the settled one");
}

/// A card prepared whose block never comes (the turn ended without it, or
/// was interrupted) holds no free back: another card's copy covered where
/// it stands goes a tick after the copy over it, as with nothing prepared.
/// Shown after all, its entrance still plays every step, sent again, where
/// a free takes the pictures not placed, and none of its pictures sent
/// ahead stays once it has settled.
#[test]
fn a_card_prepared_and_never_shown_holds_no_covered_copy_back() {
    for by_id in [false, true] {
        let mut sink = Precut::new(STEPS);
        let mut art = Fake::default();
        let mut term = Kitty {
            by_id,
            ..Kitty::default()
        };
        let other = Band {
            card: 7,
            ..settled(20)
        };
        let drawn = draw_at(&mut sink, 1000, &[other], &mut art);
        let first = keys(&drawn, "i")[0].clone();
        term.read(&drawn);
        term.read(&prepare(&mut sink, &mut art));
        let recoloured = Band {
            surround: Colour::Rgb(1, 2, 3),
            ..other
        };
        term.read(&draw_at(&mut sink, 1100, &[recoloured], &mut art));
        let next = draw_at(&mut sink, 1150, &[recoloured], &mut art);
        term.read(&next);
        assert!(keys(&next, "i").contains(&first), "by_id {by_id}: freed");
        assert!(!sink.pending(), "by_id {by_id}: nothing waits");
        let mut ms = 1200;
        for step in 1..=9u8 {
            let (shown, png) = match step {
                1..=8 => (band(3, step), format!("f{step}r0n4")),
                _ => (settled(3), "f255r0n4".to_string()),
            };
            for _ in 0..2 {
                term.read(&draw_at(&mut sink, ms, &[recoloured, shown], &mut art));
                assert_eq!(
                    term.shows((3, 2)).map(String::from_utf8),
                    Some(Ok(crate::b64::encode(png.as_bytes()))),
                    "by_id {by_id}: step {step} at {ms} ms"
                );
                ms += 25;
            }
        }
        assert_eq!(term.unplaced(), Vec::<String>::new(), "by_id {by_id}");
    }
}

/// A card's pictures sent ahead wait in the pipe's queue while a replaced
/// copy waits to go ([`BandSink::going`]), so the free that takes that copy
/// can come before them. A terminal whose free frees only the id it names
/// then holds them once they come: they are freed by their ids when the
/// card's entrance ends, never before the terminal has them.
#[test]
fn pictures_sent_ahead_after_the_free_that_lost_them_are_freed_when_the_entrance_ends() {
    let mut sink = Precut::new(STEPS);
    let mut art = Fake::default();
    let mut term = Kitty {
        by_id: true,
        ..Kitty::default()
    };
    let other = Band {
        card: 7,
        ..settled(20)
    };
    term.read(&draw_at(&mut sink, 1000, &[other], &mut art));
    let recoloured = Band {
        surround: Colour::Rgb(1, 2, 3),
        ..other
    };
    term.read(&draw_at(&mut sink, 1100, &[recoloured], &mut art));
    // Prepared while the copy it replaced waits: its pictures stay queued.
    let queued = prepare(&mut sink, &mut art);
    term.read(&draw_at(&mut sink, 1150, &[recoloured], &mut art));
    term.read(&queued);
    let mut ms = 1200;
    for step in 1..=9u8 {
        let (shown, png) = match step {
            1..=8 => (band(3, step), format!("f{step}r0n4")),
            _ => (settled(3), "f255r0n4".to_string()),
        };
        for _ in 0..2 {
            term.read(&draw_at(&mut sink, ms, &[recoloured, shown], &mut art));
            assert_eq!(
                term.shows((3, 2)).map(String::from_utf8),
                Some(Ok(crate::b64::encode(png.as_bytes()))),
                "step {step} at {ms} ms"
            );
            ms += 25;
        }
    }
    assert_eq!(
        term.unplaced(),
        Vec::<String>::new(),
        "nothing kept unplaced"
    );
}

/// A card whose picture is `0` bytes long.
struct Big(usize);

impl Art for Big {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![0; self.0])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((10, 4))
    }
}

#[test]
fn a_picture_too_big_to_send_between_two_keys_is_not_sent() {
    for which in [Sink::PlaceholderKitty, Sink::PlaceholderSteps, Sink::Precut] {
        for (size, sent) in [
            (MAX_PICTURE + 1, false),
            (16 << 20, false),
            (MAX_PICTURE, true),
        ] {
            let mut sink = make(which, 10, &Facts::default());
            let mut out = Vec::new();
            sink.prepare(CARD, &mut Big(size), &mut out);
            sink.draw(&[], &[settled(3)], &mut Big(size), &mut out);
            assert_eq!(
                out.len() > MAX_PICTURE,
                sent,
                "{which:?} {size}: {}",
                out.len()
            );
            // No picture: no cell names one.
            let shows = sink.cells(&settled(3), 0).is_some();
            assert!(which == Sink::Precut || shows == sent, "{which:?} {size}");
            let mut left = Vec::new();
            sink.leave(&mut left);
            assert!(sent || left.is_empty(), "{which:?} {size}");
        }
        // A newer picture that is too big leaves the one on screen.
        let mut sink = make(which, 10, &Facts::default());
        let mut out = Vec::new();
        sink.prepare(CARD, &mut Big(1000), &mut out);
        sink.draw(&[], &[settled(3)], &mut Big(1000), &mut out);
        out.clear();
        sink.prepare(CARD, &mut Big(16 << 20), &mut out);
        assert!(out.len() < 4096, "{which:?}: {}", out.len());
        assert!(which == Sink::Precut || sink.cells(&settled(3), 0).is_some());
    }
}

#[test]
fn a_card_renewed_before_its_entrance_was_taken_away_takes_it_away_once() {
    let mut sink = Placeholder::new(true, STEPS);
    let mut art = Fake::default();
    let mut alive = Alive::default();
    alive.read(&prepare(&mut sink, &mut art));
    // Shown in its entrance, and not yet settled.
    alive.read(&draw(&mut sink, &[band(3, 2)], &mut art));
    assert_eq!(alive.0.len(), 2, "the card and its entrance");
    alive.read(&prepare(&mut sink, &mut art));
    assert_eq!(alive.0.len(), 2, "the card and the newer one");
    // The old entrance is of the old card: no cell names it any more.
    let [_, r, g, b] = entrance().to_be_bytes();
    assert_ne!(sink.cells(&band(3, 2), 0).unwrap().0, Colour::Rgb(r, g, b));
    alive.read(&draw(&mut sink, &[band(3, 2)], &mut art));
    assert_eq!(alive.0.len(), 1);
    let last = leave(&mut sink);
    assert_eq!(keys(&last, "a"), ["d"], "each picture is deleted once");
}

/// Pictures that differ from one drawing to the next.
struct Redrawn(u8, usize);

impl Art for Redrawn {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.1 += 1;
        Some(vec![self.0; 40])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((10, 4))
    }
}

#[test]
fn a_cut_picture_drawn_anew_is_the_new_one_and_one_off_screen_is_not_kept() {
    let mut sink = Precut::new(0);
    let show = |sink: &mut Precut, next: &[Band], art: &mut Redrawn| {
        let mut out = Vec::new();
        sink.draw(&[], next, art, &mut out);
        out
    };
    let mut art = Redrawn(1, 0);
    let first = show(&mut sink, &[settled(3)], &mut art);
    art.0 = 2;
    sink.prepare(CARD, &mut art, &mut Vec::new());
    let second = show(&mut sink, &[settled(3)], &mut art);
    let payload = |b: &[u8]| {
        let text = String::from_utf8(b.to_vec()).unwrap();
        let body = text.split(';').nth(1).unwrap();
        body.split('\x1b').next().unwrap().to_string()
    };
    let at = |b: &[u8]| b.windows(2).position(|w| w == b"\x1b_").unwrap();
    assert_ne!(
        payload(&first[at(&first)..]),
        payload(&second[at(&second)..])
    );
    // Off the screen its bytes are dropped, and asked for when it is back.
    let asked = art.1;
    show(&mut sink, &[], &mut art);
    show(&mut sink, &[settled(3)], &mut art);
    assert_eq!(art.1, asked + 1);
}

/// A frame's cells can name a card before the draw that sends it: the
/// picture they name is the one that draw then sends, and two cards are
/// two pictures, even where kitty's folded id made them one.
#[test]
fn the_cells_of_a_card_not_yet_sent_name_the_picture_its_draw_sends() {
    let mut sink = Placeholder::of_session(true, 0, 41);
    let mut art = Fake::default();
    let other = Band {
        card: CARD ^ 1,
        ..settled(8)
    };
    let named = [settled(3), other].map(|b| sink.cells(&b, 0).unwrap().0);
    assert_ne!(named[0], named[1]);
    let out = draw(&mut sink, &[settled(3), other], &mut art);
    let sent: Vec<Colour> = keys(&out, "i")
        .iter()
        .map(|i| {
            let [_, r, g, b] = i.parse::<u32>().unwrap().to_be_bytes();
            Colour::Rgb(r, g, b)
        })
        .collect();
    assert_eq!(sent, named);
}
