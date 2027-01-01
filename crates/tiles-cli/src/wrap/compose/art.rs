//! The session's cards for the pipe, over the card cache.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::Deck;
use tiles_term::compose::types::{Art, CardId, Source, Work};
use tiles_term::image::Rgba;

use super::refit::{Wanted, Zoom};
use crate::wrap::pictures::Pictures;

/// [`Deck`] over the card cache's [`Pictures`].
pub struct Cards<P> {
    pictures: P,
    /// Whose the cards on disk are; `None` to take every card as ours.
    owner: Option<(PathBuf, u64)>,
    ids: HashMap<CardId, String>,
    foreign: HashSet<String>,
    missing: bool,
    /// Cards drawn again for the window: the picture and its columns.
    fitted: HashMap<CardId, (Arc<Vec<u8>>, u16)>,
    /// Cards a drawing for the window came to nothing for, until one is
    /// drawn again: their last picture is scaled to their cells.
    unfit: HashSet<CardId>,
    /// What each card was last drawn for, or is being: its columns and how
    /// many times larger a cell is than at the session's start.
    drawn: HashMap<CardId, (u16, Zoom)>,
    /// The same of the cells each card was made for, and of those a card
    /// made now is.
    made: HashMap<CardId, Zoom>,
    now: Zoom,
    /// Those not told of yet.
    told: Vec<CardId>,
    /// Cards first known since [`Cards::take_known`], by both names.
    new: Vec<(CardId, String)>,
    /// Cards drawn again in a new theme since [`Cards::take_redrawn`].
    redrawn: Vec<CardId>,
}

/// A card's id from its id as typed.
pub fn card_id(id: &str) -> CardId {
    tiles_term::compose::card_id(id).unwrap_or(1)
}

impl<P: Pictures> Cards<P> {
    /// The cards in `cache_dir` that session `session` made.
    pub fn new(pictures: P, cache_dir: &std::path::Path, session: u64) -> Self {
        Self {
            pictures,
            owner: Some((cache_dir.join("cards"), session)),
            ids: HashMap::new(),
            foreign: HashSet::new(),
            missing: false,
            fitted: HashMap::new(),
            unfit: HashSet::new(),
            drawn: HashMap::new(),
            made: HashMap::new(),
            now: (1.0, 1.0),
            told: Vec::new(),
            new: Vec::new(),
            redrawn: Vec::new(),
        }
    }

    /// The cards first known since the last call, each by its id and its
    /// id as typed.
    pub fn take_known(&mut self) -> Vec<(CardId, String)> {
        std::mem::take(&mut self.new)
    }

