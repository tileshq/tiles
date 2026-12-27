//! What the MCP server and `tiles pane` say to each other, through the reader
//! both ends use, compiled from `crates/tiles-cli/src/pane/wire.rs` itself.
//! No panic, the messages do not depend on how the bytes were split between
//! reads (the first byte picks where the rest is cut in two), a message that
//! was read is the same when it is sent on and read again, and a card to show
//! is taken only in its turn, once, and by a card's id.
#![no_main]

use libfuzzer_sys::fuzz_target;
use serde::de::DeserializeOwned;

#[allow(dead_code)]
#[path = "../../crates/tiles-cli/src/pane/wire.rs"]
mod wire;

use wire::{Ask, Lines, MAX_LINE, Order, Say};

fn read<T: DeserializeOwned>(chunks: &[&[u8]]) -> Vec<T> {
    let mut lines = Lines::default();
    let mut out = Vec::new();
    for chunk in chunks {
        lines.feed(chunk, &mut out);
    }
    out
}

fn check<T>(cut: usize, bytes: &[u8])
where
    T: DeserializeOwned + serde::Serialize + PartialEq + std::fmt::Debug,
{
    let whole: Vec<T> = read(&[bytes]);
    assert_eq!(whole, read(&[&bytes[..cut], &bytes[cut..]]));
    let one_by_one: Vec<&[u8]> = bytes.chunks(1).collect();
    assert_eq!(whole, read(&one_by_one));
    for message in whole {
        let mut line = serde_json::to_vec(&message).unwrap();
        if line.len() <= MAX_LINE {
            line.push(b'\n');
            assert_eq!(read::<T>(&[&line]), [message]);
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&cut, bytes)) = data.split_first() else {
        return;
    };
    let cut = usize::from(cut).min(bytes.len());
    check::<Say>(cut, bytes);
    check::<Ask>(cut, bytes);
    let asks: Vec<Ask> = read(&[bytes]);
    let is_card = tiles_term::block::is_card_id;
    let mut order = Order::default();
    let mut last = 0;
    for one in asks.chunks(1) {
        if let Some((n, card)) = order.show(one, is_card) {
            assert!(n > last && is_card(card));
            last = n;
        }
        assert_eq!(order.show(one, is_card), None, "a replay");
    }
    if asks.contains(&Ask::Close) {
        assert_eq!(Order::default().show(&asks, is_card), None);
    }
});
