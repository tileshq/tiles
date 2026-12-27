//! The host binary for this crate's tear model tests (ADR-147).
//!
//! tear drives it: `tear test --host target/debug/examples/tear-models`
//! after `cargo build -p tiles-term --features compose --example
//! tear-models`. Each test opens real tiles-term code, offers tear the
//! actions it may take next, and asserts named facts after every step; a
//! failure shrinks to the fewest steps and prints a `tpbt1_` replay token.
//! Run with no tear channel, it serves on standard input and output.
//!
//! [`stream`] and [`compose`] ask whether the screen is right; [`frames`]
//! asks what each frame of a long session costs (ADR-209).

mod bounds;
mod compose;
mod frames;
mod seeds;
mod stream;

use tear_host::{CoverRequirement, ErasedTest, serve_tests};

fn main() {
    let tests: Vec<Box<dyn ErasedTest>> = vec![
        Box::new(stream::StreamTest),
        Box::new(compose::ScreenTest),
        Box::new(frames::FrameTest),
    ];
    if let Err(err) = serve_tests(tests) {
        eprintln!("tear-models: {err}");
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
