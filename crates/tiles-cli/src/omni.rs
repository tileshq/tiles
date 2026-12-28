//! `tiles omni`: store the URL and key, list topics, list a topic's fields,
//! and fetch an intent's rows (ADR-008). Every line printed goes through the
//! one sanitizer (ADR-009), and `rows` prints the shape of the result, never
//! its values (ADR-005).

use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use serde_json::Value;
use tiles_intent::source::{DataSource, OmniSource, Table};
use tiles_intent::text::{sanitize, sanitize_truncated};
use tiles_omni::{
    ApiKey, BaseUrl, ConfigError, FieldKind, Keychain, MAX_KEY_BYTES, OmniClient, OmniConfig,
    OmniError, SecretStore,
};

use crate::harness::Harness;
use crate::install::{self, Dirs};
use crate::login::OMNI_TOOLS;

/// Largest intent file `tiles omni rows` reads (ADR-009's 2 MB payload limit).
const MAX_INTENT_BYTES: u64 = 2 * 1024 * 1024;

/// The forms of `tiles omni`, one a line, for its help ([`crate::help`]).
pub const USAGE: [&str; 4] = [
    "tiles omni set-key <url>",
    "tiles omni topics",
    "tiles omni fields <topic>",
    "tiles omni rows <chart.json|->",
];

/// Stores the URL and the key read from `key_input` in `store`, and before
/// and after, even when the store fails, gives the harness installs Tiles
/// made under `dirs` the approval settings an install with Omni writes
/// ([`install::make_ask`]). Returns what to tell the user, each line once.
/// The key is checked before any of it, a store that can hold nothing
/// changes no install, and while an install Tiles could not set may still
/// run a tool unasked nothing is stored. A setting of the user's own is
/// named and left.
///
/// # Errors
///
/// A refused URL or key, a refused write, or an install Tiles could not set
/// that may still run a tool unasked, named; never holding the key.
pub fn set_key(
    url: &str,
    key_input: &mut dyn Read,
    store: &dyn SecretStore,
    dirs: Option<&crate::install::Dirs>,
) -> Result<Vec<String>, String> {
    let base = BaseUrl::parse(url).map_err(|e| e.to_string())?;
    // Sized for the longest key, so reading it leaves no partial copy behind.
    let mut raw = String::with_capacity(MAX_KEY_BYTES + 2);
    let limit = u64::try_from(MAX_KEY_BYTES + 2).unwrap_or(u64::MAX);
    key_input
        .take(limit)
        .read_to_string(&mut raw)
        .map_err(|_| "cannot read the API key".to_string())?;
    let first = raw.lines().next().unwrap_or_default();
    let key = ApiKey::new(first).map_err(|e| format!("the Omni API key {e}"));
    tiles_omni::wipe(raw);
    let key = key?;
    let dirs = dirs.filter(|_| store.can_store());
    let mut asked = Asked::default();
    // Before and after: a store cut short, or a session started in between,
    // finds the installs asking.
    asked.ask(dirs);
    if asked.unasked {
        // A login stored now would reach a tool that runs unasked.
        let open = asked.open_sessions();
        let mut said = asked.said;
        said.extend(open);
        said.push(NOT_STORED.to_string());
        return Err(said.join("; "));
    }
    let stored = tiles_omni::store_settings(store, &base, &key);
    asked.ask(dirs);
    if let Err(e) = stored {
        let open = asked.open_sessions();
        let mut said = vec![e.to_string()];
        said.extend(asked.said);
        said.extend(open);
        // With the key stored, or an older item, half a login is there.
        let first = tiles_omni::keychain_key_account(&base);
        let half = !matches!(&e, ConfigError::KeychainWrite { account, .. } if *account == first);
        let undo = if half {
            "to have no Omni login, remove the tiles.omni items in Keychain Access and"
        } else {
            "with no Omni login,"
        };
        said.extend(
            asked
                .set
                .iter()
                .map(|h| format!("{undo} run tiles install {} again", h.name())),
        );
        return Err(said.join("; "));
    }
    let open = asked.open_sessions();
    let host = base.authority();
    let mut said = vec![format!(
        "stored the Omni URL and API key for {host} in the login Keychain; only this tiles binary reads them without a macOS prompt. \
         To check, run: security find-generic-password -s tiles.omni -a api-key@{host} -w, which should ask first (choose Deny)"
    )];
    said.extend(asked.said);
    // Another host's key stays, unused, until the user removes it.
    for other in store.key_hosts().unwrap_or_default() {
        let plain =
            BaseUrl::parse(&format!("https://{other}")).is_ok_and(|b| b.authority() == other);
        if plain && other != host {
            said.push(format!(
                "the API key for {other} is still in the login Keychain, and Tiles no longer uses it; to remove it, run: security delete-generic-password -s tiles.omni -a api-key@{other}"
            ));
        }
    }
    said.extend(open);
    if asked.unasked {
        // An install made while the login was stored that cannot be set.
        return Err(said.join("; "));
    }
    Ok(said)
}

/// Why set-key stored nothing.
const NOT_STORED: &str = "the Omni login was not stored, since it would reach those tools; once they ask, run tiles omni set-key <your Omni URL> again";

/// What setting the installs to ask did.
#[derive(Default)]
struct Asked {
    /// Each change, and each install that could not be set, once.
    said: Vec<String>,
    /// The installs that were set to ask.
    set: Vec<Harness>,
    /// Whether an install Tiles could not set may still run a Tiles tool
    /// unasked.
    unasked: bool,
}

impl Asked {
    /// That sessions already open with an install this run set to ask keep
    /// the settings they started with, when it set one.
    fn open_sessions(&self) -> Option<String> {
        if self.set.is_empty() {
            return None;
        }
        let names: Vec<&str> = self.set.iter().map(|h| h.name()).collect();
        Some(format!(
            "{} sessions already open keep the settings they started with and may run Tiles' tools without asking; start them again",
            names.join(" and ")
        ))
    }

    /// Sets each install under `dirs` that may run a Tiles tool unasked to
    /// ask.
    fn ask(&mut self, dirs: Option<&Dirs>) {
        let Some(dirs) = dirs else { return };
        for harness in [Harness::OpenCode, Harness::Codex] {
            if !install::may_run_unasked(harness, dirs, &OMNI_TOOLS) {
                continue;
            }
            let asking = install::make_ask(harness, dirs, &OMNI_TOOLS);
            if asking.set.is_some() && !self.set.contains(&harness) {
                self.set.push(harness);
            }
            self.unasked |= asking.problem.is_some() && !asking.theirs;
            let problem = asking.problem.map(|problem| {
                format!(
                    "Tiles' tools in {} may run without asking: {problem}",
                    harness.name()
                )
            });
            for line in asking.set.into_iter().chain(problem) {
                if !self.said.contains(&line) {
                    self.said.push(line);
                }
            }
        }
    }
}

