//! The pane in a split its terminal dims (ADR-225): what it sends while
//! Ghostty has said that it is without the keyboard is shown at the
//! design's contrast, the design's own colours come back with the keyboard,
//! no other pane is sent anything else, and a card copied or saved is the
//! design's whatever the pane is sent.

use std::cell::RefCell;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use tiles_engine::color::Rgba;
use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Look, Painter, Query, Theme, make};
use tiles_term::detect::Terminal;
use tiles_term::dim::{Dim, contrast};
use tiles_term::input::Event;

use super::super::dim::Split;
use super::super::{App, FIRST_ID, OVERLAY_IDS, PAGE_ID};
use super::{BARS, Screen, mark, move_to, no_server, with_app};
use crate::picture::{Action, Clipboard, act, find, save};

/// Ghostty's own background where its config sets none.
const GHOSTTY: [u8; 3] = [0x28, 0x2c, 0x34];

fn rgb(c: Rgba) -> [u8; 3] {
    [c.r, c.g, c.b]
}

/// What a split Tiles opened in Ghostty is drawn against in `theme`, where
/// the terminal gave `background` as its own, or gave none.
fn split_dim(painter: &EnginePainter, theme: Theme, background: Option<[u8; 3]>) -> Option<Dim> {
    let palette = painter.engine().tokens().palette(theme);
    Split::of(true, Terminal::Ghostty, None)?.dim(background, palette)
}

/// The contrast of `colour` on `card` as designed, and as the terminal
/// shows what `dim` sends for the two.
fn contrasts(dim: &Dim, colour: Rgba, card: Rgba) -> (f32, f32) {
    let (colour, card) = (rgb(colour), rgb(card));
    (
        contrast(colour.map(f32::from), card.map(f32::from)),
        contrast(dim.shown(dim.send(colour)), dim.shown(dim.send(card))),
    )
}

// What the pane is for in a dimmed split: the notes, a change figure in the
// accent and a lone line read as the design has them. Sent as designed they
// are shown at about six tenths of that.
#[test]
fn every_theme_keeps_its_text_and_line_contrast_in_a_dimmed_split() {
    let painter = EnginePainter::new().unwrap();
    let tokens = painter.engine().tokens();
    let mut dark = 0;
    for &theme in Theme::all() {
        let palette = tokens.palette(theme);
        let card = palette.card;
        // A line with no other beside it, at the opacity lines are drawn.
        let line = card.mix(palette.accent, tokens.marks.line_opacity);
        // The page, where the terminal names no background, then
        // Ghostty's own, which no light card can be drawn against.
        let mut fills = vec![None];
        if !card.is_light() {
            fills.push(Some(GHOSTTY));
            dark += 1;
        }
        for background in fills {
            let name = palette.name.as_str();
            let dim = split_dim(&painter, theme, background)
                .unwrap_or_else(|| panic!("{name} draws against no {background:?}"));
            for (role, colour) in [
                ("muted", palette.muted),
                ("accent", palette.accent),
                ("line", line),
            ] {
                let (designed, seen) = contrasts(&dim, colour, card);
                assert!(
                    (seen - designed).abs() < 0.1,
                    "{name} {role} under {background:?}: {seen} for {designed}"
                );
                // Sent as designed it would lose a tenth of it and more.
                let unsent = contrast(dim.shown(rgb(colour)), dim.shown(rgb(card)));
                assert!(unsent < designed * 0.9, "{name} {role}: {unsent}");
            }
            // Every other colour keeps its contrast too, up to what white
            // or black on the dimmed card gives.
            let others = [palette.ink, palette.bad, palette.grey, palette.grid];
            for colour in others
                .iter()
                .chain(&palette.categorical)
                .chain(&palette.context)
            {
                let (designed, seen) = contrasts(&dim, *colour, card);
                assert!(
                    seen > designed.min(7.5) - 0.1 && seen < designed + 0.1,
                    "{name} {colour:?} under {background:?}: {seen} for {designed}"
                );
            }
        }
    }
    assert!(dark > 0, "a dark theme");
}

/// Pictures sent as raw pixels: each one's image id and its RGBA.
type Pictures = Vec<(u32, Vec<u8>)>;

