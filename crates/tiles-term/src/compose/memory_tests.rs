use std::fmt::Write as _;

use super::Vt100Memory;
use crate::compose::MAX_SIZE;
use crate::compose::types::{
    BOLD, Cell, Colour, CursorShape, DIM, Grid, INVERSE, ITALIC, Memory, UNDERLINE, Underline,
};

/// The lines a test stream scrolls off a `rows`-row screen: `line 0` up.
fn lines(n: usize) -> Vec<u8> {
    let mut out = String::new();
    for i in 0..n {
        if i > 0 {
            out.push_str("\r\n");
        }
        let _ = write!(out, "line {i}");
    }
    out.into_bytes()
}

fn row(grid: &Grid, y: u16) -> &[Cell] {
    let w = usize::from(grid.cols);
    &grid.cells[usize::from(y) * w..][..w]
}

fn text(cells: &[Cell]) -> String {
    let line: String = cells
        .iter()
        .filter(|c| c.width > 0)
        .map(|c| match c.text.as_str() {
            "" => " ",
            t => t,
        })
        .collect();
    line.trim_end().to_string()
}

fn grid(memory: &mut Vt100Memory) -> Grid {
    let mut out = Grid::default();
    memory.grid(&mut out);
    out
}

/// The `Grid` invariants of scope.md section 2.
fn check(grid: &Grid) {
    assert_eq!(
        grid.cells.len(),
        usize::from(grid.rows) * usize::from(grid.cols)
    );
    assert!(grid.rows > 0 && grid.cols > 0);
    assert!(grid.cursor.row < grid.rows && grid.cursor.col < grid.cols);
    assert!(!grid.alternate || (grid.kept == 0 && grid.up == 0));
    assert!(grid.up <= grid.kept);
    assert_eq!(grid.links, Vec::<String>::new());
    for y in 0..grid.rows {
        let row = row(grid, y);
        for (x, c) in row.iter().enumerate() {
            match c.width {
                0 => {
                    assert_eq!(c.text.as_str(), "");
                    assert!(x > 0 && row[x - 1].width == 2, "half at {y},{x}");
                }
                1 => {}
                2 => {
                    assert_ne!(c.text.as_str(), "");
                    assert!(
                        row.get(x + 1).is_some_and(|c| c.width == 0),
                        "wide at {y},{x}"
                    );
                }
                w => panic!("width {w}"),
            }
            assert!(c.text.as_str().len() <= 22);
            for ch in c.text.as_str().chars() {
                assert!(
                    !ch.is_control()
                        && !matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                            | '\u{200e}' | '\u{200f}' | '\u{61c}' | '\u{10eeee}'),
                    "{ch:?} in a cell"
                );
            }
        }
    }
}

/// xorshift64: the same streams on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }
}

/// A stream of text, wide and combining characters, colours, moves, erases,
/// inserts, regions and screen switches, as the router passes them.
fn stream(rng: &mut Rng, pieces: usize) -> Vec<u8> {
    const TEXT: [&str; 12] = [
        "hello ",
        "world",
        "漢字",
        "🙂",
        "e\u{301}",
        "👩\u{200d}💻",
        "│─┐",
        "\u{fe0f}",
        "[tile:abcdef 1/9]",
        "\u{1f1fa}\u{1f1f8}",
        "한글 ",
        "x",
    ];
    const ENDS: [&str; 18] = [
        "A", "B", "C", "D", "E", "F", "G", "J", "K", "L", "M", "P", "S", "T", "X", "@", "d", "H",
    ];
    const SGR: [&str; 12] = [
        "0",
        "1",
        "2",
        "3",
        "4",
        "7",
        "22",
        "31",
        "104",
        "38;5;99",
        "48;2;9;8;7",
        "27;49",
    ];
    let mut out = String::new();
    for _ in 0..pieces {
        let n = rng.below(30);
        let m = rng.below(90);
        match rng.below(20) {
            0..=7 => out.push_str(TEXT[rng.below(TEXT.len())]),
            8 | 9 => out.push_str(["\r\n", "\n", "\r", "\t", "\x08"][rng.below(5)]),
            10..=13 => {
                let end = ENDS[rng.below(ENDS.len())];
                // 3J is the memory's own: a plain screen does not clear its
                // kept lines.
                let n = if end == "J" { n % 3 } else { n };
                let _ = write!(out, "\x1b[{n}{end}");
            }
            14 => {
                let _ = write!(out, "\x1b[{n};{m}H");
            }
            15 | 16 => {
                let _ = write!(out, "\x1b[{}m", SGR[rng.below(SGR.len())]);
            }
            17 => {
                let _ = write!(out, "\x1b[{};{}r", n, n + 1 + rng.below(9));
            }
            18 => out.push_str(["\x1b7", "\x1b8", "\x1bM", "\x1b[?6h", "\x1b[?6l"][rng.below(5)]),
            _ => out.push_str(
                [
                    "\x1b[?1049h",
                    "\x1b[?1049l",
                    "\x1b[?25l",
                    "\x1b[?25h",
                    "\x1b[?47l",
                ][rng.below(5)],
            ),
        }
    }
    out.into_bytes()
}

