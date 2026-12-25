//! The terminal's answers to the cards' graphics commands, taken out of the
//! person's keys on their way to the harness.
//!
//! Every graphics command Tiles sends asks the terminal for no answer
//! (`q=2`), yet iTerm2 answers each with `ESC _ G i=0;OK ESC \`. That comes
//! back on the keyboard's side of the terminal, so passed on as it came it
//! reaches the harness as keys after every card.
//!
//! What an answer is, whole or cut, is the terminal's answers' one
//! definition ([`answer`]); of those, only the graphics ones (`ESC _ G`) are
//! taken out here, as every other answer is to the harness's own question.
//! Bytes that may begin one are held until it is whole, and dropped; as soon
//! as they cannot be one, they go on as they came. Only an answer cut
//! between two reads is held across them, for [`CUT`] and [`LONGEST`] bytes
//! at most: past either, what was held goes on, as a lone Esc key must. Cut
//! before its `G`, it is held only when the read filled its buffer: else
//! that Esc, or Alt with `_`, is the person's and goes on at once, never
//! joined to the next key.

use std::io::Write;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tiles_term::detect::{Answer, answer};

/// How an answer to a graphics command starts.
const GRAPHICS: &[u8] = b"\x1b_G";

/// What a read of the keys holds at most (`wrap::read_keys`).
const BUFFER: usize = 4096;

/// How long the rest of an answer cut between two reads is waited for, as
/// the invisible screen's input waits for the rest of a cut sequence.
pub const CUT: Duration = Duration::from_millis(50);

/// The most bytes of a cut answer held: a kitty error names its code and a
/// short reason. Past that, what was held is the person's.
const LONGEST: usize = 256;

/// The keys' state between reads: the start of an answer, held.
#[derive(Debug, Default)]
pub struct Answers {
    held: Vec<u8>,
}

impl Answers {
    /// Whether bytes are held for the rest of an answer: the next read is
    /// waited for no longer than [`CUT`], then [`Answers::flush`].
    #[must_use]
    pub fn holding(&self) -> bool {
        !self.held.is_empty()
    }

    /// The keys among `bytes`, one read, the graphics answers taken out.
    pub fn take(&mut self, bytes: &[u8]) -> Vec<u8> {
        let full = bytes.len() >= BUFFER;
        let mut read = std::mem::take(&mut self.held);
        read.extend_from_slice(bytes);
        let mut keys = Vec::with_capacity(read.len());
        let mut i = 0;
        while let Some(rest) = read.get(i..).filter(|r| !r.is_empty()) {
            match answer(rest) {
                Some(Answer::Own(n)) if rest.starts_with(GRAPHICS) => i += n,
                Some(Answer::Cut) if held(rest, full) => {
                    self.held = rest.to_vec();
                    break;
                }
                // A key, or a byte of an answer to the harness's question.
                _ => {
                    keys.push(rest[0]);
                    i += 1;
                }
            }
        }
        keys
    }

