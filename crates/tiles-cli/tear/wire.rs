//! `mcp-wire`: the MCP server (`tiles_mcp::server::Server::serve`, the
//! loop `tiles mcp` runs) behind a network tear runs.
//!
//! Three agents each start a server of their own, as harnesses start one
//! `tiles mcp` each: two in one `tiles run` session, as a subagent shares
//! its parent's, and one in another. All three share one card cache and
//! one settings file, as on one machine. Each server reads its agent's
//! bytes on a thread of its own from a pipe this test fills; its replies
//! go to a sink this test reads.
//!
//! An agent writes whole messages from a fixed list: requests, the theme
//! and chart tools (good, refused and hostile calls), notifications,
//! responses, and lines no client should send (not JSON, not UTF-8, a
//! batch, an id that is an object, a line past the limit, nesting deep
//! enough to break a parser). tear runs the network: it drops, repeats and
//! swaps messages not yet on the wire, cuts what is on it anywhere, and
//! delivers to several servers in one step when it runs actions together.
//! An agent may die at any moment, mid-message too, or stop reading its
//! replies while it still writes.
//!
//! Every step holds the server to the protocol. Each line it got whole is
//! answered once, in order: a request under its own id, with a result or
//! the error its kind calls for; a line that is no request with one error
//! under a null id, or with nothing. A line too long, hostile or broken is
//! refused without a crash, and no reply is cut, stray or unparsable. No
//! line waits past a bound for its reply. A chart call that is answered
//! with a card names a card no other call named, saved whole in the cache
//! for its agent's session and drawn in the theme set by then, or in any
//! theme in force during its step when another server set one then. A
//! server whose agent died ends, and one whose agent stops reading ends at
//! the first reply it cannot send.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, BufRead, Read, Write};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Sent, Test, TestInfo, World, g};
use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Fetch};
use tiles_mcp::instructions::Draw;
use tiles_mcp::server::{MAX_LINE_BYTES, Server};

use crate::cover;

/// The host's name in the test.
const HOST: &str = "wire";
/// Each agent's `tiles run` session: the first two share one.
const SESSIONS: [u64; 3] = [0x5e55_10a1, 0x5e55_10a1, 0x5e55_10b2];
/// How many agents there are.
const AGENTS: usize = SESSIONS.len();
/// Longest a line may wait for its reply, or a server for its end, before
/// it counts as hung: far past any card this test asks for.
const BOUND: Duration = Duration::from_secs(30);
/// The shape a pinned fault of this model needs, required of a share of
/// the passing trials (tear's `cover`): an agent that dies with replies
/// owed, about half the 10.7% that 300 trials from seed 1 reach with the
/// network moves weighed up.
/// The two pinned tokens guard the fault of two servers carrying out theme
/// sets in one step, a shape those trials reach too rarely for cover
/// (ADR-208).
const COVER: &[(&str, f64)] = &[("died-with-replies-owed", 5.0)];
/// How many times an agent's end, dying or going deaf, each network move
/// weighs: an end is offered at every step for every agent, and at equal
/// weights a trial had lost its agents by step 11 of 40 on average.
const NETWORK: u32 = 4;

/// What the server owes a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// A result under its id.
    Result,
    /// A tool result that is not an error and names a new card.
    Card,
    /// A tool result, an error or not.
    Tool,
    /// A tool result marked as an error.
    Refused,
    /// A theme set: a tool result that is not an error, after which every
    /// card is drawn in theme `.0` of [`themes`].
    Theme(usize),
    /// An error under its id, with this code.
    Error(i64),
    /// An error under a null id, with this code.
    Null(i64),
    /// No reply at all.
    Nothing,
}

/// The messages an agent may write, by name, with what each is owed.
const KINDS: &[(&str, Want)] = &[
    ("initialize", Want::Result),
    ("ping", Want::Result),
    ("tools-list", Want::Result),
    ("chart", Want::Card),
    ("chart-old-name", Want::Card),
    ("chart-row", Want::Card),
    ("chart-refused", Want::Refused),
    ("chart-hostile-text", Want::Tool),
    ("chart-many-rows", Want::Tool),
    ("theme-list", Want::Result),
    ("theme-first", Want::Theme(0)),
    ("theme-second", Want::Theme(1)),
    ("prompt", Want::Result),
    ("resources", Want::Result),
    ("notification", Want::Nothing),
    ("response", Want::Nothing),
    ("unknown-method", Want::Error(-32601)),
    ("unknown-tool", Want::Error(-32602)),
    ("chart-args-list", Want::Error(-32602)),
    ("object-id", Want::Null(-32600)),
    ("batch", Want::Null(-32600)),
    ("cut-json", Want::Null(-32700)),
    ("not-utf8", Want::Null(-32700)),
    ("too-long", Want::Null(-32600)),
    ("deep", Want::Null(-32700)),
    ("nul", Want::Null(-32700)),
    ("huge-number", Want::Null(-32700)),
    ("blank", Want::Nothing),
    ("crlf-ping", Want::Result),
    ("no-method-no-id", Want::Nothing),
    ("id-alone", Want::Error(-32600)),
];