/// Every picture `bytes` sends as raw pixels.
fn pictures(bytes: &[u8]) -> Pictures {
    let mut out = Vec::new();
    let mut open: Option<(u32, bool, Vec<u8>)> = None;
    for command in bytes.split(|&b| b == 0x1b) {
        let Some(command) = command.strip_prefix(b"_G") else {
            continue;
        };
        let semi = command
            .iter()
            .position(|&b| b == b';')
            .unwrap_or(command.len());
        let head = String::from_utf8_lossy(&command[..semi]).into_owned();
        let payload = command.get(semi + 1..).unwrap_or_default();
        let has = |key: &str| head.split(',').any(|kv| kv == key);
        if has("f=32") {
            let id = head
                .split(',')
                .find_map(|kv| kv.strip_prefix("i="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            open = Some((id, has("o=z"), Vec::new()));
        }
        let Some((_, _, data)) = &mut open else {
            continue;
        };
        data.extend_from_slice(payload);
        if has("m=0") {
            let (id, deflated, data) = open.take().unwrap();
            let data = base64(&data);
            let mut rgba = Vec::new();
            if deflated {
                flate2::read::ZlibDecoder::new(&data[..])
                    .read_to_end(&mut rgba)
                    .unwrap();
            } else {
                rgba = data;
            }
            out.push((id, rgba));
        }
    }
    out
}

/// Standard base64 with padding, decoded.
fn base64(text: &[u8]) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for quad in text.chunks(4) {
        let n = quad.iter().take_while(|&&c| c != b'=').count();
        let bits = quad[..n]
            .iter()
            .fold(0u32, |acc, &c| (acc << 6) | u32::from(value(c)))
            << (6 * (4 - n));
        out.extend_from_slice(&bits.to_be_bytes()[1..n]);
    }
    out
}

/// Every colour `bytes` sets for text or behind it (`38;2` and `48;2`), in
/// order.
fn text_colours(bytes: &[u8]) -> Vec<[u8; 3]> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for piece in text.split("\x1b[").skip(1) {
        let Some(end) = piece.find(|c: char| c.is_ascii_alphabetic()) else {
            continue;
        };
        if &piece[end..=end] != "m" {
            continue;
        }
        let n: Vec<&str> = piece[..end].split(';').collect();
        let mut at = 0;
        while at < n.len() {
            if matches!(n[at], "38" | "48") && n.get(at + 1) == Some(&"2") && at + 4 < n.len() {
                out.push([n[at + 2], n[at + 3], n[at + 4]].map(|v| v.parse().unwrap()));
                at += 5;
            } else {
                at += 1;
            }
        }
    }
    out
}

/// `bytes` with every pixel and every text colour the one `dim` sends for
/// it: `(id, RGBA)` of each picture, then the text colours.
fn under(dim: &Dim, bytes: &[u8]) -> (Pictures, Vec<[u8; 3]>) {
    let mut pictures = pictures(bytes);
    for (_, rgba) in &mut pictures {
        dim.correct(rgba);
    }
    let colours = text_colours(bytes).into_iter().map(|c| dim.send(c));
    (pictures, colours.collect())
}

/// What `app` writes for `events`.
fn written(app: &mut App<'_>, tty: &Screen, events: &[Event]) -> Vec<u8> {
    tty.written.borrow_mut().clear();
    app.handle(events).unwrap();
    tty.written.take()
}

