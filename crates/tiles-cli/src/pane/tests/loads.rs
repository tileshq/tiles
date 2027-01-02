//! A pane asks for rows without holding its screen back (ADR-220): its
//! first cards wait on screen, a drill leaves the card as it was, the
//! pane answers meanwhile, and the heading says when it asked and where.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tiles_engine::Scene;
use tiles_intent::source::OmniSource;
use tiles_mcp::card::{Call, EnginePainter, Fetch, Fetched, Pending, Query};
use tiles_omni::OmniClient;
use tiles_omni::replay::{ReplayServer, recorded};
use tiles_term::input::{Event, Key, Parser, Paste};

use super::super::{
    App, CHANGED, Content, Fail, Job, Lost, Not, OnQ, Rows, RowsJob, Saved, SlowWarehouse, Watch,
    closes, content, no_rows, noted, saved, stamp, unwatched,
};
use super::{
    BARS, BY_MONTH, OTHER, Screen, act, first_line, lines_written, middle, move_to, no_server,
    press, settle, with_app_asking, with_app_watched,
};

/// A dashboard of `first` and `second` side by side under a heading, its
/// note `note` where it has one.
fn board(first: &str, second: &str, note: Option<&str>) -> String {
    let note = note.map_or(String::new(), |n| format!(r#","note":"{n}""#));
    let head =
        format!(r#"{{"dashboard":{{"title":"Orders this year"{note}}},"row":[{second}],"v":1,"#);
    first.replacen(r#"{"v":1,"#, &head, 1)
}

/// [`BARS`] with its rows read from `source`.
fn bars_from(source: &str) -> String {
    let head = BARS.split(r#""data""#).next().unwrap();
    format!(r#"{head}"data":{{{source}}}}}"#)
}

/// Every text of `scene`, in the order drawn, a space between two.
fn words(scene: &Scene) -> String {
    let texts: Vec<&str> = scene.items.iter().filter_map(|i| i.text()).collect();
    texts.join(" ")
}

/// A fetch that asks the replay server through `client`, and no other
/// source.
fn omni(client: &OmniClient) -> impl Fn(Query<'_>, Instant) -> Result<Fetched, String> + '_ {
    |query, _| match query {
        Query::Omni(source) => client
            .query(source)
            .map(Fetched::omni)
            .map_err(|e| e.to_string()),
        Query::Warehouse(_) | Query::File(_) => Err("no such source here".to_string()),
    }
}

/// The rows of [`BARS`] as a source answers them.
fn table() -> tiles_intent::source::Table {
    let rows = br#"[{"day":"Mon","orders":3},{"day":"Tue","orders":5},{"day":"Wed","orders":4}]"#;
    tiles_intent::source::read_rows(rows, tiles_intent::source::FileFormat::Json).unwrap()
}

/// A fetch that reaches no source.
fn no_source(_: Query<'_>, _: Instant) -> Result<Fetched, String> {
    Err("no source".into())
}

/// A gate a job waits at until the test opens it.
struct Gate {
    open: Sender<()>,
    waits: Arc<Mutex<Receiver<()>>>,
}

impl Gate {
    fn new() -> Self {
        let (open, waits) = channel();
        Self {
            open,
            waits: Arc::new(Mutex::new(waits)),
        }
    }

    /// What a job calls to wait here.
    fn wait(&self) -> impl Fn() + Send + 'static {
        let waits = Arc::clone(&self.waits);
        move || {
            let _ = waits.lock().unwrap().recv();
        }
    }

    fn open(&self) {
        self.open.send(()).unwrap();
    }
}

/// The job that reads call `json` on a thread once `gate` opens, its Omni
/// rows from the replay server through `client`.
fn read_at(json: &str, client: &Arc<OmniClient>, gate: &Gate) -> Job {
    let (json, client, wait) = (json.to_string(), Arc::clone(client), gate.wait());
    Box::new(move || {
        wait();
        let painter = EnginePainter::new().unwrap();
        Call::read_naming(&json, &painter, &omni(&client)).map_err(Fail::refused)
    })
}

/// `f` on a pane of call `json` as it stands before any of its rows is
/// here: its waiting cards laid out, and nothing asked for yet.
fn with_waiting<T>(
    json: &str,
    tty: &Screen,
    fetch: &Fetch<'_>,
    f: impl FnOnce(&mut App<'_>) -> T,
) -> T {
    with_waiting_watched(json, tty, fetch, &unwatched, f)
}

/// [`with_waiting`], the terminal read by `watch` while a source that
/// holds the pane's thread is asked.
fn with_waiting_watched<T>(
    json: &str,
    tty: &Screen,
    fetch: &Fetch<'_>,
    watch: &Watch<'_>,
    f: impl FnOnce(&mut App<'_>) -> T,
) -> T {
    let (size, link) = ((40, 120), no_server());
    with_app_watched(BARS, size, &link, tty, fetch, &no_rows, watch, |app| {
        app.content = Content::Waiting {
            cards: Pending::read(json).unwrap(),
            lost: None,
        };
        app.opening = true;
        app.lay_out().unwrap();
        f(app)
    })
}

/// The pixel in the middle of the mark of the row whose x is `label`, on
/// the first card of `app` that has such a row.
fn mark(app: &App<'_>, label: &str) -> (u32, u32) {
    let Content::Dashboard { shown, .. } = &app.content else {
        panic!("a dashboard");
    };
    let found = shown.iter().enumerate().find_map(|(card, intent)| {
        let x = intent.column("x")?;
        let rows = &intent.table.rows;
        let row = rows.iter().position(|r| r[x].label() == label)?;
        Some((card, row))
    });
    let (card, row) = found.unwrap();
    let slot = app.slots.iter().find(|s| s.intent == Some(card)).unwrap();
    let hit = slot.hits.iter().find(|h| h.row == Some(row)).unwrap();
    let at = |cell: u16, px: u16, a: i32, b: i32| {
        u32::from(cell) * u32::from(px) + u32::try_from(i32::midpoint(a, b)).unwrap()
    };
    (
        at(slot.at.0, app.cell.0, hit.left, hit.right),
        at(slot.at.1, app.cell.1, hit.top, hit.bottom),
    )
}

/// The rows a drill asks for on a thread once `gate` opens, from the
/// replay server through `client`.
fn rows_at<'a>(
    client: &'a Arc<OmniClient>,
    gate: &'a Gate,
) -> impl Fn(&OmniSource) -> RowsJob + 'a {
    move |source| {
        let (client, wait, source) = (Arc::clone(client), gate.wait(), source.clone());
        Box::new(move || {
            wait();
            client
                .query(&source)
                .map(Fetched::omni)
                .map_err(|e| format!("omni: {e}"))
        })
    }
}

// ADR-220: the pane's first frame is its cards waiting, each under its own
// title and saying what it waits for; they stand through a resize and
// every key, and the cards take their place in one update once the rows
// are here.
#[test]
fn the_waiting_cards_stand_until_the_rows_are_here() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let json = board(BY_MONTH, BARS, None);
    with_waiting(&json, &tty, &no_source, |app| {
        let screen = first_line(app, &tty);
        assert!(screen.contains("loading the rows…"), "{screen}");
        let said = |app: &App<'_>| {
            app.slots
                .iter()
                .map(|s| words(&s.scene))
                .collect::<Vec<_>>()
        };
        let waiting = said(app);
        assert_eq!(waiting.len(), 3, "{waiting:?}");
        assert!(waiting[0].contains("Orders this year"), "{waiting:?}");
        assert!(
            waiting[1].contains("July was the busiest month")
                && waiting[1].contains("Asking Omni's orders topic for its rows…"),
            "{waiting:?}"
        );
        assert!(
            waiting[2].contains("Orders by day")
                && waiting[2].contains("Waiting for the other cards"),
            "{waiting:?}"
        );
        // No card is side by side with the heading, and none overlaps.
        assert!(app.slots[1].at.1 >= app.slots[0].at.1 + app.slots[0].cells.1);
        assert_eq!(app.slots[1].at.1, app.slots[2].at.1);
        assert_eq!(app.slots[1].cells.1, app.slots[2].cells.1);
        assert!(app.slots[2].at.0 >= app.slots[1].at.0 + app.slots[1].cells.0);

        let mut parser = Parser::new();
        let job = read_at(&json, &client, &gate);
        assert!(app.ask_first(&json, Some(job), &mut parser).unwrap());
        assert!(app.loading.is_some());
        // Nothing a key or the pointer asks for changes a waiting card, and
        // none of it ends the pane.
        let (x, y) = middle(app, 1);
        let keys = [
            move_to(x, y),
            press(x, y),
            Event::Key(Key::Char('d')),
            Event::Key(Key::Char('s')),
            Event::Key(Key::Char('r')),
            Event::Key(Key::Char('u')),
            Event::Key(Key::Down),
        ];
        assert!(app.handle(&keys).unwrap());
        assert_eq!(said(app), waiting);
        // A new size lays the waiting cards out again.
        app.size = (30, 100);
        app.resize().unwrap();
        assert_eq!(said(app), waiting);
        assert!(app.loading.is_some());
        assert!(matches!(app.content, Content::Waiting { lost: None, .. }));

        gate.open();
        tty.written.borrow_mut().clear();
        assert!(settle(app).unwrap());
        assert!(!app.opening);
        let Content::Dashboard { call, .. } = &app.content else {
            panic!("the cards take the waiting cards' place");
        };
        assert_eq!(call.intents.len(), 2);
        let line = lines_written(&tty).pop().unwrap();
        assert!(!line.contains("loading"), "{line}");
        assert_eq!(app.slots.iter().filter(|s| s.intent.is_some()).count(), 2);
    });
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: a first load that fails leaves the pane a person started open:
// the card it is about says why as pixels, the others that they wait on
// it, and the status line only that there is a reason. A pane an agent
// opened ends with the reason, as before.
#[test]
fn a_failed_fetch_says_why_on_its_card() {
    const WHY: &str = "Omni answered 404: no topic named orders";
    let refuses = |query: Query<'_>, _: Instant| -> Result<Fetched, String> {
        match query {
            Query::Omni(_) => Err(WHY.into()),
            Query::Warehouse(_) | Query::File(_) => Err("no such source here".into()),
        }
    };
    // The card that asks Omni is the second of the two.
    let json = board(BARS, BY_MONTH, None);
    let failing = |json: &str| -> Job {
        let json = json.to_string();
        Box::new(move || {
            let painter = EnginePainter::new().unwrap();
            Call::read_naming(&json, &painter, &refuses).map_err(Fail::refused)
        })
    };
    let tty = Screen::default();
    with_waiting(&json, &tty, &no_source, |app| {
        first_line(app, &tty);
        let mut parser = Parser::new();
        assert!(
            app.ask_first(&json, Some(failing(&json)), &mut parser)
                .unwrap()
        );
        assert!(settle(app).unwrap(), "the pane stays open");
        let Content::Waiting { lost, .. } = &app.content else {
            panic!("the waiting cards stay");
        };
        let why = format!("omni: {WHY}");
        let lost_why = Lost {
            why,
            card: Some(1),
            missing: None,
        };
        assert_eq!(lost.as_ref(), Some(&lost_why));
        assert!(!app.opening && app.loading.is_none());
        let said: Vec<String> = app.slots.iter().map(|s| words(&s.scene)).collect();
        assert!(said[1].contains("Orders by day"), "{said:?}");
        assert!(said[1].contains("Not drawn yet"), "{said:?}");
        assert!(said[2].contains("July was the busiest month"), "{said:?}");
        // What could not be read and why, in plain words: no source's tag
        // and no parser's path (ADR-220).
        assert!(
            said[2].contains("Could not read Omni's orders topic"),
            "{said:?}"
        );
        assert!(
            said[2].contains("Omni answered 404: no topic named orders."),
            "{said:?}"
        );
        assert!(!said[2].contains("omni:"), "{said:?}");
        // The reason may quote a row: it is pixels only. The status line
        // says that there is one.
        let line = lines_written(&tty).pop().unwrap();
        assert!(
            line.contains("1 card could not be drawn; it says why"),
            "{line}"
        );
        assert!(!line.contains("loading"), "{line}");
        let written = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
        let text: String = written
            .split("\x1b_G")
            .enumerate()
            .map(|(i, piece)| match piece.split_once("\x1b\\") {
                Some((_, after)) if i > 0 => after,
                _ if i > 0 => "",
                _ => piece,
            })
            .collect();
        assert!(text.contains("could not be drawn"), "{text:?}");
        assert!(
            !text.contains("404") && !text.contains("no topic"),
            "{text:?}"
        );
        // It closes as any pane does.
        assert!(!app.handle(&[Event::Key(Key::Char('q'))]).unwrap());
    });

    // An agent's pane ends, and the agent is told why by the pane's start.
    let tty = Screen::default();
    with_waiting(&json, &tty, &no_source, |app| {
        app.by_agent = true;
        first_line(app, &tty);
        let mut parser = Parser::new();
        assert!(
            app.ask_first(&json, Some(failing(&json)), &mut parser)
                .unwrap()
        );
        assert_eq!(settle(app), Err(format!("omni: {WHY}")));
    });
}

// ADR-220: a first load that fails for a reason about no one card, such
// as a login that is not there, says why on the first card, and the others
// that they wait on it.
#[test]
fn a_failure_that_names_no_card_says_why_on_the_first() {
    const WHY: &str = "omni: no Omni login was found";
    let json = board(BARS, BY_MONTH, None);
    let failing: Job = Box::new(|| {
        Err(Fail {
            why: WHY.into(),
            elsewhere: true,
            card: None,
            missing: None,
        })
    });
    let tty = Screen::default();
    with_waiting(&json, &tty, &no_source, |app| {
        first_line(app, &tty);
        let mut parser = Parser::new();
        assert!(app.ask_first(&json, Some(failing), &mut parser).unwrap());
        assert!(settle(app).unwrap(), "the pane stays open");
        let Content::Waiting { lost, .. } = &app.content else {
            panic!("the waiting cards stay");
        };
        let why = Lost {
            why: WHY.into(),
            card: None,
            missing: None,
        };
        assert_eq!(lost.as_ref(), Some(&why));
        // The heading, then the two cards.
        let said: Vec<String> = app.slots.iter().map(|s| words(&s.scene)).collect();
        assert!(said[1].contains("Orders by day"), "{said:?}");
        assert!(said[1].contains("Could not read the rows"), "{said:?}");
        assert!(said[1].contains("No Omni login was found."), "{said:?}");
        assert!(said[2].contains("July was the busiest month"), "{said:?}");
        assert!(said[2].contains("Not drawn yet"), "{said:?}");
        assert_eq!(
            said.iter().filter(|s| s.contains("Omni login")).count(),
            1,
            "{said:?}"
        );
        assert!(said.iter().all(|s| !s.contains("omni:")), "{said:?}");
    });
}

// ADR-220 with ADR-204: a card whose rows lack a column it names says
// what it could not read and, in plain words, which column it named and
// which its source has, each name whole even where it holds a comma, as the
// file's, the query's or the Omni fields; never the parser's line with its
// path into the call, and no dot or other mark. The card that waits on it
// says it is not drawn yet.
#[test]
fn a_card_whose_rows_lack_its_column_says_so_in_plain_words() {
    let cases = [
        (
            r#""file":{"path":"reports/signups.json"}"#,
            "Could not read signups.json",
            "the file has",
        ),
        (
            r#""warehouse":{"sql":"SELECT n, wk FROM signups"}"#,
            "Could not read the warehouse",
            "the query has",
        ),
        (
            r#""omni":{"topic":"signups","fields":["signups.n","signups.wk"]}"#,
            "Could not read Omni's signups topic",
            "the Omni fields are",
        ),
    ];
    for (source, what, has) in cases {
        let json = board(&bars_from(source), BY_MONTH, None);
        let reading = json.clone();
        let failing: Job = Box::new(move || {
            let painter = EnginePainter::new().unwrap();
            let rows = br#"[{"Revenue, EUR":3,"wk":"W1"},{"Revenue, EUR":5,"wk":"W2"}]"#;
            let lacking =
                tiles_intent::source::read_rows(rows, tiles_intent::source::FileFormat::Json)
                    .unwrap();
            let fetch = |_: Query<'_>, _: Instant| Ok(Fetched::omni(lacking.clone()));
            Call::read_naming(&reading, &painter, &fetch).map_err(Fail::refused)
        });
        let tty = Screen::default();
        with_waiting(&json, &tty, &no_source, |app| {
            first_line(app, &tty);
            let mut parser = Parser::new();
            assert!(app.ask_first(&json, Some(failing), &mut parser).unwrap());
            assert!(settle(app).unwrap(), "the pane stays open");
            let said: Vec<String> = app.slots.iter().map(|s| words(&s.scene)).collect();
            assert!(said[1].contains(what), "{said:?}");
            let why = format!(
                "The card names a column \u{201c}day\u{201d}; {has} \u{201c}Revenue, EUR\u{201d} and \u{201c}wk\u{201d}."
            );
            assert!(said[1].contains(&why), "{said:?}");
            assert!(
                !said[1].contains("rows[0]")
                    && !said[1].contains("fields.x")
                    && !said[1].contains("use one of")
                    && !said[1].contains("the rows have"),
                "{said:?}"
            );
            assert!(said[2].contains("Not drawn yet"), "{said:?}");
            let bad = app.engine().tokens().palette(app.look.theme).bad;
            for slot in &app.slots[1..] {
                assert!(
                    slot.scene.items.iter().all(|it| it.color != bad),
                    "no dot or other mark in the bad colour: {said:?}"
                );
            }
            let line = lines_written(&tty).pop().unwrap();
            assert!(
                line.contains("1 card could not be drawn; it says why"),
                "{line}"
            );
        });
    }
}

// ADR-198 with ADR-220: a dashboard opened from its file waits for its
// rows like any call, and what the file saved as focused is picked on its
// cards once they are drawn; the pane goes on keeping the dashboard it was
// opened from, so `w` saves that one again.
#[test]
fn the_first_cards_take_the_picks_their_file_saved() {
    use tiles_intent::document::{Document, PlacedView};
    const ID: &str = "0123456789abcdef0123456789abcdef";
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    // The second card holds its rows, so a pick on it is saved.
    let json = board(BY_MONTH, BARS, None);
    let mut doc = Document::from_call(&json, ID).unwrap();
    let picked = (1, "day".to_string(), "Tue".to_string());
    doc.set_view(&PlacedView {
        focus: Some(picked.clone()),
        ..PlacedView::default()
    });
    assert_eq!(doc.placed_view().focus, Some(picked.clone()));
    let json = doc.to_call();
    with_waiting(&json, &tty, &no_source, |app| {
        app.keeps = saved::Keep::new(json.clone(), Some(doc.clone()), None, tty.folder.clone());
        first_line(app, &tty);
        let mut parser = Parser::new();
        let job = read_at(&json, &client, &gate);
        assert!(app.ask_first(&json, Some(job), &mut parser).unwrap());
        // `w` saves no dashboard whose cards are not drawn yet.
        let w = Event::Key(Key::Char('w'));
        assert!(app.handle(std::slice::from_ref(&w)).unwrap());
        assert_eq!(app.keeps.typing(), None);
        let line = lines_written(&tty).pop().unwrap();
        assert!(line.contains("saved once its cards are drawn"), "{line}");
        gate.open();
        assert!(settle(app).unwrap());
        let Content::Dashboard { state, .. } = &app.content else {
            panic!("the cards are drawn");
        };
        let focus = state.focus.as_ref();
        let focus = focus.map(|f| (f.card, f.column.clone(), f.value.clone()));
        assert_eq!(focus, Some(picked));
        assert_eq!(app.keeps.doc().map(|d| d.id.as_str()), Some(ID));
        // Once the terminal answered that the cards are on screen.
        assert!(app.handle(&[Event::DeviceAttributes, w]).unwrap());
        assert_eq!(app.keeps.typing(), Some(""));
    });
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: what the status line said at the pane's first frame stays in
// front of what the cards say once they are drawn; what a `w` pressed on
// the waiting cards said does not, since the drawn cards can be saved.
#[test]
fn a_note_a_key_set_while_the_cards_waited_goes_once_they_are_drawn() {
    const START: &str = "the file is dated";
    const WAITS: &str = "the dashboard can be saved once its cards are drawn";
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let json = board(BY_MONTH, BARS, None);
    with_waiting(&json, &tty, &no_source, |app| {
        app.note = Some(START.into());
        let line = first_line(app, &tty);
        assert!(line.contains(START), "{line}");
        let mut parser = Parser::new();
        let job = read_at(&json, &client, &gate);
        assert!(app.ask_first(&json, Some(job), &mut parser).unwrap());
        assert!(app.handle(&[Event::Key(Key::Char('w'))]).unwrap());
        let line = lines_written(&tty).pop().unwrap();
        assert!(line.contains(WAITS), "{line}");
        gate.open();
        tty.written.borrow_mut().clear();
        assert!(settle(app).unwrap());
        assert!(matches!(app.content, Content::Dashboard { .. }));
        let said = app
            .note
            .as_ref()
            .map(|n| n.long.clone())
            .unwrap_or_default();
        assert!(said.starts_with(START) && !said.contains(WAITS), "{said}");
        let line = lines_written(&tty).pop().unwrap();
        assert!(line.contains(START) && !line.contains(WAITS), "{line}");
    });
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: a warehouse is asked on the pane's own thread, after the
// waiting cards are on screen and while the terminal is watched: what it
// sent meanwhile is acted on, here a focus report, and the cards are there
// when the call returns.
#[test]
fn a_warehouse_is_asked_on_the_pane_thread() {
    let asked = std::cell::Cell::new(0);
    let watched = std::cell::Cell::new(0);
    let watch = |_: &mut Parser, _: OnQ, _: &[String], ask: &mut dyn FnMut()| {
        // The warehouse is asked inside the watch, and once.
        assert_eq!(asked.get(), 0);
        ask();
        assert_eq!(asked.get(), 1);
        watched.set(watched.get() + 1);
        vec![Event::Focus(false)]
    };
    let fetch = |query: Query<'_>, _: Instant| match query {
        Query::Warehouse(_) => {
            asked.set(asked.get() + 1);
            Ok(Fetched {
                origin: "BigQuery".into(),
                ..Fetched::omni(table())
            })
        }
        Query::Omni(_) | Query::File(_) => Err("no such source here".to_string()),
    };
    let json = bars_from(r#""warehouse":{"sql":"SELECT day, orders FROM orders_by_day"}"#);
    let tty = Screen::default();
    with_waiting_watched(&json, &tty, &fetch, &watch, |app| {
        let screen = first_line(app, &tty);
        assert!(screen.contains("loading the rows…"), "{screen}");
        assert!(words(&app.slots[0].scene).contains("Asking the warehouse for its rows…"));
        assert_eq!((asked.get(), watched.get(), app.focus), (0, 0, None));
        let mut parser = Parser::new();
        assert!(app.ask_first(&json, None, &mut parser).unwrap());
        assert_eq!((asked.get(), watched.get()), (1, 1));
        assert_eq!(app.focus, Some(false));
        assert!(app.loading.is_none() && !app.opening);
        let Content::Dashboard { call, .. } = &app.content else {
            panic!("the card is drawn");
        };
        assert_eq!(
            call.intents[0].subtitle.as_deref(),
            Some("BigQuery · asked at 09:14")
        );
    });
}

// ADR-220: a pane that ends while a warehouse holds its own thread ends on
// the thread that watches the terminal, which takes the drawing library's
// lock ([`super::super::DRAWS`]) before the process ends, as every pane that
// ends does. The pane's thread gives the lock up only while the warehouse
// is asked, and goes back into the library with its rows only once it has
// the lock again: here the lock is taken while the warehouse is asked, as a
// pane that ends takes it, and the card is not read until it is given back.
#[test]
fn a_warehouse_answer_is_read_only_with_the_drawing_lock() {
    use std::sync::TryLockError;
    use std::sync::atomic::{AtomicBool, Ordering};

    const SOON: Duration = Duration::from_secs(30);
    let _alone = super::HOLDS_DRAWS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (asks, asked) = channel::<()>();
    let (locked, lock_seen) = channel::<()>();
    let read = Arc::new(AtomicBool::new(false));
    let ending = {
        let read = Arc::clone(&read);
        std::thread::spawn(move || {
            asked.recv_timeout(SOON).expect("the warehouse is asked");
            let waited = Instant::now();
            let held = loop {
                match super::super::DRAWS.try_lock() {
                    Ok(held) => break held,
                    Err(TryLockError::Poisoned(held)) => break held.into_inner(),
                    Err(TryLockError::WouldBlock) => {
                        assert!(
                            waited.elapsed() < Duration::from_secs(10),
                            "held while the warehouse is asked"
                        );
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            };
            locked.send(()).unwrap();
            // Long enough for the card to be read and drawn, were it read
            // without the lock.
            let held_since = Instant::now();
            while !read.load(Ordering::SeqCst) && held_since.elapsed() < Duration::from_millis(1500)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            let early = read.load(Ordering::SeqCst);
            drop(held);
            early
        })
    };
    let fetch = |query: Query<'_>, _: Instant| match query {
        Query::Warehouse(_) => {
            asks.send(()).unwrap();
            lock_seen.recv_timeout(SOON).unwrap();
            Ok(Fetched {
                origin: "BigQuery".into(),
                ..Fetched::omni(table())
            })
        }
        Query::Omni(_) | Query::File(_) => Err("no such source here".to_string()),
    };
    let json = bars_from(r#""warehouse":{"sql":"SELECT day, orders FROM orders_by_day"}"#);
    let tty = Screen::default();
    with_waiting(&json, &tty, &fetch, |app| {
        assert!(app.ask_first(&json, None, &mut Parser::new()).unwrap());
        read.store(true, Ordering::SeqCst);
        assert!(matches!(app.content, Content::Dashboard { .. }));
    });
    assert!(
        !ending.join().unwrap(),
        "the card was read while a pane that ends held the lock"
    );
}

// ADR-220: the warehouse a test build stands in for none
// (`TILES_TEST_WAREHOUSE_WAIT`) answers three rows under its own name, so
// the card a person times the wait with says `Test warehouse · asked at`
// under its title and never names Omni.
#[test]
fn the_test_warehouse_names_itself_under_its_card() {
    use tiles_mcp::source::Source as _;
    let slow = SlowWarehouse(std::time::Duration::ZERO);
    let fetch = |query: Query<'_>, at: Instant| match query {
        Query::Warehouse(source) => slow.fetch(source, at).unwrap(),
        Query::Omni(_) | Query::File(_) => Err("no such source here".to_string()),
    };
    let json = bars_from(r#""warehouse":{"sql":"SELECT day, orders FROM orders_by_day"}"#);
    let tty = Screen::default();
    with_waiting(&json, &tty, &fetch, |app| {
        let mut parser = Parser::new();
        assert!(app.ask_first(&json, None, &mut parser).unwrap());
        let Content::Dashboard { call, .. } = &app.content else {
            panic!("the card is drawn");
        };
        assert_eq!(call.intents[0].table.rows.len(), 3);
        assert_eq!(
            call.intents[0].subtitle.as_deref(),
            Some("Test warehouse · asked at 09:14")
        );
    });
    assert_eq!(slow.offer().unwrap().origin, "Test warehouse");
}

// ADR-220: what ends a pane while a warehouse is asked is what closes it at
// any other time, `q`, Control-C and Control-D, and nothing else the
// terminal sends: no other key, no report, and no `q` in pasted text.
#[test]
fn the_watch_ends_at_the_keys_that_close_a_pane() {
    let tty = Screen::default();
    with_waiting(BARS, &tty, &no_source, |app| {
        for key in [Key::Char('q'), Key::Interrupt, Key::EndOfInput] {
            assert!(closes(&Event::Key(key)), "{key:?}");
            assert!(!app.handle(&[Event::Key(key)]).unwrap(), "{key:?}");
        }
        let pasted = Paste {
            bytes: b"q".to_vec(),
            cut: false,
        };
        let stays = [
            Event::Key(Key::Char('d')),
            Event::Key(Key::Char('Q')),
            Event::Key(Key::Escape),
            Event::Key(Key::Down),
            Event::Focus(false),
            Event::DeviceAttributes,
            Event::Paste(pasted),
        ];
        for event in &stays {
            assert!(!closes(event), "{event:?}");
        }
        assert!(app.handle(&stays).unwrap());
    });
}

// ADR-220: a card shown in an open pane whose source holds the pane's
// thread is asked for while the terminal is watched, as the pane's first
// is, and what the terminal sent meanwhile is acted on before the card is
// drawn; a card that holds its rows is drawn with no watch.
#[test]
fn a_second_card_is_asked_for_while_the_terminal_is_watched() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WATCHED: AtomicUsize = AtomicUsize::new(0);
    fn watch(_: &mut Parser, _: OnQ, _: &[String], ask: &mut dyn FnMut()) -> Vec<Event> {
        ask();
        WATCHED.fetch_add(1, Ordering::SeqCst);
        vec![Event::Focus(false), Event::Key(Key::Char('d'))]
    }
    let server = ReplayServer::start("replay-key", recorded());
    let client = OmniClient::new(server.config());
    let tty = Screen::default();
    let size = (40, 120);
    let fetch = omni(&client);
    with_app_asking(BARS, size, &no_server(), &tty, &fetch, &no_rows, |app| {
        app.watch = &watch;
        let mut parser = Parser::new();
        assert!(app.show(1, "d4e5f6", &mut parser).unwrap());
        assert_eq!(WATCHED.load(Ordering::SeqCst), 0, "the call holds its rows");
        assert_eq!(app.focus, None);
        assert!(app.show(2, "0419a1", &mut parser).unwrap());
        assert_eq!(WATCHED.load(Ordering::SeqCst), 1);
        assert_eq!(app.focus, Some(false));
        assert_eq!(app.card, "0419a1");
        // The `d` was made on the card before: no source is asked for it.
        assert!(app.drilling.is_none() && !app.leaving);
    });
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: a `d` typed over a mark while the source of a card an agent
// opens holds the pane's thread was made on the card before, which is about
// to go: no source is asked for a drill of it, and the status line says the
// card changed.
#[test]
fn a_drill_typed_while_another_card_is_asked_for_asks_no_source() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = OmniClient::new(server.config());
    let sent = std::cell::RefCell::new(Vec::new());
    let watch = |_: &mut Parser, _: OnQ, _: &[String], ask: &mut dyn FnMut()| {
        ask();
        sent.borrow().clone()
    };
    let drills = std::cell::Cell::new(0);
    let rows = |source: &OmniSource| {
        drills.set(drills.get() + 1);
        no_rows(source)
    };
    let tty = Screen::default();
    let (size, link, fetch) = ((40, 120), no_server(), omni(&client));
    with_app_watched(BY_MONTH, size, &link, &tty, &fetch, &rows, &watch, |app| {
        first_line(app, &tty);
        let august = mark(app, "2026-08-01");
        *sent.borrow_mut() = vec![move_to(august.0, august.1), Event::Key(Key::Char('d'))];
        assert!(app.show(1, "0419a1", &mut Parser::new()).unwrap());
        assert_eq!(app.card, "0419a1");
        assert_eq!(drills.get(), 0, "a source was asked for the card that went");
        assert!(app.drilling.is_none() && !app.leaving);
        let said = app
            .note
            .as_ref()
            .map(|n| n.long.clone())
            .unwrap_or_default();
        assert!(said.starts_with(CHANGED), "{said:?}");
        let last = lines_written(&tty).pop().unwrap();
        assert!(last.contains(CHANGED), "{last}");
    });
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220 with ADR-197 and ADR-198: while a source holds the pane's thread,
// `q` closes the pane there only where it would in the pane's own loop. With
// the keys `?` shows up, there before the wait or opened by a `?` typed
// during it, the first key closes them and nothing else, `q` too,
// and only a `q` after it closes the pane; in a name being typed `q` is a
// letter. Control-C and Control-D close it in all three.
#[test]
fn q_closes_a_pane_that_waits_only_where_it_would_at_any_time() {
    let key = |c: char| Event::Key(Key::Char(c));
    let (q, other) = (key('q'), key('x'));
    assert_eq!(OnQ::Closes.takes(&q), (true, OnQ::Closes));
    assert_eq!(OnQ::Closes.takes(&other), (false, OnQ::Closes));
    // `?` opens the keys, so the `q` after it closes them, and a second
    // `q` the pane.
    assert_eq!(OnQ::Closes.takes(&key('?')), (false, OnQ::ClosesKeys));
    let mut on = OnQ::Closes;
    let ends: Vec<bool> = [key('?'), key('q'), key('q')]
        .iter()
        .map(|event| {
            let (ends, next) = on.takes(event);
            on = next;
            ends
        })
        .collect();
    assert_eq!(ends, [false, false, true]);
    assert_eq!(OnQ::ClosesKeys.takes(&q), (false, OnQ::Closes));
    assert_eq!(OnQ::ClosesKeys.takes(&other), (false, OnQ::Closes));
    // No key: the keys stay up.
    for report in [Event::Focus(false), move_to(3, 4)] {
        assert_eq!(OnQ::ClosesKeys.takes(&report), (false, OnQ::ClosesKeys));
    }
    assert_eq!(OnQ::Typed.takes(&q), (false, OnQ::Typed));
    let enter = Event::Key(Key::Enter);
    assert_eq!(OnQ::Typed.takes(&enter), (false, OnQ::Typed));
    // Escape leaves the name, and a `q` after it closes the pane.
    let escape = Event::Key(Key::Escape);
    assert_eq!(OnQ::Typed.takes(&escape), (false, OnQ::Closes));
    for on in [OnQ::Closes, OnQ::ClosesKeys, OnQ::Typed] {
        for key in [Key::Interrupt, Key::EndOfInput] {
            assert!(on.takes(&Event::Key(key)).0, "{on:?} {key:?}");
        }
    }

    // What the pane tells its watch, and what it does with a `q` the watch
    // left to it.
    let told = std::cell::Cell::new(None);
    let watch = |_: &mut Parser, on: OnQ, _: &[String], ask: &mut dyn FnMut()| {
        ask();
        told.set(Some(on));
        vec![Event::Key(Key::Char('q'))]
    };
    let server = ReplayServer::start("replay-key", recorded());
    let client = OmniClient::new(server.config());
    let (size, link, fetch) = ((40, 120), no_server(), omni(&client));
    let shows = |open: &dyn Fn(&mut App<'_>), tty: &Screen| {
        with_app_watched(BARS, size, &link, tty, &fetch, &no_rows, &watch, |app| {
            first_line(app, tty);
            open(app);
            tty.written.borrow_mut().clear();
            let stays = app.show(1, "0419a1", &mut Parser::new()).unwrap();
            (stays, app.card.clone(), app.help, lines_written(tty))
        })
    };
    let tty = Screen::default();
    let (stays, card, ..) = shows(&|_| {}, &tty);
    assert_eq!(told.get(), Some(OnQ::Closes));
    assert!(!stays, "a q the watch read too late still closes the pane");
    assert_eq!(card, "a1b2c3");

    let keys = |app: &mut App<'_>| assert!(app.handle(&[Event::Key(Key::Char('?'))]).unwrap());
    let (stays, card, help, _) = shows(&keys, &tty);
    assert_eq!(told.get(), Some(OnQ::ClosesKeys));
    assert!(stays && !help, "q closed the keys and nothing else");
    assert_eq!(card, "0419a1");

    let name = |app: &mut App<'_>| {
        assert!(app.handle(&[Event::Key(Key::Char('w'))]).unwrap());
        assert_eq!(app.keeps.typing(), Some(""));
    };
    let (stays, card, _, lines) = shows(&name, &tty);
    assert_eq!(told.get(), Some(OnQ::Typed));
    assert!(stays, "q is a letter of the name");
    assert_eq!(card, "0419a1");
    assert!(lines.iter().any(|l| l.contains("save as q")), "{lines:?}");
}

// ADR-220: a card an agent opens that reads but cannot be laid out is not
// shown either, and leaves a drill that is on its way: the drilled card
// follows once Omni answered.
#[test]
fn a_card_that_cannot_be_laid_out_leaves_a_drill_on_its_way() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let screen = first_line(app, &tty);
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            let screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            // A call that reads, as a form the engine lays out no card of.
            let mut card = content(OTHER, &app.painter, app.fetch).unwrap();
            let Content::Dashboard { shown, .. } = &mut card else {
                panic!("a dashboard");
            };
            shown[0].form = "none".into();
            let other = Saved {
                json: OTHER.into(),
                fetches: false,
                job: None,
            };
            let mut parser = Parser::new();
            assert!(
                app.put(Some(1), "d4e5f6", other, card, &mut parser)
                    .unwrap()
            );
            assert_eq!(app.card, "a1b2c3");
            assert!(app.drilling.is_some(), "the card not shown took the drill");
            let line = lines_written(&tty).pop().unwrap();
            assert!(line.contains("another card was not opened"), "{line}");

            gate.open();
            tty.written.borrow_mut().clear();
            assert!(settle(app).unwrap());
            let line = lines_written(&tty).pop().unwrap();
            assert!(line.contains("the period by week"), "{line}");
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert_eq!(state.drills[&0].len(), 1);
        },
    );
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: while a drill's rows are asked for, the card stays as it was
// and the pane answers: the pointer still gets its tooltip, a second `d`
// is told to wait, and the drilled card follows once Omni answered.
#[test]
fn hover_answers_while_a_drill_loads() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let mut screen = first_line(app, &tty);
            let (august, july) = (mark(app, "2026-08-01"), mark(app, "2026-07-01"));
            let d = Event::Key(Key::Char('d'));
            screen = act(
                app,
                &tty,
                &screen,
                &[move_to(august.0, august.1), d.clone()],
            );
            assert!(
                screen.contains("asking Omni for the period by week…"),
                "{screen}"
            );
            assert!(app.drilling.is_some());
            let drills = |app: &App<'_>| match &app.content {
                Content::Dashboard { state, .. } => {
                    state.drills.values().map(Vec::len).sum::<usize>()
                }
                _ => panic!("a dashboard"),
            };
            assert_eq!(drills(app), 0);

            // The pointer moves to July: its tooltip is drawn at once.
            let over = app.overlay.map(|o| o.target);
            tty.written.borrow_mut().clear();
            assert!(app.handle(&[move_to(july.0, july.1)]).unwrap());
            let now = app.overlay.map(|o| o.target);
            assert!(now.is_some() && now != over, "{over:?} then {now:?}");
            assert_eq!(now, app.target(july.0, july.1));
            assert!(!tty.written.borrow().is_empty());
            assert!(app.drilling.is_some());

            // One thing is asked for at a time.
            screen = act(app, &tty, &screen, &[d]);
            assert!(screen.contains("still asking for rows"), "{screen}");
            assert_eq!(drills(app), 0);

            gate.open();
            tty.written.borrow_mut().clear();
            assert!(settle(app).unwrap());
            screen = lines_written(&tty).pop().unwrap();
            assert!(screen.contains("the period by week"), "{screen}");
            assert!(!screen.contains("asking"), "{screen}");
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert_eq!(state.drills[&0].len(), 1);
            // A lone card says when its drill asked, under its title.
            assert_eq!(
                state.drills[&0][0].intent.subtitle.as_deref(),
                Some("2026-08-01 by week · Omni topic orders · asked at 09:14")
            );
        },
    );
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

/// Whether what `app` waits on beside the terminal ([`App::awaited`]) ends
/// within `within`, as the pane's loop would see it.
fn ends(app: &App<'_>, within: Duration) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let Some(awaited) = app.awaited() else {
        return false;
    };
    let mut fds = [PollFd::from_borrowed_fd(awaited, PollFlags::IN)];
    let within = Timespec::try_from(within).unwrap();
    poll(&mut fds, Some(&within)).unwrap();
    !fds[0].revents().is_empty()
}

// ADR-220: beside the terminal the pane's loop waits on what it asked for
// on a thread, a drill's rows as much as a card's: it wakes when Omni
// answered the drill, and reading once then draws the drilled card, with
// no key and no pointer report in between.
#[test]
fn the_pane_wakes_when_a_drill_is_answered() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let screen = first_line(app, &tty);
            assert!(app.awaited().is_none(), "nothing is asked for yet");
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            let screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            assert!(app.awaited().is_some(), "the drill is waited on");
            assert!(!ends(app, Duration::ZERO), "Omni has not answered");

            gate.open();
            assert!(ends(app, Duration::from_secs(30)), "the answer wakes it");
            tty.written.borrow_mut().clear();
            assert!(app.loaded(&mut Parser::new()).unwrap());
            let screen = lines_written(&tty).pop().unwrap();
            assert!(screen.contains("the period by week"), "{screen}");
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert_eq!(state.drills[&0].len(), 1);
            assert!(app.drilling.is_none() && app.awaited().is_none());
        },
    );
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: `r` drops a drill that is on its way, and what Omni answers
// afterwards changes nothing.
#[test]
fn a_reset_drops_a_drill_on_its_way() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let mut screen = first_line(app, &tty);
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            screen = act(app, &tty, &screen, &[Event::Key(Key::Char('r'))]);
            assert!(!screen.contains("asking Omni"), "{screen}");
            assert!(app.drilling.is_none());
            gate.open();
            assert!(settle(app).unwrap());
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert!(state.is_empty());
            assert_eq!(lines_written(&tty).pop().unwrap(), screen);
        },
    );
}

