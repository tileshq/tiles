//! Cards from the card cache, decoded and cut for the composed screen's sinks.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use tiles_term::compose::types::{Source, Work};
use tiles_term::image::Rgba;

/// A card the composed screen can draw.
#[derive(Debug, Clone)]
pub struct CardInfo {
    /// Columns the card covers: its picture's, or in a session that draws
    /// each card as text its text's (the geometry's `block`).
    pub cols: u16,
    /// Rows the card covers, likewise.
    pub rows: u16,
    /// The whole card as PNG; empty in a session that draws each card as
    /// text, which never sends one.
    pub png: Arc<Vec<u8>>,
    /// Entrance frames in the cache beside it
    /// ([`Pictures::frame_band_png`]).
    pub frames: u16,
    /// The card as lines of text, for a terminal that shows no picture: the
    /// geometry's `text`, at most [`MAX_TEXT_LINES`] lines, shared by
    /// every copy of this.
    pub text: Arc<[String]>,
}

/// Most lines of a card's text read from its geometry: as many as the
/// server writes.
pub const MAX_TEXT_LINES: usize = tiles_term::fallback::MAX_TEXT_LINES;

/// Where the composed screen gets cards.
pub trait Pictures {
    /// Card `id`, if it was made on this machine.
    fn card(&mut self, id: &str) -> Option<CardInfo>;
    /// Rows `first` to `first + count` (card rows, from 0) of card `id` as
    /// pixels.
    fn band(&mut self, id: &str, first: u16, count: u16) -> Option<Rgba>;
    /// [`Pictures::band`] as PNG.
    fn band_png(&mut self, id: &str, first: u16, count: u16) -> Option<Vec<u8>>;
    /// Rows `first` to `first + count` (card rows, from 0) of card `id`'s
    /// entrance frame `n` as PNG: the frame's own file when that is all of
    /// it.
    fn frame_band_png(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>>;
    /// [`Pictures::band`] for another thread to have: what is cheap had
    /// now, the reading and decoding left to whoever calls it (ADR-144).
    /// Here all had now.
    fn band_source(&mut self, id: &str, first: u16, count: u16) -> Option<Source> {
        let band = self.band(id, first, count)?;
        Some(Box::new(move || Some(band)))
    }
    /// [`Pictures::frame_band_png`]'s pixels as [`Pictures::band_source`]
    /// has the card's. Here the PNG had now.
    fn frame_source(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Source> {
        let png = self.frame_band_png(id, n, first, count)?;
        Some(Box::new(move || decode(&png)))
    }
    /// [`Pictures::band_png`], or of entrance frame `frame`
    /// [`Pictures::frame_band_png`], for another thread to make, the same
    /// bytes: what is cheap had now, the reading, decoding, cutting and
    /// encoding left to the work (ADR-199). Here all had now.
    fn png_work(&mut self, id: &str, frame: Option<u16>, first: u16, count: u16) -> Option<Work> {
        let png = match frame {
            Some(n) => self.frame_band_png(id, n, first, count),
            None => self.band_png(id, first, count),
        }?;
        Some(Box::new(move || Some(png)))
    }
    /// Cards that arrived in the cache since the last call, so their
    /// pictures go to the terminal before their blocks are typed.
    fn fresh(&mut self) -> Vec<String>;
    /// Cards [`Pictures::fresh`] listed before whose picture has been drawn
    /// again under the same id since, such as in a new theme.
    fn redrawn(&mut self) -> Vec<String>;
}

/// The pixel rows card rows `first` (from 0) to `first + count` take of a
/// picture `height` pixels high of a card of `rows` rows: the first and how
/// many. Card row `k` starts at `round(k * height / rows)`, so every pixel
/// row is in exactly one card row and the last ends at `height`.
pub(crate) fn row_span(height: u32, rows: u16, first: u16, count: u16) -> (u32, u32) {
    let rows = u64::from(rows.max(1));
    let at = |k: u16| {
        let k = u64::from(k).min(rows);
        u32::try_from((2 * k * u64::from(height) + rows) / (2 * rows)).unwrap_or(height)
    };
    let top = at(first);
    (top, at(first.saturating_add(count)) - top)
}

/// Largest card file the wrapper reads.
const MAX_CARD_BYTES: u64 = 16 * 1024 * 1024;

/// Largest geometry file read.
const MAX_META_BYTES: u64 = 64 * 1024;

/// Most entrance frames the wrapper reads for one card.
const MAX_FRAMES: u16 = 60;

/// How long the card folder keeps being listed under one modified time with
/// a part of a second: ten of the longest steps such a clock takes (10 ms on
/// Linux).
const SETTLED: Duration = Duration::from_millis(100);

/// The same for a modified time with no part of a second, which a file
/// system that keeps whole seconds gives: FAT's steps are the longest, 2 s.
const SETTLED_WHOLE: Duration = Duration::from_millis(2100);

/// How far the wall clock must fall behind this process's steady clock
/// between two looks to be taken as set back. The two are read a moment
/// apart, so a look held up between them can seem set back by as long, at
/// the cost of the listings of a set back.
pub(crate) const SET_BACK: Duration = Duration::from_millis(10);

/// How long the card folder keeps being listed under modified time `at`.
fn settled(at: SystemTime) -> Duration {
    let since = at.duration_since(SystemTime::UNIX_EPOCH);
    if since.unwrap_or_else(|e| e.duration()).subsec_nanos() == 0 {
        SETTLED_WHOLE
    } else {
        SETTLED
    }
}

/// Whether the card folder needs listing, from its modified time.
///
/// That time moves in the steps of the file system's clock, so a card
/// renamed in within the step of a listing leaves it as it was. An equal
/// time therefore means nothing changed only once a listing began
/// [`settled`] after the time was first read: the step is over by then. The
/// wait runs on this process's steady clock, so a folder time ahead of or
/// behind the wall clock waits no longer and no less. A wall clock set back
/// takes the file system's clock back with it, so it can stamp the folder's
/// time again however long that was waited on, once the wall clock reads
/// that time and until it reads [`settled`] past it. A look that finds the
/// wall clock set back, by any step, therefore lists the folder: it may
/// have been stamped so since the last look, by a clock set back more than
/// once between them. After it, the folder is listed at every look that
/// finds the wall clock in that window, and at the first past it: one
/// listing a frame for at most about [`settled`] (2.1 s, or 100 ms for a
/// time with a part of a second) per set back. While the wall clock reads
/// earlier, a card renamed in stamps an earlier time, which is a change and
/// listed as one.
#[derive(Default)]
pub(crate) struct Gate {
    at: Option<SystemTime>,
    /// When `at` was first read, until it has settled.
    first: Option<Instant>,
    /// The wall clock as last read, and when on the steady clock.
    wall: Option<(SystemTime, Instant)>,
    /// Since the wall clock was set back, until it reads past `at` settled.
    behind: bool,
    /// Since a look found the wall clock set back, until the folder is
    /// listed.
    jumped: bool,
}

impl Gate {
    /// Tells the gate the wall clock reads `wall` at `now`, before a look.
    /// A set back since the last reading has the folder listed at this look,
    /// and while the wall clock reads from its time until that time settled.
    pub(crate) fn clock(&mut self, wall: SystemTime, now: Instant) {
        let Some((last, then)) = self.wall.replace((wall, now)) else {
            return;
        };
        let expected = last.checked_add(now.saturating_duration_since(then));
        if expected.is_some_and(|e| e.duration_since(wall).is_ok_and(|back| back > SET_BACK)) {
            self.behind = true;
            self.jumped = true;
        }
    }

    /// Whether to list the folder at `now`, taken after its modified time
    /// `changed` was read and before the listing begins.
    pub(crate) fn due(&mut self, changed: Option<SystemTime>, now: Instant) -> bool {
        let Some(at) = changed else {
            return false;
        };
        let jumped = std::mem::take(&mut self.jumped);
        if self.at != changed {
            self.at = changed;
            self.first = Some(now);
            return true;
        }
        let wall = self.wall.map(|(wall, _)| wall);
        let stamped = jumped || (self.behind && wall.is_some_and(|wall| wall >= at));
        let end = at.checked_add(settled(at));
        self.behind &= wall.is_some_and(|wall| end.is_some_and(|end| wall < end));
        let Some(first) = self.first else {
            return stamped;
        };
        if now.duration_since(first) >= settled(at) {
            self.first = None;
        }
        true
    }
}

/// A plain file's bytes; `None` for one over `max` bytes and for anything
/// else under its name, which is never opened: opening a FIFO waits for a
/// writer.
///
/// # Errors
///
/// When it cannot be read now.
fn read_file(path: &std::path::Path, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    if !std::fs::metadata(path)?.is_file() {
        return Ok(None);
    }
    // A FIFO put there since the look above does not wait either.
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    let read = file.take(max + 1).read_to_end(&mut bytes)?;
    Ok((read as u64 <= max).then_some(bytes))
}

/// The first `most` bytes of the regular file at `path`, or as many as it
/// has, read as [`read_file`] reads: `None` when it is no regular file or is
/// larger than a card may be.
///
/// # Errors
///
/// When it cannot be read now.
fn read_head(path: &std::path::Path, most: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    if !std::fs::metadata(path)?.is_file() {
        return Ok(None);
    }
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_CARD_BYTES {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// One line of a card's text as read from its geometry: printable, at
/// most 300 characters, the spaces it starts with kept, since they set a
/// value under its title.
fn text_line(line: &str) -> String {
    tiles_term::sanitize::run(line.trim_end(), 300)
}

/// The geometry file of card `id` in `cards`; `None` when what is there can
/// be none.
///
/// # Errors
///
/// When it cannot be read now.
pub(crate) fn read_geometry(
    cards: &std::path::Path,
    id: &str,
) -> std::io::Result<Option<serde_json::Value>> {
    let bytes = read_file(&cards.join(format!("{id}.json")), MAX_META_BYTES)?;
    Ok(bytes.and_then(|b| serde_json::from_slice(&b).ok()))
}

/// One writing of a card's geometry. Two can share a time, in one step of
/// the file system's clock, but a card drawn again is renamed over the first
/// while it is still there, so its file has another inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// When it was written.
    pub written: SystemTime,
    inode: u64,
}

impl Stamp {
    fn of(meta: &std::fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt as _;
        Some(Self {
            written: meta.modified().ok()?,
            inode: meta.ino(),
        })
    }

    /// A stamp of time `written`.
    #[cfg(test)]
    pub(crate) fn at(written: SystemTime) -> Self {
        Self { written, inode: 1 }
    }
}

/// The card folder, listed only when it may have changed.
pub(crate) struct Folder {
    /// The folder.
    pub(crate) cards: PathBuf,
    gate: Gate,
}

impl Folder {
    /// Folder `cards`, not yet listed.
    pub(crate) fn new(cards: PathBuf) -> Self {
        Self {
            cards,
            gate: Gate::default(),
        }
    }

    /// As if its time had been first read long enough ago that the next
    /// listing is the last under it.
    #[cfg(test)]
    pub(crate) fn settle(&mut self) {
        self.gate.first = Instant::now().checked_sub(SETTLED_WHOLE);
    }

    /// Each card's geometry file, with its stamp; none when the
    /// folder cannot have changed since the last listing, or cannot be
    /// listed.
    pub(crate) fn listing(&mut self) -> Vec<(String, Stamp)> {
        let changed = std::fs::metadata(&self.cards).and_then(|m| m.modified());
        let now = Instant::now();
        self.listing_after(changed.ok(), SystemTime::now(), now)
    }

    /// [`Folder::listing`] with the wall clock reading `wall` at `now` on
    /// this process's steady clock.
    // Called only by the card-relay model test (`tear/relay.rs`).
    #[allow(dead_code)]
    pub(crate) fn listing_at(&mut self, wall: SystemTime, now: Instant) -> Vec<(String, Stamp)> {
        let changed = std::fs::metadata(&self.cards).and_then(|m| m.modified());
        self.listing_after(changed.ok(), wall, now)
    }

    /// [`Folder::listing`] once the folder's time `changed` is read, with
    /// the wall clock reading `wall` at `now`, both read after it.
    fn listing_after(
        &mut self,
        changed: Option<SystemTime>,
        wall: SystemTime,
        now: Instant,
    ) -> Vec<(String, Stamp)> {
        self.gate.clock(wall, now);
        if !self.gate.due(changed, now) {
            return Vec::new();
        }
        let Ok(entries) = std::fs::read_dir(&self.cards) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().is_none_or(|x| x != "json") {
                    return None;
                }
                let id = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| tiles_term::block::is_card_id(s))?;
                let stamp = Stamp::of(&entry.metadata().ok()?)?;
                Some((id.to_string(), stamp))
            })
            .collect()
    }
}

