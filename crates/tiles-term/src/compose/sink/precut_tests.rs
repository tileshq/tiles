//! The bounds of the pictures the cut-picture sink has made away from the
//! loop (ADR-199): one band ahead a card not shown yet, a few such cards,
//! a card's own dropped with the card, none past the bytes held. And that
//! no frame leaves a card over text that moved on a terminal that keeps
//! the old copy of a picture placed again, as Warp does (ADR-237).

use std::collections::BTreeMap;
use std::time::Duration;

use proptest::prelude::*;

use super::{MOST_BYTES, MOST_UNSHOWN, Precut};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};

/// Cards of 40 columns by 9 rows whose pictures are `size` bytes.
struct Cards {
    size: usize,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let mut png = format!("{card}:{step}:{first}+{count}").into_bytes();
        png.resize(self.size.max(png.len()), b'.');
        Some(png)
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((40, 9))
    }
}

/// Card `card`'s settled band from its second row, at screen row 3.
fn band(card: CardId) -> Band {
    Band {
        card,
        row: 3,
        col: 0,
        rows: 8,
        cols: 40,
        first: 1,
        card_rows: 9,
        card_cols: 40,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    }
}

/// A sink with no entrance, a thread making its pictures.
fn sink() -> Precut {
    let mut sink = Precut::new(0);
    sink.owing(true);
    sink
}

/// A 24-byte PNG header naming a `cols` by `count` picture, 10 pixels a
/// column and 20 a card row.
fn png_header(cols: u16, count: u16) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&(u32::from(cols) * 10).to_be_bytes());
    png.extend_from_slice(&(u32::from(count) * 20).to_be_bytes());
    png
}

/// Cards of 40 columns by 9 rows whose pictures have a PNG header naming
/// their size before the text that names what they show.
#[derive(Default)]
struct PngCards {
    /// The step, first row and count of each picture asked for.
    calls: Vec<(u8, u16, u16)>,
}

impl Art for PngCards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.calls.push((step, first, count));
        let mut png = png_header(40, count);
        png.extend(format!("{card}:{step}:{first}+{count}").into_bytes());
        Some(png)
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((40, 9))
    }
}

/// Makes every picture the sink names, as the maker would.
fn make_all<A: Art>(sink: &mut Precut, art: &mut A) {
    while sink.making().is_some() {
        if let Some((key, work)) = sink.ahead(art, Colour::Default) {
            sink.made(key, work());
        }
    }
}

#[test]
fn a_card_not_shown_has_its_second_row_band_made_ahead_and_only_the_newest_cards_do() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    for card in 1..=6 {
        sink.prepare(card, &mut art, &mut Vec::new());
    }
    make_all(&mut sink, &mut art);
    let held: Vec<CardId> = sink.made.keys().copied().collect();
    assert_eq!(held.len(), MOST_UNSHOWN);
    assert_eq!(held, [3, 4, 5, 6], "the newest");
    for made in sink.made.values() {
        assert_eq!(made.len(), 1, "one band a card");
        assert_eq!(made[0].0, (u8::MAX, 1, 8), "its second-row band");
    }
}

/// A card no longer among the newest not shown lets its entrance go too:
/// its pictures sent ahead are freed and its PNGs are not kept.
#[test]
fn a_card_past_the_newest_not_shown_lets_its_entrance_go() {
    let mut art = Cards { size: 10 };
    let mut sink = Precut::new(3);
    let mut sent = Vec::new();
    for card in 1..=4 {
        sink.prepare(card, &mut art, &mut sent);
    }
    let ids = |bytes: &[u8]| -> Vec<String> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        text.split("a=t,")
            .skip(1)
            .filter_map(|c| c.split(',').find_map(|k| k.strip_prefix("i=")))
            .map(str::to_string)
            .collect()
    };
    let first = ids(&sent)[..4].to_vec();
    let mut out = Vec::new();
    sink.prepare(5, &mut art, &mut out);
    let out = String::from_utf8_lossy(&out).into_owned();
    for id in &first {
        assert!(
            out.contains(&format!("a=d,d=I,q=2,i={id}\x1b")),
            "{id} freed"
        );
    }
    let cards: Vec<CardId> = sink.reels.keys().copied().collect();
    assert_eq!(cards, [2, 3, 4, 5], "the newest");
    assert!(!sink.reels[&5].lost, "the newest keeps what it sent ahead");
}

#[test]
fn a_cards_pictures_made_away_go_with_the_card() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    sink.prepare(7, &mut art, &mut Vec::new());
    make_all(&mut sink, &mut art);
    let mut out = Vec::new();
    sink.draw(&[], &[band(7)], &mut art, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("a=T"), "placed");
    sink.draw(&[band(7)], &[], &mut art, &mut out);
    assert!(sink.made.is_empty() && sink.ahead.is_empty() && sink.unshown.is_empty());
}

#[test]
fn nothing_is_made_ahead_without_a_thread_to_make_it() {
    let mut art = Cards { size: 10 };
    let mut sink = Precut::new(0);
    sink.prepare(7, &mut art, &mut Vec::new());
    assert_eq!(sink.making(), None);
    assert!(sink.ahead(&mut art, Colour::Default).is_none());
    let mut out = Vec::new();
    sink.draw(&[], &[band(7)], &mut art, &mut out);
    assert!(
        String::from_utf8_lossy(&out).contains("a=T"),
        "made in its frame"
    );
    assert_eq!(sink.owed(), Vec::<CardId>::new());
}