    /// The cards drawn again in a new theme since the last call.
    pub fn take_redrawn(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.redrawn)
    }

    /// The server makes cards from here on for cells `zoom` times as large
    /// as at the session's start.
    pub fn makes_for(&mut self, zoom: Zoom) {
        self.now = zoom;
    }

    /// Card `id` was drawn again for the window: `picture`, `cols` columns
    /// wide on its own rows, or `None` where it cannot be, as a card drawn
    /// from Omni rows, when its last picture stays. Whether the pipe is told:
    /// of every picture, and of a card that cannot be drawn again only the
    /// first time since its last picture, its later failures changing
    /// nothing shown.
    #[must_use]
    pub fn fit(&mut self, id: &str, picture: Option<(Vec<u8>, u16)>) -> bool {
        let card = card_id(id);
        let tell = match picture {
            Some((png, cols)) => {
                self.fitted.insert(card, (Arc::new(png), cols));
                self.unfit.remove(&card);
                true
            }
            None => self.unfit.insert(card),
        };
        if tell {
            self.told.push(card);
        }
        tell
    }

    /// Whether a card of `shown` is not drawn, nor being drawn, for the
    /// columns it is shown at on cells `zoom` times as large.
    pub fn undrawn(&mut self, shown: &[(CardId, u16, u16)], zoom: Zoom) -> bool {
        shown
            .iter()
            .any(|(card, cols, _)| self.drawn_for(*card) != Some((*cols, zoom)))
    }

    /// What card `card` was drawn for: its own columns until it was drawn
    /// again. `None` for one whose name is not known.
    fn drawn_for(&mut self, card: CardId) -> Option<(u16, Zoom)> {
        if let Some(drawn) = self.drawn.get(&card) {
            return Some(*drawn);
        }
        let id = self.ids.get(&card)?.clone();
        Some((self.pictures.card(&id)?.cols, self.made_for(card)))
    }

    /// How large the cells were that `card` was made for.
    fn made_for(&self, card: CardId) -> Zoom {
        self.made.get(&card).copied().unwrap_or((1.0, 1.0))
    }

    /// The cards of `shown` to draw, by their ids as typed, with the columns
    /// and rows they are shown at. Those still being drawn are named again:
    /// a new request takes the last one's place.
    pub fn ask(&mut self, shown: &[(CardId, u16, u16)], zoom: Zoom) -> Vec<Wanted> {
        let mut out = Vec::new();
        for (card, cols, rows) in shown {
            let done = self.fitted.get(card).map(|f| f.1) == Some(*cols);
            if self.drawn_for(*card) == Some((*cols, zoom))
                && (done || !self.drawn.contains_key(card))
            {
                continue;
            }
            let Some(id) = self.ids.get(card) else {
                continue;
            };
            let made = self.made_for(*card);
            let by = (zoom.0 / made.0, zoom.1 / made.1);
            out.push((id.clone(), *cols, *rows, by));
            self.drawn.insert(*card, (*cols, zoom));
        }
        out
    }

    /// The cards known so far.
    pub fn known(&self) -> Vec<CardId> {
        self.ids.keys().copied().collect()
    }

    /// Card `id`'s file. Only a plain file of an ordinary size is opened: a
    /// FIFO put under its name would wait for a writer for ever.
    fn meta(&self, id: &str) -> Option<serde_json::Value> {
        let (cards, _) = self.owner.as_ref()?;
        crate::wrap::pictures::read_geometry(cards, id)
            .ok()
            .flatten()
    }

    /// Whether the cache holds card `id` for another session. An answer
    /// that can change is not kept.
    fn foreign(&mut self, id: &str) -> bool {
        if self.foreign.contains(id) {
            return true;
        }
        let Some((_, session)) = &self.owner else {
            return false;
        };
        let session = *session;
        let foreign = self.meta(id).is_some_and(|meta| {
            meta.get("session")
                .and_then(serde_json::Value::as_str)
                .and_then(|s| u64::from_str_radix(s, 16).ok())
                != Some(session)
        });
        if foreign && self.foreign.len() < 4096 {
            self.foreign.insert(id.to_string());
        }
        foreign
    }
}