// ADR-220: `u` drops a drill that is on its way as `r` does, also a
// card's first, which has no level to go back up from, and wherever the
// pointer is: the status line stops saying that Omni is asked, and what
// Omni answers afterwards changes nothing.
#[test]
fn u_drops_a_drill_on_its_way() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let mut screen = first_line(app, &tty);
            let august = move_to(mark(app, "2026-08-01").0, mark(app, "2026-08-01").1);
            let (d, u) = (Event::Key(Key::Char('d')), Event::Key(Key::Char('u')));
            // The card's first drill, the pointer still on the card.
            screen = act(app, &tty, &screen, &[august.clone(), d.clone()]);
            assert!(screen.contains("asking Omni"), "{screen}");
            screen = act(app, &tty, &screen, std::slice::from_ref(&u));
            assert!(app.drilling.is_none(), "u left the drill on its way");
            assert!(!screen.contains("asking Omni"), "{screen}");
            assert!(!screen.contains("point at a drilled card"), "{screen}");
            // Another, the pointer moved off every card before `u`.
            screen = act(app, &tty, &screen, &[august, d]);
            assert!(app.drilling.is_some(), "{screen}");
            let off = (1, u32::from(size.0 - 1) * u32::from(app.cell.1) + 1);
            assert_eq!(app.card_at(off.0, off.1), None);
            screen = act(app, &tty, &screen, &[move_to(off.0, off.1), u.clone()]);
            assert!(app.drilling.is_none(), "u left the drill on its way");
            assert!(!screen.contains("asking Omni"), "{screen}");
            assert!(!screen.contains("point at a drilled card"), "{screen}");

            gate.open();
            gate.open();
            assert!(settle(app).unwrap());
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert!(state.is_empty());
            assert_eq!(lines_written(&tty).pop().unwrap(), screen);
            // With no drill on its way and no level to leave, `u` says what
            // it needs.
            screen = act(app, &tty, &screen, &[u]);
            assert!(screen.contains("point at a drilled card"), "{screen}");
        },
    );
}

