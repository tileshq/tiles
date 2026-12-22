//! The differential harness: its terminal, its comparison, a difference
//! planted in a session it must find, and every recorded session through
//! every path (the differential job's).

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use tiles_term::compose::card_id;

use super::*;

/// Faults where two paths that must agree do not, on a recorded session
/// under `fixtures/compose/`: the session and the two paths. Each is a
/// fault of its own to mend; its fix removes its line here, and a line
/// whose fault no longer shows fails [`recorded_sessions`].
const KNOWN: &[(&str, &str, &str)] = &[
    // After a wheel scroll `OpenCode` writes only the digits that changed in
    // each token row; the painter's placeholder route leaves each such digit
    // over its card and the card's cells on the two conversation rows it
    // left, and the composed screen draws them right.
    (
        "konsole/opencode-wheel.txt",
        "painter-kitty",
        "composed-kitty",
    ),
    // The same fault against the painter's own text route: the card's
    // placeholder cells stay on a conversation row the card left.
    (
        "konsole/opencode-wheel.txt",
        "painter-text",
        "painter-kitty",
    ),
];

/// The terminal a synthetic log names.
const FACTS: &[u8] = br#"{"da1":"62;","da2":"1;4000;32","version":"kitty(0.32.2)","keyboard":true,"colours":[[216,222,233],[16,20,24],[216,222,233]],"cell_px":[9,18],"sync":true,"answered":true}"#;

/// A short session: a line, a card's block of three rows with a line after
/// it, and `last` typed after a pause; each write half a second after the
/// one before, so each is followed by a quiet point.
fn session(last: &[u8]) -> Session {
    let mut bytes = Vec::new();
    {
        let mut w = log::Writer::new(&mut bytes).unwrap();
        w.write(0, &Rec::Facts(FACTS)).unwrap();
        w.write(0, &Rec::Resize { rows: 12, cols: 50 }).unwrap();
        let id = card_id("a1b2c3").unwrap();
        w.write(
            1_000,
            &Rec::Card {
                id,
                cols: 20,
                rows: 3,
            },
        )
        .unwrap();
        w.write(10_000, &Rec::Out(b"\x1b[2J\x1b[Hthe question\r\n"))
            .unwrap();
        w.write(
        500_000,
        &Rec::Out(
            b"[tile:a1b2c3 01/03] Signups\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\nthe answer\r\n",
        ),
    )
    .unwrap();
        w.write(1_000_000, &Rec::Out(last)).unwrap();
        w.write(1_500_000, &Rec::Out(b"> ")).unwrap();
    }
    Session::new("synthetic", bytes)
}

#[test]
fn a_sized_text_is_drawn_as_its_text() {
    let (out, carry) = sized_as_text(b"Ask\x1b]66;w=1;\xe2\x80\xa6\x1b\\ me\x1b]66;w=3;ab\x07.");
    assert_eq!(String::from_utf8(out).unwrap(), "Ask\u{2026} meab .");
    assert_eq!(carry, b"");
    // A blank asks where the cursor goes and draws nothing.
    let (out, _) = sized_as_text(b"a\x1b]66;w=1; \x07b");
    assert_eq!(out, b"ab");
    // One cut short waits for the rest.
    let (out, carry) = sized_as_text(b"a\x1b]66;w=1;x");
    assert_eq!(
        (out.as_slice(), carry.as_slice()),
        (&b"a"[..], &b"\x1b]66;w=1;x"[..])
    );
    let (out, carry) = sized_as_text(b"a\x1b]6");
    assert_eq!(
        (out.as_slice(), carry.as_slice()),
        (&b"a"[..], &b"\x1b]6"[..])
    );
}

#[test]
fn a_picture_is_named_by_where_it_went_and_the_order_of_its_ids() {
    let mut term = Terminal::new(5, 20);
    let frame = term
        .write(
            b"\x1b[3;5H\x1b_Ga=T,i=77,f=100;QUJD\x1b\\\x1b[1;1H\x1b_Ga=p,i=91,p=4\x1b\\\x1b_Ga=d,d=I,i=77\x1b\\",
            Duration::ZERO,
            false,
        )
        .unwrap();
    let names: Vec<&str> = frame
        .pictures
        .iter()
        .map(|p| p.split(" payload").next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "G a=T,i=#0,f=100 at 2,4",
            "G a=p,i=#1,p=#2 at 0,0",
            "G a=d,d=I,i=#0 at 0,0"
        ]
    );
    // The same picture under other ids is the same frame.
    let mut other = Terminal::new(5, 20);
    let again = other
        .write(
            b"\x1b[3;5H\x1b_Ga=T,i=5,f=100;QUJD\x1b\\\x1b[1;1H\x1b_Ga=p,i=6,p=7\x1b\\\x1b_Ga=d,d=I,i=5\x1b\\",
            Duration::ZERO,
            false,
        )
        .unwrap();
    assert_eq!(frame, again);
}