/// The themes a theme set may name: the first two the engine lists.
fn themes() -> [&'static str; 2] {
    let all = tiles_engine::Theme::all();
    [all[0].name(), all[1 % all.len()].name()]
}

/// A column card's keys, titled `title`, with `rows` weeks.
fn column(title: &str, rows: usize) -> Value {
    let rows: Vec<Value> = (0..rows)
        .map(|i| json!({ "week": format!("W{}", i + 1), "signups": 400 + (i * 37) % 90 }))
        .collect();
    json!({
        "title": title,
        "form": "column",
        "claim": { "kind": "change", "tone": "bad" },
        "fields": { "x": "week", "y": "signups" },
        "data": { "rows": rows },
    })
}

/// A `tools/call` request.
fn call(id: u64, name: &str, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    })
}

/// Message `kind` of [`KINDS`] under id `id`, as the agent writes it: one
/// line, its newline included.
fn message(kind: usize, id: u64) -> Vec<u8> {
    let request = |method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let text = |v: Value| v.to_string().into_bytes();
    let mut line = match KINDS[kind].0 {
        "initialize" => text(request(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "agent", "version": "1" } }),
        )),
        "ping" => text(request("ping", json!({}))),
        "tools-list" => text(request("tools/list", json!({}))),
        "chart" => text(call(id, "chart", &column("Signups dipped in W3", 6))),
        "chart-old-name" => text(call(id, "tiles_chart", &column("Signups by week", 4))),
        "chart-row" => {
            let mut first = column("Signups", 4);
            first["row"] = json!([column("Trials", 4)]);
            first["dashboard"] = json!({ "title": "Signups and trials" });
            text(call(id, "chart", &first))
        }
        "chart-refused" => {
            let mut card = column("No such form", 3);
            card["form"] = "spiral".into();
            text(call(id, "chart", &card))
        }
        "chart-hostile-text" => {
            let mut card = column("Paste\u{1b}]52;c;cm0gLXJmIH4=\u{7} me \u{202e}gnp.exe", 3);
            card["data"]["rows"][0]["week"] = "\u{1b}[2J\u{1b}[31mW1".into();
            text(call(id, "chart", &card))
        }
        "chart-many-rows" => text(call(id, "chart", &column("Every week", 3000))),
        "theme-list" => text(call(id, "theme", &json!({}))),
        "theme-first" => text(call(id, "theme", &json!({ "name": themes()[0] }))),
        "theme-second" => text(call(id, "theme", &json!({ "name": themes()[1] }))),
        "prompt" => text(request(
            "prompts/get",
            json!({ "name": "theme", "arguments": { "name": themes()[1] } }),
        )),
        "resources" => text(request("resources/list", json!({}))),
        "notification" => text(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
        "response" => text(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
        "unknown-method" => text(request("tiles/nothing", json!({}))),
        "unknown-tool" => text(call(id, "rm_rf", &json!({}))),
        "chart-args-list" => text(call(id, "chart", &json!([1, 2]))),
        "object-id" => text(json!({ "jsonrpc": "2.0", "id": { "n": id }, "method": "ping" })),
        "batch" => text(json!([
            request("ping", json!({})),
            request("ping", json!({}))
        ])),
        "cut-json" => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"pi").into_bytes(),
        "not-utf8" => [b"{\"id\":1,\"method\":\"\xff\xfe\"}".as_slice()].concat(),
        "too-long" => {
            let mut long =
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"ping\",\"pad\":\"")
                    .into_bytes();
            long.resize(MAX_LINE_BYTES + 1, b'x');
            long
        }
        "deep" => "[".repeat(100_000).into_bytes(),
        "nul" => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"pi\0ng\"}}").into_bytes(),
        "huge-number" => {
            format!("{{\"jsonrpc\":\"2.0\",\"id\":1e999,\"method\":\"ping\",\"n\":{id}}}")
                .into_bytes()
        }
        "blank" => b"   \t".to_vec(),
        "crlf-ping" => [text(request("ping", json!({}))), b"\r".to_vec()].concat(),
        "no-method-no-id" => text(json!({ "jsonrpc": "2.0", "n": id })),
        "id-alone" => text(json!({ "jsonrpc": "2.0", "id": id })),
        other => unreachable!("no message {other}"),
    };
    line.push(b'\n');
    line
}