fn plain_colour(c: vt100::Color) -> Colour {
    match c {
        vt100::Color::Default => Colour::Default,
        vt100::Color::Idx(i) => Colour::Idx(i),
        vt100::Color::Rgb(r, g, b) => Colour::Rgb(r, g, b),
    }
}

/// A plain `vt100` screen fed `bytes`, with the rules the memory keeps over
/// it, as in xterm: a restore gives back the rendition saved on the screen
/// it is on, where `vt100` keeps one save for both screens; and `?1049h`
/// keeps the alternate screen's own saved place, through a reset too, and
/// on that screen the cursor's, where `vt100` puts both home.
fn plain_screen(rows: u16, cols: u16, scrollback: usize, bytes: &[u8]) -> vt100::Parser {
    const MARKS: [&[u8]; 5] = [b"\x1b7", b"\x1b8", b"\x1b[?1049h", b"\x1b[?1049l", b"\x1bc"];
    let mut plain = vt100::Parser::new(rows, cols, scrollback);
    let normal = || b"\x1b[m".to_vec();
    let mut saved = [normal(), normal()];
    let mut alternate_save = None;
    let mut rest = bytes;
    while let Some((at, mark)) = (0..rest.len())
        .find_map(|at| Some(at).zip(MARKS.iter().find(|m| rest[at..].starts_with(m))))
    {
        plain.process(&rest[..at]);
        let was = usize::from(plain.screen().alternate_screen());
        let (y, x) = plain.screen().cursor_position();
        plain.process(mark);
        let on = usize::from(plain.screen().alternate_screen());
        match *mark {
            b"\x1b7" => {
                saved[on] = plain.screen().attributes_formatted();
                if on == 1 {
                    alternate_save = Some((y, x));
                }
            }
            b"\x1b[?1049h" => {
                saved[was] = plain.screen().attributes_formatted();
                if was == 1 {
                    alternate_save = Some((y, x));
                }
                if let Some((row, col)) = alternate_save {
                    let (y, x) = if was == 1 {
                        (y, x)
                    } else {
                        plain.screen().cursor_position()
                    };
                    let back = format!(
                        "\x1b[{};{}H\x1b7\x1b[{};{}H",
                        row + 1,
                        col + 1,
                        y + 1,
                        x + 1
                    );
                    plain.process(back.as_bytes());
                }
            }
            b"\x1bc" => saved[0] = normal(),
            _ => plain.process(&saved[on]),
        }
        rest = &rest[at + mark.len()..];
    }
    plain.process(rest);
    plain
}

/// `grid` shows what a plain `vt100` screen shows.
fn equal(grid: &Grid, screen: &vt100::Screen, seed: u64) {
    assert_eq!((grid.rows, grid.cols), screen.size());
    assert_eq!(grid.alternate, screen.alternate_screen());
    assert_eq!(grid.cursor.shown, !screen.hide_cursor());
    let (y, x) = screen.cursor_position();
    assert_eq!(
        (grid.cursor.row, grid.cursor.col),
        (y, x.min(grid.cols - 1)),
        "seed {seed}"
    );
    for y in 0..grid.rows {
        for x in 0..grid.cols {
            let cell = row(grid, y)[usize::from(x)];
            let plain = screen.cell(y, x).unwrap();
            let at = format!("seed {seed} at {y},{x}");
            let half = row(grid, y)
                .get(usize::from(x + 1))
                .is_some_and(|c| c.width == 0);
            assert_eq!(cell.width == 0, plain.is_wide_continuation(), "{at}");
            assert_eq!(cell.width == 2, half, "{at}");
            if plain.is_wide_continuation() {
                continue;
            }
            // A wide character whose right half was erased shows blank.
            if plain.is_wide() && !half {
                assert_eq!(cell.text.as_str(), "", "{at}");
            } else {
                let want = match plain.contents() {
                    " " => "",
                    t => t,
                };
                assert_eq!(cell.text.as_str(), want, "{at}");
            }
            let s = cell.style;
            assert_eq!(
                (s.fg, s.bg),
                (plain_colour(plain.fgcolor()), plain_colour(plain.bgcolor())),
                "{at}"
            );
            for (bit, on) in [
                (BOLD, plain.bold()),
                (DIM, plain.dim()),
                (ITALIC, plain.italic()),
                (UNDERLINE, plain.underline()),
                (INVERSE, plain.inverse()),
            ] {
                assert_eq!(s.attrs & bit != 0, on, "{at} bit {bit}");
            }
            assert_eq!(s.attrs & !(BOLD | DIM | ITALIC | UNDERLINE | INVERSE), 0);
            assert_eq!(
                s.underline,
                if plain.underline() {
                    Underline::Single
                } else {
                    Underline::None
                }
            );
            assert_eq!((s.underline_colour, s.link), (Colour::Default, 0));
        }
    }
}