#[test]
fn deletes_sent_back_to_back_draw_the_same_in_any_order() {
    // Deleting one image never changes another, so the order of deletes
    // sent together is no part of the drawing; the painter sends them in
    // the order its maps hold them, which varies from run to run.
    let shown = b"\x1b_Ga=T,i=32,f=100;QUJD\x1b\\\x1b_Ga=T,i=35,f=100;QUJD\x1b\\";
    let frame = |deletes: &[u8]| {
        let mut term = Terminal::new(5, 20);
        term.write(shown, Duration::ZERO, false).unwrap();
        term.write(deletes, Duration::ZERO, false).unwrap()
    };
    let one = frame(b"\x1b_Ga=d,d=I,q=2,i=32\x1b\\\x1b_Ga=d,d=I,q=2,i=35\x1b\\");
    let other = frame(b"\x1b_Ga=d,d=I,q=2,i=35\x1b\\\x1b_Ga=d,d=I,q=2,i=32\x1b\\");
    assert_eq!(one, other);
    // Anything sent between two deletes keeps them in their order.
    let one = frame(b"\x1b_Ga=d,d=I,q=2,i=32\x1b\\x\x1b_Ga=d,d=I,q=2,i=35\x1b\\");
    let other = frame(b"\x1b_Ga=d,d=I,q=2,i=35\x1b\\x\x1b_Ga=d,d=I,q=2,i=32\x1b\\");
    assert_ne!(one.pictures, other.pictures);
}

