//! A session's pane end to end but for the terminal: a fake terminal command
//! records what it was asked, and a thread plays the pane on the line the
//! command names.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tiles_mcp::card::Asks;
use tiles_mcp::server::Panes as _;

use super::super::link::Guest;
use super::super::open::Cmd;
use super::super::session::Sessions as _;
use super::super::wire::{Ask, Pick, Report, Say, What};
use super::{Agent, Omni, by_hand, run, split, start};

const ID: &str = "a1b2c3";

/// What a card whose rows the model sent asks.
const ROWS: Asks = Asks {
    omni: false,
    warehouse: false,
};

fn herdr(k: &str) -> Option<String> {
    match k {
        "TERM_PROGRAM" => Some("herdr".into()),
        "HERDR_PANE_ID" => Some("w1:p1".into()),
        _ => None,
    }
}

/// What herdr says as it splits that pane; `None` for the command that runs
/// the pane in the split.
fn sits(cmd: &Cmd) -> Option<String> {
    (cmd.args[1] == "split").then(|| r#"{"result":{"pane":{"pane_id":"w1:p2"}}}"#.into())
}

fn vscode(k: &str) -> Option<String> {
    (k == "TERM_PROGRAM").then(|| "vscode".into())
}

fn tiles() -> PathBuf {
    "/opt/tiles".into()
}

/// The card and the line in the command a terminal was asked to run.
fn named(line: &str) -> (String, String) {
    let words: Vec<&str> = line.split(' ').collect();
    let [.., "pane", card, "--agent", address] = words[..] else {
        panic!("{line}");
    };
    (card.to_string(), address.to_string())
}

/// The pane's end of the line in the command a terminal was asked to run.
fn guest(cmd: &Cmd) -> Guest {
    let (card, address) = named(cmd.args.last().unwrap());
    Guest::open(&address, &card).unwrap()
}

/// How long a pane a test plays is busy: past what it is asked within.
const FREE: Duration = Duration::from_millis(1300);

/// Set by the one test that plays a [`Takes::Drills`] pane once the server
/// has said that pane is loading its next card, which it draws only then.
static DRAW: AtomicBool = AtomicBool::new(false);

/// What a pane a test plays does with another card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    /// Shows it.
    Shows,
    /// Reads that it should, and shows it only after a while.
    Slowly,
    /// The same, and the user picks much on it at once.
    Fills,
    /// The same, and refuses the next.
    Once,
    /// The same, and shows the next at once.
    First,
    /// Reads that it should, shows it only once [`DRAW`] is set, and never
    /// answers the next question of its picks: the server's waits for both
    /// end unheard however late its clock runs, and the question after that
    /// is answered.
    Drills,
    /// Reads that it should, refuses it only after a while, and shows the
    /// next.
    Fails,
    /// Reads that it should, and does nothing more.
    Stuck,
    /// Reads that it should only once it is free, and shows it.
    Lags,
    /// Answers nothing until it is free, and then everything.
    Busy,
    /// Reads that it should, and ends as the user asked.
    Quits,
    /// Keeps the one it has, for the card's own reason.
    Refuses,
    /// Keeps it, for a reason of the pane's own.
    Cannot,
    /// Nothing, as one that waits for rows.
    Nothing,
    /// Reads that it should, and is gone.
    Dies,
    /// Nothing, and its first frame comes a while after it starts.
    Late,
}

/// A pane run by `line` that answers until it is told to close, and hands
/// back what it was asked.
fn pane(line: &str, report: Report) -> std::thread::JoinHandle<Vec<Ask>> {
    pane_that(line, report, Takes::Nothing, std::process::id())
}