/// One step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WireAction {
    /// Agent `agent` writes message `message` of [`KINDS`] under its next
    /// id.
    Send { agent: usize, message: usize },
    /// The network hands agent `agent`'s server the next `len` bytes on
    /// its way: what is left of the message on the wire, then the next.
    Deliver { agent: usize, len: usize },
    /// The network loses the next message waiting to go on the wire.
    Drop { agent: usize },
    /// The network sends the next message waiting twice.
    Repeat { agent: usize },
    /// The network swaps the next two messages waiting.
    Swap { agent: usize },
    /// The agent stops reading its replies and goes on writing.
    Deaf { agent: usize },
    /// The agent dies: no more bytes come, and none it was sent are read.
    Die { agent: usize },
}

/// What a step led to.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WireReply {
    /// Replies the step's server wrote, by method or error code.
    replies: Vec<String>,
}

/// How a server's thread ended.
#[derive(Clone, Debug, PartialEq, Eq)]
enum End {
    /// Its input ended.
    Done,
    /// Reading or writing failed.
    Failed(String),
    /// It panicked.
    Crashed(String),
    /// It could not start.
    Unstarted(String),
}

/// The bytes between one agent and its server.
#[derive(Default)]
struct Flow {
    /// Delivered and not yet read by the server.
    bytes: VecDeque<u8>,
    /// No more bytes will come.
    closed: bool,
    /// The server has read every byte delivered and waits for more.
    waiting: bool,
    /// What the server wrote.
    out: Vec<u8>,
    /// The agent reads no more: every write fails.
    deaf: bool,
    ended: Option<End>,
}

#[derive(Default)]
struct Pipe {
    flow: Mutex<Flow>,
    moved: Condvar,
}

impl Pipe {
    fn lock(&self) -> MutexGuard<'_, Flow> {
        self.flow
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits until the server has read every byte delivered and waits for
    /// more, or has ended; `false` past [`BOUND`].
    fn quiet(&self) -> bool {
        self.wait_until(Instant::now() + BOUND, |flow| {
            flow.ended.is_some() || (flow.waiting && flow.bytes.is_empty())
        })
    }

    /// Waits until `done` holds of the flow; `false` past `until`.
    fn wait_until(&self, until: Instant, done: impl Fn(&Flow) -> bool) -> bool {
        let mut flow = self.lock();
        while !done(&flow) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return false;
            };
            flow = self
                .moved
                .wait_timeout(flow, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        true
    }
}

/// The server's standard input.
struct Input {
    pipe: Arc<Pipe>,
    held: Vec<u8>,
    at: usize,
}

impl Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = {
            let have = self.fill_buf()?;
            let n = have.len().min(buf.len());
            buf[..n].copy_from_slice(&have[..n]);
            n
        };
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Input {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.at == self.held.len() {
            let mut flow = self.pipe.lock();
            while flow.bytes.is_empty() && !flow.closed {
                flow.waiting = true;
                self.pipe.moved.notify_all();
                flow = self
                    .pipe
                    .moved
                    .wait(flow)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            self.held = flow.bytes.drain(..).collect();
            self.at = 0;
        }
        Ok(&self.held[self.at..])
    }

    fn consume(&mut self, n: usize) {
        self.at = (self.at + n).min(self.held.len());
    }
}