/// Reads one line from the terminal with echo off, or all of standard input
/// when it is not a terminal. At the terminal, Ctrl+C cancels: the error is
/// [`io::ErrorKind::Interrupted`], and the terminal is as it was.
fn hidden_key(host: &str) -> io::Result<String> {
    use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
    let stdin = rustix::stdio::stdin();
    let Ok(saved) = tcgetattr(stdin) else {
        let mut line = String::with_capacity(MAX_KEY_BYTES + 2);
        return match io::stdin().read_line(&mut line) {
            Ok(_) => Ok(line),
            Err(e) => {
                tiles_omni::wipe(line);
                Err(e)
            }
        };
    };
    let _ = tcsetattr(stdin, OptionalActions::Now, &quiet(&saved));
    let mut err = io::stderr();
    let _ = write!(err, "Omni API key for {} (input hidden): ", sanitize(host));
    let _ = err.flush();
    let read = typed_line(stdin);
    let _ = tcsetattr(stdin, OptionalActions::Now, &saved);
    let _ = writeln!(err);
    read
}

/// The byte Ctrl+C types.
const CANCEL: u8 = 0x03;

/// The mode the key is typed in: no echo, and no signals from the keyboard,
/// so Ctrl+C, Ctrl+Z or Ctrl+\ cannot stop `tiles` and leave the terminal
/// with echo off. Ctrl+C ends the line instead, and [`typed_line`] cancels.
fn quiet(saved: &rustix::termios::Termios) -> rustix::termios::Termios {
    use rustix::termios::{LocalModes, SpecialCodeIndex};
    let mut quiet = saved.clone();
    quiet
        .local_modes
        .remove(LocalModes::ECHO | LocalModes::ISIG);
    quiet.special_codes[SpecialCodeIndex::VEOL] = CANCEL;
    quiet
}

/// One line typed at the terminal `fd` in [`quiet`]'s mode, up to its
/// newline; one ended by Ctrl+C is wiped and is [`io::ErrorKind::Interrupted`].
fn typed_line(fd: rustix::fd::BorrowedFd<'_>) -> io::Result<String> {
    let mut bytes = vec![0; MAX_KEY_BYTES + 2];
    let mut len = 0;
    let ended = loop {
        if len == bytes.len() {
            break Ok(());
        }
        match rustix::io::read(fd, &mut bytes[len..]) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                len += n;
                match bytes[len - 1] {
                    b'\n' => break Ok(()),
                    CANCEL => break Err(io::Error::from(io::ErrorKind::Interrupted)),
                    _ => {}
                }
            }
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => break Err(io::Error::from(e)),
        }
    };
    bytes.truncate(len);
    let wipe = |mut bytes: Vec<u8>| {
        bytes.fill(0);
        std::hint::black_box(&bytes);
    };
    match ended {
        Ok(()) => String::from_utf8(bytes).map_err(|not_text| {
            wipe(not_text.into_bytes());
            io::Error::from(io::ErrorKind::InvalidData)
        }),
        Err(e) => {
            wipe(bytes);
            Err(e)
        }
    }
}

/// Runs `tiles omni` with the process's configuration and standard streams.
pub fn main(args: &[String]) -> ExitCode {
    if let [command, url] = args
        && command == "set-key"
    {
        let host = BaseUrl::parse(url)
            .map(|b| b.authority().to_owned())
            .unwrap_or_default();
        let typed = hidden_key(&host);
        if typed
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::Interrupted)
        {
            line(&mut io::stderr(), "tiles: cancelled; nothing was stored");
            return ExitCode::from(130);
        }
        let result = typed
            .map_err(|_| "cannot read the API key".to_string())
            .and_then(|key| {
                let dirs = Dirs::from_env(&crate::serve::env);
                let outcome = set_key(url, &mut key.as_bytes(), &Keychain, dirs.as_ref());
                tiles_omni::wipe(key);
                outcome
            });
        return match result {
            Ok(done) => {
                for said in done {
                    line(&mut io::stdout(), &format!("tiles: {said}"));
                }
                ExitCode::SUCCESS
            }
            Err(problem) => {
                line(&mut io::stderr(), &format!("tiles: {problem}"));
                ExitCode::FAILURE
            }
        };
    }
    let connect = || {
        OmniConfig::from_system()
            .map(OmniClient::new)
            .map_err(OmniError::from)
    };
    let stdin = io::stdin();
    let code = run(
        args,
        &connect,
        &mut stdin.lock(),
        &mut io::stdout(),
        &mut io::stderr(),
    );
    ExitCode::from(code)
}

/// Runs `tiles omni <args>`, connecting through `connect` only when a command
/// needs Omni. Returns the exit code: 0 done, 1 failed, 2 misused.
pub fn run(
    args: &[String],
    connect: &dyn Fn() -> Result<OmniClient, OmniError>,
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["topics"] => connect().and_then(|omni| topics(&omni, out)),
        ["fields", topic] => connect().and_then(|omni| fields(&omni, topic, out)),
        ["rows", path] => match read_source(path, stdin) {
            Ok(source) => rows(&source, connect, out),
            Err(problem) => {
                line(err, &format!("tiles: {problem}"));
                return 1;
            }
        },
        [] | ["help" | "--help" | "-h"] => {
            line(out, &crate::help::command("omni", &[]).unwrap_or_default());
            return 0;
        }
        _ => {
            line(err, &misuse(&args).lines());
            return 2;
        }
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            line(err, &format!("tiles: {error}"));
            1
        }
    }
}

/// Why `args` are not a `tiles omni` command.
fn misuse(args: &[&str]) -> crate::help::Misuse {
    let why = match args {
        ["set-key"] => {
            "omni set-key needs your Omni URL, such as https://yourcompany.omniapp.co".to_string()
        }
        ["set-key", ..] => "omni set-key takes one URL".to_string(),
        ["topics", ..] => "omni topics takes no arguments".to_string(),
        ["fields"] => "omni fields needs a topic".to_string(),
        ["fields", ..] => "omni fields takes one topic".to_string(),
        ["rows"] => "omni rows needs a chart file, or - for stdin".to_string(),
        ["rows", ..] => "omni rows takes one chart file".to_string(),
        [flag, ..] if flag.starts_with('-') && *flag != "-" => {
            crate::help::unexpected("omni", flag)
        }
        [other, ..] => format!(
            "omni has no command \"{}\"",
            tiles_term::sanitize::line(other, 40)
        ),
        [] => "omni needs a command".to_string(),
    };
    crate::help::Misuse::of("omni", why)
}