/// A card as it was last listed.
#[derive(Clone, Copy)]
struct Listed {
    /// Its geometry's stamp.
    stamp: Stamp,
    /// Whether its geometry named this session.
    ours: bool,
}

/// Cards read from `<cache>/cards/<id>.png` and `<id>.json`, and their
/// entrance frames from `<id>-anim-NN.png`.
pub struct CachePictures {
    folder: Folder,
    loaded: HashMap<String, Option<CardInfo>>,
    /// Each card's pixels as decoded once, here or by the thread a
    /// [`Pictures::band_source`] went to.
    pixels: Decoded,
    /// Each card listed so far, those from before the session among them.
    seen: HashMap<String, Listed>,
    /// This session's cards drawn again since the last call, such as in a
    /// new theme.
    redrawn: Vec<String>,
    session: u64,
    /// The session draws each card as text: a card covers its text's
    /// cells and its picture is never read whole.
    text: bool,
}

impl CachePictures {
    /// These cards for a session that draws each as text: each covers the
    /// cells of its text (the geometry's `block`, where the server wrote
    /// one), and of its picture only the header is read, since none is
    /// sent.
    #[must_use]
    pub fn for_text(mut self, text: bool) -> Self {
        self.text = text;
        self
    }

    /// Cards under `cache_dir`, drawing and sending ahead only those made
    /// for `session`, which has made none yet: a card in the folder now is
    /// known by this listing, not by its time against a clock, which can be
    /// set back or be a server's.
    pub fn new(cache_dir: &std::path::Path, session: u64) -> Self {
        let mut folder = Folder::new(cache_dir.join("cards"));
        let listing = folder.listing();
        Self::listed(folder, listing, session)
    }

    /// [`CachePictures::new`] with the wall clock reading `wall` at `now`
    /// on this process's steady clock.
    // Called only by the card-relay model test (`tear/relay.rs`).
    #[allow(dead_code)]
    pub(crate) fn new_at(
        cache_dir: &std::path::Path,
        session: u64,
        wall: SystemTime,
        now: Instant,
    ) -> Self {
        let mut folder = Folder::new(cache_dir.join("cards"));
        let listing = folder.listing_at(wall, now);
        Self::listed(folder, listing, session)
    }

    /// The reader of `folder`, whose first listing is `listing`.
    fn listed(folder: Folder, listing: Vec<(String, Stamp)>, session: u64) -> Self {
        let listed = |(id, stamp)| {
            let ours = false;
            (id, Listed { stamp, ours })
        };
        let seen = listing.into_iter().map(listed).collect();
        Self {
            folder,
            loaded: HashMap::new(),
            pixels: Decoded::default(),
            seen,
            redrawn: Vec::new(),
            session,
            text: false,
        }
    }

    /// Whether geometry `meta` names this session. The wrapper draws only
    /// such cards: a block naming any other, from an earlier session in
    /// scrollback, another `tiles run`, a file the harness shows or a model
    /// reply, is not drawn. Nor, in a session that draws text, is one that
    /// takes the text route: no block is typed for it.
    fn names_session(&self, meta: &serde_json::Value) -> bool {
        meta.get("session")
            .and_then(serde_json::Value::as_str)
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            == Some(self.session)
            && !(self.text && meta.get("text_route") == Some(&serde_json::Value::Bool(true)))
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        read_file(&self.folder.cards.join(name), MAX_CARD_BYTES).ok()?
    }

    /// The first bytes of file `name`, enough to tell a PNG by.
    fn head(&self, name: &str) -> Option<Vec<u8>> {
        read_head(&self.folder.cards.join(name), 24).ok()?
    }

    fn rgba(&mut self, id: &str) -> Option<Arc<Rgba>> {
        if let Some(p) = self.pixels.get(id) {
            return Some(p);
        }
        let card = self.card(id)?;
        let seen = self.pixels.dropped();
        let decoded = Arc::new(decode(&card.png)?);
        self.pixels.keep(id, &decoded, seen);
        Some(decoded)
    }
}

/// Cards' pixels as decoded, shared with the thread that makes pictures.
#[derive(Clone, Default)]
struct Decoded(Arc<Mutex<Kept>>);

/// What [`Decoded`] holds.
#[derive(Default)]
struct Kept {
    /// How many times a card was dropped.
    dropped: u64,
    pixels: HashMap<String, Arc<Rgba>>,
}

impl Decoded {
    fn get(&self, id: &str) -> Option<Arc<Rgba>> {
        self.0.lock().ok()?.pixels.get(id).cloned()
    }

    /// How many times a card was dropped so far.
    fn dropped(&self) -> u64 {
        self.0.lock().map_or(0, |d| d.dropped)
    }

    /// Keeps card `id`'s pixels, the last nine cards' at most, unless a
    /// card was dropped since `seen` [`Decoded::dropped`]: then they may be
    /// of its picture before it was drawn again.
    fn keep(&self, id: &str, pixels: &Arc<Rgba>, seen: u64) {
        if let Ok(mut d) = self.0.lock()
            && d.dropped == seen
        {
            if d.pixels.len() > 8 {
                d.pixels.clear();
            }
            d.pixels.insert(id.to_string(), Arc::clone(pixels));
        }
    }

    /// Drops card `id`'s pixels: it was drawn again.
    fn remove(&self, id: &str) {
        if let Ok(mut d) = self.0.lock() {
            d.dropped += 1;
            d.pixels.remove(id);
        }
    }
}

/// Rows `first` to `first + count` of a card of `rows` rows drawn as `img`,
/// at whole pixel rows ([`row_span`]).
fn rows_of(img: &Rgba, rows: u16, first: u16, count: u16) -> Rgba {
    let (top, height) = row_span(img.height, rows, first, count);
    img.rows(top, height)
}

/// Pixels as PNG.
fn encode(band: Rgba) -> Option<Vec<u8>> {
    tiles_engine::frame_png(&tiles_engine::Frame {
        width: i32::try_from(band.width).ok()?,
        height: i32::try_from(band.height).ok()?,
        rgba: band.data,
    })
}