impl<P: Pictures> Art for Cards<P> {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let id = self.ids.get(&card)?.clone();
        let info = self.pictures.card(&id)?;
        let count = count.min(info.rows.checked_sub(first)?);
        let frame = u16::from(step);
        if frame + 1 < info.frames {
            return self.pictures.frame_band_png(&id, frame, first, count);
        }
        if let Some((png, _)) = self.fitted.get(&card) {
            return super::refit::band(png, info.rows, first, count);
        }
        if first == 0 && count == info.rows {
            return Some(info.png.as_ref().clone());
        }
        self.pictures.band_png(&id, first, count)
    }

    /// [`Art::png`]'s bytes made by whoever calls the work (ADR-199): a
    /// frame's band, a card drawn again for the window or the settled
    /// card's band, decoded, cut and encoded there; the cached picture as
    /// it is where the whole card shows.
    fn png_work(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Work> {
        let id = self.ids.get(&card)?.clone();
        let info = self.pictures.card(&id)?;
        let count = count.min(info.rows.checked_sub(first)?);
        let frame = u16::from(step);
        if frame + 1 < info.frames {
            return self.pictures.png_work(&id, Some(frame), first, count);
        }
        if let Some((png, _)) = self.fitted.get(&card) {
            let (png, rows) = (Arc::clone(png), info.rows);
            return Some(Box::new(move || {
                super::refit::band(&png, rows, first, count)
            }));
        }
        if first == 0 && count == info.rows {
            let png = Arc::clone(&info.png);
            return Some(Box::new(move || Some(png.as_ref().clone())));
        }
        self.pictures.png_work(&id, None, first, count)
    }

    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        let id = self.ids.get(&card)?.clone();
        let own = self.pictures.card(&id)?;
        let cols = self.fitted.get(&card).map_or(own.cols, |f| f.1);
        Some((cols, own.rows))
    }

    /// Drawn for `cols` columns already, or on its way unless a drawing
    /// of it for the window came to nothing since the last that came.
    fn settles_at(&mut self, card: CardId, cols: u16) -> bool {
        self.fitted.get(&card).is_some_and(|f| f.1 == cols) || !self.unfit.contains(&card)
    }

    fn frames(&mut self, card: CardId) -> Option<u16> {
        let id = self.ids.get(&card)?.clone();
        Some(self.pictures.card(&id)?.frames)
    }

    fn text(&mut self, card: CardId) -> Vec<String> {
        let Some(id) = self.ids.get(&card).cloned() else {
            return Vec::new();
        };
        let card = self.pictures.card(&id);
        card.map(|c| c.text.to_vec()).unwrap_or_default()
    }

    /// The settled card's rows from its pixels as decoded once; an entrance
    /// frame or a card drawn again for the window from its PNG.
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let id = self.ids.get(&card)?.clone();
        let info = self.pictures.card(&id)?;
        let count = count.min(info.rows.checked_sub(first)?);
        let frame = u16::from(step);
        if frame + 1 >= info.frames && !self.fitted.contains_key(&card) {
            return self.pictures.band(&id, first, count);
        }
        crate::wrap::pictures::decode(&self.png(card, step, first, count)?)
    }

    /// [`Art::rgba`]'s pixels for the thread that makes pictures (ADR-144):
    /// a frame's file, a card drawn again for the window, or the settled
    /// card, read and decoded there. A frame that gives none where it is
    /// read gives the settled card's, as one not there does.
    fn source(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Source> {
        let id = self.ids.get(&card)?.clone();
        let info = self.pictures.card(&id)?;
        let count = count.min(info.rows.checked_sub(first)?);
        let frame = u16::from(step);
        let settled = if let Some((png, _)) = self.fitted.get(&card) {
            let (png, rows) = (Arc::clone(png), info.rows);
            Some(Box::new(move || {
                crate::wrap::pictures::decode(&super::refit::band(&png, rows, first, count)?)
            }) as Source)
        } else {
            self.pictures.band_source(&id, first, count)
        };
        if frame + 1 < info.frames
            && let Some(step) = self.pictures.frame_source(&id, frame, first, count)
        {
            return Some(Box::new(move || step().or_else(|| settled?())));
        }
        settled
    }
}

impl<P: Pictures> Deck for Cards<P> {
    fn card(&mut self, id: &str) -> Option<Card> {
        if let Some(info) = self.pictures.card(id) {
            let image = card_id(id);
            if self.ids.insert(image, id.to_string()).is_none() && self.new.len() < 4096 {
                self.new.push((image, id.to_string()));
            }
            let now = self.now;
            self.made.entry(image).or_insert(now);
            return Some(Card {
                id: image,
                cols: info.cols,
                rows: info.rows,
            });
        }
        self.missing |= !self.foreign(id);
        None
    }

    fn missing(&mut self) -> bool {
        std::mem::take(&mut self.missing)
    }

