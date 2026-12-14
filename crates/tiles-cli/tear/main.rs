//! The host binary for tiles-cli's tear model tests (ADR-147): the pane's
//! interaction state (ADR-065), compiled from `src/pane/board.rs` and
//! `src/pane/state.rs` themselves through `#[path]`, as the fuzz targets
//! compile the painter. Those two files reach only each other, `std`,
//! `tiles_engine` and `tiles_intent`.
//!
//! tear drives it: `tear test --host target/debug/examples/tear-pane` after
//! `cargo build -p tiles-cli --features compose --example tear-pane`. A
//! failure shrinks to the fewest steps and prints a `tpbt1_` replay token.

#[allow(dead_code, clippy::all, clippy::pedantic)]
#[path = "../src/pane/board.rs"]
mod board;
mod pane_state;
#[allow(dead_code, clippy::all, clippy::pedantic)]
#[path = "../src/pane/state.rs"]
mod state;

use tear_host::{ErasedTest, serve_tests};

fn main() {
    let tests: Vec<Box<dyn ErasedTest>> = vec![Box::new(pane_state::PaneStateTest)];
    if let Err(err) = serve_tests(tests) {
        eprintln!("tear-pane: {err}");
        std::process::exit(1);
    }
}
