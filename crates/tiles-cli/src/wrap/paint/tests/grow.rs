//! A sixel card after a resize. foot 1.16.2 and XTerm(390) pull rows back
//! from their scrollback when they grow, as many as they hold up to the rows
//! gained, and foot more when blank rows stand under the cursor, and push
//! rows into it when they shrink; the text and the cursor move together. The
//! screen model adds and drops its rows at the foot. The card must land over
//! its own block all the same.

use super::*;

/// A terminal that keeps what scrolls off its top and, when it grows,
/// pulls back a number of those rows above the screen's own, the cursor
/// moving down with them; 0 pulled is a terminal that adds rows at the
/// foot. It notes the cell each sixel the painter writes begins at.
struct Term {
    vt: vt100::Parser,
    pictures: Vec<(u16, u16)>,
}

impl Term {
    fn new(rows: u16, cols: u16) -> Self {
        Self {
            vt: vt100::Parser::new(rows, cols, 200),
            pictures: Vec::new(),
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut from = 0;
        for at in (0..bytes.len()).filter(|i| bytes[*i..].starts_with(b"\x1bP")) {
            self.vt.process(&bytes[from..at]);
            self.pictures.push(self.vt.screen().cursor_position());
            from = at;
        }
        self.vt.process(&bytes[from..]);
    }

    fn grow(&mut self, rows: u16, pulled: u16) {
        let screen = self.vt.screen_mut();
        let cols = screen.size().1;
        let (y, x) = screen.cursor_position();
        let attrs = screen.attributes_formatted();
        let own: Vec<Vec<u8>> = screen.rows_formatted(0, cols).collect();
        screen.set_scrollback(usize::from(pulled));
        assert_eq!(screen.scrollback(), usize::from(pulled), "rows to pull");
        let back: Vec<Vec<u8>> = screen
            .rows_formatted(0, cols)
            .take(usize::from(pulled))
            .collect();
        let mut vt = vt100::Parser::new(rows, cols, 200);
        for (i, row) in back.iter().chain(&own).enumerate() {
            vt.process(format!("\x1b[{};1H\x1b[0m", i + 1).as_bytes());
            vt.process(row);
        }
        vt.process(format!("\x1b[{};{}H", y + pulled + 1, x + 1).as_bytes());
        vt.process(&attrs);
        self.vt = vt;
    }

    /// A taller screen of `rows` while the alternate screen shows, as foot
    /// does it: the main screen behind it pulls back `pulled` rows, its
    /// saved cursor moving down with them, and the alternate screen gains
    /// rows at its foot.
    fn grow_under_alternate(&mut self, rows: u16, pulled: u16) {
        let screen = self.vt.screen();
        let cols = screen.size().1;
        let shown: Vec<Vec<u8>> = screen.rows_formatted(0, cols).collect();
        let (y, x) = screen.cursor_position();
        let attrs = screen.attributes_formatted();
        self.vt.process(b"\x1b[?1049l");
        self.grow(rows, pulled);
        self.vt.process(b"\x1b[?1049h");
        for (i, row) in shown.iter().enumerate() {
            self.vt
                .process(format!("\x1b[{};1H\x1b[0m", i + 1).as_bytes());
            self.vt.process(row);
        }
        self.vt
            .process(format!("\x1b[{};{}H", y + 1, x + 1).as_bytes());
        self.vt.process(&attrs);
    }

    /// A taller screen of `rows` while the alternate screen shows, as
    /// `XTerm` does it: the main screen behind it keeps its text where it
    /// was, adding rows at its foot, while its saved cursor moves `pulled`
    /// rows down, and the alternate screen gains rows at its foot.
    fn grow_under_alternate_keeping_text(&mut self, rows: u16, pulled: u16) {
        let screen = self.vt.screen();
        let cols = screen.size().1;
        let shown: Vec<Vec<u8>> = screen.rows_formatted(0, cols).collect();
        let (y, x) = screen.cursor_position();
        let attrs = screen.attributes_formatted();
        self.vt.process(b"\x1b[?1049l");
        let (my, mx) = self.vt.screen().cursor_position();
        self.vt.screen_mut().set_size(rows, cols);
        self.vt
            .process(format!("\x1b[{};{}H", my + pulled + 1, mx + 1).as_bytes());
        self.vt.process(b"\x1b[?1049h");
        for (i, row) in shown.iter().enumerate() {
            self.vt
                .process(format!("\x1b[{};1H\x1b[0m", i + 1).as_bytes());
            self.vt.process(row);
        }
        self.vt
            .process(format!("\x1b[{};{}H", y + 1, x + 1).as_bytes());
        self.vt.process(&attrs);
    }

    /// A shorter screen of `rows`: `pushed` rows go off the top into the
    /// scrollback, the cursor moving up with them, and the rows under the
    /// new last one are dropped.
    fn shrink(&mut self, rows: u16, pushed: u16) {
        let screen = self.vt.screen_mut();
        let cols = screen.size().1;
        let (y, x) = screen.cursor_position();
        let attrs = screen.attributes_formatted();
        screen.set_scrollback(usize::MAX);
        let held = screen.scrollback();
        let mut lines: Vec<Vec<u8>> = Vec::new();
        for back in (1..=held).rev() {
            screen.set_scrollback(back);
            lines.extend(screen.rows_formatted(0, cols).take(1));
        }
        screen.set_scrollback(0);
        let own = screen.rows_formatted(0, cols);
        lines.extend(own.take(usize::from(pushed + rows)));
        let mut vt = vt100::Parser::new(rows, cols, 200);
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                vt.process(b"\r\n");
            }
            vt.process(b"\x1b[0m");
            vt.process(line);
        }
        vt.process(format!("\x1b[{};{}H", y - pushed + 1, x + 1).as_bytes());
        vt.process(&attrs);
        self.vt = vt;
    }

    fn row(&self, y: u16) -> String {
        screen_rows(&self.vt)[usize::from(y)].trim_end().to_string()
    }

    fn cursor(&self) -> (u16, u16) {
        self.vt.screen().cursor_position()
    }
}