#[test]
fn a_session_is_named_by_its_path_under_the_fixtures() {
    let dir = std::env::temp_dir().join(format!("tiles-diff-{}", std::process::id()));
    let path = dir.join("compose/kitty/one.txt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, log::to_text(&session(b"").bytes)).unwrap();
    assert_eq!(Session::read(&path).unwrap().name, "kitty/one.txt");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_paths_agree_on_a_session_with_a_card() {
    let (drawn, compared) = replay(&session(b"more words\r\n"), Keep::default()).unwrap();
    assert!(drawn.iter().all(|d| d.frames > 0));
    for ((a, b), c) in AGREE.iter().zip(&compared) {
        assert!(
            c.difference.is_none(),
            "{} and {}: {}",
            a.name(),
            b.name(),
            c.difference.as_ref().unwrap()
        );
        assert!(c.points >= 3, "{} and {}: {c:?}", a.name(), b.name());
    }
}

/// `writes` on a screen of 12 rows with the card `a1b2c3` of three rows,
/// each half a second after the one before.
fn session_of(writes: &[&[u8]]) -> Session {
    let mut bytes = Vec::new();
    {
        let mut w = log::Writer::new(&mut bytes).unwrap();
        w.write(0, &Rec::Facts(FACTS)).unwrap();
        w.write(0, &Rec::Resize { rows: 12, cols: 50 }).unwrap();
        let id = card_id("a1b2c3").unwrap();
        w.write(
            1_000,
            &Rec::Card {
                id,
                cols: 20,
                rows: 3,
            },
        )
        .unwrap();
        for (n, out) in (0u64..).zip(writes) {
            w.write(10_000 + n * 500_000, &Rec::Out(out)).unwrap();
        }
    }
    Session::new("synthetic", bytes)
}

/// `OpenCode` writes only the cells that changed in its own model: a token
/// row over "Said." skips the "i" that "[tile" has in the same cell, and
/// skips it again when "Said." comes back, since in its model the "i"
/// never left. Every path keeps the line whole, whether the block goes or
/// moves up two rows (fixed on main by pull request 117; the recorded
/// sessions that showed it hold local paths, so these are their writes).
#[test]
fn the_paths_agree_on_a_line_a_block_scrolled_over() {
    let said = format!("\x1b[5;1HSa\x1b[5;4Hd.{:14}", "");
    let gone = format!("\x1b[4;1H{0:19}{said}\x1b[6;1H{0:19}", "");
    let up = format!(
        "\x1b[2;1H[tile:a1b2c3 01/03]\x1b[3;1H[tile:a1b2c3 02/03]\x1b[4;1H[tile:a1b2c3 03/03]{said}\x1b[6;1H{:19}",
        ""
    );
    for (how, away) in [("scrolled away", &gone), ("scrolled up two rows", &up)] {
        let session = session_of(&[
            b"\x1b[2J\x1b[Hthe question\x1b[5;1HSaid.",
            b"\x1b[4;1H[tile:a1b2c3 01/03]\x1b[5;1H[t\x1b[5;4Hle:a1b2c3 02/03]\x1b[6;1H[tile:a1b2c3 03/03]",
            away.as_bytes(),
            b"\x1b[8;1H> ",
        ]);
        let (_, compared) = replay(&session, Keep::default()).unwrap();
        for ((a, b), c) in AGREE.iter().zip(&compared) {
            assert!(
                c.difference.is_none(),
                "{how}: {} and {}: {}",
                a.name(),
                b.name(),
                c.difference.as_ref().unwrap()
            );
            assert!(c.points >= 3, "{how}: {} and {}: {c:?}", a.name(), b.name());
        }
    }
}

/// A session with one word typed otherwise, through one path, against the
/// session through another, is found at the quiet point after that word,
/// on its row alone.
#[test]
fn a_planted_difference_is_found_at_its_first_frame() {
    let right = session(b"more words\r\n");
    let wrong = session(b"more wards\r\n");
    for (a, b) in AGREE {
        let x = draw(&right, a, Keep::default()).unwrap();
        let y = draw(&wrong, b, Keep::default()).unwrap();
        let found = compare("planted", (a, &x), (b, &y));
        let d = found
            .difference
            .unwrap_or_else(|| panic!("{} and {}: nothing found", a.name(), b.name()));
        assert_eq!(d.at, Duration::from_micros(1_000_000) + QUIET, "{d}");
        assert_eq!(d.rows.len(), 1, "{d}");
        assert!(d.rows[0].1.starts_with("more words"), "{d}");
        assert!(d.rows[0].2.starts_with("more wards"), "{d}");
    }
}

/// A difference on a card's rows is the cards', never the conversation's.
#[test]
fn a_difference_under_a_card_is_not_one() {
    let way = Way::Painter(Route::Text);
    let drawn = draw(&session(b"more words\r\n"), way, Keep::default()).unwrap();
    let mut other = draw(&session(b"more words\r\n"), way, Keep::default()).unwrap();
    let point = other
        .quiet
        .iter_mut()
        .find(|q| !q.cards.is_empty())
        .unwrap();
    let row = usize::from(*point.cards.iter().next().unwrap());
    point.frame.as_mut().unwrap().1[row] = "a card drawn otherwise".into();
    assert_eq!(
        compare("under", (way, &drawn), (way, &other)).difference,
        None
    );
}

#[test]
fn each_row_is_written_once_and_each_frame_by_its_rows() {
    let keep = Keep {
        write: true,
        frames: false,
    };
    let drawn = draw(
        &session(b"more words\r\n"),
        Way::Composed(Sink::Precut),
        keep,
    )
    .unwrap();
    let lines: Vec<&str> = drawn.written.lines().collect();
    let frames = lines.iter().filter(|l| l.starts_with("frame ")).count();
    assert_eq!(frames, drawn.frames);
    let rows: Vec<&str> = lines
        .iter()
        .filter_map(|l| l.strip_prefix("row "))
        .map(|l| l.split_once(' ').map_or("", |(_, r)| r))
        .collect();
    let distinct: BTreeSet<&str> = rows.iter().copied().collect();
    assert_eq!(rows.len(), distinct.len());
    assert!(lines.iter().any(|l| l.starts_with("picture G a=T,")));
}

/// Every recorded session through every path: the pairs of [`AGREE`] agree
/// but for [`KNOWN`], and, with `TILES_DIFF_OUT` set, each path's frames
/// are written there for `scripts/differential.py`. `TILES_DIFF_LOGS`
/// names other logs; `TILES_DIFF_WRITE_ONLY` writes and judges nothing.
/// Frames are written only with `TILES_CUT_INLINE=1`, which has the
/// painter's cutter cut each part where it is asked: with its thread, the
/// pre-cut route's frames differ from one run to the next.
#[test]
#[ignore = "every recorded session through nine paths, some minutes: CI's differential job runs it"]
fn recorded_sessions() {
    let out = std::env::var_os("TILES_DIFF_OUT").map(PathBuf::from);
    assert!(
        out.is_none() || std::env::var_os("TILES_CUT_INLINE").is_some_and(|v| v == "1"),
        "TILES_DIFF_OUT needs TILES_CUT_INLINE=1, or the pre-cut frames differ between runs"
    );
    let judge = std::env::var_os("TILES_DIFF_WRITE_ONLY").is_none();
    let fixtures = std::env::var_os("TILES_DIFF_LOGS").is_none();
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
    }
    let logs = logs();
    assert!(!logs.is_empty(), "no recorded session");
    let keep = Keep {
        write: out.is_some(),
        frames: false,
    };
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) = logs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let session = Session::read(path).unwrap();
                    let (drawn, compared) = replay(&session, keep).unwrap();
                    if let Some(dir) = &out {
                        for (way, d) in Way::ALL.iter().zip(&drawn) {
                            let file =
                                format!("{}.{}.frames", session.name.replace('/', "~"), way.name());
                            std::fs::write(dir.join(file), &d.written).unwrap();
                        }
                    }
                    results.lock().unwrap().push((session.name, compared));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| a.0.cmp(&b.0));
    let mut found = Vec::new();
    let mut points = vec![0; AGREE.len()];
    for (name, compared) in &results {
        for (n, c) in compared.iter().enumerate() {
            points[n] += c.points;
            if let Some(d) = &c.difference {
                found.push(((name.as_str(), AGREE[n].0.name(), AGREE[n].1.name()), d));
            }
        }
    }
    for ((a, b), n) in AGREE.iter().zip(&points) {
        println!("{} and {}: {n} quiet points compared", a.name(), b.name());
    }
    if !judge {
        return;
    }
    for ((a, b), n) in AGREE.iter().zip(&points) {
        assert!(*n > 0, "{} and {} were never compared", a.name(), b.name());
    }
    let new: Vec<String> = found
        .iter()
        .filter(|(key, _)| !KNOWN.contains(key))
        .map(|(_, d)| d.to_string())
        .collect();
    let gone: Vec<String> = KNOWN
        .iter()
        .filter(|key| fixtures && !found.iter().any(|(k, _)| k == *key))
        .map(|(s, a, b)| format!("{s}: {a} and {b}"))
        .collect();
    assert!(
        new.is_empty(),
        "paths that must draw the same differ:\n{}",
        new.join("\n")
    );
    assert!(
        gone.is_empty(),
        "known faults no longer show; take them out of KNOWN:\n{}",
        gone.join("\n")
    );
}