#[test]
fn a_picture_made_of_a_card_drawn_anew_since_is_not_kept() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    sink.prepare(7, &mut art, &mut Vec::new());
    let (key, work) = sink.ahead(&mut art, Colour::Default).expect("its band");
    sink.prepare(7, &mut art, &mut Vec::new());
    assert!(!sink.made(key, work()));
    assert!(sink.made.is_empty(), "of the card as it was");
    assert_eq!(sink.making(), Some(true), "made again");
}

#[test]
fn none_is_made_ahead_past_the_bytes_held() {
    // Pictures as large as any is sent: four hold the bytes.
    let mut art = Cards {
        size: super::MAX_PICTURE,
    };
    let mut sink = Precut::new(8);
    sink.owing(true);
    sink.prepare(7, &mut art, &mut Vec::new());
    make_all(&mut sink, &mut art);
    // Its entrance's first step shows: the eight after it are to come.
    let first = Band {
        steps: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[first], &mut art, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("a=T"), "made ahead");
    make_all(&mut sink, &mut art);
    let held = |sink: &Precut| sink.made.values().flatten().count();
    assert_eq!(held(&sink), MOST_BYTES / super::MAX_PICTURE, "until full");
    assert_eq!(sink.making(), None);
    // A band owed is made whatever is held: another card's, shown at once.
    sink.at(Duration::from_millis(5));
    let other = Band { row: 14, ..band(9) };
    sink.draw(&[first], &[first, other], &mut art, &mut out);
    assert_eq!(sink.owed(), [9]);
    assert_eq!(sink.making(), Some(true));
}

/// A placement as the terminal holds it: row, column, rows, columns and
/// stacking order.
type Put = (u16, u16, u16, u16, i32);

/// What Warp shows of the cut-picture sink's bytes: each image's
/// placements, their stacking order, and the card and first card row each
/// picture is of, read from its bytes as [`Cards`] writes them. Warp keeps
/// the old copy of an image placed again (ADR-004, ADR-011, ADR-030): a
/// placement adds one, `d=i` takes none away, and only `d=I` or the image
/// sent again under its id does.
#[derive(Default)]
struct Screen {
    /// Row and column of the cursor, from 0.
    at: (u16, u16),
    /// Each placement by image and the order it came in.
    placed: BTreeMap<(u32, u32), Put>,
    /// The card and first card row each image shows.
    of: BTreeMap<u32, (CardId, u16)>,
    /// Placements made so far.
    count: u32,
}

impl Screen {
    fn feed(&mut self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes).to_string();
        let mut rest = text.as_str();
        while let Some(esc) = rest.find('\x1b') {
            rest = &rest[esc..];
            if let Some(body) = rest.strip_prefix("\x1b_G") {
                let end = body.find("\x1b\\").expect("a whole command");
                self.command(&body[..end]);
                rest = &body[end + 2..];
            } else if let Some(body) = rest.strip_prefix("\x1b[") {
                let end = body.find(|c: char| c.is_ascii_alphabetic()).expect("a CSI");
                if body[end..].starts_with('H') {
                    let mut it = body[..end]
                        .split(';')
                        .map(|n| n.parse::<u16>().unwrap_or(1));
                    let row = it.next().unwrap_or(1).max(1) - 1;
                    let col = it.next().unwrap_or(1).max(1) - 1;
                    self.at = (row, col);
                }
                rest = &body[end + 1..];
            } else {
                rest = &rest[1..];
            }
        }
    }

    fn command(&mut self, body: &str) {
        let (head, data) = body.split_once(';').unwrap_or((body, ""));
        let keys: BTreeMap<&str, &str> = head
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .collect();
        assert_eq!(
            keys.get("m").copied().unwrap_or("0"),
            "0",
            "one chunk: {head}"
        );
        let num = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok());
        let id = num("i").expect("an image id");
        let action = keys.get("a").copied().unwrap_or("t");
        if !data.is_empty() {
            let bytes = unbase64(data);
            let bytes = if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                &bytes[24..]
            } else {
                &bytes[..]
            };
            let text = String::from_utf8_lossy(bytes).to_string();
            let mut parts = text.split([':', '+']);
            let card = parts.next().and_then(|c| c.parse().ok()).expect("a card");
            let first = parts.nth(1).and_then(|f| f.parse().ok()).expect("a row");
            self.of.insert(id, (card, first));
        }
        let small = |k: &str| u16::try_from(num(k).unwrap_or(0)).unwrap_or(0);
        if matches!(action, "t" | "T") {
            self.placed.retain(|(i, _), _| *i != id);
        }
        if matches!(action, "T" | "p") {
            let z = keys.get("z").and_then(|v| v.parse().ok()).unwrap_or(0);
            let spot = (self.at.0, self.at.1, small("r"), small("c"), z);
            self.count += 1;
            self.placed.insert((id, self.count), spot);
        }
        if action == "d" {
            assert!(matches!(keys.get("d"), Some(&("i" | "I"))), "{head}");
            if keys.get("d") == Some(&"I") {
                self.placed.retain(|(i, _), _| *i != id);
                self.of.remove(&id);
            }
        }
    }

    /// Each card row in sight that `bands` do not show at that screen row
    /// and those columns: the placement stacked highest at each cell
    /// shows its picture's card row there.
    fn astray(&self, bands: &[Band]) -> Vec<String> {
        let mut out = Vec::new();
        for (&(id, p), &(row, col, rows, cols, z)) in &self.placed {
            let (card, first) = *self.of.get(&id).expect("a picture before its place");
            for y in row..row + rows {
                let mut open = vec![(col, col + cols)];
                for (&(i2, p2), &(r2, c2, rows2, cols2, z2)) in &self.placed {
                    if (z2, i2, p2) <= (z, id, p) || !(r2..r2 + rows2).contains(&y) {
                        continue;
                    }
                    open = open
                        .into_iter()
                        .flat_map(|(a, b)| [(a, b.min(c2)), (a.max(c2 + cols2), b)])
                        .filter(|(a, b)| a < b)
                        .collect();
                }
                let shown = first + (y - row);
                for (x0, x1) in open {
                    let fits = bands.iter().any(|b| {
                        b.card == card
                            && (b.row..b.row + b.rows).contains(&y)
                            && b.first + (y - b.row) == shown
                            && b.col <= x0
                            && x1 <= b.col + b.cols
                    });
                    if !fits {
                        out.push(format!(
                            "card {card} row {shown} at screen row {y}, columns {x0}..{x1}"
                        ));
                    }
                }
            }
        }
        out
    }
}