#[test]
fn sixty_random_streams_give_the_cells_of_a_plain_screen() {
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (rows, cols) = (
            u16::try_from(4 + rng.below(40)).unwrap(),
            u16::try_from(10 + rng.below(110)).unwrap(),
        );
        let bytes = stream(&mut rng, 400);
        let plain = plain_screen(rows, cols, 0, &bytes);
        let mut memory = Vt100Memory::new(rows, cols);
        // Cut anywhere, a sequence or a character included.
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let n = (1 + rng.below(64)).min(rest.len());
            memory.feed(&rest[..n]);
            rest = &rest[n..];
        }
        let grid = grid(&mut memory);
        check(&grid);
        equal(&grid, plain.screen(), seed);
        assert_eq!(memory.rebuilds(), 0);
    }
}

#[test]
fn a_resize_to_one_row_returns_a_grid_and_loses_nothing_kept() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    let kept = grid(&mut memory).kept;
    memory.resize(1, 80);
    check(&grid(&mut memory));
    // A wrap on a one-row screen is where vt100 itself panics.
    memory.feed("wrap ".repeat(60).as_bytes());
    let one = grid(&mut memory);
    check(&one);
    assert_eq!((one.rows, one.cols), (1, 80));
    assert!(
        text(row(&one, 0)).contains("wrap"),
        "the cursor's row shows"
    );
    memory.resize(24, 80);
    let back = grid(&mut memory);
    check(&back);
    assert!(back.kept >= kept);
    assert_eq!(memory.rebuilds(), 0);
}

#[test]
fn one_column_holds_a_wide_character_without_a_panic() {
    let mut memory = Vt100Memory::new(5, 1);
    memory.feed("漢字x\r\n🙂e\u{301}".as_bytes());
    let g = grid(&mut memory);
    check(&g);
    assert_eq!((g.rows, g.cols), (5, 1));
    memory.resize(1, 1);
    memory.feed("漢字漢字".as_bytes());
    check(&grid(&mut memory));
    memory.resize(0, 0);
    memory.feed(b"x\r\ny");
    let g = grid(&mut memory);
    check(&g);
    assert_eq!((g.rows, g.cols), (1, 1));
    assert_eq!(memory.rebuilds(), 0);
}

#[test]
fn a_narrowing_resize_through_a_wide_character_never_panics() {
    let mut memory = Vt100Memory::new(6, 20);
    memory.feed("\x1b[3;1Habc漢字漢字漢字漢字\x1b[2;7H".as_bytes());
    // Column 4 to 5 is a wide character: a width of 4 cuts it in half.
    memory.resize(6, 4);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!(text(row(&g, 2)), "abc");
    assert_eq!((g.cursor.row, g.cursor.col), (1, 3));
    // Writing over the cut half is where vt100 itself panics.
    memory.feed(b"\x1b[3;4Hz\x1b[3;4H\x1b[K\x1b[3;1H\x1b[2P\x1b[2X");
    check(&grid(&mut memory));
    assert_eq!(memory.rebuilds(), 0);
}

#[test]
fn a_narrowing_on_the_alternate_screen_mends_the_main_one_too() {
    let mut memory = Vt100Memory::new(6, 20);
    memory.feed("abc漢\x1b[?1049h\x1b[2;1Hdef漢\x1b[4;2H".as_bytes());
    memory.resize(6, 4);
    let g = grid(&mut memory);
    check(&g);
    assert!(g.alternate);
    assert_eq!((g.cursor.row, g.cursor.col), (3, 1));
    memory.feed(b"\x1b[2;4Hx\x1b[?1049l\x1b[1;4Hy");
    let g = grid(&mut memory);
    check(&g);
    assert!(!g.alternate);
    assert_eq!(text(row(&g, 0)), "abcy");
    assert_eq!(memory.rebuilds(), 0);
}

#[test]
fn a_resize_resets_the_scroll_region_and_keeps_the_cursor() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(b"\x1b[6;11r\x1b[8;5H");
    memory.resize(6, 80);
    memory.resize(24, 80);
    let g = grid(&mut memory);
    assert_eq!((g.cursor.row, g.cursor.col), (5, 4));
    memory.feed(&lines(60));
    assert!(grid(&mut memory).kept > 0, "the region still stood");
    assert_eq!(memory.rebuilds(), 0);
}

#[test]
fn random_bytes_and_resizes_never_panic_and_hold_the_invariants() {
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0xd134_2543_de82_ef95));
        let mut memory = Vt100Memory::new(24, 80);
        for _ in 0..40 {
            let bytes = if rng.below(4) == 0 {
                (0..80)
                    .map(|_| u8::try_from(rng.below(256)).unwrap())
                    .collect()
            } else {
                stream(&mut rng, 30)
            };
            memory.feed(&bytes);
            match rng.below(4) {
                0 => memory.resize(
                    u16::try_from(rng.below(30)).unwrap(),
                    u16::try_from(rng.below(40)).unwrap(),
                ),
                1 => memory.scroll(i32::try_from(rng.below(80)).unwrap() - 40),
                _ => {}
            }
            check(&grid(&mut memory));
            let _ = memory.tail(20);
            check(&grid(&mut memory));
        }
        assert_eq!(memory.rebuilds(), 0, "seed {seed}");
    }
}