/// One path's frames over a time span, with the rows its cards take at
/// each quiet point, for a person reading a difference:
/// `TILES_DIFF_SHOW='<log>|<path name>|<from ms>|<to ms>'`.
#[test]
#[ignore = "prints a span of frames for a person"]
fn show() {
    let spec = std::env::var("TILES_DIFF_SHOW").unwrap();
    let parts: Vec<&str> = spec.split('|').collect();
    let session = Session::read(Path::new(parts[0])).unwrap();
    let way = Way::ALL.into_iter().find(|w| w.name() == parts[1]).unwrap();
    let from = Duration::from_millis(parts[2].parse().unwrap());
    let to = Duration::from_millis(parts[3].parse().unwrap());
    let keep = Keep {
        write: false,
        frames: true,
    };
    let drawn = draw(&session, way, keep).unwrap();
    for (n, f) in drawn.kept.iter().enumerate() {
        if f.at < from || f.at > to {
            continue;
        }
        println!(
            "frame {n} at {:.3} s, cursor {:?}",
            f.at.as_secs_f64(),
            f.cursor
        );
        for (y, row) in f.text.iter().enumerate() {
            println!("{y:3}|{}", row.trim_end());
        }
        for p in &f.pictures {
            println!("    picture {p}");
        }
    }
    for q in &drawn.quiet {
        let frame = q.frame.as_ref().map(|f| f.0);
        println!(
            "quiet {:.3} s frame {frame:?} cards {:?}",
            q.at.as_secs_f64(),
            q.cards
        );
    }
}
