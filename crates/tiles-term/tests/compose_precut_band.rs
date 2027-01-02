//! A card that stands in its block from the block's second row on the
//! cut-picture route (Warp, Rex, `WezTerm`, Konsole): its band is a picture
//! of its own, the card's PNG decoded, cut and encoded again (ADR-137). No
//! frame waits on that make (ADR-199): the band is made away from the loop
//! from the moment the card exists, an entrance's steps ahead of their
//! frames, and a band not made yet has its text written at once and its
//! picture placed by a later frame, the bytes the frame would have made.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

const CARD_COLS: u16 = 40;
const CARD_ROWS: u16 = 9;
const ID: &str = "a1b2c3";
/// The engine's frames of an entrance: the blank first, 8 moving, the
/// settled last.
const FRAMES: u16 = 10;
const SETTLED: u8 = u8::MAX;

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

/// A picture made of a band, its card's rows `first` to `first + count` of
/// entrance step `step`, and whether a frame was being made then.
type Made = (u8, u16, u16, bool);

/// One card whose every picture names its step and rows, and the bands of
/// it made: a band that is not the whole card is decoded, cut and encoded
/// again, so it is the make a frame must not wait on.
struct Cards {
    fresh: Vec<CardId>,
    made: Rc<RefCell<Vec<Made>>>,
    /// A frame is being made.
    framing: Rc<Cell<bool>>,
}