/// 20 old lines, the first 15 scrolled off a screen of 12 rows; a prompt, the
/// card's block on rows 6 to 8, a reply line, the input row with the cursor
/// after its prompt on row 10, a rule under it on the last row.
fn session() -> Vec<u8> {
    let mut s: Vec<u8> = (0..20)
        .flat_map(|i| format!("old {i:02}\r\n").into_bytes())
        .collect();
    s.extend_from_slice(b"> chart\r\n");
    s.extend_from_slice(BLOCK);
    s.extend_from_slice(b"text\r\n> \r\n-----\x1b[A\x1b[3G");
    s
}

/// A painter and its terminal after the session, the card drawn on its
/// block, then a resize to `rows` that pulled back `pulled` rows.
fn grown(rows: u16, pulled: u16) -> (Painter<Fake>, Term) {
    let mut p = Painter::new(12, 40, Route::Sixel, Fake::default()).with_trace();
    let mut term = Term::new(12, 40);
    term.write(&p.feed(&session()));
    assert_eq!(term.pictures, [(6, 0)], "drawn on its block");
    assert_eq!(term.cursor(), (10, 2));
    term.pictures.clear();
    term.write(&p.resize(rows, 40));
    term.grow(rows, pulled);
    (p, term)
}

/// The pulls of the tests: none up to every row gained, 4 or 9, which is as
/// many as the rule under the cursor leaves room for.
fn pulls() -> impl Iterator<Item = (u16, u16)> {
    (0..=4).map(|n| (16, n)).chain((0..=9).map(|n| (21, n)))
}

