//! The kitty graphics protocol, the one encoder for it
//! (<https://sw.kovidgoyal.net/kitty/graphics-protocol/>).
//!
//! Every command this module writes is `ESC _ G <keys> ; <base64> ESC \`, where
//! the keys are numbers and letters this module chose and the payload is
//! base64, so nothing from a chart's data can reach the terminal through it
//! (ADR-009). Responses are suppressed (`q=2`) so a terminal's `OK` never lands
//! in the harness's input.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::b64;
use crate::diacritics::DIACRITICS;

/// Base64 bytes per chunk; the protocol's limit is 4096.
pub const CHUNK: usize = 4096;
/// The Unicode placeholder character a virtual placement is drawn through.
pub const PLACEHOLDER: char = '\u{10EEEE}';
/// Most rows or columns a placeholder can number.
pub const MAX_CELLS: u16 = 297;

/// A part of the image, in image pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
}

fn command(keys: &str, payload: &[u8]) -> Vec<u8> {
    let data = b64::encode(payload);
    let mut out = Vec::with_capacity(data.len() + data.len() / CHUNK * 16 + keys.len() + 16);
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[][..]]
    } else {
        data.as_bytes().chunks(CHUNK).collect()
    };
    let last = chunks.len() - 1;
    for (i, chunk) in chunks.into_iter().enumerate() {
        out.extend_from_slice(b"\x1b_G");
        if i == 0 {
            out.extend_from_slice(keys.as_bytes());
            out.push(b',');
        }
        out.extend_from_slice(if i == last { b"m=0" } else { b"m=1" });
        out.push(b';');
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
    out
}

/// Sends a PNG and places it at the cursor over `cols` by `rows` cells,
/// leaving the cursor where it was (`C=1`). `crop` sends only that part,
/// for terminals that honour crop rectangles.
#[must_use]
pub fn show_png(id: u32, png: &[u8], cols: u16, rows: u16, crop: Option<Crop>) -> Vec<u8> {
    let mut keys = format!("a=T,f=100,t=d,q=2,C=1,i={id},c={cols},r={rows}");
    if let Some(c) = crop {
        let _ = write!(keys, ",x={},y={},w={},h={}", c.x, c.y, c.w, c.h);
    }
    command(&keys, png)
}

/// [`show_png`] at stacking order `z` (above the text when 0 or more), so a
/// picture placed over an older one it replaces draws on top of it.
#[must_use]
pub fn show_png_over(
    id: u32,
    png: &[u8],
    cols: u16,
    rows: u16,
    crop: Option<Crop>,
    z: i32,
) -> Vec<u8> {
    let mut keys = format!("a=T,f=100,t=d,q=2,C=1,i={id},c={cols},r={rows},z={z}");
    if let Some(c) = crop {
        let _ = write!(keys, ",x={},y={},w={},h={}", c.x, c.y, c.w, c.h);
    }
    command(&keys, png)
}

/// [`show_png_over`] under placement id `placement`, so that placing the same
/// image and placement again moves it (ADR-248).
#[must_use]
pub fn show_png_placed(
    id: u32,
    placement: u32,
    png: &[u8],
    cols: u16,
    rows: u16,
    crop: Option<Crop>,
    z: i32,
) -> Vec<u8> {
    let mut keys = format!("a=T,f=100,t=d,q=2,C=1,i={id},p={placement},c={cols},r={rows},z={z}");
    if let Some(c) = crop {
        let _ = write!(keys, ",x={},y={},w={},h={}", c.x, c.y, c.w, c.h);
    }
    command(&keys, png)
}

/// Where and how [`show_rgba_zlib`] places a picture: at the cursor, at
/// its own pixel size, so the terminal never scales it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The placement's id, so the same picture can be placed again.
    pub placement: u32,
    /// Pixels right of the cursor cell's left edge, below the cell's width.
    pub x_px: u16,
    /// Pixels below the cursor cell's top edge, below the cell's height.
    pub y_px: u16,
    /// Stacking order: 0 or more draws above the text.
    pub z: i32,
}

