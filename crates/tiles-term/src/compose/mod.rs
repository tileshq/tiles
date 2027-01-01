//! The invisible screen: the agent draws on a terminal held in memory, and
//! Tiles writes every byte the real terminal receives, cards included. Every
//! session in a terminal runs on it; [`route`] picks the sink.
//!
//! ```text
//! agent's pty -> table::Router -> memory -> Grid -> frame::compose -> Frame -> encode::Encoder + BandSink -> terminal
//! ```
//!
//! Everything here is pure: bytes and clock in, bytes out.

pub mod ahead;
pub mod bubble;
pub mod buttons;
pub mod encode;
pub mod facts;
pub mod fade;
pub mod frame;
pub mod log;
pub mod memory;
pub mod mirror;
pub mod pipe;
pub mod predict;
pub mod region;
pub mod route;
pub mod scene;
pub mod sink;
pub mod sniff;
pub mod table;
pub mod types;

pub use types::{
    Art, Band, BandSink, CardId, Cell, Colour, Cursor, CursorShape, Frame, Grid, Memory, Rec,
    Style, Text, Underline, card_id, logged_ids,
};

use std::cell::Cell as Flag;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

/// Largest screen modelled, rows and columns.
pub const MAX_SIZE: (u16, u16) = (500, 1000);
/// Most card copies drawn in one frame.
pub const MAX_COPIES: usize = 32;
/// Times a failed memory terminal is made again before the hand-over.
pub const MAX_REBUILDS: u32 = 3;

thread_local! {
    static QUIET: Flag<bool> = const { Flag::new(false) };
}

/// Runs `f`, returning `None` if it panics, with nothing printed.
pub fn contained<R>(f: impl FnOnce() -> R) -> Option<R> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.get() {
                previous(info);
            }
        }));
    });
    let outer = QUIET.replace(true);
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    QUIET.set(outer);
    result.ok()
}

#[cfg(test)]
mod skeleton_tests;