/// The captain's case: after a taller resize the harness writes one byte
/// (a key echoed at the prompt). The card lands over its own block, the
/// rows the terminal pulled back and every other line keep their text, and
/// the cursor is where the harness left it. Main drew the picture and its
/// blanks at the model's rows, up to 9 rows above the block, over the lines
/// the terminal now holds there, and put the cursor as many rows up.
#[test]
fn sixel_a_card_after_a_taller_resize_lands_on_its_block_wherever_the_terminal_pulled_rows() {
    for (rows, pulled) in pulls() {
        let case = format!("{rows} rows, {pulled} pulled");
        let (mut p, mut term) = grown(rows, pulled);
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(6 + pulled, 0)], "{case}: on its block");
        assert_eq!(term.cursor(), (10 + pulled, 3), "{case}: the cursor");
        for i in 0..pulled {
            assert_eq!(term.row(i), format!("old {:02}", 15 - pulled + i), "{case}");
        }
        for i in 0..5 {
            assert_eq!(term.row(pulled + i), format!("old {:02}", 15 + i), "{case}");
        }
        assert_eq!(term.row(5 + pulled), "> chart", "{case}");
        assert_eq!(term.row(9 + pulled), "text", "{case}");
        assert_eq!(term.row(10 + pulled), "> x", "{case}");
        assert_eq!(term.row(11 + pulled), "-----", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// foot pulls back more rows than the window gained when blank rows stand
/// under the text (24 for 8 in the probe): here the screen was cleared and
/// written down to row 7 of 12, and 4 rows gained may pull up to 8.
#[test]
fn sixel_a_card_lands_on_its_block_when_the_terminal_pulls_more_rows_than_it_gained() {
    let mut session: Vec<u8> = (0..20)
        .flat_map(|i| format!("old {i:02}\r\n").into_bytes())
        .collect();
    session.extend_from_slice(b"\x1b[2J\x1b[H> chart\r\n");
    session.extend_from_slice(BLOCK);
    session.extend_from_slice(b"text\r\n> \r\n-----\x1b[A\x1b[3G");
    for pulled in 0..=8 {
        let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
        let mut term = Term::new(12, 40);
        term.write(&p.feed(&session));
        assert_eq!(term.pictures, [(1, 0)], "drawn on its block");
        term.pictures.clear();
        term.write(&p.resize(16, 40));
        term.grow(16, pulled);
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(1 + pulled, 0)], "{pulled} pulled");
        assert_eq!(term.cursor(), (5 + pulled, 3), "{pulled} pulled");
        for i in 0..pulled {
            assert_eq!(
                term.row(i),
                format!("old {:02}", 9 - pulled + i),
                "{pulled}"
            );
        }
        assert_eq!(term.row(pulled), "> chart", "{pulled} pulled");
        assert_eq!(term.row(4 + pulled), "text", "{pulled} pulled");
        assert_eq!(term.row(5 + pulled), "> x", "{pulled} pulled");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{pulled} pulled");
    }
}

