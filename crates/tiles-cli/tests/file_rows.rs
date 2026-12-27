//! A chart that names a file in the working folder (ADR-170): `tiles
//! render` draws one from a CSV and one from a JSON lines file, `tiles
//! card`'s result keeps a file's values on this machine unless
//! `TILES_FILE_VALUES_TO_MODEL=1`, a path out of the folder is refused
//! in one line that names neither, and nothing is read with `HOME` unset or
//! empty.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A working folder of its own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tiles-file-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 24 five-minute windows of p50, p95 and p99 latency, as a command would
/// write them, with p95 peaking at 10:40.
fn latency_csv() -> String {
    let mut out = String::from("window,p50,p95,p99\n");
    for i in 0..24 {
        let minutes = 9 * 60 + 5 * i;
        let peak = if i == 20 { 180.0 } else { 0.0 };
        let p50 = 41.0 + f64::from(i % 3);
        let p95 = 96.0 + f64::from(i % 5) * 2.0 + peak;
        let _ = std::fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "{:02}:{:02},{p50},{p95},{}\n",
                minutes / 60,
                minutes % 60,
                p95 * 1.6
            ),
        );
    }
    out
}

/// Requests a minute by service, one JSON object a line.
fn requests_jsonl() -> String {
    [
        ("api", 8231),
        ("web", 9),
        ("worker", 6),
        ("billing", 3),
        ("search", 2),
    ]
    .iter()
    .fold(String::new(), |mut out, (service, n)| {
        out.push_str(&serde_json::json!({ "service": service, "requests": n }).to_string());
        out.push('\n');
        out
    })
}

fn render(dir: &Path, chart: &serde_json::Value, png: &str) -> Output {
    let intent = dir.join("chart.json");
    std::fs::write(&intent, chart.to_string()).unwrap();
    Command::new(TILES)
        .current_dir(dir)
        .args(["render", "chart.json", "-o", png])
        .args(["--theme", "light", "--scale", "0.5"])
        .output()
        .unwrap()
}

fn latency_chart(path: &str) -> serde_json::Value {
    serde_json::json!({
        "v": 1, "form": "multi-line", "title": "p95 latency spiked at 10:40",
        "claim": { "kind": "change", "tone": "bad" },
        "fields": { "x": "window", "y": ["p50", "p95", "p99"] },
        "highlight": ["p95"],
        "data": { "file": { "path": path } }
    })
}

fn requests_chart(path: &str) -> serde_json::Value {
    serde_json::json!({
        "v": 1, "form": "bar", "title": "api took the most requests a minute",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "service", "y": "requests" },
        "highlight": ["api"],
        "data": { "file": { "path": path } }
    })
}

#[test]
fn a_chart_naming_a_csv_and_one_naming_a_json_lines_file_draw() {
    let dir = Folder::new("draw");
    std::fs::write(dir.0.join("out/latency.csv"), latency_csv()).unwrap();
    std::fs::write(dir.0.join("out/requests.jsonl"), requests_jsonl()).unwrap();
    for (chart, png) in [
        (latency_chart("out/latency.csv"), "latency.png"),
        (requests_chart("out/requests.jsonl"), "requests.png"),
    ] {
        let out = render(&dir.0, &chart, png);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{png}: {stderr}");
        let bytes = std::fs::read(dir.0.join(png)).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"), "{png}");
    }
}

#[test]
fn render_refuses_a_path_out_of_the_folder_in_one_line() {
    let dir = Folder::new("out");
    let work = dir.0.join("out");
    std::fs::write(dir.0.join("latency.csv"), latency_csv()).unwrap();
    let out = render(&work, &latency_chart("../latency.csv"), "x.png");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(
        stderr.contains("data.file.path: is outside the working folder"),
        "{stderr}"
    );
    assert!(!stderr.contains(&*dir.0.to_string_lossy()), "{stderr}");
    assert!(!work.join("x.png").exists());
}

fn card(dir: &Path, chart: &serde_json::Value, share: bool) -> serde_json::Value {
    card_with(dir, chart, |command| {
        if share {
            command.env("TILES_FILE_VALUES_TO_MODEL", "1");
        }
    })
}