#[test]
fn the_hostile_corpus_holds_the_invariants() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    ))
    .unwrap();
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let entries: Vec<&str> = json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
        .collect();
    for (rows, cols) in [(1, 1), (1, 80), (2, 3), (24, 80)] {
        let mut all = Vt100Memory::new(rows, cols);
        for entry in &entries {
            let mut one = Vt100Memory::new(rows, cols);
            one.feed(entry.as_bytes());
            check(&grid(&mut one));
            all.feed(entry.as_bytes());
            // The bytes after a broken UTF-8 cut, too.
            all.feed(&entry.as_bytes()[1..]);
            check(&grid(&mut all));
            let _ = all.tail(50);
            check(&grid(&mut all));
        }
        assert_eq!(all.rebuilds(), 0);
    }
}

#[test]
fn a_character_cut_between_two_reads_loses_no_letter() {
    for line in ["e\u{301}x漢y", "漢x字", "🙂ab", "e\u{301}xe\u{301}é"] {
        let mut whole = Vt100Memory::new(4, 40);
        whole.feed(line.as_bytes());
        for at in 1..line.len() {
            let mut cut = Vt100Memory::new(4, 40);
            cut.feed(&line.as_bytes()[..at]);
            check(&grid(&mut cut));
            cut.feed(&line.as_bytes()[at..]);
            assert_eq!(
                grid(&mut cut).cells,
                grid(&mut whole).cells,
                "{line} at {at}"
            );
        }
        let mut bytes = Vt100Memory::new(4, 40);
        line.bytes().for_each(|b| bytes.feed(&[b]));
        assert_eq!(grid(&mut bytes).cells, grid(&mut whole).cells, "{line}");
    }
    // A character that never ends does not hold what follows.
    let mut broken = Vt100Memory::new(4, 40);
    broken.feed(b"a\xe6\xbc");
    broken.feed(b"\x1b[2;1Hb");
    let g = grid(&mut broken);
    check(&g);
    assert_eq!(
        (text(row(&g, 0)).as_str(), text(row(&g, 1)).as_str()),
        ("a\u{fffd}", "b")
    );
}

#[test]
fn text_is_cleaned_and_a_cleaned_wide_cell_leaves_no_half() {
    let mut memory = Vt100Memory::new(4, 20);
    memory.feed("a\u{202e}b\u{10eeee}c\u{200b}d\u{2066}".as_bytes());
    let g = grid(&mut memory);
    check(&g);
    // What is refused leaves at most its blank cell, never its character.
    assert_eq!(text(row(&g, 0)).replace(' ', ""), "abcd");
    let mut memory = Vt100Memory::new(4, 20);
    memory.feed("👩\u{200d}💻".as_bytes());
    check(&grid(&mut memory));
}

#[test]
fn a_wide_characters_right_half_wears_its_left_halfs_colours() {
    let mut memory = Vt100Memory::new(2, 10);
    memory.feed("\x1b[48;5;9m漢".as_bytes());
    let g = grid(&mut memory);
    assert_eq!(g.cells[0].width, 2);
    assert_eq!(g.cells[1].width, 0);
    assert_eq!(g.cells[1].style, g.cells[0].style);
}

#[test]
fn scrolled_thirty_lines_up_the_grid_shows_the_thirty_lines_above() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    let live = grid(&mut memory);
    assert_eq!((live.kept, live.up), (76, 0));
    memory.scroll(30);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!((g.kept, g.up), (76, 30));
    for y in 0..24 {
        assert_eq!(text(row(&g, y)), format!("line {}", 46 + y));
    }
    assert!(!g.cursor.shown, "the cursor's row is below the view");
    memory.scroll(-6);
    assert_eq!(text(row(&grid(&mut memory), 0)), "line 52");
    memory.scroll(i32::MIN);
    assert_eq!(grid(&mut memory).cells, live.cells);
}

#[test]
fn the_place_is_the_agents_own_whatever_the_view_shows() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.feed(b"\x1b[20;7H");
    memory.scroll(30);
    let (cursor, alternate) = memory.place();
    assert_eq!((cursor.row, cursor.col, cursor.shown), (19, 6, true));
    assert!(!alternate);
    // A cursor waiting to wrap is still inside the screen.
    memory.feed(format!("\x1b[?1049h\x1b[?25l{}", "x".repeat(80)).as_bytes());
    let (cursor, alternate) = memory.place();
    assert_eq!((cursor.col, cursor.shown, alternate), (79, false, true));
}

#[test]
fn a_short_scroll_shows_the_cursor_where_its_row_went() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.feed(b"\x1b[3;7H");
    memory.scroll(5);
    let g = grid(&mut memory);
    assert!(g.cursor.shown);
    assert_eq!((g.cursor.row, g.cursor.col), (7, 6));
}