/// Sends `width` by `height` pixels of RGBA, zlib-compressed (`f=32,o=z`),
/// as image `id`, and places it at the cursor (`a=T`, `C=1` leaves the
/// cursor where it was). The `tiles pane` transport (ADR-063):
/// raw pixels skip a PNG encode on our side and a PNG decode on the
/// terminal's.
#[must_use]
pub fn show_rgba_zlib(id: u32, width: u32, height: u32, zlib: &[u8], at: Placement) -> Vec<u8> {
    let Placement {
        placement,
        x_px,
        y_px,
        z,
    } = at;
    command(
        &format!(
            "a=T,f=32,o=z,t=d,q=2,C=1,i={id},p={placement},s={width},v={height},\
             X={x_px},Y={y_px},z={z}"
        ),
        zlib,
    )
}

/// Sends `width` by `height` pixels of RGBA, zlib-compressed, as image
/// `id` without placing it (`a=t`): a picture [`place_rect`] shows part of,
/// and places again where it moves, with no pixels sent again.
#[must_use]
pub fn transmit_rgba_zlib(id: u32, width: u32, height: u32, zlib: &[u8]) -> Vec<u8> {
    command(
        &format!("a=t,f=32,o=z,t=d,q=2,i={id},s={width},v={height}"),
        zlib,
    )
}

/// Places the part `crop` of image `id` at the cursor at its own pixel
/// size, as [`show_rgba_zlib`] places a whole picture (`C=1` leaves the
/// cursor where it was). Placing the same `id` and placement again moves
/// it and shows the new part.
#[must_use]
pub fn place_rect(id: u32, at: Placement, crop: Crop) -> Vec<u8> {
    let Placement {
        placement,
        x_px,
        y_px,
        z,
    } = at;
    let Crop { x, y, w, h } = crop;
    format!(
        "\x1b_Ga=p,q=2,C=1,i={id},p={placement},x={x},y={y},w={w},h={h},X={x_px},Y={y_px},z={z}\x1b\\"
    )
    .into_bytes()
}

/// Sends three by three pixels of `rgba` as image `id` and places the
/// middle one (`x`, `y`, `w`, `h`) at the cursor stretched over `cols` by
/// `rows` cells (`c`, `r`), at stacking order `z` (`C=1` leaves the cursor
/// where it was): the pane's page colour behind every card for 36 bytes of
/// pixels (ADR-070). Kitty scales a placement with linear filtering against
/// a transparent border, so a lone pixel stretched over the window fades
/// out towards its edges; the middle pixel's neighbours are its own colour.
/// Below -1,073,741,824, `z` draws under the text and under cells with a
/// background colour.
#[must_use]
pub fn fill(id: u32, rgba: [u8; 4], cols: u16, rows: u16, z: i32) -> Vec<u8> {
    command(
        &format!("a=T,f=32,t=d,q=2,C=1,i={id},p=1,s=3,v=3,x=1,y=1,w=1,h=1,c={cols},r={rows},z={z}"),
        &rgba.repeat(9),
    )
}

/// Sends a PNG with a virtual placement of `cols` by `rows` cells, drawn
/// wherever [`placeholder_rows`] cells for `id` appear (`U=1`).
#[must_use]
pub fn virtual_png(id: u32, png: &[u8], cols: u16, rows: u16) -> Vec<u8> {
    command(
        &format!("a=T,f=100,t=d,q=2,U=1,i={id},c={cols},r={rows}"),
        png,
    )
}

/// Sends a PNG as image `id` without placing it (`a=t`): the first frame of
/// an animation, or a picture placed later.
#[must_use]
pub fn transmit_png(id: u32, png: &[u8]) -> Vec<u8> {
    command(&format!("a=t,f=100,t=d,q=2,i={id}"), png)
}

/// Adds a PNG as the next frame of image `id`'s animation (`a=f`), shown for
/// `gap_ms` before the frame after it.
#[must_use]
pub fn frame_png(id: u32, png: &[u8], gap_ms: u32) -> Vec<u8> {
    command(&format!("a=f,f=100,t=d,q=2,i={id},z={gap_ms}"), png)
}

/// A virtual placement of image `id` over `cols` by `rows` cells (`U=1`),
/// drawn wherever [`placeholder_rows`] cells for `id` appear.
#[must_use]
pub fn virtual_place(id: u32, cols: u16, rows: u16) -> Vec<u8> {
    format!("\x1b_Ga=p,U=1,q=2,i={id},c={cols},r={rows}\x1b\\").into_bytes()
}

