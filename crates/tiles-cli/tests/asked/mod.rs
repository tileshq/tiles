//! A terminal answers only what it was asked: a test that plays the
//! terminal writes its answers once Tiles' questions are on the screen.
//! What the terminal sent before them is an earlier command's, and Tiles
//! drops the answers in it (ADR-149).

use std::io::Read;

/// The tail every first-round question list ends with, whether full
/// ([`tiles_term::detect::QUERIES`]) or a plain terminal's shorter list.
const FIRST_QUESTIONS_END: &[u8] = b"\x1b]1337;ReportCellSize\x1b\\\x1b[c";

/// Reads what `pty` shows until Tiles has asked its first round of
/// questions, and returns all of it: the questions, what came before them,
/// and anything after them read in the same go.
pub fn first_questions(pty: &mut impl Read) -> Vec<u8> {
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    while !seen
        .windows(FIRST_QUESTIONS_END.len())
        .any(|w| w == FIRST_QUESTIONS_END)
    {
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