#[test]
fn a_scroll_is_clamped_both_ways_and_to_the_kept_lines() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(10));
    memory.scroll(5);
    assert_eq!(grid(&mut memory).up, 0, "nothing is kept yet");
    memory.feed(&lines(200));
    memory.scroll(i32::MAX);
    let g = grid(&mut memory);
    assert_eq!(g.up, g.kept);
    assert_eq!(text(row(&g, 0)), "line 0");
}

#[test]
fn the_kept_lines_are_those_a_plain_screen_keeps() {
    for seed in 1..=30u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (rows, cols) = (6, u16::try_from(10 + rng.below(60)).unwrap());
        let mut bytes = Vec::new();
        for _ in 0..30 {
            bytes.extend(stream(&mut rng, 20));
            // Back on the main screen with its whole height, to scroll it.
            bytes.extend(b"\x1b[?6l\x1b[?1049l\x1b[r\x1b[99;1H");
            bytes.extend(
                "a漢\x1b[4;48;5;9mb \x1b[0mc\r\n"
                    .repeat(rng.below(9))
                    .bytes(),
            );
        }
        let mut plain = plain_screen(rows, cols, 10_000, &bytes);
        let mut memory = Vt100Memory::new(rows, cols);
        memory.feed(&bytes);
        let mut kept = 0;
        loop {
            plain.screen_mut().set_scrollback(kept);
            memory.scroll(i32::MIN);
            memory.scroll(i32::try_from(kept).unwrap());
            let g = grid(&mut memory);
            check(&g);
            if plain.screen().scrollback() < kept {
                assert_eq!(usize::try_from(g.kept).unwrap(), kept - 1, "seed {seed}");
                break;
            }
            for y in 0..rows {
                for x in 0..cols {
                    let (cell, plain) = (row(&g, y)[usize::from(x)], plain.screen().cell(y, x));
                    let plain = plain.unwrap();
                    if cell.width > 0 && !plain.is_wide() {
                        let want = Some(plain.contents()).filter(|t| *t != " ");
                        assert_eq!(cell.text.as_str(), want.unwrap_or(""));
                        assert_eq!(cell.style.bg, plain_colour(plain.bgcolor()));
                        assert_eq!(cell.style.attrs & UNDERLINE != 0, plain.underline());
                    }
                }
            }
            kept += 1;
        }
        assert!(kept > 20, "seed {seed} kept {kept}");
    }
}

#[test]
fn kept_lines_are_cut_and_filled_to_the_width_they_are_shown_at() {
    let mut memory = Vt100Memory::new(2, 10);
    memory.feed("abc漢字\x1b[41mz\x1b[0m\r\n1\r\n2".as_bytes());
    memory.resize(2, 4);
    memory.scroll(9);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!(text(row(&g, 0)), "abc");
    memory.resize(2, 20);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!(text(row(&g, 0)), "abc漢字z");
    assert_eq!(row(&g, 0)[7].style.bg, Colour::Idx(1));
    assert_eq!(row(&g, 0)[8], Cell::default());
}

#[test]
fn a_rebuild_keeps_the_lines_above_and_a_reset_drops_them() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.run(|_| panic!("a fault in the model"));
    memory.scroll(30);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!((g.kept, text(row(&g, 0)).as_str()), (76, "line 46"));
    memory.feed(b"\x1bc");
    let g = grid(&mut memory);
    assert_eq!((g.kept, g.up), (0, 0));
    memory.feed(&lines(100));
    assert_eq!(grid(&mut memory).kept, 76);
}

#[test]
fn ten_thousand_lines_of_a_wide_screen_fit_in_ten_megabytes() {
    let mut memory = Vt100Memory::new(60, 200);
    for i in 0..10_100 {
        memory.feed(format!("\x1b[3{}m{i:_<90}\x1b[0m 漢字 and more\r\n", i % 8).as_bytes());
    }
    assert_eq!(grid(&mut memory).kept, 10_000);
    let bytes: usize = memory
        .kept
        .lines
        .iter()
        .map(|l| l.cells.len() + size_of_val(&*l.looks) + size_of::<super::Line>())
        .sum();
    assert!(bytes < 10_000_000, "{bytes} bytes");
}

#[test]
fn lines_arriving_while_scrolled_up_leave_the_view_where_it_is() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.scroll(30);
    let before = grid(&mut memory);
    memory.feed(b"\r\nmore\r\nand more");
    let after = grid(&mut memory);
    assert_eq!(after.up, 32);
    assert_eq!(before.cells, after.cells);
    assert!(after.seq > before.seq);
}

#[test]
fn ten_thousand_lines_are_kept_and_no_more() {
    let mut memory = Vt100Memory::new(24, 20);
    memory.feed(&lines(10_100));
    let g = grid(&mut memory);
    assert_eq!(g.kept, 10_000);
    memory.scroll(i32::MAX);
    assert_eq!(text(row(&grid(&mut memory), 0)), "line 76");
}