/// A saved card whose rows a thread asks for and is refused.
#[allow(clippy::unnecessary_wraps)] // As the pane's load gives it.
fn refused_on_a_thread(_: &str) -> Result<Saved, Not> {
    Ok(Saved {
        json: BY_MONTH.into(),
        fetches: true,
        job: Some(Box::new(|| {
            Err(Fail {
                why: "omni: Omni answered 404".into(),
                elsewhere: false,
                card: None,
                missing: None,
            })
        })),
    })
}

// ADR-220: a card an agent opens takes a drill that is on its way only
// once it is on screen in place of the drilled card. A card that is not
// shown, since no card has its id, it cannot be drawn or its rows were
// refused, leaves the drill on its way: the pane waits on the card first,
// then on the drill, and the drilled card follows.
#[test]
fn a_card_that_is_not_shown_leaves_a_drill_on_its_way() {
    use std::os::fd::AsRawFd as _;
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let screen = first_line(app, &tty);
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            let screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            let mut parser = Parser::new();
            let waited_on = |app: &App<'_>| app.awaited().map(|fd| fd.as_raw_fd());
            let drill = |app: &App<'_>| app.drilling.as_ref().map(|d| d.wake.as_raw_fd());

            // No card has this id, and this one's call cannot be read.
            for (n, id) in [(1, "c0ffee"), (2, "bad0ad")] {
                assert!(app.show(n, id, &mut parser).unwrap());
                assert_eq!(app.card, "a1b2c3", "{id}");
                assert!(app.drilling.is_some(), "{id} took the drill");
            }
            let line = lines_written(&tty).pop().unwrap();
            assert!(line.contains("another card was not opened"), "{line}");

            // A card asked for on a thread is waited on before the drill,
            // and is read while the drill is still on its way.
            app.load = &refused_on_a_thread;
            assert!(app.show(3, "0419a1", &mut parser).unwrap());
            assert!(app.loading.is_some() && app.drilling.is_some());
            let card = app.loading.as_ref().map(|l| l.wake.as_raw_fd());
            assert_eq!(waited_on(app), card);
            assert!(ends(app, Duration::from_secs(30)), "the refusal wakes it");
            assert!(app.loaded(&mut parser).unwrap());
            assert!(app.loading.is_none(), "the refusal was not read");
            assert_eq!(app.card, "a1b2c3");
            assert!(app.drilling.is_some(), "the refused card took the drill");
            assert_eq!(waited_on(app), drill(app));
            assert!(!ends(app, Duration::ZERO), "Omni has not answered");

            gate.open();
            tty.written.borrow_mut().clear();
            assert!(settle(app).unwrap());
            let line = lines_written(&tty).pop().unwrap();
            assert!(line.contains("the period by week"), "{line}");
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert_eq!(state.drills[&0].len(), 1);
        },
    );
    assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
}