/// The bytes base64 text `data` holds.
fn unbase64(data: &str) -> Vec<u8> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in data.bytes().take_while(|c| *c != b'=') {
        let v = ABC.iter().position(|a| *a == c).expect("base64");
        acc = (acc << 6) | u32::try_from(v).unwrap_or(0);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or(0));
        }
    }
    out
}

/// On Warp, which keeps the old copy of a picture placed again, a card
/// moved with its text leaves no copy where it was: its old placement is
/// gone in the update that moves it.
#[test]
fn a_moved_card_leaves_no_copy_where_it_was() {
    let mut art = Cards { size: 10 };
    let mut sink = Precut::new(0);
    let mut screen = Screen::default();
    let at = band(7);
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    screen.feed(&out);
    let moved = Band { row: 5, ..at };
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[moved], &mut art, &mut out);
    screen.feed(&out);
    assert_eq!(screen.astray(&[moved]), Vec::<String>::new());
    assert_eq!(screen.placed.len(), 1, "one copy, at its new cell");
}

/// A card moved with its cut changed, as it leaves past the top edge, has
/// its picture made away from the loop (ADR-199): its old copy goes in the
/// update that moves its text, the band blank until the picture is made,
/// never over text that moved.
#[test]
fn a_card_moved_with_its_cut_changed_is_owed_and_its_copy_goes_at_once() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    let mut screen = Screen::default();
    let mut out = Vec::new();
    sink.prepare(7, &mut art, &mut out);
    make_all(&mut sink, &mut art);
    let at = band(7);
    sink.draw(&[], &[at], &mut art, &mut out);
    screen.feed(&out);
    assert_eq!(screen.placed.len(), 1, "made ahead, placed");
    let clipped = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..at
    };
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[clipped], &mut art, &mut out);
    screen.feed(&out);
    assert_eq!(sink.owed(), [7], "made away, not in this frame");
    assert!(screen.placed.is_empty(), "no copy over text that moved");
    make_all(&mut sink, &mut art);
    sink.at(Duration::from_millis(32));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[clipped], &[clipped], &mut art, &mut out);
    screen.feed(&out);
    assert_eq!(screen.astray(&[clipped]), Vec::<String>::new());
    assert_eq!(screen.placed.len(), 1, "placed once made");
    assert_eq!(sink.owed(), Vec::<CardId>::new());
}

/// The image id of the first placement in `bytes`.
fn placed_image(bytes: &[u8]) -> u32 {
    let text = String::from_utf8_lossy(bytes);
    for command in text.split("\x1b_G").skip(1) {
        let head = command.split([';', '\x1b']).next().unwrap_or_default();
        let keys: BTreeMap<&str, &str> = head
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .collect();
        if keys.get("a") == Some(&"T")
            && let Some(id) = keys.get("i").and_then(|v| v.parse().ok())
        {
            return id;
        }
    }
    panic!("no placement in {text:?}");
}

/// On a terminal that cuts a placed picture to its source rectangle, a band
/// cut by the view's top edge goes up as its card's whole picture with a
/// source rectangle for its rows, and nothing is owed.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_a_top_band_goes_up_whole_at_once() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed");
    assert_eq!(sink.making(), None, "nothing made");
    assert!(art.calls.contains(&(u8::MAX, 0, 9)), "{:?}", art.calls);
    assert!(!art.calls.iter().any(|c| c.1 == 1), "{:?}", art.calls);
    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("a=T"), "{text:?}");
    assert!(
        text.contains(",x=0,y=20,w=400,h=160,"),
        "its rows of the whole picture: {text:?}"
    );
}

/// The kitty commands in `bytes`, in order, each by its keys: the action,
/// image, placement, source rectangle and the rest; `data` holds whether it
/// carries picture bytes.
fn commands(bytes: &[u8]) -> Vec<BTreeMap<String, String>> {
    let text = String::from_utf8_lossy(bytes);
    text.split("\x1b_G")
        .skip(1)
        .map(|command| {
            let body = command.split("\x1b\\").next().unwrap_or_default();
            let (head, data) = body.split_once(';').unwrap_or((body, ""));
            let mut keys: BTreeMap<String, String> = head
                .split(',')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            keys.insert("data".into(), (!data.is_empty()).to_string());
            keys
        })
        .collect()
}