#[test]
fn a_split_without_the_keyboard_is_sent_what_shows_as_the_design_and_the_design_with_it() {
    let tty = Screen::default();
    with_app(BARS, (40, 120), &no_server(), &tty, |app| {
        let theme = app.look.theme;
        let page = rgb(app.engine().tokens().palette(theme).page());
        app.dim = split_dim(&app.painter, theme, Some(GHOSTTY));
        let dim = app.dim.clone().expect("the theme draws against Ghostty");
        // Before the terminal says anything the pane is sent the design.
        let design = app.draw_all("test").unwrap().bytes;
        let drawn = pictures(&design);
        let ids: Vec<u32> = drawn.iter().map(|(id, _)| *id).collect();
        assert!(ids.contains(&PAGE_ID) && ids.contains(&FIRST_ID), "{ids:?}");
        assert_eq!(drawn[0].0, PAGE_ID);
        assert_eq!(drawn[0].1, [page[0], page[1], page[2], 255].repeat(9));
        assert!(!text_colours(&design).is_empty(), "the status line");

        // It lost the keyboard: the whole pane again in one update, every
        // pixel and every text colour the one that shows as the design's.
        let dimmed = written(app, &tty, &[Event::Focus(false)]);
        let text = String::from_utf8_lossy(&dimmed).into_owned();
        assert!(text.starts_with("\x1b[?2026h") && text.ends_with("\x1b[?2026l"));
        assert_eq!(text.matches("\x1b[?2026").count(), 2, "one update");
        assert!(
            (pictures(&dimmed), text_colours(&dimmed)) == under(&dim, &design),
            "each colour is the one sent for the design's"
        );
        assert!(pictures(&dimmed) != drawn, "and not the design's own");
        assert_ne!(text_colours(&dimmed), text_colours(&design));
        let sent_page = dim.send(page);
        assert_eq!(
            pictures(&dimmed)[0].1,
            [sent_page[0], sent_page[1], sent_page[2], 255].repeat(9)
        );
        // The same report again changes nothing, so nothing is sent.
        assert_eq!(written(app, &tty, &[Event::Focus(false)]), b"");

        // It has the keyboard: the design's own bytes, each one.
        let restored = written(app, &tty, &[Event::Focus(true)]);
        assert!(restored == design, "the design's colours exactly");
        assert_eq!(written(app, &tty, &[Event::Focus(true)]), b"");
    });
}

#[test]
fn the_hover_stays_on_its_mark_when_the_split_is_dimmed_and_is_sent_for_the_dim_too() {
    let tty = Screen::default();
    with_app(BARS, (40, 120), &no_server(), &tty, |app| {
        app.dim = split_dim(&app.painter, app.look.theme, None);
        let dim = app.dim.clone().expect("the theme draws against its page");
        let first = app.draw_all("test").unwrap();
        app.send("test", &first).unwrap();
        let (x, y) = mark(app);
        let hover = written(app, &tty, &[move_to(x, y)]);
        let over = app.overlay.expect("a mark under the pointer").target;
        let overlay = |bytes: &[u8]| -> Vec<Vec<u8>> {
            pictures(bytes)
                .into_iter()
                .filter(|(id, _)| (OVERLAY_IDS[0]..FIRST_ID).contains(id))
                .map(|(_, rgba)| rgba)
                .collect()
        };
        let designed = overlay(&hover);
        assert!(!designed.is_empty(), "the hover draws a picture");

        let dimmed = written(app, &tty, &[Event::Focus(false)]);
        assert_eq!(app.overlay.map(|o| o.target), Some(over));
        let mut want = designed.clone();
        for rgba in &mut want {
            dim.correct(rgba);
        }
        assert!(
            overlay(&dimmed) == want,
            "the hover's pictures, for the dim"
        );
        assert!(want != designed, "and not the design's own");
        // And a hover that comes while it is dimmed is sent for the dim.
        written(app, &tty, &[move_to(0, 0)]);
        assert_eq!(app.overlay.map(|o| o.target), None);
        assert!(
            overlay(&written(app, &tty, &[move_to(x, y)])) == want,
            "a hover drawn while dimmed, for the dim"
        );

        let restored = written(app, &tty, &[Event::Focus(true)]);
        assert_eq!(app.overlay.map(|o| o.target), Some(over));
        assert!(overlay(&restored) == designed, "and the design's again");
    });
}

