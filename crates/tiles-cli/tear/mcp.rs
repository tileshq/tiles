//! The host binary for tiles-cli's MCP tear model tests (ADR-147): the MCP
//! server on a network tear runs ([`wire`]), and the cards it saves on their
//! way to the wrapper that draws them ([`relay`]).
//!
//! tear drives it: `tear test --host target/debug/examples/tear-mcp` after
//! `cargo build -p tiles-cli --example tear-mcp`. Each test opens real
//! Tiles code, offers tear the actions it may take next, and asserts named
//! facts after every step; a failure shrinks to the fewest steps and prints
//! a `tpbt1_` replay token. Run with no tear channel, it serves on standard
//! input and output.
//!
//! It also serves [`pane`]: what a dashboard's frames cost in the pane while
//! it is resized, scrolled and its tiles dragged (ADR-209).

// Only what the reader uses of the painter's declarations is used here.
#[allow(dead_code)]
mod paint;
// The wrapper's own reader of the card cache, compiled here whole, so the
// model lists cards exactly as `tiles run` does.
#[path = "../src/wrap/pictures.rs"]
#[allow(dead_code)]
mod pictures;
mod relay;
mod wire;

// What the frame-bound models share (ADR-209), the file tiles-term's host
// compiles too.
#[path = "../../tiles-term/tear/bounds.rs"]
mod bounds;
mod pane;

use tear_host::{CoverRequirement, ErasedTest, serve_tests};

fn main() {
    let tests: Vec<Box<dyn ErasedTest>> = vec![
        Box::new(wire::WireTest),
        Box::new(relay::RelayTest),
        Box::new(pane::PaneTest),
    ];
    if let Err(err) = serve_tests(tests) {
        eprintln!("tear-mcp: {err}");
        std::process::exit(1);
    }
}

/// A model's coverage requirements: each label, collected in its check, must
/// be reached by at least that percent of the passing trials (`0` once).
fn cover(list: &[(&str, f64)]) -> Vec<CoverRequirement> {
    list.iter()
        .map(|&(label, min_percent)| CoverRequirement {
            label: label.to_owned(),
            min_percent,
        })
        .collect()
}