    fn fresh(&mut self) -> Vec<CardId> {
        let mut ids = self.pictures.fresh();
        // A new theme's picture is of the card's own size.
        let redrawn = self.pictures.redrawn();
        for id in &redrawn {
            self.fitted.remove(&card_id(id));
            self.drawn.remove(&card_id(id));
            if self.redrawn.len() < 4096 {
                self.redrawn.push(card_id(id));
            }
        }
        ids.extend(redrawn);
        let mut cards: Vec<CardId> = ids
            .iter()
            .filter_map(|id| self.card(id).map(|c| c.id))
            .collect();
        cards.append(&mut self.told);
        cards
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tiles_term::compose::pipe::Deck as _;
    use tiles_term::compose::types::Art as _;
    use tiles_term::image::Rgba;

    use super::{Cards, card_id};
    use crate::wrap::pictures::{CardInfo, Pictures};

    /// A card with this many entrance frames.
    struct One(u16);

    impl Pictures for One {
        fn card(&mut self, id: &str) -> Option<CardInfo> {
            (id == "5fab86").then(|| CardInfo {
                cols: 60,
                rows: 22,
                png: Arc::new(b"settled".to_vec()),
                frames: self.0,
                text: ["▍ Signups".into(), "  PNG: /c/5fab86.png".into()].into(),
            })
        }
        fn band(&mut self, _: &str, first: u16, count: u16) -> Option<Rgba> {
            Rgba::new(
                u32::from(first),
                u32::from(count),
                vec![0; usize::from(first * count) * 4],
            )
        }
        fn band_png(&mut self, _: &str, first: u16, count: u16) -> Option<Vec<u8>> {
            Some(format!("band {first}+{count}").into_bytes())
        }
        fn frame_band_png(&mut self, _: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>> {
            Some(format!("frame {n} {first}+{count}").into_bytes())
        }
        fn fresh(&mut self) -> Vec<String> {
            vec!["5fab86".to_string(), "000000".to_string()]
        }
        fn redrawn(&mut self) -> Vec<String> {
            Vec::new()
        }
    }

    #[test]
    fn a_fifo_under_a_cards_name_is_not_opened_and_freezes_nothing() {
        let dir = std::env::temp_dir().join(format!("tiles-art-fifo-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        let path = dir.join("cards/a1b2c3.json");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        let (tell, told) = std::sync::mpsc::channel();
        let at = dir.clone();
        std::thread::spawn(move || {
            let mut cards = Cards::new(One(10), &at, 7);
            let found = cards.card("a1b2c3").is_some();
            let _ = tell.send((found, cards.missing()));
        });
        let (found, missing) = told
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the reader waits on the FIFO");
        assert!(!found && missing, "not a card, and it may still come");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir.join("cards")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_dashboard_has_its_own_frames_and_a_step_is_one_of_them() {
        // 28 frames, staggered, where one card has 10: main plays them all.
        let mut cards = Cards::new(One(28), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        assert_eq!(cards.frames(id), None, "not listed yet");
        cards.fresh();
        assert_eq!(cards.frames(id), Some(28));
        for step in 0..27 {
            let want = format!("frame {step} 0+22").into_bytes();
            assert_eq!(cards.png(id, step, 0, 22), Some(want));
        }
        assert_eq!(cards.png(id, 27, 0, 22), Some(b"settled".to_vec()));
    }

    #[test]
    fn a_step_is_the_engines_frame_and_past_the_last_is_the_settled_card() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        assert_eq!(cards.png(id, 9, 0, 22), None, "not listed yet");
        assert_eq!(cards.fresh(), [id], "a card that cannot be read is not");
        assert!(cards.missing(), "but may come");
        assert!(!cards.missing(), "told once");
        let png = |c: &mut Cards<One>, step, first, count| {
            String::from_utf8(c.png(id, step, first, count).unwrap_or_default()).unwrap()
        };
        assert_eq!(png(&mut cards, 1, 0, 22), "frame 1 0+22");
        assert_eq!(png(&mut cards, 8, 3, 99), "frame 8 3+19", "cut to the card");
        assert_eq!(png(&mut cards, 9, 0, 22), "settled");
        assert_eq!(png(&mut cards, u8::MAX, 2, 4), "band 2+4");
        assert_eq!(cards.png(id, 0, 23, 1), None);
        assert_eq!(cards.size(id), Some((60, 22)));
    }

    #[test]
    fn pixels_of_the_settled_card_are_its_own_and_of_a_frame_its_pngs() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        let _ = cards.fresh();
        let size = |r: Option<Rgba>| r.map(|r| (r.width, r.height));
        assert_eq!(size(cards.rgba(id, u8::MAX, 2, 4)), Some((2, 4)));
        assert_eq!(size(cards.rgba(id, 9, 3, 99)), Some((3, 19)), "cut");
        // The stand-in's frames are no PNG.
        assert_eq!(cards.rgba(id, 1, 0, 22), None);
        assert_eq!(cards.rgba(id, u8::MAX, 23, 1), None);
    }

    /// A frame there when looked for that gives no pixels where it is read,
    /// on the thread that makes pictures (ADR-144), shows the settled card,
    /// as it did when each was made in its frame: the stand-in's frames are
    /// no PNG.
    #[test]
    fn a_frame_that_gives_no_pixels_where_it_is_read_gives_the_settled_cards() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        let _ = cards.fresh();
        let source = cards.source(id, 1, 2, 4).expect("a frame's source");
        let pixels = std::thread::spawn(source).join().unwrap();
        assert_eq!(
            pixels.map(|r| (r.width, r.height)),
            Some((2, 4)),
            "the settled card's rows"
        );
    }

    /// The work the cut-picture route hands the maker (ADR-199) gives, on
    /// another thread, the bytes [`Art::png`] gives in a frame: an entrance
    /// frame's band, the settled card's band, the cached picture where the
    /// whole card shows, and a card drawn again for the window's band.
    #[test]
    fn a_pictures_work_gives_the_bytes_of_its_png() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        let _ = cards.fresh();
        let away = |cards: &mut Cards<One>, step, first, count| {
            let work = cards.png_work(id, step, first, count).expect("a work");
            std::thread::spawn(work).join().unwrap()
        };
        for (step, first, count) in [(1, 1, 21), (8, 3, 99), (9, 1, 21), (u8::MAX, 1, 21)] {
            let here = cards.png(id, step, first, count);
            assert!(here.is_some());
            assert_eq!(
                away(&mut cards, step, first, count),
                here,
                "{step} {first}+{count}"
            );
        }
        assert_eq!(away(&mut cards, u8::MAX, 0, 22), Some(b"settled".to_vec()));
        assert!(cards.png_work(id, 0, 23, 1).is_none(), "past the card");
        let narrow = crate::wrap::pictures::flat_png(40, 44, (10, 20, 30)).unwrap();
        assert!(cards.fit("5fab86", Some((narrow, 40))));
        let here = cards.png(id, u8::MAX, 1, 21);
        assert!(here.is_some(), "a band of the picture drawn again");
        assert_eq!(away(&mut cards, u8::MAX, 1, 21), here);
    }

    #[test]
    fn a_card_made_after_the_font_grew_is_not_grown_again() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        // The window's cell is twice what it was, and the server knows.
        let two = (2.0, 2.0);
        cards.makes_for(two);
        let id = cards.fresh()[0];
        assert!(!cards.undrawn(&[(id, 60, 22)], two), "made for these cells");
        assert_eq!(cards.ask(&[(id, 60, 22)], two), []);
        // Small again, the same card is half as large a drawing.
        let one = (1.0, 1.0);
        assert!(cards.undrawn(&[(id, 60, 22)], one));
        cards.makes_for(one);
        let half = ("5fab86".to_string(), 60, 22, (0.5, 0.5));
        assert_eq!(cards.ask(&[(id, 60, 22)], one), [half], "found once");
        // A card the server made with no word of the larger cell.
        let mut old = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = old.fresh()[0];
        let grown = ("5fab86".to_string(), 60, 22, two);
        assert_eq!(old.ask(&[(id, 60, 22)], two), [grown]);
    }

    #[test]
    fn a_card_drawn_again_is_told_once_and_replaces_the_settled_picture() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        assert_eq!(cards.fresh(), [id]);
        let one = (1.0, 1.0);
        assert!(!cards.undrawn(&[(id, 60, 22)], one), "its own columns");
        assert_eq!(cards.ask(&[(id, 60, 22)], one), []);
        assert!(cards.undrawn(&[(id, 60, 22)], (0.5, 0.5)), "a smaller cell");
        assert!(cards.undrawn(&[(id, 40, 22)], one));
        let named = [("5fab86".to_string(), 40, 22, one)];
        assert_eq!(cards.ask(&[(id, 40, 22)], one), named);
        assert!(!cards.undrawn(&[(id, 40, 22)], one), "being drawn");
        assert_eq!(cards.ask(&[(id, 40, 22)], one), named, "and not yet there");
        assert!(cards.fit("5fab86", Some((b"narrow".to_vec(), 40))));
        assert_eq!(
            cards.fresh(),
            [id, id],
            "listed by the fake, and drawn again"
        );
        assert_eq!(cards.fresh(), [id], "told once");
        assert_eq!(cards.size(id), Some((40, 22)));
        assert_eq!(cards.card("5fab86").map(|c| c.cols), Some(60), "its own");
        assert_eq!(cards.png(id, u8::MAX, 0, 22), Some(b"narrow".to_vec()));
        assert_eq!(cards.ask(&[(id, 40, 22)], one), [], "drawn for it already");
        assert_eq!(cards.ask(&[(id, 60, 22)], one).len(), 1, "wider again");
    }