/// Whether `bytes` send any picture's bytes.
fn sends_a_picture(bytes: &[u8]) -> bool {
    commands(bytes)
        .iter()
        .any(|c| matches!(c.get("a").map(String::as_str), Some("t" | "T")))
}

/// On Rex, a card's picture goes up under placement id 1, so that placing
/// it again moves it.
#[test]
fn on_rex_a_picture_goes_up_as_placement_one() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).places_again(true);
    sink.owing(true);
    let mut out = Vec::new();
    sink.draw(&[], &[band(7)], &mut art, &mut out);
    let placed: Vec<BTreeMap<String, String>> = commands(&out)
        .into_iter()
        .filter(|c| matches!(c.get("a").map(String::as_str), Some("T" | "p")))
        .collect();
    assert_eq!(placed.len(), 1, "{placed:?}");
    assert_eq!(
        placed[0].get("p").map(String::as_str),
        Some("1"),
        "{placed:?}"
    );
}

/// Moved one row further past the edge, the band's picture, which the
/// terminal holds decoded, is placed again that draw under its own image
/// and placement id at its new rows: no picture bytes, nothing to decode,
/// and no delete that would leave the card blank until a new copy is
/// decoded. Placing it again moves it, so no copy stays where it was.
#[test]
fn on_rex_a_moved_band_places_its_picture_again() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).places_again(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    let moved = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..at
    };
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[moved], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    assert!(
        text.contains(&format!("a=p,q=2,C=1,i={old},p=1,c=40,r=7,")),
        "its own image and placement placed again: {text:?}"
    );
    assert!(
        text.contains(",x=0,y=40,w=400,h=140"),
        "its new rows: {text:?}"
    );
    assert!(!text.contains("a=d"), "nothing taken away: {text:?}");
    assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed");
    // The copy moved: the next frame has nothing of its old place to free.
    sink.at(Duration::from_millis(200));
    sink.landed(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[moved], &[moved], &mut art, &mut out);
    assert!(out.is_empty(), "{:?}", String::from_utf8_lossy(&out));
}

/// Moved one row further past the edge, the band goes up that draw under a
/// new id at its new rows, and its old copy is deleted after it.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_a_moved_band_goes_up_with_its_new_source_rect() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    let moved = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..at
    };
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.draw(&[at], &[moved], &mut art, &mut out);
    let new = placed_image(&out);
    assert_ne!(new, old, "under a new id");
    let text = String::from_utf8_lossy(&out);
    assert!(
        text.contains(",x=0,y=40,w=400,h=140,"),
        "its new rows: {text:?}"
    );
    let placed = text.find("a=T").expect("placed");
    let deleted = text
        .find(&format!("a=d,d=I,q=2,i={old}"))
        .expect("old copy deleted");
    assert!(placed < deleted, "after the new placement: {text:?}");
    assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed");
}

/// A frame written whole after a resize opens with the screen's clear,
/// which takes every placement away but keeps the pictures: on Rex, each
/// card's picture is placed again
/// under its own ids, laid out for the new width, none sent again, and
/// every one of them before any picture is freed, since kitty frees
/// pictures left unplaced at a free.
#[test]
fn on_rex_a_reset_places_each_picture_again_first() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).places_again(true);
    sink.owing(true);
    let a = Band {
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let b = Band {
        card: 8,
        row: 14,
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[a, b], &mut art, &mut out);
    let old: Vec<u32> = commands(&out)
        .iter()
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(old.len(), 2, "{:?}", String::from_utf8_lossy(&out));
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    // Wider: each card stands where it was, as wide as it is drawn, then
    // the agent's screen for the new width moves the second one up.
    let wide = [
        Band {
            card_cols: 40,
            cols: 40,
            ..a
        },
        Band {
            card_cols: 40,
            cols: 40,
            row: 12,
            ..b
        },
    ];
    let mut out = b"\x1b[2J".to_vec();
    sink.reset(&mut out);
    sink.draw(&[a, b], &wide, &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    let all = commands(&out);
    let again: Vec<u32> = all
        .iter()
        .filter(|c| c.get("a").map(String::as_str) == Some("p"))
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(again, old, "each placed again under its id: {text:?}");
    for c in all
        .iter()
        .filter(|c| c.get("a").map(String::as_str) == Some("p"))
    {
        assert_eq!(c.get("p").map(String::as_str), Some("1"), "{text:?}");
        assert_eq!(c.get("c").map(String::as_str), Some("40"), "{text:?}");
    }
    let last_place = all
        .iter()
        .rposition(|c| c.get("a").map(String::as_str) == Some("p"));
    let first_free = all
        .iter()
        .position(|c| c.get("a").map(String::as_str) == Some("d"));
    assert!(
        first_free.is_none_or(|f| last_place.is_some_and(|p| p < f)),
        "every picture placed before any is freed: {text:?}"
    );
    for image in old {
        assert!(
            !text.contains(&format!("a=d,d=I,q=2,i={image}")),
            "picture {image} kept: {text:?}"
        );
    }
}

/// On a terminal that cuts to a source rectangle but is not Rex, as
/// `WezTerm` and VS Code, whether placing a picture again moves its
/// placement is unchecked: after a resize's clear each card's picture is
/// sent again under a new id, as before ADR-248, with no placement id and
/// no old picture placed again.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_but_is_not_rex_a_reset_sends_each_picture_again() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    let a = Band {
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let b = Band {
        card: 8,
        row: 14,
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[a, b], &mut art, &mut out);
    let old: Vec<u32> = commands(&out)
        .iter()
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(old.len(), 2, "{:?}", String::from_utf8_lossy(&out));
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let wide = [
        Band {
            card_cols: 40,
            cols: 40,
            ..a
        },
        Band {
            card_cols: 40,
            cols: 40,
            row: 12,
            ..b
        },
    ];
    let mut out = b"\x1b[2J".to_vec();
    sink.reset(&mut out);
    sink.draw(&[a, b], &wide, &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    let all = commands(&out);
    let sent: Vec<u32> = all
        .iter()
        .filter(|c| c.get("a").map(String::as_str) == Some("T"))
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(sent.len(), 2, "each band's picture sent again: {text:?}");
    for image in &sent {
        assert!(!old.contains(image), "under a new id: {text:?}");
    }
    assert!(
        all.iter().all(|c| !c.contains_key("p")),
        "no placement id: {text:?}"
    );
    for image in &old {
        assert!(
            !text.contains(&format!("a=p,q=2,C=1,i={image},")),
            "picture {image} not placed again: {text:?}"
        );
    }
}

/// A card drawn anew has a new picture: it goes up as one, under a new id,
/// over the copy it replaces, never placed from the old picture.
#[test]
fn on_rex_a_card_drawn_anew_goes_up_anew() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).places_again(true);
    sink.owing(true);
    let at = band(7);
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.prepare(7, &mut art, &mut out);
    sink.draw(&[at], &[at], &mut art, &mut out);
    let new = placed_image(&out);
    assert_ne!(new, old, "a new picture under a new id");
    let text = String::from_utf8_lossy(&out);
    assert!(
        !text.contains(&format!("a=p,q=2,C=1,i={old},")),
        "the old picture not placed again: {text:?}"
    );
}