// ADR-220: a card an agent opens that is shown takes the drill on its way
// with the card it was of: what Omni answers afterwards is read by no one
// and changes nothing on the new card.
#[test]
fn a_card_that_is_shown_drops_a_drill_on_its_way() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let (tty, gate) = (Screen::default(), Gate::new());
    let rows = rows_at(&client, &gate);
    let rows: &Rows<'_> = &rows;
    let size = (40, 120);
    with_app_asking(
        BY_MONTH,
        size,
        &no_server(),
        &tty,
        &omni(&client),
        rows,
        |app| {
            let screen = first_line(app, &tty);
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            let screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!(app.card, "d4e5f6");
            assert!(app.drilling.is_none(), "the drill outlived its card");
            assert!(app.awaited().is_none());
            let shown = lines_written(&tty).pop().unwrap();
            assert!(!shown.contains("asking Omni"), "{shown}");
            gate.open();
            assert!(settle(app).unwrap());
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            assert!(state.is_empty());
            assert_eq!(lines_written(&tty).pop().unwrap(), shown);
        },
    );
}

// ADR-220: a card whose rows were fetched says when the pane asked for
// them and where, in the call's own words and never Omni's host: in the
// heading's note, or under a lone card's title. A call that holds its rows
// says neither.
#[test]
fn the_heading_says_when_it_asked() {
    let server = ReplayServer::start("replay-key", recorded());
    let client = Arc::new(OmniClient::new(server.config()));
    let read = |json: &str, tty: &Screen| -> (Option<String>, Vec<Option<String>>, String) {
        let gate = Gate::new();
        gate.open();
        with_waiting(json, tty, &no_source, |app| {
            first_line(app, tty);
            let mut parser = Parser::new();
            let job = read_at(json, &client, &gate);
            assert!(app.ask_first(json, Some(job), &mut parser).unwrap());
            assert!(settle(app).unwrap());
            let Content::Dashboard { call, .. } = &app.content else {
                panic!("the cards are drawn");
            };
            let note = call.heading.as_ref().and_then(|h| h.note.clone());
            let subtitles = call.intents.iter().map(|i| i.subtitle.clone()).collect();
            let drawn: Vec<String> = app.slots.iter().map(|s| words(&s.scene)).collect();
            (note, subtitles, drawn.join(" "))
        })
    };
    let tty = Screen::default();
    // A dashboard: after its note, or as its note.
    let (note, subtitles, drawn) = read(&board(BY_MONTH, BARS, Some("All regions")), &tty);
    let said = "All regions · Omni topic orders · asked at 09:14";
    assert_eq!(note.as_deref(), Some(said));
    assert_eq!(subtitles, [None, None]);
    assert!(drawn.contains(said), "{drawn}");
    let (note, _, drawn) = read(&board(BARS, BY_MONTH, None), &tty);
    assert_eq!(note.as_deref(), Some("Omni topic orders · asked at 09:14"));
    assert!(drawn.contains("asked at 09:14"), "{drawn}");
    // A lone card: under its title.
    let (note, subtitles, drawn) = read(BY_MONTH, &tty);
    assert_eq!(note, None);
    assert_eq!(
        subtitles,
        [Some("Omni topic orders · asked at 09:14".to_string())]
    );
    assert!(drawn.contains("asked at 09:14"), "{drawn}");
    // Never where Omni is.
    let written = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
    for text in [&drawn, &written] {
        assert!(!text.contains("127.0.0.1") && !text.contains("localhost"));
    }

    // A file by its name, without its folders; rows the call holds by
    // nothing; and a note with no room for more is left as it is.
    let painter = EnginePainter::new().unwrap();
    let inline = Call::read(BARS, &painter, &no_source).unwrap();
    let file = |query: Query<'_>, _: Instant| match query {
        Query::File(_) => Ok(Fetched {
            origin: "a local file".into(),
            ..Fetched::omni(table())
        }),
        Query::Omni(_) | Query::Warehouse(_) => Err("no such source here".to_string()),
    };
    let json = bars_from(r#""file":{"path":"reports/2026/orders.csv"}"#);
    let mut call = Call::read(&json, &painter, &file).unwrap();
    stamp(&mut call, "09:14");
    assert_eq!(
        call.intents[0].subtitle.as_deref(),
        Some("orders.csv · asked at 09:14")
    );
    let mut call = inline;
    stamp(&mut call, "09:14");
    assert_eq!(call.intents[0].subtitle, None);
    let long = "n".repeat(tiles_intent::MAX_SUBTITLE_CHARS - 20);
    assert_eq!(
        noted(Some(&long), Some("Omni topic orders"), "09:14"),
        Some(format!("{long} · asked at 09:14"))
    );
    let full = "n".repeat(tiles_intent::MAX_SUBTITLE_CHARS);
    assert_eq!(noted(Some(&full), Some("Omni topic orders"), "09:14"), None);
}

