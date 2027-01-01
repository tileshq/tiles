//! `tiles pane <chart.json|card id|name>`: the interactive
//! dashboard pane (ADR-063, ADR-065). It draws the cards of a chart call as
//! the chart tool takes it, of a card the chart tool drew, or of a
//! dashboard saved as a file or under a name (ADR-198), with their rows: the rows
//! the call holds, or rows fetched from Omni or a warehouse through the
//! same source seam as an inline card, held in this process's memory only
//! (ADR-027). Where a card names a source, the pane takes the screen and
//! draws each card waiting under its title before it asks for any row,
//! asks Omni and a file on a thread and goes on reading meanwhile, asks a
//! warehouse on its own thread while another reads what closes the pane,
//! and says under the heading where the rows came from and when it asked
//! for them (ADR-220).
//!
//! It takes the whole terminal in the alternate screen and raw mode, lays
//! the cards out with the dashboard planner over the pane's whole width,
//! every line on the same edges, on a page of the theme's colour, and
//! sends each card as its own kitty picture. Hovering a mark sends one small
//! picture over its card, the mark's outline and its tooltip. What the user
//! picks is one [`state::State`] every card is laid out from: a click on a
//! mark focuses its value on every card that holds it, in the accent and
//! named in the heading (ADR-070), a click on a legend entry
//! hides its series, `s` sorts the card under the pointer, `d` drills into
//! the period under it by asking Omni for the next finer timeframe, `u`
//! goes back up and `r` clears it all; each sends only the cards whose
//! scene changed. `w` asks on the status line for a name and saves the
//! dashboard under it in the working folder (ADR-198). A click that picked
//! nothing says so in the status line,
//! which says in plain words what a click does, how many cards end below
//! the pane, and only the keys that do something now (ADR-205). A
//! dashboard taller than the pane scrolls with the wheel, the arrows, the
//! page keys, Home and End, the heading with it and the status line staying
//! put; a resize lays everything out again, and the agent can have another
//! card shown in the same pane (ADR-073). In a build with debug assertions a
//! fixture holding `"stress": "table"` draws a grid of text that the wheel
//! scrolls, to price a table before a table form exists.
//!
//! Every byte to the terminal comes from `tiles_term::pane` and
//! `tiles_term::kitty`; input goes through `tiles_term::input`. The screen
//! is given back on every way out: `q`, Control-C or Control-D, SIGINT,
//! SIGTERM, SIGHUP or SIGQUIT, the end of input, an error, and a panic.

pub mod agent;
mod board;
mod clock;
mod link;
pub mod open;
mod own;
mod report;
mod saved;
mod screen;
mod scroll;
pub mod session;
mod size;
mod state;
#[cfg(test)]
mod state_properties;
#[cfg(test)]
mod tip_sweep;
mod trace;
mod wire;

use std::cell::{Cell, RefCell};
use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tiles_engine::pane::Wait;
use tiles_engine::{Moment, Scene};
use tiles_intent::document::{self, Document};
use tiles_intent::source::OmniSource;
use tiles_intent::{Intent, one_line};
use tiles_mcp::card::{
    Call, EnginePainter, Fetch, Fetched, Look, Painter as _, Pending, Query, RowsFrom, Tile,
};
use tiles_mcp::source::Source;
use tiles_term::detect::Terminal;
use tiles_term::input::{Event, Key, MouseKind, Parser};
use tiles_term::{kitty, pane};

use board::Slot;
use screen::{Tty, Waiting};
use scroll::{Moves, Page};
use state::{Drilled, State};
use trace::Trace;

/// The command's usage line.
pub const USAGE: &str = "tiles pane <chart.json|card id|name> [--save <file>] [--trace <file>]";

/// Rows of the stress grid on screen at once.
const STRESS_ROWS: usize = 40;
/// Most stress grid rows a fixture may hold.
const STRESS_MAX_ROWS: usize = 10_000;
/// Most stress grid columns.
const STRESS_MAX_COLS: usize = 8;
/// First kitty image id the pane uses; each card has two, swapped on
/// every redraw so the old picture goes only once the new one is placed.
const FIRST_ID: u32 = 7_000_000;
/// The hover overlay's two image ids for the ring; its tooltip takes each
/// one's id plus [`TIP_OFFSET`].
const OVERLAY_IDS: [u32; 2] = [6_999_990, 6_999_991];
const TIP_OFFSET: u32 = 2;
/// The page colour's image id: three by three pixels, the middle one
/// stretched over the window ([`kitty::fill`]).
const PAGE_ID: u32 = 6_999_980;
/// Stacking order of the page: below -1,073,741,824, kitty's line under
/// which a picture goes beneath cells that have a background colour of
/// their own, so the status line's key caps show over it.
const Z_PAGE: i32 = -1_073_741_825;
/// The image id of the dashboard's title kept at the top of the view
/// ([`Kept`]).
const TITLE_ID: u32 = 6_999_970;
/// The fewest rows of a pane that keeps its dashboard's title at the top
/// while the page scrolls (ADR-204); a shorter one has no rows to spare
/// for it, and its heading scrolls away with the page.
const KEEP_ROWS: u16 = 24;
const Z_CARD: i32 = 1;
const Z_OVERLAY: i32 = 2;
/// The placement id every card's picture is placed as, so placing it
/// again moves it.
const PLACEMENT: u32 = 1;
/// A line of the status line that says what a click does, in plain words
/// (ADR-205): its long form, and its short one for a narrow pane.
type Guide = (&'static str, &'static str);
/// Before anything is picked, on a pane of several cards.
const HINT: Guide = (
    "   click a value to highlight it on every chart",
    "   click a value",
);
/// The same on a pane of one card, which has no other chart (ADR-222).
const HINT_ONE: Guide = ("   click a value to highlight it", "   click a value");
/// The same where a press on a pane without the keyboard is not sent on, and
/// the terminal has not said whether the pane has it.
const HINT_MAYBE: Guide = (
    "   click a value to highlight it, again if nothing happens",
    "   click a value",
);
/// Where such a pane has no keyboard.
const HINT_AWAY: Guide = (
    "   click the pane, then click a value to highlight it",
    "   click the pane, then a value",
);
/// Once the pane has the keyboard, and no press came with it.
const HINT_HERE: Guide = (
    "   the pane has the keyboard now · click a value to highlight it",
    "   now click a value",
);
/// A press or a key that was on its way as the card changed.
const CHANGED: &str = "the card has just changed; do that again";

/// A note on the status line: its words, and a shorter form for a narrow
/// pane. Where neither fits it ends after the last whole word that does,
/// with an ellipsis, and is never cut inside a word.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Note {
    long: String,
    short: Option<String>,
}

impl Note {
    fn new(long: impl Into<String>, short: impl Into<String>) -> Self {
        Self {
            long: long.into(),
            short: Some(short.into()),
        }
    }

    /// The note, after the gap before it, in at most `room` characters;
    /// empty where not one word fits.
    fn fit(&self, room: usize) -> String {
        const GAP: &str = "   ";
        let room = room.saturating_sub(GAP.len());
        let forms = std::iter::once(self.long.as_str()).chain(self.short.as_deref());
        if let Some(whole) = forms.clone().find(|f| f.chars().count() <= room) {
            return format!("{GAP}{whole}");
        }
        let mut out = String::new();
        for word in forms.last().unwrap_or_default().split(' ') {
            let next = if out.is_empty() {
                word.to_string()
            } else {
                format!("{out} {word}")
            };
            if next.chars().count() + 1 > room {
                break;
            }
            out = next;
        }
        let out = out.trim_end_matches([',', ';', ':']);
        if out.is_empty() {
            String::new()
        } else {
            format!("{GAP}{out}…")
        }
    }
}

impl From<String> for Note {
    fn from(long: String) -> Self {
        Self { long, short: None }
    }
}

impl From<&str> for Note {
    fn from(long: &str) -> Self {
        long.to_string().into()
    }
}

/// [`CHANGED`] with its short form.
fn changed() -> Note {
    Note::new(CHANGED, "do that again")
}
/// A key at the right of the status line: its cap and what it does.
type KeyCap = (&'static str, &'static str);
const KEY_SCROLL: KeyCap = (" ↑↓ ", " scroll");
const KEY_SORT: KeyCap = (" s ", " sort");
const KEY_DRILL: KeyCap = (" d ", " drill");
const KEY_UP: KeyCap = (" u ", " up");
const KEY_RESET: KeyCap = (" r ", " reset");
const KEY_SAVE: KeyCap = (" w ", " save");
/// The keys of the name prompt `w` opens.
const KEY_ENTER: KeyCap = (" enter ", " save");
const KEY_ESCAPE: KeyCap = (" esc ", " cancel");
const KEY_HELP: KeyCap = (" ? ", " keys");
const KEY_CLOSE: KeyCap = (" q ", " close");
/// What `?` shows in place of the cards (ADR-197): each key and gesture of
/// the pane and what it does, in the order a user meets them. Every line
/// passes through the sanitizer, as the status line does, and any key
/// closes it.
const HELP: [(&str, &str); 12] = [
    ("point", "show the values under the pointer"),
    (
        "click",
        "highlight that value on every chart; click it again, or empty space, to clear",
    ),
    ("click a legend entry", "hide that series on its card"),
    ("s", "sort the card under the pointer"),
    (
        "d",
        "drill a card drawn from an Omni date field one timeframe finer",
    ),
    ("u", "go back up from a drill"),
    ("r", "reset: clear everything picked"),
    ("w", "save the dashboard under a name you type"),
    ("↑ ↓, wheel", "scroll a dashboard taller than the pane"),
    (
        "Page Up, Page Down, Home, End",
        "scroll a page, or to the top or the foot",
    ),
    ("q", "close the pane"),
    ("?", "show these keys"),
];
/// The title over the keys `?` shows.
const HELP_TITLE: &str = "Keys";
/// The first row of the keys `?` shows, under their title, in a pane with
/// the rows for both; a shorter pane shows the keys alone, from its top.
const HELP_ROW: u16 = 3;
/// What the status line says under the keys `?` shows, in the longest form
/// that fits.
const HELP_CLOSES: [&str; 3] = [
    "press any key to go back to the cards",
    "any key goes back",
    "any key",
];

/// What a text at the left of the status line is, which says when a narrow
/// line gives it up (ADR-205).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// What is picked, or where the stress grid is: its words before the
    /// comma stay longer than those after it.
    Pick,
    /// What else stands: `drilled 1`, `2 hidden`, `1 sorted`.
    Also,
    /// That another card is on its way.
    Opening,
    /// What a click does.
    Guide,
    /// A note.
    Note,
}

/// A text at the left of the status line: what it is, its words after the
/// gap before them, and its colour.
type Text = (Part, String, [u8; 3]);

/// The right of the status line (ADR-205): how many cards end below the
/// pane, then the keys that do something now.
struct Right {
    /// Two columns between its parts, or one where the line is narrow.
    wide: bool,
    /// The count in the words it has now; `None` where no card ends below.
    count: Option<String>,
    keys: Vec<KeyCap>,
}

impl Right {
    /// The columns it takes, the inset after it included.
    fn width(&self) -> usize {
        let gap = if self.wide { 2 } else { 1 };
        let count = self.count.iter().map(|c| c.chars().count());
        let keys = self.keys.iter();
        let keys = keys.map(|(cap, does)| cap.chars().count() + does.chars().count());
        let parts = usize::from(self.count.is_some()) + self.keys.len();
        count.chain(keys).sum::<usize>()
            + gap * parts.saturating_sub(1)
            + usize::from(tiles_mcp::card::PANE_MARGIN)
    }

    /// Gives up `key`.
    fn without(&mut self, key: KeyCap) {
        self.keys.retain(|k| *k != key);
    }
}

/// How the line says that `n` cards end below the pane: in full, in fewer
/// words, and at its least.
fn below_forms(n: usize) -> [String; 3] {
    let cards = if n == 1 { "card" } else { "cards" };
    [
        format!("↓ {n} more {cards}"),
        format!("↓ {n} more"),
        format!("↓ {n}"),
    ]
}

/// The keys that act on one card, which the status line offers while the
/// pointer is over it (ADR-205).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Offers {
    /// `s` steps its sort.
    sort: bool,
    /// `d` drills into one of its periods.
    drill: bool,
    /// `u` takes it a drill level back up.
    up: bool,
}

impl Offers {
    /// These keys and `other`'s.
    fn or(self, other: Self) -> Self {
        Self {
            sort: self.sort || other.sort,
            drill: self.drill || other.drill,
            up: self.up || other.up,
        }
    }
}
/// How long the start-up probe waits for the terminal's replies.
const PROBE_WAIT: Duration = Duration::from_millis(500);
/// How long a press may be on its way while the terminal draws another card:
/// past it, a terminal that answers no [`pane::FENCE`] is taken at its word.
const FENCE_WAIT: Duration = Duration::from_millis(500);
/// How long an ESC with nothing after it waits before it is the Escape key:
/// an arrow, a mouse report and a character typed with Alt held begin with
/// the same byte, and a terminal sends the rest of those at once. An ESC
/// and a byte that could begin a string wait as long before they are that
/// character typed with Alt held, since a string comes with its body.
const ESCAPE_WAIT: Duration = Duration::from_millis(50);
/// Most reads of input already there before another card is drawn.
const DRAIN_READS: usize = 64;
/// Why a card whose rows come from a source is not shown: the reason itself
/// may quote a row.
const NO_ROWS: &str = "its rows could not be fetched or drawn; draw the chart again with \
                       the chart tool to read why";
/// How often `--trace` samples memory and CPU time.
const SAMPLE_EVERY: Duration = Duration::from_secs(1);

/// The command line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Args {
    fixture: String,
    /// Where `--save` writes the dashboard (ADR-198).
    save: Option<PathBuf>,
    trace: Option<PathBuf>,
    /// The line to the MCP server that opened this pane (ADR-073), which
    /// only [`open::Start::words`] and [`without_line_env`] write into a
    /// command, so the usage text leaves it out.
    agent: Option<String>,
    /// The pane ends where it has no line, and where `agent` is not given
    /// [`open::LINE_ENV`] names it: the command a Ghostty split is given.
    linked: bool,
}

/// Why the pane's words name no one call to show.
const TAKES_ONE: &str = "pane takes one chart file, card id or saved dashboard";

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut fixture = None;
    let mut save = None;
    let mut trace = None;
    let mut agent = None;
    let mut linked = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--save" => {
                let file = it.next().filter(|f| !f.is_empty() && *f != "-");
                if save.is_some() {
                    return Err("--save takes one file".into());
                }
                save = Some(PathBuf::from(file.ok_or("--save needs a file")?.as_str()));
            }
            "--trace" => {
                trace = Some(PathBuf::from(
                    it.next().ok_or("--trace needs a file")?.as_str(),
                ));
            }
            "--agent" => {
                agent = Some(it.next().ok_or("--agent needs a line")?.clone());
            }
            "--linked" => linked = true,
            "-" => {
                return Err(
                    "the pane reads the keyboard on standard input; pass the call as a file".into(),
                );
            }
            flag if flag.starts_with('-') => return Err(crate::help::unexpected("pane", flag)),
            path if fixture.is_none() => fixture = Some(path.to_string()),
            _ => return Err(TAKES_ONE.into()),
        }
    }
    Ok(Args {
        fixture: fixture.ok_or(TAKES_ONE)?,
        save,
        trace,
        agent,
        linked,
    })
}

/// The call `input` names: a file's contents, or the call a card was drawn
/// from when `input` is no file but a card id. With `by_agent` a card id
/// never names a file, since the agent opens only a card its session drew
/// (ADR-073).
fn read_call(input: &str, by_agent: bool) -> Result<String, String> {
    if tiles_term::block::is_card_id(input) && (by_agent || !std::path::Path::new(input).exists()) {
        let cache = crate::serve::open_cache()?;
        return tiles_mcp::card::saved_call(&cache, input);
    }
    crate::read_input(input)
}

/// What the pane was asked to show: the chart call that draws it, the
/// saved dashboard it was read from, where the pane's words name one
/// (ADR-198), and the name that dashboard is saved under in the working
/// folder.
#[derive(Debug)]
struct Opened {
    json: String,
    doc: Option<Document>,
    name: Option<String>,
    /// The file named, as shown, and its text, by which a saved dashboard
    /// is known as saved here, and its queries or a chart call's are asked
    /// about first ([`own`]); `None` for a card read by its id.
    file: Option<(String, String)>,
}

impl Opened {
    /// The chart call a card was drawn from, read by its id.
    fn card(json: String) -> Self {
        Self {
            json,
            doc: None,
            name: None,
            file: None,
        }
    }

    /// The chart call in the file shown as `shown`.
    fn call_file(json: String, shown: String) -> Self {
        Self {
            file: Some((shown, json.clone())),
            ..Self::card(json)
        }
    }

    /// Whether the dashboard may be opened: a saved dashboard as
    /// [`own::admit`] says, a chart call file as [`own::admit_call`] says,
    /// and at once a card read by its id, which the person's own session
    /// drew. A file whose call is refused for what it holds, before any
    /// source is asked, is asked about no more than it asks a source: its
    /// refusal is the one line it gets (ADR-220).
    fn admitted(&self, own: &own::Own, ask: Option<own::Ask<'_>>) -> Result<bool, String> {
        if self.file.is_some() && Pending::read(&self.json).is_err() {
            return Ok(true);
        }
        match (&self.doc, &self.file) {
            (Some(doc), Some((shown, text))) => own::admit(doc, shown, text, own, ask),
            (None, Some((shown, _))) => own::admit_call(&self.json, shown, ask),
            (_, None) => Ok(true),
        }
    }
}

/// Asks `question` on the terminal and reads the line typed after it, a
/// byte at a time, so nothing typed after the line is taken from the pane.
fn ask_terminal(question: &str) -> Option<String> {
    use std::io::Write as _;

    let mut out = std::io::stdout();
    out.write_all(question.as_bytes()).ok()?;
    out.flush().ok()?;
    let stdin = std::io::stdin();
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match rustix::io::read(&stdin, &mut byte) {
            Ok(1) if byte[0] == b'\n' => break,
            Ok(1) if line.len() < 64 => line.push(byte[0]),
            // The rest of a long line, and a read a signal cut short.
            Ok(1) | Err(rustix::io::Errno::INTR) => {}
            Ok(_) | Err(_) => break,
        }
    }
    Some(String::from_utf8_lossy(&line).into_owned())
}

/// Reads what `input` names: for a person a saved dashboard, read strictly
/// (ADR-198), by its file or by the name it is saved under in `folder`,
/// the working folder, else what [`read_call`] reads. A file `input` names
/// comes first, then a dashboard saved under that name, then a card. A
/// pane the agent opened (`by_agent`) shows a card by its id, never a
/// saved dashboard. Whatever was read from a file is asked about before
/// its queries run ([`Opened::admitted`]); a card read by its id is not.
fn open_input(input: &str, by_agent: bool, folder: &std::path::Path) -> Result<Opened, String> {
    let path = std::path::Path::new(input);
    let shown = |file: &std::path::Path| {
        file.file_name()
            .map_or_else(|| input.to_string(), |n| n.to_string_lossy().into_owned())
    };
    if by_agent {
        if tiles_term::block::is_card_id(input) {
            return read_call(input, true).map(Opened::card);
        }
        return crate::read_input(input).map(|json| Opened::call_file(json, shown(path)));
    }
    let names_file = path.exists() && !path.is_dir();
    let named = (!names_file && saved::is_name(input))
        .then(|| saved::file_of(folder, input))
        .filter(|file| file.is_file());
    if named.is_none() && !names_file {
        if tiles_term::block::is_card_id(input) {
            return read_call(input, false).map(Opened::card);
        }
        if saved::is_name(input) {
            return Err(format!(
                "cannot open {input}: it is no file, and no dashboard is saved as {input} in \
                 this folder"
            ));
        }
    }
    let file = named.as_deref().unwrap_or(path);
    let shown = shown(file);
    let text = crate::read_input_within(&file.to_string_lossy(), document::MAX_DOCUMENT_BYTES)?;
    if saved::is_document(&text) {
        let doc = Document::read(&text).map_err(|e| format!("{shown}: {e}"))?;
        return Ok(Opened {
            json: doc.to_call(),
            doc: Some(doc),
            name: saved::name_of(folder, file),
            file: Some((shown, text)),
        });
    }
    if named.is_some() {
        // A file under a saved name is only ever a dashboard: why it does
        // not read as one, such as a file cut short.
        let why = Document::read(&text).err().map(|e| format!(": {e}"));
        return Err(format!(
            "{shown} is not a dashboard Tiles saved{}",
            why.unwrap_or_default()
        ));
    }
    if text.len() > tiles_intent::MAX_PAYLOAD_BYTES {
        return Err(format!(
            "{}: larger than the {} byte limit; send fewer rows",
            tiles_intent::ARGUMENTS,
            tiles_intent::MAX_PAYLOAD_BYTES
        ));
    }
    Ok(Opened::call_file(text, shown))
}

/// What the first frame says of the titles the day `doc` was saved dates
/// (ADR-198), where it has any: the rows under them are asked for now.
fn first_dated(doc: &Document) -> Option<String> {
    saved::dated(doc).map(|dated| format!("{dated}; the rows are asked for again now."))
}

/// Picks on `content` what `doc` saved as focused and hidden, unless the
/// cards cannot be drawn so; then a note says the pane shows them as the
/// call has them.
fn restore(content: &mut Content, doc: &Document, painter: &EnginePainter) -> Option<String> {
    let Content::Dashboard {
        call, shown, state, ..
    } = content
    else {
        return None;
    };
    let next = saved::state_of(&doc.placed_view(), call.intents.len());
    if next.is_empty() {
        return None;
    }
    let wanted = next.apply(&call.intents, painter.engine().forms());
    if call
        .lay_out_pane(&wanted, painter, &Look::default(), None)
        .is_err()
    {
        return Some(
            "The pane cannot draw what the file saved as focused and hidden, so it shows \
             every card as the call has it."
                .into(),
        );
    }
    *shown = wanted;
    *state = next;
    None
}

/// What the pane shows.
#[allow(clippy::large_enum_variant)] // One value per pane, made once.
enum Content {
    /// A chart call's cards, drawn from `state` as `shown`, the page
    /// standing at `page`.
    Dashboard {
        call: Call,
        shown: Vec<Intent>,
        state: State,
        page: Page,
    },
    /// The text grid, scrolled `offset` rows down its rows.
    Stress {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
        offset: usize,
    },
    /// A call's cards before their rows are here (ADR-220): each says what
    /// it waits for or, once `lost`, why it has none.
    Waiting { cards: Pending, lost: Option<Lost> },
}

/// Why a pane's first cards were left without rows: the reason, which may
/// quote a row, and the card it is about, by its place in the call, where
/// it is about one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Lost {
    why: String,
    card: Option<usize>,
}

/// What card `i` of `cards` says under its title: what it waits for, in
/// the call's own words and never a host, or, once the rows were `lost`,
/// why on the card that is about and that the others wait on it.
fn waits(cards: &Pending, lost: Option<&Lost>, i: usize) -> String {
    match lost {
        None => match cards.cards.get(i).map(|c| &c.from) {
            Some(RowsFrom::Omni(topic)) => format!("Asking Omni's {topic} topic for its rows…"),
            Some(RowsFrom::Warehouse) => "Asking the warehouse for its rows…".into(),
            Some(RowsFrom::File(name)) => format!("Reading its rows from {name}…"),
            Some(RowsFrom::Call) | None => "Drawn once the other cards have their rows.".into(),
        },
        Some(lost) if lost.card.unwrap_or(0) == i => one_line(&lost.why),
        Some(_) => "Not drawn, since another card could not be.".into(),
    }
}

/// Where the rows of `call`'s cards came from, in a few words of the
/// call's own: Omni by its topic and never its host, a file by its name, a
/// warehouse as its source names itself. None where the call holds them all.
fn sources(call: &Call) -> Option<String> {
    let (mut topics, mut files, mut others) = (Vec::new(), Vec::new(), Vec::new());
    let add = |list: &mut Vec<String>, name: String| {
        if !list.contains(&name) {
            list.push(name);
        }
    };
    for (request, origin) in call.requests.iter().zip(&call.origins) {
        if let Some(omni) = request.omni() {
            add(&mut topics, omni.topic.clone());
        } else if let Some(file) = request.file() {
            let name = file.path.rsplit(['/', '\\']).next().unwrap_or_default();
            add(&mut files, name.to_string());
        } else if request.warehouse().is_some() {
            add(
                &mut others,
                origin.clone().unwrap_or_else(|| "the warehouse".into()),
            );
        }
    }
    let mut named = Vec::new();
    match topics.as_slice() {
        [] => {}
        [topic] => named.push(format!("Omni topic {topic}")),
        topics => named.push(format!("{} Omni topics", topics.len())),
    }
    named.extend(others);
    match files.as_slice() {
        [] => {}
        [file] => named.push(file.clone()),
        files => named.push(format!("{} files", files.len())),
    }
    match named.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [one, other] => Some(format!("{one} and {other}")),
        named => Some(format!("{} sources", named.len())),
    }
}

/// `note` with where the rows came from (`from`) and the time they were
/// asked for (`asked`) after it, where that fits a note; without `from`
/// where only that fits; none where neither does, and the note stays as it
/// is.
fn noted(note: Option<&str>, from: Option<&str>, asked: &str) -> Option<String> {
    let at = format!("asked at {asked}");
    let line = |from: Option<&str>| {
        let parts = [note, from, Some(at.as_str())];
        let line = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        tiles_intent::text::sanitize(&line)
    };
    [line(from), line(None)]
        .into_iter()
        .find(|l| l.chars().count() <= tiles_intent::MAX_SUBTITLE_CHARS)
}

/// Writes on `call` where its fetched rows came from and when the pane
/// asked for them (`asked`, a time of day): after its dashboard's note, or
/// as a lone card's subtitle. A call that holds all its rows says nothing.
fn stamp(call: &mut Call, asked: &str) {
    if call.origins.iter().all(Option::is_none) {
        return;
    }
    let from = sources(call);
    match (&mut call.heading, call.intents.as_mut_slice()) {
        (Some(heading), _) => {
            if let Some(note) = noted(heading.note.as_deref(), from.as_deref(), asked) {
                heading.note = Some(note);
            }
        }
        (None, [only]) => {
            if let Some(note) = noted(only.subtitle.as_deref(), from.as_deref(), asked) {
                only.subtitle = Some(note);
            }
        }
        _ => {}
    }
}

/// Whether a drill of a card of `call` says under the card's title when it
/// asked: a lone card's does; a dashboard says when once, in its heading,
/// and cards side by side under no heading say it nowhere ([`stamp`]).
fn says_when(call: &Call) -> bool {
    call.heading.is_none() && call.intents.len() == 1
}

/// Reads a call, fetching the rows it names through `fetch`; in a build
/// with debug assertions, the stress grid when it holds
/// `"stress": "table"`.
fn content(json: &str, painter: &EnginePainter, fetch: &Fetch<'_>) -> Result<Content, String> {
    if let Some(v) = stress_of(json) {
        return stress(&v);
    }
    Call::read(json, painter, fetch)
        .map(Content::of)
        .map_err(|e| e.to_string())
}

/// Call `json`, where it asks for a stress scene in a build with debug
/// assertions.
fn stress_of(json: &str) -> Option<serde_json::Value> {
    if !cfg!(debug_assertions) {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .filter(|v| v.get("stress").is_some())
}

impl Content {
    /// The cards of `call`, with nothing picked, at the top of their page.
    fn of(call: Call) -> Self {
        Self::Dashboard {
            shown: call.intents.clone(),
            call,
            state: State::default(),
            page: Page::default(),
        }
    }
}

/// What the cards `content` shows read from their rows rather than from
/// what the call says, such as a last row drawn as a waterfall's closing
/// total (ADR-135), as one note for the status line at the first frame.
fn read_note(content: &Content, painter: &EnginePainter) -> Option<String> {
    let Content::Dashboard { shown, .. } = content else {
        return None;
    };
    let mut notes: Vec<String> = Vec::new();
    for note in shown.iter().flat_map(|i| painter.engine().read_notes(i)) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn stress(v: &serde_json::Value) -> Result<Content, String> {
    if v["stress"] != "table" {
        return Err("stress: the only stress scene is \"table\"".into());
    }
    let strings = |v: &serde_json::Value, key: &str| -> Result<Vec<String>, String> {
        v.as_array()
            .ok_or_else(|| format!("{key} must be a list of text"))?
            .iter()
            .map(|c| {
                c.as_str()
                    .map(tiles_intent::text::sanitize)
                    .ok_or_else(|| format!("{key} must be a list of text"))
            })
            .collect()
    };
    let header = strings(&v["columns"], "columns")?;
    if !(1..=STRESS_MAX_COLS).contains(&header.len()) {
        return Err(format!("columns: 1 to {STRESS_MAX_COLS} columns"));
    }
    let rows = v["rows"]
        .as_array()
        .ok_or("rows must be a list of rows")?
        .iter()
        .map(|r| strings(r, "each row"))
        .collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() || rows.len() > STRESS_MAX_ROWS {
        return Err(format!("rows: 1 to {STRESS_MAX_ROWS} rows"));
    }
    Ok(Content::Stress {
        header,
        rows,
        offset: 0,
    })
}

/// The line to the MCP server that opened this pane, when one did and is
/// still there.
type Link = RefCell<Option<link::Guest>>;

/// Fetches a card's rows and reads its call with them, on a thread.
type Job = Box<dyn FnOnce() -> Result<Call, Fail> + Send>;

/// Asks Omni for the rows of one query, on a thread.
type RowsJob = Box<dyn FnOnce() -> Result<Fetched, String> + Send>;

/// Makes the job that asks Omni for a drill's rows.
type Rows<'a> = dyn Fn(&OmniSource) -> RowsJob + 'a;

/// The job for a drill's rows where no source gives them: it answers at
/// once that there is none.
#[cfg(test)]
fn no_rows(_: &OmniSource) -> RowsJob {
    Box::new(|| Err("omni: no source".into()))
}

/// A clock that stands at fourteen minutes past nine.
#[cfg(test)]
fn at_914() -> String {
    "09:14".into()
}

/// Why a thread came back without a card's call.
struct Fail {
    /// The reason, which may quote a row unless it is this pane's own.
    why: String,
    /// The reason is this pane's own, so another pane may show the card.
    elsewhere: bool,
    /// The card it is about, by its place in the call, where it is about
    /// one.
    card: Option<usize>,
}

impl Fail {
    /// The same as the agent may read it.
    fn not(self) -> Not {
        if self.elsewhere {
            Not {
                why: one_line(&self.why),
                elsewhere: true,
            }
        } else {
            Not::of(&self.why, true)
        }
    }
}

/// A card's call as it was saved, for [`App::show`].
struct Saved {
    json: String,
    /// Its rows come from a source, so a failure may quote one.
    fetches: bool,
    /// Fetches them, where the source can be asked from another thread.
    job: Option<Job>,
}

/// A card whose rows are being fetched: the pane's first, its waiting
/// cards on screen (ADR-220), or another, with the one before it on screen.
struct Loading {
    /// The question that asked for it; none for the pane's first card.
    n: Option<u64>,
    id: String,
    saved: Saved,
    /// The time of day its rows were asked for.
    asked: String,
    /// When, for the trace.
    since: Instant,
    /// What the status line said at the pane's first frame, for its first
    /// cards; none for a card an agent opens.
    said: Option<Note>,
    /// Where its call arrives.
    got: std::sync::mpsc::Receiver<Result<Call, Fail>>,
    /// Ends once it did.
    wake: std::io::PipeReader,
}

/// A drill whose rows are being fetched, the card as it was on screen.
struct Drilling {
    /// The card drilled, by its place in the call.
    card: usize,
    request: tiles_intent::Request,
    /// Every period the card is inside, the new one last.
    within: Vec<(String, String)>,
    /// What the status line says once it is drawn.
    note: String,
    /// The time of day its rows were asked for, where the drilled card
    /// says it: a lone card's ([`says_when`]).
    asked: Option<String>,
    /// When, for the trace.
    since: Instant,
    /// Where its rows arrive.
    got: std::sync::mpsc::Receiver<Result<Fetched, String>>,
    /// Ends once they did.
    wake: std::io::PipeReader,
}

/// Why another card is not shown, as the agent may read it.
struct Not {
    why: String,
    /// The reason is this pane's own, so another pane may show the card.
    elsewhere: bool,
}

impl Not {
    /// Error `e` of a card, which fails in any pane; the reason itself where
    /// its rows are its own.
    fn of(e: &str, fetches: bool) -> Self {
        Self {
            why: if fetches { NO_ROWS.into() } else { one_line(e) },
            elsewhere: false,
        }
    }
}

/// Reads the call of the card with an id.
type Load<'a> = dyn Fn(&str) -> Result<Saved, Not> + 'a;

/// Runs an ask that holds the pane's own thread until a source answered
/// and returns what the terminal sent meanwhile, read with the pane's
/// parser ([`screen::Signals::watched`]): what closes the pane ends it
/// there, a `q` as [`OnQ`] says, with the lines the pane ends with about
/// the files saved under a name ([`kept_lines`]).
type Watch<'a> = dyn Fn(&mut Parser, OnQ, &[String], &mut dyn FnMut()) -> Vec<Event> + 'a;

/// A watch that reads no terminal: the ask alone.
#[cfg(test)]
fn unwatched(_: &mut Parser, _: OnQ, _: &[String], ask: &mut dyn FnMut()) -> Vec<Event> {
    ask();
    Vec::new()
}

/// Whether `event` is a key that closes the pane: `q`, Control-C or
/// Control-D.
fn closes(event: &Event) -> bool {
    matches!(
        event,
        Event::Key(Key::Char('q') | Key::Interrupt | Key::EndOfInput)
    )
}

/// What a `q` typed while a source holds the pane's own thread does, as it
/// would once the pane read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnQ {
    /// Closes the pane.
    Closes,
    /// The keys `?` shows are up: the first key closes them and does
    /// nothing else, `q` too (ADR-197), and a `q` after it closes the pane.
    ClosesKeys,
    /// A name is being typed after `w`: it is a letter of the name
    /// (ADR-198), until Escape leaves the name. After Enter, which may
    /// leave the name open with why it was not saved, a `q` is left to the
    /// pane's own thread.
    Typed,
}

impl OnQ {
    /// Whether `event`, read while the source is waited for, closes the
    /// pane there, and what a `q` after it does.
    fn takes(self, event: &Event) -> (bool, Self) {
        let q = matches!(event, Event::Key(Key::Char('q')));
        let ends = closes(event) && (!q || self == Self::Closes);
        let next = match (self, event) {
            (Self::Closes, Event::Key(Key::Char('?'))) => Self::ClosesKeys,
            (Self::ClosesKeys, Event::Key(_)) | (Self::Typed, Event::Key(Key::Escape)) => {
                Self::Closes
            }
            (on, _) => on,
        };
        (ends, next)
    }
}

/// The Omni the session uses, once the line said which.
type SessionOmni = RefCell<Option<agent::Omni>>;

/// Held by the thread that fetches a card's rows whenever it is in the
/// drawing library, and by the pane's own thread while a warehouse's answer
/// is read, and taken for good by a pane that ends ([`main`], and the watch
/// that ends one during a warehouse wait). The library frees what it keeps
/// for the whole process as the process ends (its font scanner, its shaping
/// caches), and a thread still in it then reads what was freed: the pane died
/// of SIGSEGV after it had given the screen back.
static DRAWS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// [`DRAWS`], held until dropped.
fn draws() -> std::sync::MutexGuard<'static, ()> {
    DRAWS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads call `json` on a thread of its own, with the rows `ask` gets, for
/// the pane's first cards and for a card an agent opens alike.
/// [`DRAWS`] is held from before the fonts are loaded until the call is read
/// and the painter is gone, but not while `ask` waits, which may take as long
/// as the source does. So rows that arrive as the pane ends are not read.
fn read_held(
    json: &str,
    ask: &dyn Fn(Query<'_>) -> Result<tiles_mcp::card::Fetched, String>,
) -> Result<Call, Fail> {
    let held = RefCell::new(Some(draws()));
    let fetch = |query: Query<'_>, _: Instant| {
        drop(held.take());
        let rows = ask(query);
        held.replace(Some(draws()));
        rows
    };
    let painter = EnginePainter::new().map_err(|why| Fail {
        why,
        elsewhere: false,
        card: None,
    })?;
    Call::read_naming(json, &painter, &fetch).map_err(|(card, e)| Fail {
        why: e.to_string(),
        elsewhere: false,
        card,
    })
}

/// Runs `job` on a thread: where what it gets arrives, and what ends once it
/// did. The thread ends with the process, so a pane that ends waits for none
/// that asks for rows, and only for one in the drawing library to leave it
/// ([`DRAWS`]); one whose answer nobody waits for any more is not heard.
fn fetch_on_thread<T: Send + 'static>(
    job: Box<dyn FnOnce() -> T + Send>,
) -> std::io::Result<(std::sync::mpsc::Receiver<T>, std::io::PipeReader)> {
    let (wake, done) = std::io::pipe()?;
    let (tx, got) = std::sync::mpsc::channel();
    std::thread::Builder::new().spawn(move || {
        let _ = tx.send(job());
        drop(done);
    })?;
    Ok((got, wake))
}

/// What the server asked of the pane.
enum Asked {
    /// Nothing that changes it.
    Nothing,
    /// To close.
    Close,
    /// To show a card, by the question's number and the card's id.
    Show(u64, String),
}

/// A dashboard's title as the pane keeps it at the top of the view once
/// the page has left its top (ADR-204).
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    /// The title alone, on one line ([`tiles_engine::Engine::pane_title`]).
    scene: Scene,
    /// The rows it covers at the top of the view.
    rows: u16,
}

/// The pane's whole state.
#[allow(clippy::struct_excessive_bools)] // Independent facts of the terminal.
struct App<'a> {
    painter: EnginePainter,
    /// Fetches a drill's rows through the source seam.
    fetch: &'a Fetch<'a>,
    content: Content,
    look: Look,
    /// The terminal detected at start, for reading a new cell size.
    terminal: Terminal,
    /// One cell in device pixels.
    cell: (u16, u16),
    /// The terminal's rows and columns.
    size: (u16, u16),
    /// Whether mouse reports are in pixels (mode 1016).
    pixels: bool,
    /// How a scroll shows a card moved, and each slot's picture's size in
    /// pixels as sent.
    moves: Moves,
    sizes: Vec<(u32, u32)>,
    slots: Vec<Slot>,
    /// The columns the cards need where the pane is narrower: none is
    /// drawn then, and the status line says so ([`App::narrow_bytes`]).
    narrow: Option<u16>,
    /// The dashboard's title for the top of the view; none where the pane
    /// has no heading or is under [`KEEP_ROWS`] rows.
    kept: Option<Kept>,
    /// The kept title's picture's size in pixels while the terminal holds
    /// it: a scroll then places it with no pixels ([`Moves::Place`]).
    kept_sent: Option<(u32, u32)>,
    /// Each slot's image id on screen.
    ids: Vec<u32>,
    /// Each slot whose picture the terminal may have dropped: kitty frees
    /// every picture with no placement when it frees one (`d=I`), so a
    /// card out of view then is sent again when it comes back.
    lost: Vec<bool>,
    /// The hover overlay on screen.
    overlay: Option<Overlay>,
    /// The keys `?` shows are on screen in place of the cards ([`HELP`]).
    help: bool,
    /// The pointer's last place in device pixels, which the keys act at.
    pointer: Option<(u32, u32)>,
    /// The pointer may be elsewhere than its last place (ADR-222): the pane
    /// lost the keyboard, or the terminal said the pointer left the window,
    /// and it has not reported since. No tooltip is drawn at that place
    /// until it does.
    astray: bool,
    /// The keys the status line on screen offers for the card under the
    /// pointer, which a pointer that moves to another card may change.
    offered: Cell<Offers>,
    /// A note for the status line, such as a card that refused its rows.
    note: Option<Note>,
    /// Whether the pane has the keyboard, once the terminal said so.
    focus: Option<bool>,
    /// It got the keyboard, and no press reached it then or since.
    arrived: bool,
    /// A press reached it since the last focus report.
    pressed: bool,
    /// The terminal keeps a press on a pane without the keyboard to itself.
    keeps_presses: bool,
    /// The id of the card shown, where an agent opened the pane.
    card: String,
    /// The card before it, its call and what was picked on it, if anything.
    before: Option<(String, Call, State)>,
    /// The card being loaded to take its place, or the pane's first.
    loading: Option<Loading>,
    /// The drill whose rows are being asked for.
    drilling: Option<Drilling>,
    /// Its rows are being asked for, which the status line says.
    opening: bool,
    /// The card on screen is about to go.
    leaving: bool,
    /// When another card was sent, until the terminal answers
    /// [`pane::FENCE`]: what it sends before that was made on the card
    /// before.
    fence: Option<Instant>,
    /// How many device attributes the terminal still owes.
    answers_due: u32,
    /// The terminal.
    tty: &'a dyn Tty,
    /// Reads another card's call.
    load: &'a Load<'a>,
    /// Makes the job that asks Omni for a drill's rows on a thread.
    rows: &'a Rows<'a>,
    /// Reads the terminal while this thread asks a warehouse.
    watch: &'a Watch<'a>,
    /// The time of day now, for a card that says when it asked.
    clock: &'a dyn Fn() -> String,
    /// An agent opened the pane: a first card left without rows ends it,
    /// and the agent is told.
    by_agent: bool,
    /// An error may quote a fetched row.
    quotes_rows: &'a Cell<bool>,
    /// The Omni the session uses.
    omni: &'a SessionOmni,
    order: wire::Order,
    /// The line to the MCP server that opened the pane, until it goes.
    agent: &'a Link,
    /// What `w` saves, and the name being typed for it.
    keeps: saved::Keep,
    trace: Arc<Trace>,
    update: u64,
}

/// The hover overlay on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Overlay {
    /// Its slot and hover target.
    target: (usize, usize),
    /// Its ring's image id; the tooltip's is this plus [`TIP_OFFSET`].
    id: u32,
    /// The tooltip's top in device pixels from its tile's top, which a
    /// scroll that keeps the mark under the pointer keeps.
    tip: i64,
}

/// Where an overlay's tooltip may go, in device pixels from its tile's
/// top.
#[derive(Debug, Clone, Copy)]
enum TipAt {
    /// Where the engine puts it, else on a spot where it shows whole, else
    /// held to the view's edge: for a hover or a click.
    Any,
    /// Where it shows whole, else nowhere: after a scroll brings a new
    /// mark under the pointer.
    Whole,
    /// Here, where it was, when it shows whole there, else nowhere: after
    /// a scroll that keeps the mark under the pointer, so it moves exactly
    /// with the page.
    Kept(i64),
}

/// One update's bytes, and what the trace says about it.
struct Update {
    bytes: Vec<u8>,
    cards: usize,
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::fast(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}

impl App<'_> {
    fn engine(&self) -> &tiles_engine::Engine {
        self.painter.engine()
    }

    /// Rows the cards may cover: all but the status line.
    fn card_rows(&self) -> u16 {
        self.size.0.saturating_sub(1)
    }

    fn base_look(&self) -> Look {
        Look {
            term_cols: self.size.1,
            term_rows: None,
            cell_px: (f32::from(self.cell.0), f32::from(self.cell.1)),
            frames: 0,
            session: None,
            ..self.look
        }
    }

    /// Lays every card out again for the pane's size.
    fn lay_out(&mut self) -> Result<(), String> {
        let look = self.base_look();
        self.look = look;
        let scale = look.scale;
        self.slots = match &self.content {
            Content::Dashboard {
                call, shown, state, ..
            } => {
                // The page's plots give rows where that makes it fit
                // the rows above the status line (ADR-204).
                let view = Some(self.card_rows());
                let (laid, order) = call
                    .lay_out_pane(shown, &self.painter, &look, view)
                    .map_err(|e| e.to_string())?;
                // A card that hides series or sorts its categories is laid
                // out again in its place as a click lays it, against the
                // card it keeps its colours from, so a new size leaves each
                // series or category its colour too (ADR-214): the card as
                // it is shown, so one that kept its picture where the state
                // asked for another keeps that picture's colours.
                let forms = self.engine().forms();
                let whole = state.whole_as(&call.intents, forms, shown);
                let mut order = order.into_iter();
                laid.cards
                    .into_iter()
                    .map(|c| {
                        let intent = c.align.and_then(|_| order.next());
                        let mut slot = Slot {
                            intent,
                            align: c.align,
                            at: c.at,
                            cells: c.cells,
                            hits: Vec::new(),
                            legend: Vec::new(),
                            scene: c.scene,
                        };
                        if let Some(k) = intent {
                            let kept = whole
                                .get(&k)
                                .and_then(|all| self.lay(&slot, &shown[k], Some(all)));
                            let scene = kept.unwrap_or(slot.scene);
                            slot.scene = self.treat(&shown[k], scene, state.focus.as_ref());
                        }
                        slot.hits = tiles_engine::hit::hit_map(&slot.scene, scale);
                        slot.legend = self.painter.engine().legend(&slot.scene, scale);
                        slot
                    })
                    .collect()
            }
            Content::Waiting { cards, lost } => {
                let says: Vec<String> = (0..cards.cards.len())
                    .map(|i| waits(cards, lost.as_ref(), i))
                    .collect();
                let wait = |i: usize| {
                    let says = says.get(i).map_or("", String::as_str);
                    if lost.is_some() {
                        Wait::Failed(says)
                    } else {
                        Wait::Loading(says)
                    }
                };
                let laid = cards.lay_out_pane(&self.painter, &look, wait);
                laid.cards
                    .into_iter()
                    .map(|c| Slot {
                        intent: None,
                        align: None,
                        at: c.at,
                        cells: c.cells,
                        hits: Vec::new(),
                        legend: Vec::new(),
                        scene: c.scene,
                    })
                    .collect()
            }
            Content::Stress { .. } => {
                let scene = self.stress_scene()?;
                let rows = cell_rows(scene.height, look.cell_height_css());
                vec![Slot {
                    intent: None,
                    align: None,
                    at: (0, 0),
                    cells: (look.term_cols.saturating_sub(1).max(1), rows),
                    hits: Vec::new(),
                    legend: Vec::new(),
                    scene,
                }]
            }
        };
        self.ids = (0..self.slots.len())
            .map(|i| FIRST_ID + 2 * u32::try_from(i).unwrap_or(0))
            .collect();
        self.sizes = vec![(0, 0); self.slots.len()];
        self.lost = vec![false; self.slots.len()];
        self.overlay = None;
        let (rows, view) = (scroll::page_rows(&self.slots), self.card_rows());
        if let Content::Dashboard { page, .. } = &mut self.content {
            page.clamp(rows, view);
        }
        if let Some(scene) = self.heading_scene() {
            self.slots[0].scene = scene;
        }
        self.narrow = self.needs();
        self.kept = self.kept_title();
        self.kept_sent = None;
        Ok(())
    }

    /// The dashboard's title for the top of the view, as the pane's size
    /// has it: none without a heading, in a pane under [`KEEP_ROWS`] rows
    /// or one too narrow for its cards.
    fn kept_title(&self) -> Option<Kept> {
        let Content::Dashboard { call, .. } = &self.content else {
            return None;
        };
        let heading = call.heading.as_ref()?;
        let slot = self
            .slots
            .first()
            .filter(|s| s.intent.is_none() && s.align.is_none())?;
        if self.size.0 < KEEP_ROWS || self.narrow.is_some() {
            return None;
        }
        let cell = self.look.cell_height_css().clamp(1.0, 200.0);
        let opts = tiles_engine::Options {
            width: slot.scene.width,
            theme: self.look.theme,
            cell_height: Some(cell),
        };
        let scene = self.engine().pane_title(&heading.title, &opts);
        Some(Kept {
            rows: cell_rows(scene.height, cell),
            scene,
        })
    }

    /// The rows at the top of the view the kept title covers with the page
    /// `offset` rows down: none while the page stands at its top, where
    /// the heading shows whole.
    fn kept_rows(&self, offset: u16) -> u16 {
        self.kept
            .as_ref()
            .filter(|_| offset > 0)
            .map_or(0, |k| k.rows)
    }

    /// The bytes that show the kept title on the view's first rows: its
    /// picture, or where the terminal still holds that, its placement
    /// alone.
    fn kept_bytes(&mut self) -> Result<Vec<u8>, String> {
        let (Some(kept), Some(slot)) = (&self.kept, self.slots.first()) else {
            return Ok(Vec::new());
        };
        let mut out = pane::move_to(0, slot.at.0).into_bytes();
        let at = kitty::Placement {
            placement: PLACEMENT,
            x_px: 0,
            y_px: 0,
            z: Z_CARD,
        };
        if let Some((w, h)) = self.kept_sent.filter(|_| self.moves == Moves::Place) {
            out.extend(kitty::place_rect(
                TITLE_ID,
                at,
                kitty::Crop { x: 0, y: 0, w, h },
            ));
            return Ok(out);
        }
        let frame = self
            .engine()
            .frame_at(&kept.scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        let width = u32::try_from(frame.width).unwrap_or(0);
        let height = u32::try_from(frame.height).unwrap_or(0);
        out.extend(kitty::show_rgba_zlib(
            TITLE_ID,
            width,
            height,
            &zlib(&frame.rgba),
            at,
        ));
        self.kept_sent = Some((width, height));
        Ok(out)
    }

    /// The bytes that hand the terminal the kept title's picture without
    /// showing it, where a scroll places pictures again ([`Moves::Place`]):
    /// the first scroll off the page's top then sends no pixels.
    fn kept_held(&mut self) -> Result<Vec<u8>, String> {
        let Some(kept) = self.kept.as_ref().filter(|_| self.moves == Moves::Place) else {
            return Ok(Vec::new());
        };
        let frame = self
            .engine()
            .frame_at(&kept.scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        let width = u32::try_from(frame.width).unwrap_or(0);
        let height = u32::try_from(frame.height).unwrap_or(0);
        self.kept_sent = Some((width, height));
        Ok(kitty::transmit_rgba_zlib(
            TITLE_ID,
            width,
            height,
            &zlib(&frame.rgba),
        ))
    }

    /// The bytes that take the kept title off the view: its placement
    /// alone where a scroll places pictures again, so its picture stays
    /// for the next time, else its picture.
    fn kept_gone(&mut self) -> Vec<u8> {
        if self.moves == Moves::Place {
            kitty::delete_placement(TITLE_ID, PLACEMENT)
        } else {
            self.kept_sent = None;
            self.delete(TITLE_ID)
        }
    }

    /// The columns from the pane's left edge to the right edge of its
    /// widest card, where that is past the pane's width. A card is laid
    /// out no narrower than the engine draws one ([`tiles_engine::MIN_WIDTH`],
    /// or its form's own least), so a pane narrower than that would cut
    /// it on the right.
    fn needs(&self) -> Option<u16> {
        let cell = f32::from(self.cell.0.max(1));
        let right = self
            .slots
            .iter()
            .map(|s| f32::from(s.at.0) * cell + s.scene.width * self.look.scale)
            .fold(0.0, f32::max);
        let cols = cell_rows(right, cell);
        (cols > self.size.1).then_some(cols)
    }

    /// The cards the pane draws: every slot, or none where it is too
    /// narrow for them.
    fn drawn(&self) -> usize {
        if self.narrow.is_some() {
            0
        } else {
            self.slots.len()
        }
    }

    /// The status line of a pane too narrow for its cards: that it is, and
    /// the columns they need, in the longest form that fits; `q` at the
    /// right where there is room.
    fn narrow_bytes(&self, need: u16) -> Vec<u8> {
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted) = (rgb(pal.ink), rgb(pal.muted));
        let room = usize::from(self.size.1.saturating_sub(1));
        let forms = [
            format!("the pane is too narrow for the card: widen it to {need} columns"),
            format!("too narrow: widen to {need} columns"),
            format!("too narrow: needs {need} columns"),
            format!("too narrow: {need} columns"),
            format!("needs {need} columns"),
            format!("{need} columns"),
            format!("{need} cols"),
            need.to_string(),
        ];
        let inset = " ".repeat(usize::from(tiles_mcp::card::PANE_MARGIN));
        let (inset, text) = forms
            .iter()
            .find(|f| inset.len() + f.len() <= room)
            .map_or(("", forms[forms.len() - 1].as_str()), |f| {
                (inset.as_str(), f.as_str())
            });
        let left = [pane::Span::new(inset, muted), pane::Span::new(text, ink)];
        let right = [
            pane::Span {
                bg: Some(rgb(pal.grid)),
                ..pane::Span::new(KEY_CLOSE.0, ink)
            },
            pane::Span::new(KEY_CLOSE.1, muted),
            pane::Span::new(inset, muted),
        ];
        pane::status_spans(self.size.0.saturating_sub(1), self.size.1, &left, &right).into_bytes()
    }

    /// The heading slot's scene for the state as it stands, the focused
    /// value's chip on it (ADR-070); `None` when the pane has no heading.
    fn heading_scene(&self) -> Option<Scene> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return None;
        };
        let heading = call.heading.as_ref()?;
        let slot = self
            .slots
            .first()
            .filter(|s| s.intent.is_none() && s.align.is_none())?;
        let opts = tiles_engine::Options {
            // The width the painter laid the heading out at.
            width: slot.scene.width,
            theme: self.look.theme,
            cell_height: Some(self.look.cell_height_css().clamp(1.0, 200.0)),
        };
        let chip = state.focus.as_ref().map(|f| tiles_engine::pane::Chip {
            column: &f.column,
            value: &f.value,
        });
        Some(
            self.engine()
                .pane_heading(&heading.title, heading.note.as_deref(), chip, &opts),
        )
    }

    /// The page: the theme's page colour stretched over the whole window
    /// under the text and the cards ([`kitty::fill`]).
    fn page_bytes(&self) -> Vec<u8> {
        let c = self.engine().tokens().palette(self.look.theme).page();
        let mut out = pane::move_to(0, 0).into_bytes();
        out.extend(kitty::fill(
            PAGE_ID,
            [c.r, c.g, c.b, 255],
            self.size.1.max(1),
            self.size.0.max(1),
            Z_PAGE,
        ));
        out
    }

    fn stress_scene(&self) -> Result<Scene, String> {
        let Content::Stress {
            header,
            rows,
            offset,
        } = &self.content
        else {
            return Err("not the stress scene".into());
        };
        let shown: Vec<Vec<String>> = (0..STRESS_ROWS.min(rows.len()))
            .map(|i| rows[(offset + i) % rows.len()].clone())
            .collect();
        let look = self.base_look();
        let width = look
            .width_css(look.term_cols.saturating_sub(1).max(1))
            .clamp(tiles_engine::MIN_WIDTH, tiles_engine::MAX_WIDTH);
        self.engine()
            .text_grid(
                header,
                &shown,
                &tiles_engine::Options {
                    width,
                    theme: look.theme,
                    cell_height: Some(look.cell_height_css().clamp(1.0, 200.0)),
                },
            )
            .map_err(|e| e.to_string())
    }

    /// How far down its page the dashboard stands; a stress grid stands
    /// at its top.
    fn page(&self) -> Page {
        match &self.content {
            Content::Dashboard { page, .. } => *page,
            Content::Stress { .. } | Content::Waiting { .. } => Page::default(),
        }
    }

    /// The rows of slot `i` in view above the status line.
    fn shown(&self, i: usize) -> Option<scroll::Shown> {
        let slot = &self.slots[i];
        if slot.at.0 >= self.size.1 || self.narrow.is_some() {
            return None;
        }
        // The kept title covers the view's first rows: a card shows from
        // under it, and the heading it stands for not at all, so the title
        // is never on the view twice.
        let offset = self.page().offset;
        let kept = self.kept_rows(offset);
        if kept > 0 && slot.intent.is_none() && slot.align.is_none() {
            return None;
        }
        scroll::shown(
            slot.at.1,
            slot.cells.1,
            offset.saturating_add(kept),
            self.card_rows().saturating_sub(kept),
        )
        .map(|s| scroll::Shown {
            row: s.row + kept,
            ..s
        })
    }

    /// The bytes that send slot `i` as image `id` and show its rows in
    /// view: a dashboard card's whole picture, placed in part, where a
    /// scroll places it again ([`Moves::Place`]), else a picture of those rows alone, or
    /// nothing when none of it shows.
    fn card_bytes(&mut self, i: usize, id: u32) -> Result<Vec<u8>, String> {
        let place = self.moves == Moves::Place && matches!(self.content, Content::Dashboard { .. });
        // A pane too narrow for its cards draws none of them.
        let unseen = self.slots[i].at.0 >= self.size.1 || self.narrow.is_some();
        if unseen || (self.shown(i).is_none() && !place) {
            return Ok(Vec::new());
        }
        let frame = self
            .engine()
            .frame_at(&self.slots[i].scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        let width = u32::try_from(frame.width).unwrap_or(0);
        let height = u32::try_from(frame.height).unwrap_or(0);
        let rgba = tiles_term::image::Rgba::new(width, height, frame.rgba)
            .ok_or("the engine drew a frame of the wrong size")?;
        self.sizes[i] = (width, height);
        if place {
            let mut out = kitty::transmit_rgba_zlib(id, width, height, &zlib(&rgba.data));
            self.lost[i] = false;
            out.extend(self.place_bytes(i, id));
            return Ok(out);
        }
        let Some((row, crop)) = self.rect(i) else {
            return Ok(Vec::new());
        };
        let rgba = rgba.rows(crop.y, crop.h);
        let mut out = pane::move_to(row, self.slots[i].at.0).into_bytes();
        out.extend(kitty::show_rgba_zlib(
            id,
            rgba.width,
            rgba.height,
            &zlib(&rgba.data),
            kitty::Placement {
                placement: PLACEMENT,
                x_px: 0,
                y_px: 0,
                z: Z_CARD,
            },
        ));
        Ok(out)
    }

    /// The view row and the part of slot `i`'s picture, as last drawn,
    /// that show its rows in view.
    fn rect(&self, i: usize) -> Option<(u16, kitty::Crop)> {
        let shown = self.shown(i)?;
        Some((shown.row, scroll::rect(shown, self.sizes[i], self.cell.1)?))
    }

    /// The bytes that place the rows in view of slot `i`'s picture, sent
    /// whole as image `id`, with a source rectangle: no pixels; empty when
    /// none of it shows.
    fn place_bytes(&self, i: usize, id: u32) -> Vec<u8> {
        let Some((row, crop)) = self.rect(i) else {
            return Vec::new();
        };
        let mut out = pane::move_to(row, self.slots[i].at.0).into_bytes();
        out.extend(kitty::place_rect(
            id,
            kitty::Placement {
                placement: PLACEMENT,
                x_px: 0,
                y_px: 0,
                z: Z_CARD,
            },
            crop,
        ));
        out
    }

    /// What is picked, or where the stress grid is, as the status line says
    /// it: each text in `picked`'s colour or `muted`.
    fn picked_texts(&self, picked: [u8; 3], muted: [u8; 3]) -> Vec<Text> {
        let mut out = Vec::new();
        match &self.content {
            Content::Dashboard { state, shown, .. } if !state.is_empty() => {
                // The value itself shows only as pixels, in the heading's
                // chip: no label from a card's rows is terminal text.
                if let Some(s) = &state.focus {
                    let n = board::focused(shown, &s.value);
                    let cards = if n == 1 { "card" } else { "cards" };
                    let text = format!("   1 value highlighted, {n} {cards}");
                    out.push((Part::Pick, text, picked));
                }
                let levels: usize = state.drills.values().map(Vec::len).sum();
                if levels > 0 {
                    out.push((Part::Also, format!("  drilled {levels}"), muted));
                }
                let hidden: usize = state
                    .hidden
                    .values()
                    .map(std::collections::BTreeSet::len)
                    .sum();
                if hidden > 0 {
                    out.push((Part::Also, format!("  {hidden} hidden"), muted));
                }
                if !state.sorts.is_empty() {
                    out.push((Part::Also, format!("  {} sorted", state.sorts.len()), muted));
                }
            }
            Content::Stress { offset, rows, .. } => {
                out.push((
                    Part::Pick,
                    format!(
                        "   rows {}–{} of {}, wheel scrolls",
                        offset + 1,
                        (offset + STRESS_ROWS.min(rows.len()) - 1) % rows.len() + 1,
                        rows.len()
                    ),
                    muted,
                ));
            }
            Content::Dashboard { .. } | Content::Waiting { .. } => {}
        }
        out
    }

    /// The cards that end below the pane's last row, cut by it or wholly
    /// under it, which the status line counts (ADR-205).
    fn below(&self) -> usize {
        if !self.scrolls() {
            return 0;
        }
        let foot = u32::from(self.page().offset) + u32::from(self.card_rows());
        let ends = |s: &&Slot| u32::from(s.at.1) + u32::from(s.cells.1);
        self.slots
            .iter()
            .filter(|s| s.intent.is_some() && ends(s) > foot)
            .count()
    }

    /// Whether the dashboard is taller than the pane, so the arrows and the
    /// wheel move it.
    fn scrolls(&self) -> bool {
        matches!(self.content, Content::Dashboard { .. })
            && Page::most(scroll::page_rows(&self.slots), self.card_rows()) > 0
    }

    /// The keys that act on card `card`.
    fn offers_on(&self, card: usize) -> Offers {
        let Content::Dashboard {
            call, shown, state, ..
        } = &self.content
        else {
            return Offers::default();
        };
        let levels = state.drills.get(&card);
        let request = levels
            .and_then(|l| l.last())
            .map_or_else(|| call.requests.get(card), |d| Some(&d.request));
        Offers {
            sort: shown.get(card).is_some_and(state::sorts),
            drill: request.is_some_and(state::drills),
            up: levels.is_some(),
        }
    }

    /// The keys that act on the card under the pointer: none where it is
    /// over no card, or the pane draws none.
    fn offers(&self) -> Offers {
        self.pointer
            .and_then(|(x, y)| self.card_at(x, y))
            .map_or_else(Offers::default, |card| self.offers_on(card))
    }

    /// The keys that act on any card of the pane.
    fn offers_anywhere(&self) -> Offers {
        let cards = self.slots.iter().filter_map(|s| s.intent);
        cards.fold(Offers::default(), |all, card| all.or(self.offers_on(card)))
    }

    /// The keys that do something now, for the right of the status line
    /// (ADR-205): the arrows where the page scrolls, those of `offers`,
    /// `r` once something is picked, `w` over a dashboard, `?` for every key
    /// (ADR-197), and `q`.
    fn keys(&self, offers: Offers) -> Vec<KeyCap> {
        let picked = matches!(&self.content, Content::Dashboard { state, .. } if !state.is_empty());
        [
            (self.scrolls(), KEY_SCROLL),
            (offers.sort, KEY_SORT),
            (offers.drill, KEY_DRILL),
            (offers.up, KEY_UP),
            (picked, KEY_RESET),
            (matches!(self.content, Content::Dashboard { .. }), KEY_SAVE),
            (true, KEY_HELP),
            (true, KEY_CLOSE),
        ]
        .into_iter()
        .filter_map(|(on, key)| on.then_some(key))
        .collect()
    }

    /// The status line (ADR-070, ADR-205), in the theme's colours. At the
    /// left what the user picked or what a click does, then any note; at
    /// the right how many cards end below the pane and the keys that do
    /// something now. It names no card and no file. Under the keys `?`
    /// shows it says how to close them ([`App::help_status`]).
    fn status_bytes(&self) -> Vec<u8> {
        // The name prompt and the keys `?` shows are never up together:
        // any key closes the keys before `w` can ask ([`App::help_takes`]),
        // and a name being typed takes `?` as its own ([`App::typed`]).
        if let Some(name) = self.keeps.typing() {
            self.offered.set(Offers::default());
            return self.prompt_bytes(name);
        }
        if self.help {
            self.offered.set(Offers::default());
            return self.help_status();
        }
        if let Some(need) = self.narrow {
            self.offered.set(Offers::default());
            return self.narrow_bytes(need);
        }
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted) = (rgb(pal.ink), rgb(pal.muted));
        let mut texts = self.picked_texts(rgb(pal.accent.mix(pal.ink, 0.45)), muted);
        let guide = self.guide();
        if self.opening {
            let words = if matches!(self.content, Content::Waiting { .. }) {
                "   loading the rows…"
            } else {
                "   opening another card…"
            };
            texts.push((Part::Opening, words.into(), ink));
        }
        if let Some(guide) = guide {
            let colour = if self.arrived { ink } else { muted };
            texts.push((Part::Guide, guide.0.into(), colour));
        }
        if let Some(note) = &self.note {
            texts.push((Part::Note, format!("   {}", note.long), ink));
        }
        let offers = self.offers();
        self.offered.set(offers);
        let right = self.fit(&mut texts, guide, offers);
        let inset = " ".repeat(usize::from(tiles_mcp::card::PANE_MARGIN));
        let mut left = vec![pane::Span::new(&inset, muted)];
        // Each text opens with the gap before it, which the first needs not.
        left.extend(texts.iter().enumerate().map(|(i, (_, text, colour))| {
            let text = if i == 0 {
                text.trim_start()
            } else {
                text.as_str()
            };
            pane::Span::new(text, *colour)
        }));
        let gap = if right.wide { "  " } else { " " };
        let mut keys = Vec::new();
        if let Some(count) = &right.count {
            keys.push(pane::Span::new(count, ink));
        }
        for (cap, does) in &right.keys {
            if !keys.is_empty() {
                keys.push(pane::Span::new(gap, muted));
            }
            keys.push(pane::Span {
                bg: Some(rgb(pal.grid)),
                ..pane::Span::new(cap, ink)
            });
            keys.push(pane::Span::new(does, muted));
        }
        keys.push(pane::Span::new(&inset, muted));
        pane::status_spans(self.size.0.saturating_sub(1), self.size.1, &left, &keys).into_bytes()
    }

    /// The status line while a name is typed after `w` (ADR-198): `save as`
    /// and the name, any note after it, and at the right what Enter and
    /// Escape do. A line too narrow for all of it gives up the keys, then
    /// the note's words that do not fit, and shows the name's end.
    fn prompt_bytes(&self, name: &str) -> Vec<u8> {
        const ASKS: &str = "save as ";
        const CURSOR: &str = "\u{258f}";
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted) = (rgb(pal.ink), rgb(pal.muted));
        let room = usize::from(self.size.1).saturating_sub(1);
        let right = Right {
            wide: true,
            count: None,
            keys: vec![KEY_ENTER, KEY_ESCAPE],
        };
        // The name's end, where the line holds less than all of it; and
        // nothing before it on a line that would hold only a few of its
        // characters after `save as`.
        let chars = name.chars().count();
        let margin = usize::from(tiles_mcp::card::PANE_MARGIN);
        let lead = margin + ASKS.len();
        let (inset, asks) = if room.saturating_sub(lead + 1) >= chars.min(12) {
            (margin, ASKS)
        } else {
            (0, "")
        };
        let most = room.saturating_sub(inset + asks.len() + 1).max(1);
        let shown: String = if chars > most {
            let tail: String = name.chars().skip(chars + 1 - most).collect();
            format!("…{tail}")
        } else {
            name.to_string()
        };
        let asked = inset + asks.len() + shown.chars().count() + 1;
        let keys_fit = asked + 2 + right.width() <= room;
        let beside = if keys_fit { 2 + right.width() } else { 0 };
        let note = self
            .note
            .as_ref()
            .map(|n| n.fit(room.saturating_sub(asked + beside)))
            .unwrap_or_default();
        let pad = " ".repeat(inset);
        let left = [
            pane::Span::new(&pad, muted),
            pane::Span::new(asks, muted),
            pane::Span::new(&shown, ink),
            pane::Span::new(CURSOR, ink),
            pane::Span::new(&note, muted),
        ];
        let mut keys = Vec::new();
        for (cap, does) in &right.keys {
            if !keys.is_empty() {
                keys.push(pane::Span::new("  ", muted));
            }
            keys.push(pane::Span {
                bg: Some(rgb(pal.grid)),
                ..pane::Span::new(cap, ink)
            });
            keys.push(pane::Span::new(does, muted));
        }
        let edge = " ".repeat(margin);
        keys.push(pane::Span::new(&edge, muted));
        pane::status_spans(self.size.0.saturating_sub(1), self.size.1, &left, &keys).into_bytes()
    }

    /// Fits the status line to the pane's width (ADR-205): shortens
    /// `texts`, its left side, where it must, and returns its right side.
    /// A line too narrow for all of it gives up one part at a time: the
    /// guide's long form, `w` (ADR-198), `?` (ADR-197), the room between
    /// the keys and the count's `cards`, then `↑↓`, `s`, `d`, `u`, the
    /// count's `more` and `r`; then,
    /// at the left, what else stands, the pick's words after its comma, the
    /// guide, the pick, the note's words that do not fit, and that a card
    /// is opening; and last the count and `q`. Nothing is cut inside a
    /// word.
    fn fit(&self, texts: &mut Vec<Text>, guide: Option<Guide>, offers: Offers) -> Right {
        let room = usize::from(self.size.1).saturating_sub(1);
        let inset = usize::from(tiles_mcp::card::PANE_MARGIN);
        let left = |texts: &[Text]| {
            let lead = texts
                .first()
                .map_or(0, |t| t.1.len() - t.1.trim_start().len());
            inset + texts.iter().map(|t| t.1.chars().count()).sum::<usize>() - lead
        };
        let fits = |texts: &[Text], right: &Right| left(texts) + 2 + right.width() <= room;
        let at = |texts: &[Text], part: Part| texts.iter().rposition(|t| t.0 == part);
        let below = below_forms(self.below());
        let count = |form: usize| (self.below() > 0).then(|| below[form].clone());
        // The guide keeps one form wherever the pointer is and however far
        // the page is scrolled: the one that fits beside every key a card
        // of this pane may add and the widest count. `?` is not among
        // them: it goes before the guide shortens for it.
        let cards = self.slots.iter().filter(|s| s.intent.is_some()).count();
        let mut widest = Right {
            wide: true,
            count: self.scrolls().then(|| below_forms(cards)[0].clone()),
            keys: self.keys(self.offers_anywhere().or(offers)),
        };
        widest.without(KEY_HELP);
        if let (Some(guide), Some(i)) = (guide, at(texts, Part::Guide))
            && !fits(texts, &widest)
        {
            texts[i].1 = guide.1.into();
        }
        let mut right = Right {
            wide: true,
            count: count(0),
            keys: self.keys(offers),
        };
        for step in 0..16 {
            if fits(texts, &right) {
                break;
            }
            match step {
                // The right side, down to the count and `q`: first `w`,
                // which `?` lists, then `?`, which opens the keys whether
                // or not the line shows it.
                0 => right.without(KEY_SAVE),
                1 => right.without(KEY_HELP),
                2 => (right.wide, right.count) = (false, count(1)),
                3 => right.without(KEY_SCROLL),
                4 => right.without(KEY_SORT),
                5 => right.without(KEY_DRILL),
                6 => right.without(KEY_UP),
                7 => right.count = count(2),
                8 => right.without(KEY_RESET),
                // The left side.
                9 => {
                    while !fits(texts, &right)
                        && let Some(i) = at(texts, Part::Also)
                    {
                        texts.remove(i);
                    }
                }
                10 => {
                    if let Some(i) = at(texts, Part::Pick)
                        && let Some(comma) = texts[i].1.rfind(',')
                    {
                        texts[i].1.truncate(comma);
                    }
                    if let Some(i) = at(texts, Part::Opening) {
                        texts[i].1 = if matches!(self.content, Content::Waiting { .. }) {
                            "   loading…".into()
                        } else {
                            "   opening…".into()
                        };
                    }
                }
                11 => texts.retain(|t| t.0 != Part::Guide),
                12 => texts.retain(|t| t.0 != Part::Pick),
                13 => {
                    if let (Some(note), Some(i)) = (&self.note, at(texts, Part::Note)) {
                        // A note that opens the line has no gap before it.
                        let gap = if i == 0 {
                            texts[i].1.len() - texts[i].1.trim_start().len()
                        } else {
                            0
                        };
                        let others = left(&texts[..i]) + 2;
                        texts[i].1 = note.fit((room + gap).saturating_sub(others + right.width()));
                        texts.retain(|t| !t.1.is_empty());
                    }
                }
                14 => texts.retain(|t| t.0 != Part::Opening),
                // And the count, so that `q` is the last to go.
                _ => right.count = None,
            }
        }
        right
    }

    /// What a click does now, for the status line.
    fn guide(&self) -> Option<Guide> {
        let Content::Dashboard { state, .. } = &self.content else {
            return None;
        };
        if self.opening {
            return None;
        }
        if self.arrived {
            Some(HINT_HERE)
        } else if self.away() {
            Some(HINT_AWAY)
        } else if !state.is_empty() {
            None
        } else if self.keeps_presses && self.focus.is_none() {
            Some(HINT_MAYBE)
        } else if self.slots.iter().filter(|s| s.intent.is_some()).count() > 1 {
            Some(HINT)
        } else {
            Some(HINT_ONE)
        }
    }

    /// Whether a press on the pane would only give it the keyboard.
    fn away(&self) -> bool {
        self.keeps_presses && self.focus == Some(false)
    }

    /// The pane got the keyboard, or lost it. `press` says whether a press
    /// that came with it is next: one that reached the pane is a click like
    /// any other, and only one the terminal kept needs a word.
    fn focused(&mut self, on: bool, press: bool) -> Result<Option<Update>, String> {
        let before = (self.guide(), self.away());
        // Only where a press may have been kept is it worth a word.
        self.arrived = on
            && self.keeps_presses
            && if self.focus == Some(true) {
                self.arrived
            } else {
                !self.pressed && !press
            };
        self.focus = Some(on);
        self.pressed = false;
        // A pane that lost the keyboard may have lost the pointer with it,
        // which most terminals do not say: its tooltip goes (ADR-222).
        self.astray |= !on;
        let stale = !on && self.overlay.is_some();
        let said = (self.guide(), self.away()) != before;
        if !said && !stale {
            return Ok(None);
        }
        self.begin("focus");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        if stale {
            self.set_overlay(None, "focus", false, &mut bytes)?;
        } else if self.away() != before.1
            && let Some(overlay) = self.overlay
        {
            // The tooltip says what a click does.
            self.set_overlay(Some(overlay.target), "focus", false, &mut bytes)?;
        }
        if said {
            bytes.extend(self.status_bytes());
        }
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards: 0 }))
    }

    /// The terminal said the pointer left the window: the tooltip goes, and
    /// none is drawn until the pointer reports again (ADR-222). `None` when
    /// no tooltip is on screen.
    fn left(&mut self) -> Result<Option<Update>, String> {
        self.astray = true;
        if self.overlay.is_none() {
            return Ok(None);
        }
        self.begin("leave");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        self.set_overlay(None, "leave", false, &mut bytes)?;
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards: 0 }))
    }

    /// The hover target under the pointer, where the pointer is known to
    /// be: none once it may have left ([`App::astray`]).
    fn pointed(&self) -> Option<(usize, usize)> {
        if self.astray {
            return None;
        }
        self.pointer.and_then(|(x, y)| self.target(x, y))
    }

    fn begin(&mut self, kind: &str) -> u64 {
        self.update += 1;
        self.trace
            .line("begin", format_args!("update={} kind={kind}", self.update));
        self.update
    }

    /// Ends an update with the cursor at the start of the last row, where
    /// a window that shrinks next finds it: Ghostty 1.4.0 showed nothing
    /// after a shrink with the cursor higher up.
    fn end_update(&self, bytes: &mut Vec<u8>) {
        bytes.extend(pane::move_to(self.size.0.saturating_sub(1), 0).as_bytes());
        bytes.extend(pane::END_UPDATE.as_bytes());
    }

    /// Every card from nothing: the first frame and after a resize; the
    /// keys `?` shows in their place while those are open.
    fn draw_all(&mut self, kind: &str) -> Result<Update, String> {
        if self.help {
            return Ok(self.help_frame());
        }
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        bytes.extend(pane::CLEAR.as_bytes());
        bytes.extend(self.page_bytes());
        let mut cards = 0;
        for i in 0..self.drawn() {
            cards += usize::from(self.draw_card(i, self.ids[i], kind, &mut bytes)?);
        }
        if self.kept_rows(self.page().offset) > 0 {
            bytes.extend(self.kept_bytes()?);
        } else {
            bytes.extend(self.kept_held()?);
        }
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Update { bytes, cards })
    }

    /// Shows the keys ([`HELP`]) in place of every card, until a key closes
    /// them ([`App::close_help`]).
    fn open_help(&mut self) -> Update {
        self.begin("help");
        self.help = true;
        // The screen is cleared of every picture, the overlay's too.
        self.overlay = None;
        self.help_frame()
    }

    /// Closes the keys and draws every card again from nothing, as after a
    /// resize: the terminal holds none of their pictures by now.
    fn close_help(&mut self) -> Result<Update, String> {
        self.begin("help");
        self.help = false;
        self.lay_out()?;
        self.draw_all("help")
    }

    /// What the keys on screen do with `event` (ADR-197): any key closes
    /// them and does nothing else, `q` too, and the pointer draws nothing
    /// and picks nothing. `Some(false)` to quit, on Control-C and
    /// Control-D; `Some(true)` once the event is spent; `None` for
    /// anything else, an answer or a report of the terminal's or a paste,
    /// which is read as ever.
    fn help_takes(&mut self, event: &Event) -> Result<Option<bool>, String> {
        match *event {
            Event::Key(Key::Interrupt | Key::EndOfInput) => Ok(Some(false)),
            Event::Key(_) => {
                let u = self.close_help()?;
                self.send("help", &u)?;
                Ok(Some(true))
            }
            Event::Mouse(m) => {
                // Where the pointer is, whether it may have left the
                // window (ADR-222), and that a press reached the pane, stay
                // true for when the cards are back.
                match m.kind {
                    MouseKind::Move { .. } | MouseKind::ScrollUp | MouseKind::ScrollDown => {
                        self.pointer = Some(self.pixel(m.x, m.y));
                        self.astray = false;
                    }
                    MouseKind::Press(_) => {
                        self.pressed = true;
                        self.arrived = false;
                    }
                    MouseKind::Release(_) => {}
                    // The keys show no tooltip to take away.
                    MouseKind::Leave => self.astray = true,
                }
                Ok(Some(true))
            }
            _ => Ok(None),
        }
    }

    /// The screen cleared of every picture, the page, the keys and the
    /// status line that says how to close them.
    fn help_frame(&self) -> Update {
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        bytes.extend(pane::CLEAR.as_bytes());
        bytes.extend(self.page_bytes());
        bytes.extend(self.help_bytes());
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Update { bytes, cards: 0 }
    }

    /// The keys' title and one line a key, each through
    /// [`pane::status_spans`] and so the sanitizer, as many as fit above
    /// the status line, each cut to the pane's width. A pane too short for
    /// the title and every key shows the keys alone. The keys stand in one
    /// column where every line fits beside it.
    fn help_bytes(&self) -> Vec<u8> {
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted, cap) = (rgb(pal.ink), rgb(pal.muted), rgb(pal.grid));
        let inset = " ".repeat(usize::from(tiles_mcp::card::PANE_MARGIN));
        let status = self.size.0.saturating_sub(1);
        let chars = |s: &str| s.chars().count();
        let widest = HELP.iter().map(|(k, _)| chars(k)).max().unwrap_or(0);
        let longest = HELP.iter().map(|(_, w)| chars(w)).max().unwrap_or(0);
        // The cap's spaces, the gap and the last column, which stays empty.
        let column = 2 * inset.len() + widest + 2 + 2 + longest < usize::from(self.size.1);
        let titled = usize::from(status) >= usize::from(HELP_ROW) + HELP.len();
        let first = if titled { HELP_ROW } else { 0 };
        let mut out = String::new();
        if titled {
            let title = [
                pane::Span::new(&inset, muted),
                pane::Span {
                    bold: true,
                    ..pane::Span::new(HELP_TITLE, ink)
                },
            ];
            out.push_str(&pane::status_spans(1, self.size.1, &title, &[]));
        }
        for ((key, what), row) in HELP.iter().zip(first..status) {
            let key = format!(" {key} ");
            let pad = if column { widest + 2 } else { chars(&key) };
            let gap = " ".repeat(pad - chars(&key) + 2);
            let line = [
                pane::Span::new(&inset, muted),
                pane::Span {
                    bg: Some(cap),
                    ..pane::Span::new(&key, ink)
                },
                pane::Span::new(&gap, muted),
                pane::Span::new(what, ink),
            ];
            out.push_str(&pane::status_spans(row, self.size.1, &line, &[]));
        }
        out.into_bytes()
    }

    /// The status line under the keys `?` shows: how to close them, in the
    /// longest form that fits.
    fn help_status(&self) -> Vec<u8> {
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted) = (rgb(pal.ink), rgb(pal.muted));
        let room = usize::from(self.size.1.saturating_sub(1));
        let inset = " ".repeat(usize::from(tiles_mcp::card::PANE_MARGIN));
        let (inset, text) = HELP_CLOSES
            .iter()
            .find(|f| inset.len() + f.len() <= room)
            .map_or(("", HELP_CLOSES[HELP_CLOSES.len() - 1]), |f| {
                (inset.as_str(), *f)
            });
        let left = [pane::Span::new(inset, muted), pane::Span::new(text, ink)];
        pane::status_spans(self.size.0.saturating_sub(1), self.size.1, &left, &[]).into_bytes()
    }

    /// Adds slot `i`'s [`App::card_bytes`] as image `id` to `bytes`, and
    /// traces it as drawn when there are any. Returns whether there were.
    fn draw_card(
        &mut self,
        i: usize,
        id: u32,
        kind: &str,
        bytes: &mut Vec<u8>,
    ) -> Result<bool, String> {
        let card = self.card_bytes(i, id)?;
        if card.is_empty() {
            return Ok(false);
        }
        bytes.extend(card);
        self.trace.line(
            "draw",
            format_args!("update={} kind={kind} card={i}", self.update),
        );
        Ok(true)
    }

    /// Slot `i` drawn again as its other image id, the old one deleted once
    /// the new one is placed. With [`Moves::Place`] one with no row in view
    /// is not sent: it is left lost, for a scroll to send. Returns whether
    /// its picture was sent.
    fn replace(&mut self, i: usize, kind: &str, bytes: &mut Vec<u8>) -> Result<bool, String> {
        let old = self.ids[i];
        let new = other_id(old);
        let sent = if self.moves == Moves::Place && self.shown(i).is_none() {
            self.lost[i] = true;
            false
        } else {
            self.draw_card(i, new, kind, bytes)?
        };
        bytes.extend(self.delete(old));
        self.ids[i] = new;
        Ok(sent)
    }

    /// The slot and the hover target under device pixel `x`, `y`, read from
    /// the hit maps of the scenes on screen.
    fn target(&self, x: u32, y: u32) -> Option<(usize, usize)> {
        if self.narrow.is_some() || self.on_title(y) {
            return None;
        }
        scroll::hit(&self.slots, self.cell, self.page(), self.card_rows(), x, y)
    }

    /// Whether device pixel row `y` is on the kept title, which covers
    /// the cards under it.
    fn on_title(&self, y: u32) -> bool {
        y < u32::from(self.kept_rows(self.page().offset)) * u32::from(self.cell.1)
    }

    /// The slot under device pixel `x`, `y` on the page as it stands, and
    /// the pixel inside it; none where the pane is too narrow to draw its
    /// cards.
    fn slot_at(&self, x: u32, y: u32) -> Option<(usize, (i32, i32))> {
        if self.narrow.is_some() || self.on_title(y) {
            return None;
        }
        scroll::slot_at(&self.slots, self.cell, self.page(), self.card_rows(), x, y)
    }

    /// Places the overlay for `target` as the other overlay id, or none,
    /// and deletes the old one once the new one is placed. After a scroll
    /// (`scrolled`), its tooltip stays where it was on the tile while the
    /// same mark is under the pointer, and a new mark's goes only where it
    /// shows whole; else the hover goes: a tooltip held to the view's edge
    /// or moved to another spot would not move with its mark.
    fn set_overlay(
        &mut self,
        target: Option<(usize, usize)>,
        kind: &str,
        scrolled: bool,
        bytes: &mut Vec<u8>,
    ) -> Result<(), String> {
        let old = self.overlay.take();
        if let Some((s, h)) = target {
            let id = if old.map(|o| o.id) == Some(OVERLAY_IDS[0]) {
                OVERLAY_IDS[1]
            } else {
                OVERLAY_IDS[0]
            };
            let at = match old {
                Some(o) if scrolled && o.target == (s, h) => TipAt::Kept(o.tip),
                _ if scrolled => TipAt::Whole,
                _ => TipAt::Any,
            };
            if let Some((placed, tip)) = self.overlay_bytes(s, h, id, kind, at)? {
                bytes.extend(placed);
                self.overlay = Some(Overlay {
                    target: (s, h),
                    id,
                    tip,
                });
            }
        }
        if let Some(old) = old {
            bytes.extend(self.delete(old.id));
            bytes.extend(self.delete(old.id + TIP_OFFSET));
        }
        Ok(())
    }

    /// The bytes that free image `id`, each slot with no rows placed then
    /// marked lost: kitty frees those pictures with it.
    fn delete(&mut self, id: u32) -> Vec<u8> {
        for i in 0..self.slots.len() {
            if self.rect(i).is_none() {
                self.lost[i] = true;
            }
        }
        // The kept title's picture goes the same way while it is off the
        // view.
        if self.kept_rows(self.page().offset) == 0 {
            self.kept_sent = None;
        }
        kitty::delete(id)
    }

    /// The pointer at device pixel `x`, `y`: the overlay for the mark under
    /// it, or none; `None` when that is what the screen already shows.
    fn hover(&mut self, x: u32, y: u32) -> Result<Option<Update>, String> {
        let target = self.target(x, y);
        let same = target == self.overlay.map(|o| o.target);
        // Another card under the pointer may take other keys.
        let keys = self.offers() != self.offered.get();
        if same && !keys {
            return Ok(None);
        }
        self.begin("hover");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        if !same {
            self.set_overlay(target, "hover", false, &mut bytes)?;
        }
        if keys {
            bytes.extend(self.status_bytes());
        }
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards: 0 }))
    }

    /// The bytes that place the overlay for mark `h` of slot `s` as image
    /// `id`, its tooltip where `at` allows, and the tooltip's top from the
    /// tile's; `None` when nothing of it is placed.
    fn overlay_bytes(
        &self,
        s: usize,
        h: usize,
        id: u32,
        kind: &str,
        at: TipAt,
    ) -> Result<Option<(Vec<u8>, i64)>, String> {
        let slot = &self.slots[s];
        let scale = self.look.scale;
        let (hint, focused) = self.hint(slot, &slot.hits[h]);
        let pointer_x = self.pointer.map(|(x, _)| {
            #[allow(clippy::cast_precision_loss)] // Pixel coordinates far below 2^24.
            let dx = x as f32 - f32::from(slot.at.0) * f32::from(self.cell.0);
            dx / scale
        });
        let cue = tiles_engine::pane::Cue {
            pointer_x,
            hint: hint.as_deref(),
            focused,
        };
        let overlay = self.engine().hover(&slot.scene, &slot.hits[h], scale, cue);
        let Some(band) = self.band(slot) else {
            return Ok(None);
        };
        let (ring, tip) = (
            self.piece_rgba(&overlay.ring)?,
            self.piece_rgba(&overlay.tip)?,
        );
        let ring_top = i64::from(overlay.ring.top);
        // The engine places the tooltip on the whole card, inside its
        // border: in a tile the view cuts, it goes where it shows whole, a
        // quarter cell clear of the ring, inside the border where it can.
        let inner = tiles_engine::pane::inside(&slot.scene, self.engine().tokens().card.border);
        #[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
        let inside = (
            (inner.top * scale).floor() as i64,
            (inner.bottom * scale).ceil() as i64,
        );
        let (tip_at, tip_ring, gap) = (
            i64::from(overlay.tip.top),
            (ring_top, ring_top + i64::from(ring.height)),
            i64::from(self.cell.1 / 4),
        );
        let height = i64::from(tip.height);
        let tip_top = match at {
            TipAt::Kept(top) if scroll::shows_whole(top, height, band) => top,
            TipAt::Kept(_) => return Ok(None),
            TipAt::Whole => match scroll::tip_spot(tip_at, height, tip_ring, band, inside, gap) {
                Some(top) => top,
                None => return Ok(None),
            },
            TipAt::Any => scroll::tip_top(tip_at, height, tip_ring, band, inside, gap),
        };
        let ring = self.piece_bytes(slot, (overlay.ring.left, ring_top), &ring, band, id);
        let tip = self.piece_bytes(
            slot,
            (overlay.tip.left, tip_top),
            &tip,
            band,
            id + TIP_OFFSET,
        );
        self.trace.line(
            "draw",
            format_args!("update={} kind={kind} card=overlay", self.update),
        );
        let Some(mut out) = ring else {
            return Ok(None);
        };
        out.extend(tip.unwrap_or_default());
        Ok(Some((out, tip_top)))
    }

    /// The part of `slot`'s tile in view under the kept title, in device
    /// pixels from the tile's top ([`scroll::band`]).
    fn band(&self, slot: &Slot) -> Option<(i64, i64)> {
        let kept = self.kept_rows(self.page().offset);
        let tile = i64::from(slot.at.1) - i64::from(self.page().offset) - i64::from(kept);
        let view = self.card_rows().saturating_sub(kept);
        scroll::band(tile, slot.cells.1, view, self.cell.1)
    }

    /// An overlay piece's picture.
    fn piece_rgba(
        &self,
        piece: &tiles_engine::pane::Piece,
    ) -> Result<tiles_term::image::Rgba, String> {
        let frame = self
            .engine()
            .frame_at(&piece.scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        tiles_term::image::Rgba::new(
            u32::try_from(frame.width).unwrap_or(0),
            u32::try_from(frame.height).unwrap_or(0),
            frame.rgba,
        )
        .ok_or_else(|| "the engine drew a frame of the wrong size".to_string())
    }

    /// The picture `rgba` of an overlay piece placed over `slot` as image
    /// `id`, its top left at `left`, `top` device pixels from the tile's,
    /// cut to the tile's `band` in view, as the card is; `None` when none
    /// of it is in view.
    fn piece_bytes(
        &self,
        slot: &Slot,
        (left, top): (i32, i64),
        rgba: &tiles_term::image::Rgba,
        band: (i64, i64),
        id: u32,
    ) -> Option<Vec<u8>> {
        let (from, to) = (top.max(band.0), (top + i64::from(rgba.height)).min(band.1));
        if from >= to {
            return None;
        }
        let rgba = rgba.rows(
            u32::try_from(from - top).ok()?,
            u32::try_from(to - from).ok()?,
        );
        let (cw, ch) = (i64::from(self.cell.0), i64::from(self.cell.1));
        let x = i64::from(slot.at.0) * cw + i64::from(left);
        let tile = i64::from(slot.at.1) - i64::from(self.page().offset);
        let y = tile * ch + from;
        let (col, row) = (x.div_euclid(cw), y.div_euclid(ch));
        let (Ok(col), Ok(row)) = (u16::try_from(col), u16::try_from(row)) else {
            return None;
        };
        let mut out = pane::move_to(row, col).into_bytes();
        out.extend(kitty::show_rgba_zlib(
            id,
            rgba.width,
            rgba.height,
            &zlib(&rgba.data),
            kitty::Placement {
                placement: PLACEMENT,
                x_px: u16::try_from(x.rem_euclid(cw)).unwrap_or(0),
                y_px: u16::try_from(y.rem_euclid(ch)).unwrap_or(0),
                z: Z_OVERLAY,
            },
        ));
        Some(out)
    }

    /// What a click on `hit` in `slot` would do, for the tooltip's foot, in
    /// the status line's words (ADR-222): highlight its value, or clear the
    /// highlight when that value has it; and whether it has, which rings
    /// the mark in the full accent.
    fn hint(&self, slot: &Slot, hit: &tiles_engine::hit::Hit) -> (Option<String>, bool) {
        let Content::Dashboard { shown, state, .. } = &self.content else {
            return (None, false);
        };
        let picked = slot
            .intent
            .and_then(|card| board::pick_mark(shown, card, hit, self.engine().forms()));
        match picked {
            Some(p) if self.away() => (Some("click the pane first".into()), state.focuses(&p)),
            Some(p) if state.focuses(&p) => (Some("click again to clear".to_string()), true),
            Some(p) => (Some(format!("click to highlight {}", p.value)), false),
            None => (None, false),
        }
    }

    /// The card under device pixel `x`, `y`, as its intent's index.
    fn card_at(&self, x: u32, y: u32) -> Option<usize> {
        self.slot_at(x, y).and_then(|(s, _)| self.slots[s].intent)
    }

    /// The card and the hover target of the mark under device pixel `x`,
    /// `y`.
    fn hit_at(&self, x: u32, y: u32) -> Option<(usize, &tiles_engine::hit::Hit)> {
        self.slot_at(x, y).and_then(|(s, (dx, dy))| {
            let slot = &self.slots[s];
            let hit = board::hit_index(&slot.hits, dx, dy)?;
            Some((slot.intent?, &slot.hits[hit]))
        })
    }

    /// Whether a table's total row is under device pixel `x`, `y`
    /// ([`board::is_total`]).
    fn total_at(&self, x: u32, y: u32) -> bool {
        let Content::Dashboard { shown, .. } = &self.content else {
            return false;
        };
        self.mark_at(x, y).is_some_and(|(card, row)| {
            shown
                .get(card)
                .is_some_and(|intent| board::is_total(intent, row, self.engine().forms()))
        })
    }

    /// The card and the row of the mark under device pixel `x`, `y`.
    fn mark_at(&self, x: u32, y: u32) -> Option<(usize, usize)> {
        let (card, hit) = self.hit_at(x, y)?;
        Some((card, hit.row?))
    }

    /// The card and the series of the legend entry under device pixel `x`,
    /// `y`.
    fn legend_at(&self, x: u32, y: u32) -> Option<(usize, String)> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return None;
        };
        let (s, (dx, dy)) = self.slot_at(x, y)?;
        let slot = &self.slots[s];
        let entry = board::legend_index(&slot.legend, dx, dy)?;
        let card = slot.intent?;
        let name =
            state::legend_series(state.base(&call.intents, card)?, &slot.legend[entry].label)?;
        Some((card, name))
    }

    /// A left click at `x`, `y`: on a legend entry, hide or show its series;
    /// on a mark, focus its value, or the line it is a point of, on every
    /// card, or clear the focus when it
    /// is focused already or the click hit no mark, which the status line
    /// says, as it says that a table's total row takes no highlight. A pane
    /// too narrow to draw its cards takes no click.
    fn click(&mut self, x: u32, y: u32) -> Result<Option<Update>, String> {
        let Content::Dashboard {
            call, shown, state, ..
        } = &self.content
        else {
            return Ok(None);
        };
        if self.narrow.is_some() {
            return Ok(None);
        }
        let mut next = state.clone();
        if let Some((card, name)) = self.legend_at(x, y) {
            return match next.toggle(&call.intents, card, &name) {
                Ok(()) => self.restate(next, "click", None).map(Some),
                Err(e) => Ok(Some(self.say("click", e))),
            };
        }
        let picked = self
            .hit_at(x, y)
            .and_then(|(card, hit)| board::pick_mark(shown, card, hit, self.engine().forms()));
        let missed = match &picked {
            Some(_) => None,
            None if self.total_at(x, y) => Some(board::TOTAL_ROW),
            None if self.target(x, y).is_some() => Some("that has no value to highlight"),
            None => Some("no value there"),
        };
        next.focus = picked.filter(|p| !state.focuses(p));
        match missed {
            Some(missed) if state.focus.is_none() => {
                let missed = missed.to_string();
                Ok(Some(self.say("click", missed)))
            }
            missed => {
                let note = missed.map(|missed| format!("{missed}, highlight cleared"));
                self.restate(next, "click", note).map(Some)
            }
        }
    }

    /// `s`: steps the sort of the card under the pointer.
    fn sort(&mut self) -> Result<Option<Update>, String> {
        let Content::Dashboard { shown, state, .. } = &self.content else {
            return Ok(None);
        };
        let Some(card) = self.pointer.and_then(|(x, y)| self.card_at(x, y)) else {
            return Ok(Some(self.say("sort", "point at a card, then press s")));
        };
        let mut next = state.clone();
        match next.sort(&shown[card], card) {
            Ok(order) => {
                let note = format!(
                    "{}: {}",
                    shown[card].title,
                    order.map_or("its own order", state::Order::name)
                );
                self.restate(next, "sort", Some(note)).map(Some)
            }
            Err(e) => Ok(Some(self.say("sort", e))),
        }
    }

    /// `d`: drills the card under the pointer into the period of the mark
    /// under it, asking the card's source for the next finer timeframe on
    /// a thread (ADR-220): the card stays as it is, the status line says
    /// what is asked, and the drilled card follows in [`App::loaded`]. One
    /// thing is asked for at a time. Only the drilled card changes; the
    /// rows outside the period are dropped as they arrive.
    fn drill(&mut self) -> Option<Update> {
        let Content::Dashboard {
            call, shown, state, ..
        } = &self.content
        else {
            return None;
        };
        if self.loading.is_some() || self.drilling.is_some() {
            let busy = "still asking for rows; press d again once they are drawn";
            return Some(self.say("drill", busy));
        }
        let Some((card, row)) = self.pointer.and_then(|(x, y)| self.mark_at(x, y)) else {
            return Some(self.say("drill", "point at a period, then press d"));
        };
        let (planned, timed) = (plan_drill(call, shown, state, card, row), says_when(call));
        let (request, within, title) = match planned {
            Ok(p) => p,
            Err(e) => return Some(self.say("drill", e)),
        };
        let Some(source) = request.omni().cloned() else {
            return Some(self.say("drill", NO_DRILL));
        };
        let (wait, note) = drill_words(&title, &request);
        let wait = self.say("drill", wait);
        // The clock is a process of its own (`clock`), started on this
        // thread: read only for the drill that writes its time.
        let (asked, since) = (timed.then(|| (self.clock)()), Instant::now());
        self.trace.line("load", format_args!("what=drill"));
        let Ok((got, wake)) = fetch_on_thread((self.rows)(&source)) else {
            return Some(self.say("drill", "this pane could start no thread"));
        };
        self.drilling = Some(Drilling {
            card,
            request,
            within,
            note,
            asked,
            since,
            got,
            wake,
        });
        Some(wait)
    }

    /// Draws the drill of card `card` that asked for `got`: the card one
    /// level down, or, where its rows were not to be had or it cannot be
    /// drawn from them, why on the status line and nothing changed.
    #[allow(clippy::too_many_arguments)] // One drill, as it was asked.
    fn drilled(
        &mut self,
        card: usize,
        request: tiles_intent::Request,
        within: &[(String, String)],
        note: String,
        asked: Option<&str>,
        since: Instant,
        got: Result<Fetched, String>,
    ) -> Result<Option<Update>, String> {
        self.trace.line(
            "loaded",
            format_args!(
                "what=drill ok={} ms={:.1}",
                if got.is_ok() { "yes" } else { "no" },
                since.elapsed().as_secs_f64() * 1000.0
            ),
        );
        let Content::Dashboard { call, state, .. } = &self.content else {
            return Ok(None);
        };
        let intent = got.and_then(|fetched| drill_intent(&self.painter, &request, within, fetched));
        let mut intent = match intent {
            Ok(i) => i,
            Err(e) => return Ok(Some(self.say("drill", e))),
        };
        // A lone card says when it asked under its title, and so does its
        // drill, which read the clock for it ([`App::drill`]); a
        // dashboard's heading keeps the time its first rows were asked
        // for, the oldest on the page.
        if let Some(asked) = asked {
            let from = sources(call);
            if let Some(line) = noted(request.subtitle.as_deref(), from.as_deref(), asked) {
                intent.subtitle = Some(line);
            }
        }
        let mut next = state.clone();
        next.drills.entry(card).or_default().push(Drilled {
            request,
            within: within.last().cloned().unwrap_or_default(),
            intent,
        });
        self.redraw_drill(next, card, Some(note))
    }

    /// `u`: takes the card under the pointer one drill level back up, and
    /// drops a drill that is on its way, wherever the pointer is.
    fn undrill(&mut self) -> Result<Option<Update>, String> {
        // A drill on its way was planned from the levels as they were.
        let asked = self.drilling.take().is_some();
        let Content::Dashboard { state, .. } = &self.content else {
            return Ok(None);
        };
        let card = self.pointer.and_then(|(x, y)| self.card_at(x, y));
        let Some(card) = card.filter(|c| state.drills.contains_key(c)) else {
            if asked {
                // No level to leave: only its wait goes from the status line.
                self.note = None;
                return Ok(Some(self.restatus("drill")));
            }
            return Ok(Some(
                self.say("drill", "point at a drilled card, then press u"),
            ));
        };
        let mut next = state.clone();
        if let Some(levels) = next.drills.get_mut(&card) {
            levels.pop();
            if levels.is_empty() {
                next.drills.remove(&card);
            }
        }
        self.redraw_drill(next, card, None)
    }

    /// Draws `next`, in which card `card` went one drill level down or up,
    /// when the card lays out at that level in its slot; else says so on
    /// the status line and changes nothing.
    fn redraw_drill(
        &mut self,
        next: State,
        card: usize,
        note: Option<String>,
    ) -> Result<Option<Update>, String> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return Ok(None);
        };
        let slot = self.slots.iter().find(|s| s.intent == Some(card));
        let laid = redrill(call, state, next, card, self.engine().forms(), |i| {
            slot.is_none_or(|s| self.lay(s, i, None).is_some())
        });
        match laid {
            Ok(next) => self.restate(next, "drill", note).map(Some),
            Err(e) => Ok(Some(self.say("drill", e))),
        }
    }

    /// `r`: clears everything picked.
    fn reset(&mut self) -> Result<Option<Update>, String> {
        // A drill on its way is picked no more.
        let asked = self.drilling.take().is_some();
        match &self.content {
            Content::Dashboard { state, .. } if !state.is_empty() => {
                self.restate(State::default(), "reset", None).map(Some)
            }
            Content::Dashboard { .. } if asked => {
                self.note = None;
                Ok(Some(self.restatus("reset")))
            }
            _ => Ok(None),
        }
    }

    /// The status line with `note` on it, and nothing else changed.
    fn say(&mut self, kind: &str, note: impl Into<Note>) -> Update {
        self.begin(kind);
        self.note = Some(note.into());
        self.status_update()
    }

    /// `w`: asks on the status line for the name to save the dashboard
    /// under (ADR-198), or says why the cards on screen cannot be saved.
    fn ask_name(&mut self) -> Update {
        let asked = match &self.content {
            Content::Dashboard { .. } => self.keeps.ask(),
            Content::Stress { .. } => {
                Err("the stress grid is no dashboard, so it cannot be saved".into())
            }
            Content::Waiting { .. } => {
                Err("the dashboard can be saved once its cards are drawn".into())
            }
        };
        self.begin("save");
        self.note = asked
            .err()
            .map(|why| Note::new(why, "this dashboard cannot be saved"));
        self.status_update()
    }

    /// Acts on `event` where a name is being typed after `w` and the event
    /// is that prompt's: a character goes into the name, Backspace takes
    /// its last character off, Enter saves the dashboard under it and
    /// Escape leaves it unsaved. Pasted text is never a key, so a line end
    /// in it saves nothing: it goes into the name whole, in place of an
    /// offered name nothing has changed yet, or not at all
    /// ([`saved::Keep::paste`]). `None` for any other event, which acts as
    /// it always does.
    fn typed(&mut self, event: &Event) -> Option<Update> {
        self.keeps.typing()?;
        let said = match event {
            Event::Key(Key::Char(c)) => {
                (!self.keeps.push(*c)).then(|| Note::from(saved::NAME_RULE))
            }
            Event::Paste(paste) => {
                self.paste_seen(paste);
                // Whole or not at all: text a name cannot hold leaves the
                // name as it was.
                let text = String::from_utf8_lossy(&paste.bytes);
                (!self.keeps.paste(&text, paste.cut)).then(|| Note::from(saved::NAME_RULE))
            }
            Event::Key(Key::Backspace) => {
                self.keeps.pop();
                None
            }
            Event::Key(Key::Escape) => {
                self.keeps.cancel();
                None
            }
            Event::Key(Key::Enter) => {
                let Content::Dashboard { state, .. } = &self.content else {
                    return None;
                };
                Some(match self.keeps.save(state) {
                    Ok((said, short)) => Note::new(said, short),
                    Err(why) => why.into(),
                })
            }
            _ => return None,
        };
        self.begin("save");
        self.note = said;
        Some(self.status_update())
    }

    /// What the trace says of pasted text.
    fn paste_seen(&self, paste: &tiles_term::input::Paste) {
        self.trace.line(
            "paste",
            format_args!(
                "bytes={} cut={}",
                paste.bytes.len(),
                if paste.cut { "yes" } else { "no" }
            ),
        );
    }

    /// The status line as it stands, and nothing else changed.
    fn restatus(&mut self, kind: &str) -> Update {
        self.begin(kind);
        self.status_update()
    }

    fn status_update(&self) -> Update {
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Update { bytes, cards: 0 }
    }

    /// Draws `next`: lays out again each card whose intent it changes,
    /// sends those whose scene changed, and moves the overlay to the mark
    /// under the pointer in the new scenes, or deletes it when no mark is
    /// there. `note` goes on the status line after any card that refused.
    fn restate(
        &mut self,
        mut next: State,
        kind: &str,
        note: Option<String>,
    ) -> Result<Update, String> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return Err("not a dashboard".into());
        };
        let wanted = next.apply(&call.intents, self.engine().forms());
        let whole = next.whole(&call.intents, self.engine().forms());
        let refocus = next.focus != state.focus;
        self.begin(kind);
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        let focus = next.focus.clone();
        let (intents, mut cards, refused) =
            self.relay(wanted, &whole, focus.as_ref(), refocus, &mut bytes)?;
        if self.note.is_none() {
            self.note = note.map(Note::from);
        }
        if let Content::Dashboard {
            call, shown, state, ..
        } = &mut self.content
        {
            next.keep(state, &refused);
            *shown = intents;
            *state = next;
            state.check(call.intents.len());
        }
        if let Some(scene) = self.heading_scene().filter(|h| *h != self.slots[0].scene) {
            self.slots[0].scene = scene;
            cards += usize::from(self.replace(0, kind, &mut bytes)?);
        }
        let target = self.pointed();
        self.set_overlay(target, kind, false, &mut bytes)?;
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Update { bytes, cards })
    }

    /// `intent` laid out in `slot` as the pane placed it there, or `None`
    /// when the engine refuses it or the slot holds no card. A card that
    /// hides series or sorts its categories is laid out against `all`, the
    /// card it keeps its colours from ([`State::whole`]), so each series
    /// left keeps its colour (ADR-214) and each bar its category's colour.
    fn lay(&self, slot: &Slot, intent: &Intent, all: Option<&Intent>) -> Option<Scene> {
        let look = self.look;
        let tile = Tile {
            intent,
            cols: slot.cells.0,
            key: "",
        };
        let align = tiles_engine::Align {
            min_height: f32::from(slot.cells.1) * look.cell_height_css(),
            ..slot.align?
        };
        match all {
            Some(all) => self.painter.lay_card_keeping(&tile, all, &look, align),
            None => self.painter.lay_card(&tile, &look, align),
        }
        .ok()
    }

    /// `scene`, drawn from `intent`, with the focus treatment (a ring round
    /// the focused mark, the other marks dimmed) when `focus` is the value
    /// its highlight names (ADR-070).
    fn treat(&self, intent: &Intent, scene: Scene, focus: Option<&board::Selection>) -> Scene {
        if focus.is_some_and(|f| intent.highlight.len() == 1 && intent.highlight[0] == f.value) {
            self.engine().pane_focus(&scene)
        } else {
            scene
        }
    }

    /// Lays out again each card whose intent `intents` changes, or every
    /// card when `refocus` says the focus changed, in its own
    /// slot, and sends those whose scene changed. A card that cannot be
    /// drawn with its focus, hidden series, sort or drill keeps its picture
    /// and its intent, and names itself on the status line. Returns the intents the cards now show, how many
    /// cards it sent, and the cards that refused. `whole` holds, for each
    /// card that keeps colours from another, the card it keeps them from
    /// ([`State::whole`]).
    fn relay(
        &mut self,
        mut intents: Vec<Intent>,
        whole: &std::collections::BTreeMap<usize, Intent>,
        focus: Option<&board::Selection>,
        refocus: bool,
        bytes: &mut Vec<u8>,
    ) -> Result<(Vec<Intent>, usize, Vec<usize>), String> {
        let Content::Dashboard { shown, .. } = &self.content else {
            return Ok((intents, 0, Vec::new()));
        };
        let look = self.look;
        let mut changed = Vec::new();
        let mut refused = Vec::new();
        for (i, slot) in self.slots.iter().enumerate() {
            let (Some(k), Some(_)) = (slot.intent, slot.align) else {
                continue;
            };
            if intents[k] == shown[k] && !refocus {
                continue;
            }
            match self
                .lay(slot, &intents[k], whole.get(&k))
                .map(|s| self.treat(&intents[k], s, focus))
            {
                Some(scene) if scene != slot.scene => changed.push((i, scene)),
                Some(_) => {}
                None => refused.push(k),
            }
        }
        let titles: Vec<String> = refused
            .iter()
            .map(|&k| {
                intents[k] = shown[k].clone();
                intents[k].title.clone()
            })
            .collect();
        self.note = (!titles.is_empty()).then(|| {
            Note::new(
                format!(
                    "{} kept its picture: it cannot be drawn that way",
                    titles.join(", ")
                ),
                "kept its picture",
            )
        });
        let mut cards = 0;
        for (i, scene) in changed {
            self.slots[i].hits = tiles_engine::hit::hit_map(&scene, look.scale);
            self.slots[i].legend = self.painter.engine().legend(&scene, look.scale);
            self.slots[i].scene = scene;
            cards += usize::from(self.replace(i, "click", bytes)?);
        }
        Ok((intents, cards, refused))
    }

    /// The stress grid, or a dashboard ([`App::scroll_page`]), moved `by`
    /// rows.
    fn scroll(&mut self, by: isize) -> Result<Option<Update>, String> {
        let Content::Stress { rows, offset, .. } = &mut self.content else {
            return self.scroll_page(by);
        };
        let n = rows.len();
        *offset = (*offset + n).saturating_add_signed(by % isize::try_from(n).unwrap_or(1)) % n;
        self.begin("scroll");
        let scene = self.stress_scene()?;
        self.slots[0].scene = scene;
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        let cards = usize::from(self.replace(0, "scroll", &mut bytes)?);
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards }))
    }

    /// The dashboard moved `by` rows down its page, stopping at both ends:
    /// each card whose rows in view changed shown again where it now
    /// stands, and the overlay moved with the page while the same mark is
    /// under the pointer, put on a new mark there, or taken away where its
    /// tooltip could not move with it; `None` when the page did not move.
    fn scroll_page(&mut self, by: isize) -> Result<Option<Update>, String> {
        let (rows, view) = (scroll::page_rows(&self.slots), self.card_rows());
        let was: Vec<_> = (0..self.slots.len()).map(|i| self.shown(i)).collect();
        let kept = self.kept_rows(self.page().offset) > 0;
        let Content::Dashboard { page, .. } = &mut self.content else {
            return Ok(None);
        };
        if !page.by(by, rows, view) {
            return Ok(None);
        }
        self.begin("scroll");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        // The title takes the view's first rows as the page leaves its
        // top, and gives them back as it returns there.
        match (kept, self.kept_rows(self.page().offset) > 0) {
            (false, true) => bytes.extend(self.kept_bytes()?),
            (true, false) => bytes.extend(self.kept_gone()),
            _ => {}
        }
        let mut cards = 0;
        for (i, was) in was.into_iter().enumerate() {
            let now = self.shown(i);
            if now == was {
                continue;
            }
            match (self.moves, now) {
                (Moves::Place, Some(_)) if self.lost[i] => {
                    cards += usize::from(self.draw_card(i, self.ids[i], "scroll", &mut bytes)?);
                }
                (Moves::Place, Some(_)) => bytes.extend(self.place_bytes(i, self.ids[i])),
                (Moves::Place, None) => {
                    bytes.extend(kitty::delete_placement(self.ids[i], PLACEMENT));
                }
                (Moves::Recut, Some(_)) => {
                    cards += usize::from(self.replace(i, "scroll", &mut bytes)?);
                }
                (Moves::Recut, None) => bytes.extend(kitty::delete(self.ids[i])),
            }
        }
        let target = self.pointed();
        self.set_overlay(target, "scroll", true, &mut bytes)?;
        // The cards below the pane, and the card under the pointer, changed.
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards }))
    }

    /// The rows `event` scrolls what the pane shows: a stress grid a row
    /// an arrow or a wheel step and 40 a page key, a dashboard as
    /// [`scroll::rows_of`] has it.
    fn step(&self, event: &Event) -> Option<isize> {
        if let Content::Dashboard { .. } = self.content {
            // A page key moves by the rows the cards show in, the kept
            // title's not among them.
            let kept = self.kept.as_ref().map_or(0, |k| k.rows);
            return scroll::rows_of(event, self.card_rows().saturating_sub(kept));
        }
        match *event {
            Event::Mouse(m) if m.kind == MouseKind::ScrollDown => Some(1),
            Event::Mouse(m) if m.kind == MouseKind::ScrollUp => Some(-1),
            Event::Key(Key::Down) => Some(1),
            Event::Key(Key::Up) => Some(-1),
            Event::Key(Key::PageDown) => Some(40),
            Event::Key(Key::PageUp) => Some(-40),
            _ => None,
        }
    }

    /// Writes an update and traces its end.
    fn send(&self, kind: &str, update: &Update) -> Result<(), String> {
        self.trace.line(
            "writing",
            format_args!("update={} kind={kind}", self.update),
        );
        self.tty.write(&update.bytes)?;
        self.trace.line(
            "write",
            format_args!(
                "update={} kind={kind} bytes={} cards={}",
                self.update,
                update.bytes.len(),
                update.cards
            ),
        );
        if kind == "resize" {
            self.trace.raw(self.update, &update.bytes);
        }
        Ok(())
    }

    /// The pointer position in device pixels: as reported under mode 1016.
    /// Else the report names a cell and the pointer is somewhere in it: the
    /// cell's middle where that is on a mark or a legend entry, or where
    /// the cell holds no part of one; else the pixel nearest the middle on
    /// the one it holds most of ([`board::point_in_cell`], ADR-232), so a
    /// click on the edge of a bar is not a click beside it.
    fn pixel(&self, x: u32, y: u32) -> (u32, u32) {
        if self.pixels {
            return (x, y);
        }
        let (cw, ch) = (u32::from(self.cell.0), u32::from(self.cell.1));
        let middle = (
            x.saturating_mul(cw).saturating_add(cw / 2),
            y.saturating_mul(ch).saturating_add(ch / 2),
        );
        // Cards start and end on whole cells, so the cell is in one card.
        let Some((card, (dx, dy))) = self.slot_at(middle.0, middle.1) else {
            return middle;
        };
        let (wide, tall) = (i32::from(self.cell.0), i32::from(self.cell.1));
        let (left, top) = (dx - wide / 2, dy - tall / 2);
        let slot = &self.slots[card];
        let cell = [left, top, left + wide, top + tall];
        let (px, py) = board::point_in_cell(&slot.hits, &slot.legend, cell, (dx, dy));
        let moved = |from: u32, by: i32| from.saturating_add_signed(by);
        (moved(middle.0, px - dx), moved(middle.1, py - dy))
    }

    /// Acts on one batch of events read together. Motion reports coalesce
    /// to the last, and scroll steps to their sum, until a click, a key or
    /// a new cell size needs the screen as it is. `false` to quit.
    fn handle(&mut self, events: &[Event]) -> Result<bool, String> {
        let mut moved = None;
        let mut scrolled = 0isize;
        for (i, event) in events.iter().enumerate() {
            if self.help
                && let Some(goes_on) = self.help_takes(event)?
            {
                if !goes_on {
                    return Ok(false);
                }
                continue;
            }
            if let Event::Mouse(m) = *event {
                // A wheel step reports where the pointer is, too.
                if matches!(
                    m.kind,
                    MouseKind::Move { .. } | MouseKind::ScrollUp | MouseKind::ScrollDown
                ) {
                    self.pointer = Some(self.pixel(m.x, m.y));
                    self.astray = false;
                }
                // With a button held or with none: the pointer's place is
                // all the pane acts on yet.
                if matches!(m.kind, MouseKind::Move { .. }) {
                    moved = Some((m.x, m.y));
                    continue;
                }
            }
            if let Some(step) = self.step(event) {
                scrolled = scrolled.saturating_add(step);
                continue;
            }
            self.flush(moved.take(), std::mem::take(&mut scrolled))?;
            let press =
                |e: &Event| matches!(e, Event::Mouse(m) if matches!(m.kind, MouseKind::Press(_)));
            if press(event) {
                self.pressed = true;
                self.arrived = false;
            }
            if matches!(event, Event::DeviceAttributes) {
                // The last one's answer is the one that counts.
                self.answers_due = self.answers_due.saturating_sub(1);
                if self.answers_due == 0 {
                    self.fence = None;
                }
            }
            // A name being typed takes the keys that spell and end it, and
            // every other key that prints, before any of them can act: `?`
            // shows no keys then, and `q` closes nothing (ADR-198).
            if let Some(u) = self.typed(event) {
                self.send("save", &u)?;
                continue;
            }
            if self.leaving && matches!(event, Event::Key(Key::Char('d' | 'w'))) {
                // Not asked of a source, nor saved, for a card about to go.
                self.note = Some(changed());
                continue;
            }
            let acts = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Press(0))
                || matches!(event, Event::Key(Key::Char('s' | 'd' | 'u' | 'r' | 'w')));
            if acts && self.fence.is_some_and(|sent| sent.elapsed() < FENCE_WAIT) {
                let u = self.say("late", changed());
                self.send("late", &u)?;
                continue;
            }
            let done = match *event {
                Event::Mouse(m) if m.kind == MouseKind::Press(0) => {
                    let (x, y) = self.pixel(m.x, m.y);
                    self.pointer = Some((x, y));
                    self.astray = false;
                    self.click(x, y)?.map(|u| ("click", u))
                }
                Event::Mouse(m) if m.kind == MouseKind::Leave => self.left()?.map(|u| ("leave", u)),
                Event::Focus(on) => {
                    let next = events[i + 1..].iter().any(press);
                    self.focused(on, next)?.map(|u| ("focus", u))
                }
                Event::Key(Key::Char('s')) => self.sort()?.map(|u| ("sort", u)),
                Event::Key(Key::Char('d')) => self.drill().map(|u| ("drill", u)),
                Event::Key(Key::Char('u')) => self.undrill()?.map(|u| ("drill", u)),
                Event::Key(Key::Char('r')) => self.reset()?.map(|u| ("reset", u)),
                Event::Key(Key::Char('w')) => Some(("save", self.ask_name())),
                Event::Key(Key::Home) => self.scroll_page(isize::MIN)?.map(|u| ("scroll", u)),
                Event::Key(Key::End) => self.scroll_page(isize::MAX)?.map(|u| ("scroll", u)),
                Event::Key(Key::Char('?')) => Some(("help", self.open_help())),
                ref key if closes(key) => return Ok(false),
                // Pasted text is dropped whole: none of it is a key.
                Event::Paste(ref paste) => {
                    self.paste_seen(paste);
                    None
                }
                Event::CellSize { width, height } => {
                    let cell = cell_of(self.terminal, Some((width, height)), self.look.scale)
                        .unwrap_or(self.cell);
                    if cell != self.cell {
                        self.cell = cell;
                        self.resize()?;
                    }
                    None
                }
                _ => None,
            };
            if let Some((kind, u)) = done {
                self.send(kind, &u)?;
            }
        }
        self.flush(moved, scrolled)?;
        Ok(true)
    }

    /// Draws what coalesced: the scroll steps, then the last pointer place.
    fn flush(&mut self, moved: Option<(u32, u32)>, scrolled: isize) -> Result<(), String> {
        if scrolled != 0
            && let Some(u) = self.scroll(scrolled)?
        {
            self.send("scroll", &u)?;
        }
        if let Some((x, y)) = moved {
            let (x, y) = self.pixel(x, y);
            if let Some(u) = self.hover(x, y)? {
                self.send("hover", &u)?;
            }
        }
        Ok(())
    }

    /// Answers what the MCP server that opened the pane asked (ADR-073), and
    /// returns what is left to do. A server that went leaves the pane to the
    /// user.
    fn answer(&mut self) -> Asked {
        let heard = self.agent.borrow_mut().as_mut().map(link::Guest::read);
        heard.map_or(Asked::Nothing, |heard| self.heard(heard))
    }

    /// The same for what was read of the line.
    fn heard(&mut self, heard: link::Read<wire::Ask>) -> Asked {
        if heard.said.contains(&wire::Ask::Close) {
            return Asked::Close;
        }
        for ask in &heard.said {
            // The first one stands: a login is checked against one Omni.
            if let wire::Ask::Omni(omni) = ask {
                self.omni.borrow_mut().get_or_insert_with(|| omni.clone());
            }
        }
        // None for a server that went: the panes there are stay as they are.
        let show = self
            .order
            .show(&heard.said, tiles_term::block::is_card_id)
            .filter(|_| !heard.gone)
            .map(|(n, card)| (n, card.to_string()));
        // Before any later question is answered.
        if let Some((n, _)) = &show {
            self.tell(&wire::Say::Taken { n: *n });
        }
        for ask in heard.said {
            let wire::Ask::State { n, shared } = ask else {
                continue;
            };
            let report = match &self.content {
                Content::Dashboard { call, state, .. } => report::report(call, state, &shared),
                Content::Stress { .. } | Content::Waiting { .. } => report::Report::default(),
            };
            if let Some((card, call, state)) = &self.before {
                self.tell(&wire::Say::Before {
                    n,
                    card: card.clone(),
                    report: report::report(call, state, &shared),
                });
            }
            self.tell(&wire::Say::State {
                n,
                card: self.card.clone(),
                report,
            });
        }
        if heard.gone {
            *self.agent.borrow_mut() = None;
        }
        show.map_or(Asked::Nothing, |(n, card)| Asked::Show(n, card))
    }

    /// Tells the server something, while there is one.
    fn tell(&self, say: &wire::Say) {
        if let Some(agent) = self.agent.borrow().as_ref() {
            agent.say(say);
        }
    }

    /// Shows card `id` in place of the one on screen, as the server asked in
    /// question `n`, or says why not and changes nothing: a drill on its
    /// way goes only with the card it is of ([`App::put`]). Rows of Omni's are
    /// fetched on a thread and the card follows in [`App::loaded`]; a source
    /// that cannot be asked from one is asked here ([`App::asking`]), and
    /// until it answered the pane can be closed and does nothing else.
    /// `parser` reads the input that came meanwhile, which was made on the
    /// card before. `false` to quit.
    fn show(&mut self, n: u64, id: &str, parser: &mut Parser) -> Result<bool, String> {
        if self.loading.is_some() {
            self.tell(&wire::Say::Kept {
                n,
                why: "another card is loading".into(),
                elsewhere: false,
            });
            return Ok(true);
        }
        let mut saved = match (self.load)(id) {
            Ok(saved) => saved,
            Err(not) => return self.keep(n, not),
        };
        if saved.fetches {
            self.opening = true;
            let wait = self.restatus("show");
            self.send("show", &wait)?;
        }
        if let Some(job) = saved.job.take() {
            let asked = (self.clock)();
            let Ok((got, wake)) = fetch_on_thread(job) else {
                let why = "this pane could start no thread".into();
                return self.keep(
                    n,
                    Not {
                        why,
                        elsewhere: true,
                    },
                );
            };
            self.loading = Some(Loading {
                n: Some(n),
                id: id.to_string(),
                saved,
                asked,
                since: Instant::now(),
                said: None,
                got,
                wake,
            });
            return Ok(true);
        }
        let asked = Pending::read(&saved.json)
            .is_ok_and(|p| p.fetches())
            .then(|| (self.clock)());
        let got = if saved.fetches {
            let (got, sent) = self.asking(parser, |app, fetch| {
                content(&saved.json, &app.painter, fetch)
            })?;
            // Made on the card before, which is about to go.
            self.leaving = true;
            let open = self.held(&sent);
            self.leaving = false;
            if !open? {
                return Ok(false);
            }
            got
        } else {
            content(&saved.json, &self.painter, self.fetch)
        };
        match got {
            Ok(mut content) => {
                if let (Content::Dashboard { call, shown, .. }, Some(asked)) =
                    (&mut content, &asked)
                {
                    stamp(call, asked);
                    shown.clone_from(&call.intents);
                }
                self.put(Some(n), id, saved, content, parser)
            }
            Err(e) => {
                let not = Not::of(&e, saved.fetches);
                self.keep(n, not)
            }
        }
    }

    /// Asks for the rows of the pane's first cards, whose waiting cards are
    /// on screen (ADR-220): on a thread with `job`, the cards following in
    /// [`App::loaded`], or, with none, here ([`App::asking`]): until its
    /// source answered the pane can be closed and does nothing else.
    /// `false` to quit.
    fn ask_first(
        &mut self,
        json: &str,
        job: Option<Job>,
        parser: &mut Parser,
    ) -> Result<bool, String> {
        let (asked, since) = ((self.clock)(), Instant::now());
        self.trace.line("load", format_args!("what=first"));
        let (id, said) = (self.card.clone(), self.note.clone());
        let Some(job) = job else {
            let (got, sent) = self.asking(parser, |app, fetch| {
                Call::read_naming(json, &app.painter, fetch).map_err(|(card, e)| Fail {
                    why: e.to_string(),
                    elsewhere: false,
                    card,
                })
            })?;
            // Made on the waiting cards.
            if !self.held(&sent)? {
                return Ok(false);
            }
            return self.first(&id, (&asked, since, said), got, json.to_string(), parser);
        };
        let (got, wake) =
            fetch_on_thread(job).map_err(|_| "this pane could start no thread".to_string())?;
        self.loading = Some(Loading {
            n: None,
            id,
            saved: Saved {
                json: json.to_string(),
                fetches: true,
                job: None,
            },
            asked,
            since,
            said,
            got,
            wake,
        });
        Ok(true)
    }

    /// What `ask` gets on this thread of a source that cannot be asked from
    /// another, a warehouse (ADR-220), and what the terminal sent meanwhile,
    /// for [`App::held`]. Another thread reads the terminal until `ask`
    /// returns ([`Watch`]): a key or a signal that closes the pane ends the
    /// process there, the source not waited for, and a resize, a stop and
    /// the agent's questions wait for it. A `q` closes it there only where
    /// it would in the pane's own loop: not with the keys `?` shows up,
    /// which it closes, nor in a name being typed, where it is a letter
    /// ([`OnQ`]). [`DRAWS`] is held while `ask` reads and lays out the answer,
    /// and given up around each fetch so the source is asked without it.
    fn asking<T>(
        &self,
        parser: &mut Parser,
        ask: impl FnOnce(&Self, &Fetch<'_>) -> T,
    ) -> Result<(T, Vec<Event>), String> {
        let mut ask = Some(ask);
        let mut got = None;
        let q = if self.keeps.typing().is_some() {
            OnQ::Typed
        } else if self.help {
            OnQ::ClosesKeys
        } else {
            OnQ::Closes
        };
        let ending = kept_lines(&self.keeps);
        let sent = (self.watch)(parser, q, &ending, &mut || {
            if let Some(ask) = ask.take() {
                let held = RefCell::new(Some(draws()));
                let fetch = |query: Query<'_>, at: Instant| {
                    drop(held.take());
                    let rows = (self.fetch)(query, at);
                    held.replace(Some(draws()));
                    #[cfg(debug_assertions)]
                    read_wait(&self.trace);
                    rows
                };
                let got_it = ask(self, &fetch);
                drop(held);
                got = Some(got_it);
            }
        });
        got.map(|got| (got, sent))
            .ok_or_else(|| "the pane's source was not asked".to_string())
    }

    /// Acts on `sent`, what the terminal sent while a source held this
    /// thread ([`App::asking`]), in the order it came. `false` to quit.
    fn held(&mut self, sent: &[Event]) -> Result<bool, String> {
        if sent.is_empty() {
            return Ok(true);
        }
        self.trace
            .line("held", format_args!("events={}", sent.len()));
        self.handle(sent)
    }

    /// The pane's first cards, read from call `json`, are here, in place of
    /// their waiting cards, with what the dashboard file they were opened
    /// from saved as focused and hidden picked on them (ADR-198), asked for
    /// at `asked` and `since`, when the status line said `said`; or they
    /// are not to be had: then a pane an agent opened ends, and the agent
    /// is told; a person's stays, each waiting card saying why it has no
    /// rows, until it is closed. `false` to quit.
    fn first(
        &mut self,
        id: &str,
        (asked, since, said): (&str, Instant, Option<Note>),
        got: Result<Call, Fail>,
        json: String,
        parser: &mut Parser,
    ) -> Result<bool, String> {
        self.trace.line(
            "loaded",
            format_args!(
                "what=first ok={} ms={:.1}",
                if got.is_ok() { "yes" } else { "no" },
                since.elapsed().as_secs_f64() * 1000.0
            ),
        );
        let lost = match got {
            Ok(mut call) => {
                stamp(&mut call, asked);
                // What the pane had to say at its first frame stays said,
                // before what the cards say; what a key said since does not.
                self.note = None;
                let held = said.filter(|n| n.long != CHANGED);
                let mut content = Content::of(call);
                // Why the file's picks are not on the cards, where they
                // cannot be drawn so.
                let unpicked = self
                    .keeps
                    .doc()
                    .and_then(|doc| restore(&mut content, doc, &self.painter));
                let saved = Saved {
                    json,
                    // An error may quote a row of these cards as it might
                    // before they were asked for, and no more.
                    fetches: self.quotes_rows.get(),
                    job: None,
                };
                match self.put(None, id, saved, content, parser) {
                    Err(e) => Lost { why: e, card: None },
                    Ok(open) => {
                        // As at a first frame that has its rows: why the
                        // picks are not there stands for what the cards say.
                        let mut said = false;
                        if let Some(why) = unpicked.filter(|_| open) {
                            let left = self.note.take().filter(|n| n.long.starts_with(CHANGED));
                            self.note = Some(match left {
                                Some(_) => Note::from(format!("{CHANGED} {why}")),
                                None => Note::from(why),
                            });
                            said = true;
                        }
                        if let Some(held) = held.filter(|_| open) {
                            self.note = Some(match self.note.take() {
                                Some(said) => Note::from(format!("{} {}", held.long, said.long)),
                                None => held,
                            });
                            said = true;
                        }
                        if said {
                            let u = self.restatus("show");
                            self.send("show", &u)?;
                        }
                        return Ok(open);
                    }
                }
            }
            Err(fail) => Lost {
                why: fail.why,
                card: fail.card,
            },
        };
        if self.by_agent {
            return Err(lost.why);
        }
        if let Content::Waiting { lost: now, .. } = &mut self.content {
            *now = Some(lost);
        }
        self.opening = false;
        self.note = Some(Note::new(
            "the rows could not be fetched; the card says why",
            "no rows",
        ));
        self.begin("lost");
        self.lay_out()?;
        let u = self.draw_all("lost")?;
        self.send("lost", &u)?;
        Ok(true)
    }

    /// What ends once the rows asked for on a thread are here, for the loop
    /// to wake on beside the terminal: a card's, or a drill's. Where a card
    /// is asked for while a drill is on its way the card comes first, as
    /// [`App::loaded`] reads it first: shown, it takes the drill with the
    /// card before it, and not shown, it leaves the drill to be waited on.
    fn awaited(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        use std::os::fd::AsFd as _;
        let card = self.loading.as_ref().map(|l| l.wake.as_fd());
        card.or_else(|| self.drilling.as_ref().map(|d| d.wake.as_fd()))
    }

    /// What was being fetched is here, or is not to be had: a card's call
    /// or a drill's rows. `false` to quit.
    fn loaded(&mut self, parser: &mut Parser) -> Result<bool, String> {
        use std::sync::mpsc::TryRecvError;
        const ENDED: &str = "fetching the card's rows ended without them";
        // A card on its way is read before a drill ([`App::awaited`]).
        if let (None, Some(drilling)) = (&self.loading, &self.drilling) {
            let got = match drilling.got.try_recv() {
                Ok(got) => got,
                Err(TryRecvError::Empty) => return Ok(true),
                Err(TryRecvError::Disconnected) => return Err(ENDED.into()),
            };
            let Some(d) = self.drilling.take() else {
                return Ok(true);
            };
            let asked = d.asked.as_deref();
            let drawn = self.drilled(d.card, d.request, &d.within, d.note, asked, d.since, got)?;
            if let Some(u) = drawn {
                self.send("drill", &u)?;
            }
            return Ok(true);
        }
        let Some(loading) = &self.loading else {
            return Ok(true);
        };
        let got = match loading.got.try_recv() {
            Ok(got) => got,
            Err(TryRecvError::Empty) => return Ok(true),
            Err(TryRecvError::Disconnected) => return Err(ENDED.into()),
        };
        let Some(loading) = self.loading.take() else {
            return Ok(true);
        };
        let Loading {
            n,
            id,
            saved,
            asked,
            since,
            said,
            ..
        } = loading;
        let Some(n) = n else {
            return self.first(&id, (&asked, since, said), got, saved.json, parser);
        };
        match got {
            Ok(mut call) => {
                stamp(&mut call, &asked);
                let content = Content::of(call);
                self.put(Some(n), &id, saved, content, parser)
            }
            Err(fail) => self.keep(n, fail.not()),
        }
    }

    /// Puts card `id`, read from `saved` as question `n` asked, in place of
    /// the one on screen, once the input that came before it was acted on;
    /// with no question, the pane's first cards in place of their waiting
    /// cards, an error for cards that cannot be drawn. `false` to quit.
    fn put(
        &mut self,
        n: Option<u64>,
        id: &str,
        saved: Saved,
        content: Content,
        parser: &mut Parser,
    ) -> Result<bool, String> {
        let Saved { json, fetches, .. } = saved;
        self.leaving = true;
        for _ in 0..DRAIN_READS {
            match self.tty.waiting()? {
                Waiting::Nothing => break,
                Waiting::End => return Ok(false),
                Waiting::Input(bytes) => {
                    if !self.handle(&parser.parse(&bytes))? {
                        return Ok(false);
                    }
                }
            }
        }
        self.leaving = false;
        // A resize while the card loaded is read here, not after it: the
        // card is drawn once, at the size the split has now.
        let was = self.size;
        let resized = self.tty.size().filter(|now| *now != was);
        if let Some(now) = resized {
            self.size = now;
        }
        // Another card closes the keys `?` showed: the screen is drawn
        // whole, as at a new size.
        let whole = std::mem::take(&mut self.help) || resized.is_some();
        match self.swap(id, fetches, content, whole) {
            Ok(u) => {
                // What `w` saves is the call on screen now; the pane's
                // first cards are the call it already keeps, and the
                // dashboard it was opened from.
                if n.is_some() {
                    self.keeps.shows(json);
                }
                // A drill on its way was of the card that went.
                self.drilling = None;
                self.send("show", &u)?;
                self.tell(&match n {
                    Some(n) => wire::Say::Shown { n },
                    None => wire::Say::Ready,
                });
                Ok(true)
            }
            Err(e) => {
                if whole {
                    self.resize()?;
                }
                match n {
                    Some(n) => self.keep(n, Not::of(&e, fetches)),
                    None => Err(e),
                }
            }
        }
    }

    /// Keeps the card on screen, and says that the card asked for in
    /// question `n` is not there.
    fn keep(&mut self, n: u64, not: Not) -> Result<bool, String> {
        let Not { why, elsewhere } = not;
        self.opening = false;
        // Why is for the agent, whose words it is in; the user asks it.
        let u = self.say(
            "show",
            Note::new(
                "another card was not opened; ask the agent why",
                "a card was not opened",
            ),
        );
        self.send("show", &u)?;
        self.tell(&wire::Say::Kept { n, why, elsewhere });
        Ok(true)
    }

    /// The update that puts card `id` in place of the one on screen: every
    /// new picture is placed before an old one is deleted, or, where the
    /// size changed (`resized`), the screen cleared and drawn whole at the
    /// new size, in the same one update. `fetches` says its rows come from
    /// a source. On an error the pane is as it was.
    fn swap(
        &mut self,
        id: &str,
        fetches: bool,
        content: Content,
        resized: bool,
    ) -> Result<Update, String> {
        // Whether the card on screen has its title on the view's first rows.
        let titled = self.kept_rows(self.page().offset) > 0;
        let old = (
            std::mem::replace(&mut self.content, content),
            std::mem::take(&mut self.slots),
            std::mem::take(&mut self.ids),
            self.overlay.take(),
            self.narrow,
            std::mem::take(&mut self.sizes),
            std::mem::take(&mut self.lost),
            self.kept.take(),
            self.kept_sent,
        );
        let drawn = self.lay_out().and_then(|()| {
            for (id, was) in self.ids.iter_mut().zip(&old.2) {
                *id = other_id(*was);
            }
            self.begin("show");
            let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
            if resized {
                bytes.extend(pane::CLEAR.as_bytes());
                bytes.extend(self.page_bytes());
            }
            let mut cards = 0;
            for i in 0..self.drawn() {
                cards += usize::from(self.draw_card(i, self.ids[i], "show", &mut bytes)?);
            }
            // The pointer may rest on a mark of the new card: its tooltip
            // is there at once, under the id the old one does not have.
            let target = self.pointed();
            if let Some((s, h)) = target {
                let id = if old.3.map(|o| o.id) == Some(OVERLAY_IDS[0]) {
                    OVERLAY_IDS[1]
                } else {
                    OVERLAY_IDS[0]
                };
                if let Some((placed, tip)) = self.overlay_bytes(s, h, id, "show", TipAt::Any)? {
                    bytes.extend(placed);
                    self.overlay = Some(Overlay {
                        target: (s, h),
                        id,
                        tip,
                    });
                }
            }
            Ok((bytes, cards))
        });
        let (mut bytes, cards) = match drawn {
            Ok(drawn) => drawn,
            Err(e) => {
                (
                    self.content,
                    self.slots,
                    self.ids,
                    self.overlay,
                    self.narrow,
                    self.sizes,
                    self.lost,
                    self.kept,
                    self.kept_sent,
                ) = old;
                return Err(e);
            }
        };
        let (was, _, ids, overlay, ..) = old;
        // A clear deleted them already.
        for id in ids.into_iter().filter(|_| !resized) {
            bytes.extend(self.delete(id));
        }
        // The title kept over the page before goes with its cards: the new
        // page stands at its top, under its own heading.
        if titled && !resized {
            bytes.extend(self.delete(TITLE_ID));
        }
        if let Some(overlay) = overlay.filter(|_| !resized) {
            bytes.extend(self.delete(overlay.id));
            bytes.extend(self.delete(overlay.id + TIP_OFFSET));
        }
        let last = std::mem::replace(&mut self.card, id.to_string());
        self.before = match was {
            Content::Dashboard { call, state, .. } if !state.is_empty() => {
                Some((last, call, state))
            }
            _ => None,
        };
        self.opening = false;
        // A key left out as the card before went is said to be, then what
        // the new cards say.
        let changed = self.note.take().filter(|n| n.long == CHANGED);
        self.note = match (changed, read_note(&self.content, &self.painter)) {
            (Some(changed), Some(said)) => Some(Note::from(format!("{} {said}", changed.long))),
            (changed, said) => changed.or(said.map(Note::from)),
        };
        self.quotes_rows.set(self.quotes_rows.get() || fetches);
        self.fence = Some(Instant::now());
        self.answers_due = self.answers_due.saturating_add(1);
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        bytes.extend(pane::FENCE.as_bytes());
        Ok(Update { bytes, cards })
    }

    /// Takes the screen again after a stop, at `size`: what the terminal
    /// still owed went with the input thrown away as it stopped.
    fn again(&mut self, size: (u16, u16)) -> Result<(), String> {
        self.size = size;
        self.fence = None;
        self.answers_due = 0;
        self.resize()
    }

    fn resize(&mut self) -> Result<(), String> {
        self.begin("resize");
        self.lay_out()?;
        let u = self.draw_all("resize")?;
        self.send("resize", &u)
    }
}

/// A card has two image ids: the other of the two `id` is one of.
fn other_id(id: u32) -> u32 {
    if id % 2 == FIRST_ID % 2 {
        id + 1
    } else {
        id - 1
    }
}

/// Why `d` does nothing on a card.
const NO_DRILL: &str = "d drills only a card drawn from an Omni date field";

/// The card a drill draws: `request` with the rows `fetched` for it, kept
/// only inside every period of `within`, and mended as the chart tool
/// mends a card. The rows outside are dropped as they arrive.
fn drill_intent(
    painter: &EnginePainter,
    request: &tiles_intent::Request,
    within: &[(String, String)],
    fetched: Fetched,
) -> Result<Intent, String> {
    let mut intent = request
        .clone()
        .with_table(&fetched.table)
        .map(|i| state::inside(&i, within))
        .map_err(|e| e.to_string())?;
    if intent.table.rows.is_empty() {
        return Err("Omni has no rows inside that period".into());
    }
    intent.notes.extend(fetched.notes);
    painter.mend(&mut intent);
    Ok(intent)
}

/// In a build with debug assertions, waits `TILES_TEST_ROWS_WAIT`
/// milliseconds, a minute at the most, before a thread asks for a call's
/// rows, so a pane's waiting cards can be seen and timed.
#[cfg(debug_assertions)]
fn rows_wait() {
    let wait = std::env::var("TILES_TEST_ROWS_WAIT")
        .ok()
        .and_then(|ms| ms.parse::<u64>().ok());
    if let Some(ms) = wait {
        std::thread::sleep(Duration::from_millis(ms.min(60_000)));
    }
}

/// In a build with debug assertions, waits `TILES_TEST_READ_WAIT`
/// milliseconds, a minute at the most, on the pane's own thread each time a
/// source it asked there has answered, with [`DRAWS`] held as it is while the
/// answer is read, so a pane closed then can be seen to wait for the read.
#[cfg(debug_assertions)]
fn read_wait(trace: &Trace) {
    let wait = std::env::var("TILES_TEST_READ_WAIT")
        .ok()
        .and_then(|ms| ms.parse::<u64>().ok());
    if let Some(ms) = wait {
        let ms = ms.min(60_000);
        trace.line("read", format_args!("wait={ms}"));
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// In a build with debug assertions and with `TILES_TEST_WAREHOUSE_WAIT`
/// set, a warehouse that answers every query that many milliseconds later,
/// a minute at the most, with three rows of its own, so a pane's wait for a
/// warehouse can be seen and timed where none is configured.
#[cfg(debug_assertions)]
struct SlowWarehouse(Duration);

#[cfg(debug_assertions)]
impl SlowWarehouse {
    /// What its rows go by.
    const ORIGIN: &'static str = "Test warehouse";

    /// The one the environment asks for, if it does.
    fn from_env() -> Option<Self> {
        let ms = std::env::var("TILES_TEST_WAREHOUSE_WAIT").ok()?;
        let ms = ms.parse::<u64>().ok()?;
        Some(Self(Duration::from_millis(ms.min(60_000))))
    }
}

#[cfg(debug_assertions)]
impl Source for SlowWarehouse {
    fn name(&self) -> &'static str {
        "test-warehouse"
    }

    fn usage(&self) -> &'static str {
        "tiles test-warehouse"
    }

    fn doctor(&self) -> Vec<String> {
        Vec::new()
    }

    fn command(&self, _: &[String]) -> Result<String, String> {
        Err("the test warehouse has no command".into())
    }

    fn offer(&self) -> Option<tiles_mcp::source::Offer> {
        Some(tiles_mcp::source::Offer {
            name: self.name(),
            origin: Self::ORIGIN,
            tools: Vec::new(),
            instruction: String::new(),
            chart_line: String::new(),
            tool_timeout: self.0,
        })
    }

    fn fetch(
        &self,
        _: &tiles_intent::source::WarehouseSource,
        _: Instant,
    ) -> Option<Result<Fetched, String>> {
        const ROWS: &[u8] =
            br#"[{"day":"Mon","orders":3},{"day":"Tue","orders":5},{"day":"Wed","orders":4}]"#;
        std::thread::sleep(self.0);
        let format = tiles_intent::source::FileFormat::Json;
        Some(
            tiles_intent::source::read_rows(ROWS, format)
                .map(|table| Fetched {
                    origin: Self::ORIGIN.into(),
                    ..Fetched::omni(table)
                })
                .map_err(|e| e.to_string()),
        )
    }
}

/// Whose Omni login a thread asks with.
#[derive(Clone)]
enum By {
    /// The session's of the agent that opened the pane, where it has one.
    Agent(Option<agent::Omni>),
    /// The own one of the person who started the pane.
    Person,
}

impl By {
    /// The login, or why there is none.
    fn login(&self) -> Result<tiles_omni::OmniConfig, String> {
        match self {
            Self::Agent(session) => crate::serve::pane_login(session.as_ref()),
            Self::Person => crate::serve::own_login(),
        }
    }
}

/// The job that reads call `json` with the rows its cards name, for a
/// thread: Omni's through `omni`, made where it holds no client yet from
/// the login of `by`; a file's from the working folder. With `asks_omni`
/// the login is found first, so that there is none is this pane's own
/// reason. No warehouse is asked from a thread (ADR-220).
fn read_job(json: String, omni: crate::serve::SharedOmni, by: By, asks_omni: bool) -> Job {
    Box::new(move || {
        #[cfg(debug_assertions)]
        rows_wait();
        let login = || by.login();
        if asks_omni {
            crate::serve::omni_of(&omni, login).map_err(|why| Fail {
                why,
                elsewhere: true,
                card: None,
            })?;
        }
        let ask = |query: Query<'_>| match query {
            Query::Omni(source) => crate::serve::omni_of(&omni, login)
                .and_then(|client| crate::serve::omni_rows(client, source)),
            Query::Warehouse(_) => Err("no warehouse is asked here".into()),
            Query::File(source) => crate::file_rows::fetch(source),
        };
        read_held(&json, &ask)
    })
}

/// `next`, in which card `card` went one drill level down or up from
/// `state`, without the selection made on that card, when `draws` accepts
/// the card it then draws; else the note that the card cannot be drawn.
fn redrill(
    call: &Call,
    state: &State,
    mut next: State,
    card: usize,
    forms: &[tiles_engine::Form],
    draws: impl FnOnce(&Intent) -> bool,
) -> Result<State, String> {
    next.redrilled(state);
    let cards = next.apply(&call.intents, forms);
    let intent = cards.get(card).ok_or("no such card")?;
    if draws(intent) {
        Ok(next)
    } else {
        Err(format!(
            "{} kept its picture: it cannot be drawn at that period",
            intent.title
        ))
    }
}

/// What the status line says while a drill of the card titled `title`
/// asks for `request`'s rows, and once it draws them: the timeframe, never
/// the period, a label from the card's rows, which its subtitle shows as
/// pixels.
fn drill_words(title: &str, request: &tiles_intent::Request) -> (String, String) {
    let frame = request.fields.get("x").map_or("", |x| {
        x.rsplit('[').next().unwrap_or("").trim_end_matches(']')
    });
    (
        format!("{title}: asking Omni for the period by {frame}…"),
        format!("{title}: the period by {frame}"),
    )
}

/// A planned drill: the request, the periods, the card's title.
type Planned = (tiles_intent::Request, Vec<(String, String)>, String);

/// What a drill into row `row` of card `card` asks: the request with the
/// next finer timeframe, every period the card is inside (the new one
/// last, as a column and its label), and the card's title.
fn plan_drill(
    call: &Call,
    shown: &[Intent],
    state: &State,
    card: usize,
    row: usize,
) -> Result<Planned, String> {
    let levels = state.drills.get(&card).map_or(&[][..], Vec::as_slice);
    let from = levels
        .last()
        .map_or_else(|| call.requests.get(card), |d| Some(&d.request))
        .ok_or("no such card")?;
    let intent = shown.get(card).ok_or("no such card")?;
    let label = intent
        .column("x")
        .and_then(|c| intent.table.rows.get(row)?.get(c))
        .map(tiles_intent::Cell::label)
        .ok_or("no period under the pointer")?;
    let request = state::drill(from, &label)?;
    let mut within: Vec<(String, String)> = levels.iter().map(|d| d.within.clone()).collect();
    within.push((from.fields.get("x").cloned().unwrap_or_default(), label));
    Ok((request, within, intent.title.clone()))
}

/// One cell in device pixels, from the terminal's `CSI 16 t` reply or the
/// window size, read as start-up reads it.
fn cell_of(terminal: Terminal, reply: Option<(u16, u16)>, scale: f32) -> Option<(u16, u16)> {
    tiles_term::detect::cell_px(terminal, reply, screen::window_cell(), scale).map(|(c, _)| c)
}

/// One cell in device pixels as the pane starts: the terminal's, from its
/// `reply` or the `window`, else the server's default cell, 8 by 16 CSS px,
/// at `scale`, as `tiles run` passes it (ADR-179).
fn start_cell(
    terminal: Terminal,
    reply: Option<(u16, u16)>,
    window: Option<(u16, u16)>,
    scale: f32,
) -> (u16, u16) {
    let px = |css: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped first.
        let px = (css * scale).round().clamp(1.0, f32::from(u16::MAX)) as u16;
        px
    };
    tiles_term::detect::cell_px(terminal, reply, window, scale)
        .map_or_else(|| (px(8.0), px(16.0)), |(c, _)| c)
}

/// The displays this pane's scale may come from (ADR-179): none where
/// `TILES_SCALE` sets it, else those `keep` starts asking
/// ([`crate::displays::for_pane`]).
fn displays_of(
    env: &dyn Fn(&str) -> Option<String>,
    keep: impl FnOnce(&dyn Fn(&str) -> Option<String>) -> fn() -> crate::displays::Displays,
) -> fn() -> crate::displays::Displays {
    if env("TILES_SCALE").is_some() {
        crate::displays::none
    } else {
        keep(env)
    }
}

/// The look this pane draws with: the environment's
/// ([`tiles_mcp::look_from_env`]), at the scale [`crate::run::scale`] finds
/// (ADR-179): `TILES_SCALE` when set, as the session that opened the pane
/// gives it; else what `terminal` proves by `reply`, its `CSI 16 t` cell,
/// beside the `window`'s; else the scale every one of the Mac's `displays`
/// has; else the saved one; else the 2 of before.
fn look_of(
    env: &dyn Fn(&str) -> Option<String>,
    terminal: Terminal,
    reply: Option<(u16, u16)>,
    window: Option<(u16, u16)>,
    displays: fn() -> crate::displays::Displays,
) -> Look {
    // The pane's own probe asks the cell alone, of all that proves a scale.
    let replies = tiles_term::detect::Replies {
        cell_px: reply,
        ..Default::default()
    };
    let found = crate::run::scale(Some(&replies), env, terminal, window, displays)
        .map(|(scale, _)| scale.to_string());
    tiles_mcp::look_from_env(&|k| match &found {
        Some(scale) if k == "TILES_SCALE" => Some(scale.clone()),
        _ => env(k),
    })
}

/// The cells a height in CSS pixels covers, for cells `cell` CSS pixels
/// tall.
fn cell_rows(height: f32, cell: f32) -> u16 {
    let rows = (height / cell - 0.01).ceil();
    if rows.is_finite() && rows >= 1.0 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
        let r = rows.min(f32::from(u16::MAX)) as u16;
        r
    } else {
        1
    }
}

/// Runs `tiles pane` with the registered data `sources` and returns its
/// exit code.
pub fn main(words: &[String], sources: &[&dyn Source]) -> ExitCode {
    let started = Instant::now();
    // The session's side, for an add-on with no MCP server (ADR-213).
    if words.first().map(String::as_str) == Some(session::FLAG) {
        if words.len() > 1 {
            let why = format!("pane {} takes no arguments", session::FLAG);
            return crate::help::Misuse::of("pane", why).exit();
        }
        return crate::serve::pane_session(sources);
    }
    let args = match parse_args(words) {
        Ok(args) => args,
        Err(why) => return crate::help::Misuse::of("pane", why).exit(),
    };
    #[cfg(debug_assertions)]
    let slow = SlowWarehouse::from_env();
    #[cfg(debug_assertions)]
    let with_slow: Vec<&dyn Source> = sources
        .iter()
        .copied()
        .chain(slow.as_ref().map(|slow| slow as &dyn Source))
        .collect();
    #[cfg(debug_assertions)]
    let sources = &with_slow[..];
    // Asked before the card is read, so the answer may be in by the first
    // frame; one kept from the last pane is used at once (ADR-179).
    let displays = displays_of(&crate::serve::env, crate::displays::for_pane);
    let shown = run(words, &args, sources, started, displays);
    // Never given back: a thread that fetches a card's rows goes no further
    // into the drawing library while the process ends.
    let _ends = std::mem::ManuallyDrop::new(draws());
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tiles pane: {}", one_line(&e));
            ExitCode::FAILURE
        }
    }
}

/// Starts this pane again without [`open::LINE_ENV`], so no program it starts
/// gets the line's token, and with the address it holds where `args` need it;
/// returns only why it could not. Safe Rust cannot take a variable out of the
/// process that runs.
fn without_line_env(words: &[String], args: &Args) -> String {
    let Ok(tiles) = std::env::current_exe() else {
        return "where tiles is cannot be read".into();
    };
    let mut again = std::process::Command::new(tiles);
    again.arg("pane").args(words).env_remove(open::LINE_ENV);
    if args.linked && args.agent.is_none() {
        let Some(address) = crate::serve::env(open::LINE_ENV) else {
            return link::GONE.into();
        };
        again.args(["--agent", &address]);
    }
    format!("tiles could not be started again: {}", again.exec().kind())
}

fn run(
    words: &[String],
    args: &Args,
    sources: &[&dyn Source],
    started: Instant,
    displays: fn() -> crate::displays::Displays,
) -> Result<(), String> {
    if std::env::var_os(open::LINE_ENV).is_some() {
        return Err(without_line_env(words, args));
    }
    if args.linked && args.agent.is_none() {
        return Err(link::GONE.into());
    }
    // The agent may show another card in its pane, which the file named at
    // the start would not be.
    if args.save.is_some() && args.agent.is_some() {
        return Err("--save keeps a pane a person opened; in one the agent opened, press w".into());
    }
    let (link, note) = match args
        .agent
        .as_deref()
        .map(|address| link::Guest::open(address, &args.fixture))
    {
        None => (None, None),
        Some(Ok(guest)) => (Some(guest), None),
        Some(Err(e)) if args.linked => return Err(e),
        Some(Err(e)) => (None, Some(e)),
    };
    let link = RefCell::new(link);
    // A refusal of a card's fetched rows may quote one, so the agent is told
    // only that there was one, and reads why from the chart tool.
    let quotes_rows = Cell::new(false);
    let shown = show(args, sources, started, &link, note, &quotes_rows, displays);
    end(&link, shown, quotes_rows.get(), &agent::run)
}

/// Ends the pane as `shown` says it went, in this order. The server is told
/// first, so it never waits on a terminal. Then a pane that ended well closes
/// the split it is in where its terminal keeps that open after the pane, as
/// Ghostty does a split it was given a command for (ADR-224): the server
/// names such a split over the line, a pane told of none asks nothing, and a
/// split that does not close is left to Ghostty, which says there that the
/// process ended until a key is pressed. The screen the pane still holds
/// goes back last, so a split that closes shows nothing in between. A pane
/// that failed gave its screen back already, and its split stays, with why.
fn end<S>(
    link: &Link,
    shown: Result<S, String>,
    quotes_rows: bool,
    run: &open::Run<'_>,
) -> Result<(), String> {
    if let Some(agent) = link.borrow().as_ref() {
        agent.say(&match &shown {
            Ok(_) => wire::Say::Closed,
            Err(_) if quotes_rows => wire::Say::Failed {
                why: NO_ROWS.into(),
            },
            Err(e) => wire::Say::Failed { why: one_line(e) },
        });
    }
    let screen = shown?;
    // The line is read once more: the server names the split after Ghostty
    // answered it, which may be after the pane last read.
    let kept = link.borrow_mut().as_mut().and_then(|agent| {
        agent.read();
        agent.kept().cloned()
    });
    if let Some(kept) = kept {
        let _ = open::close(&kept, run);
    }
    drop(screen);
    Ok(())
}

/// Shows the pane `args` names until it ends, and returns the screen it
/// still holds then: [`end`] gives it back. `quotes_rows` is set once an
/// error may quote a fetched row.
#[allow(clippy::too_many_lines)] // One start, step by step.
fn show(
    args: &Args,
    sources: &[&dyn Source],
    started: Instant,
    link: &Link,
    note: Option<String>,
    quotes_rows: &Cell<bool>,
    displays: fn() -> crate::displays::Displays,
) -> Result<Option<screen::Screen>, String> {
    // Read before anything slow, to tell whether it changes meanwhile.
    let first_size = screen::size();
    let folder = PathBuf::from(".");
    let input = open_input(&args.fixture, args.agent.is_some(), &folder)?;
    // A chart call file, or a dashboard file Tiles did not save here as it
    // is, may run someone else's queries with this login: shown and asked
    // about before the screen is taken and before anything is asked for
    // (ADR-198).
    let own = own::Own::at(own::path(&crate::serve::env));
    let mut ask = ask_terminal;
    let terminal = {
        use std::io::IsTerminal as _;
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
    };
    let ask: Option<own::Ask<'_>> = if terminal { Some(&mut ask) } else { None };
    if !input.admitted(&own, ask)? {
        println!("{}", own::NOT_OPENED);
        return Ok(None);
    }
    let Opened {
        json,
        doc: opened,
        name,
        ..
    } = input;
    let painter = EnginePainter::new()?;
    // A pane an agent opened reaches what its session does and no more
    // (ADR-071): the Omni CLI's login is a person's own unless `tiles run`
    // or the Codex install counted it (ADR-072). The login is found before
    // any row is asked for, so why there is none quotes no row and the agent
    // is told it.
    let session: SessionOmni = RefCell::new(
        link.borrow()
            .as_ref()
            .and_then(|agent| agent.omni().cloned()),
    );
    let login = || {
        if args.agent.is_some() {
            crate::serve::pane_login(session.borrow().as_ref())
        } else {
            crate::serve::own_login()
        }
    };
    let fetcher = crate::serve::Fetcher::new(sources, login);
    let asks = tiles_mcp::card::call_asks(&json).unwrap_or_default();
    if args.agent.is_some() && asks.omni {
        fetcher.omni_login()?;
    }
    quotes_rows.set(asks != tiles_mcp::card::Asks::default());
    let load = |id: &str| {
        let not = |elsewhere| {
            move |e: String| Not {
                why: one_line(&e),
                elsewhere,
            }
        };
        let json = read_call(id, true).map_err(not(false))?;
        let asks = tiles_mcp::card::call_asks(&json).map_err(|e| not(false)(e.to_string()))?;
        if asks.warehouse {
            fetcher.warehouse().map_err(not(true))?;
            if asks.omni {
                fetcher.omni_login().map_err(not(true))?;
            }
        }
        let job = (asks.omni && !asks.warehouse).then(|| {
            read_job(
                json.clone(),
                fetcher.shared_omni(),
                By::Agent(session.borrow().clone()),
                true,
            )
        });
        Ok(Saved {
            json,
            fetches: asks != tiles_mcp::card::Asks::default(),
            job,
        })
    };
    let fetch = |query: Query<'_>, at: Instant| fetcher.fetch(query, at);
    // Whose Omni login a thread asks with: the session's, or a person's own.
    let by = || {
        if args.agent.is_some() {
            By::Agent(session.borrow().clone())
        } else {
            By::Person
        }
    };
    let rows = |source: &OmniSource| -> RowsJob {
        let (omni, by, source) = (fetcher.shared_omni(), by(), source.clone());
        Box::new(move || {
            crate::serve::omni_of(&omni, || by.login())
                .and_then(|omni| crate::serve::omni_rows(omni, &source))
                .map_err(|e| format!("omni: {e}"))
        })
    };
    // A call whose rows come from a source is drawn first as its waiting
    // cards, and its rows are asked for once the screen shows them
    // (ADR-220). A person's Omni login is found before that, as an agent's
    // is above, and so is a source that runs a warehouse query, so that
    // there is none is a line in the shell.
    let waiting = match Pending::read(&json) {
        Ok(cards) => cards.fetches().then_some(cards),
        Err(_) if stress_of(&json).is_some() => None,
        Err(e) => return Err(tiles_mcp::card::Refusal::Intent(e).to_string()),
    };
    if waiting.is_some() && args.agent.is_none() && asks.omni {
        fetcher.omni_login().map_err(|e| format!("omni: {e}"))?;
    }
    if waiting.is_some() && asks.warehouse {
        fetcher.warehouse().map_err(|e| format!("warehouse: {e}"))?;
    }
    let mut content = match &waiting {
        Some(cards) => Content::Waiting {
            cards: cards.clone(),
            lost: None,
        },
        None => content(&json, &painter, &fetch)?,
    };
    // What a saved dashboard kept as focused and hidden goes on cards that
    // are drawn: here where the call holds its rows, else once they are
    // here ([`App::first`]).
    let restored = opened
        .as_ref()
        .and_then(|doc| restore(&mut content, doc, &painter));
    // Why the line could not be opened, then which titles the file's day
    // dates, then what the file's picks or the cards say.
    let dated = opened.as_ref().and_then(first_dated);
    let said = [
        note,
        dated,
        restored.or_else(|| read_note(&content, &painter)),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    let note = (!said.is_empty()).then(|| said.join(" "));
    // Saved before the screen is taken, so a card that cannot be saved or a
    // file that cannot be written is said in plain words. Cards that wait
    // for their rows are saved with the view the file they were opened from
    // holds, which stands until they are drawn.
    let mut saving = match (&args.save, &content) {
        (None, _) => None,
        (Some(path), Content::Dashboard { state, .. }) => Some(saved::Saving::start(
            path,
            &json,
            opened.as_ref(),
            state,
            &own,
        )?),
        (Some(path), Content::Waiting { cards, .. }) => {
            let view = opened.as_ref().map_or_else(State::default, |doc| {
                saved::state_of(&doc.placed_view(), cards.cards.len())
            });
            Some(saved::Saving::start(
                path,
                &json,
                opened.as_ref(),
                &view,
                &own,
            )?)
        }
        (Some(_), Content::Stress { .. }) => {
            return Err("the stress grid is no dashboard, so it cannot be saved".into());
        }
    };
    // What `w` saves: the dashboard `--save` wrote, else the one opened.
    let kept = saving.as_ref().map(|s| s.doc().clone()).or(opened);
    let keeps = saved::Keep::new(json.clone(), kept, name, folder).noting(own);
    let raw = std::env::var_os("TILES_TRACE_RAW")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    let trace = Arc::new(Trace::open(args.trace.as_deref(), started)?.raw_to(raw)?);
    let signals = screen::Signals::register()?;
    // A pane closed while a source holds its thread ends there, and names
    // the file `--save` wrote before the screen, which stands, then the
    // files saved under a name.
    let ending = saving.as_ref().map(saved_lines).unwrap_or_default();
    let watch = |parser: &mut Parser, q: OnQ, kept: &[String], ask: &mut dyn FnMut()| {
        signals.watched(parser, q, &[ending.as_slice(), kept].concat(), ask)
    };
    let screen = screen::Screen::take()?;
    let mut parser = Parser::new();
    let probed = screen.probe(PROBE_WAIT, &mut parser);
    let env = |k: &str| std::env::var(k).ok();
    let found = tiles_term::detect::detect(&env, None).ok();
    let terminal = found.as_ref().map_or(Terminal::Unknown, |d| d.terminal);
    let look = look_of(
        &crate::serve::env,
        terminal,
        probed.cell,
        screen::window_cell(),
        displays,
    );
    let keeps_presses = terminal == Terminal::Rex && found.is_some_and(|d| d.multiplexer.is_none());
    let settled = size::settle(
        args.agent.is_some(),
        first_size,
        screen::size,
        |within| signals.wait_signal(within),
        || {
            let page = painter.engine().tokens().palette(look.theme).page();
            screen::write(pane::blank([page.r, page.g, page.b]).as_bytes())
        },
    )?;
    let Some(size) = settled.size else {
        return Ok(Some(screen));
    };
    let cell = start_cell(terminal, probed.cell, screen::window_cell(), look.scale);
    screen::write(modes(probed).as_bytes())?;
    trace.line(
        "start",
        format_args!(
            "terminal={} pixels={} cell={}x{} scale={}",
            terminal.name(),
            if probed.pixels { "yes" } else { "no" },
            cell.0,
            cell.1,
            look.scale
        ),
    );
    trace.line(
        "size",
        format_args!(
            "waited_ms={:.3} rows={} cols={}",
            settled.waited.as_secs_f64() * 1000.0,
            size.0,
            size.1
        ),
    );
    trace::sample(Arc::clone(&trace), SAMPLE_EVERY);
    let mut app = App {
        painter,
        fetch: &fetch,
        content,
        look,
        terminal,
        cell,
        size,
        pixels: probed.pixels,
        moves: Moves::of(terminal),
        sizes: Vec::new(),
        slots: Vec::new(),
        narrow: None,
        kept: None,
        kept_sent: None,
        ids: Vec::new(),
        lost: Vec::new(),
        overlay: None,
        help: false,
        pointer: None,
        astray: false,
        offered: Cell::default(),
        note: note.map(Note::from),
        focus: probed.focus,
        arrived: false,
        pressed: false,
        keeps_presses,
        card: args.fixture.clone(),
        before: None,
        loading: None,
        drilling: None,
        opening: waiting.is_some(),
        leaving: false,
        fence: None,
        // A late reply to the probe is not the answer to a fence.
        answers_due: u32::from(!probed.answered),
        tty: &screen::Held,
        load: &load,
        rows: &rows,
        watch: &watch,
        clock: &clock::now,
        by_agent: args.agent.is_some(),
        quotes_rows,
        omni: &session,
        order: wire::Order::default(),
        agent: link,
        keeps,
        trace,
        update: 0,
    };
    app.begin("first");
    app.lay_out()?;
    let first = app.draw_all("first")?;
    app.send("first", &first)?;
    // The pane is ready once its cards are drawn: at once where the call
    // holds its rows, else once they are here ([`App::first`]).
    let open = if let Some(cards) = &waiting {
        let job = (!cards.asks_warehouse())
            .then(|| read_job(json.clone(), fetcher.shared_omni(), by(), asks.omni));
        app.ask_first(&json, job, &mut parser)?
    } else {
        if let Some(agent) = link.borrow().as_ref() {
            agent.say(&wire::Say::Ready);
        }
        true
    };
    #[cfg(debug_assertions)]
    assert!(
        std::env::var_os("TILES_PANE_TEST_PANIC").is_none(),
        "TILES_PANE_TEST_PANIC: a panic after the first frame, to prove the screen comes back"
    );
    if open {
        serve(&mut app, &signals, probed, parser)?;
    }
    // A pane whose first cards were left without rows said why on them, and
    // says it once more as it ends: it showed no card.
    let lost = match &app.content {
        Content::Waiting {
            lost: Some(lost), ..
        } => Some(lost.why.clone()),
        _ => None,
    };
    let kept = kept_lines(&app.keeps);
    if lost.is_none() && saving.is_none() && kept.is_empty() {
        // Nothing to say once the screen is back: [`end`] gives it back,
        // after it closes the split the pane is in (ADR-224).
        return Ok(Some(screen));
    }
    drop(screen);
    // Saved again with what was focused and hidden, once the screen is
    // back, so a failure to write is seen. Cards closed before their rows
    // came keep the file written before the screen, which is named too.
    if let Some(saving) = &mut saving {
        if let Content::Dashboard { state, .. } = &app.content {
            saving.write(state)?;
        }
        for line in saved_lines(saving) {
            println!("{line}");
        }
    }
    for line in kept {
        println!("{line}");
    }
    lost.map_or(Ok(None), Err)
}

/// The lines a pane ends with about the dashboard `--save` wrote: its file,
/// the day its titles date, and what it holds.
fn saved_lines(saving: &saved::Saving) -> Vec<String> {
    let path = one_line(&saving.path().display().to_string());
    let mut lines = vec![format!("tiles pane: saved the dashboard to {path}")];
    if let Some(dated) = saved::dated(saving.doc()) {
        lines.push(format!(
            "tiles pane: {dated}; the rows are asked for again when it opens"
        ));
    }
    lines.extend(own::holds(saving.doc()));
    lines
}

/// The lines a pane ends with about each file saved under a name: what it
/// holds, which the status line had no room to say.
fn kept_lines(keeps: &saved::Keep) -> Vec<String> {
    let mut lines = Vec::new();
    for path in keeps.written() {
        let shown = one_line(&path.display().to_string());
        let doc = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| Document::read(&text).ok());
        if let Some(doc) = doc {
            lines.push(format!("tiles pane: saved the dashboard to {shown}"));
            lines.extend(own::holds(&doc));
        }
    }
    lines
}

/// The mouse modes the pane turns on once it has its size.
fn modes(probed: screen::Probed) -> String {
    let mut modes = pane::MOUSE.to_string();
    if probed.pixels {
        modes.push_str(pane::PIXEL_MOUSE);
    }
    modes
}

/// Reads input and signals until the pane ends, with `parser`, which read
/// the start-up probe's replies.
fn serve(
    app: &mut App,
    signals: &screen::Signals,
    probed: screen::Probed,
    mut parser: Parser,
) -> Result<(), String> {
    let mut events = Vec::new();
    let modes = modes(probed);
    // When the ESC that began nothing yet was read, or the ESC and the
    // byte after it that began no string yet.
    let mut lone: Option<Instant> = None;
    loop {
        lone = parser.waits().then(|| lone.unwrap_or_else(Instant::now));
        let ready = {
            use std::os::fd::AsFd as _;
            let agent = app.agent.borrow();
            // The only timer: while an ESC waits to be the Escape key, or
            // an ESC and the byte after it to be a character typed with Alt.
            let within = lone.map(|at| ESCAPE_WAIT.saturating_sub(at.elapsed()));
            signals.wait(agent.as_ref().map(|a| a.as_fd()), app.awaited(), within)
        };
        if ready.quit {
            break;
        }
        if ready.cont {
            // The shell drew on the screen meanwhile, and the size may be
            // another; every card is drawn again.
            screen::take_again(&modes)?;
            app.again(screen::size())?;
        }
        if ready.stop {
            // The screen is the shell's until SIGCONT takes it again, which
            // draws every card and reads what waits.
            signals.stop();
            // What the terminal sent as the screen went back was thrown
            // away, so a report or a paste cut there never ends: the pane
            // reads from the start again.
            parser = Parser::new();
            continue;
        }
        // Drawn again even at the same size: a terminal may have dropped
        // the pictures drawn while it resized.
        if ready.resize {
            app.size = screen::size();
            app.trace
                .line("winch", format_args!("size={}x{}", app.size.0, app.size.1));
            // A terminal that answered `CSI 16 t` answers again, and a new
            // cell size arrives as input; one that did not may report the
            // window in pixels.
            if probed.cell.is_some() {
                screen::write(pane::CELL_SIZE.as_bytes())?;
            } else {
                app.cell = cell_of(app.terminal, None, app.look.scale).unwrap_or(app.cell);
            }
            app.resize()?;
        }
        if ready.agent {
            match app.answer() {
                Asked::Nothing => {}
                Asked::Close => break,
                Asked::Show(n, card) => {
                    if !app.show(n, &card, &mut parser)? {
                        break;
                    }
                }
            }
        }
        if ready.loaded && !app.loaded(&mut parser)? {
            break;
        }
        if ready.input {
            let bytes = match app.tty.waiting()? {
                Waiting::Nothing => continue,
                Waiting::End => break,
                Waiting::Input(bytes) => bytes,
            };
            events.clear();
            parser.feed(&bytes, &mut events);
            let reports = events
                .iter()
                .filter(|e| matches!(e, Event::Mouse(_)))
                .count();
            app.trace.line(
                "read",
                format_args!("bytes={} reports={reports}", bytes.len()),
            );
            if !app.handle(&events)? {
                break;
            }
        } else if let (true, Some(waited)) = (ready.quiet, lone.map(|at| at.elapsed())) {
            // Nothing followed the ESC: it is the Escape key. Nothing
            // followed an ESC and a byte that could begin a string: it was
            // that character typed with Alt held, and says nothing. Input
            // that came by now was read above instead, and goes on from it.
            events.clear();
            parser.quiet(&mut events);
            app.trace.line(
                if events.is_empty() { "alt" } else { "escape" },
                format_args!("waited_ms={:.1}", waited.as_secs_f64() * 1000.0),
            );
            if !app.handle(&events)? {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        Args, TAKES_ONE, USAGE, cell_rows, displays_of, look_of, parse_args, read_call, start_cell,
    };

    mod end;
    mod hidden_colours;
    mod line_focus;
    mod loads;
    mod total_row;
    mod zoom_at_end;

    /// A pane started with no `TILES_SCALE` draws at the scale `tiles run`
    /// finds (ADR-179): what the terminal's cell proves, then the scale
    /// every display of the Mac shares, then the saved one, then 2. A scale
    /// that is set wins over all of them.
    #[test]
    fn a_pane_given_no_scale_draws_at_the_one_tiles_run_finds() {
        use crate::displays::Displays;
        // As Ghostty answers on a 1x display: its cell in device pixels,
        // the window's own, which proves no scale.
        let cell = Some((7, 15));
        let scale = |env: &dyn Fn(&str) -> Option<String>, displays: fn() -> Displays| {
            look_of(env, Terminal::Ghostty, cell, cell, displays).scale
        };
        let is = |got: f32, want: f32| (got - want).abs() < f32::EPSILON;
        let unset = |_: &str| None;
        let on_1x = scale(&unset, || Displays::Scale(1.0));
        assert!(is(on_1x, 1.0), "displays that are all 1x: {on_1x}");
        let set = |k: &str| (k == "TILES_SCALE").then(|| "2".to_string());
        let asked = scale(&set, || Displays::Scale(1.0));
        assert!(is(asked, 2.0), "TILES_SCALE=2 on 1x displays: {asked}");
        let unproved = scale(&unset, crate::displays::none);
        assert!(is(unproved, 2.0), "nothing proves a scale: {unproved}");
        let mixed = scale(&unset, || Displays::NoScale);
        assert!(is(mixed, 2.0), "displays of mixed scales: {mixed}");
        let dir = std::env::temp_dir().join(format!("tiles-pane-scale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), r#"{"scale": 1}"#).unwrap();
        let saved = |k: &str| (k == "TILES_CONFIG_DIR").then(|| dir.display().to_string());
        let unasked = scale(&saved, crate::displays::none);
        assert!(
            is(unasked, 1.0),
            "tiles setup --scale 1, displays unasked: {unasked}"
        );
        let none = scale(&saved, || Displays::NoScale);
        assert!(
            is(none, 1.0),
            "tiles setup --scale 1 on mixed displays: {none}"
        );
        // The displays' scale comes before a saved one.
        std::fs::write(dir.join("config.json"), r#"{"scale": 2}"#).unwrap();
        let under = scale(&saved, || Displays::Scale(1.0));
        assert!(
            is(under, 1.0),
            "tiles setup --scale 2 on 1x displays: {under}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        // The terminal's own word comes before the displays': a cell
        // answered in points, a third of the window's in device pixels.
        let proved = look_of(
            &unset,
            Terminal::Iterm2,
            Some((7, 13)),
            Some((21, 39)),
            || Displays::Scale(1.0),
        )
        .scale;
        assert!(is(proved, 3.0), "a cell reply in points: {proved}");
    }

    /// As Ghostty answers on any display: a cell that proves no scale.
    const GHOSTTY_CELL: Option<(u16, u16)> = Some((7, 15));

    /// A test's own settings folder, emptied.
    fn settings_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A test's own settings folder, with `saved` saved as with `tiles setup
    /// --scale` and `kept` in `displays.json`, and an environment naming it.
    fn settings_with(
        name: &str,
        saved: Option<u8>,
        kept: Option<&str>,
    ) -> (std::path::PathBuf, impl Fn(&str) -> Option<String>) {
        let dir = settings_dir(name);
        if let Some(n) = saved {
            std::fs::write(dir.join("config.json"), format!(r#"{{"scale": {n}}}"#)).unwrap();
        }
        if let Some(kept) = kept {
            std::fs::write(dir.join("displays.json"), kept).unwrap();
        }
        let at = dir.display().to_string();
        (dir, move |k: &str| {
            (k == "TILES_CONFIG_DIR").then(|| at.clone())
        })
    }

    /// The answer kept in `file`, as the JSON it holds.
    fn kept_in(file: &std::path::Path) -> Option<serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
    }

    /// Waits, a few seconds at most, for `file` to keep `want`.
    fn waits_to_keep(file: &std::path::Path, want: &serde_json::Value) -> bool {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < until {
            if kept_in(file).as_ref() == Some(want) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// A question that takes 400 ms and finds every display at 1x.
    #[allow(clippy::unnecessary_wraps)] // The type a question has.
    fn slow_1x() -> Option<crate::displays::Displays> {
        std::thread::sleep(std::time::Duration::from_millis(400));
        Some(crate::displays::Displays::Scale(1.0))
    }

    /// A question that takes 400 ms and fails, as `osascript` timing out.
    fn slow_failure() -> Option<crate::displays::Displays> {
        std::thread::sleep(std::time::Duration::from_millis(400));
        None
    }

    /// A question that takes 400 ms and finds displays of mixed scales.
    #[allow(clippy::unnecessary_wraps)] // The type a question has.
    fn slow_mixed() -> Option<crate::displays::Displays> {
        std::thread::sleep(std::time::Duration::from_millis(400));
        Some(crate::displays::Displays::NoScale)
    }

    #[test]
    fn a_pane_draws_at_once_at_the_kept_answer_and_keeps_a_new_one_for_the_next_pane() {
        use crate::displays::{Displays, Kept};
        static KEPT: Kept = Kept::new(slow_1x);
        let dir = settings_dir("kept-used");
        let file = dir.join("displays.json");
        std::fs::write(&file, r#"{"scale": 2}"#).unwrap();
        let at = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| at.clone());
        let t = std::time::Instant::now();
        let displays = displays_of(&env, |_| {
            KEPT.start(Some(file.clone()));
            || KEPT.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        let took = t.elapsed();
        assert!((scale - 2.0).abs() < f32::EPSILON, "the kept 2x: {scale}");
        assert!(
            took < std::time::Duration::from_millis(200),
            "waited {took:?}"
        );
        // The displays are now at 1x: kept for the next pane, while this one
        // keeps the scale it started with.
        let one = serde_json::json!({"scale": 1});
        assert!(waits_to_keep(&file, &one), "{:?}", kept_in(&file));
        let still = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((still - 2.0).abs() < f32::EPSILON, "redrawn at {still}");
        assert_eq!(displays(), Displays::Scale(2.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_first_pane_waits_for_the_displays_and_keeps_their_answer() {
        use crate::displays::Kept;
        static KEPT: Kept = Kept::new(slow_1x);
        let dir = settings_dir("kept-first");
        // A settings folder not made yet, as on a machine's first pane.
        let file = dir.join("tiles").join("displays.json");
        let at = dir.join("tiles").display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| at.clone());
        let t = std::time::Instant::now();
        let displays = displays_of(&env, |_| {
            KEPT.start(Some(file.clone()));
            || KEPT.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        let took = t.elapsed();
        assert!((scale - 1.0).abs() < f32::EPSILON, "the fresh 1x: {scale}");
        assert!(
            took >= std::time::Duration::from_millis(300),
            "waited {took:?}"
        );
        assert_eq!(kept_in(&file), Some(serde_json::json!({"scale": 1})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn displays_kept_as_giving_no_one_scale_draw_at_2_at_once_until_they_give_one() {
        use crate::displays::Kept;
        static KEPT: Kept = Kept::new(slow_1x);
        let dir = settings_dir("kept-none");
        let file = dir.join("displays.json");
        std::fs::write(&file, r#"{"scale": null}"#).unwrap();
        let at = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| at.clone());
        let t = std::time::Instant::now();
        let displays = displays_of(&env, |_| {
            KEPT.start(Some(file.clone()));
            || KEPT.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        let took = t.elapsed();
        assert!((scale - 2.0).abs() < f32::EPSILON, "no one scale: {scale}");
        assert!(
            took < std::time::Duration::from_millis(200),
            "waited {took:?}"
        );
        let one = serde_json::json!({"scale": 1});
        assert!(waits_to_keep(&file, &one), "{:?}", kept_in(&file));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_set_scale_wins_over_a_kept_answer_asking_reading_and_writing_nothing_and_a_saved_one_does_not()
     {
        use crate::displays::{Displays, Kept};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        #[allow(clippy::unnecessary_wraps)] // The type a question has.
        fn counted() -> Option<Displays> {
            ASKED.fetch_add(1, Ordering::SeqCst);
            Some(Displays::Scale(4.0))
        }
        static SET: Kept = Kept::new(counted);
        static UNDER_ONE: Kept = Kept::new(slow_1x);
        static UNDER_NONE: Kept = Kept::new(slow_mixed);
        let dir = settings_dir("kept-set");
        let file = dir.join("displays.json");
        std::fs::write(&file, r#"{"scale": 1}"#).unwrap();
        let at = dir.display().to_string();
        let env = |k: &str| match k {
            "TILES_CONFIG_DIR" => Some(at.clone()),
            "TILES_SCALE" => Some("3".to_string()),
            _ => None,
        };
        let displays = displays_of(&env, |_| {
            SET.start(Some(file.clone()));
            || SET.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((scale - 3.0).abs() < f32::EPSILON, "TILES_SCALE=3: {scale}");
        assert_eq!(displays(), Displays::Unasked);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(ASKED.load(Ordering::SeqCst), 0, "the displays were asked");
        assert_eq!(SET.answer(), Displays::Unasked, "the kept answer was read");
        assert_eq!(kept_in(&file), Some(serde_json::json!({"scale": 1})));
        let _ = std::fs::remove_dir_all(&dir);

        // A saved scale gives way to a kept answer of one scale, and is
        // drawn at where the kept answer is of no one scale.
        let (dir, env) = settings_with("saved-under-one", Some(2), Some(r#"{"scale": 1}"#));
        let displays = displays_of(&env, |_| {
            UNDER_ONE.start(Some(dir.join("displays.json")));
            || UNDER_ONE.answer()
        });
        let t = std::time::Instant::now();
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        let took = t.elapsed();
        assert!(
            (scale - 1.0).abs() < f32::EPSILON,
            "--scale 2, kept 1x: {scale}"
        );
        assert!(
            took < std::time::Duration::from_millis(200),
            "waited {took:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let (dir, env) = settings_with("saved-under-none", Some(1), Some(r#"{"scale": null}"#));
        let displays = displays_of(&env, |_| {
            UNDER_NONE.start(Some(dir.join("displays.json")));
            || UNDER_NONE.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!(
            (scale - 1.0).abs() < f32::EPSILON,
            "--scale 1, kept none: {scale}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_question_leaves_the_kept_answer_and_the_pane_draws_at_it() {
        use crate::displays::Kept;
        static KEPT: Kept = Kept::new(slow_failure);
        let dir = settings_dir("kept-failed");
        let file = dir.join("displays.json");
        std::fs::write(&file, r#"{"scale": 1}"#).unwrap();
        let at = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| at.clone());
        let displays = displays_of(&env, |_| {
            KEPT.start(Some(file.clone()));
            || KEPT.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((scale - 1.0).abs() < f32::EPSILON, "the kept 1x: {scale}");
        // Long past the question's 400 ms.
        std::thread::sleep(std::time::Duration::from_millis(900));
        assert_eq!(kept_in(&file), Some(serde_json::json!({"scale": 1})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_nothing_kept_a_failed_question_keeps_nothing_and_the_pane_draws_at_the_saved_scale_else_2()
     {
        use crate::displays::Kept;
        static UNSAVED: Kept = Kept::new(slow_failure);
        static SAVED: Kept = Kept::new(slow_failure);
        let (dir, env) = settings_with("failed-unsaved", None, None);
        let displays = displays_of(&env, |_| {
            UNSAVED.start(Some(dir.join("displays.json")));
            || UNSAVED.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((scale - 2.0).abs() < f32::EPSILON, "nothing saved: {scale}");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            0,
            "a file was written"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let (dir, env) = settings_with("failed-saved", Some(1), None);
        let displays = displays_of(&env, |_| {
            SAVED.start(Some(dir.join("displays.json")));
            || SAVED.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((scale - 1.0).abs() < f32::EPSILON, "--scale 1: {scale}");
        assert!(
            !dir.join("displays.json").exists(),
            "{:?}",
            kept_in(&dir.join("displays.json"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn displays_that_answer_no_one_scale_are_kept_as_such() {
        use crate::displays::Kept;
        static KEPT: Kept = Kept::new(slow_mixed);
        let dir = settings_dir("kept-mixed");
        let file = dir.join("displays.json");
        let at = dir.display().to_string();
        let env = |k: &str| (k == "TILES_CONFIG_DIR").then(|| at.clone());
        let displays = displays_of(&env, |_| {
            KEPT.start(Some(file.clone()));
            || KEPT.answer()
        });
        let scale = look_of(
            &env,
            Terminal::Ghostty,
            GHOSTTY_CELL,
            GHOSTTY_CELL,
            displays,
        )
        .scale;
        assert!((scale - 2.0).abs() < f32::EPSILON, "no one scale: {scale}");
        assert_eq!(kept_in(&file), Some(serde_json::json!({"scale": null})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Where the terminal gives no cell, the pane's is the server's default,
    /// 8 by 16 CSS px (ADR-179), at its scale: the 16 by 32 device px of
    /// before at 2.
    #[test]
    fn with_no_cell_from_the_terminal_the_pane_takes_8_by_16_css_px_at_its_scale() {
        assert_eq!(start_cell(Terminal::Unknown, None, None, 1.0), (8, 16));
        assert_eq!(start_cell(Terminal::Ghostty, None, None, 2.0), (16, 32));
        assert_eq!(start_cell(Terminal::Kitty, None, None, 3.0), (24, 48));
        assert_eq!(
            start_cell(Terminal::Ghostty, Some((14, 30)), None, 1.0),
            (14, 30)
        );
    }

    fn usage() -> String {
        TAKES_ONE.to_string()
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn the_fixture_and_a_trace_file_are_read() {
        assert_eq!(
            parse_args(&args(&["d.json", "--trace", "t.txt"])),
            Ok(Args {
                fixture: "d.json".into(),
                save: None,
                trace: Some("t.txt".into()),
                agent: None,
                linked: false,
            })
        );
        assert_eq!(
            parse_args(&args(&["d.json", "--save", "board.json"])),
            Ok(Args {
                fixture: "d.json".into(),
                save: Some("board.json".into()),
                trace: None,
                agent: None,
                linked: false,
            })
        );
        assert!(parse_args(&args(&["a", "--save"])).is_err());
        assert!(parse_args(&args(&["a", "--save", "-"])).is_err());
        assert!(parse_args(&args(&["a", "--save", "b", "--save", "c"])).is_err());
        assert_eq!(parse_args(&args(&[])), Err(usage()));
        assert_eq!(parse_args(&args(&["a", "b"])), Err(usage()));
        assert!(parse_args(&args(&["a", "--trace"])).is_err());
        assert!(parse_args(&args(&["a", "--frames"])).is_err());
        assert!(
            parse_args(&args(&["-"]))
                .unwrap_err()
                .contains("standard input"),
            "standard input is the keyboard"
        );
    }

    #[test]
    fn a_fixture_file_is_read_and_a_missing_one_refused() {
        let dir = std::env::temp_dir().join(format!("tiles-pane-call-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sales.json");
        std::fs::write(&path, "{\"data\": 1}").unwrap();
        assert_eq!(
            read_call(path.to_str().unwrap(), false),
            Ok("{\"data\": 1}".to_string())
        );
        // A path that is no card id and no file is a file that cannot be
        // opened, never a card looked up in the cache.
        let gone = dir.join("gone.json");
        let refused = read_call(gone.to_str().unwrap(), false).unwrap_err();
        assert!(refused.starts_with("cannot open"), "{refused}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file in the working directory whose name is also a card id is the
    /// file for a person, and never for the agent, which opens only a card
    /// (ADR-073). The working directory belongs to the whole test process, so
    /// the check runs in a child copy of this test binary started in a
    /// scratch folder, with a scratch cache that holds no card.
    #[test]
    fn a_file_named_like_a_card_id_is_read_as_the_file() {
        const CHILD: &str = "TILES_TEST_CARD_ID_FILE";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(read_call("a1b2c3", false), Ok("{}".to_string()));
            let refused = read_call("a1b2c3", true).unwrap_err();
            assert!(refused.contains("no card a1b2c3"), "{refused}");
            return;
        }
        let dir = std::env::temp_dir().join(format!("tiles-pane-card-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a1b2c3"), "{}").unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "pane::tests::a_file_named_like_a_card_id_is_read_as_the_file",
                "--exact",
            ])
            .current_dir(&dir)
            .env(CHILD, "1")
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let out = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success(), "{out}");
        assert!(out.contains("1 passed"), "{out}");
    }

    #[test]
    fn a_height_covers_whole_cells() {
        assert_eq!(cell_rows(32.0, 16.0), 2);
        assert_eq!(cell_rows(33.0, 16.0), 3);
        assert_eq!(cell_rows(f32::NAN, 16.0), 1);
    }

    #[test]
    fn the_usage_text_names_the_pane() {
        // A build with the pane (this one, with debug assertions, and a
        // nightly one) lists it with its help; a stable release build
        // leaves it out (ADR-197).
        let text = crate::help::overview(&[]);
        assert!(text.contains("\n  tiles pane      "), "{text}");
        let help = crate::help::command("pane", &[]).unwrap();
        assert!(help.contains(&format!("usage: {USAGE}\n")), "{help}");
        // scripts/check-release-binary.py tells a binary with the pane from
        // one without by these words: run on bytes that hold the usage text,
        // it names them as an unreleased command, and on the same bytes
        // without it, it does not, so a reworded usage cannot leave that
        // check looking for words no build has.
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/check-release-binary.py"
        );
        let file = std::env::temp_dir().join(format!("tiles-usage-{}", std::process::id()));
        let check = |usage: &str| {
            std::fs::write(&file, [b"\0\x7fELF", usage.as_bytes(), b"\0"].concat()).unwrap();
            std::process::Command::new("python3")
                .arg(script)
                .arg(&file)
                .output()
                .unwrap()
        };
        let line = "unreleased command 'tiles pane <chart.json' is in the binary";
        let with = check(USAGE);
        let without = check("");
        std::fs::remove_file(&file).unwrap();
        let stderr = String::from_utf8_lossy(&with.stderr);
        assert_eq!(with.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains(line), "{stderr}");
        let stderr = String::from_utf8_lossy(&without.stderr);
        assert!(!stderr.contains(line), "{stderr}");
    }

    use super::{
        App, Cell, Content, Event, Key, Look, Not, Parser, Saved, State, Terminal, Trace, Waiting,
    };
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    use tiles_mcp::card::{Call, EnginePainter, Query};
    use tiles_term::input::{Mouse, MouseKind, Paste};

    /// A terminal that keeps what is written to it and sends what it is given.
    #[derive(Default)]
    struct Screen {
        written: RefCell<Vec<u8>>,
        sends: RefCell<Vec<Vec<u8>>>,
        /// Its size, where a test changes it.
        size: Cell<Option<(u16, u16)>>,
        /// The folder its pane saves named dashboards in.
        folder: std::path::PathBuf,
    }

    impl super::Tty for Screen {
        fn write(&self, bytes: &[u8]) -> Result<(), String> {
            self.written.borrow_mut().extend_from_slice(bytes);
            Ok(())
        }

        fn waiting(&self) -> Result<Waiting, String> {
            let mut sends = self.sends.borrow_mut();
            if sends.is_empty() {
                return Ok(Waiting::Nothing);
            }
            let next = sends.remove(0);
            Ok(if next.is_empty() {
                Waiting::End
            } else {
                Waiting::Input(next)
            })
        }

        fn size(&self) -> Option<(u16, u16)> {
            self.size.get()
        }
    }

    /// `f` on a pane of `json`, `size` rows and columns, laid out on `tty`
    /// and, unless `link` holds one, with no server.
    fn with_app<T>(
        json: &str,
        size: (u16, u16),
        link: &super::Link,
        tty: &Screen,
        f: impl FnOnce(&mut App<'_>) -> T,
    ) -> T {
        let fetch = |_: Query<'_>, _: Instant| -> Result<_, String> { Err("no source".into()) };
        with_app_fetching(json, size, link, tty, &fetch, f)
    }

    /// The card a drill of `request` draws, its rows fetched through
    /// `fetch`, as the pane asks for them and reads them.
    fn drilled(
        fetch: &tiles_mcp::card::Fetch<'_>,
        painter: &EnginePainter,
        request: &tiles_intent::Request,
        within: &[(String, String)],
    ) -> Result<tiles_intent::Intent, String> {
        let source = request.omni().ok_or(super::NO_DRILL)?;
        let fetched =
            fetch(Query::Omni(source), Instant::now()).map_err(|e| format!("omni: {e}"))?;
        super::drill_intent(painter, request, within, fetched)
    }

    /// The same, with the rows a call names fetched by `fetch`, and no
    /// source for a drill's.
    fn with_app_fetching<T>(
        json: &str,
        size: (u16, u16),
        link: &super::Link,
        tty: &Screen,
        fetch: &tiles_mcp::card::Fetch<'_>,
        f: impl FnOnce(&mut App<'_>) -> T,
    ) -> T {
        with_app_asking(json, size, link, tty, fetch, &super::no_rows, f)
    }

    /// The job for a drill's rows that `client` asks Omni for.
    fn rows_of(
        client: &std::sync::Arc<tiles_omni::OmniClient>,
    ) -> impl Fn(&tiles_intent::source::OmniSource) -> super::RowsJob + '_ {
        move |source| {
            let (client, source) = (std::sync::Arc::clone(client), source.clone());
            Box::new(move || {
                client
                    .query(&source)
                    .map(tiles_mcp::card::Fetched::omni)
                    .map_err(|e| format!("omni: {e}"))
            })
        }
    }

    /// Reads what the pane asked for once it is here: whether the pane stays
    /// open, or why it ends.
    fn settle(app: &mut App<'_>) -> Result<bool, String> {
        let mut parser = Parser::new();
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let open = app.loaded(&mut parser)?;
            if !open || (app.loading.is_none() && app.drilling.is_none()) {
                return Ok(open);
            }
            assert!(Instant::now() < end, "what the pane asked for never came");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The same, a drill's rows asked for by the job `rows` makes, on a
    /// thread.
    fn with_app_asking<T>(
        json: &str,
        size: (u16, u16),
        link: &super::Link,
        tty: &Screen,
        fetch: &tiles_mcp::card::Fetch<'_>,
        rows: &super::Rows<'_>,
        f: impl FnOnce(&mut App<'_>) -> T,
    ) -> T {
        let watch = &super::unwatched;
        with_app_watched(json, size, link, tty, fetch, rows, watch, f)
    }

    /// The same, the terminal read by `watch` while a source that holds
    /// the pane's thread is asked.
    #[allow(clippy::too_many_arguments)] // Every seam of the pane, one each.
    fn with_app_watched<T>(
        json: &str,
        size: (u16, u16),
        link: &super::Link,
        tty: &Screen,
        fetch: &tiles_mcp::card::Fetch<'_>,
        rows: &super::Rows<'_>,
        watch: &super::Watch<'_>,
        f: impl FnOnce(&mut App<'_>) -> T,
    ) -> T {
        let painter = EnginePainter::new().unwrap();
        let call = Call::read(json, &painter, fetch).unwrap();
        let load = |id: &str| match id {
            "d4e5f6" => Ok(Saved {
                json: OTHER.into(),
                fetches: false,
                job: None,
            }),
            "bad0ad" => Ok(Saved {
                json: "{}".into(),
                fetches: false,
                job: None,
            }),
            "b111ed" => Ok(Saved {
                json: BILL.into(),
                fetches: false,
                job: None,
            }),
            "0419a1" => Ok(Saved {
                json: BY_MONTH.into(),
                fetches: true,
                job: None,
            }),
            "0419a2" => Err(Not {
                why: "no Omni login".into(),
                elsewhere: true,
            }),
            _ => Err(Not {
                why: "no card of that id".into(),
                elsewhere: false,
            }),
        };
        let quotes_rows = Cell::new(false);
        let mut app = App {
            fetch,
            content: Content::Dashboard {
                shown: call.intents.clone(),
                call,
                state: State::default(),
                page: super::Page::default(),
            },
            painter,
            look: Look::default(),
            terminal: Terminal::Unknown,
            cell: (16, 32),
            size,
            pixels: true,
            moves: super::Moves::of(Terminal::Unknown),
            sizes: Vec::new(),
            slots: Vec::new(),
            narrow: None,
            kept: None,
            kept_sent: None,
            ids: Vec::new(),
            lost: Vec::new(),
            overlay: None,
            help: false,
            pointer: None,
            astray: false,
            offered: Cell::default(),
            note: None,
            focus: None,
            arrived: false,
            pressed: false,
            keeps_presses: false,
            card: "a1b2c3".into(),
            before: None,
            loading: None,
            drilling: None,
            opening: false,
            leaving: false,
            fence: None,
            answers_due: 0,
            tty,
            load: &load,
            rows,
            watch,
            clock: &super::at_914,
            by_agent: false,
            quotes_rows: &quotes_rows,
            omni: &RefCell::new(None),
            order: super::wire::Order::default(),
            agent: link,
            keeps: super::saved::Keep::new(json.into(), None, None, tty.folder.clone()),
            trace: std::sync::Arc::new(Trace::open(None, Instant::now()).unwrap()),
            update: 0,
        };
        app.lay_out().unwrap();
        f(&mut app)
    }

    /// The status line's text, its colours and cursor moves left out.
    fn line(app: &App<'_>) -> String {
        let bytes = String::from_utf8(app.status_bytes()).unwrap();
        let mut out = String::new();
        let mut rest = bytes.chars();
        while let Some(c) = rest.next() {
            if c == '\x1b' {
                let end = rest.by_ref().find(char::is_ascii_alphabetic);
                if end == Some('H') {
                    out.push_str("  ");
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    const BARS: &str = r#"{"v":1,"form":"column","title":"Orders by day",
        "claim":{"kind":"rank","tone":"neutral"},"fields":{"x":"day","y":"orders"},
        "data":{"rows":[{"day":"Mon","orders":3},{"day":"Tue","orders":5},
        {"day":"Wed","orders":4}]}}"#;
    const OTHER: &str = r#"{"v":1,"form":"column","title":"Orders by week",
        "claim":{"kind":"rank","tone":"neutral"},"fields":{"x":"week","y":"orders"},
        "data":{"rows":[{"week":"W1","orders":3},{"week":"W2","orders":5}]}}"#;

    /// A waterfall whose last row is the sum of the rows before it, and no
    /// `total` (ADR-135).
    const BILL: &str = r#"{"v":1,"form":"waterfall","title":"The bill rose to $153,000",
        "claim":{"kind":"change","tone":"bad"},"fields":{"x":"service","y":"usd"},"unit":"usd",
        "data":{"rows":[{"service":"Last month","usd":120000},{"service":"Compute","usd":41000},
        {"service":"Storage","usd":9000},{"service":"Reserved instances","usd":-12000},
        {"service":"Egress","usd":-5000},{"service":"This month","usd":153000}]}}"#;
    /// The sentence ADR-135 gives for a closing total read from the rows.
    const READ_TOTAL: &str = "Tiles drew the last row as the closing total, since the rows \
        before it add up to it; if it is one more step, send the chart again with total false.";

    fn no_server() -> super::Link {
        RefCell::new(None)
    }

    // A card shown in an open pane says what it read from its rows, as the
    // same card does in a new pane, after a key that was left out as it came.
    #[test]
    fn a_card_shown_in_an_open_pane_says_what_it_read_from_its_rows() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            assert!(app.show(1, "b111ed", &mut Parser::new()).unwrap());
            assert_eq!(app.note.as_ref().map(|n| n.long.as_str()), Some(READ_TOTAL));
            assert!(app.show(2, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!(app.note, None);
            app.note = Some(super::changed());
            assert!(app.show(3, "b111ed", &mut Parser::new()).unwrap());
            assert_eq!(
                app.note.as_ref().map(|n| n.long.clone()),
                Some(format!("{} {READ_TOTAL}", super::CHANGED))
            );
        });
    }

    // What a click does is said whole or not at all, at every width: cut, or
    // without what it is clicked on, it may read as a click on the pane.
    fn said_whole(guide: super::Guide, set: impl Fn(&mut App<'_>)) {
        said_whole_on(BARS, guide, set);
    }

    /// The same on a pane of the cards of `json`.
    fn said_whole_on(json: &str, guide: super::Guide, set: impl Fn(&mut App<'_>)) {
        let (long, short) = (guide.0.trim(), guide.1.trim());
        let mut seen = (0, 0);
        with_app(json, (24, 160), &no_server(), &Screen::default(), |app| {
            set(app);
            for cols in 1..=240 {
                app.size.1 = cols;
                let text = line(app);
                let (has_long, has_short) = (text.contains(long), text.contains(short));
                if cols >= 160 {
                    assert!(has_long, "{cols}: {text}");
                }
                if has_long {
                    // This guide, and not a longer one that opens with it.
                    let every = "on every chart";
                    assert_eq!(text.contains(every), long.contains(every), "{cols}: {text}");
                    seen.0 += 1;
                } else if has_short {
                    seen.1 += 1;
                } else {
                    for word in ["click", "value", "keyboard", "now"] {
                        assert!(!text.contains(word), "{cols}: {text}");
                    }
                }
                assert!(!text.contains("click to focus"), "{cols}: {text}");
                assert!(!text.contains("mark"), "{cols}: {text}");
                assert!(
                    text.chars().count() <= usize::from(cols) + 4,
                    "{cols}: {text}"
                );
            }
        });
        assert!(seen.0 > 50 && seen.1 > 5, "{guide:?}: {seen:?}");
    }

    /// A fixture of `fixtures/pane`.
    fn pane_fixture(name: &str) -> String {
        let path = format!("{}/../../fixtures/pane/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_hint_is_whole_at_every_width() {
        // On a pane of one card, and of several.
        said_whole(super::HINT_ONE, |_| {});
        said_whole_on(&pane_fixture("dashboard.json"), super::HINT, |_| {});
    }

    /// The status line as the pane would write it now, with no space
    /// round it.
    fn said(app: &App<'_>) -> String {
        line(app).trim().into()
    }

    /// The status lines written to `tty`, oldest first, as [`said`] has
    /// them.
    fn lines_written(tty: &Screen) -> Vec<String> {
        let written = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
        let mut lines = Vec::new();
        for piece in written.split("\x1b[2K").skip(1) {
            let piece = piece.split("\x1b[?2026l").next().unwrap_or_default();
            let piece = piece.split("\x1b_G").next().unwrap_or_default();
            let mut out = String::new();
            let mut rest = piece.chars();
            while let Some(c) = rest.next() {
                if c != '\x1b' {
                    out.push(c);
                } else if rest.by_ref().find(char::is_ascii_alphabetic) == Some('H') {
                    out.push_str("  ");
                }
            }
            lines.push(out.trim().into());
        }
        lines
    }

    /// A card id in `text`: a word of six hexadecimal digits.
    fn card_id(text: &str) -> Option<&str> {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .find(|w| w.len() == 6 && w.chars().all(|c| c.is_ascii_hexdigit()))
    }

    // ADR-205: the status line names no card. An id is the agent's word for
    // a card, and the review of a live pane found `card e8d966` on the line.
    #[test]
    fn the_status_line_never_holds_a_card_id() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let first = app.draw_all("test").unwrap();
            app.send("test", &first).unwrap();
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            // A card that opens, one whose rows are asked for first, and
            // each that does not open.
            let ids = ["d4e5f6", "0419a1", "bad0ad", "ffffff", "0419a2", "b111ed"];
            for (n, id) in (1..).zip(ids) {
                app.show(n, id, &mut Parser::new()).unwrap();
                for cols in [30, 60, 120, 200] {
                    app.size.1 = cols;
                    let text = line(app);
                    assert_eq!(card_id(&text), None, "{id} at {cols}: {text}");
                }
                app.size.1 = 120;
            }
        });
        let lines = lines_written(&tty);
        assert!(lines.len() >= 8, "{lines:?}");
        assert!(
            lines.iter().any(|l| l.contains("opening another card…")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("was not opened")),
            "{lines:?}"
        );
        for text in &lines {
            assert_eq!(card_id(text), None, "{text}");
        }
        assert_eq!(card_id("opening card d4e5f6…"), Some("d4e5f6"));
    }

    /// The count in the status line's `↓ N more cards`, if it says that
    /// whole, with `card` for one.
    fn more(text: &str) -> Option<usize> {
        let rest = text.split("↓ ").nth(1)?;
        let (n, rest) = rest.split_once(' ')?;
        let n: usize = n.parse().ok()?;
        let unit = if n == 1 { "more card " } else { "more cards " };
        rest.starts_with(unit).then_some(n)
    }

    /// The cards of the pane whose last row is not in view and that are not
    /// wholly above it.
    fn ends_below(app: &App<'_>) -> usize {
        let view = app.page().offset + app.card_rows();
        (0..app.slots.len())
            .filter(|&i| app.slots[i].intent.is_some())
            .filter(|&i| match app.shown(i) {
                Some(part) => part.skip + part.rows < app.slots[i].cells.1,
                None => app.slots[i].at.1 >= view,
            })
            .count()
    }

    /// Acts on `events` and returns the status line then on the terminal:
    /// the last one written for them, else `screen`, the one before.
    fn act(app: &mut App<'_>, tty: &Screen, screen: &str, events: &[Event]) -> String {
        tty.written.borrow_mut().clear();
        app.handle(events).unwrap();
        lines_written(tty).pop().unwrap_or_else(|| screen.into())
    }

    /// The first frame's status line, written to `tty`.
    fn first_line(app: &mut App<'_>, tty: &Screen) -> String {
        let first = app.draw_all("test").unwrap();
        app.send("test", &first).unwrap();
        lines_written(tty).pop().unwrap()
    }

    // ADR-205: a dashboard taller than the pane says how many cards end
    // below it and that the arrows scroll, on every scroll; one that fits
    // says neither.
    #[test]
    fn the_status_line_counts_the_cards_below_the_view() {
        let tty = Screen::default();
        let tall = pane_fixture("tall-dashboard.json");
        // In 30 rows the page's three lines of tiles (ADR-204) leave one at a time.
        with_app(&tall, (30, 160), &no_server(), &tty, |app| {
            let cards = app.slots.iter().filter(|s| s.intent.is_some()).count();
            let mut screen = first_line(app, &tty);
            let top = more(&screen).expect("cards below the first screen");
            assert_eq!(top, ends_below(app), "{screen}");
            assert!((2..cards).contains(&top), "{top} of {cards}");
            let mut seen = vec![top];
            // Whether the guide is said in full at each of a few widths.
            let guides = |app: &mut App<'_>| -> Vec<bool> {
                let said = (80..=160).step_by(8).map(|cols| {
                    app.size.1 = cols;
                    line(app).contains(super::HINT.0.trim())
                });
                let said = said.collect();
                app.size.1 = 160;
                said
            };
            let at_top = guides(app);
            assert!(
                at_top.contains(&true) && at_top.contains(&false),
                "{at_top:?}"
            );
            while !app.page().foot {
                screen = act(app, &tty, &screen, &[Event::Key(Key::Down)]);
                // The guide keeps its words as the count shrinks and goes.
                assert_eq!(guides(app), at_top, "{screen}");
                // The line on screen is the one this scroll wrote.
                assert_eq!(screen, said(app));
                assert!(screen.contains(" ↑↓  scroll"), "{screen}");
                let now = more(&screen).unwrap_or(0);
                assert_eq!(now, ends_below(app), "{screen}");
                if now != seen[seen.len() - 1] {
                    seen.push(now);
                }
            }
            // Fewer at each change, down to none at the foot.
            assert!(
                seen.len() >= 3 && seen.is_sorted_by(|a, b| a > b),
                "{seen:?}"
            );
            assert_eq!(seen.last(), Some(&0), "{seen:?}");
            assert!(!screen.contains("more"), "{screen}");
            // Back at the top the count is back, and a narrow pane keeps it
            // in fewer words before it gives it up.
            screen = act(app, &tty, &screen, &[Event::Key(Key::Home)]);
            assert_eq!(more(&screen), Some(top));
            let mut forms = std::collections::BTreeSet::new();
            for cols in 1..=160 {
                app.size.1 = cols;
                let text = line(app);
                let short = format!("↓ {top} more ");
                forms.insert(match more(&text) {
                    Some(_) => "whole",
                    None if text.contains(&short) => "short",
                    None => {
                        assert!(!text.contains("more"), "{text}");
                        "none"
                    }
                });
            }
            assert_eq!(forms.len(), 3, "{forms:?}");
        });
        // Two cards one under the other: both, one and neither end below
        // the pane as it grows, and one card is `1 more card`.
        let two = format!("{},\"rows\":[[{OTHER}]]}}", BARS.strip_suffix('}').unwrap());
        let mut counts = std::collections::BTreeSet::new();
        for rows in 8..=80 {
            with_app(&two, (rows, 60), &no_server(), &Screen::default(), |app| {
                // Laid out at 60 columns, where each chart takes a line (ADR-204).
                app.size.1 = 120;
                let text = line(app);
                let count = more(&text).unwrap_or(0);
                assert_eq!(count, ends_below(app), "{rows}: {text}");
                assert_eq!(text.contains("scroll"), count > 0, "{rows}: {text}");
                assert!(text.contains(" q  close"), "{rows}: {text}");
                counts.insert(count);
            });
        }
        assert_eq!(counts.into_iter().collect::<Vec<_>>(), [0, 1, 2]);
        // A pane too short for the dashboard's heading counts the cards
        // under it, and not the heading.
        let mut cut = 0;
        for rows in 2..=6 {
            with_app(
                &tall,
                (rows, 160),
                &no_server(),
                &Screen::default(),
                |app| {
                    let cards = app.slots.iter().filter(|s| s.intent.is_some()).count();
                    let heading = app.slots.iter().find(|s| s.intent.is_none()).unwrap();
                    cut += usize::from(heading.at.1 + heading.cells.1 > app.card_rows());
                    assert_eq!(more(&line(app)), Some(cards), "{rows}: {}", line(app));
                },
            );
        }
        assert!(cut > 0, "the heading was never cut");
    }

    /// Where the status line's left side ends, where its right side starts
    /// (`None` when it has none), and the column after its last character,
    /// by the cursor moves it writes.
    fn extent(app: &App<'_>) -> (usize, Option<usize>, usize) {
        let bytes = String::from_utf8(app.status_bytes()).unwrap();
        let (mut col, mut end, mut left, mut right) = (0, 0, 0, None);
        let mut moves = 0;
        let mut rest = bytes.chars();
        while let Some(c) = rest.next() {
            if c != '\x1b' {
                col += 1;
                end = col;
                continue;
            }
            let mut args = String::new();
            let last = rest.by_ref().skip(1).find(|c| {
                args.push(*c);
                c.is_ascii_alphabetic()
            });
            if last == Some('H') {
                let to = args.trim_end_matches('H').split(';').nth(1).unwrap();
                moves += 1;
                if moves == 2 {
                    (left, right) = (end, Some(to.parse::<usize>().unwrap() - 1));
                }
                col = to.parse::<usize>().unwrap() - 1;
            }
        }
        if right.is_none() {
            left = end;
        }
        (left, right, end)
    }

    /// The number of cards below that `text` gives, and whether in words
    /// (`↓ 3 more`) or bare (`↓ 3`).
    fn count_said(text: &str) -> Option<(usize, bool)> {
        text.split("↓ ").skip(1).find_map(|rest| {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            let n = rest[..digits].parse().ok()?;
            Some((n, rest[digits..].starts_with(" more")))
        })
    }

    /// Holds what ADR-205 says of a narrow line for the pane as it stands,
    /// with `picked` saying whether a value is highlighted. Returns how
    /// many parts of the right side the line gave up.
    fn held_when_narrow(app: &App<'_>, picked: bool) -> usize {
        let (text, cols) = (said(app), usize::from(app.size.1));
        let (left, right, end) = extent(app);
        let at = format!(
            "{}x{cols}, {} rows down, pointer {:?}: {text:?}",
            app.size.0,
            app.page().offset,
            app.pointer
        );
        // The last column stays empty.
        assert!(end < cols, "{at}");
        assert!(text.ends_with(" q  close"), "{at}");
        let below = ends_below(app);
        let count = count_said(&text);
        assert_eq!(count.map(|c| c.0), (below > 0).then_some(below), "{at}");
        // The right side's other parts, in the order they are given up,
        // each with the columns it takes in the tight form.
        let offers = app.offers();
        let parts = [
            (app.scrolls(), text.contains(" ↑↓  scroll"), 12),
            (offers.sort, text.contains(" s  sort"), 9),
            (offers.drill, text.contains(" d  drill"), 10),
            (offers.up, text.contains(" u  up"), 7),
            (below > 0, count.is_some_and(|c| c.1), 5),
            (picked, text.contains(" r  reset"), 10),
        ];
        assert!(parts.iter().all(|p| p.0 || !p.1), "{at}");
        let on: Vec<_> = parts.iter().filter(|p| p.0).collect();
        let gone = on.iter().take_while(|p| !p.1).count();
        assert!(on[gone..].iter().all(|p| p.1), "out of order, {at}");
        let whole = if app.note.is_some() {
            // A note is cut to the room, at a word.
            assert!(text.contains("July"), "{at}");
            None
        } else if picked {
            assert!(text.starts_with("1 value highlighted"), "{at}");
            Some(text.contains("highlighted, "))
        } else {
            assert!(text.starts_with("click a value"), "{at}");
            Some(true)
        };
        if whole == Some(true) {
            // No part goes sooner than it must: the last one given up does
            // not fit back.
            let slack = right.unwrap() - left - 2;
            assert!(gone == 0 || slack < on[gone - 1].2, "{slack} spare, {at}");
        } else if whole == Some(false) {
            // The left side is shortened only once the right is at its
            // least.
            assert_eq!(gone, on.len(), "{at}");
        }
        gone
    }

    // ADR-205: a line too narrow for all of it gives up its parts one at a
    // time, and `q close` and the number of cards below are the last to go.
    // A read of the first version found the whole right side gone at 40
    // columns, at 60 once a value was picked, and at about 80 with a value
    // picked and the pointer on a card `s` sorts.
    #[test]
    fn the_status_line_keeps_q_close_and_the_count_at_every_width() {
        let sizes = [24, 40].into_iter().flat_map(|rows| {
            [40, 60, 79, 80, 83, 100, 120]
                .into_iter()
                .map(move |cols| (rows, cols))
        });
        let mut seen = std::collections::BTreeMap::new();
        for (name, size) in ["dashboard.json", "tall-dashboard.json"]
            .into_iter()
            .flat_map(|name| sizes.clone().map(move |size| (name, size)))
        {
            let tty = Screen::default();
            with_app(&pane_fixture(name), size, &no_server(), &tty, |app| {
                // Cells of 8 by 16 pixels at one pixel a point, so that the
                // cards draw at 40 columns too.
                app.look.scale = 1.0;
                app.cell = (8, 16);
                app.lay_out().unwrap();
                assert!(app.narrow.is_none(), "{name} at {size:?}");
                let (rows, view) = (super::scroll::page_rows(&app.slots), app.card_rows());
                let most = super::Page::most(rows, view);
                assert!(most > 0, "{name} at {size:?} fits the pane");
                for state in ["hint", "picked", "note"] {
                    let picked = state != "hint";
                    if state == "picked" {
                        let Content::Dashboard { page, .. } = &mut app.content else {
                            panic!("a dashboard");
                        };
                        *page = super::Page::default();
                        first_line(app, &tty);
                        let (x, y) = mark(app);
                        app.handle(&[press(x, y)]).unwrap();
                        assert!(focus(app).is_some(), "{name} at {size:?}");
                    }
                    app.note = (state == "note")
                        .then(|| "July was the busiest month: the period by week".into());
                    for offset in (0..most).step_by(4).chain([most]) {
                        let Content::Dashboard { page, .. } = &mut app.content else {
                            panic!("a dashboard");
                        };
                        *page = super::Page::default();
                        page.by(isize::try_from(offset).unwrap_or(isize::MAX), rows, view);
                        // The pointer off every card, then on each in view.
                        let over = (0..app.slots.len()).filter_map(|i| {
                            let (slot, part) = (&app.slots[i], app.shown(i)?);
                            let at = |cell: u16, cells: u16, px: u16| {
                                (u32::from(cell) * 2 + u32::from(cells)) * u32::from(px) / 2
                            };
                            Some((
                                at(slot.at.0, slot.cells.0, app.cell.0),
                                at(part.row, part.rows, app.cell.1),
                            ))
                        });
                        let over: Vec<_> = over.collect();
                        for pointer in std::iter::once(None).chain(over.into_iter().map(Some)) {
                            app.pointer = pointer;
                            let gone = held_when_narrow(app, picked);
                            *seen.entry((size.1, state, gone)).or_insert(0) += 1;
                        }
                    }
                }
            });
        }
        // At 120 columns nothing is given up; at 40 the arrows always are,
        // and with a value picked `r reset` too.
        let gone = |cols: u16, state: &str| -> Vec<usize> {
            let of = seen.keys().filter(|k| k.0 == cols && k.1 == state);
            of.map(|k| k.2).collect()
        };
        assert_eq!(gone(120, "hint"), [0], "{seen:?}");
        assert_eq!(gone(120, "picked"), [0], "{seen:?}");
        assert!(!gone(40, "hint").contains(&0), "{seen:?}");
        assert!(gone(40, "picked").iter().all(|&n| n >= 2), "{seen:?}");
        // About 80 columns with a value picked: the arrows go where the
        // pointer is on a card `s` sorts, and nothing else does.
        for cols in [79, 80, 83] {
            assert_eq!(gone(cols, "picked"), [0, 1], "{cols}: {seen:?}");
        }
        // The two lines that read `click a value` and `1 value highlighted,
        // 0 cards` and nothing more at 40 columns.
        let tty = Screen::default();
        let json = pane_fixture("dashboard.json");
        with_app(&json, (24, 40), &no_server(), &tty, |app| {
            app.look.scale = 1.0;
            app.cell = (8, 16);
            app.lay_out().unwrap();
            let n = ends_below(app);
            assert_eq!(said(app), format!("click a value  ↓ {n} more  q  close"));
            first_line(app, &tty);
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            (app.note, app.pointer) = (None, None);
            assert_eq!(said(app), format!("1 value highlighted  ↓ {n}  q  close"));
        });
    }

    fn move_to(x: u32, y: u32) -> Event {
        Event::Mouse(Mouse {
            kind: MouseKind::Move { held: None },
            x,
            y,
        })
    }

    /// The middle of slot `i` of the pane, in device pixels on the screen.
    fn middle(app: &App<'_>, i: usize) -> (u32, u32) {
        let slot = &app.slots[i];
        let at = |cell: u16, cells: u16, px: u16| {
            (u32::from(cell) * 2 + u32::from(cells)) * u32::from(px) / 2
        };
        (
            at(slot.at.0, slot.cells.0, app.cell.0),
            at(slot.at.1 - app.page().offset, slot.cells.1, app.cell.1),
        )
    }

    // ADR-205: `s` is offered only while the pointer is over a card it
    // sorts, `r` only once something is picked, and neither `d` nor `u` on
    // cards no source can drill.
    #[test]
    fn the_status_line_offers_sort_only_over_a_card_it_sorts() {
        let tty = Screen::default();
        let json = pane_fixture("dashboard.json");
        with_app(&json, (200, 160), &no_server(), &tty, |app| {
            let first = first_line(app, &tty);
            for key in [" s  sort", " d  drill", " u  up", " r  reset", "scroll"] {
                assert!(!first.contains(key), "{key}: {first}");
            }
            assert!(first.contains(" q  close"), "{first}");
            let Content::Dashboard { shown, .. } = &app.content else {
                panic!("a dashboard");
            };
            let forms: Vec<String> = shown.iter().map(|i| i.form.clone()).collect();
            let mut sorted = Vec::new();
            let mut screen = first.clone();
            for i in 0..app.slots.len() {
                let Some(card) = app.slots[i].intent else {
                    continue;
                };
                let (x, y) = middle(app, i);
                screen = act(app, &tty, &screen, &[move_to(x, y)]);
                assert_eq!(screen, said(app), "over the {}", forms[card]);
                if screen.contains(" s  sort") {
                    sorted.push(forms[card].as_str());
                }
                assert!(
                    !screen.contains("drill") && !screen.contains(" u  up"),
                    "{screen}"
                );
                // Off every card again, the key is gone from the screen.
                screen = act(app, &tty, &screen, &[move_to(0, 0)]);
                assert_eq!(screen, first, "off the {}", forms[card]);
            }
            sorted.sort_unstable();
            assert_eq!(sorted, ["column", "stacked-bar"], "of {forms:?}");
            // The guide keeps its words wherever the pointer is.
            for cols in 60..=200 {
                app.size.1 = cols;
                app.pointer = None;
                let away = line(app).contains(super::HINT.0.trim());
                for i in 0..app.slots.len() {
                    app.pointer = Some(middle(app, i));
                    let over = line(app).contains(super::HINT.0.trim());
                    assert_eq!(over, away, "{cols} over slot {i}: {}", line(app));
                }
            }
            app.size.1 = 160;
            let (x, y) = mark(app);
            screen = act(app, &tty, &screen, &[press(x, y)]);
            assert!(screen.contains(" r  reset"), "{screen}");
            screen = act(
                app,
                &tty,
                &screen,
                &[Event::Key(Key::Char('r')), move_to(0, 0)],
            );
            assert_eq!(screen, first);
        });
    }

    #[test]
    fn the_hint_of_a_terminal_that_may_keep_a_press_is_whole_at_every_width() {
        let set = |app: &mut App<'_>| app.keeps_presses = true;
        said_whole(super::HINT_MAYBE, set);
        said_whole_on(&pane_fixture("dashboard.json"), super::HINT_MAYBE, set);
    }

    #[test]
    fn the_hint_of_a_pane_without_the_keyboard_is_whole_at_every_width() {
        let set = |app: &mut App<'_>| {
            app.keeps_presses = true;
            app.focus = Some(false);
        };
        said_whole(super::HINT_AWAY, set);
        said_whole_on(&pane_fixture("dashboard.json"), super::HINT_AWAY, set);
    }

    // Review round 3, item 11: a note is whole, short, or ends at a whole
    // word with an ellipsis, and fits.
    #[test]
    fn a_note_is_never_cut_inside_a_word() {
        let note = super::changed();
        let short = note.short.clone().unwrap();
        let words: Vec<&str> = short.split(' ').collect();
        let mut seen = std::collections::BTreeSet::new();
        for room in 0..60 {
            let fitted = note.fit(room);
            assert!(fitted.chars().count() <= room, "{room}: {fitted:?}");
            let text = fitted.trim_start();
            let ok = text.is_empty()
                || text == note.long
                || text == short
                || text.strip_suffix('…').is_some_and(|cut| {
                    let cut: Vec<&str> = cut.split(' ').collect();
                    cut.len() < words.len() && words.starts_with(&cut)
                });
            assert!(ok, "{room}: {fitted:?}");
            seen.insert(if text.ends_with('…') {
                "cut".to_string()
            } else {
                text.to_string()
            });
        }
        assert_eq!(seen.len(), 4, "{seen:?}");
        // One with no short form ends after a whole word of its own.
        let one = super::Note::from("Revenue by region kept its picture");
        assert_eq!(one.fit(20), "   Revenue by…");
    }

    // Item 21 of the author's list: a note reads whole at 40 columns, and
    // at 70 the card change still says what to do.
    #[test]
    fn a_note_is_readable_on_a_narrow_pane() {
        // In 20 rows the card is not fitted to the pane (ADR-204) and ends below it.
        with_app(BARS, (20, 120), &no_server(), &Screen::default(), |app| {
            app.note = Some("no value there".into());
            app.size.1 = 40;
            assert!(line(app).contains("no value there"), "{}", line(app));
            app.size.1 = 30;
            // At 30 it is cut at a word beside the count, which it never
            // takes the place of.
            assert_eq!(said(app), "no value…  ↓ 1  q  close");
            app.note = Some(super::changed());
            for cols in 20..=120 {
                app.size.1 = cols;
                let text = line(app);
                assert!(
                    !text.contains("do that ag ") && !text.ends_with("ag"),
                    "{cols}: {text}"
                );
                // `line` writes two spaces for each move: one to the line,
                // one to the keys.
                assert!(
                    text.chars().count() <= usize::from(cols) + 3,
                    "{cols}: {text}"
                );
                if cols >= 70 {
                    assert!(text.contains("do that again"), "{cols}: {text}");
                }
            }
        });
    }

    /// The columns from the pane's left edge to the right edge of its
    /// widest card, as drawn.
    fn cards_right(app: &App<'_>) -> u16 {
        let px = app
            .slots
            .iter()
            .map(|s| f32::from(s.at.0) * 16.0 + s.scene.width * app.look.scale)
            .fold(0.0, f32::max);
        super::cell_rows(px, 16.0)
    }

    // A card is never cut on the right: it narrows with the pane down to
    // the narrowest width it reads at, the engine's, and below that no card
    // is drawn and one line says how wide the pane must be.
    #[test]
    fn a_card_narrows_with_the_pane_and_is_never_cut() {
        let tty = Screen::default();
        with_app(BARS, (24, 120), &no_server(), &tty, |app| {
            let card = |app: &App<'_>| app.slots.last().unwrap().scene.width;
            let wide = card(app);
            // The engine's narrowest card, in columns, and the pane's margin
            // before it.
            let engine = (1..=u16::MAX)
                .find(|c| f32::from(*c) * 16.0 >= tiles_engine::MIN_WIDTH * app.look.scale)
                .unwrap();
            let floor = engine + tiles_mcp::card::PANE_MARGIN;
            app.size.1 = floor;
            app.lay_out().unwrap();
            let drawn = app.draw_all("test").unwrap();
            assert!(drawn.cards >= 1, "the card at {floor}");
            assert!(cards_right(app) <= floor, "cut at {floor}");
            assert!(card(app) < wide, "narrowed at {floor}");
            assert!(!line(app).contains("too narrow"), "{}", line(app));
            for cols in (8..floor).rev() {
                app.size.1 = cols;
                app.lay_out().unwrap();
                let drawn = app.draw_all("test").unwrap();
                assert_eq!(drawn.cards, 0, "a card drawn at {cols}");
                let text = line(app);
                assert!(text.contains(&floor.to_string()), "{cols}: {text}");
                assert!(
                    text.chars().count() <= usize::from(cols) + 3,
                    "{cols}: {text}"
                );
                if cols >= 30 {
                    assert!(text.contains("too narrow"), "{cols}: {text}");
                }
                assert_eq!(app.target(20 * 16, 5 * 32), None, "a mark under {cols}");
            }
            // Wider again, the card is back.
            app.size.1 = 80;
            app.lay_out().unwrap();
            assert!(app.draw_all("test").unwrap().cards >= 1);
            assert!(!line(app).contains("too narrow"), "{}", line(app));
        });
    }

    #[test]
    fn no_card_is_cut_at_any_width() {
        with_app(BARS, (24, 120), &no_server(), &Screen::default(), |app| {
            for cols in 8..=160 {
                app.size.1 = cols;
                app.lay_out().unwrap();
                if app.draw_all("test").unwrap().cards > 0 {
                    assert!(cards_right(app) <= cols, "cut at {cols}");
                }
            }
        });
    }

    // Review round 3, item 11: a pane that shows another card with the
    // pointer on a mark has its tooltip at once, under another id.
    #[test]
    fn a_card_shown_under_the_pointer_has_its_tooltip_at_once() {
        // A mark of the card to come, where the pointer rests.
        let (x, y) = with_app(OTHER, (40, 120), &no_server(), &Screen::default(), |app| {
            mark(app)
        });
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let old = super::OVERLAY_IDS[0];
            app.pointer = Some((x, y));
            app.overlay = Some(super::Overlay {
                target: (0, 0),
                id: old,
                tip: 0,
            });
            tty.written.borrow_mut().clear();
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            let new = app.overlay.expect("a tooltip on the new card").id;
            assert_ne!(new, old);
            let out = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
            let placed = out.find(&format!("i={new},p=1")).unwrap();
            let gone = out.find(&format!("a=d,d=I,q=2,i={old}\x1b")).unwrap();
            assert!(
                placed < gone,
                "the new one is there before the old one goes"
            );
        });
    }

    // Inbox 001, ADR-013: a pick on a card whose rows came from Omni reaches
    // the agent, in pane_state's words and its JSON, by its column alone; the
    // replay's labels, found nowhere else, go only with the opt-in.
    #[test]
    fn a_pick_on_fetched_rows_reaches_the_agent_without_their_labels() {
        use super::link::{Guest, Host, Read};
        use super::wire::{Ask, Say};
        use tiles_omni::replay::{Exchange, ReplayServer, recorded};
        const KEY: &str = "omni_planted_key_7Yq2xL9vR4";
        const LABELS: [&str; 2] = ["REPLAYREGIONQ7K", "REPLAYREGIONW3Z"];
        let rows = format!(
            r#"[{{"orders.region":"{}","orders.revenue":9}},{{"orders.region":"{}","orders.revenue":4}}]"#,
            LABELS[0], LABELS[1]
        );
        let server = ReplayServer::start(
            KEY,
            std::iter::once(Exchange::new("POST", "/v1/query/run", 200, rows))
                .chain(recorded())
                .collect(),
        );
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(tiles_mcp::card::Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let json = r#"{"v":1,"form":"bar","title":"One region leads revenue",
          "claim":{"kind":"rank","tone":"neutral"},
          "fields":{"x":"orders.region","y":"orders.revenue"},
          "data":{"omni":{"topic":"orders","fields":["orders.region","orders.revenue"]}}}"#;
        for (shared, opted_in) in [(vec![], false), (vec!["Omni".to_string()], true)] {
            let mut host = Host::new().unwrap();
            let link = RefCell::new(Some(Guest::open(&host.address(), "a1b2c3").unwrap()));
            host.listen(Duration::from_secs(5));
            with_app_fetching(json, (40, 120), &link, &Screen::default(), &fetch, |app| {
                let (x, y) = mark(app);
                app.handle(&[press(x, y)]).unwrap();
                assert!(focus(app).is_some_and(|v| LABELS.contains(&v.as_str())));
                app.heard(Read {
                    said: vec![Ask::State {
                        n: 1,
                        shared: shared.clone(),
                    }],
                    gone: false,
                });
            });
            let heard = host.listen(Duration::from_secs(5));
            let Some(Say::State { report, .. }) = heard.last() else {
                panic!("{heard:?}");
            };
            let read = report.by_card("a1b2c3");
            assert_eq!(read["a1b2c3"]["highlight"]["column"], "orders.region");
            assert_eq!(read["a1b2c3"]["highlight"]["rows"], serde_json::json!([]));
            let said = format!("{heard:?}{}{read}", report.words("a1b2c3"));
            let named = LABELS.iter().filter(|l| said.contains(*l)).count();
            assert_eq!(named, usize::from(opted_in), "{said}");
        }
        assert_eq!(server.unrecorded(), []);
    }

    #[test]
    fn the_hint_of_a_pane_that_got_the_keyboard_is_whole_at_every_width() {
        let set = |app: &mut App<'_>| app.arrived = true;
        said_whole(super::HINT_HERE, set);
        said_whole_on(&pane_fixture("dashboard.json"), super::HINT_HERE, set);
    }

    /// What `bytes` write as text, line by line: each cursor move starts a
    /// line of its own, and every other control sequence and picture is
    /// left out. Panics on any control sequence but a cursor move, an
    /// erase, a colour, an update's markers and a picture's.
    fn screen_text(bytes: &[u8]) -> String {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let mut out = String::new();
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            match c {
                '\x1b' if rest.peek() == Some(&'_') => {
                    // A picture's command, to the string terminator.
                    let mut last = ' ';
                    for c in rest.by_ref() {
                        if last == '\x1b' && c == '\\' {
                            break;
                        }
                        last = c;
                    }
                }
                '\x1b' => {
                    assert_eq!(rest.next(), Some('['), "{text:?}");
                    let mut params = String::new();
                    let end = loop {
                        let c = rest.next().unwrap();
                        if c.is_ascii_alphabetic() {
                            break c;
                        }
                        params.push(c);
                    };
                    let allowed = matches!(
                        (end, params.as_str()),
                        ('H' | 'm', _) | ('K' | 'J', "2") | ('h' | 'l', "?2026")
                    );
                    assert!(allowed, "CSI {params}{end} in {text:?}");
                    if end == 'H' {
                        out.push('\n');
                    }
                }
                // An update's first byte (`tiles_term::pane::BEGIN_UPDATE`).
                '\r' => {}
                c => {
                    assert!(!c.is_control(), "{c:?} in {text:?}");
                    out.push(c);
                }
            }
        }
        out
    }

    fn take(tty: &Screen) -> Vec<u8> {
        std::mem::take(&mut *tty.written.borrow_mut())
    }

    /// Every key and gesture the pane acts on, with words of what `?` says
    /// it does: written here by hand, not read from the pane's own table.
    const EVERY_KEY: [(&str, &str); 12] = [
        ("point", "values under the pointer"),
        ("click", "highlight that value on every chart"),
        ("click a legend entry", "hide that series"),
        ("s", "sort"),
        ("d", "drill"),
        ("u", "back up from a drill"),
        ("r", "reset"),
        ("w", "save the dashboard under a name"),
        ("↑ ↓, wheel", "scroll a dashboard"),
        ("Page Up, Page Down, Home, End", "scroll a page"),
        ("q", "close the pane"),
        ("?", "show these keys"),
    ];

    // ADR-197: `?` shows every key and gesture with what it does, in place
    // of the cards, as text with no control sequence but a cursor move, an
    // erase and a colour; the pointer does nothing then, and any key closes
    // them and does nothing else, `q` included, and draws the cards again.
    #[test]
    fn the_keys_show_every_key_through_the_sanitizer_and_any_key_closes_them() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some());
            let keys = [
                Key::Char('q'),
                Key::Char('s'),
                Key::Char('d'),
                Key::Char('u'),
                Key::Char('r'),
                Key::Char('w'),
                Key::Char('x'),
                Key::Char('?'),
                Key::Enter,
                Key::Escape,
                Key::Down,
                Key::PageDown,
                Key::Home,
            ];
            let sent = |b: &[u8]| String::from_utf8_lossy(b).matches("a=T").count();
            for key in keys {
                take(&tty);
                assert!(app.handle(&[Event::Key(Key::Char('?'))]).unwrap());
                assert!(app.help && app.overlay.is_none(), "{key:?}");
                let shown = take(&tty);
                assert!(shown.starts_with(super::pane::BEGIN_UPDATE.as_bytes()));
                assert!(shown.ends_with(super::pane::END_UPDATE.as_bytes()));
                let text = screen_text(&shown);
                assert!(text.contains("\n  Keys\n"), "{text}");
                // The title alone is bold, in the theme's ink, and each key
                // stands on a cap of the theme's grid colour, as the keys
                // of the status line do.
                let raw = String::from_utf8_lossy(&shown);
                let pal = app.engine().tokens().palette(app.look.theme);
                let sgr = |c: tiles_engine::color::Rgba| format!("{};{};{}", c.r, c.g, c.b);
                let (ink, cap) = (sgr(pal.ink), sgr(pal.grid));
                assert!(
                    raw.contains(&format!("\x1b[1;38;2;{ink}mKeys\x1b[0m")),
                    "{raw:?}"
                );
                assert_eq!(raw.matches("\x1b[1;38;2;").count(), 1, "{raw:?}");
                for (k, _) in EVERY_KEY {
                    assert!(
                        raw.contains(&format!("\x1b[38;2;{ink};48;2;{cap}m {k} \x1b[0m")),
                        "{k}: {raw:?}"
                    );
                }
                assert_eq!(
                    raw.matches(&format!(";48;2;{cap}m")).count(),
                    EVERY_KEY.len(),
                    "a cap a key and no other: {raw:?}"
                );
                for (k, does) in EVERY_KEY {
                    let line = text
                        .lines()
                        .find(|l| l.starts_with(&format!("   {k}   ")))
                        .unwrap_or_else(|| panic!("{k}: {text}"));
                    assert!(line.contains(does), "{k}: {line}");
                }
                assert_eq!(
                    text.lines().filter(|l| !l.trim().is_empty()).count(),
                    EVERY_KEY.len() + 2,
                    "the title, a line a key and the status line: {text}"
                );
                assert!(
                    text.trim_end()
                        .ends_with("\n  press any key to go back to the cards"),
                    "{text}"
                );
                assert_eq!(sent(&shown), 1, "the page alone");
                // The pointer draws nothing, a click picks nothing, and
                // pasted text is no key.
                let paste = Event::Paste(Paste {
                    bytes: b"q".to_vec(),
                    cut: false,
                });
                app.handle(&[move_to(x, y), press(x, y), paste]).unwrap();
                assert!(take(&tty).is_empty(), "{key:?}");
                assert_eq!(focus(app), None);
                assert!(app.help, "{key:?}");
                assert!(app.handle(&[Event::Key(key)]).unwrap(), "{key:?} quit");
                assert!(!app.help, "{key:?}");
                let closed = take(&tty);
                assert!(sent(&closed) > 1, "{key:?}: the page and the cards again");
                let closed = screen_text(&closed);
                assert!(!closed.contains("any key"), "{key:?}: {closed}");
                assert!(closed.contains("close"), "{key:?}: {closed}");
                // `w` too does nothing else: it asks for no name.
                assert!(!closed.contains("save as"), "{key:?}: {closed}");
                assert!(app.keeps.typing().is_none(), "{key:?}");
                match &app.content {
                    Content::Dashboard { state, page, .. } => {
                        assert!(state.is_empty(), "{key:?}");
                        assert_eq!(page.offset, 0, "{key:?}");
                    }
                    Content::Stress { .. } | Content::Waiting { .. } => unreachable!(),
                }
            }
            // Control-C and Control-D still quit.
            for quit in [Key::Interrupt, Key::EndOfInput] {
                app.help = false;
                app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
                assert!(!app.handle(&[Event::Key(quit)]).unwrap());
            }
        });
    }

    // The keys fit any pane: each line is cut to its width, none goes below
    // the status line, a pane too short for the title shows the keys alone,
    // and a resize draws them again at the new size.
    #[test]
    fn the_keys_are_cut_to_a_small_pane_and_drawn_again_on_a_resize() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            let wide = screen_text(&take(&tty));
            assert!(
                wide.contains("   Page Up, Page Down, Home, End   scroll a page"),
                "{wide}"
            );
            assert!(wide.contains("   q                               close"));
            for (rows, cols) in [
                (16, 60),
                (15, 60),
                (12, 80),
                (8, 30),
                (3, 12),
                (1, 4),
                (24, 80),
            ] {
                app.size = (rows, cols);
                app.resize().unwrap();
                let bytes = take(&tty);
                let text = screen_text(&bytes);
                assert!(app.help);
                for line in text.lines() {
                    assert!(
                        line.chars().count() < usize::from(cols),
                        "{line:?} at {cols}"
                    );
                }
                let moves = String::from_utf8_lossy(&bytes)
                    .split("\x1b[")
                    .filter_map(|s| s.split_once('H').map(|(at, _)| at.to_string()))
                    .filter(|at| at.chars().all(|c| c.is_ascii_digit() || c == ';'))
                    .filter_map(|at| at.split_once(';')?.0.parse::<u16>().ok())
                    .collect::<Vec<_>>();
                assert!(
                    moves.iter().all(|row| *row <= rows),
                    "{moves:?} in {rows} rows"
                );
                let keys = text.lines().filter(|l| l.starts_with("   ")).count();
                let title = text.contains("\n  Keys\n");
                let expected = match rows {
                    16.. => (EVERY_KEY.len(), true),
                    // No room for the title and every key: the keys alone.
                    _ => (EVERY_KEY.len().min(usize::from(rows) - 1), false),
                };
                assert_eq!((keys, title), expected, "{rows}x{cols}: {text}");
                let closes = match cols {
                    60.. => "\n  press any key to go back to the cards",
                    30 => "\n  any key goes back",
                    12 => "\n  any key",
                    // Too narrow for any of it: cut, like any line.
                    _ => "\nan…",
                };
                assert!(text.trim_end().ends_with(closes), "{rows}x{cols}: {text}");
            }
            assert!(app.handle(&[Event::Key(Key::Char('?'))]).unwrap());
            assert!(!app.help);
        });
    }

    // Another card the agent shows closes the keys: it is drawn whole, with
    // none of the keys' lines left under it.
    #[test]
    fn a_card_shown_over_the_keys_closes_them_and_is_drawn_whole() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let mut parser = Parser::default();
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            take(&tty);
            assert!(app.show(1, "d4e5f6", &mut parser).unwrap());
            assert!(!app.help);
            let raw = String::from_utf8_lossy(&take(&tty)).into_owned();
            assert!(raw.contains(super::pane::CLEAR), "{raw:?}");
            assert!(raw.matches("a=T").count() > 1, "the page and the card");
            assert!(!raw.contains("any key"), "{raw:?}");
            // A card that cannot be read changes nothing on screen: the keys
            // stay, under the line that says how to close them, and the
            // note that it was not opened shows once they are closed.
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            take(&tty);
            assert!(app.show(2, "bad0ad", &mut parser).unwrap());
            assert!(app.help);
            assert_eq!(
                lines_written(&tty),
                ["press any key to go back to the cards"]
            );
            take(&tty);
            app.handle(&[Event::Key(Key::Char('x'))]).unwrap();
            assert!(!app.help);
            let last = lines_written(&tty).pop().unwrap();
            assert!(last.contains("another card was not opened"), "{last}");
        });
    }

    // ADR-197, ADR-222: the terminal's word that the pointer left the
    // window is kept while the keys are up, and draws nothing then. The
    // cards that come back have no tooltip where the pointer was until it
    // reports again.
    #[test]
    fn a_pointer_that_left_while_the_keys_were_up_has_no_tooltip_on_the_cards_again() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[move_to(x, y), Event::Key(Key::Char('?'))])
                .unwrap();
            assert!(app.help);
            take(&tty);
            let left = Parser::new().parse(b"\x1b[<288;1;1M");
            assert_eq!(left.len(), 1, "the report is read");
            app.handle(&left).unwrap();
            assert!(take(&tty).is_empty(), "the keys stay as they are");
            assert!(app.help, "and stay up");
            app.handle(&[Event::Key(Key::Char('x'))]).unwrap();
            assert!(!app.help);
            app.handle(&[Event::Key(Key::Char('s'))]).unwrap();
            assert_eq!(app.overlay, None, "none where the pointer was");
            assert_eq!(app.pointer, Some((x, y)), "the keys act where it was");
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some(), "a tooltip once the pointer is back");
        });
    }

    // ADR-197, ADR-222: a pointer that left and reports again while the
    // keys are up is where it says it is, though nothing is drawn for it
    // then. The cards that come back have its tooltip at their next redraw.
    #[test]
    fn a_pointer_back_while_the_keys_were_up_has_its_tooltip_on_the_cards_again() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[move_to(x, y)]).unwrap();
            app.handle(&Parser::new().parse(b"\x1b[<288;1;1M")).unwrap();
            assert_eq!(app.overlay, None, "the tooltip goes with the pointer");
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            take(&tty);
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(take(&tty).is_empty(), "the pointer draws nothing");
            app.handle(&[Event::Key(Key::Char('x'))]).unwrap();
            assert!(!app.help);
            app.handle(&[Event::Key(Key::Char('s'))]).unwrap();
            assert!(app.overlay.is_some(), "its tooltip at the next redraw");
        });
    }

    // ADR-197: where the pointer moves while the keys are up is where it is
    // when the cards come back, though nothing was drawn for it: `s` after
    // them sorts the card now under it, on a pane that had no pointer before.
    #[test]
    fn a_pointer_moved_while_the_keys_show_is_kept_for_the_cards() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            assert!(app.pointer.is_none());
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            app.handle(&[move_to(x, y)]).unwrap();
            app.handle(&[Event::Key(Key::Escape)]).unwrap();
            assert_eq!(app.pointer, Some(app.pixel(x, y)));
            take(&tty);
            app.handle(&[Event::Key(Key::Char('s'))]).unwrap();
            let text = screen_text(&take(&tty));
            assert!(!text.contains("point at a card"), "{text}");
        });
    }

    // ADR-197: the keys take every card's picture off the screen before the
    // page is drawn, so none shows over the page or the keys; drawing the
    // page over the cards would leave each of them placed.
    #[test]
    fn the_keys_take_every_picture_off() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            take(&tty);
            app.handle(&[Event::Key(Key::Char('?'))]).unwrap();
            let shown = String::from_utf8_lossy(&take(&tty)).into_owned();
            let off = shown.find("a=d,d=A");
            assert!(off.is_some(), "{shown:?}");
            assert!(off < shown.find("a=T"), "before the page: {shown:?}");
        });
    }

    // ADR-197: the status line names `?` before `q` wherever all else fits
    // beside it, and gives it up before anything else but `w save`
    // (ADR-198): at the first width too narrow for it the line is the one a
    // column wider without it, and no narrower line has it. The guide
    // shortens no sooner for it.
    #[test]
    fn the_status_line_names_the_keys_key_only_where_nothing_gives_way_to_it() {
        const HELP: &str = "?  keys   ";
        // The widest pane too narrow for it: the short guide, `q close`,
        // and on the dashboard the count and `↑↓ scroll`, fill the line.
        // A pane of one card names no other chart in its hint (ADR-222).
        for (json, hint, widest_without) in [
            (BARS.to_string(), super::HINT_ONE, 38),
            (pane_fixture("dashboard.json"), super::HINT, 67),
        ] {
            let tty = Screen::default();
            with_app(&json, (24, 200), &no_server(), &tty, |app| {
                app.focus = Some(true);
                let wide = said(app);
                assert!(
                    wide.starts_with(hint.0.trim()) && wide.ends_with("   ?  keys   q  close"),
                    "{wide}"
                );
                let (mut before, mut gone) = (wide, None);
                for cols in (20..200).rev() {
                    app.size = (24, cols);
                    app.lay_out().unwrap();
                    if app.narrow.is_some() {
                        break;
                    }
                    let line = said(app);
                    if gone.is_some() {
                        assert!(!line.contains('?'), "{cols}: {line}");
                    } else if line.contains('?') {
                        assert!(line.ends_with("   ?  keys   q  close"), "{cols}: {line}");
                    } else {
                        // Everything else stays as it was a column wider.
                        assert_eq!(line, before.replace(HELP, ""), "{cols}");
                        gone = Some(cols);
                    }
                    before = line;
                }
                assert_eq!(gone, Some(widest_without));
                // It opens the keys whether or not the line names it.
                assert!(app.handle(&[Event::Key(Key::Char('?'))]).unwrap());
                assert!(app.help);
            });
        }
    }

    // ADR-198: `w save` stands before `? keys` and is the first thing a line
    // too narrow gives up, since `?` lists it: at the first width too narrow
    // for it the line is the one a column wider without it, `? keys` still
    // there, and no narrower line has it. `? keys` then goes where ADR-197
    // has it go, and the line never names `w` without it.
    #[test]
    fn the_status_line_gives_up_w_save_before_the_keys_key() {
        const SAVE: &str = "w  save   ";
        // The widest pane too narrow for `? keys`, as ADR-197's test has it.
        for (json, hint, widest_without_keys) in [
            (BARS.to_string(), super::HINT_ONE, 38),
            (pane_fixture("dashboard.json"), super::HINT, 67),
        ] {
            let tty = Screen::default();
            with_app(&json, (24, 200), &no_server(), &tty, |app| {
                app.focus = Some(true);
                let wide = said(app);
                assert!(
                    wide.starts_with(hint.0.trim())
                        && wide.ends_with("   w  save   ?  keys   q  close"),
                    "{wide}"
                );
                let (mut before, mut gone, mut keys_gone) = (wide, None, None);
                for cols in (20..200).rev() {
                    app.size = (24, cols);
                    app.lay_out().unwrap();
                    if app.narrow.is_some() {
                        break;
                    }
                    let line = said(app);
                    let (save, keys) = (line.contains("w  save"), line.contains("?  keys"));
                    assert!(keys || !save, "{cols}: w save without ? keys: {line}");
                    if gone.is_some() {
                        assert!(!save, "{cols}: {line}");
                    } else if !save {
                        // Everything else stays as it was a column wider.
                        assert_eq!(line, before.replace(SAVE, ""), "{cols}");
                        assert!(line.ends_with("   ?  keys   q  close"), "{cols}: {line}");
                        gone = Some(cols);
                    }
                    if keys_gone.is_none() && !keys {
                        keys_gone = Some(cols);
                    }
                    before = line;
                }
                assert_eq!(keys_gone, Some(widest_without_keys));
                let without_save = widest_without_keys + u16::try_from(SAVE.len()).unwrap();
                assert_eq!(gone, Some(without_save));
                // `w` asks for a name whether or not the line names it.
                app.size = (24, without_save);
                app.lay_out().unwrap();
                assert!(app.narrow.is_none() && !said(app).contains("w  save"));
                app.handle(&keys("w")).unwrap();
                assert!(line(app).contains("save as"), "{}", line(app));
            });
        }
    }

    fn press(x: u32, y: u32) -> Event {
        Event::Mouse(Mouse {
            kind: MouseKind::Press(0),
            x,
            y,
        })
    }

    /// The dashboard fixture in a window of 38 rows and 139 columns whose
    /// cells are 7 by 17 pixels at one pixel a point, and whose terminal
    /// reports the pointer's cell and no pixel: iTerm2 3.7 at its default
    /// font.
    fn with_cell_reports<T>(f: impl FnOnce(&mut App<'_>) -> T) -> T {
        let tty = Screen::default();
        let json = pane_fixture("dashboard.json");
        with_app(&json, (38, 139), &no_server(), &tty, |app| {
            app.look.scale = 1.0;
            app.cell = (7, 17);
            app.pixels = false;
            app.lay_out().unwrap();
            assert!(app.narrow.is_none());
            f(app)
        })
    }

    // ADR-232: a terminal with no pixel mouse reports names the pointer's
    // cell, and a click is somewhere in it. In iTerm2 a click 4 pixels
    // under the top edge of France's bar is in a cell whose middle is
    // above the bar: it highlights France, as the clicks on the bars
    // above and below it do, and says nothing of no value. The dense first
    // screen (ADR-221) sets the bars 84 pixels higher than on the screen
    // the clicks were measured on, so every click is moved up with them.
    #[test]
    fn a_click_in_a_cell_a_bar_only_partly_fills_highlights_the_bar() {
        with_cell_reports(|app| {
            // The window's first cell starts 5 pixels in and 65 down the
            // screen the clicks were measured on.
            let (left, top) = (5, 65);
            let cell = |x: u32, y: u32| ((x - left) / 7, (y - top) / 17);
            let shown = {
                let france = |h: &&tiles_engine::hit::Hit| h.tip.starts_with("region: France");
                let bars = app.slots.iter().find(|s| s.hits.iter().any(|h| france(&h)));
                let bars = bars.unwrap();
                let bar = bars.hits.iter().find(france).unwrap();
                let on_screen = |cells: u16, px: u32, edge: i32, from: u32| {
                    u32::from(cells) * px + u32::try_from(edge).unwrap() + from
                };
                (
                    on_screen(bars.at.0, 7, bar.left, left),
                    on_screen(bars.at.0, 7, bar.right, left),
                    on_screen(bars.at.1, 17, bar.top, top),
                    on_screen(bars.at.1, 17, bar.bottom, top),
                )
            };
            assert_eq!(
                shown,
                (751, 854, 366, 394),
                "France's bar is where the dense first screen sets it"
            );

            // Germany's bar and the Netherlands', as clicked there.
            for (at, region) in [((820, 336), "Germany"), ((790, 414), "Netherlands")] {
                let (x, y) = cell(at.0, at.1);
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app).as_deref(), Some(region), "{at:?}");
            }
            // France's, at both places clicked: column 113 and 109 of row
            // 17, whose middle pixel is above the bar.
            for at in [(800, 370), (770, 370)] {
                let (x, y) = cell(at.0, at.1);
                assert_eq!(y, 17, "{at:?}");
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app).as_deref(), Some("France"), "{at:?}");
                assert!(!line(app).contains("no value there"), "{}", line(app));
                // A second click there clears it, as on any mark.
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), None, "{at:?}");
            }
            // The pointer over that cell shows France's tooltip, so the
            // tooltip and the click agree.
            let (x, y) = cell(800, 370);
            app.handle(&[move_to(x, y)]).unwrap();
            let (slot, hit) = app.pointed().unwrap();
            assert!(
                app.slots[slot].hits[hit].tip.starts_with("region: France"),
                "{}",
                app.slots[slot].hits[hit].tip
            );
            // A cell that holds no part of a mark still says so.
            let (x, y) = cell(900, 370);
            app.handle(&[press(x, y)]).unwrap();
            assert!(line(app).contains("no value there"), "{}", line(app));
        });
    }

    // ADR-232: with no pixel mouse reports, every cell that holds a part of
    // a mark or of a legend entry answers for one, on every card in view;
    // and a cell whose middle is on one answers for that one, as before.
    #[test]
    fn every_cell_that_holds_part_of_a_target_answers_for_one() {
        with_cell_reports(|app| {
            let (mut held, mut edges) = (0, 0);
            for row in 0..app.card_rows() {
                for col in 0..app.size.1 {
                    let (cw, ch) = (i32::from(app.cell.0), i32::from(app.cell.1));
                    let middle = (u32::from(col) * 7 + 3, u32::from(row) * 17 + 8);
                    let Some((card, (dx, dy))) = app.slot_at(middle.0, middle.1) else {
                        continue;
                    };
                    let slot = &app.slots[card];
                    let (left, top) = (dx - cw / 2, dy - ch / 2);
                    let holds = |b: [i32; 4]| {
                        b[0] < left + cw && b[2] > left && b[1] < top + ch && b[3] > top
                    };
                    let marks = slot.hits.iter().map(|h| [h.left, h.top, h.right, h.bottom]);
                    let entries = slot
                        .legend
                        .iter()
                        .map(|e| [e.left, e.top, e.right, e.bottom]);
                    if !marks.chain(entries).any(holds) {
                        continue;
                    }
                    held += 1;
                    let (x, y) = app.pixel(u32::from(col), u32::from(row));
                    let answers = app.target(x, y).is_some() || app.legend_at(x, y).is_some();
                    assert!(answers, "cell {col}, {row} of slot {card}");
                    let on_middle = app.target(middle.0, middle.1).is_some()
                        || app.legend_at(middle.0, middle.1).is_some();
                    if on_middle {
                        assert_eq!((x, y), middle, "cell {col}, {row}");
                    } else {
                        edges += 1;
                        let inside = (x / 7, y / 17) == (u32::from(col), u32::from(row));
                        assert!(inside, "cell {col}, {row}: {x}, {y}");
                    }
                }
            }
            // Most of them hold a part with their middle beside it: before
            // ADR-232 those answered for nothing.
            assert!(
                held > 300 && edges > 150,
                "{held} cells, {edges} by an edge"
            );
        });
    }

    /// The middle of the first mark on the pane.
    fn mark(app: &App<'_>) -> (u32, u32) {
        let slot = app.slots.iter().find(|s| s.intent.is_some()).unwrap();
        let hit = slot.hits.iter().find(|h| h.row.is_some()).unwrap();
        let at = |cell: u16, px: u16, a: i32, b: i32| {
            u32::from(cell) * u32::from(px) + u32::try_from(i32::midpoint(a, b)).unwrap()
        };
        (
            at(slot.at.0, app.cell.0, hit.left, hit.right),
            at(slot.at.1, app.cell.1, hit.top, hit.bottom),
        )
    }

    fn focus(app: &App<'_>) -> Option<String> {
        match &app.content {
            Content::Dashboard { state, .. } => state.focus.as_ref().map(|f| f.value.clone()),
            Content::Stress { .. } | Content::Waiting { .. } => None,
        }
    }

    // ADR-073: a pane too narrow for its cards takes no click on one, so a
    // click that gives it the keyboard leaves the focus the user made.
    #[test]
    fn a_click_on_a_pane_too_narrow_for_its_card_keeps_the_focus() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            app.size.1 = 20;
            app.lay_out().unwrap();
            assert!(app.narrow.is_some());
            app.handle(&[press(x, y), press(16, 32)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            app.size.1 = 120;
            app.lay_out().unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
        });
    }

    // ADR-073: no pick goes to a card it was not made on.
    #[test]
    fn a_press_on_its_way_as_the_card_changes_is_no_pick_on_the_new_card() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!((app.card.as_str(), focus(app)), ("d4e5f6", None));
            let (card, _, was) = app.before.as_ref().unwrap();
            assert_eq!(card, "a1b2c3");
            assert_eq!(was.focus.as_ref().unwrap().value, "Mon");
            // Before the terminal says it drew the card: told, not taken, and
            // a key that acts on a card as well.
            let (x, y) = mark(app);
            app.handle(&[press(x, y), Event::Key(Key::Char('s'))])
                .unwrap();
            assert_eq!(focus(app), None);
            assert!(line(app).contains(super::CHANGED), "{}", line(app));
            assert!(app.handle(&[Event::DeviceAttributes, press(x, y)]).unwrap());
            assert_eq!(focus(app).as_deref(), Some("W1"));
            // A terminal that never says so is not waited for.
            assert!(app.show(2, "d4e5f6", &mut Parser::new()).unwrap());
            app.fence = Instant::now().checked_sub(super::FENCE_WAIT);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("W1"));
        });
    }

    // A stop throws away what the terminal still sends, the answer to a
    // fence too: once the pane runs again, the next card's answer is the one
    // it waits for.
    #[test]
    fn a_fence_pending_as_the_pane_stops_is_clear_once_it_runs_again() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            app.again((40, 120)).unwrap();
            assert!(app.fence.is_none());
            assert!(app.show(2, "d4e5f6", &mut Parser::new()).unwrap());
            let (x, y) = mark(app);
            app.handle(&[Event::DeviceAttributes, press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("W1"));
        });
    }

    // What the pane reads and does not act on yet: a paste, the keys that
    // edit a line, text outside ASCII and a button's release change nothing
    // and write nothing, and the pane goes on.
    #[test]
    fn what_the_pane_does_not_act_on_yet_changes_nothing_and_writes_nothing() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            tty.written.borrow_mut().clear();
            let paste = Event::Paste(Paste {
                bytes: b"q quits, r resets, s sorts, d and u drill\x03\x04\r".to_vec(),
                cut: false,
            });
            let up = |button| {
                let kind = MouseKind::Release(button);
                Event::Mouse(Mouse { kind, x, y })
            };
            let keys = [
                Key::Enter,
                Key::Tab,
                Key::Backspace,
                Key::Escape,
                Key::Left,
                Key::Right,
                Key::Char('\u{e9}'),
                Key::Char('\u{fffd}'),
            ];
            let mut events = vec![paste, up(0), up(1), up(2)];
            events.extend(keys.map(Event::Key));
            assert!(app.handle(&events).unwrap(), "the pane goes on");
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            let written = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
            assert_eq!(written, "", "nothing is drawn");
        });
    }

    // Until the pane acts on a drag, motion with a button held is the hover
    // it always was: the same bytes as motion with none.
    #[test]
    fn motion_with_a_button_held_hovers_as_motion_with_none() {
        let hover = |held: Option<u8>| {
            let tty = Screen::default();
            with_app(BARS, (40, 120), &no_server(), &tty, |app| {
                let (x, y) = mark(app);
                tty.written.borrow_mut().clear();
                let kind = MouseKind::Move { held };
                app.handle(&[Event::Mouse(Mouse { kind, x, y })]).unwrap();
                assert!(app.overlay.is_some(), "{held:?}");
            });
            tty.written.take()
        };
        let plain = hover(None);
        assert!(
            plain.starts_with(tiles_term::pane::BEGIN_UPDATE.as_bytes()),
            "the hover is drawn"
        );
        for held in 0..3 {
            assert!(hover(Some(held)) == plain, "button {held}");
        }
    }

    // ADR-222: a pane of one card has no other chart to name, so its hint
    // ends at what a click does; a pane of several keeps `on every chart`.
    #[test]
    fn a_pane_of_one_card_names_no_other_chart() {
        let said = |json: &str| {
            with_app(json, (24, 160), &no_server(), &Screen::default(), |app| {
                line(app)
            })
        };
        let one = said(BARS);
        assert!(one.contains("click a value to highlight it"), "{one}");
        assert!(!one.contains("chart"), "{one}");
        let several = said(&pane_fixture("dashboard.json"));
        assert!(
            several.contains("click a value to highlight it on every chart"),
            "{several}"
        );
    }

    /// What the tooltip of the first mark on the pane says a click does.
    fn tooltip_hint(app: &App<'_>) -> Option<String> {
        let slot = app.slots.iter().find(|s| s.intent.is_some()).unwrap();
        let hit = slot.hits.iter().find(|h| h.row.is_some()).unwrap();
        app.hint(slot, hit).0
    }

    // ADR-222: the tooltip says what a click does in the status line's
    // words, with no `focus` left in it.
    #[test]
    fn the_tooltip_says_what_a_click_does_in_the_status_lines_words() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            assert_eq!(tooltip_hint(app).as_deref(), Some("click to highlight Mon"));
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));
            assert_eq!(tooltip_hint(app).as_deref(), Some("click again to clear"));
        });
    }

    /// Whether `out` frees both pictures of the overlay whose ring is `id`.
    fn frees_overlay(out: &[u8], id: u32) -> bool {
        let out = String::from_utf8_lossy(out);
        [id, id + super::TIP_OFFSET]
            .iter()
            .all(|id| out.contains(&format!("a=d,d=I,q=2,i={id}\x1b")))
    }

    // ADR-222: most terminals say nothing when the pointer leaves the
    // window, so a pane that loses the keyboard takes its tooltip away, and
    // nothing draws one where the pointer was until the pointer reports
    // again. The keys still act at that place.
    #[test]
    fn a_pane_that_loses_the_keyboard_takes_its_tooltip_away() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[Event::Focus(true), move_to(x, y)]).unwrap();
            let shown = app.overlay.expect("a tooltip on the mark").id;
            tty.written.borrow_mut().clear();
            app.handle(&[Event::Focus(false)]).unwrap();
            assert_eq!(app.overlay, None, "the tooltip goes with the keyboard");
            assert!(frees_overlay(&tty.written.borrow(), shown));
            // The keyboard coming back, and a key that draws the card again,
            // put none where the pointer was.
            app.handle(&[Event::Focus(true), Event::Key(Key::Char('s'))])
                .unwrap();
            assert_eq!(app.overlay, None, "none after a sort");
            assert_eq!(app.pointer, Some((x, y)), "the keys act where it was");
            // The pointer's next report has its tooltip again, also when it
            // comes with the report that the keyboard went.
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some(), "a tooltip once the pointer moves");
            app.handle(&[Event::Focus(false), move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some(), "a report after the loss counts");
        });
    }

    // ADR-222: a pointer that reported again is where it says it is, so the
    // tooltip it brought back stays through the next redraw.
    #[test]
    fn a_pointer_that_reported_again_keeps_its_tooltip_through_a_sort() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[Event::Focus(true), move_to(x, y)]).unwrap();
            app.handle(&[Event::Focus(false)]).unwrap();
            assert_eq!(app.overlay, None, "the tooltip goes with the keyboard");
            app.handle(&[Event::Focus(true), move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some(), "a tooltip once the pointer moves");
            app.handle(&[Event::Key(Key::Char('s'))]).unwrap();
            assert!(app.overlay.is_some(), "it stays through a sort");
        });
    }

    // ADR-222: in a terminal that keeps a press from a pane without the
    // keyboard, the tooltip that comes back says so.
    #[test]
    fn a_tooltip_back_on_a_pane_without_the_keyboard_says_to_click_the_pane() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.keeps_presses = true;
            let (x, y) = mark(app);
            app.handle(&[Event::Focus(true), move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some());
            app.handle(&[Event::Focus(false)]).unwrap();
            assert_eq!(app.overlay, None);
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some());
            assert_eq!(tooltip_hint(app).as_deref(), Some("click the pane first"));
        });
    }

    // ADR-222: another card shown in a pane that lost the keyboard has no
    // tooltip where the pointer was, until the pointer reports again.
    #[test]
    fn a_card_shown_after_the_keyboard_went_has_no_tooltip_where_the_pointer_was() {
        // A mark of the card to come.
        let (x, y) = with_app(OTHER, (40, 120), &no_server(), &Screen::default(), |app| {
            mark(app)
        });
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&[move_to(x, y), Event::Focus(false)]).unwrap();
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!(app.overlay, None, "none where the pointer was");
            app.handle(&[Event::DeviceAttributes, move_to(x, y)])
                .unwrap();
            assert!(app.overlay.is_some(), "one once the pointer reports");
        });
    }

    // ADR-222: kitty says when the pointer leaves the window, in a mouse
    // report with bit 8 set; the tooltip goes then, and comes back with the
    // pointer.
    #[test]
    fn a_pointer_the_terminal_says_left_the_window_takes_its_tooltip_away() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            app.handle(&[move_to(x, y)]).unwrap();
            let shown = app.overlay.expect("a tooltip on the mark").id;
            tty.written.borrow_mut().clear();
            let left = Parser::new().parse(b"\x1b[<288;1;1M");
            assert_eq!(left.len(), 1, "the report is read");
            app.handle(&left).unwrap();
            assert_eq!(app.overlay, None, "the tooltip goes with the pointer");
            assert!(frees_overlay(&tty.written.borrow(), shown));
            // Said twice, it writes nothing more.
            tty.written.borrow_mut().clear();
            app.handle(&left).unwrap();
            assert_eq!(*tty.written.borrow(), b"");
            app.handle(&[Event::Key(Key::Char('s'))]).unwrap();
            assert_eq!(app.overlay, None, "none after a sort");
            app.handle(&[move_to(x, y)]).unwrap();
            assert!(app.overlay.is_some(), "a tooltip once the pointer is back");
        });
    }

    // Nor is the answer to one card's fence the answer to the next one's.
    #[test]
    fn a_press_between_two_cards_shown_at_once_is_a_pick_on_neither() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert!(app.show(2, "d4e5f6", &mut Parser::new()).unwrap());
            let (x, y) = mark(app);
            app.handle(&[Event::DeviceAttributes, press(x, y)]).unwrap();
            assert_eq!(focus(app), None);
            app.handle(&[Event::DeviceAttributes, press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("W1"));
        });
    }

    // Killing the server leaves the panes there are as they are.
    #[test]
    fn a_server_that_went_has_no_card_drawn() {
        use super::Asked;
        use super::link::{Guest, Host, Read};
        let host = Host::new().unwrap();
        let link = RefCell::new(Some(Guest::open(&host.address(), "a1b2c3").unwrap()));
        with_app(BARS, (40, 120), &link, &Screen::default(), |app| {
            // As a system gives it that keeps what was not read.
            let asked = app.heard(Read {
                said: vec![super::wire::Ask::Show {
                    n: 1,
                    card: "d4e5f6".into(),
                }],
                gone: true,
            });
            assert!(matches!(asked, Asked::Nothing));
            assert!(app.agent.borrow().is_none());
        });
    }

    // The answer to a question the server asks after a card is not read
    // before it knows the card was taken.
    #[test]
    fn a_card_is_taken_before_a_later_question_is_answered() {
        use super::link::{Guest, Host};
        use super::wire::{Ask, Say};
        let mut host = Host::new().unwrap();
        let link = RefCell::new(Some(Guest::open(&host.address(), "a1b2c3").unwrap()));
        host.listen(Duration::from_secs(5));
        with_app(BARS, (40, 120), &link, &Screen::default(), |app| {
            assert!(host.ask(&Ask::Show {
                n: 1,
                card: "d4e5f6".into(),
            }));
            assert!(host.ask(&Ask::State {
                n: 2,
                shared: Vec::new(),
            }));
            std::thread::sleep(Duration::from_millis(50));
            app.answer();
            let heard = host.listen(Duration::from_secs(5));
            assert_eq!(heard.first(), Some(&Say::Taken { n: 1 }), "{heard:?}");
            assert!(matches!(heard[1], Say::State { n: 2, .. }), "{heard:?}");
        });
    }

    // ADR-073: what the login is checked against is told once, and a replayed
    // card, one asked for too late and one that is no card's id are none.
    #[test]
    fn the_first_omni_on_the_line_stands_and_only_a_card_in_its_turn_is_shown() {
        use super::Asked;
        use super::link::{Guest, Host};
        use super::wire::{Ask, Omni};
        let host = Host::new().unwrap();
        let link = RefCell::new(Some(Guest::open(&host.address(), "a1b2c3").unwrap()));
        with_app(BARS, (40, 120), &link, &Screen::default(), |app| {
            let mut asked = |asks: &[Ask]| {
                for ask in asks {
                    assert!(host.ask(ask));
                }
                std::thread::sleep(Duration::from_millis(50));
                match app.answer() {
                    Asked::Show(n, card) => Some((n, card)),
                    Asked::Nothing => None,
                    Asked::Close => Some((0, "close".into())),
                }
            };
            let omni = |url: &str| {
                Ask::Omni(Omni {
                    url: url.into(),
                    model: None,
                })
            };
            let show = |n, card: &str| Ask::Show {
                n,
                card: card.into(),
            };
            assert_eq!(
                asked(&[omni("https://a.example"), show(1, "d4e5f6")]),
                Some((1, "d4e5f6".into()))
            );
            assert_eq!(asked(&[omni("https://b.example"), show(1, "d4e5f6")]), None);
            assert_eq!(asked(&[show(2, "../x")]), None);
            assert_eq!(
                asked(&[show(3, "d4e5f6"), Ask::Close]),
                Some((0, "close".into()))
            );
            assert_eq!(app.omni.borrow().as_ref().unwrap().url, "https://a.example");
        });
    }

    // A click made while the card loads was made on the one on screen.
    #[test]
    fn a_click_made_while_another_card_loads_is_a_pick_on_the_one_on_screen() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            let click = format!("\x1b[<0;{};{}M", x + 1, y + 1).into_bytes();
            // Cut in two reads.
            let (a, b) = click.split_at(5);
            *tty.sends.borrow_mut() = vec![a.to_vec(), b.to_vec()];
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!((app.card.as_str(), focus(app)), ("d4e5f6", None));
            let was = &app.before.as_ref().unwrap().2;
            assert_eq!(was.focus.as_ref().unwrap().value, "Mon");
        });
        for sends in [b"q".to_vec(), Vec::new()] {
            let tty = Screen::default();
            with_app(BARS, (40, 120), &no_server(), &tty, |app| {
                *tty.sends.borrow_mut() = vec![sends];
                assert!(!app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
                assert_eq!(app.card, "a1b2c3", "the user left first");
            });
        }
    }

    // Nothing is cleared and nothing is bare between the two cards.
    // Review round 3, item 6: a split resized while another card loads is
    // drawn once, at its new size, in one update.
    #[test]
    fn a_card_shown_after_a_resize_is_drawn_once_at_the_new_size() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            tty.written.borrow_mut().clear();
            tty.size.set(Some((30, 70)));
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert_eq!(app.size, (30, 70));
            let out = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
            assert_eq!(out.matches("\x1b[?2026h").count(), 1, "one update: {out:?}");
            assert!(
                out.contains(tiles_term::pane::CLEAR),
                "the old size's frame is cleared"
            );
            assert!(
                out.contains("\x1b[30;1H"),
                "the status line on the new last row"
            );
            assert!(!out.contains("\x1b[40;1H"), "nothing on the old last row");
            assert!(
                app.slots.iter().all(|s| s.at.0 + s.cells.0 <= 70),
                "every card within the new width"
            );
        });
    }

    #[test]
    fn another_card_is_placed_in_one_update_before_the_old_one_is_deleted() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let (x, y) = mark(app);
            let hover = Event::Mouse(Mouse {
                kind: MouseKind::Move { held: None },
                x,
                y,
            });
            app.handle(&[hover]).unwrap();
            let overlay = app.overlay.unwrap().id;
            let old = app.ids.clone();
            tty.written.borrow_mut().clear();
            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            let out = String::from_utf8_lossy(&tty.written.borrow()).into_owned();
            assert!(out.starts_with("\x1b[?2026h"), "one update");
            assert!(out.ends_with("\x1b[?2026l\x1b[c"), "and the fence after it");
            assert_eq!(out.matches("\x1b[?2026").count(), 2);
            assert!(
                !out.contains("[2J") && !out.contains("d=A"),
                "nothing is cleared"
            );
            let last_placed = app
                .ids
                .iter()
                .map(|id| out.find(&format!("i={id},p=1")).unwrap())
                .max()
                .unwrap();
            for id in old
                .iter()
                .copied()
                .chain([overlay, overlay + super::TIP_OFFSET])
            {
                assert!(!app.ids.contains(&id));
                let gone = out.find(&format!("a=d,d=I,q=2,i={id}\x1b")).unwrap();
                assert!(last_placed < gone, "{id} goes before the new card is there");
            }
        });
    }

    #[test]
    fn a_card_that_cannot_be_drawn_leaves_everything_as_it_was() {
        use super::link::{Guest, Host};
        use super::wire::Say;
        let mut host = Host::new().unwrap();
        let guest = Guest::open(&host.address(), "a1b2c3").unwrap();
        let link = RefCell::new(Some(guest));
        host.listen(Duration::from_secs(5));
        with_app(BARS, (40, 120), &link, &Screen::default(), |app| {
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            let shown = (app.ids.clone(), app.slots.len(), line(app));
            for (n, id, other) in [
                (1, "bad0ad", false),
                (2, "ffffff", false),
                // A query that failed here fails in any pane.
                (3, "0419a1", false),
                (4, "0419a2", true),
            ] {
                assert!(app.show(n, id, &mut Parser::new()).unwrap());
                assert_eq!(
                    (app.card.as_str(), focus(app).as_deref()),
                    ("a1b2c3", Some("Mon"))
                );
                assert_eq!(
                    (app.ids.clone(), app.slots.len()),
                    (shown.0.clone(), shown.1)
                );
                assert!(app.before.is_none() && app.fence.is_none());
                // Review round 3, item 11: the user is not told the agent's
                // words; the agent is.
                assert!(
                    line(app).contains("another card was not opened; ask the agent why"),
                    "{id}: {}",
                    line(app)
                );
                assert!(!line(app).contains("chart"), "{}", line(app));
                let heard = host.listen(Duration::from_secs(5));
                let Some(Say::Kept {
                    n: to,
                    why,
                    elsewhere,
                }) = heard.last()
                else {
                    panic!("{heard:?}");
                };
                assert_eq!((*to, *elsewhere), (n, other), "{id}");
                assert!(!why.contains('\n'));
                if id == "0419a1" {
                    assert_eq!(
                        why,
                        super::NO_ROWS,
                        "a reason that may quote a row stays here"
                    );
                    assert!(!line(app).contains("no source"));
                }
            }
            // Nor does one the engine refuses once it is being laid out.
            let mut content = super::content(OTHER, &app.painter, app.fetch).unwrap();
            let Content::Dashboard { shown: cards, .. } = &mut content else {
                panic!("a dashboard");
            };
            cards[0].form = "none".into();
            assert!(app.swap("d4e5f6", false, content, false).is_err());
            assert_eq!(
                (
                    app.ids.clone(),
                    app.slots.len(),
                    app.card.as_str(),
                    focus(app).as_deref()
                ),
                (shown.0.clone(), shown.1, "a1b2c3", Some("Mon"))
            );
            // The next one that can be drawn is.
            assert!(app.show(5, "d4e5f6", &mut Parser::new()).unwrap());
            let heard = host.listen(Duration::from_secs(5));
            assert_eq!(heard, [Say::Shown { n: 5 }]);
            assert!(app.ids.iter().all(|id| !shown.0.contains(id)));
        });
    }

    // The same of a pane too narrow for its card: it stays too narrow, and
    // draws no card cut on the right.
    #[test]
    fn a_card_that_cannot_be_drawn_leaves_a_narrow_pane_narrow() {
        with_app(BARS, (40, 120), &no_server(), &Screen::default(), |app| {
            let scale = app.look.scale;
            let engine = (1..=u16::MAX)
                .find(|c| f32::from(*c) * 16.0 >= tiles_engine::MIN_WIDTH * scale)
                .unwrap();
            app.size.1 = engine + tiles_mcp::card::PANE_MARGIN - 1;
            app.lay_out().unwrap();
            let narrow = app.narrow;
            assert!(narrow.is_some());
            let shown = line(app);
            // A scale a card is laid out at and the engine draws none at.
            app.look.scale = 0.25;
            let content = super::content(OTHER, &app.painter, app.fetch).unwrap();
            assert!(app.swap("d4e5f6", false, content, false).is_err());
            app.look.scale = scale;
            assert_eq!(app.narrow, narrow);
            assert_eq!(line(app), shown);
            assert_eq!(app.draw_all("test").unwrap().cards, 0);
        });
    }

    // The same of a page of many cards and a card of one the engine lays
    // out and cannot draw: each card's picture size and lost mark stay
    // the page's, so a hover and a scroll after it reach every card.
    #[test]
    fn a_card_that_cannot_be_drawn_leaves_every_card_of_a_page_as_it_was() {
        let json = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        ))
        .unwrap();
        with_app(&json, (20, 160), &no_server(), &Screen::default(), |app| {
            app.draw_all("test").unwrap();
            let shown = (
                app.ids.clone(),
                app.slots.len(),
                app.sizes.clone(),
                app.lost.clone(),
                app.narrow,
            );
            assert!(shown.1 > 1 && shown.4.is_none(), "{shown:?}");
            assert!(shown.2.iter().any(|s| s.0 > 0 && s.1 > 0), "{shown:?}");
            let (x, y) = mark(app);
            let scale = app.look.scale;
            // A scale a card is laid out at and the engine draws none at.
            app.look.scale = 0.25;
            let content = super::content(OTHER, &app.painter, app.fetch).unwrap();
            assert!(app.swap("d4e5f6", false, content, false).is_err());
            app.look.scale = scale;
            assert_eq!(
                (
                    app.ids.clone(),
                    app.slots.len(),
                    app.sizes.clone(),
                    app.lost.clone(),
                    app.narrow
                ),
                shown
            );
            assert!(app.hover(x, y).unwrap().is_some());
            assert!(app.hover(0, 0).unwrap().is_some());
            assert!(app.scroll_page(1).unwrap().is_some());
        });
    }

    // ADR-205: `d` is offered while the pointer is over a card drawn from an
    // Omni date field that has a finer timeframe, and `u` once it is
    // drilled; the line on screen follows the pointer on and off the card.
    #[test]
    fn the_status_line_offers_drill_and_up_only_over_a_card_they_act_on() {
        use tiles_mcp::card::Fetched;
        use tiles_omni::replay::{ReplayServer, recorded};
        let server = ReplayServer::start("replay-key", recorded());
        let client = std::sync::Arc::new(tiles_omni::OmniClient::new(server.config()));
        let fetch = |q: Query<'_>, _: Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let tty = Screen::default();
        let rows = rows_of(&client);
        let size = (40, 120);
        with_app_asking(BY_MONTH, size, &no_server(), &tty, &fetch, &rows, |app| {
            let keys =
                |text: &str| [" s  sort", " d  drill", " u  up"].map(|key| text.contains(key));
            let mut screen = first_line(app, &tty);
            assert_eq!(keys(&screen), [false; 3], "{screen}");
            // August's column, the month the replay answers a drill into.
            let Content::Dashboard { shown, .. } = &app.content else {
                panic!("a dashboard");
            };
            let x = shown[0].column("x").unwrap();
            let rows = &shown[0].table.rows;
            let august = rows.iter().position(|r| r[x].label() == "2026-08-01");
            let slot = app.slots.iter().find(|s| s.intent.is_some()).unwrap();
            let hit = slot.hits.iter().find(|h| h.row == august).unwrap();
            let at = |cell: u16, px: u16, a: i32, b: i32| {
                u32::from(cell) * u32::from(px) + u32::try_from(i32::midpoint(a, b)).unwrap()
            };
            let (x, y) = (
                at(slot.at.0, app.cell.0, hit.left, hit.right),
                at(slot.at.1, app.cell.1, hit.top, hit.bottom),
            );
            let steps: [(&[Event], [bool; 3]); 4] = [
                (&[move_to(x, y)], [true, true, false]),
                (&[Event::Key(Key::Char('d'))], [true, true, true]),
                (&[move_to(0, 0)], [false; 3]),
                (
                    &[move_to(x, y), Event::Key(Key::Char('u'))],
                    [true, true, false],
                ),
            ];
            for (events, offered) in steps {
                screen = act(app, &tty, &screen, events);
                // A drill's rows come on a thread, the drilled card after.
                settle(app).unwrap();
                screen = lines_written(&tty).pop().unwrap_or(screen);
                assert_eq!(screen, said(app), "{events:?}");
                assert_eq!(keys(&screen), offered, "{events:?}: {screen}");
            }
            // A card that already fetches the most fields Omni takes has no
            // room for a finer one: `d` there would only say so, and the
            // line leaves it out.
            let most = tiles_intent::source::MAX_COLUMNS;
            let fields: Vec<String> = ["orders.created_at[month]", "orders.count"]
                .into_iter()
                .map(String::from)
                .chain((2..most).map(|i| format!("orders.m{i}")))
                .map(|f| format!("\"{f}\""))
                .collect();
            let listed = r#""fields":["orders.created_at[month]","orders.count"]"#;
            assert!(BY_MONTH.contains(listed));
            let full = BY_MONTH.replace(listed, &format!(r#""fields":[{}]"#, fields.join(",")));
            let full = tiles_intent::parse_request(&full).unwrap();
            assert_eq!(full.omni().unwrap().fields.len(), most);
            let Content::Dashboard { call, .. } = &mut app.content else {
                panic!("a dashboard");
            };
            call.requests[0] = full;
            screen = act(app, &tty, &screen, &[move_to(0, 0), move_to(x, y)]);
            assert_eq!(screen, said(app));
            assert_eq!(keys(&screen), [true, false, false], "{screen}");
            assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
        });
    }

    // Every update's first byte is a plain one, not an escape sequence a
    // kitty read could cut: why is on `tiles_term::pane::BEGIN_UPDATE`.
    #[test]
    fn no_update_starts_with_an_escape_sequence() {
        let tty = Screen::default();
        let begin = b"\x1b[?2026h";
        with_app(
            &pane_fixture("dashboard.json"),
            (40, 120),
            &no_server(),
            &tty,
            |app| {
                app.moves = super::Moves::Place;
                let first = app.draw_all("test").unwrap();
                app.send("test", &first).unwrap();
                let (x, y) = mark(app);
                app.handle(&[move_to(x, y)]).unwrap();
                app.handle(&[press(x, y)]).unwrap();
                app.handle(&[Event::Key(Key::End)]).unwrap();
                app.handle(&[Event::Key(Key::Home)]).unwrap();
                app.handle(&[Event::Key(Key::Char('r'))]).unwrap();
                app.size = (30, 100);
                app.resize().unwrap();
            },
        );
        let written = tty.written.take();
        let starts: Vec<usize> = written
            .windows(begin.len())
            .enumerate()
            .filter(|(_, w)| w == begin)
            .map(|(at, _)| at + begin.len())
            .collect();
        assert!(starts.len() >= 6, "{} updates", starts.len());
        for at in starts {
            let head = String::from_utf8_lossy(&written[at..(at + 40).min(written.len())]);
            assert_ne!(written[at], 0x1b, "an update starts with {head:?}");
        }
    }

    /// The seven-card dashboard of the half-window split.
    fn seven_cards() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/seven-cards.json"
        ))
        .unwrap()
    }

    /// The text of what an update writes, its picture data aside.
    fn text(update: &super::Update) -> String {
        String::from_utf8_lossy(&update.bytes).into_owned()
    }

    // ADR-204: once the page has left its top, the title stands on the
    // view's first rows in place of the heading, and the cards show from
    // under it; it goes as the page comes back to its top.
    #[test]
    fn the_title_stays_at_the_top_once_the_page_has_left_its_top() {
        let title = format!("i={}", super::TITLE_ID);
        for moves in [super::Moves::Place, super::Moves::Recut] {
            with_app(
                &seven_cards(),
                (30, 83),
                &no_server(),
                &Screen::default(),
                |app| {
                    app.moves = moves;
                    // Where a scroll places pictures again the title's
                    // goes with the page, shown nowhere yet.
                    let place = moves == super::Moves::Place;
                    let all = app.draw_all("test").unwrap();
                    assert_eq!(
                        text(&all).contains(&format!("\x1b_Ga=t,f=32,o=z,t=d,q=2,{title},")),
                        place,
                        "{moves:?}"
                    );
                    let kept = app.kept.clone().expect("a pane of 30 rows keeps its title");
                    assert_eq!(kept.rows, 2, "{moves:?}");
                    assert_eq!(app.kept_rows(0), 0);
                    assert!(app.shown(0).is_some(), "{moves:?}: the heading at the top");
                    // One row down the title is on the view's first row,
                    // placed where its picture is held and sent where not,
                    // and the heading is no longer shown: the title is on
                    // the view once.
                    let one = app.scroll_page(1).unwrap().unwrap();
                    let at = super::pane::move_to(0, app.slots[0].at.0);
                    let how = if place { "a=p" } else { "a=T" };
                    assert!(
                        text(&one).contains(&format!("{at}\x1b_G{how}"))
                            && text(&one).contains(&title),
                        "{moves:?}: the title is shown on the first row"
                    );
                    assert!(app.shown(0).is_none(), "{moves:?}: the heading stays");
                    // No card shows a row under the title, and a pointer on
                    // it is on no card.
                    app.scroll_page(4).unwrap().unwrap();
                    for i in 0..app.slots.len() {
                        if let Some(shown) = app.shown(i) {
                            assert!(shown.row >= kept.rows, "{moves:?}: slot {i} at {shown:?}");
                        }
                    }
                    let under = (0..app.slots.len())
                        .find(|&i| {
                            app.slots[i].at.1 <= 6 && app.slots[i].at.1 + app.slots[i].cells.1 > 6
                        })
                        .expect("a card stands on the page's seventh row");
                    assert!(app.slots[under].intent.is_some(), "{moves:?}");
                    let x = u32::from(app.slots[under].at.0 + 4) * 16;
                    assert!(app.slot_at(x, 2 * 32 - 1).is_none(), "{moves:?}");
                    assert!(app.target(x, 2 * 32 - 1).is_none(), "{moves:?}");
                    assert!(app.slot_at(x, 2 * 32 + 1).is_some(), "{moves:?}");
                    // It stays as the page goes on, with nothing sent for it.
                    let on = app.scroll_page(3).unwrap().unwrap();
                    assert!(
                        !text(&on).contains(&title),
                        "{moves:?}: nothing more is sent"
                    );
                    // Back at the page's top it goes; down again it is
                    // placed where a scroll places pictures, else sent.
                    let back = app.scroll_page(-8).unwrap().unwrap();
                    assert!(text(&back).contains(&title), "{moves:?}: it goes");
                    assert_eq!(app.kept_rows(app.page().offset), 0);
                    let again = app.scroll_page(1).unwrap().unwrap();
                    let placed = text(&again).contains(&format!("{at}\x1b_Ga=p"));
                    assert_eq!(placed, moves == super::Moves::Place, "{moves:?}");
                    assert!(text(&again).contains(&title), "{moves:?}");
                },
            );
        }
        // A short pane has no rows to spare: its heading scrolls away.
        with_app(
            &seven_cards(),
            (23, 83),
            &no_server(),
            &Screen::default(),
            |app| {
                app.draw_all("test").unwrap();
                assert_eq!(app.kept, None);
                let down = app.scroll_page(6).unwrap().unwrap();
                assert!(!text(&down).contains(&title));
            },
        );
    }

    // The half-window split a dashboard is opened in, 83 columns by 45 rows:
    // the demo's seven cards are all on its first screen, each whole over
    // the status line, which counts no card below and has no scroll to
    // offer.
    #[test]
    fn half_a_window_opens_on_the_whole_dashboard() {
        let tty = Screen::default();
        with_app(&seven_cards(), (45, 83), &no_server(), &tty, |app| {
            let screen = first_line(app, &tty);
            let cards = app.slots.iter().filter(|s| s.intent.is_some()).count();
            assert_eq!(cards, 7);
            let rows = super::scroll::page_rows(&app.slots);
            assert!(
                rows <= app.card_rows(),
                "the page is {rows} rows in a view of {}",
                app.card_rows()
            );
            for i in 0..app.slots.len() {
                let shown = app.shown(i).expect("every card is in view");
                assert_eq!(
                    (shown.skip, shown.rows),
                    (0, app.slots[i].cells.1),
                    "slot {i} is cut"
                );
            }
            assert_eq!((app.below(), ends_below(app)), (0, 0), "{screen}");
            assert_eq!(more(&screen), None, "{screen}");
            assert!(
                app.scroll_page(1).unwrap().is_none(),
                "a page that is whole on its screen has no scroll"
            );
        });
    }

    // ADR-204: the pane the split gave is laid out again as it is resized,
    // by the same app with no reopen: three tiles in a line in half a
    // window, the trend beside a chart once it is wide, one chart a line
    // when narrow, and a page a few rows too tall for its pane fitted.
    #[test]
    fn a_resize_sets_the_same_cards_on_the_new_sizes_grid() {
        fn lines(app: &App<'_>) -> Vec<Vec<(u16, u16)>> {
            let mut out: Vec<(u16, Vec<(u16, u16)>)> = Vec::new();
            for s in &app.slots {
                match out.last_mut() {
                    Some((top, line)) if *top == s.at.1 => line.push((s.at.0, s.cells.0)),
                    _ => out.push((s.at.1, vec![(s.at.0, s.cells.0)])),
                }
            }
            out.into_iter().map(|(_, line)| line).collect()
        }
        let tty = Screen::default();
        with_app(&seven_cards(), (45, 83), &no_server(), &tty, |app| {
            let resize = |app: &mut App<'_>, size: (u16, u16)| {
                app.size = size;
                app.resize().unwrap();
            };
            app.draw_all("test").unwrap();
            let forms = |app: &App<'_>| -> Vec<String> {
                app.slots.iter().map(|s| s.scene.form.clone()).collect()
            };
            let half = [
                vec![(2, 79)],
                vec![(2, 26), (29, 25), (55, 26)],
                vec![(2, 79)],
                vec![(2, 39), (42, 39)],
                vec![(2, 79)],
            ];
            assert_eq!(lines(app), half);
            let cards = forms(app);
            // Wide: twelve tracks, the trend on eight beside the bar chart.
            resize(app, (45, 124));
            assert_eq!(
                lines(app),
                [
                    vec![(2, 120)],
                    vec![(2, 39), (42, 40), (83, 39)],
                    vec![(2, 80), (83, 39)],
                    vec![(2, 60), (63, 59)],
                ]
            );
            assert_eq!(forms(app), cards, "the same cards in the same order");
            // Narrow: the scorecards two to a line at most, each other
            // card the pane's whole width.
            resize(app, (45, 60));
            let narrow = lines(app);
            assert_eq!(narrow[0], [(2, 56)]);
            assert_eq!(narrow[1].len(), 2, "{narrow:?}");
            assert_eq!(narrow[2..], vec![vec![(2, 56)]; 5], "{narrow:?}");
            assert_eq!(forms(app), cards);
            // And back: the first layout again.
            resize(app, (45, 83));
            assert_eq!(lines(app), half);
            // A pane with rows to spare shows the page whole; one four
            // rows short of it shortens the plots to fit, and scrolls
            // nowhere; one too short for its plots to make up leaves the
            // page as it was (ADR-221).
            resize(app, (200, 124));
            let whole = super::scroll::page_rows(&app.slots);
            resize(app, (whole - 4 + 1, 124));
            assert_eq!(super::scroll::page_rows(&app.slots), whole - 4);
            assert!(
                app.scroll_page(1).unwrap().is_none(),
                "a fitted page has no scroll"
            );
            assert_eq!(app.kept_rows(app.page().offset), 0);
            resize(app, (whole / 2, 124));
            assert_eq!(super::scroll::page_rows(&app.slots), whole);
            assert!(app.scroll_page(1).unwrap().is_some());
        });
    }

    // Another card shown while the page is off its top stands at its own
    // top, so the title kept over the page before is taken off with that
    // page's cards: left placed, it showed across the new heading.
    #[test]
    fn lab_a_card_shown_over_a_scrolled_page_takes_the_kept_title_off() {
        let title = format!("i={}", super::TITLE_ID);
        let gone = format!("\x1b_Ga=d,d=I,q=2,{title}\x1b\\");
        let mut other: serde_json::Value = serde_json::from_str(&seven_cards()).unwrap();
        other["dashboard"]["title"] = "Another dashboard".into();
        let other = other.to_string();
        let show = |app: &mut super::App<'_>, json: &str| {
            let content = super::content(json, &app.painter, app.fetch).unwrap();
            app.swap("d4e5f6", false, content, false).unwrap()
        };
        for moves in [super::Moves::Place, super::Moves::Recut] {
            for (what, json) in [("a lone chart", OTHER), ("a dashboard", other.as_str())] {
                with_app(
                    &seven_cards(),
                    (30, 83),
                    &no_server(),
                    &Screen::default(),
                    |app| {
                        app.moves = moves;
                        app.draw_all("test").unwrap();
                        let down = app.scroll_page(5).unwrap().unwrap();
                        assert!(
                            text(&down).contains(&title),
                            "{moves:?}: the title is shown"
                        );
                        assert!(app.kept_rows(app.page().offset) > 0, "{moves:?}");
                        let shown = text(&show(app, json));
                        assert_eq!(app.page().offset, 0, "{moves:?} {what}: at its top");
                        assert!(!shown.contains("a=d,d=A"), "{moves:?} {what}: no clear");
                        assert!(
                            shown.contains(&gone),
                            "{moves:?} {what}: nothing in the update takes the old title's \
                             picture off"
                        );
                        // Once, and after every new card is placed, as
                        // the old cards' own pictures go.
                        let placed = shown.rfind("\x1b_Ga=p").max(shown.rfind("\x1b_Ga=T"));
                        assert!(placed.is_some(), "{moves:?} {what}: a card is placed");
                        assert!(shown.find(&gone) > placed, "{moves:?} {what}");
                        assert_eq!(shown.matches(&title).count(), 1, "{moves:?} {what}");
                        // The new page keeps its own title, sent whole the
                        // first time it leaves its top; a lone chart has
                        // none.
                        let down = app.scroll_page(1).unwrap();
                        let down = down.as_ref().map(text).unwrap_or_default();
                        assert_eq!(
                            down.contains(&format!("\x1b_Ga=T,f=32,o=z,t=d,q=2,C=1,{title},")),
                            what == "a dashboard",
                            "{moves:?} {what}"
                        );
                        assert_eq!(app.kept.is_some(), what == "a dashboard");
                    },
                );
            }
            // At the page's top no title is on the view: nothing is sent
            // for it.
            with_app(
                &seven_cards(),
                (30, 83),
                &no_server(),
                &Screen::default(),
                |app| {
                    app.moves = moves;
                    app.draw_all("test").unwrap();
                    let shown = text(&show(app, &other));
                    assert!(!shown.contains(&title), "{moves:?}: no title was shown");
                },
            );
        }
    }

    // A card the engine lays out and cannot draw, shown over a scrolled
    // page, leaves the page's title kept on the view's first rows as it
    // was: the cards still show from under it, and it goes as the page
    // comes back to its top.
    #[test]
    fn a_card_that_cannot_be_drawn_leaves_the_kept_title_as_it_was() {
        let title = format!("i={}", super::TITLE_ID);
        let mut other: serde_json::Value = serde_json::from_str(&seven_cards()).unwrap();
        other["dashboard"]["title"] = "Another dashboard".into();
        let other = other.to_string();
        for moves in [super::Moves::Place, super::Moves::Recut] {
            for (what, json) in [("a lone chart", OTHER), ("a dashboard", other.as_str())] {
                with_app(
                    &seven_cards(),
                    (30, 83),
                    &no_server(),
                    &Screen::default(),
                    |app| {
                        app.moves = moves;
                        app.draw_all("test").unwrap();
                        assert!(app.scroll_page(5).unwrap().is_some(), "{moves:?}");
                        let kept = (app.kept.clone(), app.kept_sent);
                        let rows = app.kept_rows(app.page().offset);
                        assert!(rows > 0, "{moves:?}");
                        let scale = app.look.scale;
                        // A scale a card is laid out at and the engine
                        // draws none at.
                        app.look.scale = 0.25;
                        let content = super::content(json, &app.painter, app.fetch).unwrap();
                        assert!(
                            app.swap("d4e5f6", false, content, false).is_err(),
                            "{moves:?} {what}"
                        );
                        app.look.scale = scale;
                        assert_eq!((app.kept.clone(), app.kept_sent), kept, "{moves:?} {what}");
                        assert_eq!(app.kept_rows(app.page().offset), rows, "{moves:?} {what}");
                        for i in 0..app.slots.len() {
                            if let Some(s) = app.shown(i) {
                                assert!(s.row >= rows, "{moves:?} {what}: card {i} at {s:?}");
                            }
                        }
                        let offset = isize::try_from(app.page().offset).unwrap();
                        let up = app.scroll_page(-offset).unwrap().unwrap();
                        assert!(
                            text(&up).contains(&title),
                            "{moves:?} {what}: the title is taken off"
                        );
                        assert_eq!(app.kept_rows(app.page().offset), 0, "{moves:?} {what}");
                    },
                );
            }
        }
    }

    // The kept title is the heading's own, one line of it at the heading's
    // left edge, in the middle of its rows; a long one is cut with an
    // ellipsis and never wraps.
    #[test]
    fn the_kept_title_is_the_headings_first_line_in_the_middle_of_its_rows() {
        with_app(
            &seven_cards(),
            (30, 83),
            &no_server(),
            &Screen::default(),
            |app| {
                let kept = app.kept.clone().unwrap();
                let line = |scene: &super::Scene| {
                    scene
                        .part(tiles_engine::scene::Part::Title)
                        .find_map(|i| match &i.shape {
                            tiles_engine::scene::Shape::Text {
                                text, x, y, style, ..
                            } => Some((text.clone(), *x, *y, *style)),
                            _ => None,
                        })
                        .unwrap()
                };
                let (own, kept_line) = (line(&app.slots[0].scene), line(&kept.scene));
                assert_eq!(kept_line.0, own.0);
                assert_eq!((kept_line.1, kept_line.3), (own.1, own.3));
                // The heading's title stands under one row of air, 16 px;
                // the kept one's 20 px line has 6 px over it and 6 under
                // in its two rows.
                assert!((app.look.cell_height_css() - 16.0).abs() < 0.01);
                assert!(
                    (kept_line.2 - (own.2 - 16.0 + 6.0)).abs() < 0.01,
                    "{kept_line:?} {own:?}"
                );
                assert!((kept.scene.height - 32.0).abs() < 0.01);
                assert_eq!(kept.scene.width, app.slots[0].scene.width);
                assert_eq!(kept.scene.items.len(), 1);
            },
        );
        let mut long: serde_json::Value = serde_json::from_str(&seven_cards()).unwrap();
        long["dashboard"]["title"] =
            "Acme Cloud in the fourth quarter of 2026, every plan and every region, week by week"
                .into();
        let json = long.to_string();
        with_app(&json, (30, 83), &no_server(), &Screen::default(), |app| {
            let kept = app.kept.clone().unwrap();
            let texts: Vec<_> = kept
                .scene
                .items
                .iter()
                .filter_map(|i| match &i.shape {
                    tiles_engine::scene::Shape::Text { text, x, style, .. } => {
                        Some((text.clone(), x + app.engine().text_width(text, *style)))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(texts.len(), 1, "{texts:?}");
            assert!(texts[0].0.ends_with('…'), "{texts:?}");
            assert!(texts[0].1 <= kept.scene.width, "{texts:?}");
            assert_eq!(kept.rows, 2);
        });
    }

    /// A column card of Lumen Coffee's orders by month, from Omni.
    const BY_MONTH: &str = r#"{"v":1,"form":"column","title":"July was the busiest month",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.created_at[month]","y":"orders.count"},"highlight":["2026-07-01"],
        "data":{"omni":{"topic":"orders","fields":["orders.created_at[month]","orders.count"],
        "sorts":[{"field":"orders.created_at[month]","desc":false}],"limit":6}}}"#;

    // Tests that hold the drawing library's lock on purpose and time how
    // soon they can take it run one at a time, so neither waits out the other.
    static HOLDS_DRAWS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    // ADR-073: the thread that fetches another card's rows is in the drawing
    // library again once it has them, and a pane that ends took the lock on
    // it for good. The Omni here answers, as the one of the pane's own tests
    // (`tests/pane.rs`) never does.
    #[test]
    fn a_thread_whose_rows_arrive_as_the_pane_ends_goes_no_further_with_them() {
        use std::sync::TryLockError;
        use std::sync::mpsc::{RecvTimeoutError, channel};
        use tiles_mcp::card::Fetched;
        use tiles_omni::replay::{ReplayServer, recorded};

        const SOON: Duration = Duration::from_secs(30);
        let _alone = HOLDS_DRAWS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let server = ReplayServer::start("replay-key", recorded());
        let config = server.config();
        let (asks, asked) = channel();
        let (answer, answered) = channel();
        let (here, arrived) = channel();
        let (reads, read) = channel();
        std::thread::spawn(move || {
            let client = tiles_omni::OmniClient::new(config);
            let ask = |query: Query<'_>| {
                asks.send(()).unwrap();
                answered.recv_timeout(SOON).unwrap();
                let rows = match query {
                    Query::Omni(source) => client
                        .query(source)
                        .map(Fetched::omni)
                        .map_err(|e| e.to_string()),
                    Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
                };
                here.send(rows.is_ok()).unwrap();
                rows
            };
            let call = super::read_held(BY_MONTH, &ask).map_err(|fail| fail.why);
            let _ = reads.send(call.map(|call| call.intents.len()));
        });
        asked.recv_timeout(SOON).expect("the thread asks for rows");
        // A thread that waits for rows keeps the lock from no pane that ends.
        let waited = Instant::now();
        let ending = loop {
            match super::DRAWS.try_lock() {
                Ok(held) => break held,
                Err(TryLockError::Poisoned(held)) => break held.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    assert!(
                        waited.elapsed() < Duration::from_secs(10),
                        "held while rows are asked for"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        };
        answer.send(()).unwrap();
        assert_eq!(arrived.recv_timeout(SOON), Ok(true));
        assert_eq!(
            read.recv_timeout(Duration::from_millis(300)),
            Err(RecvTimeoutError::Timeout),
            "read with its rows while the pane ends"
        );
        // Not a pane that ends after all: the rows are read.
        drop(ending);
        assert_eq!(read.recv_timeout(SOON), Ok(Ok(1)));
    }

    // ADR-065: a drill goes through the same source seam as the card, to
    // the replay server, which answers only the recorded requests.
    #[test]
    fn a_drill_asks_omni_for_the_next_timeframe_and_keeps_only_its_month() {
        use super::plan_drill;
        use super::state::{Drilled, State};
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let forms = painter.engine().forms();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        assert_eq!(call.requests.len(), 1);
        assert!(call.requests[0].omni().is_some());
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let august = months
            .table
            .rows
            .iter()
            .position(|r| r[x].label() == "2026-08-01")
            .unwrap();

        let state = State::default();
        let (request, within, title) = plan_drill(&call, &call.intents, &state, 0, august).unwrap();
        assert_eq!(title, "July was the busiest month");
        assert_eq!(
            within,
            [(
                "orders.created_at[month]".to_string(),
                "2026-08-01".to_string()
            )]
        );
        // The status line names the timeframe, never the month: a label
        // from the card's rows, which its subtitle draws as pixels.
        let (wait, note) = super::drill_words(&title, &request);
        assert_eq!(
            wait,
            "July was the busiest month: asking Omni for the period by week…"
        );
        assert_eq!(note, "July was the busiest month: the period by week");
        let weeks = drilled(&fetch, &painter, &request, &within).unwrap();
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
        let w = weeks.column("x").unwrap();
        let labels: Vec<String> = weeks.table.rows.iter().map(|r| r[w].label()).collect();
        assert_eq!(
            labels,
            [
                "2026-07-27",
                "2026-08-03",
                "2026-08-10",
                "2026-08-17",
                "2026-08-24"
            ],
            "August's weeks only, the one July shares included"
        );
        assert_eq!(weeks.subtitle.as_deref(), Some("2026-08-01 by week"));
        assert!(
            weeks.highlight.is_empty(),
            "July is not among August's weeks"
        );

        // The drilled card is what the state draws, and a second drill
        // starts from its request.
        let mut state = state;
        state.drills.entry(0).or_default().push(Drilled {
            request,
            within: within[0].clone(),
            intent: weeks.clone(),
        });
        assert_eq!(
            state.apply(&call.intents, forms),
            std::slice::from_ref(&weeks)
        );
        let (deeper, within, _) = plan_drill(&call, &[weeks], &state, 0, 1).unwrap();
        assert_eq!(deeper.fields["x"], "orders.created_at[date]");
        assert_eq!(within.len(), 2);
        assert_eq!(within[1].1, "2026-08-03");
    }

    /// What a pane with no other card to show loads for any id.
    fn no_card(_: &str) -> Result<Saved, Not> {
        Err(Not {
            why: "no card".into(),
            elsewhere: false,
        })
    }

    // ADR-013: the pane's own answer to the server holds a fetched card's
    // labels only for an origin the server says the user opted in to.
    #[test]
    fn the_pane_answers_with_fetched_labels_only_when_asked_for_their_origin() {
        use super::board;
        use super::link::{Guest, Host};
        use super::wire::{Ask, Say};
        use tiles_mcp::card::Fetched;
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        let state = State {
            focus: board::pick(&call.intents, 0, 1, painter.engine().forms()),
            ..State::default()
        };
        let label = state.focus.as_ref().unwrap().value.clone();
        let mut host = Host::new().unwrap();
        let guest = Guest::open(&host.address(), "a1b2c3").unwrap();
        let link = std::cell::RefCell::new(Some(guest));
        let mut app = App {
            fetch: &fetch,
            content: Content::Dashboard {
                shown: call.intents.clone(),
                call,
                state,
                page: super::Page::default(),
            },
            painter,
            look: Look::default(),
            terminal: Terminal::Unknown,
            cell: (16, 32),
            size: (24, 80),
            pixels: false,
            moves: super::Moves::of(Terminal::Unknown),
            sizes: Vec::new(),
            slots: Vec::new(),
            narrow: None,
            kept: None,
            kept_sent: None,
            ids: Vec::new(),
            lost: Vec::new(),
            overlay: None,
            help: false,
            pointer: None,
            astray: false,
            offered: Cell::default(),
            note: None,
            focus: None,
            arrived: false,
            pressed: false,
            keeps_presses: false,
            card: "a1b2c3".into(),
            before: None,
            loading: None,
            drilling: None,
            opening: false,
            leaving: false,
            fence: None,
            answers_due: 0,
            tty: &Screen::default(),
            load: &no_card,
            rows: &super::no_rows,
            watch: &super::unwatched,
            clock: &super::at_914,
            by_agent: false,
            quotes_rows: &Cell::new(false),
            omni: &RefCell::new(None),
            order: super::wire::Order::default(),
            agent: &link,
            keeps: super::saved::Keep::new(String::new(), None, None, std::path::PathBuf::new()),
            trace: std::sync::Arc::new(Trace::open(None, Instant::now()).unwrap()),
            update: 0,
        };
        for (n, shared, shown) in [
            (1, vec![], false),
            (2, vec!["BigQuery".to_string()], false),
            (3, vec!["Omni".to_string()], true),
        ] {
            assert!(host.ask(&Ask::State { n, shared }));
            assert!(matches!(app.answer(), super::Asked::Nothing));
            let report = host
                .listen(Duration::from_secs(5))
                .into_iter()
                .find_map(|say| match say {
                    Say::State { n: to, report, .. } if to == n => Some(report),
                    _ => None,
                })
                .unwrap();
            let said = format!("{report:?}");
            assert!(said.contains("orders.created_at[month]"), "{said}");
            assert_eq!(said.contains(&label), shown, "{said}");
        }
    }

    #[test]
    fn a_drill_after_a_click_draws_the_drilled_period_and_a_refusal_keeps_the_level() {
        use super::board;
        use super::state::{Drilled, State};
        use super::{plan_drill, redrill};
        use tiles_intent::Intent;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Look, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let forms = painter.engine().forms();
        let look = Look::default();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let august = months
            .table
            .rows
            .iter()
            .position(|r| r[x].label() == "2026-08-01")
            .unwrap();

        let clicked = State {
            focus: board::pick(&call.intents, 0, august, forms),
            ..State::default()
        };
        let shown = clicked.apply(&call.intents, forms);
        assert_eq!(shown[0].highlight, ["2026-08-01"]);
        let (request, mut within, _) = plan_drill(&call, &shown, &clicked, 0, august).unwrap();
        let weeks = drilled(&fetch, &painter, &request, &within).unwrap();
        let mut next = clicked.clone();
        next.drills.entry(0).or_default().push(Drilled {
            request,
            within: within.pop().unwrap(),
            intent: weeks.clone(),
        });

        let draws = |i: &Intent| {
            let mut all = call.intents.clone();
            all[0] = i.clone();
            call.lay_out(&all, &painter, &look).is_ok()
        };
        // Even before the selection is dropped, the month never reaches the
        // drilled card's highlight: its weeks still hold the month column,
        // but its form does not highlight by the month.
        let kept = next.apply(&call.intents, forms);
        assert_eq!(kept[0].highlight, Vec::<String>::new());
        assert!(
            draws(&kept[0]),
            "the drilled card draws with the click kept"
        );
        let deeper = redrill(&call, &clicked, next.clone(), 0, forms, draws).unwrap();
        assert_eq!(deeper.focus, None, "the drilled period is the whole card");
        assert_eq!(deeper.drills[&0].len(), 1);
        assert_eq!(
            deeper.apply(&call.intents, forms),
            std::slice::from_ref(&weeks)
        );

        let mut undrilled = State {
            focus: board::pick(&deeper.apply(&call.intents, forms), 0, 1, forms),
            ..deeper
        };
        assert!(undrilled.focus.is_some());
        let picked = undrilled.clone();
        undrilled.drills.clear();
        let up = redrill(&call, &picked, undrilled, 0, forms, draws).unwrap();
        assert_eq!(up, State::default(), "going up drops the week picked");

        let mut refused = next;
        refused.drills.get_mut(&0).unwrap()[0].intent.highlight = vec!["1999-01-01".into()];
        let err = redrill(&call, &clicked, refused, 0, forms, draws).unwrap_err();
        assert!(err.contains("cannot be drawn at that period"), "{err}");
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
    }

    /// The pane draws a bill's bridge, its closing row last and no
    /// `total`, with that row as the total: never a Total of twice its
    /// value, and says on its status line that it read the row so
    /// (ADR-135).
    #[test]
    fn the_pane_draws_a_closing_row_sent_without_total_once() {
        use tiles_engine::scene::Part;
        use tiles_mcp::card::{EnginePainter, Look};

        let rows: Vec<serde_json::Value> = [
            ("Last month", 120_000),
            ("Compute", 41_000),
            ("Storage", 9_000),
            ("Reserved instances", -12_000),
            ("Egress", -5_000),
            ("This month", 153_000),
        ]
        .iter()
        .map(|(s, v)| serde_json::json!({ "service": s, "usd": v }))
        .collect();
        let mut json = serde_json::json!({
            "v": 1, "form": "waterfall", "title": "The bill rose to $153,000",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "service", "y": "usd" }, "unit": "usd",
            "data": { "rows": rows }
        });
        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let content = super::content(&json.to_string(), &painter, &refuse).unwrap();
        // The sentence ADR-135 gives for a closing total read from the rows.
        assert_eq!(
            super::read_note(&content, &painter).as_deref(),
            Some(
                "Tiles drew the last row as the closing total, since the rows before it add \
                 up to it; if it is one more step, send the chart again with total false."
            )
        );
        // A closing row the call names, or `false`, is read from nothing.
        for total in [serde_json::json!("This month"), serde_json::json!(false)] {
            json["total"] = total;
            let named = super::content(&json.to_string(), &painter, &refuse).unwrap();
            assert_eq!(super::read_note(&named, &painter), None);
        }
        let super::Content::Dashboard { call, shown, .. } = content else {
            panic!("a chart call is a dashboard of one card")
        };
        let (laid, _) = call
            .lay_out_pane(&shown, &painter, &Look::default(), None)
            .unwrap();
        let values: Vec<&str> = laid
            .cards
            .iter()
            .flat_map(|c| c.scene.part(Part::Value))
            .filter_map(|i| i.text())
            .collect();
        assert!(!values.iter().any(|v| v.contains("306,000")), "{values:?}");
        assert_eq!(values.last(), Some(&"$153,000"), "{values:?}");
    }

    // ADR-198: a dashboard saved with a series hidden and a value
    // focused reads back through the pane's own reader to the same cards,
    // picked the same way.
    #[test]
    fn a_saved_dashboard_reopens_to_the_same_cards() {
        use std::collections::{BTreeMap, BTreeSet};

        use super::board::Selection;
        use super::state::State;
        use super::{Content, Opened, content, open_input, restore, saved};
        use tiles_mcp::card::EnginePainter;

        let here = std::path::Path::new(".");

        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        );
        let Opened {
            json, doc: opened, ..
        } = open_input(fixture, false, here).unwrap();
        assert!(opened.is_none(), "a chart call is no saved dashboard");
        let Content::Dashboard { call, .. } = content(&json, &painter, &refuse).unwrap() else {
            panic!("a dashboard")
        };
        let picked = State {
            focus: Some(Selection {
                card: 4,
                column: "region".into(),
                value: "France".into(),
            }),
            hidden: BTreeMap::from([(6, BTreeSet::from(["Card".to_string()]))]),
            ..State::default()
        };
        let dir = std::env::temp_dir().join(format!("tiles-pane-reopen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("board.json");
        let none = super::own::Own::default();
        let mut saving =
            saved::Saving::start(&file, &json, None, &State::default(), &none).unwrap();
        saving.write(&picked).unwrap();

        // The agent's pane shows a card its session drew, never a file.
        assert!(
            open_input(file.to_str().unwrap(), true, here)
                .unwrap()
                .doc
                .is_none()
        );
        let Opened {
            json: again,
            doc: opened,
            ..
        } = open_input(file.to_str().unwrap(), false, here).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let doc = opened.unwrap();
        let mut reopened = content(&again, &painter, &refuse).unwrap();
        assert_eq!(restore(&mut reopened, &doc, &painter), None);
        let Content::Dashboard {
            call: back,
            state,
            shown,
            ..
        } = reopened
        else {
            panic!("a dashboard")
        };
        assert_eq!(back.intents, call.intents, "the same cards");
        assert_eq!(back.heading, call.heading);
        assert_eq!(state, picked);
        assert_eq!(shown, picked.apply(&call.intents, painter.engine().forms()));
    }

    // ADR-027 and ADR-198: a dashboard of an Omni card saved with a month
    // focused keeps the card's query and none of the rows Omni sent, not
    // even the label clicked.
    // ADR-198: a dashboard file Tiles did not save on this machine sends
    // no query before a yes: not while the question stands, not after a
    // no, and not where there is no terminal to ask on. A file saved here
    // opens without the question, until a byte of it changes.
    #[test]
    fn an_unknown_file_sends_no_query_before_yes() {
        use super::own::Own;
        use super::saved::Saving;
        use super::state::State;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let dir = scratch("ask-first");
        let own = Own::at(Some(dir.join("state").join("saved-dashboards")));
        let open = |input: &std::path::Path| {
            super::open_input(input.to_str().unwrap(), false, &dir).unwrap()
        };

        // Saved elsewhere: nothing on this machine notes it.
        let theirs = dir.join("theirs.tiles");
        drop(Saving::start(&theirs, BY_MONTH, None, &State::default(), &Own::default()).unwrap());
        let opened = open(&theirs);
        let mut asked = 0;
        let mut no = |question: &str| {
            asked += 1;
            assert!(
                server.seen().is_empty(),
                "asked Omni while asking the person"
            );
            assert!(
                question.contains("theirs.tiles was not saved by Tiles on this machine"),
                "{question}"
            );
            assert!(
                question.contains(
                    "card 1, July was the busiest month: Omni topic orders; fields \
                     orders.created_at[month], orders.count; sorted by \
                     orders.created_at[month]; at most 6 rows"
                ),
                "{question}"
            );
            Some("n".to_string())
        };
        assert_eq!(opened.admitted(&own, Some(&mut no)), Ok(false));
        assert_eq!(asked, 1);
        // By its name it is the same file, and with no terminal it is refused.
        let by_name = super::open_input("theirs", false, &dir).unwrap();
        assert!(by_name.admitted(&own, None).is_err());
        assert!(server.seen().is_empty(), "{:?}", server.seen());

        // Yes: only then are its rows asked for.
        let mut yes = |_: &str| Some("y".to_string());
        assert_eq!(opened.admitted(&own, Some(&mut yes)), Ok(true));
        assert!(
            server.seen().is_empty(),
            "the answer itself asks Omni nothing"
        );
        Call::read(&opened.json, &painter, &fetch).unwrap();
        assert_ne!(server.seen().len(), 0, "then Omni is asked");

        // Saved here: opens without the question, by path and by name.
        let mine = dir.join("mine.tiles");
        drop(Saving::start(&mine, BY_MONTH, None, &State::default(), &own).unwrap());
        let mut never = |_: &str| -> Option<String> { panic!("asked about a file saved here") };
        assert_eq!(open(&mine).admitted(&own, Some(&mut never)), Ok(true));
        assert_eq!(open(&mine).admitted(&own, None), Ok(true));
        let by_name = super::open_input("mine", false, &dir).unwrap();
        assert_eq!(by_name.admitted(&own, None), Ok(true));
        // One byte of it changed: asked about again, as a file that changed.
        let text = std::fs::read_to_string(&mine).unwrap();
        let edited = text.replacen("\"limit\": 6", "\"limit\": 5", 1);
        assert_ne!(edited, text);
        std::fs::write(&mine, edited).unwrap();
        let mut changed = |question: &str| {
            assert!(
                question.starts_with("tiles pane: mine.tiles was changed after Tiles saved it"),
                "{question}"
            );
            assert!(question.contains("at most 5 rows"), "{question}");
            None
        };
        assert_eq!(open(&mine).admitted(&own, Some(&mut changed)), Ok(false));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: a chart call file sends no query before a yes either, at
    // every open, with the agent's flag or without; a card read by its id,
    // and a file that asks no source for anything, open without the
    // question.
    #[test]
    fn a_chart_call_file_sends_no_query_before_yes() {
        use super::own::Own;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let dir = scratch("ask-call");
        let own = Own::at(Some(dir.join("state").join("saved-dashboards")));
        let open = |input: &std::path::Path| {
            super::open_input(input.to_str().unwrap(), false, &dir).unwrap()
        };
        let mut yes = |_: &str| Some("y".to_string());

        let call = dir.join("call.json");
        std::fs::write(&call, BY_MONTH).unwrap();
        let before = server.seen().len();
        for opened in [
            open(&call),
            super::open_input(call.to_str().unwrap(), true, &dir).unwrap(),
        ] {
            let mut asked = 0;
            let mut no = |question: &str| {
                asked += 1;
                assert_eq!(server.seen().len(), before, "asked Omni while asking");
                assert!(
                    question.starts_with(
                        "tiles pane: call.json is a chart call, and Tiles cannot tell who \
                         wrote it.\nOpening it asks for these rows with your own Omni or \
                         warehouse login, not with the login of whoever wrote it:\n"
                    ),
                    "{question}"
                );
                assert!(!question.contains("saved"), "{question}");
                assert!(
                    question.contains(
                        "card 1, July was the busiest month: Omni topic orders; fields \
                         orders.created_at[month], orders.count; sorted by \
                         orders.created_at[month]; at most 6 rows"
                    ),
                    "{question}"
                );
                Some("no".to_string())
            };
            assert_eq!(opened.admitted(&own, Some(&mut no)), Ok(false));
            assert_eq!(asked, 1);
            let refused = opened.admitted(&own, None).unwrap_err();
            assert!(
                refused.starts_with(
                    "call.json is a chart call, and opening it runs 1 query with your login"
                ),
                "{refused}"
            );
            assert_eq!(server.seen().len(), before, "{:?}", server.seen());
            // A yes is not kept: the next open asks again.
            assert_eq!(opened.admitted(&own, Some(&mut yes)), Ok(true));
            assert_eq!(server.seen().len(), before);
        }
        Call::read(&open(&call).json, &painter, &fetch).unwrap();
        assert!(server.seen().len() > before, "then Omni is asked");

        // A card read by its id is what the person's own session drew.
        let mut never = |_: &str| -> Option<String> { panic!("asked about a card") };
        let card = super::Opened::card(BY_MONTH.into());
        assert_eq!(card.admitted(&own, Some(&mut never)), Ok(true));
        assert_eq!(card.admitted(&own, None), Ok(true));

        // A chart call file whose rows are all in it, or in a data file
        // on this machine, asks no source for anything.
        let typed = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        );
        let typed = super::open_input(typed, false, &dir).unwrap();
        assert_eq!(typed.admitted(&own, Some(&mut never)), Ok(true));
        assert_eq!(typed.admitted(&own, None), Ok(true));
        let local = dir.join("local.json");
        let by_file = BY_MONTH.replacen(
            r#"{"omni":{"topic":"orders","fields":["orders.created_at[month]","orders.count"],
        "sorts":[{"field":"orders.created_at[month]","desc":false}],"limit":6}}"#,
            r#"{"file":{"path":"orders.csv"}}"#,
            1,
        );
        assert_ne!(by_file, BY_MONTH);
        assert!(
            tiles_mcp::card::call_asks(&by_file).is_ok(),
            "the chart tool reads it"
        );
        std::fs::write(&local, by_file).unwrap();
        assert_eq!(open(&local).admitted(&own, None), Ok(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-220 with ADR-198: a call file refused for the rows it holds asks
    // no source, so nothing is asked about it first, with a terminal or
    // with none; the same call with rows that read is asked about.
    #[test]
    fn a_refused_call_file_is_not_asked_about() {
        use super::own::Own;
        use tiles_mcp::card::Pending;

        let dir = scratch("ask-refused");
        let own = Own::at(Some(dir.join("state").join("saved-dashboards")));
        let beside = |x: &str| {
            let rows = format!(
                r#"{{"dashboard":{{"title":"Orders"}},"row":[{{"form":"column",
                "title":"Orders by day","claim":{{"kind":"rank","tone":"neutral"}},
                "fields":{{"x":"{x}","y":"orders"}},
                "data":{{"rows":[{{"day":"Mon","orders":3}},{{"day":"Tue","orders":5}}]}}}}],"v":1,"#
            );
            BY_MONTH.replacen(r#"{"v":1,"#, &rows, 1)
        };
        let open = |name: &str, json: &str| {
            let file = dir.join(name);
            std::fs::write(&file, json).unwrap();
            super::open_input(file.to_str().unwrap(), false, &dir).unwrap()
        };
        let mut never = |_: &str| -> Option<String> { panic!("asked about a refused call") };
        let refused = open("refused.json", &beside("city"));
        assert!(Pending::read(&refused.json).is_err());
        assert_eq!(refused.admitted(&own, Some(&mut never)), Ok(true));
        assert_eq!(refused.admitted(&own, None), Ok(true));
        let mut asked = 0;
        let mut no = |_: &str| {
            asked += 1;
            Some("n".to_string())
        };
        let read = open("read.json", &beside("day"));
        assert!(Pending::read(&read.json).is_ok());
        assert_eq!(read.admitted(&own, Some(&mut no)), Ok(false));
        assert_eq!(asked, 1);
        assert!(read.admitted(&own, None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_file_holds_no_fetched_row() {
        use super::board;
        use super::saved;
        use super::state::State;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let labels: Vec<String> = months.table.rows.iter().map(|r| r[x].label()).collect();
        let august = labels.iter().position(|l| l == "2026-08-01").unwrap();
        let picked = State {
            focus: board::pick(&call.intents, 0, august, painter.engine().forms()),
            ..State::default()
        };
        assert!(picked.focus.is_some());

        let dir = std::env::temp_dir().join(format!("tiles-pane-no-rows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("board.json");
        let none = super::own::Own::default();
        let mut saving = saved::Saving::start(&file, BY_MONTH, None, &picked, &none).unwrap();
        saving.write(&picked).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
        assert!(text.contains("\"topic\": \"orders\""), "{text}");
        // Its one title is over rows asked for again, so the day dates it,
        // and the pane says so when the file opens.
        let doc = tiles_intent::document::Document::read(&text).unwrap();
        let day = doc.saved.clone().expect("the day it was saved");
        assert_eq!(
            super::first_dated(&doc),
            Some(format!(
                "1 title says what its rows showed on {day}; the rows are asked for again now."
            ))
        );
        // Every label Omni sent but the one the call itself names.
        for label in labels.iter().filter(|l| !BY_MONTH.contains(l.as_str())) {
            assert!(!text.contains(label.as_str()), "{label} in {text}");
        }
        assert!(!text.contains("\"view\""), "{text}");
        assert!(!text.contains("replay-key"), "{text}");
        assert!(!text.contains("127.0.0.1"), "{text}");
    }

    /// A scratch folder for a test's named dashboards.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn keys(text: &str) -> Vec<Event> {
        text.chars().map(|c| Event::Key(Key::Char(c))).collect()
    }

    // ADR-198: `w` asks on the status line for a name, the keys typed spell
    // it, `q` among them, and Enter writes the dashboard under it in the
    // working folder with what is focused; Escape saves nothing.
    #[test]
    fn w_asks_for_a_name_and_enter_saves_the_dashboard_under_it() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = scratch("w-key");
        let tty = Screen {
            folder: dir.clone(),
            ..Screen::default()
        };
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            assert!(line(app).contains(" w  save"), "{}", line(app));
            let (x, y) = mark(app);
            app.handle(&[press(x, y)]).unwrap();
            assert_eq!(focus(app).as_deref(), Some("Mon"));

            // Escape leaves it unsaved, and the keys act again.
            app.handle(&keys("w")).unwrap();
            assert!(line(app).contains("save as \u{258f}"), "{}", line(app));
            assert!(
                line(app).contains(" enter  save   esc  cancel"),
                "{}",
                line(app)
            );
            app.handle(&keys("draft")).unwrap();
            assert!(app.handle(&[Event::Key(Key::Escape)]).unwrap());
            assert!(!line(app).contains("save as"), "{}", line(app));
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);

            // A name with `q`, `r` and `s` in it: none of them acts.
            app.handle(&keys("w")).unwrap();
            assert!(app.handle(&keys("qrs-1x")).unwrap(), "q is a letter here");
            assert!(app.handle(&[Event::Key(Key::Backspace)]).unwrap());
            assert!(line(app).contains("save as qrs-1\u{258f}"), "{}", line(app));
            assert_eq!(focus(app).as_deref(), Some("Mon"), "r reset nothing");
            // What a name cannot hold is said, and is not in it.
            app.handle(&keys("/")).unwrap();
            assert!(
                line(app).contains("qrs-1\u{258f}   a name is letters"),
                "{}",
                line(app)
            );
            app.handle(&[Event::Key(Key::Enter)]).unwrap();
            let said = line(app);
            assert!(
                said.contains("saved as qrs-1; open it again with tiles pane qrs-1"),
                "{said}"
            );
            assert!(!said.contains("save as"), "{said}");
        });
        let file = dir.join("qrs-1.tiles");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{mode:o}");
        let text = std::fs::read_to_string(&file).unwrap();
        let doc = tiles_intent::document::Document::read(&text).unwrap();
        assert_eq!(
            doc.placed_view().focus,
            Some((0, "day".into(), "Mon".into())),
            "{text}"
        );

        // It opens again by its name, for a person and never for the agent.
        let opened = super::open_input("qrs-1", false, &dir).unwrap();
        assert_eq!(opened.doc, Some(doc));
        assert_eq!(opened.name.as_deref(), Some("qrs-1"));
        assert!(super::open_input("qrs-1", true, &dir).is_err());
        let missing = super::open_input("monday", false, &dir).unwrap_err();
        assert!(
            missing.starts_with("cannot open monday: it is no file, and no dashboard is saved as"),
            "{missing}"
        );
        // A name that is also a card id is the dashboard saved under it.
        std::fs::copy(&file, dir.join("a1b2c3.tiles")).unwrap();
        assert!(
            super::open_input("a1b2c3", false, &dir)
                .unwrap()
                .doc
                .is_some()
        );
        // A folder of the same name does not hide the dashboard saved
        // under it: `src` is a folder where the tests run.
        assert!(std::path::Path::new("src").is_dir());
        std::fs::copy(&file, dir.join("src.tiles")).unwrap();
        let opened = super::open_input("src", false, &dir).unwrap();
        assert!(opened.doc.is_some());
        assert_eq!(opened.name.as_deref(), Some("src"));
        // A name that is only a folder is refused in one line.
        let refused = super::open_input("tests", false, &dir).unwrap_err();
        assert!(
            refused.starts_with("cannot open tests: it is no file, and no dashboard is saved as"),
            "{refused}"
        );
        // A file under a name that is no saved dashboard is refused.
        std::fs::write(dir.join("notes.tiles"), BARS).unwrap();
        let refused = super::open_input("notes", false, &dir).unwrap_err();
        assert_eq!(
            refused,
            "notes.tiles is not a dashboard Tiles saved: kind: is missing; open a file Tiles \
             saved with tiles pane --save"
        );
        // One cut short says where it stops being JSON, and none of its text.
        let whole = std::fs::read_to_string(&file).unwrap();
        std::fs::write(dir.join("cut.tiles"), &whole[..300]).unwrap();
        let refused = super::open_input("cut", false, &dir).unwrap_err();
        assert!(
            refused.starts_with(
                "cut.tiles is not a dashboard Tiles saved: arguments: is not JSON (line "
            ),
            "{refused}"
        );
        assert!(!refused.contains("tiles-dashboard"), "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pasted(text: &str) -> Event {
        Event::Paste(Paste {
            bytes: text.as_bytes().to_vec(),
            cut: false,
        })
    }

    // ADR-198 and ADR-210: pasted text is never keys, so a line end and a
    // `q` in it save and close nothing, and text a name cannot hold is
    // refused whole, with none of it in the name; and the cards of another
    // call end the prompt, which was for the cards before.
    #[test]
    fn a_paste_into_the_name_is_text_and_another_card_ends_the_prompt() {
        let dir = scratch("w-paste");
        let tty = Screen {
            folder: dir.clone(),
            ..Screen::default()
        };
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&keys("w")).unwrap();
            assert!(app.handle(&[pasted("week 1\rq")]).unwrap());
            assert!(
                line(app).contains("save as \u{258f}   a name is letters"),
                "{}",
                line(app)
            );
            assert_eq!(
                std::fs::read_dir(&dir).unwrap().count(),
                0,
                "nothing is saved"
            );

            assert!(app.show(1, "d4e5f6", &mut Parser::new()).unwrap());
            assert!(!line(app).contains("save as"), "{}", line(app));
            // A `w` on its way as the card changed saves neither card.
            app.handle(&keys("w")).unwrap();
            assert!(line(app).contains("do that again"), "{}", line(app));
            // What `w` saves now is the card on screen.
            app.handle(&[Event::DeviceAttributes]).unwrap();
            app.handle(&keys("wweeks")).unwrap();
            app.handle(&[Event::Key(Key::Enter)]).unwrap();
        });
        let text = std::fs::read_to_string(dir.join("weeks.tiles")).unwrap();
        assert!(text.contains("Orders by week"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: pasted text takes the place of the name `w` offers while no
    // key or paste has changed it, as text typed over a selected name does,
    // and goes after the name once one has. Another dashboard saved under
    // the pasted name still waits for a second Enter.
    #[test]
    fn a_paste_takes_the_place_of_an_offered_name_nothing_has_changed() {
        let dir = scratch("w-paste-offered");
        let tty = Screen {
            folder: dir.clone(),
            ..Screen::default()
        };
        // Another dashboard is saved here as weekly.
        let mut other = super::saved::Keep::new(OTHER.into(), None, None, dir.clone());
        other.ask().unwrap();
        assert!("weekly".chars().all(|c| other.push(c)));
        other.save(&State::default()).unwrap();
        let theirs = std::fs::read_to_string(dir.join("weekly.tiles")).unwrap();

        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let name = |app: &App<'_>| app.keeps.typing().map(str::to_string);
            app.handle(&keys("wmonday")).unwrap();
            app.handle(&[Event::Key(Key::Enter)]).unwrap();
            assert!(line(app).contains("saved as monday"), "{}", line(app));

            // A key changed the offered name: the paste goes after it.
            app.handle(&keys("w")).unwrap();
            assert_eq!(name(app).as_deref(), Some("monday"), "offered");
            app.handle(&[Event::Key(Key::Backspace), pasted("y2")])
                .unwrap();
            assert_eq!(name(app).as_deref(), Some("monday2"));
            app.handle(&[Event::Key(Key::Escape)]).unwrap();

            // Nothing changed it: the paste takes its place, a line end at
            // its end left out, and the next paste goes after that.
            app.handle(&keys("w")).unwrap();
            app.handle(&[pasted("weekly\n")]).unwrap();
            let said = line(app);
            assert!(said.contains("save as weekly\u{258f}"), "{said}");
            assert!(!said.contains("monday") && !said.contains("a name is"));
            app.handle(&[pasted("-2")]).unwrap();
            assert_eq!(name(app).as_deref(), Some("weekly-2"));
            app.handle(&[Event::Key(Key::Escape)]).unwrap();

            // A key or a paste the name cannot hold changed nothing, so the
            // name is still the one offered.
            app.handle(&keys("w/")).unwrap();
            app.handle(&[pasted("week 1")]).unwrap();
            assert_eq!(name(app).as_deref(), Some("monday"));
            app.handle(&[pasted("weekly")]).unwrap();
            assert_eq!(name(app).as_deref(), Some("weekly"));

            // The first Enter says another dashboard has the name.
            app.handle(&[Event::Key(Key::Enter)]).unwrap();
            let said = line(app);
            assert!(
                said.contains("weekly is another dashboard saved here; Enter again replaces it"),
                "{said}"
            );
            let kept = std::fs::read_to_string(dir.join("weekly.tiles")).unwrap();
            assert_eq!(kept, theirs, "nothing is written yet");
            app.handle(&[Event::Key(Key::Enter)]).unwrap();
            assert!(line(app).contains("saved as weekly"), "{}", line(app));
        });
        let text = std::fs::read_to_string(dir.join("weekly.tiles")).unwrap();
        assert!(text.contains("Orders by day"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: a line end at the end of pasted text is no part of the name
    // and is not Enter: the rest goes in, nothing is said against it, and
    // nothing is saved until Enter is pressed.
    #[test]
    fn a_line_end_that_ends_a_paste_is_left_out_and_saves_nothing() {
        let dir = scratch("w-paste-line-end");
        let tty = Screen {
            folder: dir.clone(),
            ..Screen::default()
        };
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            for end in ["\n", "\r", "\r\n", "\n\n"] {
                app.handle(&keys("w")).unwrap();
                assert!(app.handle(&[pasted(&format!("weekly{end}"))]).unwrap());
                let said = line(app);
                assert!(said.contains("save as weekly\u{258f}"), "{end:?}: {said}");
                assert!(!said.contains("a name is"), "{end:?}: {said}");
                assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{end:?}");
                app.handle(&[Event::Key(Key::Escape)]).unwrap();
            }
            // Line ends alone change nothing and say nothing.
            app.handle(&keys("wmon")).unwrap();
            app.handle(&[pasted("\r\n")]).unwrap();
            let said = line(app);
            assert!(said.contains("save as mon\u{258f}"), "{said}");
            assert!(!said.contains("a name is"), "{said}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: pasted text with a character a name cannot hold, or that
    // would make the name too long or start it with `-`, is refused whole:
    // the name stays as it was and the status line says what a name is. So
    // is a paste the terminal cut short.
    #[test]
    fn a_paste_a_name_cannot_hold_is_refused_whole() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            let long = "n".repeat(super::saved::MAX_NAME_CHARS - 2);
            app.handle(&keys("wmon")).unwrap();
            for text in ["week 1", "day\nnight", "a/b", "day.tiles", long.as_str()] {
                assert!(app.handle(&[pasted(text)]).unwrap());
                assert!(
                    line(app).contains("save as mon\u{258f}   a name is letters"),
                    "{text:?}: {}",
                    line(app)
                );
                // A key that fits clears the line and goes in as before.
                app.handle(&keys("x")).unwrap();
                assert!(!line(app).contains("a name is"), "{}", line(app));
                app.handle(&[Event::Key(Key::Backspace)]).unwrap();
            }
            let cut = Event::Paste(Paste {
                bytes: b"day".to_vec(),
                cut: true,
            });
            app.handle(&[cut]).unwrap();
            assert!(
                line(app).contains("save as mon\u{258f}   a name is letters"),
                "{}",
                line(app)
            );
            // A name cannot start with `-`, pasted or typed.
            app.handle(&[Event::Key(Key::Escape)]).unwrap();
            app.handle(&keys("w")).unwrap();
            app.handle(&[pasted("-x")]).unwrap();
            assert!(
                line(app).contains("save as \u{258f}   a name is letters"),
                "{}",
                line(app)
            );
        });
    }

    // ADR-198, ADR-197: while a name is asked for, every key that prints
    // is the name's, `?` and `q` among them: `?` shows no keys and is said
    // to be no letter of a name, and `q` is one and closes nothing. Once
    // the name is left, `?` shows the keys again.
    #[test]
    fn a_name_being_typed_takes_the_keys_key_and_q_as_its_own() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&keys("w")).unwrap();
            take(&tty);
            assert!(app.handle(&keys("?")).unwrap());
            assert!(!app.help, "? shows no keys over a name");
            let sent = String::from_utf8_lossy(&take(&tty)).into_owned();
            assert!(!sent.contains(super::pane::CLEAR), "{sent:?}");
            assert!(
                line(app).contains("save as \u{258f}   a name is letters"),
                "{}",
                line(app)
            );
            assert!(app.handle(&keys("q?w")).unwrap(), "q is a letter here");
            assert!(!app.help);
            assert!(line(app).contains("save as qw\u{258f}"), "{}", line(app));
            // One batch, as a fast typist's keys arrive.
            assert!(app.handle(&keys("?q?")).unwrap());
            assert!(!app.help);
            assert!(line(app).contains("save as qwq\u{258f}"), "{}", line(app));
            assert!(app.handle(&[Event::Key(Key::Escape)]).unwrap());
            assert!(app.handle(&keys("?")).unwrap());
            assert!(app.help, "and shows them once the name is left");
        });
    }

    // ADR-197, ADR-198: the keys and the name prompt are never up together.
    // `w` while the keys show closes them, as any key does, and asks for no
    // name; the `w` after it does, with the cards back on screen.
    #[test]
    fn w_over_the_keys_closes_them_and_the_next_w_asks_for_a_name() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&keys("?")).unwrap();
            assert!(app.help);
            take(&tty);
            assert!(app.handle(&keys("w")).unwrap());
            assert!(!app.help, "w closes the keys");
            assert!(app.keeps.typing().is_none(), "and asks for no name");
            let closed = take(&tty);
            assert!(
                String::from_utf8_lossy(&closed).matches("a=T").count() > 1,
                "the page and the cards again"
            );
            let closed = screen_text(&closed);
            assert!(!closed.contains("save as"), "{closed}");
            assert!(closed.contains(" w  save"), "{closed}");
            app.handle(&keys("w")).unwrap();
            assert!(app.keeps.typing().is_some() && !app.help);
            assert!(said(app).starts_with("save as"), "{}", said(app));
            // The same in one batch: the keys, then `w` twice and a name.
            app.handle(&[Event::Key(Key::Escape)]).unwrap();
            assert!(app.handle(&keys("?wwq?")).unwrap());
            assert!(!app.help);
            assert!(line(app).contains("save as q\u{258f}"), "{}", line(app));
        });
    }

    // The name prompt at every width: the name's end and its cursor are
    // always there, and the line never passes the last column but one.
    #[test]
    fn the_name_prompt_fits_every_width() {
        let tty = Screen::default();
        with_app(BARS, (40, 120), &no_server(), &tty, |app| {
            app.handle(&keys("w")).unwrap();
            app.handle(&keys(&"n".repeat(63))).unwrap();
            app.handle(&keys("z")).unwrap();
            for cols in 4..=140u16 {
                app.size = (40, cols);
                // `line` puts two spaces where the cursor moves: before the
                // line, and before its keys where it has them.
                let said = line(app);
                let said = said.trim();
                let moved = if said.contains(" enter ") { 2 } else { 0 };
                assert!(said.contains("z\u{258f}"), "{cols}: {said}");
                assert!(
                    said.chars().count() < usize::from(cols) + moved,
                    "{cols}: {said}"
                );
            }
        });
    }

    // ADR-198 and ADR-070: `enter` and `esc` of the name prompt stand on
    // the ground every key of the status line stands on, so each reads as
    // a key beside the word after it. The ground is read from the status
    // line's own keys as they are drawn, not from the theme, so that the
    // prompt's keys cannot keep a ground the others have left.
    #[test]
    fn the_name_prompt_draws_its_keys_on_the_key_ground() {
        // The colour after `48;2;` in the sequence that draws `key`.
        fn ground(bytes: &str, key: &str) -> Option<String> {
            let at = bytes.find(&format!("m{key}\x1b[0m"))?;
            let colours = &bytes[bytes[..at].rfind("\x1b[")? + 2..at];
            Some(colours.split_once("48;2;")?.1.to_string())
        }
        with_app(BARS, (40, 120), &no_server(), &Screen::default(), |app| {
            let line = String::from_utf8(app.status_bytes()).unwrap();
            let of_keys = ground(&line, " q ").expect("q stands on a ground");
            for key in [" w ", " ? "] {
                assert_eq!(ground(&line, key).as_ref(), Some(&of_keys), "{line:?}");
            }
            app.handle(&keys("w")).unwrap();
            let prompt = String::from_utf8(app.status_bytes()).unwrap();
            for key in [" enter ", " esc "] {
                assert_eq!(
                    ground(&prompt, key).as_ref(),
                    Some(&of_keys),
                    "{key}: {prompt:?}"
                );
            }
        });
    }

    #[test]
    fn a_card_with_rows_of_its_own_does_not_drill() {
        use super::plan_drill;
        use super::state::State;
        use tiles_mcp::card::{Call, EnginePainter};

        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let json = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        ))
        .unwrap();
        let call = Call::read(&json, &painter, &refuse).unwrap();
        assert!(call.requests.iter().all(|r| r.omni().is_none()));
        let err = plan_drill(&call, &call.intents, &State::default(), 0, 0).unwrap_err();
        assert!(err.contains("Omni date field"), "{err}");
        assert!(drilled(&refuse, &painter, &call.requests[0], &[]).is_err());
    }
}