/// The settled card sent ahead with its entrance and placed from there
/// (ADR-030) is placed again when it moves, as any copy the terminal
/// holds: no picture sent again.
#[test]
fn on_rex_a_card_placed_from_its_entrance_moves_by_placing_it_again() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(3).crops(true).places_again(true);
    sink.owing(true);
    let mut out = Vec::new();
    sink.prepare(7, &mut art, &mut out);
    let whole = Band {
        first: 0,
        rows: 9,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[whole], &mut art, &mut out);
    assert!(!sends_a_picture(&out), "placed from what went ahead");
    let settled: u32 = commands(&out)
        .iter()
        .find(|c| c.get("a").map(String::as_str) == Some("p"))
        .and_then(|c| c.get("i")?.parse().ok())
        .expect("the settled card placed");
    sink.at(Duration::from_millis(16));
    let moved = Band { row: 5, ..whole };
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[whole], &[moved], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    assert!(
        text.contains(&format!("a=p,q=2,C=1,i={settled},p=1,")),
        "placed again: {text:?}"
    );
}

/// Behind a multiplexer that takes a placement away with `d=i` and keeps
/// its picture (ADR-249), in a terminal that cuts to a source rectangle:
/// after a resize's clear, which took every placement away and kept the
/// pictures, each card's picture is placed again under its own id, laid
/// out for the new width, none sent again, and all of them before any
/// picture is freed.
#[test]
fn behind_a_multiplexer_a_reset_places_each_picture_again_first() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).unplaces(true);
    sink.owing(true);
    let a = Band {
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let b = Band {
        card: 8,
        row: 14,
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[a, b], &mut art, &mut out);
    let old: Vec<u32> = commands(&out)
        .iter()
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(old.len(), 2, "{:?}", String::from_utf8_lossy(&out));
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let wide = [
        Band {
            card_cols: 40,
            cols: 40,
            ..a
        },
        Band {
            card_cols: 40,
            cols: 40,
            row: 12,
            ..b
        },
    ];
    let mut out = b"\x1b[2J".to_vec();
    sink.reset(&mut out);
    sink.draw(&[a, b], &wide, &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    let all = commands(&out);
    let again: Vec<u32> = all
        .iter()
        .filter(|c| c.get("a").map(String::as_str) == Some("p"))
        .filter_map(|c| c.get("i")?.parse().ok())
        .collect();
    assert_eq!(again, old, "each placed again under its id: {text:?}");
    for c in all
        .iter()
        .filter(|c| c.get("a").map(String::as_str) == Some("p"))
    {
        assert_eq!(c.get("c").map(String::as_str), Some("40"), "{text:?}");
    }
    let last_place = all
        .iter()
        .rposition(|c| c.get("a").map(String::as_str) == Some("p"));
    let first_free = all
        .iter()
        .position(|c| c.get("d").map(String::as_str) == Some("I"));
    assert!(
        first_free.is_none_or(|f| last_place.is_some_and(|p| p < f)),
        "every picture placed before any is freed: {text:?}"
    );
    for image in old {
        assert!(
            !text.contains(&format!("a=d,d=I,q=2,i={image}\x1b")),
            "picture {image} kept: {text:?}"
        );
    }
}

/// Behind such a multiplexer, in a terminal that cuts to a source
/// rectangle, a band moved one row further past the edge takes its copy
/// away and places the same picture again at its new rows, in one update:
/// nothing sent, nothing to decode, nothing freed, and no copy left where
/// it was.
#[test]
fn behind_a_multiplexer_a_moved_band_takes_its_copy_away_and_places_it_again() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true).unplaces(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    let moved = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..at
    };
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[moved], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    let away = text
        .find(&format!("a=d,d=i,q=2,i={old}\x1b"))
        .unwrap_or_else(|| panic!("its placement taken away: {text:?}"));
    let again = text
        .find(&format!("a=p,q=2,C=1,i={old},"))
        .unwrap_or_else(|| panic!("placed again: {text:?}"));
    assert!(away < again, "taken away, then placed: {text:?}");
    assert!(text.contains(",c=40,r=7,"), "its new rows: {text:?}");
    assert!(
        text.contains(",x=0,y=40,w=400,h=140"),
        "its new source rectangle: {text:?}"
    );
    assert!(!text.contains("d=I"), "nothing freed: {text:?}");
    assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed");
    sink.at(Duration::from_millis(200));
    sink.landed(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[moved], &[moved], &mut art, &mut out);
    assert!(out.is_empty(), "{:?}", String::from_utf8_lossy(&out));
}