/// A flat picture `w` by `h` pixels in one colour, as PNG.
#[cfg(test)]
pub(crate) fn flat_png(w: u32, h: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>> {
    let (iw, ih) = (i32::try_from(w).ok()?, i32::try_from(h).ok()?);
    if !(1..=MAX_SIDE).contains(&iw)
        || !(1..=MAX_SIDE).contains(&ih)
        || i64::from(iw) * i64::from(ih) > MAX_PIXELS
    {
        return None;
    }
    let pixel = [rgb.0, rgb.1, rgb.2, 255];
    tiles_engine::frame_png(&tiles_engine::Frame {
        width: iw,
        height: ih,
        rgba: pixel.repeat(usize::try_from(w).ok()? * usize::try_from(h).ok()?),
    })
}

/// Longest side of a card picture the wrapper decodes: the engine's widest
/// card (2400 CSS pixels) at the largest scale (4) fits with room to spare.
pub const MAX_SIDE: i32 = 16_384;
/// Most pixels the wrapper decodes, so a planted PNG whose header claims
/// 65535 by 65535 pixels is refused before 17 GB is allocated.
pub const MAX_PIXELS: i64 = 1 << 26;

/// PNG bytes as unpremultiplied RGBA, through Skia. `None` for a picture
/// larger than [`MAX_SIDE`] or [`MAX_PIXELS`].
pub fn decode(png: &[u8]) -> Option<Rgba> {
    let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(png))?;
    let (w, h) = (image.width(), image.height());
    if !(1..=MAX_SIDE).contains(&w)
        || !(1..=MAX_SIDE).contains(&h)
        || i64::from(w) * i64::from(h) > MAX_PIXELS
    {
        return None;
    }
    let info = skia_safe::ImageInfo::new(
        (w, h),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Unpremul,
        None,
    );
    let row = usize::try_from(w).ok()? * 4;
    let mut data = vec![0u8; row * usize::try_from(h).ok()?];
    image
        .read_pixels(
            &info,
            &mut data,
            row,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        )
        .then_some(())?;
    Rgba::new(u32::try_from(w).ok()?, u32::try_from(h).ok()?, data)
}