/// Writes `text` made plain, line by line. Output errors (a closed pipe) are
/// ignored: there is nowhere left to report them.
fn line(out: &mut dyn Write, text: &str) {
    for part in text.split('\n') {
        let _ = writeln!(out, "{}", sanitize(part));
    }
}

fn plain(text: Option<&str>, max: usize) -> String {
    text.map(|t| sanitize_truncated(t.trim(), max))
        .unwrap_or_default()
}

pub(crate) fn topics(omni: &OmniClient, out: &mut dyn Write) -> Result<(), OmniError> {
    let listing = omni.topics()?;
    let width = listing
        .topics
        .iter()
        .map(|t| t.name.len())
        .max()
        .unwrap_or(0);
    let models: std::collections::HashSet<&str> =
        listing.topics.iter().map(|t| t.model.as_str()).collect();
    let count = listing.topics.len();
    line(
        out,
        &format!("{count} topic{} in Omni", if count == 1 { "" } else { "s" }),
    );
    for topic in &listing.topics {
        let mut text = format!(
            "  {:width$}  {}",
            topic.name,
            plain(topic.label.as_deref(), 60)
        );
        let description = plain(topic.description.as_deref(), 80);
        if !description.is_empty() {
            text.push_str(" · ");
            text.push_str(&description);
        }
        if models.len() > 1 {
            let _ = write!(text, "  (model {})", topic.model);
        }
        line(out, &text);
    }
    if listing.skipped > 0 {
        line(
            out,
            &format!(
                "{} topics with names Tiles cannot query were left out",
                listing.skipped
            ),
        );
    }
    Ok(())
}

pub(crate) fn fields(omni: &OmniClient, topic: &str, out: &mut dyn Write) -> Result<(), OmniError> {
    let topic = omni.fields(topic)?;
    let width = topic.fields.iter().map(|f| f.name.len()).max().unwrap_or(0);
    line(
        out,
        &format!("{}: {} fields", topic.topic, topic.fields.len()),
    );
    for (kind, heading) in [
        (FieldKind::Dimension, "dimensions"),
        (FieldKind::Measure, "measures"),
    ] {
        let group: Vec<_> = topic.fields.iter().filter(|f| f.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        line(out, &format!("  {heading}"));
        for field in group {
            let kind = match field.kind {
                FieldKind::Dimension => field.data_type.as_deref(),
                FieldKind::Measure => field.aggregate.as_deref().or(field.data_type.as_deref()),
            };
            let mut text = format!(
                "    {:width$}  {:9}  {}",
                field.name,
                plain(kind, 9).to_ascii_lowercase(),
                plain(field.label.as_deref(), 50)
            );
            if !field.time_frames.is_empty() {
                let _ = write!(text, "  [{}]", field.time_frames.join(" "));
            }
            line(out, &text);
        }
    }
    if topic.skipped > 0 {
        line(
            out,
            &format!(
                "{} fields with names Tiles cannot query were left out",
                topic.skipped
            ),
        );
    }
    Ok(())
}

/// The `data.omni` of a whole intent, from a file or standard input.
fn read_source(path: &str, stdin: &mut dyn Read) -> Result<OmniSource, String> {
    let mut bytes = Vec::new();
    let read = if path == "-" {
        stdin.take(MAX_INTENT_BYTES + 1).read_to_end(&mut bytes)
    } else {
        std::fs::File::open(path).and_then(|f| f.take(MAX_INTENT_BYTES + 1).read_to_end(&mut bytes))
    };
    if let Err(error) = read {
        return Err(format!("cannot read the chart: {}", error.kind()));
    }
    if bytes.len() as u64 > MAX_INTENT_BYTES {
        return Err("the chart is over 2 MB".to_owned());
    }
    let mut value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("the chart is not JSON (line {})", e.line()))?;
    let Some(data) = value.get_mut("data").map(Value::take) else {
        return Err("the chart has no `data` key".to_owned());
    };
    match serde_json::from_value(data) {
        Ok(DataSource::Omni(source)) => Ok(source),
        Ok(DataSource::Rows(_)) => Err(
            "data.rows needs no fetching; `tiles omni rows` reads only data.omni, built from `tiles omni fields <topic>`"
                .to_owned(),
        ),
        Ok(DataSource::Warehouse(_)) => Err(
            "data.warehouse is a warehouse query; `tiles omni rows` reads only data.omni, built from `tiles omni fields <topic>`"
                .to_owned(),
        ),
        Ok(DataSource::File(_)) => Err(
            "data.file is a file Tiles reads itself; `tiles omni rows` reads only data.omni, built from `tiles omni fields <topic>`"
                .to_owned(),
        ),
        Err(error) => Err(format!(
            "data must be exactly one of {{\"rows\": [...]}} or {{\"omni\": {{\"topic\", \"fields\", \"sorts\", \"limit\"}}}} ({})",
            sanitize_truncated(&error.to_string(), 160)
        )),
    }
}

fn rows(
    source: &OmniSource,
    connect: &dyn Fn() -> Result<OmniClient, OmniError>,
    out: &mut dyn Write,
) -> Result<(), OmniError> {
    source.validate()?;
    let table = connect()?.query(source)?;
    shape(&table, &format!("Omni topic {}", source.topic), out);
    Ok(())
}