/// Behind such a multiplexer, on the route that cuts bands (ADR-199): a
/// window widened after a resize's clear lays the card out wider with the
/// same rows, so the picture of that cut, which the terminal holds, is
/// placed again at the new width, none sent and none made.
#[test]
fn behind_a_multiplexer_without_crops_a_widened_band_places_its_picture_again() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).unplaces(true);
    sink.owing(true);
    let mut out = Vec::new();
    sink.prepare(7, &mut art, &mut out);
    make_all(&mut sink, &mut art);
    let narrow = Band {
        card_cols: 30,
        cols: 30,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[narrow], &mut art, &mut out);
    let old = placed_image(&out);
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let wide = Band {
        card_cols: 40,
        cols: 40,
        ..narrow
    };
    let mut out = b"\x1b[2J".to_vec();
    sink.reset(&mut out);
    sink.draw(&[narrow], &[wide], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!sends_a_picture(&out), "no picture sent again: {text:?}");
    assert!(
        text.contains(&format!("a=p,q=2,C=1,i={old},")),
        "placed again: {text:?}"
    );
    assert!(text.contains(",c=40,r=8,"), "at its new width: {text:?}");
    assert!(!text.contains("d=I"), "nothing freed: {text:?}");
    assert_eq!(sink.owed(), Vec::<CardId>::new(), "nothing owed");
}

/// Behind such a multiplexer, on the route that cuts bands: the agent's
/// screen drawn again shows one card row more at the top, a cut not made
/// yet. The copy the terminal holds moves down a row to where its rows
/// now are, taken away and placed again in the update that moves the
/// text, and stands there while the new cut is made; it goes only once
/// the copy that replaces it has been in the terminal long enough to be
/// decoded behind the multiplexer. The card is never without a picture in
/// sight.
#[test]
fn behind_a_multiplexer_without_crops_a_copy_moves_with_its_rows_until_the_new_cut_is_in() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).unplaces(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    assert_eq!(sink.owed(), [7], "made away");
    make_all(&mut sink, &mut art);
    sink.at(Duration::from_millis(8));
    let mut out = Vec::new();
    sink.draw(&[at], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let lower = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..at
    };
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[lower], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert_eq!(sink.owed(), [7], "the new cut is made away");
    assert!(!sends_a_picture(&out), "nothing sent: {text:?}");
    let away = text
        .find(&format!("a=d,d=i,q=2,i={old}\x1b"))
        .unwrap_or_else(|| panic!("its placement taken away: {text:?}"));
    let again = text
        .find(&format!("\x1b[2;1H\x1b_Ga=p,q=2,C=1,i={old},"))
        .unwrap_or_else(|| panic!("placed again a row down: {text:?}"));
    assert!(away < again, "taken away, then placed: {text:?}");
    assert!(text.contains(",c=40,r=7,"), "its own rows: {text:?}");
    assert!(!text.contains("d=I"), "nothing freed: {text:?}");
    make_all(&mut sink, &mut art);
    sink.at(Duration::from_millis(48));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[lower], &[lower], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(sends_a_picture(&out), "the new cut goes up: {text:?}");
    assert!(
        !text.contains(&format!("a=d,d=I,q=2,i={old}\x1b")),
        "the old copy stands under the new one: {text:?}"
    );
    sink.landed(Duration::from_millis(48));
    // The terminal behind the multiplexer decodes the new picture after the
    // multiplexer passes it on: a Mac recording showed up to about 110 ms.
    // A tick after it came in is not enough.
    sink.at(Duration::from_millis(120));
    let mut out = Vec::new();
    sink.expired(&mut out);
    assert!(
        !String::from_utf8_lossy(&out).contains(&format!("i={old}\x1b")),
        "not before the new one can have been decoded: {:?}",
        String::from_utf8_lossy(&out)
    );
    sink.at(Duration::from_millis(250));
    let mut out = Vec::new();
    sink.expired(&mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(
        text.contains(&format!("a=d,d=I,q=2,i={old}\x1b")),
        "then it goes: {text:?}"
    );
}

/// Behind the multiplexer a frame made while a replaced copy waits its
/// 150 ms under the copy that replaces it is kept back, where it is heavy,
/// a tick at most after that copy came in (ADR-122), as on every route: its
/// text and the input behind it wait no longer. The replaced copy is not
/// deleted before that frame when it is written, and goes only once the new
/// copy can have been decoded behind the multiplexer (ADR-249).
#[test]
fn behind_a_multiplexer_a_heavy_frame_waits_a_tick_and_the_replaced_copy_its_hold() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).unplaces(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..band(7)
    };
    let lower = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..at
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    make_all(&mut sink, &mut art);
    sink.at(Duration::from_millis(8));
    let mut out = Vec::new();
    sink.draw(&[at], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    sink.at(Duration::from_millis(16));
    sink.landed(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[at], &[lower], &mut art, &mut out);
    make_all(&mut sink, &mut art);
    sink.at(Duration::from_millis(48));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[lower], &[lower], &mut art, &mut out);
    assert!(sends_a_picture(&out), "the new cut goes up");
    sink.landed(Duration::from_millis(48));
    sink.at(Duration::from_millis(60));
    let mut out = Vec::new();
    sink.expired(&mut out);
    sink.draw(&[lower], &[lower], &mut art, &mut out);
    assert_eq!(
        sink.holds(),
        Some(Duration::from_millis(98)),
        "a frame made now is kept a tick after the new copy came in, no longer"
    );
    sink.at(Duration::from_millis(98));
    let mut out = Vec::new();
    sink.freed(&mut out);
    sink.expired(&mut out);
    assert!(
        !String::from_utf8_lossy(&out).contains(&format!("i={old}\x1b")),
        "the replaced copy stays under the new one past the kept frame: {:?}",
        String::from_utf8_lossy(&out)
    );
    sink.at(Duration::from_millis(200));
    let mut out = Vec::new();
    sink.expired(&mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(
        text.contains(&format!("a=d,d=I,q=2,i={old}\x1b")),
        "then it goes: {text:?}"
    );
}