/// The one virtual placement a composed card has of its picture, so placing
/// it again moves it and never adds a second one.
const FITTED: u32 = 1;

/// [`virtual_png`] with that placement.
#[must_use]
pub fn virtual_png_fitted(id: u32, png: &[u8], cols: u16, rows: u16) -> Vec<u8> {
    command(
        &format!("a=T,f=100,t=d,q=2,U=1,i={id},p={FITTED},c={cols},r={rows}"),
        png,
    )
}

/// Fits image `id` to `cols` by `rows` cells: its virtual placement of
/// [`virtual_png_fitted`], made or placed again.
#[must_use]
pub fn virtual_fit(id: u32, cols: u16, rows: u16) -> Vec<u8> {
    format!("\x1b_Ga=p,U=1,q=2,i={id},p={FITTED},c={cols},r={rows}\x1b\\").into_bytes()
}

/// Places image `id` at the cursor as placement `placement`, over `cols` by
/// `rows` cells, at stacking order `z` (above the text when 0 or more), and
/// leaves the cursor where it was. `crop` shows only that part of the image.
/// Placing the same `id` and `placement` again moves it.
#[must_use]
pub fn place(id: u32, placement: u32, cols: u16, rows: u16, z: i32, crop: Option<Crop>) -> Vec<u8> {
    let mut keys = format!("a=p,q=2,C=1,i={id},p={placement},c={cols},r={rows},z={z}");
    if let Some(c) = crop {
        let _ = write!(keys, ",x={},y={},w={},h={}", c.x, c.y, c.w, c.h);
    }
    format!("\x1b_G{keys}\x1b\\").into_bytes()
}

/// Removes placement `placement` of image `id`, keeping the image's data.
#[must_use]
pub fn delete_placement(id: u32, placement: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=i,q=2,i={id},p={placement}\x1b\\").into_bytes()
}

/// Makes frame `frame` (from 1) the one image `id` shows, and stops its
/// animation there.
#[must_use]
pub fn show_frame(id: u32, frame: u32) -> Vec<u8> {
    format!("\x1b_Ga=a,q=2,i={id},c={frame},s=1\x1b\\").into_bytes()
}

/// Deletes image `id` and frees its data, removing every placement of it.
/// kitty 0.32.2 then frees every other image that has no placement too.
#[must_use]
pub fn delete(id: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=I,q=2,i={id}\x1b\\").into_bytes()
}

/// Removes every placement of image `id`, keeping its data, and the data
/// of every other image.
#[must_use]
pub fn unplace(id: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=i,q=2,i={id}\x1b\\").into_bytes()
}

/// The query that asks whether the terminal speaks the protocol: a one-pixel
/// image with id 31 sent for a reply only (`a=q`).
pub const QUERY: &str = "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// The text of the placeholder cells for image `id`: `rows` lines of `cols`
/// cells, each line coloured with the id (24-bit foreground, the protocol's
/// encoding of ids above 255) and reset at its end. Every cell carries its
/// row and column marks, so a terminal that ignores the marks' inheritance
/// still finds each cell's place.
///
/// `cols` and `rows` are clamped to [`MAX_CELLS`].
#[must_use]
pub fn placeholder_rows(id: u32, cols: u16, rows: u16) -> Vec<String> {
    let (r, g, b) = ((id >> 16) & 0xff, (id >> 8) & 0xff, id & 0xff);
    let cols = usize::from(cols.min(MAX_CELLS));
    let rows = usize::from(rows.min(MAX_CELLS));
    (0..rows)
        .map(|row| {
            let mut line = format!("\x1b[38;2;{r};{g};{b}m");
            for col_mark in &DIACRITICS[..cols] {
                line.push(PLACEHOLDER);
                line.push(DIACRITICS[row]);
                line.push(*col_mark);
            }
            line.push_str("\x1b[39m");
            line
        })
        .collect()
}

/// The text of one placeholder cell of image `id` at card cell `(row, col)`
/// (from 0): its 24-bit foreground colour, the placeholder character with its
/// row and column marks, and the foreground reset. `None` when `row` or `col`
/// is past [`MAX_CELLS`].
#[must_use]
pub fn placeholder_cell(id: u32, row: u16, col: u16) -> Option<String> {
    let row_mark = *DIACRITICS.get(usize::from(row))?;
    let col_mark = *DIACRITICS.get(usize::from(col))?;
    let (r, g, b) = ((id >> 16) & 0xff, (id >> 8) & 0xff, id & 0xff);
    Some(format!(
        "\x1b[38;2;{r};{g};{b}m{PLACEHOLDER}{row_mark}{col_mark}\x1b[39m"
    ))
}