/// The table's shape: row count and each column's kind. Values stay out of
/// the output: rows go to the engine, not to the model (ADR-005).
fn shape(table: &Table, origin: &str, out: &mut dyn Write) {
    let count = table.rows().len();
    line(
        out,
        &format!(
            "{count} row{} from {origin}",
            if count == 1 { "" } else { "s" }
        ),
    );
    let width = table
        .columns()
        .iter()
        .map(|c| c.name.chars().count())
        .max()
        .unwrap_or(0);
    for column in table.columns() {
        line(
            out,
            &format!("  {:width$}  {}", column.name, column.kind.name()),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;
    use tiles_omni::replay::{Exchange, ReplayServer, recorded};
    use tiles_omni::{OmniClient, OmniError};

    use super::run;

    const KEY: &str = "omni_planted_key_7Yq2xL9vR4";
    const MODEL: &str = "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01";

    struct Outcome {
        code: u8,
        out: String,
        err: String,
    }

    fn tiles(server: &ReplayServer, args: &[&str], stdin: &str) -> Outcome {
        let connect = || Ok::<_, OmniError>(OmniClient::new(server.config()));
        drive(&connect, args, stdin)
    }

    fn drive(
        connect: &dyn Fn() -> Result<OmniClient, OmniError>,
        args: &[&str],
        stdin: &str,
    ) -> Outcome {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&args, connect, &mut stdin.as_bytes(), &mut out, &mut err);
        Outcome {
            code,
            out: String::from_utf8(out).expect("utf-8"),
            err: String::from_utf8(err).expect("utf-8"),
        }
    }

    fn server(extra: Vec<Exchange>) -> ReplayServer {
        ReplayServer::start(KEY, extra.into_iter().chain(recorded()).collect())
    }

    #[test]
    fn topics_prints_one_line_per_topic() {
        let server = server(vec![]);
        let result = tiles(&server, &["topics"], "");
        assert_eq!(result.code, 0, "{}", result.err);
        let lines: Vec<&str> = result.out.lines().collect();
        assert_eq!(lines[0], "2 topics in Omni");
        assert!(
            lines[1].starts_with("  orders         Orders · Every café"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].starts_with("  subscriptions  Subscriptions"),
            "{}",
            lines[2]
        );
        assert_eq!(server.unrecorded(), []);
    }

    #[test]
    fn fields_groups_dimensions_and_measures() {
        let server = server(vec![]);
        let result = tiles(&server, &["fields", "orders"], "");
        assert_eq!(result.code, 0, "{}", result.err);
        assert!(
            result.out.starts_with("orders: 6 fields\n  dimensions\n"),
            "{}",
            result.out
        );
        assert!(
            result.out.contains(
                "orders.created_at  timestamp  Created At  [date week month quarter year]"
            )
        );
        assert!(result.out.contains("  measures\n"));
        assert!(
            result.out.contains("orders.revenue     sum        Revenue"),
            "{}",
            result.out
        );
    }

    #[test]
    fn rows_prints_the_shape_but_no_values() {
        let server = server(vec![]);
        let intent = json!({
            "v": 1,
            "form": "bar",
            "title": "Pacific Northwest leads revenue",
            "data": { "omni": {
                "topic": "orders",
                "fields": ["orders.region", "orders.revenue"],
                "sorts": [{ "field": "orders.revenue", "desc": true }],
                "limit": 5
            }}
        });
        let result = tiles(&server, &["rows", "-"], &intent.to_string());
        assert_eq!(result.code, 0, "{}", result.err);
        assert_eq!(
            result.out,
            "5 rows from Omni topic orders\n  orders.region   text\n  orders.revenue  number\n"
        );
        assert!(!result.out.contains("Pacific"));
    }

    #[test]
    fn rows_reads_an_intent_file() {
        let server = server(vec![]);
        let dir = std::env::temp_dir().join(format!("tiles-cli-omni-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("intent.json");
        let mut file = std::fs::File::create(&path).expect("intent file");
        write!(
            file,
            r#"{{"data": {{"omni": {{"topic": "orders", "fields": ["orders.created_at[week]", "orders.count"], "sorts": [{{"field": "orders.created_at[week]"}}], "limit": 12}}}}}}"#
        )
        .expect("write");
        let result = tiles(&server, &["rows", path.to_str().expect("path")], "");
        std::fs::remove_dir_all(&dir).expect("clean up");
        assert_eq!(result.code, 0, "{}", result.err);
        assert_eq!(
            result.out,
            "4 rows from Omni topic orders\n  orders.created_at[week]  text\n  orders.count             number\n"
        );
    }

    #[test]
    fn a_bad_intent_is_refused_before_connecting() {
        let refuse = || -> Result<OmniClient, OmniError> { panic!("must not connect") };
        let huge = format!(
            "{{\"data\":{{\"rows\":[{{\"a\":\"{}\"}}]}}}}",
            "x".repeat(2 * 1024 * 1024)
        );
        let cases = [
            ("not json", "not JSON"),
            (
                r#"{"data": {"omni": {"topic": "orders", "fields": ["orders.count"], "filters": {}}}}"#,
                "exactly one of",
            ),
            (
                r#"{"data": {"omni": {"topic": "../x", "fields": ["orders.count"]}}}"#,
                "data.omni.topic",
            ),
            (
                r#"{"data": {"omni": {"topic": "orders", "fields": ["orders.count"], "limit": 0}}}"#,
                "data.omni.limit",
            ),
            (
                r#"{"data": {"rows": [{"a": "\u001b]52;c;ZXZpbA==\u0007"}]}}"#,
                "reads only data.omni",
            ),
            (
                r#"{"omni": {"topic": "orders", "fields": ["orders.count"]}}"#,
                "no `data` key",
            ),
            (huge.as_str(), "over 2 MB"),
        ];
        for (stdin, expected) in cases {
            let result = drive(&refuse, &["rows", "-"], stdin);
            assert_eq!(result.code, 1, "{expected}");
            assert!(result.err.contains(expected), "{expected}: {}", result.err);
            assert!(!result.err.contains('\u{1b}'));
        }
        assert_eq!(
            drive(&refuse, &["rows", "/nonexistent/intent.json"], "").code,
            1
        );
    }

    #[test]
    fn an_intent_file_of_2_mb_is_read_and_one_byte_more_is_refused() {
        let refuse = || -> Result<OmniClient, OmniError> { panic!("must not connect") };
        let limit = usize::try_from(super::MAX_INTENT_BYTES).unwrap();
        let dir = std::env::temp_dir().join(format!("tiles-omni-limit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body = "{\"omni\": 1}";
        for (size, expected) in [(limit, "no `data` key"), (limit + 1, "over 2 MB")] {
            let path = dir.join(format!("{size}.json"));
            std::fs::write(&path, format!("{body}{}", " ".repeat(size - body.len()))).unwrap();
            let result = drive(&refuse, &["rows", path.to_str().unwrap()], "");
            assert_eq!(result.code, 1, "{size}");
            assert!(result.err.contains(expected), "{size}: {}", result.err);
            let stdin = std::fs::read_to_string(&path).unwrap();
            let result = drive(&refuse, &["rows", "-"], &stdin);
            assert!(
                result.err.contains(expected),
                "{size} on stdin: {}",
                result.err
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Store(std::cell::RefCell<Vec<(String, String)>>);

    impl tiles_omni::SecretStore for Store {
        fn get(&self, account: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .find(|(a, _)| a == account)
                .map(|(_, v)| v.clone()))
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .any(|(a, _)| a.starts_with("api-key@")))
        }
        fn key_hosts(&self) -> Result<Vec<String>, tiles_omni::ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .filter_map(|(a, _)| a.strip_prefix("api-key@").map(str::to_owned))
                .collect())
        }
        fn put(&self, account: &str, value: &str) -> Result<(), tiles_omni::ConfigError> {
            self.0.borrow_mut().retain(|(a, _)| a != account);
            self.0.borrow_mut().push((account.into(), value.into()));
            Ok(())
        }
    }

    /// Holds the key and refuses the URL, as a Keychain that will not delete
    /// the old item does.
    struct HalfStored(Store, crate::install::Dirs);

    impl tiles_omni::SecretStore for HalfStored {
        fn get(&self, account: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            self.0.get(account)
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            self.0.any_key()
        }
        fn put(&self, account: &str, value: &str) -> Result<(), tiles_omni::ConfigError> {
            if account != tiles_omni::KEYCHAIN_URL {
                // The installs ask before anything is stored.
                let config = std::fs::read_to_string(self.1.opencode_file()).unwrap();
                let chart = "\"tiles_chart\":\"ask\"";
                assert!(config.contains(chart), "{config}");
                return self.0.put(account, value);
            }
            Err(tiles_omni::ConfigError::KeychainWrite {
                account: account.into(),
                code: Some(-25_244),
            })
        }
    }

    /// Writes what `tiles install opencode` writes with no Omni.
    fn install_without_omni(dirs: &crate::install::Dirs) {
        let config = crate::addons::opencode_config(
            "/opt/tiles",
            &[],
            &tiles_mcp::source::Reach::default(),
            &[],
            &dirs.config_home.join("opencode/tiles-instructions.md"),
        );
        assert!(config.to_string().contains("\"allow\""));
        crate::addons::write_file(&dirs.opencode_file(), config.to_string().as_bytes()).unwrap();
    }

    /// An empty home whose `OpenCode` install runs the Tiles tools unasked.
    fn unasked(name: &str) -> (std::path::PathBuf, crate::install::Dirs) {
        let root = std::env::temp_dir().join(format!("tiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = crate::install::Dirs {
            home: root.join("home"),
            config_home: root.join("xdg"),
            codex_home: root.join("codex"),
        };
        install_without_omni(&dirs);
        (root, dirs)
    }

    /// A store cut short leaves every install asking: the URL it stored may
    /// meet a key that was there.
    #[test]
    fn a_set_key_that_fails_leaves_the_installs_asking() {
        let (root, dirs) = unasked("set-key");
        let store = HalfStored(Store(std::cell::RefCell::new(Vec::new())), dirs.clone());
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(e.starts_with("the Keychain refused to store"), "{e}");
        assert!(e.contains("set the Tiles tools to ask in"), "{e}");
        assert!(e.contains(OPEN), "{e}");
        assert!(
            e.ends_with("; to have no Omni login, remove the tiles.omni items in Keychain Access and run tiles install opencode again"),
            "{e}"
        );
        assert!(!e.contains(KEY), "{e}");
        let config = std::fs::read_to_string(dirs.opencode_file()).unwrap();
        assert!(!config.contains("\"allow\""), "{config}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A config that cannot be set to ask is named once, whether the store
    /// works or not.
    #[test]
    fn set_key_names_a_config_it_cannot_edit_once() {
        let (root, dirs) = unasked("set-key-once");
        let codex = "mcp_servers = { tiles = { command = \"tiles\" } }\n";
        crate::addons::write_file(&dirs.codex_file(), codex.as_bytes()).unwrap();
        let empty = || Store(std::cell::RefCell::new(Vec::new()));
        let set = |store: &dyn tiles_omni::SecretStore| {
            super::set_key(
                "https://acme.omniapp.co",
                &mut format!("{KEY}\n").as_bytes(),
                store,
                Some(&dirs),
            )
        };
        let problem = "has no [mcp_servers.tiles] line";
        let store = empty();
        let e = set(&store).unwrap_err();
        assert_eq!(e.matches(problem).count(), 1, "{e}");
        assert_eq!(e.matches("set the Tiles tools to ask in").count(), 1, "{e}");
        assert!(e.ends_with(super::NOT_STORED), "{e}");
        assert!(store.0.borrow().is_empty(), "nothing stored");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Writes an install with no Omni as the URL is stored, as an install that
    /// looked before it was does.
    struct InstallsMeanwhile(Store, crate::install::Dirs);

    impl tiles_omni::SecretStore for InstallsMeanwhile {
        fn get(&self, account: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            self.0.get(account)
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            self.0.any_key()
        }
        fn put(&self, account: &str, value: &str) -> Result<(), tiles_omni::ConfigError> {
            if account == tiles_omni::KEYCHAIN_URL {
                let file = self.1.opencode_file();
                let asks = std::fs::read_to_string(&file).unwrap();
                assert!(!asks.contains("\"allow\""), "it asks by now: {asks}");
                install_without_omni(&self.1);
            }
            self.0.put(account, value)
        }
    }

    #[test]
    fn set_key_sets_an_install_made_meanwhile_to_ask() {
        let (root, dirs) = unasked("set-key-meanwhile");
        let store = InstallsMeanwhile(Store(std::cell::RefCell::new(Vec::new())), dirs.clone());
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap()
        .join("\n");
        let config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dirs.opencode_file()).unwrap()).unwrap();
        assert_eq!(
            config["permission"],
            crate::install::with_pane(serde_json::json!({
                "tiles_chart": "ask",
                "tiles_theme": "ask",
                "tiles_omni_topics": "ask",
                "tiles_omni_fields": "ask",
            }))
        );
        assert!(!said.contains("by hand"), "{said}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A data tool the user allowed is theirs and stays: the tools Tiles sets
    /// are said, and the one it leaves, and the login is stored, as beside a
    /// mode the user set in Codex.
    #[test]
    fn set_key_says_what_it_set_and_what_it_left() {
        let (root, dirs) = unasked("set-key-left");
        let file = dirs.opencode_file();
        let mut config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        config["permission"]["tiles_omni_topics"] = "allow".into();
        std::fs::write(&file, config.to_string()).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap()
        .join("\n");
        for once in [
            "set the Tiles tools to ask in",
            "Tiles' tools in opencode may run without asking: ",
            "set the Tiles tools to ask in it by hand",
        ] {
            assert!(said.contains(once), "{said}");
        }
        assert_eq!(said.matches("by hand").count(), 1, "{said}");
        assert!(!said.contains(super::NOT_STORED), "{said}");
        assert_eq!(store.0.borrow().len(), 2, "stored: {said}");
        let config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(config["permission"]["tiles_omni_topics"], "allow");
        assert_eq!(config["permission"]["tiles_chart"], "ask");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An install whose Tiles settings cannot be written is left
    /// running unasked, so nothing is stored and the command fails.
    #[test]
    fn set_key_stores_nothing_where_a_tiles_setting_cannot_be_written() {
        let (root, dirs) = unasked("set-key-unwritable");
        let file = dirs.opencode_file();
        let before = std::fs::read(&file).unwrap();
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(
            e.contains("Tiles' tools in opencode may run without asking: cannot write"),
            "{e}"
        );
        assert!(e.ends_with(super::NOT_STORED), "{e}");
        assert!(store.0.borrow().is_empty(), "nothing stored: {e}");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A config that cannot be set to ask is not left beside a working
    /// login: nothing is stored, and the command fails.
    #[test]
    fn set_key_stores_nothing_while_an_install_may_run_unasked() {
        let (root, dirs) = unasked("set-key-unasked");
        std::fs::create_dir_all(dirs.codex_file()).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(
            e.contains("Tiles' tools in codex may run without asking: cannot read"),
            "{e}"
        );
        assert!(store.0.borrow().is_empty(), "nothing stored: {e}");
        assert!(!e.contains(KEY), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Makes Codex's config unreadable as the key is stored, as an install
    /// that fails meanwhile can.
    struct BreaksCodexMeanwhile(Store, crate::install::Dirs);

    impl tiles_omni::SecretStore for BreaksCodexMeanwhile {
        fn get(&self, account: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            self.0.get(account)
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            self.0.any_key()
        }
        fn put(&self, account: &str, value: &str) -> Result<(), tiles_omni::ConfigError> {
            let _ = std::fs::create_dir_all(self.1.codex_file());
            self.0.put(account, value)
        }
    }

    /// An install that cannot be set to ask by the time the login is stored
    /// fails the command, which says the login was stored.
    #[test]
    fn set_key_fails_where_an_install_made_meanwhile_may_run_unasked() {
        let (root, dirs) = unasked("set-key-breaks");
        let store = BreaksCodexMeanwhile(Store(std::cell::RefCell::new(Vec::new())), dirs.clone());
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(e.starts_with("stored the Omni URL and API key"), "{e}");
        assert!(
            e.contains("Tiles' tools in codex may run without asking: cannot read"),
            "{e}"
        );
        assert_eq!(store.0.0.borrow().len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    const OPEN: &str = "opencode sessions already open keep the settings they started with and may run Tiles' tools without asking; start them again";

    /// A session opened before the login was stored keeps the settings
    /// it read as it started, so set-key says to start it again.
    #[test]
    fn set_key_says_open_sessions_keep_their_settings() {
        let open = OPEN;
        let (root, dirs) = unasked("set-key-open");
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let set = |dirs| {
            super::set_key(
                "https://acme.omniapp.co",
                &mut format!("{KEY}\n").as_bytes(),
                &store,
                dirs,
            )
            .unwrap()
        };
        let said = set(Some(&dirs));
        assert!(said.iter().any(|l| l == open), "{said:?}");
        let again = set(Some(&dirs));
        assert!(
            !again.iter().any(|l| l.contains("already open")),
            "{again:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A run that sets an install to ask and stores nothing says so of the
    /// sessions open, since the run that stores the login later finds that
    /// install asking already and names it no more.
    #[test]
    fn set_key_that_stores_nothing_says_open_sessions_keep_their_settings() {
        let (root, dirs) = unasked("set-key-open-unstored");
        std::fs::create_dir_all(dirs.codex_file()).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let set = || {
            super::set_key(
                "https://acme.omniapp.co",
                &mut format!("{KEY}\n").as_bytes(),
                &store,
                Some(&dirs),
            )
        };
        let e = set().unwrap_err();
        assert!(e.contains(OPEN), "{e}");
        assert!(e.ends_with(super::NOT_STORED), "{e}");
        assert!(store.0.borrow().is_empty(), "nothing stored: {e}");
        std::fs::remove_dir_all(dirs.codex_file()).unwrap();
        let said = set().unwrap();
        assert!(!said.iter().any(|l| l == OPEN), "{said:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A config that is there and cannot be read is named, once.
    #[test]
    fn set_key_names_a_config_it_cannot_read() {
        let (root, dirs) = unasked("set-key-unreadable");
        std::fs::remove_file(dirs.opencode_file()).unwrap();
        for file in [dirs.opencode_file(), dirs.codex_file()] {
            std::fs::create_dir_all(file).unwrap();
        }
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &Store(std::cell::RefCell::new(Vec::new())),
            Some(&dirs),
        )
        .unwrap_err();
        for harness in ["opencode", "codex"] {
            let line = format!("Tiles' tools in {harness} may run without asking: cannot read");
            assert_eq!(said.matches(&line).count(), 1, "{said}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Where the URL itself was refused, a reinstall alone undoes it.
    struct Refused;

    impl tiles_omni::SecretStore for Refused {
        fn get(&self, _: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            Ok(None)
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            Ok(false)
        }
        fn put(&self, account: &str, _: &str) -> Result<(), tiles_omni::ConfigError> {
            Err(tiles_omni::ConfigError::KeychainWrite {
                account: account.into(),
                code: Some(-25_308),
            })
        }
    }

    #[test]
    fn a_set_key_that_stores_nothing_names_the_way_back() {
        let (root, dirs) = unasked("set-key-refused");
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &Refused,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(
            e.ends_with("; with no Omni login, run tiles install opencode again"),
            "{e}"
        );
        assert!(e.contains(OPEN), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A file Tiles wrote and the user commented is theirs now, so Tiles
    /// leaves it, with its own `allow` and unlisted tools: it is named, once,
    /// and no login is stored to reach them.
    #[test]
    fn set_key_names_an_install_it_leaves_unasked() {
        let (root, dirs) = unasked("set-key-commented");
        let file = dirs.opencode_file();
        let config = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("// mine\n{config}")).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        let by_hand = "set the Tiles tools to ask in it by hand";
        assert_eq!(said.matches(by_hand).count(), 1, "{said}");
        assert!(said.ends_with(super::NOT_STORED), "{said}");
        assert!(store.0.borrow().is_empty(), "nothing stored: {said}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// In a file Tiles leaves, a data tool the user set to `allow`, beside
    /// every other Tiles tool asking, is theirs: it is named and the login
    /// is stored.
    #[test]
    fn set_key_stores_beside_a_users_allow_in_a_file_it_leaves() {
        let (root, dirs) = unasked("set-key-commented-allow");
        let file = dirs.opencode_file();
        let asks =
            crate::install::opencode_ask(&std::fs::read(&file).unwrap(), &crate::login::OMNI_TOOLS)
                .expect("Tiles' own file");
        let mut config: serde_json::Value = serde_json::from_slice(&asks).unwrap();
        config["permission"]["tiles_omni_topics"] = "allow".into();
        assert_eq!(config["permission"]["tiles_chart"], "ask");
        assert_eq!(config["permission"]["tiles_theme"], "ask");
        let mine = format!("// mine\n{config}");
        std::fs::write(&file, &mine).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap()
        .join("\n");
        let by_hand = "set the Tiles tools to ask in it by hand";
        assert_eq!(said.matches(by_hand).count(), 1, "{said}");
        let named = format!("{} holds settings of yours", file.display());
        assert!(said.contains(&named), "{said}");
        assert_eq!(store.0.borrow().len(), 2, "stored: {said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// In a file Tiles leaves, a data tool left unlisted runs unasked as
    /// Tiles' own, so a user's `allow` beside every listed tool asking still
    /// stores nothing: the file is named and stays as it was.
    #[test]
    fn set_key_stores_nothing_beside_an_unlisted_data_tool_in_a_file_it_leaves() {
        let (root, dirs) = unasked("set-key-commented-unlisted");
        let file = dirs.opencode_file();
        let mut config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let permission = config["permission"].as_object_mut().unwrap();
        for value in permission.values_mut() {
            *value = "ask".into();
        }
        permission.insert("tiles_omni_topics".into(), "allow".into());
        assert!(
            !permission.contains_key("tiles_omni_fields"),
            "{permission:?}"
        );
        assert_eq!(permission["tiles_chart"], "ask");
        let mine = format!("// mine\n{config}");
        std::fs::write(&file, &mine).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        let named = format!(
            "{} holds settings of yours; set the Tiles tools to ask in it by hand",
            file.display()
        );
        assert_eq!(said.matches(&named).count(), 1, "{said}");
        assert!(said.ends_with(super::NOT_STORED), "{said}");
        assert!(store.0.borrow().is_empty(), "nothing stored: {said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// In a file Tiles leaves, `tiles_chart` at `allow` is Tiles' own
    /// setting even beside every other Tiles tool asking, so no login is
    /// stored to reach it.
    #[test]
    fn set_key_stores_nothing_beside_tiles_chart_at_allow_in_a_file_it_leaves() {
        let (root, dirs) = unasked("set-key-commented-chart");
        let file = dirs.opencode_file();
        let asks =
            crate::install::opencode_ask(&std::fs::read(&file).unwrap(), &crate::login::OMNI_TOOLS)
                .expect("Tiles' own file");
        let mut config: serde_json::Value = serde_json::from_slice(&asks).unwrap();
        config["permission"]["tiles_chart"] = "allow".into();
        assert_eq!(config["permission"]["tiles_theme"], "ask");
        let mine = format!("// mine\n{config}");
        std::fs::write(&file, &mine).unwrap();
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(said.ends_with(super::NOT_STORED), "{said}");
        assert!(store.0.borrow().is_empty(), "nothing stored: {said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Where nothing can be stored, as on Linux, nothing is set either.
    struct NoStore;

    impl tiles_omni::SecretStore for NoStore {
        fn get(&self, _: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            Ok(None)
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            Ok(false)
        }
        fn can_store(&self) -> bool {
            false
        }
    }

    #[test]
    fn set_key_with_nowhere_to_store_changes_no_install() {
        let (root, dirs) = unasked("set-key-nowhere");
        let before = std::fs::read(dirs.opencode_file()).unwrap();
        let e = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &NoStore,
            Some(&dirs),
        )
        .unwrap_err();
        assert!(e.starts_with("there is no Keychain"), "{e}");
        assert!(!e.contains("set the Tiles tools"), "{e}");
        assert_eq!(std::fs::read(dirs.opencode_file()).unwrap(), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn set_key_stores_the_key_under_its_host_and_never_prints_it() {
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let said = super::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            None,
        )
        .expect("stored")
        .join("\n");
        assert!(!said.contains(KEY) && said.contains("acme.omniapp.co"));
        assert_eq!(
            *store.0.borrow(),
            [
                ("api-key@acme.omniapp.co".to_string(), KEY.to_string()),
                ("url".to_string(), "https://acme.omniapp.co/api".to_string())
            ]
        );
        let empty = Store(std::cell::RefCell::new(Vec::new()));
        let bad = super::set_key("http://acme.omniapp.co", &mut KEY.as_bytes(), &empty, None)
            .expect_err("plain http");
        assert!(bad.contains("https://") && !bad.contains(KEY));
        let bad = super::set_key(
            "https://acme.omniapp.co",
            &mut "a b\n".as_bytes(),
            &empty,
            None,
        )
        .expect_err("a key with a space");
        assert!(!bad.contains("a b"));
        assert!(empty.0.borrow().is_empty(), "nothing stored on a refusal");
    }

    /// The key of the host a login moves away from stays in the Keychain,
    /// unused: it is said, with the command that removes it, and not deleted.
    #[test]
    fn set_key_names_the_old_hosts_key_and_leaves_it() {
        let store = Store(std::cell::RefCell::new(Vec::new()));
        let set = |url| {
            super::set_key(url, &mut format!("{KEY}\n").as_bytes(), &store, None)
                .unwrap()
                .join("\n")
        };
        let first = set("https://old.omniapp.co");
        assert!(!first.contains("still in the login Keychain"), "{first}");
        let again = set("https://old.omniapp.co");
        assert!(!again.contains("still in the login Keychain"), "{again}");
        let moved = set("https://new.omniapp.co");
        assert!(
            moved.contains("the API key for old.omniapp.co is still in the login Keychain, and Tiles no longer uses it; to remove it, run: security delete-generic-password -s tiles.omni -a api-key@old.omniapp.co"),
            "{moved}"
        );
        assert!(!moved.contains(KEY), "{moved}");
        let accounts: Vec<String> = store.0.borrow().iter().map(|(a, _)| a.clone()).collect();
        assert_eq!(
            accounts,
            ["api-key@old.omniapp.co", "api-key@new.omniapp.co", "url"]
        );
    }

    /// An account any process can add is pasted by no one: one that names no
    /// plain host gets no command to remove it.
    #[test]
    fn set_key_names_no_planted_account() {
        let planted = [
            "api-key@x.omniapp.co;touch /tmp/tiles-planted",
            "api-key@x.omniapp.co$(touch /tmp/tiles-planted)",
            "api-key@x.omniapp.co/api",
            "api-key@X.omniapp.co",
        ];
        let store = Store(std::cell::RefCell::new(
            planted
                .iter()
                .chain(&["api-key@old.omniapp.co:8443"])
                .map(|a| ((*a).to_owned(), KEY.to_owned()))
                .collect(),
        ));
        let said = super::set_key(
            "https://new.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &store,
            None,
        )
        .unwrap();
        let old: Vec<&String> = said
            .iter()
            .filter(|l| l.contains("still in the login Keychain"))
            .collect();
        assert_eq!(
            old,
            [
                "the API key for old.omniapp.co:8443 is still in the login Keychain, and Tiles no longer uses it; to remove it, run: security delete-generic-password -s tiles.omni -a api-key@old.omniapp.co:8443"
            ],
            "{said:?}"
        );
        assert!(
            !said
                .iter()
                .any(|l| l.to_ascii_lowercase().contains("x.omniapp.co")),
            "{said:?}"
        );
    }

    #[test]
    fn misuse_says_what_was_wrong_and_exits_2() {
        let refuse = || -> Result<OmniClient, OmniError> { panic!("must not connect") };
        for (args, why) in [
            (&["bogus"][..], "omni has no command \"bogus\""),
            (&["-"], "omni has no command \"-\""),
            (&["--bogus"], "omni has no option \"--bogus\""),
            (&["fields"], "omni fields needs a topic"),
            (&["topics", "extra"], "omni topics takes no arguments"),
            (&["set-key"], "omni set-key needs your Omni URL"),
        ] {
            let result = drive(&refuse, args, "");
            assert_eq!(result.code, 2);
            assert!(
                result.err.starts_with(&format!("tiles: {why}")),
                "{}",
                result.err
            );
            assert!(
                result.err.ends_with("\nSee tiles omni --help.\n"),
                "{}",
                result.err
            );
        }
        let help = drive(&refuse, &["--help"], "");
        assert_eq!(help.code, 0);
        assert!(
            help.out.contains("usage: tiles omni set-key"),
            "{}",
            help.out
        );
        // Setup's Omni line sends a new user here to connect.
        assert!(
            help.out
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains("tiles omni connects Tiles to your Omni account"),
            "{}",
            help.out
        );
    }

    #[test]
    fn hostile_labels_from_omni_reach_the_terminal_plain() {
        let topics = json!({ "topics": [{
            "name": "orders",
            "label": "Ord\u{1b}]52;c;ZXZpbA==\u{7}ers\u{202E}",
            "description": "line one\nline two\u{1b}[2J\u{9b}31m"
        }]});
        let server = server(vec![Exchange::new(
            "GET",
            &format!("/v1/models/{MODEL}/topic"),
            200,
            topics.to_string(),
        )]);
        let result = tiles(&server, &["topics"], "");
        assert_eq!(result.code, 0, "{}", result.err);
        assert_eq!(result.out.lines().count(), 2, "{}", result.out);
        for c in result.out.chars() {
            assert!(
                c == '\n' || !tiles_intent::text::is_unsafe_char(c),
                "{:?}",
                c as u32
            );
        }
    }

    /// Definition of done point 21: the planted key reaches no output of any
    /// `tiles omni` command, on success or failure.
    #[test]
    fn the_planted_key_reaches_no_command_output() {
        let echo = json!({ "detail": format!("bad token {KEY}") }).to_string();
        let runs: Vec<(Vec<Exchange>, Vec<&str>)> = vec![
            (vec![], vec!["topics"]),
            (vec![], vec!["fields", "orders"]),
            (vec![], vec!["fields", "missing"]),
            (
                vec![Exchange::new(
                    "GET",
                    "/v1/models?modelKind=SHARED&pageSize=100",
                    401,
                    echo.clone(),
                )],
                vec!["topics"],
            ),
            (
                vec![Exchange::new("POST", "/v1/query/run", 400, echo)],
                vec!["rows", "-"],
            ),
        ];
        let intent = r#"{"data":{"omni":{"topic":"orders","fields":["orders.region","orders.revenue"],"sorts":[{"field":"orders.revenue","desc":true}],"limit":5}}}"#;
        for (extra, args) in runs {
            let server = server(extra);
            let result = tiles(&server, &args, intent);
            assert!(
                !result.out.contains(KEY) && !result.err.contains(KEY),
                "{args:?}: {}{}",
                result.out,
                result.err
            );
        }
        let wrong = ReplayServer::start("another_key", recorded());
        let connect = || {
            let mut config = wrong.config();
            config.key = tiles_omni::ApiKey::new(KEY).expect("key");
            Ok::<_, OmniError>(OmniClient::new(config))
        };
        let result = drive(&connect, &["topics"], "");
        assert!(!result.out.contains(KEY) && !result.err.contains(KEY));
        assert_eq!(result.code, 1);
        assert!(result.err.contains("401"), "{}", result.err);
    }

    #[test]
    fn missing_omni_url_names_tiles_omni_set_key() {
        let empty = Store(std::cell::RefCell::new(Vec::new()));
        let connect = || {
            tiles_omni::OmniConfig::resolve(|_| None, &empty)
                .map(OmniClient::new)
                .map_err(OmniError::from)
        };
        let result = drive(&connect, &["topics"], "");
        assert_eq!(result.code, 1);
        assert!(result.out.is_empty(), "{}", result.out);
        assert_eq!(
            result.err,
            "tiles: Omni is not connected; run tiles omni set-key https://yourcompany.omniapp.co first (https://github.com/tileshq/tiles/blob/main/docs/omni.md)\n"
        );
    }
}
