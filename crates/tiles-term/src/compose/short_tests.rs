use crate::block;
use crate::compose::memory::Vt100Memory;
use crate::compose::types::{Grid, Memory};

/// The screen's rows after `lines` were written `col` columns in from row
/// `top`.
fn screen(lines: &[String], top: usize, col: usize, cols: u16) -> Vec<String> {
    let mut m = Vt100Memory::new(24, cols);
    m.feed(b"\x1b[?1049h");
    for (n, line) in lines.iter().enumerate() {
        m.feed(format!("\x1b[{};{}H{line}", top + n + 1, col + 1).as_bytes());
    }
    rows(&mut m)
}

fn rows(m: &mut Vt100Memory) -> Vec<String> {
    let mut g = Grid::default();
    m.grid(&mut g);
    (0..g.rows)
        .map(|y| {
            g.chars(y)
                .into_iter()
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn long(rows: u16) -> Vec<String> {
    block::lines("5fab86", rows, "Signups dipped", 60)
}

fn short(rows: u16) -> Vec<String> {
    block::short_lines("5fab86", rows, "Signups dipped", 60)
}

#[test]
fn a_short_block_reads_as_the_long_one_wherever_it_stands_and_however_it_is_cut() {
    for n in [1, 2, 3, 8, 9, 10, 17, 22, 41, 99] {
        let (a, b) = (long(n), short(n));
        for col in [0, 2, 5] {
            for first in 0..a.len() {
                for len in [8, 12, 20] {
                    let end = (first + len).min(a.len());
                    // A view of fewer rows than an anchor's step may name no
                    // card: it is blank there, the next test says.
                    if end - first < 8.min(a.len()) && end != a.len() {
                        continue;
                    }
                    assert_eq!(
                        screen(&b[first..end], 2, col, 80),
                        screen(&a[first..end], 2, col, 80),
                        "{n} rows from {first} to {end} at {col}"
                    );
                }
            }
        }
    }
}

#[test]
fn rows_no_token_vouches_for_are_blank_and_a_mark_in_text_stands() {
    let b = short(22);
    assert!(screen(&b[1..6], 2, 2, 80).iter().all(String::is_empty));
    for text in [
        "see [t13] there",
        "[t13] is a note",
        "[t13]",
        "[t99]",
        "x [t02]",
    ] {
        assert_eq!(screen(&[text.into()], 2, 0, 80)[2], text);
    }
    // A number that does not follow belongs to no block above.
    let odd = vec![b[0].clone(), "[t05]".into(), "[t06]".into()];
    let got = screen(&odd, 0, 0, 80);
    assert_eq!(
        (got[0].as_str(), got[1].as_str(), got[2].as_str()),
        (b[0].as_str(), "", "")
    );
    // Past the card's last row.
    let past = vec![long(3)[2].clone(), "[t04]".into(), "[t05]".into()];
    assert_eq!(screen(&past, 0, 0, 80)[1], "");
}

#[test]
fn a_block_typed_a_character_at_a_time_never_shows_a_short_mark_once_it_has_its_card() {
    let (a, b) = (long(22), short(22));
    let mut m = Vt100Memory::new(30, 80);
    m.feed(b"\x1b[?1049h\x1b[H");
    for (n, line) in b.iter().enumerate() {
        for at in 1..=line.len() {
            m.feed(&line.as_bytes()[at - 1..at]);
            let got = rows(&mut m);
            assert_eq!(&got[..n], &a[..n], "rows above row {n}");
            let typed = &got[n];
            assert!(
                a[n].starts_with(typed.as_str()) || block::short_row(typed).is_some() && n == 0,
                "row {n} typed to {at}: {typed:?}"
            );
            let last: Vec<char> = typed.chars().collect();
            assert!(
                at < 2
                    || n == 0
                    || block::partial(&last).is_some()
                    || !block::find(&last).is_empty(),
                "{typed:?}"
            );
        }
        m.feed(b"\r\n");
    }
    assert_eq!(&rows(&mut m)[..22], &a[..]);
}

#[test]
fn two_copies_two_cards_and_another_sessions_keep_their_own_ids() {
    let one = short(10);
    let two = block::short_lines("00aa11", 10, "Other", 60);
    let mut text = one.clone();
    text.extend(two.clone());
    let mut want = long(10);
    want.extend(block::lines("00aa11", 10, "Other", 60));
    assert_eq!(
        &screen(&text, 1, 2, 80)[1..21],
        &want.iter().map(|l| format!("  {l}")).collect::<Vec<_>>()[..]
    );
    // Side by side, each in its own column.
    let mut m = Vt100Memory::new(24, 120);
    m.feed(b"\x1b[?1049h");
    for (n, l) in long(5).iter().enumerate() {
        m.feed(format!("\x1b[{};1H{l}\x1b[{};61H{l}", n + 1, n + 1).as_bytes());
    }
    let got = rows(&mut m);
    assert_eq!(got[1], format!("{:<60}{}", long(5)[1], long(5)[1]));
}

#[test]
fn a_bar_at_the_left_is_passed_and_a_narrow_or_taken_row_is_blank() {
    let b: Vec<String> = short(9).iter().map(|l| format!("│ {l}")).collect();
    let a: Vec<String> = long(9).iter().map(|l| format!("│ {l}")).collect();
    assert_eq!(screen(&b, 0, 0, 80), screen(&a, 0, 0, 80));
    // Nineteen columns are what a token takes: with fewer left there is
    // nothing to write it in.
    let got = screen(&short(9), 0, 4, 21);
    assert_eq!(got[2], "");
    // Text inside those columns is not the block's.
    let mut taken = short(9);
    taken[2].push_str(" note");
    assert_eq!(screen(&taken, 0, 0, 80)[2], "[t03] note");
}

#[test]
fn kept_lines_and_the_tail_read_the_same() {
    let (a, b) = (long(22), short(22));
    let write = |lines: &[String]| {
        let mut m = Vt100Memory::new(12, 80);
        m.feed(format!("above\r\n{}\r\nbelow", lines.join("\r\n")).as_bytes());
        m
    };
    let (mut long, mut short) = (write(&a), write(&b));
    for up in 0..12 {
        assert_eq!(rows(&mut short), rows(&mut long), "{up} up");
        long.scroll(1);
        short.scroll(1);
    }
    assert_eq!(short.tail(50), long.tail(50));
}

#[test]
fn hostile_marks_never_panic_and_write_inside_the_screen() {
    for cols in [1, 4, 5, 18, 19, 20, 80] {
        let mut m = Vt100Memory::new(24, cols);
        m.feed(b"\x1b[?1049h");
        for n in 0..200 {
            let text = [
                "[t01]",
                "[tile:5fab86 01/22]",
                "[t02]",
                "[t9",
                "[t",
                "[t03]漢",
                "漢[t04]",
                "[tile:5fab86 99/99]",
                "[t99]",
                "[tile:5fab86 02/01]",
                "[t00]",
            ][n % 11];
            m.feed(format!("\x1b[{};{}H{text}", n % 25 + 1, n * 7 % 90 + 1).as_bytes());
            let mut g = Grid::default();
            m.grid(&mut g);
            assert_eq!(g.cells.len(), 24 * usize::from(cols));
            for row in g.cells.chunks(usize::from(cols)) {
                for (x, c) in row.iter().enumerate() {
                    assert!(c.width != 2 || row.get(x + 1).is_some_and(|c| c.width == 0));
                    assert!(c.width != 0 || x > 0 && row[x - 1].width == 2);
                }
            }
        }
    }
}