/// `tiles card` on `chart` in `dir`, its command changed by `edit`.
fn card_with(
    dir: &Path,
    chart: &serde_json::Value,
    edit: impl FnOnce(&mut Command),
) -> serde_json::Value {
    std::fs::write(dir.join("chart.json"), chart.to_string()).unwrap();
    let mut command = Command::new(TILES);
    command
        .current_dir(dir)
        .args(["card", "chart.json"])
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env("TILES_DRAW", "text")
        .env_remove("TILES_SESSION")
        .env_remove("TILES_FILE_VALUES_TO_MODEL");
    edit(&mut command);
    let out = command.output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_file_cards_values_reach_the_model_only_when_the_user_opted_in() {
    let dir = Folder::new("values");
    std::fs::write(dir.0.join("requests.jsonl"), requests_jsonl()).unwrap();
    let chart = requests_chart("requests.jsonl");
    let kept = card(&dir.0, &chart, false);
    assert_eq!(kept["ok"], true, "{kept}");
    let text = kept["text"].as_str().unwrap();
    assert!(
        text.contains(
            "The rows came from a local file, so the values on the card stay on this machine"
        ),
        "{text}"
    );
    let value = |t: &str| t.contains("8231") || t.contains("8,231") || t.contains("8.23K");
    assert!(!value(text), "a value reached the result: {text}");
    let shared = card(&dir.0, &chart, true);
    let text = shared["text"].as_str().unwrap();
    assert!(text.contains("Values on the card:"), "{text}");
    assert!(value(text), "{text}");
}

#[test]
fn card_refuses_a_fifo_without_hanging() {
    let dir = Folder::new("fifo");
    let made = Command::new("mkfifo")
        .arg(dir.0.join("rows.csv"))
        .status()
        .unwrap();
    assert!(made.success());
    let refused = card(&dir.0, &requests_chart("rows.csv"), false);
    assert_eq!(refused["ok"], false, "{refused}");
    let error = refused["error"].as_str().unwrap();
    assert!(error.contains("named pipe"), "{error}");
}

#[test]
fn card_reads_no_file_with_home_unset_or_empty() {
    let dir = Folder::new("no-home");
    std::fs::write(dir.0.join("requests.jsonl"), requests_jsonl()).unwrap();
    let chart = requests_chart("requests.jsonl");
    let unset = card_with(&dir.0, &chart, |command| {
        command.env_remove("HOME");
    });
    let empty = card_with(&dir.0, &chart, |command| {
        command.env("HOME", "");
    });
    for (case, refused) in [("unset", unset), ("empty", empty)] {
        assert_eq!(refused["ok"], false, "{case}: {refused}");
        let error = refused["error"].as_str().unwrap();
        assert!(
            error.contains("data.file.path: is not read while the home folder is unknown"),
            "{case}: {error}"
        );
    }
    let home = Folder::new("no-home-elsewhere");
    let read = card_with(&dir.0, &chart, |command| {
        command.env("HOME", &home.0);
    });
    assert_eq!(read["ok"], true, "{read}");
}

/// The same chart with the path as text under `data.file`, which is read
/// as `data.file.path` (ADR-207).
fn bare(mut chart: serde_json::Value) -> serde_json::Value {
    let path = chart["data"]["file"]["path"].take();
    chart["data"]["file"] = path;
    chart
}

/// A path sent as text under `data.file` is the path, and meets every rule
/// a path under `data.file.path` meets: it draws the same picture, a path
/// out of the folder, a hidden file and a named pipe are refused in the
/// same words, the values stay on this machine, and nothing is read while
/// the home folder is unknown (ADR-170, ADR-207).
#[test]
fn a_path_sent_as_text_meets_every_rule_of_a_file_source() {
    let dir = Folder::new("bare");
    let work = dir.0.join("out");
    std::fs::write(dir.0.join("latency.csv"), latency_csv()).unwrap();
    std::fs::write(work.join("latency.csv"), latency_csv()).unwrap();
    std::fs::write(work.join(".latency.csv"), latency_csv()).unwrap();
    std::fs::write(work.join("requests.jsonl"), requests_jsonl()).unwrap();
    // It draws what the object form draws.
    let object = render(&work, &latency_chart("latency.csv"), "object.png");
    let text = render(&work, &bare(latency_chart("latency.csv")), "text.png");
    assert!(object.status.success() && text.status.success());
    assert_eq!(
        std::fs::read(work.join("text.png")).unwrap(),
        std::fs::read(work.join("object.png")).unwrap()
    );
    // Each refusal of a path is the object form's, word for word.
    let outside = dir.0.join("latency.csv");
    for path in [
        "../latency.csv",
        outside.to_str().unwrap(),
        ".latency.csv",
        "missing.csv",
        "latency.txt",
    ] {
        let said = |chart: &serde_json::Value| {
            let out = render(&work, chart, "x.png");
            assert!(!out.status.success(), "{path}");
            String::from_utf8_lossy(&out.stderr).into_owned()
        };
        let text = said(&bare(latency_chart(path)));
        assert_eq!(text, said(&latency_chart(path)), "{path}");
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("data.file.path: "), "{text}");
        assert!(!text.contains(&*dir.0.to_string_lossy()), "{text}");
        assert!(!work.join("x.png").exists(), "{path}");
    }
    // The values stay on this machine, as the object form's do.
    let chart = bare(requests_chart("requests.jsonl"));
    let kept = card(&work, &chart, false);
    assert_eq!(kept["ok"], true, "{kept}");
    let text = kept["text"].as_str().unwrap();
    assert!(
        text.contains(
            "The rows came from a local file, so the values on the card stay on this machine"
        ),
        "{text}"
    );
    assert!(
        text.contains("Tiles read the text under data.file as data.file.path"),
        "{text}"
    );
    assert!(
        !(text.contains("8231") || text.contains("8,231") || text.contains("8.23K")),
        "a value reached the result: {text}"
    );
    // Nothing is read while the home folder is unknown.
    let refused = card_with(&work, &chart, |command| {
        command.env_remove("HOME");
    });
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        refused["error"]
            .as_str()
            .unwrap()
            .contains("data.file.path: is not read while the home folder is unknown"),
        "{refused}"
    );
    // A named pipe is refused without being opened.
    let made = Command::new("mkfifo")
        .arg(work.join("pipe.csv"))
        .status()
        .unwrap();
    assert!(made.success());
    let refused = card(&work, &bare(requests_chart("pipe.csv")), false);
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("named pipe"),
        "{refused}"
    );
}