/// The same, which does with another card as `takes` says and is process
/// `pid`.
#[allow(clippy::too_many_lines)] // One pane played whole: every question it can be asked.
fn pane_that(
    line: &str,
    mut report: Report,
    mut takes: Takes,
    pid: u32,
) -> std::thread::JoinHandle<Vec<Ask>> {
    let (mut card, address) = named(line);
    std::thread::spawn(move || {
        let mut guest = if pid == std::process::id() {
            Guest::open(&address, &card).unwrap()
        } else {
            Guest::open_as(&address, &card, pid).unwrap()
        };
        if takes == Takes::Late {
            std::thread::sleep(Duration::from_millis(300));
        }
        guest.say(&Say::Ready);
        let start = Instant::now();
        let mut asks = Vec::new();
        let mut before = None;
        let mut free = Duration::ZERO;
        while start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(std::mem::take(&mut free));
            let heard = guest.read();
            for ask in heard.said {
                asks.push(ask.clone());
                if takes == Takes::Busy {
                    takes = Takes::Shows;
                    std::thread::sleep(FREE);
                }
                match ask {
                    Ask::Omni(_) | Ask::Split { .. } => {}
                    Ask::State { n, .. } => {
                        if takes == Takes::Drills && before.is_some() {
                            takes = Takes::Shows;
                            continue;
                        }
                        // A late answer to an earlier question comes first.
                        guest.say(&Say::State {
                            n: n.wrapping_sub(1),
                            card: card.clone(),
                            report: Report::default(),
                        });
                        // And one about a card that is not shown.
                        guest.say(&Say::State {
                            n,
                            card: "000000".into(),
                            report: Report {
                                title: "Another".into(),
                                ..focus()
                            },
                        });
                        // Apart, so it is read before the answer is there.
                        std::thread::sleep(Duration::from_millis(100));
                        if let Some((card, report)) = before.clone() {
                            guest.say(&Say::Before { n, card, report });
                        }
                        guest.say(&Say::State {
                            n,
                            card: card.clone(),
                            report: report.clone(),
                        });
                    }
                    Ask::Show { n, card: next } => match takes {
                        Takes::Shows
                        | Takes::Slowly
                        | Takes::Fills
                        | Takes::Once
                        | Takes::First
                        | Takes::Drills
                        | Takes::Lags => {
                            if takes == Takes::Lags {
                                std::thread::sleep(FREE);
                            }
                            guest.say(&Say::Taken { n });
                            // Neither of these is about this question.
                            guest.say(&Say::Kept {
                                n: n - 1,
                                why: "late".into(),
                                elsewhere: false,
                            });
                            guest.say(&Say::Shown { n: n + 1 });
                            if takes == Takes::Drills {
                                while !DRAW.load(Ordering::SeqCst)
                                    && start.elapsed() < Duration::from_secs(20)
                                {
                                    std::thread::sleep(Duration::from_millis(5));
                                }
                            } else if !matches!(takes, Takes::Shows | Takes::Lags) {
                                std::thread::sleep(super::READY_WAIT + Duration::from_millis(300));
                            }
                            match takes {
                                Takes::Once => takes = Takes::Refuses,
                                Takes::First => takes = Takes::Shows,
                                _ => {}
                            }
                            // Of a card nothing was picked on, as the pane.
                            let was = std::mem::replace(
                                &mut report,
                                if takes == Takes::Fills {
                                    long()
                                } else {
                                    Report::default()
                                },
                            );
                            let card = std::mem::replace(&mut card, next);
                            before = (!was.picks.is_empty()).then_some((card, was));
                            guest.say(&Say::Shown { n });
                        }
                        Takes::Fails => {
                            guest.say(&Say::Taken { n });
                            std::thread::sleep(super::READY_WAIT + Duration::from_millis(300));
                            guest.say(&Say::Kept {
                                n,
                                why: "no room".into(),
                                elsewhere: false,
                            });
                            takes = Takes::Shows;
                        }
                        Takes::Stuck => {
                            guest.say(&Say::Taken { n });
                            free = super::READY_WAIT * 2 + Duration::from_secs(3);
                        }
                        Takes::Quits => {
                            guest.say(&Say::Taken { n });
                            guest.say(&Say::Closed);
                            return asks;
                        }
                        Takes::Refuses | Takes::Cannot => {
                            guest.say(&Say::Taken { n });
                            guest.say(&Say::Kept {
                                n,
                                why: "no card\x1b[2J d4e5f6".into(),
                                elsewhere: takes == Takes::Cannot,
                            });
                        }
                        Takes::Nothing | Takes::Busy | Takes::Late => {}
                        Takes::Dies => {
                            guest.say(&Say::Taken { n });
                            let _ = std::process::Command::new("kill")
                                .args(["-9", &pid.to_string()])
                                .status();
                        }
                    },
                    Ask::Close => {
                        guest.say(&Say::Closed);
                        return asks;
                    }
                }
            }
            if heard.gone {
                return asks;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        asks
    })
}

/// Whether a read says the pane is not there to be read yet: it has not
/// started, it is loading, or it did not answer in time.
fn waits(said: &str) -> bool {
    ["has not started", "loading", "is busy, perhaps"]
        .iter()
        .any(|w| said.contains(w))
}

/// How long a test waits for a pane it plays to start, load and be free.
const SETTLE: Duration = Duration::from_secs(10);

/// What the pane says once it has started, has loaded and is free; a test
/// fails if it is not by [`SETTLE`]. A read waits for nothing: one made
/// between a pane's hello and its first frame says the pane is still
/// loading, and one the pane is slow to answer says it is busy, so a test
/// asks again past all three.
fn settled(
    agent: &Agent<'_>,
    card: Option<&str>,
    shared: &[String],
) -> (String, Option<serde_json::Value>) {
    let start = Instant::now();
    loop {
        let read = agent.state(card, shared).unwrap();
        if !waits(&read.0) {
            return read;
        }
        assert!(
            start.elapsed() < SETTLE,
            "the pane had not started, loaded and answered after {SETTLE:?}; it last said: {}",
            read.0
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn focus() -> Report {
    Report {
        title: "Orders".into(),
        cards: 1,
        picks: vec![Pick {
            what: What::Focus {
                column: "region".into(),
            },
            card: 1,
            title: "Orders".into(),
            rows: vec![2],
            labels: Vec::new(),
            labels_cut: false,
        }],
        ..Report::default()
    }
}

/// Picks whose words alone are longer than a tool's result may be.
fn long() -> Report {
    let hidden = |i: usize| Pick {
        what: What::Hidden {
            column: "region".into(),
            series: 1,
        },
        card: i + 1,
        title: format!("Orders by region and by the week they were placed in, card {i}"),
        rows: Vec::new(),
        labels: Vec::new(),
        labels_cut: false,
    };
    Report {
        title: "Orders".into(),
        cards: 120,
        picks: (0..120).map(hidden).collect(),
        ..Report::default()
    }
}

#[test]
fn a_pane_is_opened_read_and_replaced() {
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        panes
            .borrow_mut()
            .push(pane(cmd.args.last().unwrap(), focus()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, in a split to the right in herdr."
    );
    let shared = vec!["Omni".to_string()];
    let said = agent.state(None, &shared).unwrap().0;
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, \"Orders\" (1 card). The user picked:\n\
         - card 1 \"Orders\": highlighted a value by region, row 2 of its data.rows, from 1"
    );
    // Inbox 001: read by its card id, the same with the picks as JSON;
    // another card's is refused unasked.
    let (said, json) = agent.state(Some(ID), &shared).unwrap();
    assert!(
        said.starts_with("The pane is open on card a1b2c3"),
        "{said}"
    );
    assert_eq!(
        json.unwrap().to_string(),
        "{\"a1b2c3\":{\"cards\":1,\"drill\":[],\"hidden\":[],\"highlight\":{\"card\":1,\
         \"column\":\"region\",\"labels\":[],\"rows\":[2],\"title\":\"Orders\"},\"sort\":[],\"title\":\
         \"Orders\"}}"
    );
    assert_eq!(
        agent.state(Some("d4e5f6"), &shared),
        Err("the pane shows card a1b2c3, not card d4e5f6".into())
    );
    // The session's end reaches the pane, which stays open.
    drop(agent);
    let asks = panes.borrow_mut().remove(0).join().unwrap();
    assert_eq!(
        asks,
        [
            Ask::State {
                n: 1,
                shared: shared.clone()
            },
            Ask::State { n: 2, shared }
        ]
    );
}

// ADR-073: a report too long for the line is trimmed, its labels first, and
// the answer says how many picks were left out, in words and in its JSON.
#[test]
fn a_report_too_long_for_the_line_says_how_many_picks_it_left_out() {
    // A 400-pick report can take the pane past the 1 s it has to answer on a
    // loaded runner, so this test gives it 5 s; no answer still fails it.
    super::TEST_ANSWER_WAIT.set(Some(Duration::from_secs(5)));
    let hidden = |i: usize| Pick {
        what: What::Hidden {
            column: "region".into(),
            series: 2,
        },
        card: i + 1,
        title: format!("Orders by region, card {i}"),
        rows: Vec::new(),
        labels: vec!["é".repeat(200); 2],
        labels_cut: false,
    };
    let big = Report {
        title: "Orders".into(),
        cards: 400,
        picks: (0..400).map(hidden).collect(),
        ..Report::default()
    };
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        panes
            .borrow_mut()
            .push(pane(cmd.args.last().unwrap(), big.clone()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    let (said, json) = settled(&agent, Some(ID), &["Omni".to_string()]);
    let card = &json.unwrap()[ID];
    let shown = card["hidden"].as_array().unwrap();
    let left_out = usize::try_from(card["left_out"].as_u64().unwrap()).unwrap();
    assert!(!shown.is_empty() && left_out > 0, "{card}");
    assert_eq!(shown.len() + left_out, 400);
    assert!(shown.iter().all(|h| h["labels"] == serde_json::json!([])));
    assert_eq!(card["labels_left_out"], serde_json::json!(true));
    assert!(
        said.ends_with(&format!(
            "\nLabels the user shared were left out: the report was too long.\n\
             {left_out} picks were left out: the report was too long."
        )),
        "{said}"
    );
    assert!(
        !said.contains("The labels stayed on this machine"),
        "{said}"
    );
    drop(agent);
    panes.borrow_mut().remove(0).join().unwrap();
}

/// What a pane answers when asked once for card `ID`, which shows `report`.
fn read_once(report: &Report) -> (String, serde_json::Value) {
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        panes
            .borrow_mut()
            .push(pane(cmd.args.last().unwrap(), report.clone()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    let (said, json) = settled(&agent, Some(ID), &["Omni".to_string()]);
    drop(agent);
    panes.borrow_mut().remove(0).join().unwrap();
    (said, json.unwrap()[ID].clone())
}

// ADR-073: in a trimmed report that mixes a card from an origin the user
// shared with one from an origin they did not opt in to, the shared labels
// cut for size are named once, and the held-back labels still stayed.
#[test]
fn a_trimmed_report_names_shared_labels_cut_and_still_holds_back_the_rest() {
    // A 400-pick report can take the pane past the 1 s it has to answer on a
    // loaded runner, so this test gives it 5 s; no answer still fails it.
    super::TEST_ANSWER_WAIT.set(Some(Duration::from_secs(5)));
    let hidden = |i: usize| Pick {
        what: What::Hidden {
            column: "region".into(),
            series: 2,
        },
        card: i % 2 + 1,
        title: format!("Orders by region, pick {i}"),
        rows: Vec::new(),
        labels: if i.is_multiple_of(2) {
            vec!["é".repeat(200); 2]
        } else {
            Vec::new()
        },
        labels_cut: false,
    };
    let big = Report {
        title: "Orders".into(),
        cards: 2,
        picks: (0..400).map(hidden).collect(),
        ..Report::default()
    };
    let (said, card) = read_once(&big);
    let shown = card["hidden"].as_array().unwrap();
    let left_out = usize::try_from(card["left_out"].as_u64().unwrap()).unwrap();
    assert_eq!(shown.len() + left_out, 400);
    assert!(shown.iter().any(|h| h["card"] == 1) && shown.iter().any(|h| h["card"] == 2));
    assert_eq!(card["labels_left_out"], serde_json::json!(true));
    assert!(
        said.ends_with(&format!(
            "\nThe labels stayed on this machine; the user can tell you which one it is.\n\
             Labels the user shared were left out: the report was too long.\n\
             {left_out} picks were left out: the report was too long."
        )),
        "{said}"
    );
}

// ADR-073: a report that fits once its shared labels are cut leaves no pick
// out, and says the labels were left out, in words and in its JSON.
#[test]
fn a_report_that_fits_once_its_shared_labels_are_cut_says_so() {
    let hidden = |i: usize| Pick {
        what: What::Hidden {
            column: "region".into(),
            series: 2,
        },
        card: i + 1,
        title: format!("Orders by region, card {i}"),
        rows: Vec::new(),
        labels: vec!["é".repeat(200); 50],
        labels_cut: false,
    };
    let labelled = Report {
        title: "Orders".into(),
        cards: 3,
        picks: (0..3).map(hidden).collect(),
        ..Report::default()
    };
    let (said, card) = read_once(&labelled);
    let shown = card["hidden"].as_array().unwrap();
    assert_eq!(shown.len(), 3);
    assert!(shown.iter().all(|h| h["labels"] == serde_json::json!([])));
    assert_eq!(card["labels_left_out"], serde_json::json!(true));
    assert!(card.get("left_out").is_none(), "{card}");
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, \"Orders\" (3 cards). The user picked:\n\
         - card 1 \"Orders by region, card 0\": hid 2 series of region\n\
         - card 2 \"Orders by region, card 1\": hid 2 series of region\n\
         - card 3 \"Orders by region, card 2\": hid 2 series of region\n\
         Labels the user shared were left out: the report was too long."
    );
}

/// An agent in herdr whose panes do with another card as each of `takes`
/// says, in turn; what opened one is counted.
fn in_herdr(
    takes: &[Takes],
    pid: u32,
    f: impl FnOnce(&Agent<'_>, &RefCell<Vec<std::thread::JoinHandle<Vec<Ask>>>>),
) {
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let mut panes = panes.borrow_mut();
        let (takes, pid) = match takes.get(panes.len()) {
            Some(takes) => (*takes, pid),
            None => (Takes::Nothing, std::process::id()),
        };
        panes.push(pane_that(cmd.args.last().unwrap(), focus(), takes, pid));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    f(&agent, &panes);
}

const OLD_PICKS: &str = "On card a1b2c3, \"Orders\" (1 card), shown before it, the user picked:\n\
                         - card 1 \"Orders\": highlighted a value by region, row 2 of its data.rows, \
                         from 1";

#[test]
fn the_open_pane_takes_another_card_and_its_old_picks_are_told_once_as_the_old_cards() {
    in_herdr(&[Takes::Shows], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let shared = vec!["Omni".to_string()];
        let said = agent.open("d4e5f6", ROWS, &shared).unwrap();
        assert_eq!(
            said,
            format!("The pane now shows card d4e5f6, in place of card a1b2c3.\n{OLD_PICKS}")
        );
        assert_eq!(panes.borrow().len(), 1, "one split, by the first card");
        let said = agent.state(None, &[]).unwrap().0;
        assert_eq!(
            said,
            "The pane is open on card d4e5f6, \"\" (0 cards). The user has picked nothing."
        );
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            "The pane now shows card d4e5f6 again, with nothing picked."
        );
        let asked = panes.borrow_mut().remove(0);
        assert!(!asked.is_finished());
    });
}

// ADR-213: a new session of Pi's reads no pane, by card or not, and nothing
// picked on the one the session before it opened; its first card takes that
// pane's split, whose answer tells nothing picked before, and the card before
// is none of its.
#[test]
fn a_new_session_reads_no_pane_and_its_first_card_takes_the_split_of_the_one_before() {
    in_herdr(&[Takes::Shows], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let said = agent.state(None, &[]).unwrap().0;
        assert!(said.contains("highlighted a value by region"), "{said}");
        agent.forget();
        let none = "This session has opened no pane; pane_open opens one.".to_string();
        for card in [None, Some(ID), Some("d4e5f6")] {
            assert_eq!(agent.state(card, &[]), Ok((none.clone(), None)));
        }
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(said, "The pane now shows card d4e5f6.");
        assert_eq!(panes.borrow().len(), 1, "one split, by the first session");
        let said = agent.state(None, &[]).unwrap().0;
        assert_eq!(
            said,
            "The pane is open on card d4e5f6, \"\" (0 cards). The user has picked nothing."
        );
        assert_eq!(
            agent.state(Some(ID), &[]),
            Err("the pane shows card d4e5f6, not card a1b2c3".into())
        );
        let asked = panes.borrow_mut().remove(0);
        assert!(!asked.is_finished());
    });
}

// ADR-213: a card a new session opened that the pane of the session before
// took and then could not show is told to the new session, by that card
// alone, with why.
#[test]
fn a_new_sessions_card_the_pane_could_not_show_is_told_by_that_card_alone() {
    in_herdr(&[Takes::Fails], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.forget();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(said, "The pane is loading card d4e5f6.");
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            agent.state(None, &[]),
            Ok(("Card d4e5f6 could not be shown: no room".into(), None))
        );
        assert_eq!(
            agent.state(None, &[]),
            Ok((
                "This session has opened no pane; pane_open opens one.".into(),
                None
            ))
        );
    });
}

// ADR-213: a card the session before asked for, which the pane could not
// show only after a new session began, is never told to the new one.
#[test]
fn a_card_the_session_before_asked_for_is_not_told_to_the_next() {
    in_herdr(&[Takes::Fails], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(
            said.starts_with("The pane is loading card d4e5f6"),
            "{said}"
        );
        agent.forget();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            agent.state(None, &[]),
            Ok((
                "This session has opened no pane; pane_open opens one.".into(),
                None
            ))
        );
        let said = agent.open("c0ffee", ROWS, &[]).unwrap();
        assert_eq!(said, "The pane now shows card c0ffee.");
        let said = agent.state(None, &[]).unwrap().0;
        assert!(!said.contains("d4e5f6") && !said.contains(ID), "{said}");
        assert_eq!(panes.borrow().len(), 1);
    });
}

// ADR-213: a new session whose first card the pane of the session before
// cannot take is told of the new split and that pane by no card of the
// session before, whether that pane went or is busy.
#[test]
fn a_new_session_is_told_of_the_pane_before_it_by_no_card() {
    in_herdr(&[Takes::Nothing], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.forget();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]).unwrap(),
            "The open pane could not take card d4e5f6: it did not answer. The pane is open on \
             card d4e5f6, in a split to the right in herdr. The pane before was closed."
        );
    });
    let held = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let g = guest(cmd);
        g.say(&Say::Ready);
        held.borrow_mut().push(g);
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    agent.forget();
    let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
    assert!(
        said.ends_with(
            "in herdr. But the pane before is busy and will close by itself once it is free."
        ),
        "{said}"
    );
    assert_eq!(
        agent.open("0a0b0c", ROWS, &[]),
        Err(
            "the pane before is busy and will close by itself once it is free; try again then"
                .into()
        )
    );
}