#[test]
fn the_alternate_screen_keeps_no_line_and_does_not_scroll() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.scroll(10);
    memory.feed(b"\x1b[?1049h");
    memory.feed(&lines(100));
    memory.scroll(10);
    let g = grid(&mut memory);
    check(&g);
    assert!(g.alternate);
    assert_eq!((g.kept, g.up), (0, 0));
    memory.feed(b"\x1b[?1049l");
    let g = grid(&mut memory);
    assert_eq!((g.alternate, g.kept, g.up), (false, 76, 0));
    assert_eq!(text(row(&g, 0)), "line 76");
}

#[test]
fn clearing_the_kept_lines_clears_them_and_leaves_the_screen() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(&lines(100));
    memory.feed("\x1b[5;3H\x1b[1;31m漢red".as_bytes());
    let before = grid(&mut memory);
    memory.scroll(4);
    memory.feed(b"\x1b[3J");
    let after = grid(&mut memory);
    check(&after);
    assert_eq!((after.kept, after.up), (0, 0));
    assert_eq!(before.cells, after.cells);
    assert_eq!(before.cursor, after.cursor);
    // The pen is the one the agent had, and lines are kept again after it.
    memory.feed(b"x");
    let g = grid(&mut memory);
    assert_eq!(row(&g, 4)[7].style, row(&g, 4)[6].style);
    memory.feed(&lines(60));
    assert!(grid(&mut memory).kept > 0);
    // Claude's own clear: all three in one write.
    memory.feed(b"\x1b[2J\x1b[3J\x1b[Hhello");
    let g = grid(&mut memory);
    assert_eq!(g.kept, 0);
    assert_eq!(text(row(&g, 0)), "hello");
    // A full-screen agent's one leaves the main screen's lines alone.
    memory.feed(&lines(60));
    let kept = grid(&mut memory).kept;
    memory.feed(b"\x1b[?1049h\x1b[3J\x1b[?1049l");
    assert_eq!(grid(&mut memory).kept, kept);
}

#[test]
fn a_panic_is_caught_counted_and_leaves_a_blank_grid_of_the_current_size() {
    let mut memory = Vt100Memory::new(24, 80);
    memory.feed(b"\x1b[9mtext");
    memory.resize(10, 40);
    let before = grid(&mut memory).seq;
    memory.run(|_| panic!("a fault in the model"));
    assert_eq!(memory.rebuilds(), 1);
    let g = grid(&mut memory);
    check(&g);
    assert_eq!((g.rows, g.cols, g.alternate), (10, 40, false));
    assert!(g.cells.iter().all(|c| *c == Cell::default()));
    assert!(g.seq > before);
    assert_eq!(memory.lost.get("strikethrough"), Some(&1), "counts stay");
    memory.feed(b"again");
    assert_eq!(text(row(&grid(&mut memory), 0)), "again");
    // A full-screen agent stays on its alternate screen.
    memory.feed(b"\x1b[?1049h");
    memory.run(|_| panic!("another"));
    assert_eq!(memory.rebuilds(), 2);
    assert!(grid(&mut memory).alternate);
}

#[test]
fn the_tail_is_the_main_screen_down_to_the_cursor() {
    let mut memory = Vt100Memory::new(24, 80);
    assert_eq!(memory.tail(10).len(), 0);
    memory.feed("one\r\n漢 two\r\nthree\r\n\r\n".as_bytes());
    let rows: Vec<String> = memory.tail(50).iter().map(|r| text(r)).collect();
    // The agent's own blank line is a line; the cursor's empty row is not.
    assert_eq!(rows, ["one", "漢 two", "three", ""]);
    let rows: Vec<String> = memory.tail(2).iter().map(|r| text(r)).collect();
    assert_eq!(rows, ["three", ""]);
    assert_eq!(memory.tail(0).len(), 0);
    // From the alternate screen it is still the main one, and neither moves.
    memory.feed(b"\x1b[?1049h\x1b[2;2Hfull screen");
    let before = grid(&mut memory);
    assert_eq!(memory.tail(50).len(), 4);
    let after = grid(&mut memory);
    assert!(before.cells == after.cells && before.cursor == after.cursor);
    assert_eq!(before.seq, after.seq);
    memory.feed(b"\x1b[?1049l");
    // A row below the cursor is not part of it; a scrolled view is left.
    memory.feed(&lines(100));
    memory.feed(b"\x1b[10;1H");
    memory.scroll(30);
    let rows: Vec<String> = memory.tail(50).iter().map(|r| text(r)).collect();
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[9], grid_line(&mut memory, 9));
    assert_eq!(grid(&mut memory).up, 30);
}

/// Row `y` of the live view, with the scroll put back.
fn grid_line(memory: &mut Vt100Memory, y: u16) -> String {
    let up = i32::try_from(grid(memory).up).unwrap();
    memory.scroll(-up);
    let line = text(row(&grid(memory), y));
    memory.scroll(up);
    line
}