    /// A card narrowed settles at its new width while its drawing for it is
    /// on its way, or once it came; not once a drawing came to nothing, as
    /// for a card drawn from Omni rows, until one comes.
    #[test]
    fn a_card_that_cannot_be_drawn_again_does_not_settle_at_its_new_width() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        assert_eq!(cards.fresh(), [id]);
        assert!(cards.settles_at(id, 60), "its own columns");
        let one = (1.0, 1.0);
        assert_eq!(cards.ask(&[(id, 40, 22)], one).len(), 1);
        assert!(cards.settles_at(id, 40), "being drawn for them");
        assert!(cards.fit("5fab86", None), "told it stays");
        assert_eq!(cards.fresh(), [id, id], "listed by the fake, and told");
        assert!(!cards.settles_at(id, 40), "never drawn for them");
        assert_eq!(cards.size(id), Some((60, 22)), "its last picture's");
        assert_eq!(cards.ask(&[(id, 30, 22)], one).len(), 1);
        assert!(
            !cards.settles_at(id, 30),
            "nor taken to be once asked again"
        );
        assert!(cards.fit("5fab86", Some((b"narrow".to_vec(), 30))));
        assert!(cards.settles_at(id, 30), "drawn for them");
        assert_eq!(cards.ask(&[(id, 40, 22)], one).len(), 1);
        assert!(cards.settles_at(id, 40), "and on its way for others again");
    }

    /// A window dragged with a card drawn from Omni rows on screen: it is
    /// asked for at each width and each drawing comes to nothing. Only the
    /// first is told, so the pipe places it again once and not at each
    /// width; a picture that comes at last is told, and a failure after it
    /// once more.
    #[test]
    fn a_card_that_never_draws_again_is_told_once_in_a_drag() {
        let mut cards = Cards::new(One(10), std::path::Path::new("/nowhere"), 7);
        let id = card_id("5fab86");
        assert_eq!(cards.fresh(), [id]);
        let one = (1.0, 1.0);
        let mut told = Vec::new();
        for cols in [55, 50, 45, 40] {
            assert_eq!(cards.ask(&[(id, cols, 22)], one).len(), 1, "{cols}");
            told.push(cards.fit("5fab86", None));
        }
        assert_eq!(told, [true, false, false, false]);
        assert_eq!(cards.fresh(), [id, id], "listed by the fake, told once");
        assert_eq!(cards.fresh(), [id], "listed by the fake only");
        assert!(cards.fit("5fab86", Some((b"narrow".to_vec(), 40))));
        assert!(cards.fit("5fab86", None), "unfit again after a picture");
        assert!(!cards.fit("5fab86", None));
    }
}