/// An image id for a card: never 0, and with all three colour bytes used,
/// so the 24-bit foreground encoding is unambiguous. It folds eight seeds
/// into one id and knows no session; the wrapper's painter and the composed
/// path's kitty sink send cards under their session's [`CardImages`]
/// instead (ADR-130).
#[must_use]
pub fn image_id(seed: u64) -> u32 {
    let folded = u32::try_from((seed ^ (seed >> 24) ^ (seed >> 48)) & 0x00ff_ffff).unwrap_or(0);
    folded | 0x0001_0101
}

/// How many card image ids there are: 24 bits with the low bit of each
/// byte set, as [`image_id`]'s, leaving 21 bits free.
const CARD_IMAGES: u32 = 1 << 21;

/// The `n`th card image id: `n`'s 21 bits in the high seven of each byte.
fn card_image(n: u32) -> u32 {
    let n = n % CARD_IMAGES;
    ((n >> 14) << 17) | (((n >> 7) & 0x7f) << 9) | ((n & 0x7f) << 1) | 0x0001_0101
}

/// One session's card image ids. A card's placeholder cells name its image
/// id, in the window's scrollback too once the session has ended, and a
/// picture sent under that id again, by any session in the window,
/// repaints every one of them. So each card a session draws takes the next
/// id of a run that starts at a point drawn from the session's token: no
/// two cards of a session share an id, and two sessions' runs, a few
/// hundred ids each of two million, meet only by a rare chance. Every id
/// has the low bit of each byte set, as [`image_id`]'s, so it is never 0,
/// uses all three colour bytes and is odd.
#[derive(Debug, Default)]
pub struct CardImages {
    next: u32,
    ids: HashMap<String, u32>,
}

impl CardImages {
    /// The ids of session `session`.
    #[must_use]
    pub fn new(session: u64) -> Self {
        // splitmix64's finaliser: neighbouring tokens land far apart.
        let mut z = session.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        Self {
            next: u32::try_from(z % u64::from(CARD_IMAGES)).unwrap_or(0),
            ids: HashMap::new(),
        }
    }

    /// Card `card`'s image id, taking the next one the first time.
    pub fn id(&mut self, card: &str) -> u32 {
        if let Some(id) = self.ids.get(card) {
            return *id;
        }
        let id = card_image(self.next);
        self.next = (self.next + 1) % CARD_IMAGES;
        self.ids.insert(card.to_string(), id);
        id
    }

    /// Lets card `card` go from its id: the next [`CardImages::id`] gives it
    /// a new one, so a picture sent again under it never shows in the
    /// placeholder cells left under the old.
    pub fn forget(&mut self, card: &str) {
        self.ids.remove(card);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CARD_IMAGES, CHUNK, CardImages, Crop, MAX_CELLS, PLACEHOLDER, card_image, delete,
        delete_placement, frame_png, image_id, place, placeholder_cell, placeholder_rows,
        show_frame, show_png, show_png_over, transmit_png, unplace, virtual_place, virtual_png,
    };
    use crate::diacritics::DIACRITICS;