// Only a split Tiles opened in Ghostty is known to be dimmed and by what:
// a pane the user started, one in another terminal, one whose terminal is
// set to dim nothing, and a light card under a dark background are sent
// the design whatever the terminal reports.
#[test]
fn a_pane_not_known_to_be_dimmed_is_sent_the_design_whoever_has_the_keyboard() {
    let painter = EnginePainter::new().unwrap();
    let tokens = painter.engine().tokens();
    let theme = Look::default().theme;
    let palette = tokens.palette(theme);
    assert!(Split::of(true, Terminal::Ghostty, None).is_some());
    assert!(Split::of(true, Terminal::Ghostty, Some("0.85")).is_some());
    assert_eq!(Split::of(false, Terminal::Ghostty, None), None);
    for other in [
        Terminal::Wezterm,
        Terminal::Kitty,
        Terminal::Iterm2,
        Terminal::Unknown,
    ] {
        assert_eq!(Split::of(true, other, None), None, "{other:?}");
    }
    for off in ["off", "1", "1.0"] {
        assert_eq!(Split::of(true, Terminal::Ghostty, Some(off)), None, "{off}");
    }
    let split = Split::of(true, Terminal::Ghostty, None).unwrap();
    for &theme in Theme::all() {
        let palette = tokens.palette(theme);
        if palette.card.is_light() {
            assert_eq!(split.dim(Some(GHOSTTY), palette), None, "{}", palette.name);
            assert_eq!(split.dim(Some([0; 3]), palette), None, "{}", palette.name);
        } else {
            assert_eq!(split.dim(Some([255; 3]), palette), None, "{}", palette.name);
        }
    }
    assert_eq!(
        split.traced(Some(GHOSTTY), palette),
        format!(
            "opacity=0.7 fill=282c34 from=terminal draws={}",
            if palette.card.is_light() { "no" } else { "yes" }
        )
    );
    assert!(
        split
            .traced(None, palette)
            .ends_with(" from=page draws=yes")
    );

    let tty = Screen::default();
    with_app(BARS, (40, 120), &no_server(), &tty, |app| {
        assert_eq!(app.dim, None, "a pane is dimmed only where it is told so");
        let design = app.draw_all("test").unwrap().bytes;
        assert_eq!(written(app, &tty, &[Event::Focus(false)]), b"");
        assert!(
            app.draw_all("test").unwrap().bytes == design,
            "the design's bytes without the keyboard"
        );
        assert_eq!(written(app, &tty, &[Event::Focus(true)]), b"");
    });
}

/// A clipboard that keeps what it was given.
#[derive(Default)]
struct Stand(RefCell<Vec<PathBuf>>);

impl Clipboard for Stand {
    fn put_png(&self, png: &Path) -> Result<(), String> {
        self.0.borrow_mut().push(png.to_path_buf());
        Ok(())
    }
}

// The card on the clipboard and in Downloads is the design's: the cached
// picture, and with that gone the card drawn again by the pane's own
// painter while the pane is sent other colours for the dim.
#[test]
fn a_card_copied_or_saved_is_the_same_bytes_whether_or_not_its_pane_is_dimmed() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-dim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = Cache::open(&dir.join("cache")).unwrap();
    let fetch = |_: Query<'_>, _: Instant| -> Result<_, String> { Err("no source".into()) };
    let look = Look::default();
    let made = make(BARS, &EnginePainter::new().unwrap(), &fetch, &cache, &look).unwrap();
    // What `tiles copy` puts on the clipboard and `tiles save` writes, of
    // the cached picture and then, with it gone, of the card drawn again
    // by `painter`.
    let given = |painter: &dyn Painter, to: &str| -> [Vec<u8>; 3] {
        let picture = find(&made.id, &cache, painter, look.theme).unwrap();
        let stand = Stand::default();
        act(Action::Copy, &picture, &|_| None, &stand).unwrap();
        let copied = std::fs::read(&stand.0.borrow()[0]).unwrap();
        let saved = std::fs::read(save(&picture, &dir.join(to)).unwrap()).unwrap();
        std::fs::remove_file(&picture.path).unwrap();
        let again = find(&made.id, &cache, painter, look.theme).unwrap();
        let redrawn = std::fs::read(save(&again, &dir.join(to)).unwrap()).unwrap();
        std::fs::write(&picture.path, &made.png).unwrap();
        [copied, saved, redrawn]
    };
    let plain = given(&EnginePainter::new().unwrap(), "plain");
    assert!(plain[0] == made.png && plain[1] == made.png);
    assert!(plain[2].starts_with(b"\x89PNG"));

    let tty = Screen::default();
    let dimmed = with_app(BARS, (40, 120), &no_server(), &tty, |app| {
        app.dim = split_dim(&app.painter, app.look.theme, None);
        let design = app.draw_all("test").unwrap().bytes;
        let sent = written(app, &tty, &[Event::Focus(false)]);
        assert!(app.dimmed().is_some() && !sent.is_empty() && sent != design);
        given(&app.painter, "dimmed")
    });
    assert!(dimmed == plain, "the same bytes with the pane dimmed");
    let _ = std::fs::remove_dir_all(&dir);
}