/// Cards of 40 columns by 9 rows whose whole picture is 400 by 185 pixels,
/// not a whole number of pixels a card row.
struct UnevenCards;

impl Art for UnevenCards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&400u32.to_be_bytes());
        png.extend_from_slice(&185u32.to_be_bytes());
        Some(png)
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((40, 9))
    }
}

/// On a terminal that cuts to a source rectangle, a band shows the same
/// pixel rows of its card's whole picture as the cut route slices for it:
/// card row `k` starts at `round(k * 185 / 9)`, so rows 1 to 9 are pixels
/// 21 to 185, no sliver of row 0 and no last pixel row dropped.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_a_band_shows_the_rows_the_cut_route_slices() {
    let mut art = UnevenCards;
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(
        text.contains(",x=0,y=21,w=400,h=164,"),
        "pixel rows 21 to 185: {text:?}"
    );
}

/// On a terminal that cuts to a source rectangle, a band whose card's whole
/// picture has no size to read is not placed at all, never squashed.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_a_picture_of_no_size_is_not_placed() {
    let mut art = Cards { size: 64 };
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[at], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(!text.contains("a=T"), "nothing placed: {text:?}");
}

/// Without source rectangles, a band whose cut changed is owed: its old copy
/// goes at once and nothing is placed until its picture is made.
#[test]
fn without_crops_a_band_whose_cut_changed_is_owed_and_its_copy_goes_at_once() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(false);
    sink.owing(true);
    let mut out = Vec::new();
    sink.prepare(7, &mut art, &mut out);
    make_all(&mut sink, &mut art);
    let at = Band {
        row: 0,
        first: 1,
        rows: 8,
        ..band(7)
    };
    sink.draw(&[], &[at], &mut art, &mut out);
    let old = placed_image(&out);
    let moved = Band {
        row: 0,
        first: 2,
        rows: 7,
        ..at
    };
    sink.at(Duration::from_millis(16));
    let mut out = Vec::new();
    sink.draw(&[at], &[moved], &mut art, &mut out);
    let text = String::from_utf8_lossy(&out);
    assert_eq!(sink.owed(), [7], "owed to the maker");
    assert!(!text.contains("a=T"), "nothing placed: {text:?}");
    assert!(
        text.contains(&format!("a=d,d=I,q=2,i={old}")),
        "old copy gone: {text:?}"
    );
}

/// The pictures `out` leaves in place, by id with the screen row each was
/// placed at: a placement adds one at the cursor's row, `a=d,d=I` takes
/// its image away.
fn standing(placed: &mut BTreeMap<u32, u16>, out: &[u8]) {
    let text = String::from_utf8_lossy(out);
    let mut row = 0;
    let mut rest = text.as_ref();
    while let Some(esc) = rest.find('\x1b') {
        rest = &rest[esc..];
        if let Some(body) = rest.strip_prefix("\x1b_G") {
            let head = body.split([';', '\x1b']).next().unwrap_or_default();
            let keys: BTreeMap<&str, &str> = head
                .split(',')
                .filter_map(|kv| kv.split_once('='))
                .collect();
            let id = keys.get("i").and_then(|v| v.parse().ok()).unwrap_or(0);
            match (keys.get("a").copied(), keys.get("d").copied()) {
                (Some("T" | "p"), _) => {
                    placed.insert(id, row);
                }
                (Some("d"), Some("I")) => {
                    placed.remove(&id);
                }
                _ => {}
            }
            rest = &body[head.len()..];
        } else if let Some(body) = rest.strip_prefix("\x1b[") {
            let end = body.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(0);
            if body[end..].starts_with('H') {
                let first = body[..end].split(';').next().unwrap_or("1");
                row = first.parse::<u16>().unwrap_or(1).max(1) - 1;
            }
            rest = &body[end..];
        } else {
            rest = &rest[1..];
        }
    }
}