    fn commands(bytes: &[u8]) -> Vec<String> {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        text.split("\x1b\\")
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.strip_prefix("\x1b_G")
                    .expect("each command starts with APC G")
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn a_small_png_is_one_command_with_its_keys() {
        let out = commands(&show_png(7, b"\x89PNG", 40, 12, None));
        assert_eq!(out, ["a=T,f=100,t=d,q=2,C=1,i=7,c=40,r=12,m=0;iVBORw=="]);
    }

    #[test]
    fn a_large_png_is_chunked_with_keys_only_on_the_first() {
        let png = vec![0u8; CHUNK * 2];
        let out = commands(&virtual_png(9, &png, 10, 5));
        assert!(out.len() >= 3);
        assert!(out[0].starts_with("a=T,f=100,t=d,q=2,U=1,i=9,c=10,r=5,m=1;"));
        for middle in &out[1..out.len() - 1] {
            assert!(middle.starts_with("m=1;"));
        }
        assert!(out.last().unwrap().starts_with("m=0;"));
        let payload: usize = out.iter().map(|c| c.split_once(';').unwrap().1.len()).sum();
        assert_eq!(payload, (CHUNK * 2).div_ceil(3) * 4);
        assert!(
            out.iter()
                .all(|c| c.split_once(';').unwrap().1.len() <= CHUNK)
        );
    }

    #[test]
    fn a_picture_over_another_names_its_order() {
        let out = commands(&show_png_over(7, b"\x89PNG", 40, 12, None, 3));
        assert_eq!(
            out,
            ["a=T,f=100,t=d,q=2,C=1,i=7,c=40,r=12,z=3,m=0;iVBORw=="]
        );
    }

    #[test]
    fn a_crop_names_its_rectangle() {
        let crop = Crop {
            x: 0,
            y: 40,
            w: 640,
            h: 200,
        };
        let out = commands(&show_png(3, b"x", 4, 2, Some(crop)));
        assert!(out[0].contains(",x=0,y=40,w=640,h=200,m=0;"));
    }

    #[test]
    fn an_animation_is_a_picture_its_frames_and_the_frame_shown() {
        assert_eq!(
            commands(&transmit_png(4, b"x")),
            ["a=t,f=100,t=d,q=2,i=4,m=0;eA=="]
        );
        assert_eq!(
            commands(&frame_png(4, b"x", 28)),
            ["a=f,f=100,t=d,q=2,i=4,z=28,m=0;eA=="]
        );
        assert_eq!(
            virtual_place(4, 40, 9),
            b"\x1b_Ga=p,U=1,q=2,i=4,c=40,r=9\x1b\\"
        );
        assert_eq!(show_frame(4, 17), b"\x1b_Ga=a,q=2,i=4,c=17,s=1\x1b\\");
    }

    #[test]
    fn a_placement_names_its_id_order_and_crop() {
        let crop = Crop {
            x: 0,
            y: 0,
            w: 640,
            h: 96,
        };
        assert_eq!(
            place(4, 2, 40, 3, 2, Some(crop)),
            b"\x1b_Ga=p,q=2,C=1,i=4,p=2,c=40,r=3,z=2,x=0,y=0,w=640,h=96\x1b\\"
        );
        assert_eq!(delete_placement(4, 2), b"\x1b_Ga=d,d=i,q=2,i=4,p=2\x1b\\");
    }

    #[test]
    fn raw_pixels_name_their_size_compression_and_place() {
        let at = super::Placement {
            placement: 2,
            x_px: 3,
            y_px: 5,
            z: 4,
        };
        assert_eq!(
            commands(&super::show_rgba_zlib(7, 640, 384, b"x", at)),
            ["a=T,f=32,o=z,t=d,q=2,C=1,i=7,p=2,s=640,v=384,X=3,Y=5,z=4,m=0;eA=="]
        );
    }

    #[test]
    fn a_picture_sent_unplaced_shows_part_of_itself_where_it_is_placed() {
        assert_eq!(
            commands(&super::transmit_rgba_zlib(7, 640, 384, b"x")),
            ["a=t,f=32,o=z,t=d,q=2,i=7,s=640,v=384,m=0;eA=="]
        );
        let at = super::Placement {
            placement: 1,
            x_px: 0,
            y_px: 0,
            z: 1,
        };
        let crop = Crop {
            x: 0,
            y: 64,
            w: 640,
            h: 96,
        };
        assert_eq!(
            super::place_rect(7, at, crop),
            b"\x1b_Ga=p,q=2,C=1,i=7,p=1,x=0,y=64,w=640,h=96,X=0,Y=0,z=1\x1b\\"
        );
    }

    #[test]
    fn delete_frees_the_data() {
        assert_eq!(delete(5), b"\x1b_Ga=d,d=I,q=2,i=5\x1b\\");
    }

    #[test]
    fn unplace_keeps_the_data() {
        assert_eq!(unplace(5), b"\x1b_Ga=d,d=i,q=2,i=5\x1b\\");
    }

    #[test]
    fn placeholder_cells_carry_the_id_and_both_marks() {
        let id = 0x0a_0b_0c;
        let rows = placeholder_rows(id, 3, 2);
        assert_eq!(rows.len(), 2);
        let mut expected = "\x1b[38;2;10;11;12m".to_string();
        for mark in &DIACRITICS[..3] {
            expected.extend([PLACEHOLDER, DIACRITICS[1], *mark]);
        }
        expected.push_str("\x1b[39m");
        assert_eq!(rows[1], expected);
    }

    #[test]
    fn placeholder_sizes_are_clamped_to_the_marks_available() {
        let rows = placeholder_rows(0x01_0101, 400, 400);
        assert_eq!(rows.len(), usize::from(MAX_CELLS));
        assert_eq!(
            rows[0].chars().filter(|&c| c == PLACEHOLDER).count(),
            usize::from(MAX_CELLS)
        );
    }

    #[test]
    fn max_cells_is_the_number_of_marks() {
        assert_eq!(usize::from(MAX_CELLS), DIACRITICS.len());
    }

    #[test]
    fn placeholder_cell_matches_placeholder_rows_and_bounds() {
        let id = 0x0012_3456;
        let cell = placeholder_cell(id, 2, 19).unwrap();
        assert_eq!(
            cell,
            format!(
                "\x1b[38;2;18;52;86m{PLACEHOLDER}{}{}\x1b[39m",
                DIACRITICS[2], DIACRITICS[19]
            )
        );
        let rows = placeholder_rows(id, 20, 3);
        let expected_glyph = format!("{PLACEHOLDER}{}{}", DIACRITICS[2], DIACRITICS[19]);
        assert!(rows[2].contains(&expected_glyph));
        assert!(placeholder_cell(id, MAX_CELLS, 0).is_none());
        assert!(placeholder_cell(id, 0, MAX_CELLS).is_none());
    }

    #[test]
    fn card_images_are_every_id_image_id_can_make_and_only_those() {
        let ids: std::collections::HashSet<u32> = (0..CARD_IMAGES).map(card_image).collect();
        assert_eq!(ids.len(), 1 << 21, "no two share an id");
        for id in &ids {
            assert_eq!(*id & 0x0001_0101, 0x0001_0101, "{id:#x}");
            assert!(*id <= 0x00ff_ffff, "{id:#x}");
            assert!(ids.contains(&image_id(u64::from(*id))));
        }
        assert_eq!(card_image(CARD_IMAGES), card_image(0), "the run wraps");
    }

    #[test]
    fn a_session_names_each_card_apart_and_the_same_card_alike() {
        let mut ids = CardImages::new(0x1111);
        let (a, b) = (ids.id("5fab86"), ids.id("5fab87"));
        assert_ne!(a, b, "ids that fold together in image_id");
        assert_eq!(ids.id("5fab86"), a);
        assert_eq!(CardImages::new(0x1111).id("5fab86"), a, "the same session");
        assert_ne!(CardImages::new(0x1112).id("5fab86"), a, "another session");
    }

    #[test]
    fn a_card_let_go_takes_a_new_id() {
        let mut ids = CardImages::new(0x1111);
        let (a, b) = (ids.id("5fab86"), ids.id("5fab87"));
        ids.forget("5fab86");
        let again = ids.id("5fab86");
        assert!(![a, b].contains(&again), "{again} is new");
        assert_eq!(ids.id("5fab86"), again);
        assert_eq!(ids.id("5fab87"), b, "the other card keeps its id");
    }

    #[test]
    fn neighbouring_sessions_runs_of_ids_never_meet() {
        // As many cards as the cache keeps.
        let run = |session: u64| {
            let mut ids = CardImages::new(session);
            (0..300)
                .map(|n| ids.id(&format!("{n:06x}")))
                .collect::<std::collections::HashSet<u32>>()
        };
        let (a, b) = (run(0x1111), run(0x1112));
        assert_eq!((a.len(), b.len()), (300, 300));
        assert!(a.is_disjoint(&b));
    }

    #[test]
    fn image_ids_are_never_zero_and_fit_24_bits() {
        for seed in [0, 1, u64::MAX, 0xdead_beef_cafe] {
            let id = image_id(seed);
            assert_ne!(id, 0);
            assert!(id <= 0x00ff_ffff);
            assert!(id & 0xff != 0 && (id >> 8) & 0xff != 0 && (id >> 16) != 0);
        }
    }
}