impl Art for Cards {
    fn png(&mut self, _: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        if (first, count) != (0, CARD_ROWS) {
            let framing = self.framing.get();
            self.made.borrow_mut().push((step, first, count, framing));
        }
        Some(format!("{step}:{first}+{count}").into_bytes())
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((CARD_COLS, CARD_ROWS))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == ID).then(|| Card {
            id: image(id),
            cols: CARD_COLS,
            rows: CARD_ROWS,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// The agent's reply: a line, the card's block, whose first row keeps the
/// marker with the title as text so that the card stands from the second,
/// and a line under it, typed in one read.
fn reply() -> Vec<u8> {
    let mut out = b"READY\r\n".to_vec();
    for row in 1..=CARD_ROWS {
        let title = if row == 1 { " Monthly signups" } else { "" };
        out.extend(format!("[tile:{ID} {row:02}/{CARD_ROWS:02}]{title}\r\n").into_bytes());
    }
    out.extend(b"BLOCKEND\r\n");
    out
}

/// A composed session on the cut-picture route, as `tiles run` sets it up,
/// with a thread that makes pictures when `owing`.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    made: Rc<RefCell<Vec<Made>>>,
    framing: Rc<Cell<bool>>,
}

impl Lab {
    fn new(owing: bool) -> Self {
        let facts = Facts::default();
        let count = u8::try_from(FRAMES).unwrap();
        let sink = sink::make_for(Sink::Precut, count, 0, &facts);
        let (entrance, steps) = sink::entrance(sink.as_ref(), Some((FRAMES, 50)));
        let mut pipe = Pipe::new((24, 80), facts, sink, None);
        pipe.scene.entrance(entrance, steps);
        pipe.scene.early(When::ByDefault);
        pipe.owing(owing);
        let made = Rc::new(RefCell::new(Vec::new()));
        let framing = Rc::new(Cell::new(false));
        let cards = Cards {
            fresh: vec![image(ID)],
            made: Rc::clone(&made),
            framing: Rc::clone(&framing),
        };
        Self {
            pipe,
            cards,
            made,
            framing,
        }
    }

    /// The frame at `now`.
    fn frame(&mut self, now: Duration) -> String {
        self.framing.set(true);
        let bytes = self.pipe.frame(&mut self.cards, now);
        self.framing.set(false);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// What the maker makes, one picture after another, as long as there
    /// is one to make, between frames.
    fn make_all(&mut self) {
        while self.pipe.making().is_some() {
            if let Some(job) = self.pipe.ahead(&mut self.cards) {
                self.pipe.made(job.run());
            }
        }
    }

    /// The card exists: the tool returned. Its pictures sent ahead go to
    /// the terminal.
    fn card(&mut self) -> String {
        let mut out = self.frame(Duration::ZERO);
        while let Some(picture) = self.pipe.upload() {
            out.push_str(&String::from_utf8_lossy(&picture));
        }
        out
    }

    /// Bands made while a frame was being made.
    fn made_in_frames(&self) -> Vec<Made> {
        self.made.borrow().iter().filter(|m| m.3).copied().collect()
    }
}

/// The pictures a frame sends and places, by their payloads, as base64.
fn placed(frame: &str) -> Vec<String> {
    frame
        .split("\x1b_G")
        .skip(1)
        .filter(|cmd| cmd.starts_with("a=T"))
        .filter_map(|cmd| {
            let data = cmd.split_once(';')?.1;
            Some(data[..data.find('\x1b')?].to_string())
        })
        .collect()
}

/// The pictures of the steps of the entrance a band of the second row
/// shows, then the settled card's, as the art names them, as base64.
fn steps() -> Vec<String> {
    let last = CARD_ROWS - 1;
    let mut out: Vec<String> = (1..FRAMES - 1).map(|s| format!("{s}:1+{last}")).collect();
    out.push(format!("{SETTLED}:1+{last}"));
    out.iter()
        .map(|s| tiles_term::b64::encode(s.as_bytes()))
        .collect()
}

/// The card's block comes before the maker has made anything: the frame
/// that shows it writes the agent's text and makes no picture; the band
/// comes in a later frame, once made, and every step of the entrance after
/// it was made ahead of its frame, each its own picture, in order.
#[test]
fn the_first_frame_of_a_card_at_its_second_row_waits_on_no_picture() {
    let mut lab = Lab::new(true);
    lab.card();
    lab.pipe.feed(&reply(), Duration::from_millis(1));
    let mut shown = Vec::new();
    let mut first = None;
    for ms in 1..1500u64 {
        let now = Duration::from_millis(ms);
        if lab.pipe.due().is_some_and(|d| d <= now) {
            let frame = lab.frame(now);
            if frame.contains("BLOCKEND") {
                first.get_or_insert_with(|| frame.clone());
            }
            shown.extend(placed(&frame));
        }
        // A make takes longer than the reply took to come.
        if first.is_some() {
            lab.make_all();
        }
    }
    let first = first.expect("the frame that shows the reply");
    assert!(first.contains("READY"), "the agent's text at once");
    assert!(
        placed(&first).is_empty(),
        "no picture in it, none made: {first:?}"
    );
    assert_eq!(lab.made_in_frames(), [], "no band made in a frame");
    assert_eq!(shown, steps(), "every step, then the settled card");
}

/// With every picture made before its frame, as when the card exists well
/// before its block, each frame writes the very bytes it wrote when it made
/// its pictures itself: same pictures, same ids, same places.
#[test]
fn pictures_made_ahead_are_the_bytes_frames_made() {
    let mut ahead = Lab::new(true);
    let mut inline = Lab::new(false);
    assert_eq!(ahead.card(), inline.card());
    ahead.make_all();
    ahead.pipe.feed(&reply(), Duration::from_millis(1));
    inline.pipe.feed(&reply(), Duration::from_millis(1));
    let mut frames = 0;
    for ms in 1..1500u64 {
        let now = Duration::from_millis(ms);
        let due = ahead.pipe.due();
        assert_eq!(due, inline.pipe.due(), "{ms} ms");
        if due.is_some_and(|d| d <= now) {
            assert_eq!(ahead.frame(now), inline.frame(now), "{ms} ms");
            frames += 1;
        }
        ahead.make_all();
    }
    assert!(frames > 9, "{frames} frames");
    assert_eq!(ahead.made_in_frames(), [], "none made in a frame");
    assert_eq!(
        inline.made_in_frames().len(),
        steps().len(),
        "each made in its frame"
    );
}

/// A band whose making the maker never begins, as when it is busy, waits
/// for it one make of its own at most, the frame tick before any make is
/// measured: then its frame makes it, and the card does not stay empty.
#[test]
fn a_band_the_maker_never_begins_is_made_in_its_frame_after_one_make() {
    let mut lab = Lab::new(true);
    lab.card();
    lab.pipe.feed(&reply(), Duration::from_millis(1));
    let mut owed_at = None;
    let mut placed_at = None;
    for ms in 1..400u64 {
        let now = Duration::from_millis(ms);
        if lab.pipe.due().is_some_and(|d| d <= now) {
            let frame = lab.frame(now);
            if frame.contains("BLOCKEND") {
                owed_at.get_or_insert(ms);
            }
            if !placed(&frame).is_empty() {
                placed_at = Some(ms);
                break;
            }
        }
    }
    let (owed, placed) = (owed_at.expect("the reply"), placed_at.expect("its band"));
    assert!(
        placed - owed <= 50 + 8,
        "owed at {owed} ms, placed at {placed}"
    );
    let last = CARD_ROWS - 1;
    assert_eq!(
        lab.made_in_frames(),
        [(1, 1, last, true)],
        "made in its frame"
    );
}

/// The image ids a frame places and deletes, in order: `true` for a
/// placement.
fn placements(frame: &str) -> Vec<(u32, bool)> {
    frame
        .split("\x1b_G")
        .skip(1)
        .filter_map(|cmd| {
            let keys = &cmd[..cmd.find([';', '\x1b'])?];
            let id = keys
                .split(',')
                .find_map(|k| k.strip_prefix("i="))?
                .parse()
                .ok()?;
            let place = keys.starts_with("a=T") || keys.starts_with("a=p");
            let delete = keys.starts_with("a=d");
            (place || delete).then_some((id, place))
        })
        .collect()
}

/// A step whose picture is not made by its time leaves the step before
/// where it stands, never the card's cells empty: from the first picture
/// placed on, a picture of the card is always on screen, and every step is
/// placed once made, in order.
#[test]
fn an_owed_step_leaves_the_step_before_in_place() {
    let mut lab = Lab::new(true);
    lab.card();
    lab.pipe.feed(&reply(), Duration::from_millis(1));
    let mut on = std::collections::BTreeSet::new();
    let mut shown = Vec::new();
    let mut owed = 0;
    // The maker's picture under way, and when it is done.
    let mut making = None;
    for ms in 1..1500u64 {
        let now = Duration::from_millis(ms);
        // The maker takes 80 ms a picture, longer than a step: it begins
        // the next as soon as it is free.
        if let Some((job, done)) = making.take() {
            if ms >= done {
                lab.pipe.made(tiles_term::compose::pipe::Job::run(job));
            } else {
                making = Some((job, done));
            }
        }
        if making.is_none()
            && lab.pipe.making().is_some()
            && let Some(job) = lab.pipe.ahead(&mut lab.cards)
        {
            making = Some((job, ms + 80));
        }
        if lab.pipe.due().is_some_and(|d| d <= now) {
            let frame = lab.frame(now);
            let placed_now = placed(&frame);
            if placed_now.is_empty() && !on.is_empty() && shown.len() < steps().len() {
                owed += 1;
            }
            shown.extend(placed_now);
            for (id, place) in placements(&frame) {
                if place {
                    on.insert(id);
                } else {
                    on.remove(&id);
                }
            }
            assert!(
                shown.is_empty() || !on.is_empty(),
                "{ms} ms: the card's cells left empty"
            );
        }
    }
    assert!(owed > 0, "a step waited for its picture");
    assert_eq!(shown, steps(), "every step, in order");
    assert_eq!(lab.made_in_frames(), [], "none made in a frame");
}

/// The frames, from the first picture placed on, whose update leaves no
/// picture of the card on screen, with a maker that takes `make` ms a
/// picture and the screen resized to `rows` rows at each `(ms, rows)`.
fn blank_frames(owing: bool, make: u64, resizes: &[(u64, u16)]) -> Vec<u64> {
    let mut lab = Lab::new(owing);
    lab.card();
    lab.pipe.feed(&reply(), Duration::from_millis(1));
    let mut making = None;
    let mut on = std::collections::BTreeSet::new();
    let mut ever = false;
    let mut blank = Vec::new();
    for ms in 1..2000u64 {
        let now = Duration::from_millis(ms);
        if let Some((job, done)) = making.take() {
            if ms >= done {
                lab.pipe.made(tiles_term::compose::pipe::Job::run(job));
            } else {
                making = Some((job, done));
            }
        }
        if owing
            && making.is_none()
            && lab.pipe.making().is_some()
            && let Some(job) = lab.pipe.ahead(&mut lab.cards)
        {
            making = Some((job, ms + make));
        }
        for (at, rows) in resizes {
            if *at == ms {
                lab.pipe.resize(*rows, 80, now);
            }
        }
        if lab.pipe.due().is_some_and(|d| d <= now) {
            let frame = lab.frame(now);
            for (id, place) in placements(&frame) {
                if place {
                    on.insert(id);
                    ever = true;
                } else {
                    on.remove(&id);
                }
            }
            if ever && on.is_empty() {
                blank.push(ms);
            }
        }
    }
    blank
}

/// A resize that cuts the card anew, as a window shrunk until the screen's
/// edge cuts it, mid-entrance or settled, once or in a drag: the copy that
/// stood stays on screen until the new cut is placed, as where every
/// picture is made in its frame. A band whose card has no copy left at its
/// spot while one replaced still stands is made in its frame (ADR-199).
#[test]
fn a_resize_that_cuts_the_card_anew_never_leaves_it_without_a_picture() {
    let drag: Vec<(u64, u16)> = (0..20)
        .map(|i| (600 + i * 16, [9, 8, 7, 6][usize::try_from(i % 4).unwrap()]))
        .collect();
    let cases: Vec<(&str, Vec<(u64, u16)>)> = vec![
        ("to 6 rows mid-entrance", vec![(130, 6)]),
        ("to 8 rows mid-entrance", vec![(260, 8)]),
        ("to 7 rows settled", vec![(600, 7)]),
        ("to 30 rows settled", vec![(600, 30)]),
        ("a drag between 9 and 6 rows", drag),
    ];
    let mut bad = Vec::new();
    for (name, resizes) in &cases {
        assert_eq!(
            blank_frames(false, 0, resizes),
            [] as [u64; 0],
            "{name}, in-frame"
        );
        for make in [10, 27, 50, 80] {
            let blank = blank_frames(true, make, resizes);
            if !blank.is_empty() {
                bad.push(format!(
                    "{name}, {make} ms a make: no picture at {blank:?} ms"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The step, first row and rows of the picture an art's name names.
fn cut_named(payload: &str) -> Option<(u8, u16, u16)> {
    let steps = (1..FRAMES - 1).map(|s| u8::try_from(s).unwrap());
    steps.chain([SETTLED]).find_map(|step| {
        (0..CARD_ROWS).find_map(|first| {
            (1..=CARD_ROWS - first).find_map(|count| {
                let name = format!("{step}:{first}+{count}");
                (tiles_term::b64::encode(name.as_bytes()) == payload)
                    .then_some((step, first, count))
            })
        })
    })
}

/// The cuts of the card's pictures sent, by image id, and the screen row
/// and cut of each the frames place, in order.
#[derive(Default)]
struct Screen {
    sent: std::collections::HashMap<u32, (u8, u16, u16)>,
    placed: Vec<(u16, (u8, u16, u16))>,
}

impl Screen {
    /// Reads `frame`: the pictures it sends and the ones it places, each at
    /// the row the cursor was moved to before it.
    fn read(&mut self, frame: &str) {
        let mut row = 0;
        for (at, _) in frame.match_indices('\x1b') {
            let rest = &frame[at + 1..];
            if let Some(cup) = rest.strip_prefix('[') {
                if let Some((r, _)) = cup.split_once(';')
                    && let Ok(r) = r.parse::<u16>()
                {
                    row = r - 1;
                }
                continue;
            }
            let Some(cmd) = rest.strip_prefix("_G") else {
                continue;
            };
            let cmd = &cmd[..cmd.find('\x1b').unwrap_or(cmd.len())];
            let (keys, data) = cmd.split_once(';').unwrap_or((cmd, ""));
            let Some(id) = keys
                .split(',')
                .find_map(|k| k.strip_prefix("i="))
                .and_then(|i| i.parse::<u32>().ok())
            else {
                continue;
            };
            if (keys.starts_with("a=T") || keys.starts_with("a=t"))
                && let Some(cut) = cut_named(data)
            {
                self.sent.insert(id, cut);
            }
            if (keys.starts_with("a=T") || keys.starts_with("a=p"))
                && let Some(cut) = self.sent.get(&id)
            {
                self.placed.push((row, *cut));
            }
        }
    }
}

/// A settled card cut by the screen's top edge, the view scrolled back a
/// line with Tiles' own wheel: it stays at the screen's top row, its cut a
/// row taller from a row higher in the card. The copy there shows the card
/// from another row, over text that moved, so it never stands for the new
/// cut. On a terminal without source rectangles, as Warp, the new cut is
/// made in the frame that moves the text and placed there, once, and the
/// copy over the moved text goes after it in that frame: the card is never
/// without a picture (ADR-259; before it the cut was owed to the maker and
/// the card blank for a make, ADR-237).
#[test]
fn a_cut_that_gains_a_row_at_its_spot_goes_up_in_the_frame_that_moves_it() {
    /// The frames from `from` ms to `to`, the maker making all between
    /// them when `make`, read onto `screen`.
    fn frames(lab: &mut Lab, screen: &mut Screen, from: u64, to: u64, make: bool) {
        for ms in from..to {
            let now = Duration::from_millis(ms);
            if lab.pipe.due().is_some_and(|d| d <= now) {
                screen.read(&lab.frame(now));
            }
            if make {
                lab.make_all();
            }
        }
    }
    let mut lab = Lab::new(true);
    let mut screen = Screen::default();
    screen.read(&lab.card());
    lab.pipe.feed(&reply(), Duration::from_millis(1));
    frames(&mut lab, &mut screen, 1, 1500, true);
    // The agent writes on until the screen's top edge cuts the card.
    lab.pipe
        .feed(&b"line\r\n".repeat(16), Duration::from_millis(1500));
    frames(&mut lab, &mut screen, 1500, 1700, true);
    let (row, (step, first, rows)) = *screen.placed.last().expect("the cut card");
    assert_eq!((row, step), (0, SETTLED), "at the screen's top row");
    assert!(first > 1 && rows < CARD_ROWS - 1, "cut by the top edge");
    let before = screen.placed.len();
    lab.pipe.scroll(1);
    let mut moved = None;
    for ms in 1700..1800u64 {
        let now = Duration::from_millis(ms);
        if lab.pipe.due().is_some_and(|d| d <= now) {
            let frame = lab.frame(now);
            screen.read(&frame);
            moved = Some((ms, frame));
            break;
        }
    }
    let (at, frame) = moved.expect("a frame for the scroll");
    assert_eq!(
        screen.placed[before..],
        [(0, (SETTLED, first - 1, rows + 1))],
        "the new cut placed in the frame that moves the text"
    );
    let put = frame.find("a=T").expect("a placement in that frame");
    let gone = frame
        .find("a=d,d=I")
        .expect("the copy over the moved text goes in that frame");
    assert!(put < gone, "the old copy goes after the new one is placed");
    frames(&mut lab, &mut screen, at + 1, at + 300, true);
    assert_eq!(
        screen.placed[before..],
        [(0, (SETTLED, first - 1, rows + 1))],
        "placed once, and no other"
    );
}
