//! What the terminal sends `tiles pane` (mouse reports, keys, typed and
//! pasted text, the replies to its probe), through the pane's input parser.
//! No panic, and the events do not depend on how the bytes were split
//! between reads: the first byte picks where the rest is cut in two.
//!
//! The same bytes are then read twice more, as what they would be had the
//! user pasted them and had the user typed them as text:
//!
//! - Between the paste markers they are one paste holding every byte up to
//!   the first end marker among them, and no key, whatever they hold.
//! - With no control among them they are the characters a lossy UTF-8
//!   decoder reads, less the C1 controls: no byte outside ASCII is lost.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tiles_term::input::{Event, Key, MAX_PASTE, Parser, Paste};

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

/// `bytes` read whole, cut in two at `cut`, and a byte at a time, which
/// must all agree.
fn read(bytes: &[u8], cut: usize) -> Vec<Event> {
    let whole = Parser::new().parse(bytes);
    let cut = cut.min(bytes.len());
    let mut split = Parser::new();
    let mut events = split.parse(&bytes[..cut]);
    events.extend(split.parse(&bytes[cut..]));
    assert_eq!(whole, events);
    let mut one_by_one = Parser::new();
    let mut events = Vec::new();
    for b in bytes {
        one_by_one.feed(std::slice::from_ref(b), &mut events);
    }
    assert_eq!(whole, events);
    whole
}

fuzz_target!(|data: &[u8]| {
    let Some((&cut, bytes)) = data.split_first() else {
        return;
    };
    let cut = usize::from(cut);
    read(bytes, cut);

    // Pasted: the paste ends at the first end marker, so the bytes before
    // one are what a terminal could have pasted.
    let end = bytes
        .windows(PASTE_END.len())
        .position(|w| w == PASTE_END)
        .unwrap_or(bytes.len());
    let pasted = &bytes[..end];
    let stream = [PASTE_START, pasted, PASTE_END].concat();
    let kept = pasted.len().min(MAX_PASTE);
    let want = Event::Paste(Paste {
        bytes: pasted[..kept].to_vec(),
        cut: kept < pasted.len(),
    });
    assert_eq!(read(&stream, cut + PASTE_START.len()), [want]);
    // And until that marker comes it says nothing.
    assert_eq!(read(&stream[..stream.len() - 1], cut), []);

    // Typed: an Enter after them ends a character they left cut short.
    if bytes.iter().all(|b| *b >= 0x20 && *b != 0x7f) {
        let mut want: Vec<Event> = String::from_utf8_lossy(bytes)
            .chars()
            .filter(|c| !c.is_control())
            .map(|c| Event::Key(Key::Char(c)))
            .collect();
        want.push(Event::Key(Key::Enter));
        assert_eq!(read(&[bytes, b"\r"].concat(), cut), want);
    }
});