#[test]
fn what_the_model_cannot_hold_is_counted_by_name() {
    let mut memory = Vt100Memory::new(4, 40);
    memory.feed(b"\x1b[1;9;31ma\x1b[9mb\x1b[9mc\x1b[4:3md\x1b[58:2::1:2:3me");
    memory.feed(b"\x1b[58;5;9mf\x1b[53;5mg\x1b[8mh\x1b[21mi\x1b[6mj");
    memory.feed(b"\x1b[29;55;59;25;28mk\x1b[99ml\x1b[0m");
    let lost: Vec<(&str, u64)> = memory.lost.iter().map(|(k, n)| (*k, *n)).collect();
    assert_eq!(
        lost,
        [
            ("blink", 2),
            ("conceal", 1),
            ("double underline", 1),
            ("other", 1),
            ("overline", 1),
            ("strikethrough", 3),
            ("underline colour", 2),
            ("underline style", 1),
        ]
    );
}

#[test]
fn the_number_grows_on_every_change_and_only_then() {
    let mut memory = Vt100Memory::new(4, 40);
    let mut last = grid(&mut memory).seq;
    assert_eq!(grid(&mut memory).seq, last);
    let mut grew = |memory: &mut Vt100Memory, grows: bool| {
        let now = grid(memory).seq;
        assert_eq!(now > last, grows);
        last = now;
    };
    memory.feed(b"");
    grew(&mut memory, false);
    memory.feed(b"x");
    grew(&mut memory, true);
    memory.scroll(3);
    grew(&mut memory, false);
    memory.resize(4, 40);
    grew(&mut memory, false);
    memory.resize(5, 40);
    grew(&mut memory, true);
    memory.feed(&lines(20));
    grew(&mut memory, true);
    memory.scroll(3);
    grew(&mut memory, true);
}

#[test]
fn a_grid_is_filled_whatever_it_held_and_the_routers_fields_are_left() {
    let mut memory = Vt100Memory::new(3, 5);
    memory.feed(b"abc");
    let mut out = Grid::default();
    Vt100Memory::new(50, 90).grid(&mut out);
    out.cursor.shape = CursorShape::Bar;
    out.cursor.blink = true;
    out.cursor.colour = Some((1, 2, 3));
    out.in_update = true;
    out.links = vec!["https://acme.omniapp.co".to_string()];
    memory.grid(&mut out);
    check(&out);
    assert_eq!((out.rows, out.cols), (3, 5));
    assert_eq!(text(row(&out, 0)), "abc");
    assert_eq!(out.cursor.shape, CursorShape::Bar);
    assert!(out.cursor.blink && out.in_update);
    assert_eq!(out.cursor.colour, Some((1, 2, 3)));
}

#[test]
fn a_screen_past_the_limit_is_cut_to_it() {
    let mut memory = Vt100Memory::new(u16::MAX, u16::MAX);
    let g = grid(&mut memory);
    assert_eq!((g.rows, g.cols), MAX_SIZE);
    memory.resize(u16::MAX, 10);
    assert_eq!(grid(&mut memory).rows, MAX_SIZE.0);
}

#[test]
fn each_screen_restores_its_own_saved_cursor_and_colours() {
    // xterm keeps a saved cursor for each screen: DECSC on the alternate
    // screen is not what DECRC, or leaving 1049, gives back on the main one.
    // The router sends 1048 and CSI s and u here as these two.
    let red = Colour::Idx(1);
    for (bytes, alternate) in [
        // Saved by 1049 on the way in, a save of the alternate's own.
        (
            "\x1b[31m\x1b[2;3H\x1b[?1049h\x1b[34m\x1b7\x1b[?1049lx",
            false,
        ),
        // Saved on the main screen, restored there after one on the other.
        (
            "\x1b[31m\x1b[2;3H\x1b7\x1b[?47h\x1b[34m\x1b7\x1b[?47l\x1b8x",
            false,
        ),
        // And the other way.
        (
            "\x1b[?47h\x1b[31m\x1b[2;3H\x1b7\x1b[?47l\x1b[34m\x1b7\x1b[?47h\x1b8x",
            true,
        ),
    ] {
        // Whole, and one byte a read: a save cut between reads still counts.
        for step in [bytes.len(), 1] {
            let mut memory = Vt100Memory::new(6, 20);
            for chunk in bytes.as_bytes().chunks(step) {
                memory.feed(chunk);
            }
            let g = grid(&mut memory);
            assert_eq!(g.alternate, alternate, "{bytes:?} by {step}");
            assert_eq!(text(row(&g, 1)), "  x", "{bytes:?} by {step}");
            assert_eq!(row(&g, 1)[2].style.fg, red, "{bytes:?} by {step}");
        }
    }
    // A screen with no save of its own restores normal rendition, as a
    // reset does.
    for bytes in [
        "\x1b[31m\x1b7\x1b[?47h\x1b[34m\x1b8x",
        "\x1b[31m\x1b7\x1bc\x1b[34m\x1b8x",
    ] {
        let mut memory = Vt100Memory::new(6, 20);
        memory.feed(bytes.as_bytes());
        let g = grid(&mut memory);
        assert_eq!(text(row(&g, 0)), "x", "{bytes:?}");
        assert_eq!(row(&g, 0)[0].style.fg, Colour::Default, "{bytes:?}");
    }
    // On one screen a restore is as before: the save's place and colours.
    let mut memory = Vt100Memory::new(6, 20);
    memory.feed(b"\x1b[1;31m\x1b[2;3H\x1b7\x1b[5;9H\x1b[0;32m\x1b8x");
    let g = grid(&mut memory);
    assert_eq!(text(row(&g, 1)), "  x");
    assert_eq!(row(&g, 1)[2].style.fg, red);
    assert_eq!(row(&g, 1)[2].style.attrs, BOLD);
    assert_eq!((g.cursor.row, g.cursor.col), (1, 3));
}