/// A herdr session whose first pane keeps its card for a reason of its own,
/// and whose later ones start and never draw.
fn never_drawn(f: impl FnOnce(&Agent<'_>)) {
    let held = RefCell::new(Vec::new());
    let quiet = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        held.borrow_mut().push(guest(cmd));
        Ok(String::new())
    };
    then(quiet, |agent, _| f(agent));
}

// ADR-213: where the pane of the session before is still there beside a new
// one that has not drawn, a new session is told of it by no card of the
// session before.
#[test]
fn a_pane_of_the_session_before_that_stays_open_is_named_by_no_card() {
    never_drawn(|agent| {
        agent.forget();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(
            said.ends_with("\n\nThe pane before stays open until that one starts."),
            "{said}"
        );
        assert!(!said.contains(ID), "{said}");
        assert_eq!(
            agent.open("c0ffee", ROWS, &[]),
            Err(
                "the pane is still loading card d4e5f6, and the one before stays open until it \
                 is drawn; try again in a moment"
                    .into()
            )
        );
    });
    never_drawn(|agent| {
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        agent.forget();
        assert_eq!(
            agent.open("c0ffee", ROWS, &[]),
            Err(
                "the pane is still loading, and the one before stays open until it is drawn; try \
                 again in a moment"
                    .into()
            )
        );
    });
}

// ADR-213: a pane of the session before that cannot take a new session's
// card, where no new one opens either, is named by no card of that session.
#[test]
fn a_pane_of_the_session_before_that_stays_is_named_by_no_card() {
    let fails = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        guest(cmd).say(&Say::Failed {
            why: "no Omni login".into(),
        });
        Ok(String::new())
    };
    then(fails, |agent, _| {
        agent.forget();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]),
            Err(
                "the open pane could not take card d4e5f6 (no card[2J d4e5f6), nor could a new \
                 one (the pane closed: no Omni login); the pane before stays open"
                    .into()
            )
        );
    });
}

// ADR-213: a card the session before had the pane load is named to no new
// session, which waits for it as for any.
#[test]
fn a_card_the_session_before_had_loading_is_named_to_no_new_session() {
    in_herdr(&[Takes::Stuck], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        agent.forget();
        assert_eq!(
            agent.open("c0ffee", ROWS, &[]),
            Err("the pane is still loading; try again in a moment".into())
        );
    });
}

/// The JSON the first test reads of card a1b2c3 with [`focus`] picked.
const OLD_JSON: &str = "{\"a1b2c3\":{\"cards\":1,\"drill\":[],\"hidden\":[],\"highlight\":{\
                        \"card\":1,\"column\":\"region\",\"labels\":[],\"rows\":[2],\
                        \"title\":\"Orders\"},\"sort\":[],\"title\":\"Orders\"}}";

// ADR-073: the state reads the card the pane shows, or showed just before.
#[test]
fn the_card_the_pane_showed_before_another_is_read_by_its_id_with_its_json() {
    in_herdr(&[Takes::Shows], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        let (said, json) = agent.state(Some(ID), &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "{OLD_PICKS}\nThe pane is open on card d4e5f6, \"\" (0 cards). The user has \
                 picked nothing."
            )
        );
        assert_eq!(json.unwrap().to_string(), OLD_JSON);
        assert_eq!(
            agent.state(Some("000000"), &[]),
            Err("the pane shows card d4e5f6, not card 000000".into())
        );
        let said = agent.state(None, &[]).unwrap().0;
        assert!(!said.contains("a1b2c3"), "told once unasked: {said}");
        drop(agent.open.take());
        panes.borrow_mut().remove(0).join().unwrap();
    });
}

#[test]
fn a_card_that_cannot_be_shown_leaves_the_old_one_and_says_why() {
    in_herdr(&[Takes::Refuses], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]),
            Err(
                "card d4e5f6 could not be shown, so the pane stays on card a1b2c3: no card[2J \
                 d4e5f6"
                    .into()
            )
        );
        assert_eq!(panes.borrow().len(), 1);
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.starts_with(
                "The pane is open on card a1b2c3, \"Orders\" (1 card). The user picked"
            ),
            "{said}"
        );
    });
}

#[test]
fn a_card_that_takes_long_is_said_to_load_while_the_old_one_stays() {
    in_herdr(&[Takes::Slowly], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]).unwrap(),
            "The pane is loading card d4e5f6, and shows card a1b2c3 until it is drawn."
        );
        let start = Instant::now();
        let said = loop {
            let said = agent.state(None, &[]).unwrap().0;
            if !waits(&said) {
                break said;
            }
            assert!(
                start.elapsed() < SETTLE,
                "the pane had not shown card d4e5f6 after {SETTLE:?}; it last said: {said}"
            );
            // A pane late with an answer is busy; one that loads says so
            // in these words.
            if said.contains("loading") {
                assert_eq!(
                    said,
                    "The pane is loading card d4e5f6, and shows card a1b2c3 until it is drawn; \
                     ask again in a moment."
                );
            }
        };
        assert!(
            said.starts_with(OLD_PICKS)
                && said.ends_with(
                    "The pane is open on card d4e5f6, \"\" (0 cards). The user has \
                                   picked nothing."
                ),
            "{said}"
        );
        assert_eq!(panes.borrow().len(), 1);
    });
}

// The picks on the card before are told once, and the words of the card the
// pane shows are said again on every read: where a read is too long for a
// tool's result, which ends where it is cut, the picks on the card before
// come first, so the cut is never in them.
#[test]
fn picks_told_once_come_before_the_words_of_a_long_shown_card() {
    in_herdr(&[Takes::Fills], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        let said = settled(agent, None, &[]).0;
        let shown = said
            .find("The pane is open on card d4e5f6")
            .unwrap_or_else(|| panic!("{said}"));
        assert!(said[shown..].chars().count() > 8000, "{said}");
        assert_eq!(said.find(OLD_PICKS), Some(0), "{said}");
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            !said.contains("a1b2c3") && said.contains("card 120"),
            "told once: {said}"
        );
    });
}

/// The longest result text, and what ends one cut to fit (`tiles_mcp`'s pane
/// tools).
const LIMIT: usize = 8000;
const CUT: &str = "\n(The rest was cut: the answer was too long.)";
/// What ends what is told once where more of it waits for the next read.
const MORE: &str = "\n(The rest comes with the next pane_state.)";

// Picks told once that are longer than a tool's result are never cut: what
// does not fit is told by the next read, under the card it was picked on,
// and the words say the next read tells it. The words of the card the pane
// shows follow each time.
#[test]
fn picks_told_once_longer_than_a_result_are_told_whole_over_reads_under_their_card() {
    let read = |agent: &Agent<'_>| settled(agent, None, &[]).0;
    in_herdr(&[Takes::Fills], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(read(agent).starts_with(OLD_PICKS));
        agent.open("c0ffee", ROWS, &[]).unwrap();
        let mut said = read(agent);
        let mut told = String::new();
        for _ in 0..10 {
            let (owed, shown) = said
                .split_once("\nThe pane is open on card c0ffee")
                .unwrap_or_else(|| panic!("{said}"));
            assert!(!shown.contains("d4e5f6"), "{said}");
            assert!(owed.starts_with("On card d4e5f6"), "{owed}");
            assert!(
                owed.chars().count() <= LIMIT - CUT.chars().count(),
                "{owed}"
            );
            let rest = owed.strip_suffix(MORE);
            told.push_str(rest.unwrap_or(owed));
            told.push('\n');
            if rest.is_none() {
                break;
            }
            said = agent.state(None, &[]).unwrap().0;
        }
        for card in 1..=120 {
            let line = format!("\n- card {card} \"Orders by region and by the week");
            assert_eq!(told.matches(&line).count(), 1, "card {card}: {told}");
        }
        let after = agent.state(None, &[]).unwrap().0;
        assert!(!after.contains("d4e5f6"), "{after}");
    });
}

// What is owed and fits is told whole, with no word of a cut, also where
// nothing comes after it.
#[test]
fn owed_that_fits_is_told_whole_with_nothing_after_it() {
    let run = |_: &Cmd| Ok(String::new());
    let agent = Agent::new(&herdr, &run, tiles(), None);
    let first = "The pane now shows card c0ffee, in place of card a1b2c3.";
    let note = "Card d4e5f6 could not be shown: no room.";
    let whole = format!("{first}\n{note}");
    agent.owed.borrow_mut().push(note.into());
    assert_eq!(agent.with_owed(first, "", whole.chars().count()), whole);
    assert!(agent.owed.borrow().is_empty());
}

// A pick line longer than a result's room is told in pieces, one each read,
// each under the line naming its card and before the words of the card the
// pane shows.
#[test]
fn a_line_owed_longer_than_the_room_is_told_in_pieces_under_its_card() {
    let run = |_: &Cmd| Ok(String::new());
    let agent = Agent::new(&herdr, &run, tiles(), None);
    let head = "On card d4e5f6, \"Orders\" (1 card), shown before it, the user picked:";
    let line = format!(
        "- card 1 \"Orders\": hid 60 series of region, {}",
        "Germany, ".repeat(60)
    );
    agent.owed.borrow_mut().push(format!("{head}\n{line}"));
    let shown = "The pane is open on card c0ffee, \"\" (0 cards). The user has picked nothing.";
    let room = 400;
    let mut told = String::new();
    for _ in 0..10 {
        let said = agent.with_owed("", shown, room);
        assert!(said.chars().count() <= room, "{said}");
        let owed = said
            .strip_suffix(&format!("\n{shown}"))
            .and_then(|owed| owed.strip_prefix(&format!("{head}\n")))
            .unwrap_or_else(|| panic!("{said}"));
        let rest = owed.strip_suffix(MORE);
        told.push_str(rest.unwrap_or(owed));
        if rest.is_none() {
            break;
        }
    }
    assert_eq!(told, line);
    assert!(agent.owed.borrow().is_empty());
}

