//! The sixel sink's bytes on the benches' sessions, pinned: a change that
//! makes the stream path faster must send every terminal the same bytes.
//! A change meant to change them updates these and says why.

use tiles_bench::session::Session;
use tiles_bench::stream;
use tiles_term::compose::route::Sink;

/// FNV-1a, 64 bits, over `bytes` from `hash`.
fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_sixel_stream_of_each_session_is_pinned() {
    let got: Vec<(&str, usize, u64)> = Session::all()
        .iter()
        .map(|session| {
            let (mut len, mut hash) = (0, 0xcbf2_9ce4_8422_2325);
            stream::pipe(session, Sink::Sixel, |bytes| {
                len += bytes.len();
                hash = fnv(hash, bytes);
            });
            (session.name, len, hash)
        })
        .collect();
    // Each session's bytes, and how many, as the sink wrote them before the
    // encoder was made faster.
    let want = [
        ("codex", 21_460, 0xac32_fbfa_b946_924f),
        ("claude", 35_186, 0x205c_32d0_fc8d_cc47),
        ("opencode", 132_649, 0x19dd_4dfd_f987_be8f),
        ("opencode-wheel", 108_908, 0xf39b_6759_847b_6e46),
        ("pi-moved", 105_379, 0xe6aa_fff3_f1f0_4490),
    ];
    assert_eq!(got, want);
}