/// `bytes` fed whole and one byte a read; the grid after each.
fn fed_both_ways(rows: u16, cols: u16, bytes: &str) -> [(usize, Grid); 2] {
    [bytes.len(), 1].map(|step| {
        let mut memory = Vt100Memory::new(rows, cols);
        for chunk in bytes.as_bytes().chunks(step) {
            memory.feed(chunk);
        }
        (step, grid(&mut memory))
    })
}

#[test]
fn a_second_1049_on_the_alternate_screen_keeps_the_cursor_and_saves_it() {
    // Measured in xterm 390: a second `?1049h` on the alternate screen
    // clears it, leaves the cursor where it stood (CPR 5;13 before and
    // after), and saves that place there, so a DECRC goes back to it. The
    // main screen's save, from the first `?1049h`, is what `?1049l` gives
    // back.
    let into = "main\x1b[3;5H\x1b[?1049h\x1b[5;10HALT\x1b[?1049h";
    for (step, g) in fed_both_ways(6, 20, into) {
        assert!(g.alternate, "by {step}");
        assert_eq!(text(row(&g, 4)), "", "by {step}");
        assert_eq!((g.cursor.row, g.cursor.col), (4, 12), "by {step}");
    }
    for (step, g) in fed_both_ways(6, 20, &format!("{into}\x1b[1;1H\x1b8x")) {
        assert_eq!(
            text(row(&g, 4)),
            format!("{}x", " ".repeat(12)),
            "by {step}"
        );
        assert_eq!((g.cursor.row, g.cursor.col), (4, 13), "by {step}");
    }
    for (step, g) in fed_both_ways(6, 20, &format!("{into}\x1b[?1049l")) {
        assert!(!g.alternate, "by {step}");
        assert_eq!(text(row(&g, 0)), "main", "by {step}");
        assert_eq!((g.cursor.row, g.cursor.col), (2, 4), "by {step}");
    }
}

#[test]
fn the_alternate_screen_restores_its_own_save_from_an_earlier_visit() {
    // Measured in xterm 390: a DECSC on the alternate screen outlives
    // leaving it, so a DECRC there after `?1049h` comes in again, with
    // nothing saved since, goes back to it (CPR 3;4), not home.
    let bytes = "\x1b[?1049h\x1b[3;4H\x1b7\x1b[?1049l\x1b[5;9H\x1b[?1049h\x1b[6;8H\x1b8x";
    for (step, g) in fed_both_ways(6, 20, bytes) {
        assert!(g.alternate, "by {step}");
        assert_eq!(text(row(&g, 2)), "   x", "by {step}");
        assert_eq!((g.cursor.row, g.cursor.col), (2, 4), "by {step}");
    }
    // An alternate screen that never saved restores home, in xterm as in
    // `vt100`: the main screen's save is not its own.
    let bytes = "\x1b[5;5H\x1b7\x1b[4;9H\x1b[?1049h\x1b[6;8H\x1b8x";
    for (step, g) in fed_both_ways(6, 20, bytes) {
        assert_eq!(text(row(&g, 0)), "x", "by {step}");
        assert_eq!((g.cursor.row, g.cursor.col), (0, 1), "by {step}");
    }
}

#[test]
fn a_reset_keeps_the_alternate_screens_save() {
    // Measured in xterm 390: a full reset (RIS) drops the main screen's
    // save but not the alternate screen's, so a DECRC on the alternate
    // screen, entered again with nothing saved since, goes back to its save
    // (CPR 3;5 after the `x`) with the colours saved there.
    let bytes = "\x1b[?1049h\x1b[3;4H\x1b[1;31m\x1b7\x1b[m\x1bc\x1b[?1049h\x1b[6;8H\x1b8x";
    for (step, g) in fed_both_ways(6, 20, bytes) {
        assert!(g.alternate, "by {step}");
        assert_eq!(text(row(&g, 2)), "   x", "by {step}");
        assert_eq!(row(&g, 2)[3].style.fg, Colour::Idx(1), "by {step}");
        assert_eq!(row(&g, 2)[3].style.attrs, BOLD, "by {step}");
        assert_eq!((g.cursor.row, g.cursor.col), (2, 4), "by {step}");
    }
}