// The time a card's rows were asked for is read only when they are asked
// for: a card an agent opens whose rows are all in its call reads no clock,
// and one whose rows come from a source, Omni or a file, reads it once; the
// file's card then says where its rows came from and when (ADR-220).
#[test]
fn a_card_that_holds_its_rows_reads_no_clock() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READ: AtomicUsize = AtomicUsize::new(0);
    fn clock() -> String {
        READ.fetch_add(1, Ordering::SeqCst);
        "09:14".to_string()
    }
    /// A saved card whose rows are read from a file, as the pane loads it.
    #[allow(clippy::unnecessary_wraps)] // As the pane's load gives it.
    fn from_a_file(_: &str) -> Result<Saved, Not> {
        Ok(Saved {
            json: bars_from(r#""file":{"path":"reports/rows.json"}"#),
            fetches: false,
            job: None,
        })
    }
    let read = || READ.load(Ordering::SeqCst);
    let files = |query: Query<'_>, _: Instant| match query {
        Query::File(_) => Ok(Fetched {
            table: table(),
            origin: "a local file".into(),
            notes: Vec::new(),
            label: None,
        }),
        Query::Omni(_) | Query::Warehouse(_) => Err("no such source here".to_string()),
    };
    let tty = Screen::default();
    let size = (40, 120);
    with_app_asking(BARS, size, &no_server(), &tty, &files, &no_rows, |app| {
        app.clock = &clock;
        assert!(app.show(1, "b111ed", &mut Parser::new()).unwrap());
        assert!(matches!(app.content, Content::Dashboard { .. }));
        assert_eq!(read(), 0, "the call holds its rows");
        assert!(app.show(2, "0419a1", &mut Parser::new()).unwrap());
        assert_eq!(read(), 1, "the rows are asked of a source");
        app.load = &from_a_file;
        assert!(app.show(3, "f11e00", &mut Parser::new()).unwrap());
        assert_eq!(read(), 2, "the rows are read from a file");
        let Content::Dashboard { shown, .. } = &app.content else {
            panic!("a dashboard");
        };
        let subtitle = shown[0].subtitle.as_deref().unwrap_or_default();
        assert!(
            subtitle.ends_with("rows.json · asked at 09:14"),
            "{subtitle:?}"
        );
        assert!(!subtitle.contains("reports/"), "{subtitle:?}");
    });
}