impl Pictures for CachePictures {
    fn card(&mut self, id: &str) -> Option<CardInfo> {
        if !tiles_term::block::is_card_id(id) {
            return None;
        }
        if let Some(c) = self.loaded.get(id) {
            return c.clone();
        }
        let meta = read_geometry(&self.folder.cards, id).ok().flatten();
        if let Some(meta) = &meta
            && !self.names_session(meta)
        {
            self.loaded.insert(id.to_string(), None);
            return None;
        }
        let info = (|| {
            let meta = meta?;
            let num = |k: &str| {
                meta.get(k)?
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .filter(|n| (1..=300).contains(n))
            };
            // Only a PNG is drawn, and a session that draws text holds
            // none: it sends none.
            let png = if self.text {
                tiles_term::image::png_size(&self.head(&format!("{id}.png"))?)?;
                Vec::new()
            } else {
                let png = self.read(&format!("{id}.png"))?;
                tiles_term::image::png_size(&png)?;
                png
            };
            // The cells of the card's text, where the server wrote them
            // for a session that draws text.
            let block = meta
                .get("block")
                .and_then(serde_json::Value::as_array)
                .filter(|b| self.text && b.len() == 2);
            let part = |n: usize| {
                block?
                    .get(n)?
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .filter(|n| (1..=300).contains(n))
            };
            let small = |k: &str| {
                meta.get(k)
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|n| u16::try_from(n).ok())
                    .unwrap_or(0)
            };
            let (cols, rows) = match (part(0), part(1)) {
                (Some(cols), Some(rows)) => (cols, rows),
                _ => (num("cols")?, num("rows")?),
            };
            Some(CardInfo {
                cols,
                rows: rows.min(tiles_term::block::MAX_ROWS),
                png: Arc::new(png),
                frames: small("frames").min(MAX_FRAMES),
                text: meta
                    .get("text")
                    .and_then(serde_json::Value::as_array)
                    .map(|lines| {
                        lines
                            .iter()
                            .filter_map(serde_json::Value::as_str)
                            .take(MAX_TEXT_LINES)
                            .map(text_line)
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })();
        // A card the block names but this machine never made is not drawn;
        // look again later in case it is still being written.
        if info.is_some() {
            self.loaded.insert(id.to_string(), info.clone());
        }
        info
    }

    fn band(&mut self, id: &str, first: u16, count: u16) -> Option<Rgba> {
        let card = self.card(id)?;
        let img = self.rgba(id)?;
        Some(rows_of(&img, card.rows, first, count))
    }

    /// The card's pixels as decoded once; where they are not yet, its PNG
    /// decoded by the source's caller and kept.
    fn band_source(&mut self, id: &str, first: u16, count: u16) -> Option<Source> {
        let card = self.card(id)?;
        let rows = card.rows;
        let (pixels, id) = (self.pixels.clone(), id.to_string());
        let (decoded, seen) = (pixels.get(&id), pixels.dropped());
        let png = decoded.is_none().then(|| Arc::clone(&card.png));
        Some(Box::new(move || {
            let img = if let Some(img) = decoded {
                img
            } else {
                let img = Arc::new(decode(&png?)?);
                pixels.keep(&id, &img, seen);
                img
            };
            Some(rows_of(&img, rows, first, count))
        }))
    }

    /// The frame's file read, decoded and cut by the source's caller. None
    /// where it is not there, as [`Pictures::frame_band_png`].
    fn frame_source(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Source> {
        let card = self.card(id)?;
        if n >= card.frames {
            return None;
        }
        let path = self.folder.cards.join(format!("{id}-anim-{n:02}.png"));
        if !std::fs::metadata(&path).ok()?.is_file() {
            return None;
        }
        let rows = card.rows;
        Some(Box::new(move || {
            let frame = decode(&read_file(&path, MAX_CARD_BYTES).ok()??)?;
            if first == 0 && count >= rows {
                return Some(frame);
            }
            Some(rows_of(&frame, rows, first, count))
        }))
    }

    fn band_png(&mut self, id: &str, first: u16, count: u16) -> Option<Vec<u8>> {
        encode(self.band(id, first, count)?)
    }

    /// The card's band as [`Pictures::band_png`] encodes it, from its
    /// pixels as decoded once or its PNG decoded by the work and kept; an
    /// entrance frame's band as [`Pictures::frame_band_png`] has it, its
    /// file read by the work, under the same limits. Only the card's
    /// geometry, had already, and whether the frame's file is there are
    /// looked at now.
    fn png_work(&mut self, id: &str, frame: Option<u16>, first: u16, count: u16) -> Option<Work> {
        let card = self.card(id)?;
        let rows = card.rows;
        if let Some(n) = frame {
            if n >= card.frames {
                return None;
            }
            let path = self.folder.cards.join(format!("{id}-anim-{n:02}.png"));
            if !std::fs::metadata(&path).ok()?.is_file() {
                return None;
            }
            return Some(Box::new(move || {
                let png = read_file(&path, MAX_CARD_BYTES).ok()??;
                if first == 0 && count >= rows {
                    return Some(png);
                }
                encode(rows_of(&decode(&png)?, rows, first, count))
            }));
        }
        let pixels = self.band_source(id, first, count)?;
        Some(Box::new(move || encode(pixels()?)))
    }

    fn frame_band_png(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>> {
        let card = self.card(id)?;
        if n >= card.frames {
            return None;
        }
        let png = self.read(&format!("{id}-anim-{n:02}.png"))?;
        if first == 0 && count >= card.rows {
            return Some(png);
        }
        encode(rows_of(&decode(&png)?, card.rows, first, count))
    }

    fn fresh(&mut self) -> Vec<String> {
        let listing = self.folder.listing();
        self.fresh_of(listing)
    }

    fn redrawn(&mut self) -> Vec<String> {
        std::mem::take(&mut self.redrawn)
    }
}

impl CachePictures {
    /// [`Pictures::fresh`] with the wall clock reading `wall` at `now` on
    /// this process's steady clock.
    // Called only by the card-relay model test (`tear/relay.rs`).
    #[allow(dead_code)]
    pub(crate) fn fresh_at(&mut self, wall: SystemTime, now: Instant) -> Vec<String> {
        let listing = self.folder.listing_at(wall, now);
        self.fresh_of(listing)
    }

    /// [`Pictures::fresh`] of the folder's listing `listing`.
    fn fresh_of(&mut self, listing: Vec<(String, Stamp)>) -> Vec<String> {
        // A card's geometry file is written last, after its picture and
        // frames. Another session's cards share the cache but never reach
        // this window.
        let mut out = Vec::new();
        for (id, stamp) in listing {
            let before = self.seen.get(&id).copied();
            if before.is_some_and(|b| b.stamp == stamp) {
                continue;
            }
            // One that cannot be read yet is read at the next listing.
            let Ok(meta) = read_geometry(&self.folder.cards, &id) else {
                continue;
            };
            let Some(meta) = meta else {
                // No geometry: not read again until it is written again.
                let ours = before.is_some_and(|b| b.ours);
                self.seen.insert(id, Listed { stamp, ours });
                continue;
            };
            let ours = self.names_session(&meta);
            self.seen.insert(id.clone(), Listed { stamp, ours });
            if before.is_some() {
                // Written again under its id: read it afresh.
                self.loaded.remove(&id);
                self.pixels.remove(&id);
            }
            if ours && before.is_some_and(|b| b.ours) {
                self.redrawn.push(id);
            } else if ours {
                out.push((stamp.written, id));
            }
        }
        // In the order they were written, as their tools returned: each
        // card's place is made under the one before it (ADR-238).
        out.sort();
        self.redrawn.sort();
        self.redrawn.dedup();
        out.into_iter().map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant, SystemTime};

    use super::Pictures as _;
    use super::{CachePictures, CardInfo, Folder, Gate, MAX_SIDE, decode};

    /// A card's picture's size in pixels.
    fn size_of(card: &CardInfo) -> (u32, u32) {
        tiles_term::image::png_size(&card.png).unwrap()
    }

    /// A PNG of one opaque white pixel's header and data, with its size
    /// claimed as `w` by `h`.
    fn png(w: u32, h: u32) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> u32 {
            let mut c = 0xffff_ffffu32;
            for b in bytes {
                c ^= u32::from(*b);
                for _ in 0..8 {
                    c = if c & 1 == 1 {
                        0xedb8_8320 ^ (c >> 1)
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
            let body = [kind, data].concat();
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let ihdr = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
        chunk(&mut out, b"IHDR", &ihdr);
        // zlib stored block holding one scanline: filter 0 and an RGB pixel.
        let idat = [
            0x78, 0x01, 0x01, 0x04, 0x00, 0xfb, 0xff, 0, 255, 255, 255, 0x05, 0xfe, 0x02, 0xfe,
        ];
        chunk(&mut out, b"IDAT", &idat);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn new_cards_are_listed_once_with_their_frames() {
        let dir = std::env::temp_dir().join(format!("tiles-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        let mut pictures = CachePictures::new(&dir, 7);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        std::fs::write(dir.join("cards/a1b2c3.png"), png(64, 32)).unwrap();
        std::fs::write(dir.join("cards/a1b2c3-anim-00.png"), b"f0").unwrap();
        std::fs::write(dir.join("cards/a1b2c3-anim-01.png"), b"f1").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(
            dir.join("cards/a1b2c3.json"),
            r#"{"cols": 4, "rows": 1, "frames": 2, "frame_ms": 39, "session": "0000000000000007"}"#,
        )
        .unwrap();
        // Another session's card in the same cache, and one made outside
        // any session, are not sent ahead.
        std::fs::write(dir.join("cards/d4e5f6.png"), png(64, 32)).unwrap();
        std::fs::write(
            dir.join("cards/d4e5f6.json"),
            r#"{"cols": 4, "rows": 1, "frames": 0, "frame_ms": 0, "session": "0000000000000008"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("cards/0a0b0c.png"), png(64, 32)).unwrap();
        std::fs::write(
            dir.join("cards/0a0b0c.json"),
            r#"{"cols": 4, "rows": 1, "frames": 0, "frame_ms": 0, "session": null}"#,
        )
        .unwrap();
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "listed once");
        let card = pictures.card("a1b2c3").unwrap();
        assert_eq!((size_of(&card), card.frames), ((64, 32), 2));
        let frame = |p: &mut CachePictures, n| p.frame_band_png("a1b2c3", n, 0, 1);
        assert_eq!(frame(&mut pictures, 0), Some(b"f0".to_vec()));
        assert_eq!(frame(&mut pictures, 1), Some(b"f1".to_vec()));
        std::fs::remove_file(dir.join("cards/a1b2c3-anim-01.png")).unwrap();
        assert_eq!(frame(&mut pictures, 1), None);
        let flat = super::flat_png(8, 4, (10, 10, 10)).unwrap();
        let rgba = decode(&flat).unwrap();
        assert_eq!(&rgba.data[..4], &[10, 10, 10, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A card's rows and a frame's, cut a row at a time, hold every pixel
    /// row once.
    #[test]
    fn a_card_whose_height_is_no_multiple_of_its_rows_loses_no_pixel_row() {
        let (dir, mut pictures) = folder("uneven");
        let cards = dir.join("cards");
        // Each pixel row's red is its number from the top.
        let rgba: Vec<u8> = (0..23u8)
            .flat_map(|y| [y, 0, 0, 255, y, 0, 0, 255])
            .collect();
        let picture = tiles_engine::frame_png(&tiles_engine::Frame {
            width: 2,
            height: 23,
            rgba,
        })
        .unwrap();
        std::fs::write(cards.join("a1b2c3.png"), &picture).unwrap();
        std::fs::write(cards.join("a1b2c3-anim-00.png"), &picture).unwrap();
        std::fs::write(
            cards.join("a1b2c3.json"),
            r#"{"cols": 4, "rows": 4, "frames": 2, "session": "0000000000000007"}"#,
        )
        .unwrap();
        let reds = |pngs: &[Vec<u8>]| -> Vec<u8> {
            pngs.iter()
                .flat_map(|png| {
                    let band = decode(png).unwrap();
                    band.data.chunks(8).map(|row| row[0]).collect::<Vec<_>>()
                })
                .collect()
        };
        let every: Vec<u8> = (0..23).collect();
        let cut: Vec<Vec<u8>> = (0..4)
            .map(|row| pictures.frame_band_png("a1b2c3", 0, row, 1).unwrap())
            .collect();
        assert_eq!(reds(&cut), every, "a frame cut a row at a time");
        let cut: Vec<Vec<u8>> = (0..4)
            .map(|row| pictures.band_png("a1b2c3", row, 1).unwrap())
            .collect();
        assert_eq!(reds(&cut), every, "the card cut a row at a time");
        let last = pictures.band("a1b2c3", 1, 3).unwrap();
        assert_eq!(
            last.data.chunks(8).map(|row| row[0]).next_back(),
            Some(22),
            "a band to the last row ends at the foot"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sources the maker reads give the pixels `band` and
    /// `frame_band_png` give, had on the maker's thread (ADR-144); a frame
    /// not there has none, so the settled card is taken instead.
    #[test]
    fn a_cards_sources_give_its_bands_pixels_on_another_thread() {
        let (dir, mut pictures) = folder("sources");
        let cards = dir.join("cards");
        let whole = super::flat_png(64, 32, (10, 20, 30)).unwrap();
        std::fs::write(cards.join("a1b2c3.png"), &whole).unwrap();
        let frame = super::flat_png(64, 32, (40, 50, 60)).unwrap();
        std::fs::write(cards.join("a1b2c3-anim-00.png"), &frame).unwrap();
        std::fs::write(
            cards.join("a1b2c3.json"),
            r#"{"cols": 4, "rows": 2, "frames": 2, "session": "0000000000000007"}"#,
        )
        .unwrap();
        let away = |source: super::Source| std::thread::spawn(source).join().unwrap();
        let band = pictures.band_source("a1b2c3", 1, 1).unwrap();
        assert_eq!(away(band), pictures.band("a1b2c3", 1, 1));
        let first = pictures.frame_source("a1b2c3", 0, 0, 1).unwrap();
        let png = pictures.frame_band_png("a1b2c3", 0, 0, 1).unwrap();
        assert_eq!(away(first), decode(&png));
        assert!(
            pictures.frame_source("a1b2c3", 1, 0, 1).is_none(),
            "not there"
        );
        assert!(pictures.frame_band_png("a1b2c3", 1, 0, 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture `w` by `h` pixels whose every pixel row is a colour of its
    /// own, so that no two cuts of it are the same bytes.
    fn striped(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let rgba = (0..h)
            .flat_map(|y| {
                let y = u8::try_from(y % 251).unwrap();
                [y, shade, y.wrapping_mul(3), 255].repeat(usize::try_from(w).unwrap())
            })
            .collect();
        tiles_engine::frame_png(&tiles_engine::Frame {
            width: i32::try_from(w).unwrap(),
            height: i32::try_from(h).unwrap(),
            rgba,
        })
        .unwrap()
    }

    /// The work the cut-picture route hands the maker (ADR-199), done on
    /// another thread, gives the very bytes `band_png` and `frame_band_png`
    /// give here: a band of the settled card, a band of an entrance frame,
    /// and a frame's own file where all of it shows. Asking reads and
    /// decodes nothing: a frame written again before the work runs is cut
    /// as written then.
    #[test]
    fn a_bands_png_made_on_another_thread_is_the_png_made_here() {
        let (dir, mut pictures) = folder("png-away");
        let cards = dir.join("cards");
        std::fs::write(cards.join("a1b2c3.png"), striped(64, 69, 20)).unwrap();
        std::fs::write(cards.join("a1b2c3-anim-00.png"), striped(64, 69, 90)).unwrap();
        std::fs::write(
            cards.join("a1b2c3.json"),
            r#"{"cols": 4, "rows": 3, "frames": 2, "session": "0000000000000007"}"#,
        )
        .unwrap();
        let away = |work: super::Work| std::thread::spawn(work).join().unwrap();
        let band = pictures.png_work("a1b2c3", None, 1, 2).unwrap();
        let here = pictures.band_png("a1b2c3", 1, 2).unwrap();
        assert_ne!(here, pictures.band_png("a1b2c3", 0, 2).unwrap());
        assert_eq!(away(band), Some(here), "the settled card's second-row band");
        let step = pictures.png_work("a1b2c3", Some(0), 1, 2).unwrap();
        // Written again after the ask: the work reads it as it is then.
        std::fs::write(cards.join("a1b2c3-anim-00.png"), striped(64, 69, 140)).unwrap();
        let here = pictures.frame_band_png("a1b2c3", 0, 1, 2).unwrap();
        assert_eq!(away(step), Some(here), "an entrance frame's band");
        let whole = pictures.png_work("a1b2c3", Some(0), 0, 3).unwrap();
        let file = std::fs::read(cards.join("a1b2c3-anim-00.png")).unwrap();
        assert_eq!(away(whole), Some(file), "a frame's own file, as it is");
        assert!(
            pictures.png_work("a1b2c3", Some(1), 1, 2).is_none(),
            "not there"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The security review's F9: any block on screen redrew any cached card,
    // so an old block in scrollback or a file the harness showed could
    // repaint a card from an earlier session or another `tiles run`.
    #[test]
    fn only_this_sessions_cards_are_drawn() {
        let dir = std::env::temp_dir().join(format!("tiles-pictures-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        let mut pictures = CachePictures::new(&dir, 7);
        let card = |id: &str, session: &str| {
            std::fs::write(dir.join(format!("cards/{id}.png")), png(64, 32)).unwrap();
            std::fs::write(
                dir.join(format!("cards/{id}.json")),
                format!(r#"{{"cols": 4, "rows": 1, "session": {session}}}"#),
            )
            .unwrap();
        };
        card("0000bb", "null");
        card("0000cc", r#""0000000000000007""#);
        card("0000dd", r#""0000000000000008""#);
        assert!(pictures.card("0000bb").is_none(), "made for no session");
        assert!(pictures.card("0000cc").is_some(), "made for this session");
        assert!(pictures.card("0000dd").is_none(), "another session's card");
        assert!(pictures.band("0000dd", 0, 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes card `id` for `session`: its picture, then its geometry.
    fn write_card(cards: &std::path::Path, id: &str, session: u64) {
        std::fs::write(cards.join(format!("{id}.png")), png(64, 32)).unwrap();
        std::fs::write(
            cards.join(format!("{id}.json")),
            format!(r#"{{"cols": 4, "rows": 1, "frames": 2, "session": "{session:016x}"}}"#),
        )
        .unwrap();
    }

    /// Sets the modified time of `path`, a file or a folder.
    fn set_time(path: &std::path::Path, at: SystemTime) {
        std::fs::File::open(path).unwrap().set_modified(at).unwrap();
    }

    /// An empty card folder of its own, and session 7's pictures over it.
    fn folder(name: &str) -> (std::path::PathBuf, CachePictures) {
        started(name, &[])
    }

    /// A card folder holding `earlier`'s cards, each with its session, and
    /// session 7's pictures over it, started after them.
    fn started(name: &str, earlier: &[(&str, u64)]) -> (std::path::PathBuf, CachePictures) {
        let dir =
            std::env::temp_dir().join(format!("tiles-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        for (id, session) in earlier {
            write_card(&dir.join("cards"), id, *session);
        }
        let pictures = CachePictures::new(&dir, 7);
        (dir, pictures)
    }

    // A folder's time moves in the steps of the file system's clock. A
    // card's geometry renamed in within the step of a listing left the time
    // as it was, so the card was never listed and went up with no entrance.
    #[test]
    fn a_card_renamed_in_under_an_unchanged_folder_time_is_listed() {
        let (dir, mut pictures) = folder("step");
        let cards = dir.join("cards");
        let step = SystemTime::now();
        // The listing overlaps the rename: the geometry is still under its
        // temporary name.
        std::fs::write(cards.join("a1b2c3.png"), png(64, 32)).unwrap();
        std::fs::write(
            cards.join(".a1b2c3.1-0.tmp"),
            r#"{"cols": 4, "rows": 1, "session": "0000000000000007"}"#,
        )
        .unwrap();
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        std::fs::rename(cards.join(".a1b2c3.1-0.tmp"), cards.join("a1b2c3.json")).unwrap();
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "listed once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session that draws each card as text covers the cells of the
    /// card's text, as the server wrote them, keeps each line's indent and
    /// holds no picture: seen live, a text card took its picture's 23 rows
    /// for 8 lines, its values' indent was gone, and every card's PNG was
    /// read and kept though none is ever sent.
    #[test]
    fn a_text_session_covers_the_cards_text_and_holds_no_picture() {
        let (dir, pictures) = folder("text-block");
        let cards = dir.join("cards");
        let geometry = |block: &str| {
            format!(
                r#"{{"cols": 61, "rows": 23{block}, "session": "0000000000000007",
                    "text": ["▍ Signups", "  W1: 120  ", "  PNG: /c/cards/a1b2c3.png"]}}"#
            )
        };
        for (id, block) in [
            ("a1b2c3", r#", "block": [26, 3]"#),
            // An older card: its server wrote no block.
            ("b2c3d4", ""),
            // Not two numbers within a screen: not taken.
            ("c3d4e5", r#", "block": [0, 3]"#),
            ("d4e5f6", r#", "block": [26, 3, 1]"#),
            ("e5f6a7", r#", "block": "26x3""#),
        ] {
            std::fs::write(cards.join(format!("{id}.png")), png(64, 32)).unwrap();
            std::fs::write(cards.join(format!("{id}.json")), geometry(block)).unwrap();
        }
        let mut text = pictures.for_text(true);
        let card = text.card("a1b2c3").unwrap();
        assert_eq!((card.cols, card.rows), (26, 3));
        assert!(card.png.is_empty(), "{} bytes held", card.png.len());
        assert_eq!(
            &card.text[..],
            ["▍ Signups", "  W1: 120", "  PNG: /c/cards/a1b2c3.png"]
        );
        for id in ["b2c3d4", "c3d4e5", "d4e5f6", "e5f6a7"] {
            let card = text.card(id).unwrap();
            assert_eq!((card.cols, card.rows), (61, 23), "{id}");
            assert!(card.png.is_empty());
        }
        // What is no PNG is no card there either.
        std::fs::write(cards.join("f6a7b8.png"), b"not a picture, but long enough").unwrap();
        std::fs::write(cards.join("f6a7b8.json"), geometry("")).unwrap();
        assert!(text.card("f6a7b8").is_none());
        // A session that draws pictures covers the picture's cells.
        let mut picture = CachePictures::new(&dir, 7);
        let card = picture.card("a1b2c3").unwrap();
        assert_eq!((card.cols, card.rows), (61, 23));
        assert_eq!(size_of(&card), (64, 32));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A card that takes the text route has no block for the model to
    /// type, so a session that draws text neither lists it as new, which
    /// would keep space open for its block, nor draws it; a session that
    /// draws pictures takes it as any card of its own.
    #[test]
    fn a_text_session_leaves_a_card_that_takes_the_text_route_alone() {
        let (dir, pictures) = folder("text-route");
        let cards = dir.join("cards");
        for (id, route) in [("a1b2c3", r#", "text_route": true"#), ("b2c3d4", "")] {
            std::fs::write(cards.join(format!("{id}.png")), png(64, 32)).unwrap();
            std::fs::write(
                cards.join(format!("{id}.json")),
                format!(r#"{{"cols": 4, "rows": 1, "session": "0000000000000007"{route}}}"#),
            )
            .unwrap();
        }
        let mut text = pictures.for_text(true);
        assert_eq!(text.fresh(), ["b2c3d4"]);
        assert!(text.card("a1b2c3").is_none());
        assert!(text.card("b2c3d4").is_some());
        let mut picture = CachePictures::listed(Folder::new(cards), Vec::new(), 7);
        assert_eq!(picture.fresh(), ["a1b2c3", "b2c3d4"]);
        assert!(picture.card("a1b2c3").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A theme switch writes a card again under its id, past the same gate.
    #[test]
    fn a_card_drawn_again_under_an_unchanged_folder_time_is_swapped() {
        let (dir, mut pictures) = folder("again");
        let cards = dir.join("cards");
        let step = SystemTime::now();
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards.join("a1b2c3.json"), step - Duration::from_secs(5));
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        assert_eq!(pictures.redrawn(), Vec::<String>::new());
        assert_eq!(size_of(&pictures.card("a1b2c3").unwrap()), (64, 32));
        std::fs::write(cards.join("a1b2c3.png"), png(128, 32)).unwrap();
        set_time(&cards.join("a1b2c3.json"), step);
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "not a new card");
        assert_eq!(pictures.redrawn(), ["a1b2c3"]);
        assert_eq!(
            size_of(&pictures.card("a1b2c3").unwrap()),
            (128, 32),
            "read afresh"
        );
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        assert_eq!(pictures.redrawn(), Vec::<String>::new(), "swapped once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A theme switch within the step of the card's first write, or within
    // the second on a file system that keeps whole ones, left the old theme.
    #[test]
    fn a_card_drawn_again_within_one_step_of_its_first_write_is_swapped() {
        let (dir, mut pictures) = folder("within");
        let cards = dir.join("cards");
        let geometry = cards.join("a1b2c3.json");
        let step = SystemTime::now();
        write_card(&cards, "a1b2c3", 7);
        set_time(&geometry, step);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        assert_eq!(size_of(&pictures.card("a1b2c3").unwrap()), (64, 32));
        // As the cache writes it: whole, under a temporary name, renamed in.
        let tmp = cards.join(".a1b2c3.1-0.tmp");
        std::fs::write(&tmp, std::fs::read(&geometry).unwrap()).unwrap();
        set_time(&tmp, step);
        std::fs::write(cards.join("a1b2c3.png"), png(128, 32)).unwrap();
        std::fs::rename(&tmp, &geometry).unwrap();
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "not a new card");
        assert_eq!(pictures.redrawn(), ["a1b2c3"]);
        assert_eq!(size_of(&pictures.card("a1b2c3").unwrap()), (128, 32));
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        assert_eq!(pictures.redrawn(), Vec::<String>::new(), "swapped once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Looking again under the same folder time never lets another session's
    // card through.
    #[test]
    fn another_sessions_card_under_an_unchanged_folder_time_stays_out() {
        let (dir, mut pictures) = folder("other");
        let cards = dir.join("cards");
        let step = SystemTime::now();
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        write_card(&cards, "d4e5f6", 8);
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        write_card(&cards, "d4e5f6", 8);
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        assert_eq!(pictures.redrawn(), Vec::<String>::new());
        assert!(pictures.card("d4e5f6").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Idle screens cost one look at the folder's time and no listing: past
    // the settling time, only a new folder time lists.
    #[test]
    fn a_settled_folder_is_not_listed_until_its_time_changes() {
        let (dir, mut pictures) = folder("idle");
        let cards = dir.join("cards");
        let step = SystemTime::now();
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        pictures.folder.settle();
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards, step);
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "not listed");
        set_time(&cards, step + Duration::from_millis(4));
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cards of a look that lists, however long the test was held up
    /// since the last one: the folder has not settled.
    fn look(pictures: &mut CachePictures) -> Vec<String> {
        pictures.folder.gate.first = Some(Instant::now());
        pictures.fresh()
    }

    // The clock set back after `tiles run` started, or a cache on a server
    // whose clock is behind, left every card's time below the start: none
    // was listed, so none had an entrance or changed theme in place.
    #[test]
    fn a_card_dated_before_the_session_is_listed_and_swapped() {
        let (dir, mut pictures) = started("behind", &[]);
        let cards = dir.join("cards");
        let before = SystemTime::now() - Duration::from_secs(60);
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards.join("a1b2c3.json"), before);
        write_card(&cards, "d4e5f6", 8);
        set_time(&cards.join("d4e5f6.json"), before);
        assert_eq!(look(&mut pictures), ["a1b2c3"]);
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards.join("a1b2c3.json"), before - Duration::from_secs(60));
        assert_eq!(look(&mut pictures), Vec::<String>::new());
        assert_eq!(pictures.redrawn(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A card in the folder before the session is not its own, whatever its
    // time; written again for the session, it is a new card with an entrance.
    #[test]
    fn a_card_from_before_the_session_is_new_once_the_session_writes_it() {
        let (dir, mut pictures) = started("earlier", &[("a1b2c3", 8), ("d4e5f6", 7)]);
        let cards = dir.join("cards");
        let ahead = SystemTime::now() + Duration::from_secs(60);
        set_time(&cards, ahead);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards.join("a1b2c3.json"), ahead);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        assert_eq!(pictures.redrawn(), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `look` returns, failing a test whose look waits on a FIFO.
    fn in_time<T: Send + 'static>(look: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(look()));
        rx.recv_timeout(Duration::from_secs(30))
            .expect("the look ends")
    }

    fn mkfifo(path: &std::path::Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status();
        assert!(made.unwrap().success());
    }

    // A FIFO under a geometry's or a picture's name held the paint thread
    // for good.
    #[test]
    fn a_fifo_is_never_opened() {
        let (dir, _) = folder("fifo");
        let cards = dir.join("cards");
        mkfifo(&cards.join("a1b2c3.json"));
        std::os::unix::fs::symlink("a1b2c3.json", cards.join("b1b2c3.json")).unwrap();
        write_card(&cards, "c1b2c3", 7);
        std::fs::remove_file(cards.join("c1b2c3.png")).unwrap();
        mkfifo(&cards.join("c1b2c3.png"));
        let cache = dir.clone();
        let (fresh, seen, drawn) = in_time(move || {
            let mut pictures = CachePictures::new(&cache, 7);
            // As if all had landed since the start.
            pictures.seen.clear();
            let drawn = ["a1b2c3", "b1b2c3", "c1b2c3"].map(|id| pictures.card(id).is_some());
            (pictures.fresh(), pictures.seen.len(), drawn)
        });
        assert_eq!(drawn, [false; 3]);
        assert_eq!((fresh, seen), (vec!["c1b2c3".to_string()], 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Every listing read each of these again, up to 16 MB.
    #[test]
    fn a_file_that_is_no_geometry_is_read_once() {
        let (dir, mut pictures) = folder("planted");
        let cards = dir.join("cards");
        let geometry = r#"{"session": "0000000000000007"}"#;
        let bad = cards.join("a1b2c3.json");
        std::fs::write(&bad, "x".repeat(geometry.len())).unwrap();
        let time = SystemTime::now() - Duration::from_secs(5);
        set_time(&bad, time);
        let long = format!("{geometry}{}", " ".repeat(1 << 16));
        std::fs::write(cards.join("b1b2c3.json"), long).unwrap();
        std::os::unix::fs::symlink("/dev/zero", cards.join("c1b2c3.json")).unwrap();
        std::fs::create_dir(cards.join("d1b2c3.json")).unwrap();
        assert_eq!(look(&mut pictures), Vec::<String>::new());
        assert_eq!(pictures.seen.len(), 4, "one look settles each");
        // Not read again: what it holds now would list it.
        std::fs::write(&bad, geometry).unwrap();
        set_time(&bad, time);
        assert_eq!(look(&mut pictures), Vec::<String>::new());
        set_time(&bad, time + Duration::from_secs(1));
        assert_eq!(look(&mut pictures), ["a1b2c3"], "written again, it is read");
        // Spoiled and mended, a card already listed is drawn again, not new.
        std::fs::write(&bad, "{").unwrap();
        set_time(&bad, time + Duration::from_secs(2));
        assert_eq!(look(&mut pictures), Vec::<String>::new());
        std::fs::write(&bad, geometry).unwrap();
        set_time(&bad, time + Duration::from_secs(3));
        assert_eq!(look(&mut pictures), Vec::<String>::new());
        assert_eq!(pictures.redrawn(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The bound on what one look holds in memory: a huge plain file is
    // refused without being read whole. Linux counts each thread's reads.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_huge_plain_file_is_not_read_whole() {
        let read = || -> u64 {
            let io = std::fs::read_to_string("/proc/thread-self/io").unwrap();
            let bytes = io.lines().find_map(|l| l.strip_prefix("rchar: "));
            bytes.unwrap().parse().unwrap()
        };
        let (dir, _) = folder("huge");
        let cards = dir.join("cards");
        let geometry = std::fs::File::create(cards.join("a1b2c3.json")).unwrap();
        geometry.set_len(super::MAX_META_BYTES * 256).unwrap();
        let before = read();
        assert!(super::read_geometry(&cards, "a1b2c3").unwrap().is_none());
        let bytes = read() - before;
        assert!(
            (super::MAX_META_BYTES..super::MAX_META_BYTES * 2).contains(&bytes),
            "{bytes} bytes read"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A card whose geometry could not be opened is looked at again.
    #[test]
    fn a_geometry_that_cannot_be_opened_yet_is_read_at_the_next_listing() {
        let (dir, mut pictures) = folder("unopened");
        let cards = dir.join("cards");
        std::os::unix::fs::symlink("later", cards.join("a1b2c3.json")).unwrap();
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        std::fs::write(cards.join("later"), r#"{"session": "0000000000000007"}"#).unwrap();
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A file system that keeps whole seconds (two of them on FAT) moves the
    // folder's time far more rarely than 100 ms.
    #[test]
    fn a_whole_second_folder_time_is_listed_under_for_over_two_seconds() {
        let ms = Duration::from_millis;
        let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let long_ago = SystemTime::UNIX_EPOCH - Duration::from_secs(2);
        for at in [second, SystemTime::UNIX_EPOCH, long_ago] {
            let mut gate = Gate::default();
            let start = Instant::now();
            for look in [0, 100, 1000, 2000, 2099, 2100] {
                assert!(gate.due(Some(at), start + ms(look)), "{look}");
            }
            assert!(!gate.due(Some(at), start + ms(2101)));
        }
        // A card landing well after the first look, in the same second.
        let (dir, mut pictures) = folder("second");
        let cards = dir.join("cards");
        set_time(&cards, second);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        pictures.folder.gate.first = Instant::now().checked_sub(ms(900));
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards, second);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How many of `looks` at `gate`, each a time from its start, list a
    /// folder whose time stays `at`.
    fn listings(gate: &mut Gate, at: SystemTime, looks: impl Iterator<Item = Duration>) -> usize {
        let start = Instant::now();
        looks
            .filter(|look| gate.due(Some(at), start + *look))
            .count()
    }

    #[test]
    fn a_folder_time_is_listed_under_until_100_ms_after_it_was_first_read() {
        let ms = Duration::from_millis;
        let now = SystemTime::now();
        // A time far ahead of or behind the wall clock waits the same.
        let then = SystemTime::UNIX_EPOCH + ms(1);
        for at in [now, now + Duration::from_secs(60), then] {
            let mut gate = Gate::default();
            let start = Instant::now();
            assert!(!gate.due(None, start), "no folder yet");
            assert!(gate.due(Some(at), start));
            assert!(gate.due(Some(at), start + ms(99)));
            assert!(gate.due(Some(at), start + ms(100)), "the last listing");
            assert!(!gate.due(Some(at), start + ms(101)));
            // A changed time waits afresh, and so does one set back.
            for other in [at + ms(4), at] {
                assert!(gate.due(Some(other), start + ms(200)));
                assert!(gate.due(Some(other), start + ms(300)));
                assert!(!gate.due(Some(other), start + ms(301)));
            }
        }
    }

    // The cost on whole seconds: a listing a tick for 2.1 s, then none.
    #[test]
    fn a_change_on_whole_seconds_costs_a_listing_a_tick_for_two_seconds() {
        let every = |ms: u64| (0..1200).map(move |n| Duration::from_millis(n * ms));
        let mut gate = Gate::default();
        let at = SystemTime::UNIX_EPOCH;
        assert_eq!(listings(&mut gate, at, every(50)), 43);
        assert_eq!(listings(&mut gate, at, every(50)), 0);
        let at = at + Duration::from_secs(1);
        assert_eq!(listings(&mut gate, at, every(250)), 10);
        assert_eq!(listings(&mut gate, at, every(250)), 0);
    }

    // The cost: two listings more than one per change, at the wrapper's 50 ms
    // tick, and none from then on; one more at the companion window's 250 ms.
    #[test]
    fn a_change_costs_two_more_listings_and_an_idle_screen_none() {
        let every = |ms: u64| (0..1200).map(move |n| Duration::from_millis(n * ms));
        let mut gate = Gate::default();
        let mut at = SystemTime::now();
        assert_eq!(listings(&mut gate, at, every(50)), 3);
        assert_eq!(listings(&mut gate, at, every(50)), 0);
        at += Duration::from_millis(4);
        assert_eq!(listings(&mut gate, at, every(50)), 3, "a card landed");
        at += Duration::from_millis(4);
        assert_eq!(listings(&mut gate, at, every(250)), 2);
        // A loop held up for long lists once more, then trusts the time.
        at += Duration::from_millis(4);
        let held_up = [0, 10_000, 10_050].map(Duration::from_millis);
        assert_eq!(listings(&mut gate, at, held_up.into_iter()), 2);
    }

    // Every phase of a folder's last two changes against the looks: some look
    // begins its listing after the last change, whatever the file system's
    // step up to the settling time.
    #[test]
    fn no_phase_or_clock_step_leaves_the_last_change_unlisted() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        for (step, stride) in [(1, 1), (4, 1), (10, 1), (100, 1), (1000, 10), (2000, 20)] {
            for poll in [50, 250] {
                for first in 0..poll {
                    for gap in (0..=step + 1).step_by(stride) {
                        let last = first + gap;
                        // The folder's time at `t` ms, in whole steps.
                        let time = |t: u64| {
                            let change = if t >= last {
                                last
                            } else if t >= first {
                                first
                            } else {
                                0
                            };
                            SystemTime::UNIX_EPOCH + ms(change / step * step)
                        };
                        let mut gate = Gate::default();
                        let listed = (0..=(last + 2500) / poll)
                            .map(|n| n * poll)
                            .filter(|t| gate.due(Some(time(*t)), start + ms(*t)))
                            .any(|t| t >= last);
                        assert!(listed, "step {step} poll {poll} changes {first} {last}");
                    }
                }
            }
        }
    }

    // On whole seconds, the wall clock set back by a time server's step
    // brought the file system's clock back to the second the gate had just
    // settled on: a card renamed in stamped the folder with it again and was
    // never listed.
    #[test]
    fn a_change_after_the_wall_clock_is_set_back_is_listed() {
        let ms = Duration::from_millis;
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let start = Instant::now();
        let mut gate = Gate::default();
        // A look `t` ms in on the steady clock, the wall clock set back `back`.
        let mut look = |t: u64, back: u64| {
            gate.clock(at + ms(t) - ms(back), start + ms(t));
            gate.due(Some(at), start + ms(t))
        };
        assert!(look(0, 0), "started");
        // The card's picture, frame and call are saved: the folder still
        // reads `at`. Both clocks move 2.1 s, then the wall clock is set
        // back 1.101 s, to `at` again.
        assert!(look(2100, 1101));
        // The geometry renamed in stamps `at` again. Looks every frame for
        // 2.5 s list until the wall clock reads 2.1 s past `at`, then trust
        // the time again.
        let listed = (1..=50).filter(|n| look(2100 + n * 50, 1101)).count();
        assert_eq!(listed, 23);
        // Set back once more, long after it settled: listed again.
        assert!(look(4650, 3201));
    }

    // On whole seconds, a wall clock set back further, here to 2.9 s and to
    // 60 s before the folder's second, reaches that second again only after
    // a 2.1 s wait from the set back: a card renamed in then stamped the
    // folder with it again and was never listed.
    #[test]
    fn a_change_long_after_the_wall_clock_is_set_back_is_listed() {
        let ms = Duration::from_millis;
        let second = Duration::from_secs(1);
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for before in [ms(2900), Duration::from_secs(60)] {
            let start = Instant::now();
            let mut gate = Gate::default();
            let mut look = |t: Duration, wall: SystemTime| {
                gate.clock(wall, start + t);
                gate.due(Some(at), start + t)
            };
            assert!(look(ms(0), at), "started");
            // Both clocks move 2.1 s, then the wall clock is set back to
            // `before` ahead of `at`.
            let mut t = ms(2100);
            let mut wall = at - before;
            assert!(look(t, wall));
            // Looks every frame. A card renamed in while the wall clock
            // reads `at`'s second stamps `at` again, so each look until one
            // past that second lists. One renamed in before stamps an
            // earlier time, so a look then lists nothing more.
            while wall < at + 3 * second {
                t += ms(50);
                wall += ms(50);
                let listed = look(t, wall);
                if wall < at {
                    assert!(!listed, "{before:?} back, at {t:?}");
                } else if wall <= at + second {
                    assert!(listed, "{before:?} back, at {t:?}");
                }
            }
            // Past `at` settled, the time is trusted again.
            assert!(!look(t + ms(50), wall + ms(50)), "{before:?} back");
        }
    }

    // On whole seconds, two set backs with no look between: the first
    // brought the file system's clock back to the folder's second, where a
    // card renamed in stamped it again, and the second took the wall clock
    // before that second. The card waited until the wall clock reached the
    // second again, as long as the second set back.
    #[test]
    fn a_change_between_two_set_backs_is_listed_at_the_next_look() {
        let ms = Duration::from_millis;
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let start = Instant::now();
        let mut gate = Gate::default();
        let mut look = |t: u64, wall: SystemTime| {
            gate.clock(wall, start + ms(t));
            gate.due(Some(at), start + ms(t))
        };
        assert!(look(0, at), "started");
        // Looks every frame while both clocks move 2.5 s: the folder's time
        // is listed under for 2.1 s, then trusted.
        let listed = (1..=50).filter(|n| look(n * 50, at + ms(n * 50))).count();
        assert_eq!(listed, 42);
        // Set back 1 s, the geometry renamed in, set back 5 s more: the next
        // look lists it.
        let back = ms(6000);
        assert!(look(2550, at + ms(2550) - back), "listed at the next look");
        // While the wall clock reads before the folder's second, a card
        // renamed in stamps an earlier time: nothing more is listed.
        let listed = (52..=100).filter(|n| look(n * 50, at + ms(n * 50) - back));
        assert_eq!(listed.count(), 0);
    }

    // A folder on a server whose clock is an hour ahead: a look held up
    // between its two readings seems a set back, and lists the folder, but
    // the server's clock stays where it was, so nothing more is listed.
    #[test]
    fn a_folder_time_ahead_of_the_wall_clock_costs_one_listing_after_a_set_back() {
        let ms = Duration::from_millis;
        let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let at = wall + Duration::from_secs(3600);
        let start = Instant::now();
        let mut gate = Gate::default();
        let mut look = |t: u64, held_up: u64| {
            gate.clock(wall + ms(t) - ms(held_up), start + ms(t));
            gate.due(Some(at), start + ms(t))
        };
        // The wait of a time read: a listing a frame for 2.1 s.
        let waited = (0..=42).filter(|n| look(n * 50, 0)).count();
        assert_eq!(waited, 43);
        assert!(!look(2150, 0));
        // One look held up 20 ms, then a minute of frames.
        let listed = (44..1244).filter(|n| look(n * 50, 20)).count();
        assert_eq!(listed, 1);
    }

    // A wall clock that moves on, or seems to fall back by less than a look
    // held up between its two readings, costs no listing more.
    #[test]
    fn a_wall_clock_moving_on_costs_no_listing_more() {
        let ms = Duration::from_millis;
        let at = SystemTime::UNIX_EPOCH;
        let start = Instant::now();
        let mut gate = Gate::default();
        let listed = (0..1200)
            .filter(|n| {
                let t = ms(n * 50);
                let held_up = if n % 2 == 0 { ms(9) } else { ms(0) };
                let ahead = if *n >= 600 {
                    Duration::from_secs(3600)
                } else {
                    ms(0)
                };
                gate.clock(at + t + held_up + ahead, start + t);
                gate.due(Some(at), start + t)
            })
            .count();
        assert_eq!(listed, 43);
    }

    // A folder time with a part of a second, the wall clock set back 0.5 s
    // after it settled: the time can recur while the wall clock reads from it
    // to 100 ms past it.
    #[test]
    fn a_sub_second_folder_time_is_listed_after_a_set_back() {
        let ms = Duration::from_millis;
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000) + ms(250);
        let start = Instant::now();
        let mut gate = Gate::default();
        let mut look = |t: u64, back: u64| {
            gate.clock(at + ms(t) - ms(back), start + ms(t));
            gate.due(Some(at), start + ms(t))
        };
        assert!(look(0, 0), "started");
        assert!(look(100, 0), "last under the wait");
        assert!(!look(150, 0), "settled");
        assert!(!look(200, 500), "wall before at");
        assert!(look(500, 500), "wall at at");
        assert!(look(550, 500));
        assert!(look(600, 500), "first past");
        assert!(!look(650, 500), "trusted again");
    }

    // The wall clock is taken as set back only when it fell behind the steady
    // clock by more than 10 ms between two looks: by 10 ms it costs no
    // listing, by a nanosecond more it lists the settled folder.
    #[test]
    fn only_a_wall_clock_set_back_by_over_10_ms_is_taken_as_set_back() {
        let ms = Duration::from_millis;
        let ns = Duration::from_nanos;
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000) + ms(250);
        let listed = |back: Duration| {
            let start = Instant::now();
            let mut gate = Gate::default();
            let mut look = |t: Duration, by: Duration| {
                gate.clock(at + t - by, start + t);
                gate.due(Some(at), start + t)
            };
            assert!(look(ms(0), ns(0)), "started");
            assert!(look(ms(100), ns(0)), "last under the wait");
            // Set back to within the 100 ms past `at`, where a set back lists.
            look(ms(105), back)
        };
        for back in [ns(0), ns(1), ms(9), ms(10)] {
            assert!(!listed(back), "{back:?} back");
        }
        for back in [ms(10) + ns(1), ms(11), ms(50), ms(105)] {
            assert!(listed(back), "{back:?} back");
        }
    }

    // After a set back, the folder is listed while the wall clock reads from
    // its time to just under that time settled (100 ms past a time with a
    // part of a second, 2.1 s past a whole second), and at the first look
    // past that: to the nanosecond, at both ends.
    #[test]
    fn a_set_back_lists_from_the_folder_time_until_it_settled() {
        let ms = Duration::from_millis;
        let ns = Duration::from_nanos;
        let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for (at, settled) in [(second + ms(250), ms(100)), (second, ms(2100))] {
            let start = Instant::now();
            let mut gate = Gate::default();
            let mut look = |t: Duration, wall: SystemTime| {
                gate.clock(wall, start + t);
                gate.due(Some(at), start + t)
            };
            assert!(look(ms(0), at), "started");
            assert!(look(settled, at + settled), "last under the wait");
            // 10 ms on, the wall clock is set back to just before `at`, then
            // both clocks move on together.
            let t = settled + ms(10);
            let before = at - ns(1);
            assert!(!look(t, before), "{settled:?}: wall before at");
            let mut on = |by: Duration| look(t + by, before + by);
            assert!(on(ns(1)), "{settled:?}: wall at at");
            assert!(on(settled), "{settled:?}: last in the window");
            assert!(on(settled + ns(1)), "{settled:?}: first past");
            assert!(!on(settled + ns(2)), "{settled:?}: trusted again");
        }
    }

    /// The current second, as a file system that keeps whole ones stamps it.
    fn this_second() -> SystemTime {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        SystemTime::UNIX_EPOCH + Duration::from_secs(since.unwrap().as_secs())
    }

    /// As if both clocks moved `by` since the last look, then the wall clock
    /// was set back `back`.
    fn set_back(pictures: &mut CachePictures, by: Duration, back: Duration) {
        let gate = &mut pictures.folder.gate;
        let then = Instant::now().checked_sub(by).unwrap();
        if gate.first.is_some() {
            gate.first = Some(then);
        }
        gate.wall = Some((SystemTime::now() - by + back, then));
    }

    /// Wall clock set backs after both clocks moved 2.1 s: to the folder's
    /// second, as replayed, and to 2.9 s and 60 s before it.
    const SET_BACKS: [Duration; 3] = [
        Duration::from_millis(1101),
        Duration::from_millis(5000),
        Duration::from_millis(62_100),
    ];

    /// As [`set_back`] by `back` after both clocks moved 2.1 s, then looks
    /// going on till the wall clock reads the folder's second again.
    fn set_back_and_look(pictures: &mut CachePictures, back: Duration) {
        let moved = Duration::from_millis(2100);
        set_back(pictures, moved, back);
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        let walk = back.saturating_sub(moved);
        if !walk.is_zero() {
            set_back(pictures, walk, Duration::ZERO);
            assert_eq!(pictures.fresh(), Vec::<String>::new());
        }
    }

    #[test]
    fn a_card_saved_after_the_wall_clock_is_set_back_is_listed() {
        for back in SET_BACKS {
            card_saved_after_set_back(back);
        }
    }

    fn card_saved_after_set_back(back: Duration) {
        let dir = std::env::temp_dir().join(format!(
            "tiles-pictures-set-back-{}-{}",
            back.as_millis(),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let cards = dir.join("cards");
        std::fs::create_dir_all(&cards).unwrap();
        let second = this_second();
        set_time(&cards, second);
        let mut pictures = CachePictures::new(&dir, 7);
        std::fs::write(cards.join("a1b2c3.png"), png(64, 32)).unwrap();
        std::fs::write(cards.join("a1b2c3-anim-00.png"), png(64, 32)).unwrap();
        set_time(&cards, second);
        set_back_and_look(&mut pictures, back);
        let tmp = cards.join(".a1b2c3.1-0.tmp");
        std::fs::write(
            &tmp,
            r#"{"cols": 4, "rows": 1, "frames": 1, "session": "0000000000000007"}"#,
        )
        .unwrap();
        std::fs::rename(&tmp, cards.join("a1b2c3.json")).unwrap();
        set_time(&cards, second);
        assert_eq!(pictures.fresh(), ["a1b2c3"], "{back:?} back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The second set back of two with no look between left the wall clock
    // before the folder's time, stamped again in between: the card waited
    // till the wall clock read that time again. Here the folder's time is
    // put seconds ahead of the wall clock, as the second set back leaves it.
    #[test]
    fn a_card_saved_between_two_set_backs_is_listed_at_the_next_look() {
        let (dir, mut pictures) = folder("two-set-backs");
        let cards = dir.join("cards");
        let ahead = this_second() + Duration::from_secs(5);
        set_time(&cards, ahead);
        // The folder's time read, waited on and trusted.
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        pictures.folder.settle();
        assert_eq!(pictures.fresh(), Vec::<String>::new());
        std::fs::write(cards.join("a1b2c3.png"), png(64, 32)).unwrap();
        let tmp = cards.join(".a1b2c3.1-0.tmp");
        std::fs::write(
            &tmp,
            r#"{"cols": 4, "rows": 1, "frames": 1, "session": "0000000000000007"}"#,
        )
        .unwrap();
        std::fs::rename(&tmp, cards.join("a1b2c3.json")).unwrap();
        set_time(&cards, ahead);
        // The last look read the wall clock 3 s or more past the folder's
        // time; this one, 50 ms on, finds it some 4 s before it.
        set_back(
            &mut pictures,
            Duration::from_millis(50),
            Duration::from_millis(8100),
        );
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A theme switch after the set back stayed in the old theme.
    #[test]
    fn a_card_drawn_again_after_the_wall_clock_is_set_back_is_swapped() {
        for back in SET_BACKS {
            card_drawn_again_after_set_back(back);
        }
    }

    fn card_drawn_again_after_set_back(back: Duration) {
        let (dir, mut pictures) = folder(&format!("set-back-again-{}", back.as_millis()));
        let cards = dir.join("cards");
        let geometry = cards.join("a1b2c3.json");
        let second = this_second();
        write_card(&cards, "a1b2c3", 7);
        set_time(&cards, second);
        assert_eq!(pictures.fresh(), ["a1b2c3"]);
        assert_eq!(size_of(&pictures.card("a1b2c3").unwrap()), (64, 32));
        set_back_and_look(&mut pictures, back);
        assert_eq!(pictures.redrawn(), Vec::<String>::new());
        // As the cache writes it: whole, under a temporary name, renamed in.
        let tmp = cards.join(".a1b2c3.1-0.tmp");
        std::fs::write(&tmp, std::fs::read(&geometry).unwrap()).unwrap();
        std::fs::write(cards.join("a1b2c3.png"), png(128, 32)).unwrap();
        std::fs::rename(&tmp, &geometry).unwrap();
        set_time(&cards, second);
        assert_eq!(pictures.fresh(), Vec::<String>::new(), "not a new card");
        assert_eq!(pictures.redrawn(), ["a1b2c3"], "{back:?} back");
        assert_eq!(size_of(&pictures.card("a1b2c3").unwrap()), (128, 32));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_png_decodes() {
        let rgba = decode(&png(1, 1)).expect("decodes");
        assert_eq!((rgba.width, rgba.height), (1, 1));
    }

    // The security review's F11: the header alone decided the allocation.
    #[test]
    fn a_png_claiming_a_huge_size_is_refused_before_allocating() {
        assert!(decode(&png(65_535, 65_535)).is_none());
        let side = u32::try_from(MAX_SIDE).unwrap();
        assert!(decode(&png(side + 1, 1)).is_none());
        assert!(decode(&png(side, side)).is_none(), "over the pixel budget");
    }
}
