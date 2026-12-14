//! A terminal answers only what it was asked: a test that plays the
//! terminal writes its answers once Tiles' questions are on the screen.
//! What the terminal sent before them is an earlier command's, and Tiles
//! drops the answers in it (ADR-149).

use std::io::Read;

/// Reads what `pty` shows until Tiles has asked its first round of
/// questions, and returns all of it: the questions, what came before them,
/// and anything after them read in the same go.
pub fn first_questions(pty: &mut impl Read) -> Vec<u8> {
    let q = tiles_term::detect::QUERIES.as_bytes();
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    while !seen.windows(q.len()).any(|w| w == q) {
        match pty.read(&mut buf) {
            Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
            _ => panic!(
                "Tiles never asked its questions: {:?}",
                String::from_utf8_lossy(&seen)
            ),
        }
    }
    seen
}