// The time of day a drill asked is read only where the drilled card says
// it (ADR-220): a lone card's drill reads the clock once and writes the
// time under its title; a dashboard card's reads none, since the heading
// keeps the time its first rows were asked for.
#[test]
fn a_drill_reads_the_clock_only_for_a_card_that_says_when() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READ: AtomicUsize = AtomicUsize::new(0);
    fn clock() -> String {
        READ.fetch_add(1, Ordering::SeqCst);
        "10:02".to_string()
    }
    let read = || READ.load(Ordering::SeqCst);
    let with = |keys: &str| BY_MONTH.replacen(r#"{"v":1,"#, &format!(r#"{{{keys},"v":1,"#), 1);
    let said = "2026-08-01 by week · Omni topic orders · asked at 10:02";
    let unsaid = "2026-08-01 by week";
    let headed = with(r#""dashboard":{"title":"Orders this year"}"#);
    let cases = [
        (BY_MONTH.to_string(), 1, said),
        // Under a heading, alone or beside another card, and beside
        // another card under none.
        (headed, 0, unsaid),
        (board(BY_MONTH, BARS, None), 0, unsaid),
        (with(&format!(r#""row":[{BARS}]"#)), 0, unsaid),
    ];
    for (json, reads, subtitle) in cases {
        let server = ReplayServer::start("replay-key", recorded());
        let client = Arc::new(OmniClient::new(server.config()));
        let (tty, gate) = (Screen::default(), Gate::new());
        let rows = rows_at(&client, &gate);
        let rows: &Rows<'_> = &rows;
        let (size, link) = ((40, 120), no_server());
        with_app_asking(&json, size, &link, &tty, &omni(&client), rows, |app| {
            app.clock = &clock;
            let before = read();
            let screen = first_line(app, &tty);
            let august = mark(app, "2026-08-01");
            let d = Event::Key(Key::Char('d'));
            let screen = act(app, &tty, &screen, &[move_to(august.0, august.1), d]);
            assert!(screen.contains("asking Omni"), "{screen}");
            gate.open();
            assert!(settle(app).unwrap());
            let Content::Dashboard { state, .. } = &app.content else {
                panic!("a dashboard");
            };
            let levels: Vec<_> = state.drills.values().flatten().collect();
            assert_eq!(levels.len(), 1, "{:?}", lines_written(&tty));
            assert_eq!(levels[0].intent.subtitle.as_deref(), Some(subtitle));
            assert_eq!(read() - before, reads, "{subtitle}");
        });
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
    }
}