/// The harness writes on after the resize with moves of its own from the
/// cursor, as Ink does, and the terminal scrolls where the model has room:
/// a card typed then lands on its block too, and so does the one above.
#[test]
fn sixel_a_card_typed_after_a_taller_resize_lands_on_its_block_as_the_terminal_scrolls() {
    let second = format!(
        "[tile:{SECOND} 01/03] Retention\r\n[tile:{SECOND} 02/03]\r\n[tile:{SECOND} 03/03]\r\n"
    );
    let chunk = [
        b"\x1b[A\r".as_slice(),
        second.as_bytes(),
        b"> \r\n-----\x1b[A\x1b[3G",
    ]
    .concat();
    for (rows, pulled) in [(16, 0), (16, 2), (16, 4), (21, 9)] {
        let case = format!("{rows} rows, {pulled} pulled");
        let (mut p, mut term) = grown(rows, pulled);
        term.write(&p.feed(&chunk));
        // The model's rows 9 to 13 hold the new block, prompt and rule; the
        // terminal scrolled by as many rows as it had too few under them.
        let scrolled = (13 + pulled).saturating_sub(rows - 1);
        let shift = pulled - scrolled;
        let mut want = vec![(6 + shift, 0), (9 + shift, 0)];
        want.sort_unstable();
        let mut got = term.pictures.clone();
        got.sort_unstable();
        assert_eq!(got, want, "{case}: each on its block");
        assert_eq!(term.cursor(), (12 + shift, 2), "{case}: the cursor");
        assert_eq!(term.row(5 + shift), "> chart", "{case}");
        assert_eq!(term.row(12 + shift), ">", "{case}");
        assert_eq!(term.row(13 + shift), "-----", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// While the model's rows may stand above the terminal's, a picture stops a
/// row above the lowest the cursor has been: below it the terminal may have
/// no row left, and a sixel reaching the last one scrolls the screen. A
/// block typed down to the cursor's row shows its rows above it.
#[test]
fn sixel_after_a_taller_resize_no_picture_reaches_the_cursors_row() {
    let second = format!(
        "[tile:{SECOND} 01/03] Retention\r\n[tile:{SECOND} 02/03]\r\n[tile:{SECOND} 03/03]"
    );
    let chunk = [b"\x1b[A\r".as_slice(), second.as_bytes()].concat();
    let (mut p, mut term) = grown(16, 4);
    p.pictures.bands.clear();
    term.write(&p.feed(&chunk));
    // The block on the model's rows 9 to 11, the terminal's 13 to 15, its
    // last row the terminal's last: two rows of it are drawn, on 13 and 14.
    assert_eq!(term.cursor(), (15, 19));
    assert!(term.pictures.contains(&(13, 0)), "{:?}", term.pictures);
    assert_eq!(
        p.pictures.bands.last(),
        Some(&(0, 2)),
        "{:?}",
        p.pictures.bands
    );
}

/// The harness puts its cursor on a row of its own choosing: the cursor is
/// where the model has it again, but the rows written before may still
/// stand where the terminal pulled them, so the model forgets them and their
/// cards are left as they are, neither drawn nor blanked, until the harness
/// writes them again.
#[test]
fn sixel_after_a_taller_resize_rows_not_written_since_the_harness_placed_its_cursor_are_left() {
    let (mut p, mut term) = grown(16, 4);
    let before = screen_rows(&term.vt);
    // The prompt's row on the terminal, from the terminal's own report.
    let out = p.feed(b"\x1b[15;3Hx");
    term.write(&out);
    assert_eq!(term.pictures, [] as [(u16, u16); 0], "{out:?}");
    let after = screen_rows(&term.vt);
    for (y, (a, b)) in before.iter().zip(&after).enumerate() {
        if y != 14 {
            assert_eq!(a, b, "row {y} kept");
        }
    }
    assert_eq!(term.row(14), "> x");
    // The harness writes the block again where the terminal holds it: drawn
    // there.
    let again = [b"\x1b[11;1H".as_slice(), BLOCK, b"\x1b[15;4H"].concat();
    term.write(&p.feed(&again));
    assert_eq!(term.pictures, [(10, 0)]);
    assert_eq!(tokens_shown(&term.vt), [] as [usize; 0]);
    let trace = p.take_trace();
    assert!(
        trace.iter().any(
            |l| l.ends_with("the harness placed its cursor; rows written before are forgotten")
        ),
        "{trace:#?}"
    );
}

/// A program on the alternate screen, such as an editor opened from the
/// harness, puts its cursor on a row there: the alternate screen has no
/// scrollback to pull from, so the main screen's rows still stand where the
/// terminal pulled them, and once the harness is back the card lands on its
/// block and the cursor stays where the harness left it.
#[test]
fn sixel_after_a_taller_resize_a_cursor_placed_on_the_alternate_screen_keeps_the_rows_pulled() {
    for (rows, pulled) in pulls() {
        let case = format!("{rows} rows, {pulled} pulled");
        let (mut p, mut term) = grown(rows, pulled);
        term.write(&p.feed(b"\x1b[?1049h\x1b[Hediting\x1b[?1049l"));
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(6 + pulled, 0)], "{case}: on its block");
        assert_eq!(term.cursor(), (10 + pulled, 3), "{case}: the cursor");
        assert_eq!(term.row(5 + pulled), "> chart", "{case}");
        assert_eq!(term.row(10 + pulled), "> x", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// A program on the alternate screen often puts its cursor on its last row
/// and leaves in the same write, with no text between: the placement was on
/// the alternate screen all the same, and the card lands on its block.
#[test]
fn sixel_after_a_taller_resize_a_cursor_placed_right_before_leaving_the_alternate_screen_keeps_the_rows_pulled()
 {
    for (rows, pulled) in pulls() {
        let case = format!("{rows} rows, {pulled} pulled");
        let (mut p, mut term) = grown(rows, pulled);
        term.write(&p.feed(b"\x1b[?1049h\x1b[Hediting\x1b[16;1H\r\x1b[?1049l"));
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(6 + pulled, 0)], "{case}: on its block");
        assert_eq!(term.cursor(), (10 + pulled, 3), "{case}: the cursor");
        assert_eq!(term.row(10 + pulled), "> x", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// The harness puts its cursor on a row of the main screen and enters the
/// alternate screen in the same write: the placement was on the main
/// screen, so the rows written before are forgotten as for any other.
#[test]
fn sixel_after_a_taller_resize_a_cursor_placed_right_before_entering_the_alternate_screen_ends_the_drift()
 {
    let (mut p, mut term) = grown(16, 4);
    let before = screen_rows(&term.vt);
    term.write(&p.feed(b"\x1b[15;3H\x1b[?1049h\x1b[Hediting\x1b[?1049l"));
    term.write(&p.feed(b"x"));
    assert_eq!(term.pictures, [] as [(u16, u16); 0]);
    assert_eq!(term.cursor(), (14, 3));
    let after = screen_rows(&term.vt);
    for (y, (a, b)) in before.iter().zip(&after).enumerate() {
        if y != 14 {
            assert_eq!(a, b, "row {y} kept");
        }
    }
    assert_eq!(term.row(14), "> x");
    let trace = p.take_trace();
    assert!(
        trace.iter().any(
            |l| l.ends_with("the harness placed its cursor; rows written before are forgotten")
        ),
        "{trace:#?}"
    );
}

/// The harness draws a card on its alternate screen while the main
/// screen's rows still stand where the terminal pulled them: the alternate
/// screen has no scrollback to pull from, so the card there is drawn at its
/// row, and once the harness leaves it the main screen's card lands on its
/// block.
#[test]
fn sixel_after_a_taller_resize_a_card_on_the_alternate_screen_is_drawn_at_its_row() {
    let (mut p, mut term) = grown(16, 4);
    let screen = [b"\x1b[?1049h\x1b[H> chart\r\n".as_slice(), BLOCK, b"> "].concat();
    term.write(&p.feed(&screen));
    term.write(&p.feed(b"y"));
    assert_eq!(term.pictures, [(1, 0)], "on the alternate screen");
    assert_eq!(term.cursor(), (4, 3));
    assert_eq!(tokens_shown(&term.vt), [] as [usize; 0]);
    term.pictures.clear();
    term.write(&p.feed(b"\x1b[?1049l"));
    term.write(&p.feed(b"x"));
    assert_eq!(term.pictures, [(10, 0)], "on the main screen");
    assert_eq!(term.cursor(), (14, 3));
    assert_eq!(term.row(14), "> x");
    assert_eq!(tokens_shown(&term.vt), [] as [usize; 0]);
}

/// A half-typed token blanked while the rows drift is replaced by plain
/// text, and the harness's write ends with a colour of its own set: the
/// cells written back keep the plain text's attributes, not the colour the
/// restored cursor brings back.
#[test]
fn sixel_after_a_taller_resize_cells_written_back_keep_their_own_attributes() {
    let (mut p, mut term) = grown(16, 4);
    term.write(&p.feed(b"[tile:"));
    assert_eq!(term.row(14), ">", "half-typed token blanked");
    term.write(&p.feed(b"\x1b[6Dhello!\x1b[1;36m"));
    assert_eq!(term.row(14), "> hello!");
    for x in 2..8 {
        let cell = term.vt.screen().cell(14, x).expect("a cell");
        assert!(!cell.bold(), "column {x} bold");
        assert_eq!(cell.fgcolor(), vt100::Color::Default, "column {x}");
    }
}

/// The window is made taller while a program on the alternate screen, such
/// as an editor opened from the harness, is shown: foot pulls rows back into
/// the main screen behind it, its saved cursor with them, and the model adds
/// its rows at the foot. Once the program leaves, a key at the harness's
/// prompt draws the card on its block and leaves the cursor where the
/// harness has it.
#[test]
fn sixel_a_card_after_a_taller_resize_under_the_alternate_screen_lands_on_its_block() {
    for (rows, pulled) in pulls() {
        let case = format!("{rows} rows, {pulled} pulled");
        let mut p = Painter::new(12, 40, Route::Sixel, Fake::default())
            .with_pulls_under_alternate(true);
        let mut term = Term::new(12, 40);
        term.write(&p.feed(&session()));
        assert_eq!(term.pictures, [(6, 0)], "drawn on its block");
        term.pictures.clear();
        term.write(&p.feed(b"\x1b[?1049h\x1b[Hediting"));
        term.write(&p.resize(rows, 40));
        term.grow_under_alternate(rows, pulled);
        term.write(&p.feed(b"\x1b[?1049l"));
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(6 + pulled, 0)], "{case}: on its block");
        assert_eq!(term.cursor(), (10 + pulled, 3), "{case}: the cursor");
        assert_eq!(term.row(5 + pulled), "> chart", "{case}");
        assert_eq!(term.row(10 + pulled), "> x", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// The same taller resize under the alternate screen in `XTerm`, which
/// keeps the main screen's text where it was and moves only its saved
/// cursor down (XTerm(390), 48 rows grown to 57: `> chart` and its block
/// kept their rows, the key echoed 9 rows under the prompt). A painter not
/// told the terminal pulls rows behind the alternate screen draws the card
/// on its block by row number, never from the moved cursor.
#[test]
fn sixel_a_card_after_a_taller_resize_under_the_alternate_screen_stays_on_its_block_where_text_keeps_its_rows()
 {
    for (rows, pulled) in pulls() {
        let case = format!("{rows} rows, {pulled} pulled");
        let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
        let mut term = Term::new(12, 40);
        term.write(&p.feed(&session()));
        assert_eq!(term.pictures, [(6, 0)], "drawn on its block");
        term.pictures.clear();
        term.write(&p.feed(b"\x1b[?1049h\x1b[Hediting"));
        term.write(&p.resize(rows, 40));
        term.grow_under_alternate_keeping_text(rows, pulled);
        term.write(&p.feed(b"\x1b[?1049l"));
        term.write(&p.feed(b"x"));
        assert_eq!(term.pictures, [(6, 0)], "{case}: on its block");
        assert_eq!(term.row(5), "> chart", "{case}");
        assert_eq!(term.row(9), "text", "{case}");
        assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
    }
}

/// A harness that draws its whole screen again from a row of its own after
/// the resize, as Claude Code does on a change of width, gets its cards
/// drawn by the model's rows again, which are then the terminal's.
#[test]
fn sixel_a_screen_drawn_again_after_a_taller_resize_is_painted_by_its_rows() {
    let (mut p, mut term) = grown(21, 9);
    let mut screen = b"\x1b[H\x1b[2J> chart\r\n".to_vec();
    screen.extend_from_slice(BLOCK);
    screen.extend_from_slice(b"text\r\n> \r\n-----\x1b[A\x1b[3G");
    let out = p.feed(&screen);
    term.write(&out);
    assert_eq!(term.pictures, [(1, 0)]);
    assert!(contains(&out, b"\x1b[2;1H"), "by its row: {out:?}");
    assert!(!contains(&out, b"\x1b7"), "no cursor saved: {out:?}");
    assert_eq!(term.cursor(), (5, 2));
    assert_eq!(tokens_shown(&term.vt), [] as [usize; 0]);
}

/// The painter's moves start from a cursor it saves and restores; while the
/// harness holds a cursor saved, that save would overwrite it, so nothing is
/// painted until the harness restores its own.
#[test]
fn sixel_after_a_taller_resize_a_cursor_the_harness_saved_is_never_overwritten() {
    for (save, restore) in [
        (b"\x1b7".as_slice(), b"\x1b8".as_slice()),
        (b"\x1b[s", b"\x1b[u"),
    ] {
        let (mut p, mut term) = grown(16, 4);
        let chunk = [b"x", save].concat();
        let out = p.feed(&chunk);
        assert_eq!(out, chunk, "{save:?}: nothing painted");
        term.write(&out);
        term.write(&p.feed(&[restore, b"y"].concat()));
        assert_eq!(term.pictures, [(10, 0)], "{save:?}: drawn once restored");
        assert_eq!(term.row(14), "> xy", "{save:?}");
    }
}

/// The rows a shorter screen of `rows` pushes off the top of the session's
/// 12, its cursor on row 10: foot every row lost, `XTerm` just enough to
/// keep the cursor on the screen (foot 28 to 20 on 28 to 22, `XTerm` 26 to
/// 20 on 28 to 21 in the probe).
fn pushes(rows: u16) -> [(&'static str, u16); 2] {
    [
        ("foot", 12 - rows),
        ("XTerm", 10u16.saturating_sub(rows - 1)),
    ]
}

/// A window made shorter and then as tall again (a split opened and
/// closed) while the harness writes nothing, then a key. The terminal
/// pushes rows off its top and pulls them back, the text and the cursor
/// moving together; the model dropped rows at its foot and pulled its
/// cursor up onto its last row, so a paint from the cursor drew the card
/// as many rows under its block, over the text there.
#[test]
fn sixel_a_card_after_a_shorter_resize_and_a_taller_one_back_lands_on_its_block() {
    for shrunk in 1..=3 {
        for (name, pushed) in pushes(12 - shrunk) {
            for pulled in 0..=shrunk {
                let case = format!("{name}, {shrunk} rows lost, {pushed} pushed, {pulled} pulled");
                let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
                let mut term = Term::new(12, 40);
                term.write(&p.feed(&session()));
                term.pictures.clear();
                term.write(&p.resize(12 - shrunk, 40));
                term.shrink(12 - shrunk, pushed);
                term.write(&p.resize(12, 40));
                term.grow(12, pulled);
                term.write(&p.feed(b"x"));
                let y = 6 - pushed + pulled;
                assert_eq!(term.pictures, [(y, 0)], "{case}: on its block");
                assert_eq!(term.cursor(), (y + 4, 3), "{case}: the cursor");
                assert_eq!(term.row(y + 3), "text", "{case}");
                assert_eq!(term.row(y + 4), "> x", "{case}");
                assert_eq!(tokens_shown(&term.vt), [] as [usize; 0], "{case}");
            }
        }
    }
}

/// A key after a shorter resize alone: the card lands on its block where
/// the terminal pushed it, and the cursor is where the harness left it.
#[test]
fn sixel_a_card_after_a_shorter_resize_lands_on_its_block() {
    for shrunk in 1..=3 {
        for (name, pushed) in pushes(12 - shrunk) {
            let case = format!("{name}, {shrunk} rows lost, {pushed} pushed");
            let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
            let mut term = Term::new(12, 40);
            term.write(&p.feed(&session()));
            term.pictures.clear();
            term.write(&p.resize(12 - shrunk, 40));
            term.shrink(12 - shrunk, pushed);
            term.write(&p.feed(b"x"));
            let y = 6 - pushed;
            assert_eq!(term.pictures, [(y, 0)], "{case}: on its block");
            assert_eq!(term.cursor(), (y + 4, 3), "{case}: the cursor");
            assert_eq!(term.row(y + 4), "> x", "{case}");
        }
    }
}

/// Any resize of the main screen paints from the cursor; a card on the
/// alternate screen (no scrollback to pull from) after a taller resize
/// there, and the other routes, paint by the model's rows as before.
#[test]
fn sixel_after_a_resize_the_alternate_screen_and_other_routes_paint_by_rows() {
    for rows in [12, 10] {
        let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
        let _ = p.feed(&session());
        let _ = p.resize(rows, 50);
        let out = p.feed(b"x");
        assert!(contains(&out, b"\x1b7"), "{rows}: {out:?}");
        assert!(contains(&out, b"\x1bP"), "{rows}: drawn again");
    }
    let mut p = Painter::new(12, 40, Route::Sixel, Fake::default());
    let screen = [b"\x1b[?1049h\x1b[H> chart\r\n".as_slice(), BLOCK, b"> "].concat();
    let _ = p.feed(&screen);
    let _ = p.resize(16, 40);
    let out = p.feed(b"x");
    assert!(!contains(&out, b"\x1b7"), "alternate screen: {out:?}");
    assert!(contains(&out, b"\x1b[2;1H"), "alternate screen: {out:?}");
    let mut p = Painter::new(12, 40, Route::KittyPlaceholders, Fake::default());
    let _ = p.feed(&session());
    let _ = p.resize(16, 40);
    assert!(!contains(&p.feed(b"x"), b"\x1b7"), "placeholders");
}