// Where the line naming a part's card and a character of the line after it
// do not fit, nothing of the part is told and nothing is lost: it is held as
// it came, and an answer with room tells it whole under its card.
#[test]
fn a_part_whose_card_line_does_not_fit_is_held_whole_and_told_with_room() {
    let run = |_: &Cmd| Ok(String::new());
    let agent = Agent::new(&herdr, &run, tiles(), None);
    let head = "On card d4e5f6, \"Orders\" (1 card), shown before it, the user picked:";
    let part = format!("{head}\n- card 1 \"Orders\": hid 2 series of region, Germany, France");
    let shown = "The pane is open on card c0ffee, \"\" (0 cards). The user has picked nothing.";
    let size = head.chars().count();
    for budget in [0, 5, size - 1, size + 2] {
        let (told, kept) = split(vec![part.clone()], budget);
        assert!(told.is_empty(), "budget {budget}: {told:?}");
        assert_eq!(kept, [part.as_str()], "budget {budget}");
        *agent.owed.borrow_mut() = kept;
        assert_eq!(
            agent.with_owed("", shown, LIMIT),
            format!("{part}\n{shown}")
        );
        assert!(agent.owed.borrow().is_empty());
    }
    let (told, kept) = split(vec![part.clone()], size + 3);
    assert_eq!(told, [format!("{head}\n-")]);
    assert_eq!(kept, [format!("{head}\n{}", &part[size + 2..])]);
}

#[test]
fn picks_not_yet_told_stay_to_be_told_where_the_next_card_does_not_come() {
    in_herdr(&[Takes::Once], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let refused = agent.open("c0ffee", ROWS, &[]).unwrap_err();
        assert!(refused.contains("stays on card d4e5f6"), "{refused}");
        let said = agent.state(None, &[]).unwrap().0;
        assert!(said.starts_with(OLD_PICKS), "{said}");
        assert_eq!(panes.borrow().len(), 1);
    });
}

#[test]
fn a_pane_that_does_not_answer_is_closed_once_the_new_one_is_up() {
    in_herdr(&[Takes::Nothing], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let start = Instant::now();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]).unwrap(),
            "The open pane could not take card d4e5f6: it did not answer. The pane is open on \
             card d4e5f6, in a split to the right in herdr. The pane on card a1b2c3 was closed.\n\
             On card a1b2c3, \"Orders\" (1 card), shown before it, the user picked:\n\
             - card 1 \"Orders\": highlighted a value by region, row 2 of its data.rows, from 1"
        );
        assert!(start.elapsed() < super::ANSWER_WAIT + Duration::from_secs(2));
        let state = |n| Ask::State {
            n,
            shared: Vec::new(),
        };
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert_eq!(
            asks,
            [
                state(1),
                Ask::Show {
                    n: 2,
                    card: "d4e5f6".into()
                },
                state(3),
                Ask::Close
            ]
        );
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.contains("card d4e5f6") && !said.contains("a1b2c3"),
            "{said}"
        );
    });
}

// The user asked for that card, so a pane that cannot take it does not stand
// in its way, and its picks go to the agent before it does.
#[test]
fn a_card_the_open_pane_cannot_show_is_opened_in_a_new_one_first() {
    in_herdr(&[Takes::Cannot], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "The open pane could not take card d4e5f6: no card[2J d4e5f6. The pane is open \
                 on card d4e5f6, in a split to the right in herdr. The pane on card a1b2c3 was \
                 closed.\n{OLD_PICKS}"
            )
        );
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert_eq!(asks.last(), Some(&Ask::Close));
        assert!(agent.state(None, &[]).unwrap().0.contains("card d4e5f6"));
    });
}

/// A herdr session whose first split works, and what its later ones do: a
/// reply to the split, and the pane it starts, if any.
fn then(
    later: impl Fn(&Cmd) -> Result<String, String>,
    f: impl FnOnce(&Agent<'_>, std::thread::JoinHandle<Vec<Ask>>),
) {
    let first = RefCell::new(None);
    let opened = Cell::new(false);
    let start = |cmd: &Cmd| {
        if opened.get() {
            return later(cmd);
        }
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        opened.set(true);
        *first.borrow_mut() = Some(pane_that(
            cmd.args.last().unwrap(),
            focus(),
            Takes::Cannot,
            std::process::id(),
        ));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    let first = first.take().unwrap();
    f(&agent, first);
}

#[test]
fn a_new_pane_that_fails_too_leaves_the_old_one() {
    let fails = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        guest(cmd).say(&Say::Failed {
            why: "no Omni login".into(),
        });
        Ok(String::new())
    };
    then(fails, |agent, first| {
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]),
            Err(
                "the open pane could not take card d4e5f6 (no card[2J d4e5f6), nor could a new \
                 one (the pane closed: no Omni login); the pane stays on card a1b2c3"
                    .into()
            )
        );
        assert!(!first.is_finished());
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.starts_with("The pane is open on card a1b2c3"),
            "{said}"
        );
        // Asked again, it goes by what the pane said.
        assert!(agent.open("d4e5f6", ROWS, &[]).is_err());
        drop(agent.open.take());
        let asks = first.join().unwrap();
        let shows = |a: &&Ask| matches!(a, Ask::Show { .. });
        assert_eq!(asks.iter().filter(shows).count(), 1, "{asks:?}");
        assert!(!asks.contains(&Ask::Close));
    });
}

// Two cards asked for one after the other, the first still loading: the
// second waits for it, and neither the picks nor the reason of a card that did
// not come are lost.
#[test]
fn a_card_asked_for_while_another_loads_waits_for_it_and_loses_no_pick() {
    in_herdr(&[Takes::First], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let loading = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(loading.contains("is loading card d4e5f6"), "{loading}");
        let said = agent.open("c0ffee", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            format!("The pane now shows card c0ffee, in place of card d4e5f6.\n{OLD_PICKS}")
        );
        let said = agent.state(None, &[]).unwrap().0;
        assert_eq!(
            said,
            "The pane is open on card c0ffee, \"\" (0 cards). The user has picked nothing."
        );
        assert_eq!(panes.borrow().len(), 1);
    });
}

#[test]
fn a_card_refused_while_another_loads_leaves_the_one_that_came_and_the_picks_to_tell() {
    in_herdr(&[Takes::Once], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        let refused = agent.open("c0ffee", ROWS, &[]).unwrap_err();
        assert!(refused.contains("stays on card d4e5f6"), "{refused}");
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.starts_with(OLD_PICKS)
                && said.ends_with(
                    "The pane is open on card d4e5f6, \"\" (0 cards). The user has \
                                   picked nothing."
                ),
            "{said}"
        );
    });
}

#[test]
fn a_card_that_did_not_come_is_told_with_the_next_one() {
    in_herdr(&[Takes::Fails], std::process::id(), |agent, _| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        let said = agent.open("c0ffee", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "The pane now shows card c0ffee, in place of card a1b2c3.\nCard d4e5f6 could not \
                 be shown: no room.\n{OLD_PICKS}"
            )
        );
        let said = agent.state(None, &[]).unwrap().0;
        assert!(!said.contains("d4e5f6"), "{said}");
    });
}

#[test]
fn a_card_that_still_loads_is_not_overtaken() {
    in_herdr(&[Takes::Stuck], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("c0ffee", ROWS, &[]),
            Err("the pane is still loading card d4e5f6; try again in a moment".into())
        );
        assert_eq!(panes.borrow().len(), 1);
        drop(agent.open.take());
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert!(
            !asks
                .iter()
                .any(|a| matches!(a, Ask::Show { card, .. } if card == "c0ffee")),
            "{asks:?}"
        );
    });
}

// Not read, a pick would go with the card that goes next. The next card waits
// for the pane to draw the one it is loading, and the pane then leaves the
// question of its picks unanswered.
#[test]
fn picks_not_yet_told_are_not_risked_on_a_pane_that_does_not_answer() {
    in_herdr(&[Takes::Drills], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]).unwrap(),
            "The pane is loading card d4e5f6, and shows card a1b2c3 until it is drawn."
        );
        DRAW.store(true, Ordering::SeqCst);
        let said = agent.open("c0ffee", ROWS, &[]).unwrap();
        assert!(
            said.starts_with("The open pane could not take card c0ffee: it did not answer."),
            "{said}"
        );
        assert!(said.contains(OLD_PICKS), "{said}");
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert!(
            !asks
                .iter()
                .any(|a| matches!(a, Ask::Show { card, .. } if card == "c0ffee")),
            "{asks:?}"
        );
    });
}

#[test]
fn a_pane_closed_as_it_changes_leaves_what_was_read_of_its_picks() {
    in_herdr(&[Takes::Quits], std::process::id(), |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "The pane is open on card d4e5f6, in a split to the right in herdr.\n{OLD_PICKS}\n\
                 What they picked on it since could not be read; ask them."
            )
        );
        assert_eq!(panes.borrow().len(), 2);
    });
}

// ADR-203: the command stays a paragraph of its own, so picks told after it
// are never read as part of it.
#[test]
fn a_split_that_started_no_pane_gives_the_command_apart_from_picks_told_after_it() {
    let first = RefCell::new(None);
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let mut first = first.borrow_mut();
        if first.is_none() {
            *first = Some(pane_that(
                cmd.args.last().unwrap(),
                focus(),
                Takes::Quits,
                std::process::id(),
            ));
        }
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
    let parts: Vec<&str> = said.split("\n\n").collect();
    let [reason, line, after] = parts[..] else {
        panic!("{said}");
    };
    assert_eq!(
        reason,
        "herdr opened a split, and the pane in it has not started yet. If the user sees none, \
         ask them to run this command in a split, exactly as written:"
    );
    assert!(
        line.starts_with("/opt/tiles pane d4e5f6 --agent ") && !line.contains('\n'),
        "{said}"
    );
    assert_eq!(
        after,
        format!(
            "Once it runs, pane_state reads what they pick.\n{OLD_PICKS}\nWhat they picked on it \
             since could not be read; ask them."
        )
    );
    drop(agent);
    first.into_inner().unwrap().join().unwrap();
}

/// A herdr session whose first pane does with another card as `takes` says,
/// and whose next split takes a second.
fn slow_split(
    takes: Takes,
    f: impl FnOnce(&Agent<'_>, &RefCell<Vec<std::thread::JoinHandle<Vec<Ask>>>>),
) {
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let mut panes = panes.borrow_mut();
        let first = panes.is_empty();
        if !first {
            std::thread::sleep(Duration::from_secs(1));
        }
        let takes = if first { takes } else { Takes::Nothing };
        let line = cmd.args.last().unwrap();
        panes.push(pane_that(line, focus(), takes, std::process::id()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    f(&agent, &panes);
}

#[test]
fn a_pane_that_is_free_before_the_new_one_is_up_draws_nothing_and_its_picks_are_read() {
    slow_split(Takes::Busy, |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("d4e5f6", ROWS, &[]).unwrap(),
            format!(
                "The open pane could not take card d4e5f6: it did not answer. The pane is open \
                 on card d4e5f6, in a split to the right in herdr. The pane on card a1b2c3 was \
                 closed.\n{OLD_PICKS}"
            )
        );
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert!(
            !asks.iter().any(|a| matches!(a, Ask::Show { .. })),
            "{asks:?}"
        );
        assert_eq!(asks.last(), Some(&Ask::Close));
    });
}

// It was free when it was asked and busy a moment later.
#[test]
fn a_pane_that_takes_the_card_too_late_still_tells_its_picks() {
    slow_split(Takes::Lags, |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(
            said.ends_with(&format!("was closed.\n{OLD_PICKS}")),
            "{said}"
        );
        let asks = panes.borrow_mut().remove(0).join().unwrap();
        assert_eq!(asks.last(), Some(&Ask::Close));
    });
}