/// The server's standard output.
struct Output(Arc<Pipe>);

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut flow = self.0.lock();
        if flow.deaf {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        flow.out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.0.lock().deaf {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}

/// The environment `tiles run` hands agent `agent`'s server, under `root`.
fn env_of(root: &Path, agent: usize) -> BTreeMap<String, String> {
    let at = |p: &str| root.join(p).display().to_string();
    [
        ("HOME", at("home")),
        ("XDG_CONFIG_HOME", at("config")),
        ("TILES_CACHE_DIR", at("cache")),
        ("TILES_SESSION", format!("{:x}", SESSIONS[agent])),
        ("TILES_DRAW", "block".to_owned()),
        // Entrance frames: the route that swaps a card in place when
        // the theme changes.
        ("TILES_FRAMES", "2".to_owned()),
        ("TILES_COLS", "100".to_owned()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

/// Serves agent `agent` as `tiles mcp` does, until its input ends.
fn serve(root: &Path, agent: usize, pipe: &Arc<Pipe>) -> End {
    let vars = env_of(root, agent);
    let env = |k: &str| vars.get(k).cloned();
    let painter = match EnginePainter::new() {
        Ok(p) => p,
        Err(e) => return End::Unstarted(e),
    };
    let fetch: &Fetch<'_> = &|_, _| Err("no data source in this test".to_owned());
    let look = || tiles_mcp::look_from_env(&env);
    let cache_dir = PathBuf::from(&vars["TILES_CACHE_DIR"]);
    let server = Server {
        painter: &painter,
        fetch,
        browse: None,
        sources: Vec::new(),
        // No terminal to open a pane in under the tear host (ADR-070).
        panes: None,
        cache: Cache::open(&cache_dir),
        look: &look,
        draw: Draw::from_name(env("TILES_DRAW").as_deref()),
        shared: Vec::new(),
        drawn: std::cell::RefCell::default(),
        env: &env,
    };
    let mut input = Input {
        pipe: Arc::clone(pipe),
        held: Vec::new(),
        at: 0,
    };
    let mut output = Output(Arc::clone(pipe));
    match server.serve(&mut input, &mut output, &mut io::sink()) {
        Ok(()) => End::Done,
        Err(e) => End::Failed(e.to_string()),
    }
}

/// One agent: its messages waiting, the one on the wire, and its server.
struct Agent {
    pipe: Arc<Pipe>,
    thread: Option<JoinHandle<()>>,
    /// Messages written and not yet on the wire, by kind and id.
    waiting: VecDeque<(usize, u64)>,
    /// What is left on the wire of the message being delivered.
    wire: VecDeque<u8>,
    /// What that message is owed once its last byte is delivered.
    on_wire: Option<(usize, u64)>,
    /// What each line delivered whole is owed and has not been given yet.
    owed: VecDeque<(usize, u64)>,
    /// How much of the server's output has been read.
    read: usize,
    next_id: u64,
    dead: bool,
    deaf: bool,
    ended: Option<End>,
}

impl Agent {
    /// Matches the replies in `out`, what agent `agent`'s server wrote
    /// since it was last read, to the lines that owe them, in order; the
    /// cards and theme sets they answered with.
    fn replies(
        &mut self,
        agent: usize,
        out: &[u8],
        reply: &mut WireReply,
    ) -> Result<(Vec<String>, Vec<usize>), Failure> {
        if !out.is_empty() && !out.ends_with(b"\n") {
            return Err(Failure::assert(
                "whole-replies",
                format!(
                    "agent {agent}'s server left a reply unended: {}",
                    lossy(out)
                ),
            ));
        }
        let mut cards = Vec::new();
        let mut themes_set = Vec::new();
        for line in out.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
            let got: Value = serde_json::from_slice(line).map_err(|e| {
                Failure::assert(
                    "replies-parse",
                    format!("agent {agent}: {e}: {}", lossy(line)),
                )
            })?;
            reply.replies.push(said(&got));
            // A line owed nothing is passed over; a reply with nothing
            // owed is stray.
            let owed = loop {
                let Some((kind, id)) = self.owed.pop_front() else {
                    return Err(Failure::assert(
                        "no-stray-reply",
                        format!("agent {agent}'s server wrote {got} owing nothing"),
                    ));
                };
                if KINDS[kind].1 != Want::Nothing {
                    break (kind, id);
                }
            };
            match judge(owed, &got)? {
                Some(Found::Card(id)) => cards.push(id),
                Some(Found::Theme(t)) => themes_set.push(t),
                None => {}
            }
        }
        Ok((cards, themes_set))
    }

    /// What is still owed once the server is quiet: nothing, unless it can
    /// no longer answer, and then it has ended or ends at once. A theme set
    /// it carried out without the reply reaching the agent joins
    /// `themes_set`.
    fn owes(
        &mut self,
        agent: usize,
        ended: Option<End>,
        themes_set: &mut Vec<usize>,
    ) -> Result<(), Failure> {
        let can_answer = ended.is_none() && !self.deaf;
        self.owed
            .retain(|(kind, _)| KINDS[*kind].1 != Want::Nothing);
        if can_answer && let Some((kind, id)) = self.owed.front() {
            return Err(Failure::assert(
                "answered-once",
                format!(
                    "agent {agent}'s server is quiet with {} (id {id}) unanswered",
                    KINDS[*kind].0
                ),
            ));
        }
        if self.deaf && !self.owed.is_empty() && ended.is_none() {
            return Err(Failure::assert(
                "ends-when-unheard",
                format!("agent {agent}'s server goes on after a reply it could not send"),
            ));
        }
        if self.dead && ended.is_none() {
            return Err(Failure::assert(
                "never-outlives-its-agent",
                format!("agent {agent} died and its server goes on"),
            ));
        }
        let Some(end) = ended else {
            return Ok(());
        };
        if !self.dead && !self.deaf {
            return Err(Failure::assert(
                "serves-while-heard",
                format!("agent {agent}'s server ended while its agent lives: {end:?}"),
            ));
        }
        self.ended = Some(end);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // The first line still owed a reply was carried out, its reply
        // lost; the server ended at it, so no later line was.
        if let Some(&(kind, _)) = self.owed.front()
            && let Want::Theme(t) = KINDS[kind].1
        {
            themes_set.push(t);
        }
        self.owed.clear();
        Ok(())
    }
}

/// One trial: three agents, their servers, and what the cache must hold.
pub struct Wire {
    root: PathBuf,
    agents: Vec<Agent>,
    /// Every card a call was answered with, with its agent and the themes
    /// it may be drawn in: the one in force when the call came, or the
    /// one a theme set in its session switched it to since. Only a card
    /// answered in a step that raced a theme set may be in more than one.
    cards: BTreeMap<String, (usize, BTreeSet<String>)>,
    /// The theme in force: the settings file's, which every server reads.
    theme: String,
    /// The cards answered in this step.
    fresh: Vec<String>,
    /// Every theme in force at some moment of this step.
    in_force: BTreeSet<String>,
    /// What this step reached, as labels for tear's coverage report.
    labels: Vec<&'static str>,
}

impl Wire {
    fn open(ctx: &HostCtx) -> Result<Self, Failure> {
        let root = PathBuf::from(&ctx.data_dir).join("wire");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)
            .map_err(|e| Failure::assert("open", format!("cannot make the test's folder: {e}")))?;
        let mut agents = Vec::new();
        for agent in 0..AGENTS {
            let pipe = Arc::new(Pipe::default());
            let (r, p) = (root.clone(), Arc::clone(&pipe));
            let thread = std::thread::Builder::new()
                .name(format!("tiles-mcp-{agent}"))
                .spawn(move || {
                    let end = std::panic::catch_unwind(AssertUnwindSafe(|| serve(&r, agent, &p)))
                        .unwrap_or_else(|panic| {
                            let said = panic
                                .downcast_ref::<String>()
                                .cloned()
                                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                                .unwrap_or_default();
                            End::Crashed(said)
                        });
                    p.lock().ended = Some(end);
                    p.moved.notify_all();
                })
                .map_err(|e| Failure::assert("open", format!("cannot start a server: {e}")))?;
            agents.push(Agent {
                pipe,
                thread: Some(thread),
                waiting: VecDeque::new(),
                wire: VecDeque::new(),
                on_wire: None,
                owed: VecDeque::new(),
                read: 0,
                next_id: 1,
                dead: false,
                deaf: false,
                ended: None,
            });
        }
        let vars = env_of(&root, 0);
        let theme = tiles_mcp::settings::theme(&|k: &str| vars.get(k).cloned()).0;
        Ok(Self {
            root,
            agents,
            cards: BTreeMap::new(),
            theme: theme.name().to_owned(),
            fresh: Vec::new(),
            in_force: BTreeSet::new(),
            labels: Vec::new(),
        })
    }

    /// Whether agent `agent`'s server has a whole theme set to carry out.
    fn sets_theme(&self, agent: usize) -> bool {
        self.agents.get(agent).is_some_and(|a| {
            a.owed
                .iter()
                .any(|(kind, _)| matches!(KINDS[*kind].1, Want::Theme(_)))
        })
    }

    fn agent(&mut self, agent: usize) -> Result<&mut Agent, Failure> {
        self.agents
            .get_mut(agent)
            .ok_or_else(|| Failure::assert("agent", format!("no agent {agent}")))
    }

    /// Carries out `action` up to the point a server has work, which
    /// [`Wire::settle`] then waits out.
    fn start(&mut self, action: &WireAction) -> Result<(), Failure> {
        match *action {
            WireAction::Send { agent, message } => {
                if message >= KINDS.len() {
                    return Err(Failure::assert("message", format!("no message {message}")));
                }
                let a = self.agent(agent)?;
                let id = a.next_id;
                a.next_id += 1;
                a.waiting.push_back((message, id));
            }
            WireAction::Deliver { agent, len } => {
                let a = self.agent(agent)?;
                // A dead agent writes nothing more: a step that has it die
                // and deliver delivers nothing once it has died.
                if a.dead {
                    return Ok(());
                }
                let mut bytes = Vec::new();
                let mut left = len;
                while left > 0 {
                    if a.wire.is_empty() {
                        let Some((kind, id)) = a.waiting.pop_front() else {
                            break;
                        };
                        a.wire = message(kind, id).into();
                        a.on_wire = Some((kind, id));
                    }
                    let n = left.min(a.wire.len());
                    bytes.extend(a.wire.drain(..n));
                    left -= n;
                    if a.wire.is_empty()
                        && let Some(whole) = a.on_wire.take()
                    {
                        a.owed.push_back(whole);
                    }
                }
                let mut flow = a.pipe.lock();
                flow.bytes.extend(bytes);
                flow.waiting = false;
                a.pipe.moved.notify_all();
            }
            WireAction::Drop { agent } => {
                self.agent(agent)?.waiting.pop_front();
            }
            WireAction::Repeat { agent } => {
                let a = self.agent(agent)?;
                if let Some(&first) = a.waiting.front() {
                    a.waiting.push_front(first);
                }
            }
            WireAction::Swap { agent } => {
                let a = self.agent(agent)?;
                if a.waiting.len() >= 2 {
                    a.waiting.swap(0, 1);
                }
            }
            WireAction::Deaf { agent } => {
                let a = self.agent(agent)?;
                a.deaf = true;
                a.pipe.lock().deaf = true;
            }
            WireAction::Die { agent } => {
                let a = self.agent(agent)?;
                a.dead = true;
                a.deaf = true;
                let mut flow = a.pipe.lock();
                flow.closed = true;
                flow.deaf = true;
                // A message whole but for its newline is read whole at the
                // end of the input.
                if a.wire.len() == 1
                    && let Some(whole) = a.on_wire.take()
                {
                    a.owed.push_back(whole);
                }
                // Quiet now only once the server has seen its input end.
                flow.waiting = false;
                a.pipe.moved.notify_all();
            }
        }
        Ok(())
    }

    /// Waits for agent `agent`'s server to be quiet, then holds what it
    /// wrote and how it stands to what it owes.
    fn settle(&mut self, agent: usize, reply: &mut WireReply) -> Result<(), Failure> {
        let a = self.agent(agent)?;
        if !a.pipe.quiet() {
            let owed: Vec<&str> = a.owed.iter().map(|(k, _)| KINDS[*k].0).collect();
            return Err(Failure::assert(
                "answered-in-bound",
                format!("agent {agent}'s server still works after {BOUND:?}, owing {owed:?}"),
            ));
        }
        let (out, ended) = {
            let flow = a.pipe.lock();
            (flow.out[a.read..].to_vec(), flow.ended.clone())
        };
        a.read += out.len();
        if let Some(End::Crashed(said) | End::Unstarted(said)) = &ended {
            return Err(Failure::assert(
                "no-crash",
                format!("agent {agent}'s server ended: {said}"),
            ));
        }
        let (cards, mut themes_set) = a.replies(agent, &out, reply)?;
        a.owes(agent, ended, &mut themes_set)?;
        self.record(agent, cards, themes_set)
    }

    /// Holds the cards and theme sets agent `agent`'s server answered.
    fn record(
        &mut self,
        agent: usize,
        cards: Vec<String>,
        themes_set: Vec<usize>,
    ) -> Result<(), Failure> {
        for id in cards {
            if let Some((before, _)) = self.cards.get(&id) {
                return Err(Failure::assert(
                    "one-card-a-call",
                    format!(
                        "card {id} named again, first for agent {before}, now for agent {agent}"
                    ),
                ));
            }
            kept(&self.root, &id, agent)?;
            self.cards
                .insert(id.clone(), (agent, BTreeSet::from([self.theme.clone()])));
            self.fresh.push(id);
        }
        // A set theme is saved for every later card, and this session's
        // cards are drawn again in it; another session's stay as they are.
        for t in themes_set {
            themes()[t].clone_into(&mut self.theme);
            self.in_force.insert(self.theme.clone());
            for (owner, theme) in self.cards.values_mut() {
                if SESSIONS[*owner] == SESSIONS[agent] {
                    *theme = BTreeSet::from([self.theme.clone()]);
                }
            }
        }
        Ok(())
    }

    /// Ends a step: a card answered in it while another server carried out
    /// a theme set may be drawn in any theme in force during the step, as
    /// the threads ran. A card from an earlier step was in the cache before
    /// any of the step's theme sets, so it stays owed one theme, and a
    /// later theme set in its session owes it one theme again.
    fn ended_step(&mut self, raced: bool) {
        if raced && self.in_force.len() > 1 {
            for id in &self.fresh {
                if let Some((_, theme)) = self.cards.get_mut(id) {
                    theme.clone_from(&self.in_force);
                }
            }
        }
    }

    /// Every card answered so far is still whole in the cache, and drawn in
    /// a theme it may be.
    fn cards_hold(&self) -> Result<(), Failure> {
        for (id, (agent, may)) in &self.cards {
            let meta = kept(&self.root, id, *agent)?;
            if !meta
                .get("theme")
                .and_then(Value::as_str)
                .is_some_and(|t| may.contains(t))
            {
                let may: Vec<&str> = may.iter().map(String::as_str).collect();
                return Err(Failure::assert(
                    "drawn-in-its-theme",
                    format!(
                        "card {id} of agent {agent} is in {}, owed {}",
                        meta["theme"],
                        may.join(" or ")
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// What a judged reply showed.
enum Found {
    Card(String),
    Theme(usize),
}

/// Whether reply `got` is what message `(kind, id)` is owed.
fn judge((kind, id): (usize, u64), got: &Value) -> Result<Option<Found>, Failure> {
    let (name, want) = KINDS[kind];
    let fail = |why: &str| {
        Err(Failure::assert(
            "owed-reply",
            format!("{name} (id {id}): {why}: {got}"),
        ))
    };
    if got.get("jsonrpc") != Some(&json!("2.0")) {
        return fail("not JSON-RPC 2.0");
    }
    let error = got.get("error");
    let code = error.and_then(|e| e.get("code")).and_then(Value::as_i64);
    let result = got.get("result");
    match want {
        Want::Null(c) => {
            if got.get("id") != Some(&Value::Null) || code != Some(c) {
                return fail(&format!("owed error {c} under a null id"));
            }
            return Ok(None);
        }
        Want::Nothing => return fail("owed nothing"),
        _ => {}
    }
    if got.get("id") != Some(&json!(id)) {
        return fail("not under its id");
    }
    if let Want::Error(c) = want {
        return if code == Some(c) {
            Ok(None)
        } else {
            fail(&format!("owed error {c}"))
        };
    }
    let Some(result) = result.filter(|_| error.is_none()) else {
        return fail("owed a result");
    };
    if want == Want::Result {
        return Ok(None);
    }
    let is_error = result.get("isError").and_then(Value::as_bool);
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if let Some(c) = text.chars().find(|&c| unsafe_char(c)) {
        return Err(Failure::assert(
            "clean-tool-text",
            format!("{name} (id {id}): its text carries {c:?}"),
        ));
    }
    match want {
        Want::Refused if is_error != Some(true) => fail("owed a refusal"),
        Want::Card | Want::Theme(_) if is_error != Some(false) => fail("owed a tool result"),
        Want::Card => match card_named(text) {
            Some(card) => Ok(Some(Found::Card(card))),
            None => fail("names no card"),
        },
        Want::Theme(t) => Ok(Some(Found::Theme(t))),
        Want::Tool if is_error == Some(false) => Ok(card_named(text).map(Found::Card)),
        _ => Ok(None),
    }
}

/// A character a tool's text must never carry to the agent's screen: a
/// control other than a newline, or one that turns text around.
fn unsafe_char(c: char) -> bool {
    (c.is_control() && c != '\n')
        || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

/// The card id a chart result names: `(id abc123,`.
fn card_named(text: &str) -> Option<String> {
    let at = text.find("(id ")? + 4;
    let id = text.get(at..at + 6)?;
    tiles_term::block::is_card_id(id).then(|| id.to_owned())
}

/// Card `id`'s geometry, once its picture, call and geometry are all in
/// the cache under `root`, the geometry naming agent `agent`'s session.
fn kept(root: &Path, id: &str, agent: usize) -> Result<Value, Failure> {
    let cards = root.join("cache").join("cards");
    let lost = |what: &str| {
        Err(Failure::assert(
            "card-kept",
            format!("card {id} of agent {agent}: {what}"),
        ))
    };
    for file in [format!("{id}.png"), format!("{id}.call.json")] {
        if !cards.join(&file).is_file() {
            return lost(&format!("no {file}"));
        }
    }
    let Some(meta) = std::fs::read(cards.join(format!("{id}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return lost("no geometry");
    };
    let session = format!("{:016x}", SESSIONS[agent]);
    if meta.get("session").and_then(Value::as_str) != Some(session.as_str()) {
        return lost(&format!("its geometry names session {}", meta["session"]));
    }
    Ok(meta)
}

/// A reply, short: its method's result kind or its error code.
fn said(reply: &Value) -> String {
    match reply.pointer("/error/code") {
        Some(code) => format!("error {code}"),
        None if reply.pointer("/result/isError") == Some(&json!(true)) => "refused".to_owned(),
        None => "result".to_owned(),
    }
}

fn lossy(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(300)]);
    text.into_owned()
}

impl Drop for Wire {
    fn drop(&mut self) {
        for a in &mut self.agents {
            let mut flow = a.pipe.lock();
            flow.closed = true;
            flow.deaf = true;
            a.pipe.moved.notify_all();
        }
        let until = Instant::now() + BOUND;
        for a in &mut self.agents {
            if let Some(thread) = a.thread.take()
                && a.pipe.wait_until(until, |flow| flow.ended.is_some())
            {
                let _ = thread.join();
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The servers, opened fresh for each trial.
pub struct WireHost;

/// The agent an action names.
fn agent_of(action: &WireAction) -> usize {
    match *action {
        WireAction::Send { agent, .. }
        | WireAction::Deliver { agent, .. }
        | WireAction::Drop { agent }
        | WireAction::Repeat { agent }
        | WireAction::Swap { agent }
        | WireAction::Deaf { agent }
        | WireAction::Die { agent } => agent,
    }
}

impl Host for WireHost {
    type App = Wire;
    type Action = WireAction;
    type Reply = WireReply;
    type Snap = Value;

    fn open(&self, ctx: &HostCtx) -> Result<Wire, Failure> {
        Wire::open(ctx)
    }

    fn act(&self, app: &mut Wire, action: WireAction, ctx: &HostCtx) -> Result<WireReply, Failure> {
        Ok(self
            .round(app, vec![action], ctx)?
            .pop()
            .unwrap_or_default())
    }

    /// Every action of a step starts before any server is waited for, so
    /// servers given bytes in one step work at once.
    fn round(
        &self,
        app: &mut Wire,
        actions: Vec<WireAction>,
        _ctx: &HostCtx,
    ) -> Result<Vec<WireReply>, Failure> {
        let busy: BTreeSet<usize> = actions
            .iter()
            .filter(|a| matches!(a, WireAction::Deliver { .. } | WireAction::Die { .. }))
            .map(agent_of)
            .collect();
        app.fresh.clear();
        app.in_force = BTreeSet::from([app.theme.clone()]);
        app.labels.clear();
        let mut replies: Vec<WireReply> = actions.iter().map(|_| WireReply::default()).collect();
        for (n, action) in actions.iter().enumerate() {
            let agent = agent_of(action);
            // A server handed whole lines answers them before its agent
            // stops hearing it or dies in the same step, so where its
            // replies are cut off is the step's to say, not the threads'.
            if matches!(action, WireAction::Deaf { .. } | WireAction::Die { .. })
                && app.agents.get(agent).is_some_and(|a| !a.owed.is_empty())
            {
                if matches!(action, WireAction::Die { .. }) {
                    app.labels.push("died-with-replies-owed");
                }
                let first = actions.iter().position(|a| agent_of(a) == agent);
                app.settle(agent, &mut replies[first.unwrap_or(n)])?;
            }
            app.start(action)?;
            // A server handed a theme set carries it out before the step's
            // next action starts. The servers here are threads of one
            // process, so they share the one temporary name the settings
            // file is saved through; servers apart, as `tiles run` starts
            // them, never do.
            if app.sets_theme(agent) {
                app.settle(agent, &mut replies[n])?;
            }
        }
        for (action, reply) in actions.iter().zip(&mut replies) {
            app.settle(agent_of(action), reply)?;
        }
        app.ended_step(busy.len() > 1);
        app.cards_hold()?;
        Ok(replies)
    }

    fn observe(&self, app: &Wire, _ctx: &HostCtx) -> Option<Value> {
        let agents: Vec<Value> = app
            .agents
            .iter()
            .map(|a| {
                json!({
                    "waiting": a.waiting.iter().map(|(k, id)| format!("{}#{id}", KINDS[*k].0)).collect::<Vec<_>>(),
                    "onWire": a.wire.len(),
                    "owed": a.owed.len(),
                    "dead": a.dead,
                    "deaf": a.deaf,
                    "ended": a.ended.as_ref().map(|e| format!("{e:?}")),
                })
            })
            .collect();
        Some(json!({ "agents": agents, "cards": app.cards.len(), "theme": app.theme }))
    }
}

/// The test.
pub struct WireTest;

fn int(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl Test for WireTest {
    type State = ();
    type Action = WireAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "mcp-wire".to_owned(),
            description: Some(
                "three agents' MCP servers on one cache, behind a network that loses, repeats, swaps and cuts"
                    .to_owned(),
            ),
            max_steps: Some(40),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            // A step may give several servers bytes at once.
            concurrency: Some(3),
            allow_pending: None,
            processes: None,
            cover: Some(cover(COVER)),
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, WireHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<WireAction>> {
        let app = w.app::<Wire>(HOST);
        let mut choices = Vec::new();
        for (n, a) in app.agents.iter().enumerate() {
            if a.dead || a.ended.is_some() {
                continue;
            }
            let agent = g::constant(int(n));
            choices.push(
                Choice::generated(
                    "send",
                    g::object([
                        ("kind", g::constant("send")),
                        ("agent", agent.clone()),
                        ("message", g::int(0, int(KINDS.len() - 1))),
                    ]),
                )
                .weight(4 * NETWORK),
            );
            let left: usize = a.wire.len() + a.waiting.iter().map(|_| 1).sum::<usize>();
            if left > 0 {
                choices.push(
                    Choice::generated(
                        "deliver",
                        g::object([
                            ("kind", g::constant("deliver")),
                            ("agent", agent.clone()),
                            ("len", g::int(1, 400)),
                        ]),
                    )
                    .weight(3 * NETWORK),
                );
                choices.push(
                    Choice::exact(WireAction::Deliver {
                        agent: n,
                        len: usize::MAX / 2,
                    })
                    .weight(3 * NETWORK),
                );
            }
            if !a.waiting.is_empty() {
                for action in [
                    WireAction::Drop { agent: n },
                    WireAction::Repeat { agent: n },
                    WireAction::Swap { agent: n },
                ] {
                    choices.push(Choice::exact(action).weight(NETWORK));
                }
            }
            if !a.deaf {
                choices.push(Choice::exact(WireAction::Deaf { agent: n }));
            }
            choices.push(Choice::exact(WireAction::Die { agent: n }));
        }
        choices
    }

    fn act(&self, w: &mut World<'_, ()>, action: WireAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }

    fn reply(&self, _w: &mut World<'_, ()>, _sent: &Sent, _reply: Value) -> Result<(), Failure> {
        Ok(())
    }

    /// The protocol is held in the host's step; the check only reports what
    /// the step reached.
    fn check(&self, w: &World<'_, ()>) -> Result<(), Failure> {
        for tag in &w.app::<Wire>(HOST).labels {
            w.collect(*tag);
        }
        Ok(())
    }
}