    /// The rest of an answer did not come: what was held is the person's.
    pub fn flush(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

/// Whether `rest`, which the read ends in and an answer cut by that end
/// ([`Answer::Cut`]), is held for the rest of a graphics answer: it starts
/// as one, is no longer than [`LONGEST`], and reaches its `G` unless the
/// read was `full`.
fn held(rest: &[u8], full: bool) -> bool {
    let n = rest.len().min(GRAPHICS.len());
    rest[..n] == GRAPHICS[..n] && rest.len() <= LONGEST && (full || n == GRAPHICS.len())
}

/// Writes `typed`, then every read on `keys`, to the harness through `to`,
/// the graphics answers taken out, until `keys` ends or a write fails.
pub fn pass_keys(typed: &[u8], keys: &mpsc::Receiver<Vec<u8>>, to: &mut impl Write) {
    pass_keys_by(typed, keys, to, |keys| keys);
}

/// [`pass_keys`], each read's keys, the graphics answers taken out, going
/// through `each` on their way to the harness.
pub fn pass_keys_by(
    typed: &[u8],
    keys: &mpsc::Receiver<Vec<u8>>,
    to: &mut impl Write,
    mut each: impl FnMut(Vec<u8>) -> Vec<u8>,
) {
    if !typed.is_empty() && to.write_all(typed).is_err() {
        return;
    }
    let mut answers = Answers::default();
    loop {
        let read = if answers.holding() {
            keys.recv_timeout(CUT)
        } else {
            keys.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let out = match read {
            Ok(bytes) => answers.take(&bytes),
            Err(RecvTimeoutError::Timeout) => answers.flush(),
            Err(RecvTimeoutError::Disconnected) => {
                let _ = to.write_all(&each(answers.flush()));
                return;
            }
        };
        let out = if out.is_empty() { out } else { each(out) };
        if !out.is_empty() && to.write_all(&out).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::{Answers, CUT, pass_keys};

    /// What iTerm2 3.7.9 sends back after each card.
    const OK: &[u8] = b"\x1b_Gi=0;OK\x1b\\";

    /// The keys the harness is given when the terminal's input comes in
    /// `reads`.
    fn harness_gets(reads: &[&[u8]]) -> Vec<u8> {
        let (tx, rx) = mpsc::channel();
        for read in reads {
            tx.send(read.to_vec()).unwrap();
        }
        drop(tx);
        let mut harness = Vec::new();
        pass_keys(b"", &rx, &mut harness);
        harness
    }

    #[test]
    fn iterm2_s_answer_to_a_card_never_reaches_the_harness() {
        let whole = [b"ab".as_slice(), OK, b"cd"].concat();
        assert_eq!(harness_gets(&[&whole]), b"abcd");
        // Cut between two reads anywhere after its `G`.
        for at in 3..OK.len() {
            let (head, tail) = OK.split_at(at);
            let first = [b"ab".as_slice(), head].concat();
            let second = [tail, b"cd"].concat();
            assert_eq!(harness_gets(&[&first, &second]), b"abcd", "cut at {at}");
        }
        // Before it, only where the read filled its buffer.
        for at in 1..3 {
            let (head, tail) = OK.split_at(at);
            let first = [&vec![b'a'; 4096 - at][..], head].concat();
            let second = [tail, b"cd"].concat();
            let mut want = vec![b'a'; 4096 - at];
            want.extend_from_slice(b"cd");
            assert_eq!(harness_gets(&[&first, &second]), want, "full, cut at {at}");
        }
        // Back to back, and an error answer.
        let two = [OK, OK, b"\x1b_Gi=7;ENOENT:no such image\x1b\\x"].concat();
        assert_eq!(harness_gets(&[&two]), b"x");
    }

    #[test]
    fn every_key_and_sequence_that_is_no_answer_goes_on_as_it_came() {
        for keys in [
            b"\x1b".as_slice(),
            b"\x1b\x1b",
            b"\x1b[A\x1b[1;5C",
            b"\x1b_",
            b"\x1b_x",
            b"\x1b_G",
            b"\x1b_Gi=0;OK",
            b"\x1b_Gi=0;OK\x1b",
            b"\x1b_Gi=0;OK\x1b[A",
            b"\x1b_Gi\r",
            // The harness's own questions' answers.
            b"\x1b]11;rgb:1/2/3\x1b\\",
            b"\x1bP>|x\x1b\\",
            b"\x1b[?1u\x1b[?62;4c",
            b"\x1b]a",
        ] {
            assert_eq!(harness_gets(&[keys]), keys, "{keys:?}");
            // Byte by byte, each its own read: no Esc waits for the next.
            let reads: Vec<&[u8]> = keys.chunks(1).collect();
            assert_eq!(harness_gets(&reads), keys, "{keys:?} byte by byte");
        }
    }

    #[test]
    fn a_graphics_answer_runs_to_its_first_st_as_every_answer_does() {
        // Alt with `_` and `G`, then an answer, in one read: one APC string
        // to the answer's ST, as the terminal's answers are read everywhere.
        let joined = [b"\x1b_G".as_slice(), OK].concat();
        assert_eq!(harness_gets(&[&joined]), b"");
        assert_eq!(harness_gets(&["\x1b_Gcaf\u{e9}\x1b\\".as_bytes()]), b"");
        // An answer to the harness's own question, then iTerm2's.
        let both = [b"\x1b]a".as_slice(), OK].concat();
        assert_eq!(harness_gets(&[&both]), b"\x1b]a");
        // A whole answer of any length is one; a cut one is held for no
        // more than the longest answer.
        let long = [b"\x1b_G".as_slice(), &[b'a'; 300], b"\x1b\\"].concat();
        assert_eq!(harness_gets(&[&long]), b"");
        let (head, tail) = long.split_at(290);
        assert_eq!(harness_gets(&[head, tail]), long, "cut past the longest");
    }

    #[test]
    fn keys_before_an_answer_are_not_held_for_it() {
        let mut answers = Answers::default();
        assert_eq!(answers.take(b"ab\x1b_Gi=0;"), b"ab");
        assert!(answers.holding());
        assert_eq!(answers.take(b"OK\x1b\\cd"), b"cd");
        assert!(!answers.holding());
    }

    #[test]
    fn a_lone_esc_reaches_the_harness_once_no_answer_follows_it() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let (wrote, written) = mpsc::channel();
        let passing = std::thread::spawn(move || {
            pass_keys(b"", &rx, &mut Harness(wrote));
        });
        tx.send(b"\x1b".to_vec()).unwrap();
        let got = written
            .recv_timeout(CUT + Duration::from_secs(2))
            .expect("Esc never reached the harness");
        assert_eq!(got, b"\x1b");
        drop(tx);
        passing.join().unwrap();
    }

    #[test]
    fn an_esc_key_and_the_next_key_reach_the_harness_as_two_writes() {
        for first in [b"\x1b".as_slice(), b"\x1b_"] {
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            let (wrote, written) = mpsc::channel();
            let passing = std::thread::spawn(move || {
                pass_keys(b"", &rx, &mut Harness(wrote));
            });
            tx.send(first.to_vec()).unwrap();
            std::thread::sleep(Duration::from_millis(30));
            tx.send(b"j".to_vec()).unwrap();
            drop(tx);
            passing.join().unwrap();
            let writes: Vec<Vec<u8>> = written.iter().collect();
            assert_eq!(writes, [first.to_vec(), b"j".to_vec()], "{first:?}");
        }
    }

    #[test]
    fn keys_kept_from_the_wait_go_first() {
        let (tx, rx) = mpsc::channel();
        tx.send([OK, b"b"].concat()).unwrap();
        drop(tx);
        let mut harness = Vec::new();
        pass_keys(b"a", &rx, &mut harness);
        assert_eq!(harness, b"ab");
    }

    /// The harness's side, each write sent on as it is made.
    struct Harness(mpsc::Sender<Vec<u8>>);

    impl std::io::Write for Harness {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .send(buf.to_vec())
                .map_err(|_| std::io::ErrorKind::BrokenPipe)?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