// A pane whose card fails after it started costs the user nothing.
#[test]
fn a_new_pane_that_fails_as_it_loads_leaves_the_old_one() {
    let fails = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let line = cmd.args.last().unwrap().clone();
        std::thread::spawn(move || {
            let (card, address) = named(&line);
            let guest = Guest::open(&address, &card).unwrap();
            std::thread::sleep(super::READY_WAIT + Duration::from_millis(700));
            guest.say(&Say::Failed {
                why: "no rows".into(),
            });
            std::thread::sleep(Duration::from_millis(500));
        });
        Ok(String::new())
    };
    then(fails, |agent, first| {
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(
            said.contains("and is still loading its rows.")
                && said.ends_with("\n\nThe pane on card a1b2c3 stays open until that one starts."),
            "{said}"
        );
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.starts_with(
                "The pane on card d4e5f6 is still loading its rows; ask again in a moment.\nThe \
                 pane is open on card a1b2c3"
            ),
            "{said}"
        );
        assert!(!first.is_finished());
        std::thread::sleep(Duration::from_secs(1));
        let said = agent.state(None, &[]).unwrap().0;
        assert!(
            said.starts_with(
                "The pane on card d4e5f6 closed: no rows\nThe pane is open on card a1b2c3"
            ),
            "{said}"
        );
        drop(agent.open.take());
        let asks = first.join().unwrap();
        assert!(!asks.contains(&Ask::Close), "{asks:?}");
    });
}

// A third card finds both: neither is closed for one that has not come.
#[test]
fn a_card_asked_for_while_a_new_pane_loads_closes_neither() {
    let loads = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let line = cmd.args.last().unwrap().clone();
        std::thread::spawn(move || {
            let (card, address) = named(&line);
            let _guest = Guest::open(&address, &card).unwrap();
            std::thread::sleep(Duration::from_secs(20));
        });
        Ok(String::new())
    };
    then(loads, |agent, first| {
        agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            agent.open("c0ffee", ROWS, &[]),
            Err(
                "the pane is still loading card d4e5f6, and the one on card a1b2c3 stays open \
                 until it is drawn; try again in a moment"
                    .into()
            )
        );
        assert!(!first.is_finished());
        drop((agent.open.take(), agent.old.take()));
        let asks = first.join().unwrap();
        assert!(!asks.contains(&Ask::Close), "{asks:?}");
    });
}

#[test]
fn where_nothing_splits_the_old_pane_stays_until_the_command_is_run() {
    let no = |_: &Cmd| Err("herdr failed: no room".to_string());
    for runs in [true, false] {
        then(no, |agent, first| {
            let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
            assert!(
                said.starts_with(
                    "The open pane could not take card d4e5f6: no card[2J d4e5f6. Tiles could \
                     not split herdr: herdr failed: no room. Ask the user to open"
                ) && said
                    .ends_with("\n\nThe pane on card a1b2c3 stays open until that one starts."),
                "{said}"
            );
            let line = said.lines().find(|l| l.contains(" --agent ")).unwrap();
            let waiting = agent.state(None, &[]).unwrap().0;
            assert!(
                waiting.starts_with(
                    "The pane on card d4e5f6 has not started; the user has not run its command \
                     yet.\nThe pane is open on card a1b2c3, \"Orders\" (1 card). The user picked:"
                ),
                "{waiting}"
            );
            assert!(!first.is_finished());
            if runs {
                let user = pane(line, Report::default());
                let start = Instant::now();
                let mut told = String::new();
                while told.is_empty() || agent.state(None, &[]).unwrap().0.contains("a1b2c3") {
                    assert!(start.elapsed() < Duration::from_secs(5));
                    let said = agent.state(None, &[]).unwrap().0;
                    if said.contains(OLD_PICKS) {
                        told = said;
                    }
                }
                assert!(
                    told.starts_with(OLD_PICKS)
                        && told.contains("\nThe pane is open on card d4e5f6"),
                    "{told}"
                );
                assert_eq!(first.join().unwrap().last(), Some(&Ask::Close));
                drop(agent.open.take());
                user.join().unwrap();
            } else {
                // Another card finds the old pane, and the command is spent.
                let (card, address) = named(line);
                assert!(agent.open("0a0b0c", ROWS, &[]).is_ok());
                assert!(Guest::open(&address, &card).is_err());
                drop((agent.open.take(), agent.old.take()));
                first.join().unwrap();
            }
        });
    }
}

// The old pane's card, asked for by its id once the new one is up, is read as
// the old pane closes.
#[test]
fn the_old_panes_card_read_as_it_closes_comes_with_its_json() {
    let no = |_: &Cmd| Err("herdr failed: no room".to_string());
    then(no, |agent, first| {
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        let line = said.lines().find(|l| l.contains(" --agent ")).unwrap();
        let user = pane(line, Report::default());
        agent
            .open
            .borrow_mut()
            .as_mut()
            .unwrap()
            .hear_until(super::READY_WAIT, |p| p.ready);
        let (said, json) = agent.state(Some(ID), &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "{OLD_PICKS}\nThe pane is open on card d4e5f6, \"\" (0 cards). The user has \
                 picked nothing."
            )
        );
        assert_eq!(json.unwrap().to_string(), OLD_JSON);
        assert_eq!(first.join().unwrap().last(), Some(&Ask::Close));
        drop(agent.open.take());
        user.join().unwrap();
    });
}

// The same card in a new pane while the old one closes: the answer ends with
// the JSON of the pane the user sees, as its words begin with it.
#[test]
fn the_pane_on_screen_gives_the_json_of_a_card_both_panes_show() {
    let no = |_: &Cmd| Err("herdr failed: no room".to_string());
    then(no, |agent, first| {
        let said = agent.open(ID, ROWS, &[]).unwrap();
        let line = said.lines().find(|l| l.contains(" --agent ")).unwrap();
        let user = pane(line, Report::default());
        agent
            .open
            .borrow_mut()
            .as_mut()
            .unwrap()
            .hear_until(super::READY_WAIT, |p| p.ready);
        let (said, json) = agent.state(Some(ID), &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "{OLD_PICKS}\nThe pane is open on card a1b2c3, \"\" (0 cards). The user has \
                 picked nothing."
            )
        );
        assert_eq!(
            json.unwrap().to_string(),
            "{\"a1b2c3\":{\"cards\":0,\"drill\":[],\"hidden\":[],\"highlight\":null,\"sort\":[],\
             \"title\":\"\"}}"
        );
        assert_eq!(first.join().unwrap().last(), Some(&Ask::Close));
        drop(agent.open.take());
        user.join().unwrap();
    });
}

// The line of a pane opened on a card with no Omni rows says which Omni the
// session uses only before a card of Omni's, once.
#[test]
fn an_open_pane_learns_the_sessions_omni_with_its_first_omni_card() {
    let omni = Omni {
        url: "https://acme.omniapp.co/api".into(),
        model: None,
    };
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let pid = std::process::id();
        let line = cmd.args.last().unwrap();
        panes
            .borrow_mut()
            .push(pane_that(line, focus(), Takes::Shows, pid));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), Some(omni.clone()));
    let asks = Asks { omni: true, ..ROWS };
    agent.open(ID, ROWS, &[]).unwrap();
    agent.open("d4e5f6", ROWS, &[]).unwrap();
    for _ in 0..2 {
        let said = agent.open("0a0b0c", asks, &[]).unwrap();
        assert!(said.starts_with("The pane now shows card 0a0b0c"), "{said}");
        assert!(!said.contains("acme"), "{said}");
    }
    drop(agent);
    let asked = panes.borrow_mut().remove(0).join().unwrap();
    let at: Vec<usize> = (0..asked.len())
        .filter(|&i| asked[i] == Ask::Omni(omni.clone()))
        .collect();
    assert_eq!(at.len(), 1, "{asked:?}");
    assert!(
        matches!(&asked[at[0] + 1], Ask::Show { card, .. } if card == "0a0b0c"),
        "{asked:?}"
    );
}

#[test]
fn a_pane_killed_as_it_changes_is_replaced_by_a_split() {
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let pid = child.id();
    // Reaped as it dies, so its id answers for no process.
    let reaper = std::thread::spawn(move || child.wait());
    in_herdr(&[Takes::Dies], pid, |agent, panes| {
        agent.open(ID, ROWS, &[]).unwrap();
        let start = Instant::now();
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert_eq!(
            said,
            format!(
                "The pane is open on card d4e5f6, in a split to the right in herdr.\n{OLD_PICKS}\n\
                 What they picked on it since could not be read; ask them."
            )
        );
        assert!(start.elapsed() < super::READY_WAIT, "its end was not seen");
        assert_eq!(panes.borrow().len(), 2);
    });
    reaper.join().unwrap().unwrap();
}