/// On a terminal that cuts to a source rectangle, a card on screen that
/// moves past the top edge, its cut changing as it goes, is never left
/// with no picture and never keeps a copy where it was: each frame places
/// it at its new row and takes the old copy away, with a maker that takes
/// two frames a make. As `OpenCode`'s second chart did when its block
/// landed in a live run on the Rex route, where main's rule left it blank
/// for a make at each such step.
#[test]
fn on_a_terminal_that_cuts_to_a_source_rect_a_card_moved_past_the_top_edge_is_never_blank() {
    let mut art = PngCards::default();
    let mut sink = Precut::new(0).crops(true);
    sink.owing(true);
    sink.prepare(7, &mut art, &mut Vec::new());
    make_all(&mut sink, &mut art);
    let at = band(7);
    let past = |first, rows| Band {
        row: 0,
        first,
        rows,
        ..at
    };
    let steps = [
        at,
        Band { row: 2, ..at },
        past(2, 7),
        past(2, 7),
        past(4, 5),
        past(4, 5),
        past(5, 4),
    ];
    let mut placed = BTreeMap::new();
    let mut was: Vec<Band> = Vec::new();
    for (n, band) in steps.into_iter().enumerate() {
        sink.at(Duration::from_millis(16 * u64::try_from(n).unwrap_or(0)));
        let mut out = Vec::new();
        sink.expired(&mut out);
        sink.draw(&was, &[band], &mut art, &mut out);
        standing(&mut placed, &out);
        let rows: Vec<u16> = placed.values().copied().collect();
        assert_eq!(rows, [band.row], "frame {n}: one copy, at its band's row");
        assert_eq!(sink.owed(), Vec::<CardId>::new(), "frame {n}: nothing owed");
        if n % 2 == 1 {
            make_all(&mut sink, &mut art);
        }
        was = vec![band];
    }
}

/// Screen rows of the property's terminal.
const HIGH: i32 = 24;
/// A card's rows in the property.
const TALL: u16 = 9;

/// Card `card` with its first row at screen row `top` on a screen of
/// [`HIGH`] rows, card row `hidden` covered by a line of text, at entrance
/// `step` of 9: its bands, the rows in sight a band each run.
fn bands_of(card: CardId, top: i32, hidden: Option<u16>, step: u8) -> Vec<Band> {
    let mut out: Vec<Band> = Vec::new();
    for r in 0..TALL {
        let y = top + i32::from(r);
        if !(0..HIGH).contains(&y) || hidden == Some(r) {
            continue;
        }
        let y = u16::try_from(y).unwrap_or_default();
        match out.last_mut() {
            Some(b) if b.row + b.rows == y && b.first + b.rows == r => b.rows += 1,
            _ => out.push(Band {
                card,
                row: y,
                col: 0,
                rows: 1,
                cols: 40,
                first: r,
                card_rows: TALL,
                card_cols: 40,
                step,
                steps: 9,
                surround: Colour::Default,
            }),
        }
    }
    out
}

/// One frame of the property: how long after the last, how far the text
/// moved, the line over the first card, its entrance step, whether the
/// first card was drawn anew before it, and whether the thread made the
/// pictures owed before it.
type Turn = (u64, i32, Option<u16>, u8, bool, bool);

fn turn() -> impl Strategy<Value = Turn> {
    (
        1..120u64,
        -5..=5i32,
        proptest::option::of(1..TALL - 1),
        prop_oneof![3 => Just(9u8), 1 => 1..9u8],
        proptest::bool::weighted(0.1),
        proptest::bool::weighted(0.5),
    )
}

proptest! {
    /// No frame leaves a card over text that is no longer its own: after
    /// every draw, each card row in sight stands at a screen row and
    /// columns where that draw's bands show it, however the agent's text
    /// moves the cards, cuts them at the screen's edges, splits one with a
    /// line, steps its entrance or draws it anew, with or without a thread
    /// making pictures.
    #[test]
    fn no_frame_leaves_a_card_over_text_that_moved(
        start in -12..30i32,
        owing in any::<bool>(),
        turns in proptest::collection::vec(turn(), 1..40),
    ) {
        let mut art = Cards { size: 10 };
        let mut sink = Precut::new(8);
        sink.owing(owing);
        let mut screen = Screen::default();
        let mut now = Duration::ZERO;
        let mut top = start;
        let mut out = Vec::new();
        for card in [1, 2] {
            sink.prepare(card, &mut art, &mut out);
        }
        screen.feed(&out);
        for (gap, moved, hidden, step, anew, make) in turns {
            now += Duration::from_millis(gap);
            top += moved;
            if anew {
                let mut out = Vec::new();
                sink.prepare(1, &mut art, &mut out);
                screen.feed(&out);
            }
            if make {
                make_all(&mut sink, &mut art);
            }
            let mut bands = bands_of(1, top, hidden, step);
            bands.extend(bands_of(2, top + i32::from(TALL) + 3, None, 9));
            sink.at(now);
            let mut out = Vec::new();
            sink.expired(&mut out);
            sink.draw(&[], &bands, &mut art, &mut out);
            sink.landed(now);
            screen.feed(&out);
            let astray = screen.astray(&bands);
            prop_assert!(astray.is_empty(), "at {:?}, top {}: {:?}", now, top, astray);
        }
    }
}