// What a pane that ended before its first frame said is not "still loading".
#[test]
fn a_pane_killed_before_its_first_frame_is_said_to_have_ended() {
    let mut child = std::process::Command::new("sleep")
        .arg("0")
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let (card, address) = named(cmd.args.last().unwrap());
        // Kept open for the whole test, as a pane that never says more.
        Box::leak(Box::new(Guest::open_as(&address, &card, pid).unwrap()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    assert_eq!(
        agent.open(ID, ROWS, &[]),
        Err("the pane closed: it ended as it opened".into())
    );
    assert!(agent.state(None, &[]).unwrap().0.contains("opened no pane"));
}

#[test]
fn without_a_split_the_result_is_the_command_and_the_pane_it_starts_is_read() {
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let agent = Agent::new(&vscode, &never, tiles(), None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    let line = said
        .lines()
        .find(|l| l.starts_with("/opt/tiles pane a1b2c3 --agent /dev/"))
        .unwrap_or_else(|| panic!("no command in {said}"));
    assert!(
        said.starts_with("Tiles could not split VS Code: VS Code has no command that splits"),
        "{said}"
    );
    let said = agent.state(None, &[]).unwrap().0;
    assert!(said.contains("has not started"), "{said}");
    // The user runs it.
    let user = pane(line, focus());
    let said = settled(&agent, None, &[]).0;
    assert!(said.contains("highlighted a value by region"), "{said}");
    drop(agent);
    user.join().unwrap();
}

// A read waits for nothing, so one made after a pane said hello and before
// its first frame says the pane is still loading: a test that reads a pane
// it just started asks again until that pane has loaded.
#[test]
fn a_pane_whose_first_frame_comes_late_is_read_once_it_has_loaded() {
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let agent = Agent::new(&vscode, &never, tiles(), None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    let line = said
        .lines()
        .find(|l| l.starts_with("/opt/tiles pane a1b2c3 --agent /dev/"))
        .unwrap_or_else(|| panic!("no command in {said}"));
    let user = pane_that(line, focus(), Takes::Late, std::process::id());
    let said = settled(&agent, None, &[]).0;
    assert!(said.contains("highlighted a value by region"), "{said}");
    drop(agent);
    user.join().unwrap();
}

fn iterm2(k: &str) -> Option<String> {
    (k == "TERM_PROGRAM").then(|| "iTerm.app".into())
}

/// iTerm2 asked to split, which answers too late for `run` whatever it did:
/// the pane it started, if `starts`, is kept for the test.
fn unanswered(starts: bool, held: &RefCell<Option<Guest>>, cmd: &Cmd) -> Result<String, String> {
    if cmd.program != "/usr/bin/osascript" {
        // ps: this process, on the terminal's own tty, with no parent above.
        return Ok("    1 ttys001  -zsh\n".into());
    }
    if starts {
        let (card, address) = named(&cmd.args[2]);
        let g = Guest::open(&address, &card).unwrap();
        g.say(&Say::Ready);
        *held.borrow_mut() = Some(g);
    }
    Err("osascript did not answer".into())
}

// ADR-203: a chart call made for the pane is drawn inline instead unless a
// pane is up beside the terminal on its card. A split that opened is; a
// command the user has yet to run, and a split that started no pane, are
// not, until the pane says hello.
#[test]
fn a_pane_shows_a_card_only_once_it_is_up_beside_the_terminal() {
    let panes = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        panes
            .borrow_mut()
            .push(pane(cmd.args.last().unwrap(), focus()));
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    assert!(!agent.shows(ID), "nothing was opened");
    agent.open(ID, ROWS, &[]).unwrap();
    assert!(agent.shows(ID));
    assert!(!agent.shows("ffffff"), "another card");
    drop(agent);
    // Nothing splits: the result is a command, and no pane is up until the
    // user runs it.
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let agent = Agent::new(&vscode, &never, tiles(), None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    assert!(!agent.shows(ID), "{said}");
    let line = said
        .lines()
        .find(|l| l.starts_with("/opt/tiles pane a1b2c3 --agent /dev/"))
        .unwrap();
    let user = pane(line, focus());
    settled(&agent, None, &[]);
    assert!(agent.shows(ID));
    drop(agent);
    user.join().unwrap();
    // A split asked for that started no pane.
    let held = RefCell::new(None);
    let start = |cmd: &Cmd| unanswered(false, &held, cmd);
    let agent = Agent::new(&iterm2, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    assert!(!agent.shows(ID));
}

// On a Mac, iTerm2 opened the split behind a sheet of its own and answered
// only after `run` gave up on it. A terminal that does not answer may have
// split all the same, so the pane that starts is what says it did, and the
// agent is never told to have the user open a second one.
#[test]
fn a_split_that_did_not_answer_in_time_is_open_once_its_pane_starts() {
    let held = RefCell::new(None);
    let start = |cmd: &Cmd| unanswered(true, &held, cmd);
    let said = Agent::new(&iterm2, &start, tiles(), None)
        .open(ID, ROWS, &[])
        .unwrap();
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, in a split to the right in iTerm2."
    );
    assert!(held.borrow().is_some());
}

fn ghostty(k: &str) -> Option<String> {
    (k == "TERM_PROGRAM").then(|| "ghostty".into())
}

// ADR-224: Ghostty keeps a split that was given a command open after it
// ends, so the pane in it closes it as it ends. Ghostty names the split's
// terminal only as it splits, when the pane already runs, so the server
// tells the pane over its line which split it is in.
#[test]
fn a_pane_in_a_ghostty_split_is_told_which_split_to_close() {
    const SPLIT: &str = "5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77";
    let held = RefCell::new(None);
    let start = |cmd: &Cmd| -> Result<String, String> {
        if cmd.program != "/usr/bin/osascript" {
            // ps: this process on the terminal's own tty, under Ghostty.
            let listed = match cmd.args.last().map(String::as_str) {
                Some("9") => "    1 ??       /Applications/Ghostty.app/Contents/MacOS/ghostty\n",
                _ => "    9 ttys001  /opt/tiles mcp\n",
            };
            return Ok(listed.into());
        }
        if cmd.args[5] == "list" {
            return Ok("B\t/dev/ttys001\n".into());
        }
        assert_eq!(cmd.args[4..7], ["9", "split", "B"]);
        assert_eq!(cmd.args[8], "/opt/tiles pane a1b2c3 --linked");
        let address = cmd.args[9].strip_prefix("TILES_PANE_LINE=").unwrap();
        let pane = Guest::open(address, ID).unwrap();
        pane.say(&Say::Ready);
        *held.borrow_mut() = Some(pane);
        Ok(format!("ok\t{SPLIT}\n"))
    };
    let agent = Agent::new(&ghostty, &start, tiles(), None);
    assert_eq!(
        agent.open(ID, ROWS, &[]).unwrap(),
        "The pane is open on card a1b2c3, in a split to the right in Ghostty."
    );
    let mut pane = held.take().unwrap();
    let begun = Instant::now();
    while pane.kept().is_none() {
        assert!(
            begun.elapsed() < Duration::from_secs(5),
            "the pane was not told its split"
        );
        std::thread::sleep(Duration::from_millis(10));
        pane.read();
    }
    assert_eq!(
        pane.kept(),
        super::super::open::Kept::new(9, SPLIT).as_ref()
    );
    drop(agent);
}

// No pane started: whether a split opened is not known, so the result says
// so before the command, and the pane the user runs is still read.
#[test]
fn a_split_that_did_not_answer_and_started_no_pane_leaves_the_command() {
    let held = RefCell::new(None);
    let start = |cmd: &Cmd| unanswered(false, &held, cmd);
    let agent = Agent::new(&iterm2, &start, tiles(), None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    let (reason, rest) = said.split_once("\n\n").unwrap();
    assert_eq!(
        reason,
        "Tiles asked iTerm2 for a split, and it did not answer in time, so a split may have \
         opened with no pane started in it yet. If the user sees no pane in a split to the \
         right, ask them to open a split beside this one and run this command there, exactly \
         as written:"
    );
    let line = rest.lines().next().unwrap();
    assert!(
        line.starts_with("/opt/tiles pane a1b2c3 --agent "),
        "{said}"
    );
    assert!(!said.contains("could not split"), "{said}");
    assert!(
        agent
            .state(None, &[])
            .unwrap()
            .0
            .contains("has not started")
    );
    let user = pane(line, focus());
    let said = settled(&agent, None, &[]).0;
    assert!(said.contains("highlighted a value by region"), "{said}");
    drop(agent);
    user.join().unwrap();
}

// The pane would stay blank there, so nothing is run, and what the model
// relays is the reason and then the linked command for a split outside it.
#[test]
fn in_tmux_nothing_is_run_and_the_reason_comes_before_a_linked_command() {
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    for term in [
        "tmux-256color",
        "xterm-256color",
        "xterm-ghostty",
        "xterm-rex",
        "wezterm",
    ] {
        let env = |k: &str| match k {
            "TERM" => Some(term.into()),
            "TERM_PROGRAM" => Some("tmux".into()),
            "TMUX" => Some("/tmp/t,1,0".into()),
            "TMUX_PANE" => Some("%1".into()),
            _ => None,
        };
        let agent = Agent::new(&env, &never, tiles(), None);
        let said = agent.open(ID, ROWS, &[]).unwrap();
        let rest = said
            .strip_prefix(
                "Tiles could not split tmux: tmux shows no pictures, so the pane would stay \
                 blank in any split or window of it. Ask the user to open a split of the \
                 terminal itself, outside tmux, and run this command there, exactly as \
                 written:\n\n",
            )
            .unwrap_or_else(|| panic!("{said}"));
        let (line, _) = rest.split_once('\n').unwrap();
        assert!(
            agent
                .state(None, &[])
                .unwrap()
                .0
                .contains("has not started")
        );
        let user = pane_that(line, focus(), Takes::Shows, std::process::id());
        let said = settled(&agent, None, &[]).0;
        assert!(said.contains("highlighted a value by region"), "{said}");
        // That pane takes another card, with nothing to run.
        let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
        assert!(said.starts_with("The pane now shows card d4e5f6"), "{said}");
        assert!(
            agent.open("../x", ROWS, &[]).is_err(),
            "only a card id is named"
        );
        drop(agent);
        user.join().unwrap();
    }
}

// The reason keeps its place in front of the command where a terminal and a
// tmux that takes its TERM look the same.
#[test]
fn where_it_may_be_tmux_the_reason_comes_before_the_command() {
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    for term in ["xterm-kitty", "alacritty", "foot"] {
        let env = |k: &str| match k {
            "TERM" => Some(term.into()),
            "TERM_PROGRAM" => Some("tmux".into()),
            "TMUX" => Some("/tmp/t,1,0".into()),
            _ => None,
        };
        let said = Agent::new(&env, &never, tiles(), None)
            .open(ID, ROWS, &[])
            .unwrap();
        let (before, _) = said.split_once("\n\n").unwrap();
        assert!(
            before.contains(
                "If this session is in tmux, the pane would stay blank there, so the split has \
                 to be one outside tmux."
            ),
            "{said}"
        );
        assert!(
            said.contains("\n\n/opt/tiles pane a1b2c3 --agent /dev/"),
            "{said}"
        );
    }
}

#[test]
fn a_pane_that_fails_or_ends_is_said_to() {
    let fails = Cell::new(true);
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let guest = guest(cmd);
        if fails.get() {
            guest.say(&Say::Failed {
                why: "no card\x1b[2J a1b2c3".into(),
            });
        } else {
            guest.say(&Say::Ready);
            guest.say(&Say::Closed);
        }
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    assert_eq!(
        agent.open(ID, ROWS, &[]),
        Err("the pane closed: no card[2J a1b2c3".into())
    );
    assert!(agent.state(None, &[]).unwrap().0.contains("opened no pane"));
    fails.set(false);
    assert_eq!(
        agent.open(ID, ROWS, &[]),
        Err("the pane closed: it was closed as it opened".into())
    );
    assert!(agent.state(None, &[]).unwrap().0.contains("opened no pane"));
}

#[test]
fn a_pane_that_is_gone_without_a_word_is_not_waited_for_again() {
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let other = child.id();
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let (card, address) = named(cmd.args.last().unwrap());
        let (path, token) = address.rsplit_once(':').unwrap();
        let mut line = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let token = u64::from_str_radix(token, 16).unwrap();
        for say in [
            // Neither of these is this line's pane.
            serde_json::json!({ "say": "hello", "pid": 1, "token": token ^ 1, "card": card }),
            serde_json::json!({ "say": "hello", "pid": 1, "token": token, "card": "000000" }),
            serde_json::json!({ "say": "closed" }),
            serde_json::json!({ "say": "hello", "pid": other, "token": token, "card": card }),
            serde_json::json!({ "say": "ready" }),
        ] {
            std::io::Write::write_all(&mut line, format!("{say}\n").as_bytes()).unwrap();
        }
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(
        agent.state(None, &[]).unwrap().0,
        "The pane on card a1b2c3 is gone."
    );
    assert!(agent.state(None, &[]).unwrap().0.contains("opened no pane"));
}

#[test]
fn a_busy_pane_closes_once_it_is_free_and_draws_nothing_meanwhile() {
    // This test's own process plays panes that say nothing more.
    let held = RefCell::new(Vec::new());
    let start = |cmd: &Cmd| {
        if let Some(said) = sits(cmd) {
            return Ok(said);
        }
        let g = guest(cmd);
        g.say(&Say::Ready);
        held.borrow_mut().push(g);
        Ok(String::new())
    };
    let agent = Agent::new(&herdr, &start, tiles(), None);
    agent.open(ID, ROWS, &[]).unwrap();
    assert!(agent.state(None, &[]).unwrap().0.contains("is busy"));
    let said = agent.open("d4e5f6", ROWS, &[]).unwrap();
    assert!(
        said.ends_with(
            "in herdr. But the pane on card a1b2c3 is busy and will close by itself once it is \
             free.\nWhat the user picked on card a1b2c3 could not be read; ask them."
        ),
        "{said}"
    );
    // There are two at most.
    assert_eq!(
        agent.open("0a0b0c", ROWS, &[]),
        Err(
            "the pane on card a1b2c3 is busy and will close by itself once it is free; try again \
             then"
                .into()
        )
    );
    assert_eq!(held.borrow().len(), 2);
    // It is free again: it reads the one request to close, and goes.
    let mut free = held.borrow_mut().remove(0);
    let asks = free.read().said;
    assert_eq!(asks.iter().filter(|a| **a == Ask::Close).count(), 1);
    assert_eq!(
        super::super::wire::Order::default().show(&asks, tiles_term::block::is_card_id),
        None,
        "the card it was too late for is not drawn"
    );
    free.say(&Say::Closed);
    let said = agent.state(None, &[]).unwrap().0;
    assert!(
        said.contains("d4e5f6") && !said.contains("a1b2c3"),
        "{said}"
    );
    assert!(agent.old.borrow().is_none());
}

#[test]
fn a_command_run_after_another_card_was_opened_is_not_taken_for_it() {
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let agent = Agent::new(&vscode, &never, tiles(), None);
    let line = |said: &str| {
        let line = said.lines().find(|l| l.contains(" --agent ")).unwrap();
        named(line)
    };
    let (card, stale) = line(&agent.open(ID, ROWS, &[]).unwrap());
    let (_, current) = line(&agent.open("d4e5f6", ROWS, &[]).unwrap());
    assert!(Guest::open(&stale, &card).is_err());
    // Its card on the other one's line is not that one's pane either.
    let _wrong = Guest::open(&current, &card).unwrap();
    let said = agent.state(None, &[]).unwrap().0;
    assert_eq!(
        said,
        "The pane on card d4e5f6 has not started; the user has not run its command yet."
    );
}

#[test]
fn in_kitty_the_pane_is_said_to_be_beside_and_not_at_the_right() {
    let kitty = |k: &str| match k {
        "TERM" => Some("xterm-kitty".into()),
        "KITTY_WINDOW_ID" => Some("2".into()),
        "KITTY_LISTEN_ON" => Some("unix:/tmp/kitty-9".into()),
        _ => None,
    };
    let held = RefCell::new(None);
    let start = |cmd: &Cmd| {
        let (card, address) = named(&cmd.args[cmd.args.len() - 5..].join(" "));
        let g = Guest::open(&address, &card).unwrap();
        g.say(&Say::Ready);
        *held.borrow_mut() = Some(g);
        Ok(String::new())
    };
    let said = Agent::new(&kitty, &start, tiles(), None)
        .open(ID, ROWS, &[])
        .unwrap();
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, in a window beside this one in kitty."
    );
}

#[test]
fn the_command_carries_the_cards_home_and_no_secret() {
    let all = |k: &str| Some(format!("/v-{k}"));
    let address = "/dev/pts/7:00000000000000ff";
    let w = start("/opt/tiles", ID, address, &all).words();
    assert_eq!(
        w,
        [
            "/usr/bin/env",
            "TILES_CACHE_DIR=/v-TILES_CACHE_DIR",
            "TILES_CONFIG_DIR=/v-TILES_CONFIG_DIR",
            "TILES_THEME=/v-TILES_THEME",
            "TILES_SCALE=/v-TILES_SCALE",
            "TILES_RUN_OMNI=/v-TILES_RUN_OMNI",
            "/opt/tiles",
            "pane",
            ID,
            "--agent",
            address
        ]
    );
    let none = |_: &str| None;
    assert_eq!(
        start("/opt/tiles", ID, address, &none).words(),
        ["/opt/tiles", "pane", ID, "--agent", address]
    );
}

/// Whether `said` holds a run of hex digits as long as the shortest digest.
fn holds_a_digest(said: &str) -> bool {
    said.split(|c: char| !c.is_ascii_hexdigit())
        .any(|run| run.len() >= 32)
}

// ADR-013: the pane learns the session's Omni URL and model limit over its
// own line, and no result the model reads tells them from another's.
#[test]
fn only_the_line_of_an_omni_card_says_which_omni_the_session_uses() {
    const MODEL: &str = "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01";
    let limited = Omni {
        url: "https://acme.omniapp.co/api".into(),
        model: Some(MODEL.into()),
    };
    let omni = Asks { omni: true, ..ROWS };
    let warehouse = Asks {
        warehouse: true,
        ..ROWS
    };
    let never_starts = |cmd: &Cmd| Ok(sits(cmd).unwrap_or_default());
    let told = [(omni, Some(&limited)), (ROWS, None), (warehouse, None)];
    // The second waits out the start of a split, so it opens one card.
    for (env, first, told) in [
        (
            &vscode as &dyn Fn(&str) -> Option<String>,
            "could not split",
            &told[..],
        ),
        (&herdr, "not started yet", &told[..1]),
    ] {
        let agent = Agent::new(env, &never_starts, tiles(), Some(limited.clone()));
        for &(asks, names) in told {
            let opened = agent.open(ID, asks, &[]).unwrap();
            assert!(opened.contains(first), "{opened}");
            let line = opened.lines().find(|l| l.contains(" --agent ")).unwrap();
            let (card, address) = named(line);
            let waiting = agent.state(None, &[]).unwrap().0;
            let guest = Guest::open(&address, &card).unwrap();
            assert_eq!(guest.omni(), names);
            guest.say(&Say::Ready);
            let busy = agent.state(None, &[]).unwrap().0;
            guest.say(&Say::Closed);
            let closed = agent.state(None, &[]).unwrap().0;
            for said in [opened, waiting, busy, closed] {
                assert!(
                    !said.contains("acme") && !said.contains("omniapp"),
                    "{said}"
                );
                assert!(!said.contains(&MODEL[..8]), "{said}");
                assert!(!holds_a_digest(&said), "{said}");
            }
        }
    }
    let agent = Agent::new(&vscode, &never_starts, tiles(), None);
    let opened = agent.open(ID, omni, &[]).unwrap();
    let (card, address) = named(opened.lines().find(|l| l.contains(" --agent ")).unwrap());
    assert_eq!(Guest::open(&address, &card).unwrap().omni(), None);
}

// A split may have other XDG directories, or none, so the command names the
// server's own whichever variable they came from.
#[test]
fn the_command_names_the_servers_directories_wherever_they_came_from() {
    let xdg = |k: &str| match k {
        "HOME" => Some("/home/u".into()),
        "XDG_CACHE_HOME" => Some("/x/cache".into()),
        "XDG_CONFIG_HOME" => Some("/x/config".into()),
        _ => None,
    };
    let w = start("/opt/tiles", ID, "/dev/pts/7:1", &xdg).words();
    if cfg!(target_os = "macos") {
        assert_eq!(w[1], "TILES_CACHE_DIR=/home/u/Library/Caches/tiles");
    } else {
        assert_eq!(w[1], "TILES_CACHE_DIR=/x/cache/tiles");
    }
    assert_eq!(w[2], "TILES_CONFIG_DIR=/x/config/tiles");
    let home = |k: &str| (k == "HOME").then(|| "/home/u".into());
    let w = start("/opt/tiles", ID, "/dev/pts/7:1", &home).words();
    assert_eq!(w[2], "TILES_CONFIG_DIR=/home/u/.config/tiles");
}

/// An environment that holds `set` and nothing else.
fn env_of(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let set: Vec<(String, String)> = set
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |k: &str| set.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone())
}

/// A file named `tiles` in a new folder `name` of `root`: one a shell can
/// run, or not.
fn a_tiles_in(root: &std::path::Path, name: &str, runs: bool) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("tiles");
    std::fs::write(&file, format!("#!/bin/sh\n# {name}\n")).unwrap();
    let mode = if runs { 0o755 } else { 0o644 };
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    file
}

/// The line's address in the commands below.
const ADDRESS: &str = "/dev/pts/7:00000000000000ff";

/// The cache a user at `/home/u` has with nothing set.
const CACHE: &str = if cfg!(target_os = "macos") {
    "/home/u/Library/Caches/tiles"
} else {
    "/home/u/.cache/tiles"
};

/// The command the user is given to run by hand for the `tiles` at `tiles`,
/// by a server with what a session `tiles run` started without Omni, on a
/// screen drawn at the usual scale, gives it: its `PATH` leads to `path`,
/// and `set` is set over that, or taken out where its value is empty. The
/// split's own command is checked to stay whole.
fn given_by_hand(tiles: &str, path: &str, set: &[(&str, &str)]) -> String {
    let usual = [
        ("HOME", "/home/u"),
        ("PATH", path),
        ("TILES_CACHE_DIR", CACHE),
        ("TILES_SCALE", "2"),
        ("TILES_RUN_OMNI", "0"),
    ];
    let mut all: Vec<(&str, &str)> = usual
        .iter()
        .filter(|(k, _)| !set.iter().any(|(key, _)| key == k))
        .copied()
        .collect();
    all.extend(set.iter().filter(|(_, v)| !v.is_empty()));
    let env = env_of(&all);
    let split = start(tiles, ID, ADDRESS, &env);
    let words = split.words();
    assert_eq!(words[0], "/usr/bin/env", "{words:?}");
    for dir in ["TILES_CACHE_DIR=/", "TILES_CONFIG_DIR=/"] {
        assert!(
            words.iter().any(|w| w.starts_with(dir)),
            "{dir} in {words:?}"
        );
    }
    for key in ["TILES_THEME", "TILES_SCALE", "TILES_RUN_OMNI"] {
        if let Some(value) = env(key) {
            let var = format!("{key}={value}");
            assert!(words.contains(&var), "{var} in {words:?}");
        }
    }
    assert_eq!(
        words[words.len() - 5..],
        [tiles, "pane", ID, "--agent", ADDRESS]
    );
    by_hand(&split, std::path::Path::new(tiles), &env)
        .words()
        .join(" ")
}

/// The settings directory a user at `/home/u` has with nothing set.
const CONFIG: &str = "/home/u/.config/tiles";

/// The start of every command given by hand in a session with the usual
/// directories: both of them, named.
fn usual_dirs() -> String {
    format!("/usr/bin/env TILES_CACHE_DIR={CACHE} TILES_CONFIG_DIR={CONFIG}")
}

/// [`usual_dirs`] and then the scale of the session [`given_by_hand`] gives
/// the command, 2: how its command starts.
fn usual_start() -> String {
    format!("{} TILES_SCALE=2", usual_dirs())
}

// ADR-203: the user types the command by hand from a reply that wraps it, so
// it is the shortest that starts the same pane from any shell of their own:
// only `TILES_RUN_OMNI=0` is left out, and each variable that says something
// a shell would not is kept. The session's scale is one, at 2 as well, since
// a pane started without it finds its own (ADR-179). The line's address is
// in every one, since only it names the session's line.
#[test]
fn the_command_given_by_hand_leaves_out_only_what_any_shell_does_anyway() {
    let root = std::env::temp_dir().join(format!("tiles-by-hand-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tiles = a_tiles_in(&root, "bin", true);
    let (tiles, bin) = (tiles.to_str().unwrap(), root.join("bin"));
    let given = |set: &[(&str, &str)]| given_by_hand(tiles, bin.to_str().unwrap(), set);
    let rest = format!("tiles pane {ID} --agent {ADDRESS}");
    let usual = format!("{} {rest}", usual_start());
    assert_eq!(given(&[]), usual);
    for (set, kept) in [
        // A theme set for the session, the session's scale whichever it is
        // and however it is spelled, and a session that reaches Omni through
        // the Omni CLI's login.
        (
            &[("TILES_THEME", "light")][..],
            "TILES_THEME=light TILES_SCALE=2",
        ),
        (&[("TILES_SCALE", "1")], "TILES_SCALE=1"),
        (&[("TILES_SCALE", "2.0")], "TILES_SCALE=2.0"),
        (&[("TILES_RUN_OMNI", "1")], "TILES_SCALE=2 TILES_RUN_OMNI=1"),
    ] {
        assert_eq!(
            given(set),
            format!("{} {kept} {rest}", usual_dirs()),
            "{set:?}"
        );
    }
    // No Omni word at all says nothing new, and a session with no scale has
    // none to give: its pane finds its own.
    assert_eq!(given(&[("TILES_RUN_OMNI", "")]), usual);
    assert_eq!(
        given(&[("TILES_SCALE", "")]),
        format!("{} {rest}", usual_dirs())
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ADR-203: Codex starts its MCP servers with a trimmed environment, so the
// server cannot vouch that the user's shell finds its cache and settings
// directories. The command given by hand names both in every case, each
// as the split's command does: the usual ones, others set by hand, and
// ones that come from `XDG_*` variables or from none.
#[test]
fn the_command_given_by_hand_always_names_the_sessions_directories() {
    let root = std::env::temp_dir().join(format!("tiles-by-hand-dirs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tiles = a_tiles_in(&root, "bin", true);
    let (tiles, bin) = (tiles.to_str().unwrap(), root.join("bin"));
    let given = |set: &[(&str, &str)]| given_by_hand(tiles, bin.to_str().unwrap(), set);
    let mut cases = vec![
        (vec![], CACHE, CONFIG),
        (vec![("TILES_CACHE_DIR", "")], CACHE, CONFIG),
        (
            vec![("TILES_CACHE_DIR", "/elsewhere/cards")],
            "/elsewhere/cards",
            CONFIG,
        ),
        (
            vec![("TILES_CONFIG_DIR", "/elsewhere/config")],
            CACHE,
            "/elsewhere/config",
        ),
        (
            vec![("XDG_CONFIG_HOME", "/x/config")],
            CACHE,
            "/x/config/tiles",
        ),
        (
            vec![
                ("XDG_CONFIG_HOME", "/x/config"),
                ("TILES_CONFIG_DIR", "/elsewhere/config"),
            ],
            CACHE,
            "/elsewhere/config",
        ),
    ];
    if !cfg!(target_os = "macos") {
        cases.extend([
            (vec![("XDG_CACHE_HOME", "/x/cache")], CACHE, CONFIG),
            (
                vec![("XDG_CACHE_HOME", "/x/cache"), ("TILES_CACHE_DIR", "")],
                "/x/cache/tiles",
                CONFIG,
            ),
        ]);
    }
    for (set, cache, config) in cases {
        assert_eq!(
            given(&set),
            format!(
                "/usr/bin/env TILES_CACHE_DIR={cache} TILES_CONFIG_DIR={config} \
                 TILES_SCALE=2 tiles pane {ID} --agent {ADDRESS}"
            ),
            "{set:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

// ADR-203: in that command `tiles` goes by its name only where the user's
// shell would run this file: through a link to it, and past a file of that
// name it cannot run. Else it keeps its whole path.
#[test]
fn the_command_given_by_hand_names_tiles_only_where_a_shell_finds_this_one() {
    let root = std::env::temp_dir().join(format!("tiles-by-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tiles = a_tiles_in(&root, "bin", true);
    let tiles = tiles.to_str().unwrap();
    let dir = |name: &str| root.join(name).to_str().unwrap().to_string();
    std::fs::create_dir_all(dir("linked")).unwrap();
    std::os::unix::fs::symlink(tiles, root.join("linked/tiles")).unwrap();
    a_tiles_in(&root, "other", true);
    a_tiles_in(&root, "unrun", false);
    std::fs::create_dir_all(dir("empty")).unwrap();
    let (bin, linked, other) = (dir("bin"), dir("linked"), dir("other"));
    let (unrun, empty) = (dir("unrun"), dir("empty"));
    let short = format!("{} tiles pane {ID} --agent {ADDRESS}", usual_start());
    let whole = format!("{} {tiles} pane {ID} --agent {ADDRESS}", usual_start());
    for (path, named) in [
        (bin.clone(), true),
        (linked, true),
        (format!("{empty}:{unrun}:{bin}"), true),
        (format!("{bin}:{other}"), true),
        // Another `tiles` comes first, or none is there.
        (format!("{other}:{bin}"), false),
        (empty, false),
        (String::new(), false),
        // A folder named from where the shell stands may hold one.
        (format!("bin:{bin}"), false),
        (format!(":{bin}"), false),
    ] {
        let said = given_by_hand(tiles, &path, &[]);
        assert_eq!(said, *if named { &short } else { &whole }, "PATH={path}");
    }
    // A `tiles` that is no file here, as a test's is, keeps its path.
    assert_eq!(
        given_by_hand("/opt/tiles", &bin, &[]),
        format!("{} /opt/tiles pane {ID} --agent {ADDRESS}", usual_start())
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ADR-203: only the command given by hand is short. A terminal starts a
// split in an environment of its own, so the command it is asked to run
// still holds every variable and the whole path of `tiles`.
#[test]
fn a_split_is_still_started_with_the_whole_command() {
    let root = std::env::temp_dir().join(format!("tiles-split-whole-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tiles = a_tiles_in(&root, "bin", true);
    let bin = root.join("bin");
    let env = env_of(&[
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "2"),
        ("KITTY_LISTEN_ON", "unix:/tmp/kitty-9"),
        ("HOME", "/home/u"),
        ("PATH", bin.to_str().unwrap()),
        ("TILES_CACHE_DIR", CACHE),
        ("TILES_SCALE", "2"),
        ("TILES_RUN_OMNI", "0"),
    ]);
    let asked = RefCell::new(Vec::new());
    let held = RefCell::new(None);
    let run = |cmd: &Cmd| {
        let (card, address) = named(&cmd.args[cmd.args.len() - 5..].join(" "));
        asked.borrow_mut().push(cmd.args.clone());
        let g = Guest::open(&address, &card).unwrap();
        g.say(&Say::Ready);
        *held.borrow_mut() = Some(g);
        Ok(String::new())
    };
    let said = Agent::new(&env, &run, tiles.clone(), None)
        .open(ID, ROWS, &[])
        .unwrap();
    assert_eq!(
        said,
        "The pane is open on card a1b2c3, in a window beside this one in kitty."
    );
    let asked = asked.borrow();
    let [args] = &asked[..] else {
        panic!("one command: {asked:?}");
    };
    let whole = start(tiles.to_str().unwrap(), ID, args.last().unwrap(), &env).words();
    assert_eq!(
        whole[..5],
        [
            "/usr/bin/env".to_string(),
            format!("TILES_CACHE_DIR={CACHE}"),
            "TILES_CONFIG_DIR=/home/u/.config/tiles".to_string(),
            "TILES_SCALE=2".to_string(),
            "TILES_RUN_OMNI=0".to_string(),
        ]
    );
    assert_eq!(whole[5], tiles.to_str().unwrap());
    assert!(args.ends_with(&whole), "{args:?}");
    let _ = std::fs::remove_dir_all(&root);
}

// ADR-203: the user is given the short command where nothing splits, and it
// still opens this session's pane: the address in it is the line's.
#[test]
fn the_short_command_given_by_hand_still_opens_the_sessions_pane() {
    let root = std::env::temp_dir().join(format!("tiles-by-hand-opens-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tiles = a_tiles_in(&root, "bin", true);
    let bin = root.join("bin");
    let env = env_of(&[
        ("TERM_PROGRAM", "vscode"),
        ("HOME", "/home/u"),
        ("PATH", bin.to_str().unwrap()),
        ("TILES_SCALE", "2"),
        ("TILES_RUN_OMNI", "0"),
    ]);
    let never = |_: &Cmd| -> Result<String, String> { panic!("ran") };
    let agent = Agent::new(&env, &never, tiles, None);
    let said = agent.open(ID, ROWS, &[]).unwrap();
    let line = said
        .lines()
        .find(|l| l.contains(" --agent "))
        .unwrap_or_else(|| panic!("{said}"));
    assert!(
        line.starts_with(&format!(
            "{} tiles pane a1b2c3 --agent /dev/",
            usual_start()
        )),
        "{said}"
    );
    // On a line of its own, after words that end in a colon: how the chart
    // result finds it.
    assert!(
        said.contains(&format!("exactly as written:\n\n{line}\n\nOnce it runs, ")),
        "{said}"
    );
    assert!(!agent.shows(ID));
    let (card, address) = named(line);
    let guest = Guest::open(&address, &card).unwrap();
    guest.say(&Say::Ready);
    let state = agent.state(None, &[]).unwrap().0;
    assert!(agent.shows(ID), "{state}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_command_is_run_bounded_and_its_failure_is_one_clean_line() {
    let sh = |line: &str| Cmd {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), line.into()],
    };
    assert_eq!(run(&sh("echo out; echo err >&2")), Ok("out\n".into()));
    assert_eq!(
        run(&sh("printf 'no\\033[2J\\nway' >&2; exit 3")),
        Err("sh failed: no[2J way".into())
    );
    assert_eq!(run(&sh("exit 1")), Err("sh failed".into()));
    // More than a pipe holds.
    let many = run(&sh("head -c 200000 /dev/zero")).unwrap();
    assert_eq!(many.len(), 200_000);
    assert_eq!(
        run(&Cmd {
            program: "/no/such/program".into(),
            args: Vec::new()
        }),
        Err("program could not be run".into())
    );
    // A program that never ends is stopped, and said not to answer.
    let start = Instant::now();
    assert_eq!(run(&sh("exec sleep 20")), Err("sh did not answer".into()));
    assert!(start.elapsed() < Duration::from_secs(15));
    // A child that keeps the output open does not hold the caller.
    let start = Instant::now();
    assert!(run(&sh("sleep 20 & echo on")).is_ok());
    assert!(start.elapsed() < Duration::from_secs(5));
}
