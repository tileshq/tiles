//! The shell wiring (ADR-069): after `tiles setup`, a `claude`, `codex`,
//! `opencode` or `pi` typed at an interactive zsh, bash or fish prompt starts
//! through `tiles run`, so the card draws inline without a per-session
//! command.
//!
//! For zsh and bash, setup writes Tiles' own [`script`] to `shell.sh` in the
//! Tiles config directory and appends two lines ([`block`]) to each startup
//! file it wires ([`startup_files`]). For fish it writes [`fish`] to
//! `fish/conf.d/tiles.fish`, which fish reads by itself, so no file of the
//! user's changes. Each script records the `tiles` that ran setup, as
//! installed ([`installed`]), and defines one function per harness on
//! `PATH` when setup ran ([`found`]), except a `pi` whose `--version`
//! answered as another program ([`answers_as_pi`]), which keeps its name.
//! The function runs
//! `<that tiles> run --from-shell <harness>` when standard input and output
//! are a terminal, that file is executable and no `tiles run` is already
//! around the shell, and the harness itself otherwise. `tiles run
//! --from-shell` starts the harness untouched for the uses [`steps_aside`]
//! names, and when Tiles fails before the harness starts; a harness not on
//! `PATH` gets the shell's own `command not found` line and status 127.
//!
//! When the folder of `tiles` is not on `PATH`, setup also writes
//! [`path_file`] to `path.sh` beside `shell.sh`, read by its own two lines
//! ([`path_block`]) in each zsh and bash startup file it wires, and
//! [`fish_path_file`] to `fish/conf.d/tiles-path.fish`, so `tiles` runs by
//! name in a new terminal tab.
//!
//! [`undo`], behind `tiles shell off`, removes exactly the bytes setup
//! appended for the harnesses, deletes a startup file setup created, and
//! deletes Tiles' own scripts. It leaves the files and lines that put
//! `tiles` on `PATH`, so turning the harness wiring off never takes the
//! `tiles` command away. It also records in the settings file that the
//! shell is off (ADR-192), so `tiles setup --auto`, which every install and
//! update runs, wires no harness again ([`Plan::off`]); `tiles shell on`
//! forgets that and wires the shell as setup does.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use crate::harness::Harness;
use crate::install::Dirs;

/// Usage of `tiles shell`.
pub const USAGE: &str = "tiles shell <off|on> [--dry-run]";

/// The first line of every block setup appends, and of each Tiles script.
const MARK: &str = "# Added by tiles setup:";

/// The first line of the files, and of the block, that put `tiles` on
/// `PATH`. It does not hold [`MARK`], so the harness wiring's checks never
/// read it as theirs.
const PATH_MARK: &str = "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it";

/// What starts the line of the zsh and bash script that records `tiles`.
const SH_TILES: &str = "\n  local tiles=";

/// What starts the line of the fish script that records `tiles`.
const FISH_TILES: &str = "\n    set -l tiles ";

/// `p` as one single-quoted zsh or bash word.
fn sh_word(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// `p` as one single-quoted fish word.
fn fish_word(p: &Path) -> String {
    format!(
        "'{}'",
        p.display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('\'', "\\'")
    )
}

/// The folder of `tiles` Tiles can put on `PATH`, so `tiles` runs by name
/// in a new terminal tab: `None` for one with no absolute folder, or one
/// whose name holds `:`, which `PATH` cannot name.
#[must_use]
pub fn folder(tiles: &Path) -> Option<&Path> {
    tiles
        .parent()
        .filter(|d| d.is_absolute() && !d.as_os_str().to_string_lossy().contains(':'))
}

/// The zsh and bash line that puts `dir` at the front of `PATH` when `PATH`
/// does not name it, so a script read twice names it once.
fn sh_path(dir: Option<&Path>) -> String {
    dir.map(sh_word).map_or_else(String::new, |d| {
        format!("case \":$PATH:\" in *:{d}:*) ;; *) export PATH={d}\":$PATH\" ;; esac\n")
    })
}

/// The fish line that does what [`sh_path`] does, with no universal
/// variable, so deleting the file undoes it.
fn fish_path(dir: Option<&Path>) -> String {
    dir.map(fish_word).map_or_else(String::new, |d| {
        format!("contains -- {d} $PATH; or set -gx PATH {d} $PATH\n")
    })
}

/// `path.sh`, which puts `dir`, the [`folder`] of `tiles`, on `PATH` for
/// zsh and bash; [`path_block`] reads it.
#[must_use]
pub fn path_file(dir: &Path) -> String {
    format!(
        "{PATH_MARK}.\n# The case line puts the folder of tiles on PATH when PATH does not name it.\n{}",
        sh_path(Some(dir))
    )
}

/// `tiles-path.fish`, which puts `dir` on `PATH` for fish, which reads it
/// by itself.
#[must_use]
pub fn fish_path_file(dir: &Path) -> String {
    format!(
        "{PATH_MARK}.\n# The contains line puts the folder of tiles on PATH.\n{}",
        fish_path(Some(dir))
    )
}

/// The two lines that read `path`, the [`path_file`], appended to a
/// startup file; with `bash_only`, only bash reads it.
#[must_use]
pub fn path_block(path: &Path, bash_only: bool) -> String {
    let quoted = sh_word(path);
    let bash = if bash_only {
        "[ -n \"$BASH_VERSION\" ] && "
    } else {
        ""
    };
    format!("{PATH_MARK}\nif {bash}[ -r {quoted} ]; then . {quoted}; fi\n")
}

/// The folder a Tiles harness script, `text`, puts on `PATH` itself, as a
/// script [`refresh`] brought up from v0.3.0 does.
fn added(text: &str) -> Option<PathBuf> {
    let tiles = recorded(text).filter(|_| text.starts_with(MARK))?;
    let dir = folder(&tiles)?;
    (text.contains(&sh_path(Some(dir))) || text.contains(&fish_path(Some(dir))))
        .then(|| dir.to_path_buf())
}

/// The zsh and bash script, `shell.sh` in the Tiles config directory, which
/// runs `tiles` for each of `harnesses`, and puts `path` on `PATH` when
/// given: only for a script [`refresh`] brings up from v0.3.0, whose
/// startup files read no [`path_file`]. `function name {` keeps an alias of
/// the same name, which a shell expands before a `name()` definition, from
/// breaking the file.
#[must_use]
pub fn script(tiles: &Path, harnesses: &[Harness], path: Option<&Path>) -> String {
    let mut out = format!(
        r#"{MARK} each harness below, typed at an interactive
# prompt, starts through `tiles run`, which draws chart cards in this terminal.
# `command claude` skips Tiles once; `tiles shell off` removes this file and
# the lines that read it.{note}
{line}function __tiles_start {{{SH_TILES}{tiles}
  if [ -t 0 ] && [ -t 1 ] && [ -z "${{TILES_RUN-}}" ] && [ -f "$tiles" ] && [ -x "$tiles" ]; then
    "$tiles" run --from-shell "$@"
  else
    command "$@"
  fi
}}
"#,
        tiles = sh_word(tiles),
        note = if path.is_some() {
            " The case line puts the folder of tiles on PATH."
        } else {
            ""
        },
        line = sh_path(path)
    );
    for h in harnesses {
        let _ = writeln!(
            out,
            "function {0} {{ __tiles_start {0} \"$@\"; }}",
            h.name()
        );
    }
    out
}

/// The fish script, `fish/conf.d/tiles.fish` in the XDG config directory,
/// which runs `tiles` for each of `harnesses`, and puts `path` on `PATH`
/// when given, as [`script`] does.
#[must_use]
pub fn fish(tiles: &Path, harnesses: &[Harness], path: Option<&Path>) -> String {
    let mut out = format!(
        r#"{MARK} each harness below, typed at an interactive
# prompt, starts through `tiles run`, which draws chart cards in this terminal.
# `command claude` skips Tiles once; `tiles shell off` removes this file.{note}
{line}function __tiles_start{FISH_TILES}{tiles}
    if isatty stdin; and isatty stdout; and test -z "$TILES_RUN"; and test -f $tiles; and test -x $tiles
        command $tiles run --from-shell $argv
    else
        command $argv
    end
end
"#,
        tiles = fish_word(tiles),
        note = if path.is_some() {
            "\n# The contains line puts the folder of tiles on PATH."
        } else {
            ""
        },
        line = fish_path(path)
    );
    for h in harnesses {
        let _ = writeln!(
            out,
            "function {0}\n    __tiles_start {0} $argv\nend",
            h.name()
        );
    }
    out
}

/// The harnesses a script [`script`] or [`fish`] wrote defines a function
/// for.
fn defined(text: &str) -> Vec<Harness> {
    Harness::ALL
        .into_iter()
        .filter(|h| {
            text.contains(&format!("\nfunction {} {{", h.name()))
                || text.contains(&format!("\nfunction {}\n", h.name()))
        })
        .collect()
}

/// The harnesses on `PATH`, with `pi` told apart by its `--version` answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// Those the scripts define a function for: every harness on `PATH`
    /// but a `pi` that answered as another program.
    pub harnesses: Vec<Harness>,
    /// A `pi` that answered `--version` as another program, which the
    /// scripts leave alone.
    pub others: Vec<Harness>,
    /// A `pi` that gave no `--version` answer in time, or failed, and is
    /// wired anyway.
    pub unanswered: Vec<Harness>,
}

/// Whether `answer`, a `--version` answer, is Pi's: a line `1.4.0`, the
/// version `X.Y.Z`. The digits-of-pi `pi`'s `pi (cln) 1.3` is not Pi's.
#[must_use]
pub fn answers_as_pi(answer: &str) -> bool {
    let version = |w: &str| {
        let w = w.strip_prefix('v').unwrap_or(w);
        let core = w.split(['-', '+']).next().unwrap_or_default();
        let parts: Vec<&str> = core.split('.').collect();
        crate::opencode::version_of(w).as_deref() == Some(w)
            && parts.len() == 3
            && parts
                .iter()
                .all(|p| (1..=6).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()))
    };
    answer.lines().any(
        |line| match line.split_whitespace().collect::<Vec<_>>()[..] {
            [v] => version(v),
            _ => false,
        },
    )
}

/// The harnesses on this machine's `PATH`. Only `pi`, a common name for
/// other programs, is asked its `--version`, within
/// [`crate::opencode::ask`]'s patience; `claude`, `codex` and `opencode`
/// count by name.
#[must_use]
pub fn found() -> Found {
    let mut out = Found::default();
    for h in Harness::ALL {
        let Some(path) = crate::which(h.name()) else {
            continue;
        };
        if h == Harness::Pi {
            match crate::opencode::ask(&path, "--version") {
                Some(answer) if !answers_as_pi(&answer) => {
                    out.others.push(h);
                    continue;
                }
                Some(_) => {}
                None => out.unanswered.push(h),
            }
        }
        out.harnesses.push(h);
    }
    out
}

/// `harnesses` typed in a new terminal (`tab` adds to it), starting `how`.
#[must_use]
pub fn typed(harnesses: &[Harness], tab: &str, how: &str) -> String {
    let names: Vec<&str> = harnesses.iter().map(|h| h.name()).collect();
    match names.as_slice() {
        [] => "no coding tool Tiles supports was on PATH; tiles setup adds one installed later"
            .to_string(),
        [one] => format!("{one} typed in a new terminal{tab} starts {how}"),
        _ => format!(
            "{} typed in a new terminal{tab} start {how}",
            crate::setup::listed(&names)
        ),
    }
}

/// The `tiles` a script [`script`] or [`fish`] wrote runs, read back from
/// its quoted word.
fn recorded(text: &str) -> Option<PathBuf> {
    if let Some((_, rest)) = text.split_once(SH_TILES) {
        let mut rest = rest.strip_prefix('\'')?;
        let mut out = String::new();
        loop {
            let end = rest.find('\'')?;
            out.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(more) => {
                    out.push('\'');
                    rest = more;
                }
                None => return Some(out.into()),
            }
        }
    }
    let (_, rest) = text.split_once(FISH_TILES)?;
    let mut chars = rest.strip_prefix('\'')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '\'' => return Some(out.into()),
            '\\' => match chars.next()? {
                c @ ('\\' | '\'') => out.push(c),
                c => {
                    out.push('\\');
                    out.push(c);
                }
            },
            c => out.push(c),
        }
    }
}

/// Whether `p` is a file the shell can run.
pub(crate) fn runnable(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `this`, the running `tiles`, as installed: the first `tiles` in `path`, a
/// `PATH` value, that is the same file, such as Homebrew's link in its `bin`
/// rather than the versioned file it points to; else `this` itself.
#[must_use]
pub fn installed(path: &OsStr, this: &Path) -> PathBuf {
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    let Some(here) = id(this) else {
        return this.to_path_buf();
    };
    std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join("tiles"))
        .find(|p| id(p) == Some(here))
        .unwrap_or_else(|| this.to_path_buf())
}

/// [`installed`] for the running `tiles` and this process's `PATH`.
#[must_use]
pub fn this_tiles() -> PathBuf {
    installed(
        &std::env::var_os("PATH").unwrap_or_default(),
        &crate::this_tiles(),
    )
}

/// A shell setup can wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// zsh.
    Zsh,
    /// bash.
    Bash,
    /// fish.
    Fish,
}

impl Kind {
    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Kind::Zsh => "zsh",
            Kind::Bash => "bash",
            Kind::Fish => "fish",
        }
    }
}

/// One change setup makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// Write Tiles' own script.
    Write(PathBuf, String),
    /// Append [`block`] to a startup file of the user's, creating it when
    /// missing.
    Append(PathBuf, String),
}

impl Edit {
    /// The change in words, for `--verbose` and `--dry-run`.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Edit::Write(path, _) => format!("write {}", path.display()),
            Edit::Append(path, _) => format!("add 2 lines to the end of {}", path.display()),
        }
    }
}

/// Where the shell wiring stands on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The shells it covers, wired now or after [`Plan::edits`].
    pub shells: Vec<Kind>,
    /// The files that read Tiles' script, or will once the edits run; with
    /// the shell off ([`Plan::off`]), those that read only its `PATH` file.
    pub files: Vec<PathBuf>,
    /// The changes still to make; none when everything is wired.
    pub edits: Vec<Edit>,
    /// Startup files whose Tiles lines were changed by hand, left as they are.
    pub left: Vec<PathBuf>,
    /// The `tiles` Tiles' script on disk runs, `None` when there is none.
    pub recorded: Option<PathBuf>,
    /// The shells a new terminal already starts through Tiles, each with the
    /// files that read its script: every startup file of the shell holds
    /// the block and the script is there.
    pub wired: Vec<(Kind, PathBuf)>,
    /// The `tiles` the scripts run once the edits are made.
    pub tiles: PathBuf,
    /// The harnesses the scripts get a function for: those on `PATH` but a
    /// `pi` that answered as another program.
    pub harnesses: Vec<Harness>,
    /// A `pi` on `PATH` that answered as another program, which gets no
    /// function.
    pub others: Vec<Harness>,
    /// A `pi` on `PATH` that gave no `--version` answer, wired anyway.
    pub unanswered: Vec<Harness>,
    /// The harnesses Tiles' script on disk defines a function for.
    pub commands: Vec<Harness>,
    /// The [`folder`] of `tiles` when `PATH` here does not name it: the
    /// edits put it on `PATH` in a new terminal tab.
    pub path: Option<PathBuf>,
    /// How to put [`Plan::path`] on `PATH` by hand, for the startup file of
    /// the login shell, when the scripts do not.
    pub hint: Option<String>,
    /// Whether a new terminal tab starts one of [`Plan::reached`], so reads
    /// what the edits put on `PATH`: not for a tcsh or other login shell,
    /// nor one with a startup file that holds changed Tiles lines.
    pub reaches_login: bool,
    /// Whether the startup file [`Plan::hint`] names gets the edits' `PATH`
    /// lines: the last startup file of the login shell, unless it holds
    /// changed Tiles lines.
    pub hint_written: bool,
    /// The shells with a startup file in [`Plan::files`], so whose new
    /// terminal tab reads what the edits put on `PATH`.
    pub reached: Vec<Kind>,
}

impl Plan {
    /// The plan for a shell `tiles shell off` turned off (ADR-192): only the
    /// edits that put the folder of `tiles` on `PATH`, which `tiles shell
    /// off` keeps too, so no startup file reads Tiles' script and no
    /// script of it is written. [`Plan::files`] stays: the files whose
    /// `PATH` lines put [`Plan::path`] on `PATH`, made now or kept.
    #[must_use]
    pub fn off(mut self) -> Self {
        self.edits.retain(|e| match e {
            Edit::Write(_, text) | Edit::Append(_, text) => text.starts_with(PATH_MARK),
        });
        self.wired.clear();
        self.left.clear();
        self
    }

    /// The shells the edits wire: those not wired yet, or every shell when
    /// the edits only rewrite the scripts.
    #[must_use]
    pub fn to_wire(&self) -> Vec<Kind> {
        let pending: Vec<Kind> = self
            .shells
            .iter()
            .copied()
            .filter(|k| !self.wired.iter().any(|(w, _)| w == k))
            .collect();
        if pending.is_empty() {
            self.shells.clone()
        } else {
            pending
        }
    }
}

/// Where the wiring's files are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// Tiles' zsh and bash script.
    pub script: PathBuf,
    /// Tiles' fish script.
    pub fish: PathBuf,
    /// The [`path_file`], beside the zsh and bash script.
    pub path_sh: PathBuf,
    /// The [`fish_path_file`], beside the fish script.
    pub path_fish: PathBuf,
    /// zsh's startup file.
    pub zshrc: PathBuf,
    /// The startup file of a bash that is not a login shell.
    pub bashrc: PathBuf,
    /// The files a login bash reads the first of that exists:
    /// `.bash_profile`, `.bash_login`, `.profile`.
    pub bash_login: [PathBuf; 3],
    /// fish's config directory.
    pub fish_dir: PathBuf,
}

impl Places {
    /// From the environment: the Tiles config directory as
    /// `tiles_mcp::settings::path` finds it, `ZDOTDIR`, and `dirs`.
    #[must_use]
    pub fn new(dirs: &Dirs, env: &dyn Fn(&str) -> Option<String>) -> Self {
        let config = tiles_mcp::settings::path(env)
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| dirs.config_home.join("tiles"));
        let zdotdir = env("ZDOTDIR")
            .filter(|d| !d.is_empty())
            .map_or_else(|| dirs.home.clone(), PathBuf::from);
        Self {
            script: config.join("shell.sh"),
            fish: dirs.config_home.join("fish/conf.d/tiles.fish"),
            path_sh: config.join("path.sh"),
            path_fish: dirs.config_home.join("fish/conf.d/tiles-path.fish"),
            zshrc: zdotdir.join(".zshrc"),
            bashrc: dirs.home.join(".bashrc"),
            bash_login: [
                dirs.home.join(".bash_profile"),
                dirs.home.join(".bash_login"),
                dirs.home.join(".profile"),
            ],
            fish_dir: dirs.config_home.join("fish"),
        }
    }

    /// The block for `rc`: guarded by `BASH_VERSION` in `.profile`, which
    /// `sh` reads too.
    fn block(&self, rc: &Path) -> String {
        block(&self.script, rc == self.bash_login[2])
    }

    /// The [`path_block`] for `rc`, guarded the same way.
    fn path_block(&self, rc: &Path) -> String {
        path_block(&self.path_sh, rc == self.bash_login[2])
    }

    /// Whether a Tiles file here puts a folder on `PATH`: a [`path_file`]
    /// or [`fish_path_file`], or a harness script [`refresh`] brought up
    /// from v0.3.0. Once one does, setup keeps the folder of `tiles` there
    /// whatever `PATH` holds, since that `PATH` may hold it only through
    /// Tiles.
    #[must_use]
    pub fn keeps_path(&self) -> bool {
        let read = |p: &Path| fs::read_to_string(p).ok();
        [&self.path_sh, &self.path_fish]
            .into_iter()
            .any(|p| read(p).is_some_and(|t| t.starts_with(PATH_MARK)))
            || [&self.script, &self.fish]
                .into_iter()
                .any(|p| read(p).as_deref().and_then(added).is_some())
    }

    /// Whether a Tiles file here puts `dir` on `PATH` in a new terminal
    /// tab of `shell`: its [`fish_path_file`] for fish, else its
    /// [`path_file`] read by a [`path_block`] in a startup file; or a
    /// harness script that puts it there itself.
    #[must_use]
    pub fn keeps(&self, dir: &Path, shell: Option<Kind>) -> bool {
        let script = if shell == Some(Kind::Fish) {
            &self.fish
        } else {
            &self.script
        };
        self.keeps_after_off(dir, shell)
            || fs::read_to_string(script)
                .ok()
                .as_deref()
                .and_then(added)
                .as_deref()
                == Some(dir)
    }

    /// [`Places::keeps`] through the files `tiles shell off` leaves: the
    /// [`path_file`] and [`fish_path_file`], not a harness script.
    fn keeps_after_off(&self, dir: &Path, shell: Option<Kind>) -> bool {
        let read = |p: &Path| fs::read_to_string(p).ok();
        if shell == Some(Kind::Fish) {
            read(&self.path_fish).as_deref() == Some(fish_path_file(dir).as_str())
        } else {
            read(&self.path_sh).as_deref() == Some(path_file(dir).as_str())
                && [&self.zshrc, &self.bashrc]
                    .into_iter()
                    .chain(&self.bash_login)
                    .any(|rc| read(rc).is_some_and(|t| t.contains(&self.path_block(rc))))
        }
    }
}

/// The two lines appended to a startup file: the mark, and a guarded read
/// of `script`, which leaves the status at 0 when the script is gone. With
/// `bash_only`, only bash reads it.
#[must_use]
pub fn block(script: &Path, bash_only: bool) -> String {
    let quoted = sh_word(script);
    let bash = if bash_only {
        "[ -n \"$BASH_VERSION\" ] && "
    } else {
        ""
    };
    format!(
        "{MARK} plain claude, codex, opencode and pi draw cards; tiles shell off removes it\nif {bash}[ -r {quoted} ]; then . {quoted}; fi\n"
    )
}

/// What a startup file holds of the wiring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Nothing.
    None,
    /// The block, as setup writes it.
    Block,
    /// A Tiles mark with other lines than setup writes.
    Changed,
}

fn held(text: Option<&str>, block: &str) -> Held {
    match text {
        Some(t) if t.starts_with(block) || t.contains(&format!("\n{block}")) => Held::Block,
        Some(t) if t.contains(MARK) => Held::Changed,
        _ => Held::None,
    }
}

/// The shell `$SHELL` names.
pub(crate) fn login_shell(env: &dyn Fn(&str) -> Option<String>) -> Option<Kind> {
    let shell = env("SHELL")?;
    match Path::new(&shell).file_name()?.to_str()? {
        "zsh" => Some(Kind::Zsh),
        "bash" => Some(Kind::Bash),
        "fish" => Some(Kind::Fish),
        _ => None,
    }
}

/// The startup files to wire for zsh and bash. `.zshrc` when zsh is the
/// login shell or the file exists. bash when it is the login shell or
/// `.bashrc`, `.bash_profile` or `.bash_login` exists: the `.bashrc` that
/// exists, and the login file a login bash reads, as macOS terminals start
/// bash: the first of `.bash_profile`, `.bash_login` and `.profile` that
/// exists, else a new `.bash_profile`.
fn startup_files(places: &Places, login: Option<Kind>) -> Vec<(Kind, PathBuf)> {
    let mut out = Vec::new();
    if login == Some(Kind::Zsh) || places.zshrc.exists() {
        out.push((Kind::Zsh, places.zshrc.clone()));
    }
    let [profile, bash_login, _] = &places.bash_login;
    let bash = login == Some(Kind::Bash)
        || [&places.bashrc, profile, bash_login]
            .iter()
            .any(|p| p.exists());
    if bash {
        if places.bashrc.exists() {
            out.push((Kind::Bash, places.bashrc.clone()));
        }
        let read = places
            .bash_login
            .iter()
            .find(|p| p.exists())
            .unwrap_or(profile);
        out.push((Kind::Bash, read.clone()));
    }
    out
}

/// Sets [`Plan::reaches_login`]: `login` is one of [`Plan::reached`] and
/// none of its startup files holds changed Tiles lines; and
/// [`Plan::hint_written`].
fn reach_login(out: &mut Plan, login: Option<Kind>, held_by: &[(Kind, PathBuf, Held)]) {
    let files = || held_by.iter().filter(|(k, _, _)| Some(*k) == login);
    out.reaches_login = login.is_some_and(|k| out.reached.contains(&k))
        && files().all(|(_, _, h)| *h != Held::Changed);
    out.hint_written = files()
        .next_back()
        .is_some_and(|(_, _, h)| *h != Held::Changed);
}

/// The plan on this machine for scripts that run `tiles` for each of
/// the harnesses `found` names; `None` when no zsh, bash or fish is found.
#[must_use]
pub fn plan(
    places: &Places,
    env: &dyn Fn(&str) -> Option<String>,
    tiles: &Path,
    found: &Found,
) -> Option<Plan> {
    let harnesses = found.harnesses.as_slice();
    let login = login_shell(env);
    let read = |p: &Path| fs::read_to_string(p).ok().filter(|t| t.starts_with(MARK));
    let path = env("PATH").unwrap_or_default();
    let dir = folder(tiles).filter(|dir| !std::env::split_paths(&path).any(|d| d == *dir));
    // The folder Tiles' own files put on PATH: off PATH here, or kept there
    // already, as after tiles shell off in this same tab.
    let keep = folder(tiles).filter(|_| dir.is_some() || places.keeps_path());
    let mut out = Plan {
        tiles: tiles.to_path_buf(),
        harnesses: harnesses.to_vec(),
        others: found.others.clone(),
        unanswered: found.unanswered.clone(),
        path: dir.map(Path::to_path_buf),
        hint: dir.and_then(|d| {
            crate::update::path_hint(
                &env("SHELL").unwrap_or_default(),
                places.bash_login[0].parent(),
                &d.display().to_string(),
            )
        }),
        ..Plan::default()
    };
    let mut held_by = Vec::new();
    for (kind, rc) in startup_files(places, login) {
        if !out.shells.contains(&kind) {
            out.shells.push(kind);
        }
        let block = places.block(&rc);
        let text = fs::read_to_string(&rc).ok();
        let h = held(text.as_deref(), &block);
        match h {
            Held::Block => out.files.push(rc.clone()),
            Held::None => {
                out.edits.push(Edit::Append(rc.clone(), block));
                out.files.push(rc.clone());
            }
            Held::Changed => out.left.push(rc.clone()),
        }
        if h != Held::Changed && !out.reached.contains(&kind) {
            out.reached.push(kind);
        }
        let path_block = places.path_block(&rc);
        if keep.is_some() && h != Held::Changed && !text.is_some_and(|t| t.contains(&path_block)) {
            out.edits.push(Edit::Append(rc.clone(), path_block));
        }
        held_by.push((kind, rc, h));
    }
    let written = read(&places.script);
    if !out.files.is_empty() {
        let wanted = script(tiles, harnesses, None);
        if written.as_deref() != Some(wanted.as_str()) {
            out.edits
                .insert(0, Edit::Write(places.script.clone(), wanted));
        }
        if let Some(dir) = keep {
            let wanted = path_file(dir);
            if fs::read_to_string(&places.path_sh).ok().as_deref() != Some(wanted.as_str()) {
                out.edits
                    .insert(0, Edit::Write(places.path_sh.clone(), wanted));
            }
        }
    }
    for kind in [Kind::Zsh, Kind::Bash] {
        let files: Vec<&(Kind, PathBuf, Held)> =
            held_by.iter().filter(|(k, _, _)| *k == kind).collect();
        let all = !files.is_empty() && files.iter().all(|(_, _, h)| *h == Held::Block);
        if all && written.is_some() {
            out.wired
                .extend(files.iter().map(|(k, rc, _)| (*k, rc.clone())));
        }
    }
    let fished = read(&places.fish);
    if login == Some(Kind::Fish) || places.fish_dir.is_dir() {
        out.shells.push(Kind::Fish);
        out.reached.push(Kind::Fish);
        out.files.push(places.fish.clone());
        if fished.is_some() {
            out.wired.push((Kind::Fish, places.fish.clone()));
        }
        let wanted = fish(tiles, harnesses, None);
        if fished.as_deref() != Some(wanted.as_str()) {
            out.edits.push(Edit::Write(places.fish.clone(), wanted));
        }
        if let Some(dir) = keep {
            let wanted = fish_path_file(dir);
            if fs::read_to_string(&places.path_fish).ok().as_deref() != Some(wanted.as_str()) {
                out.edits
                    .push(Edit::Write(places.path_fish.clone(), wanted));
            }
        }
    }
    reach_login(&mut out, login, &held_by);
    let ours = [written, fished]
        .into_iter()
        .flatten()
        .find(|t| recorded(t).is_some());
    out.recorded = ours.as_deref().and_then(recorded);
    out.commands = ours.as_deref().map(defined).unwrap_or_default();
    (!out.shells.is_empty()).then_some(out)
}

/// Makes `edits`: Tiles' scripts are written whole; a startup file gets the
/// block appended after one newline, through the file itself so a link
/// stays a link, or is created holding only the block.
///
/// # Errors
///
/// The first file that could not be written, with why.
pub fn apply(edits: &[Edit]) -> Result<(), String> {
    for edit in edits {
        match edit {
            Edit::Write(path, text) => {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir)
                        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
                }
                fs::write(path, text)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
            Edit::Append(path, block) => {
                let exists = path.exists();
                let text = if exists {
                    format!("\n{block}")
                } else {
                    block.clone()
                };
                fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(text.as_bytes()))
                    .map_err(|e| format!("cannot add to {}: {e}", path.display()))?;
            }
        }
    }
    Ok(())
}

/// Rewrites each Tiles script that differs from the one this version writes
/// for `tiles` and the harnesses it already defines, with the line
/// [`own_line`] names for `path`, the `PATH` here, as `tiles update` does
/// after writing `tiles`: one that runs another `tiles`, or one an older
/// Tiles wrote. A [`path_file`] or [`fish_path_file`] follows the folder of
/// `tiles`. Which harnesses it starts through Tiles stays as it was;
/// only `tiles setup` changes that. A file at that place Tiles did not
/// write, and the startup files, stay as they are. Returns the scripts it
/// rewrote, each with whether it ran another `tiles`.
///
/// # Errors
///
/// The first script that could not be written, with why.
pub fn follow(places: &Places, tiles: &Path, path: &OsStr) -> Result<Vec<(PathBuf, bool)>, String> {
    let kept = places.keeps_path();
    let mut out = Vec::new();
    for (file, make) in [(&places.script, script as Maker), (&places.fish, fish)] {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let wanted = make(tiles, &defined(&text), own_line(&text, tiles, kept, path));
        if text.starts_with(MARK) && text != wanted {
            fs::write(file, wanted).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            out.push((file.clone(), recorded(&text).as_deref() != Some(tiles)));
        }
    }
    if let Some(dir) = folder(tiles) {
        for (file, make) in [
            (&places.path_sh, path_file as fn(&Path) -> String),
            (&places.path_fish, fish_path_file),
        ] {
            let Ok(text) = fs::read_to_string(file) else {
                continue;
            };
            let wanted = make(dir);
            if text.starts_with(PATH_MARK) && text != wanted {
                fs::write(file, wanted)
                    .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            }
        }
    }
    Ok(out)
}

/// [`script`] or [`fish`].
type Maker = fn(&Path, &[Harness], Option<&Path>) -> String;

/// The folder a harness script, `text`, rewritten for `tiles`, puts on
/// `PATH` itself: the [`folder`] of `tiles` when `text` already put one
/// there, or, for a v0.3.0 script, whose startup files read no
/// [`path_file`], when `path`, the `PATH` here, does not name it and no
/// Tiles file keeps a folder there (`kept`).
fn own_line<'a>(text: &str, tiles: &'a Path, kept: bool, path: &OsStr) -> Option<&'a Path> {
    folder(tiles).filter(|dir| {
        added(text).is_some() || (!kept && !std::env::split_paths(path).any(|d| d == *dir))
    })
}

/// Brings each Tiles script that runs `this`, the running `tiles`, up to
/// the format this version writes, for the `tiles` and harnesses it
/// already names, as `tiles run --from-shell` and `tiles doctor` do: an
/// update runs the older `tiles`'s [`follow`], which leaves an older
/// format as it was. A v0.3.0 script, whose startup files read no
/// [`path_file`], gets the line that puts the folder of `tiles` on `PATH`
/// when `path`, the `PATH` here, does not name it and no Tiles file keeps a
/// folder there. A script that runs another `tiles`, a file at that place
/// Tiles did not write, and the startup files, stay as they are. Returns
/// the scripts it rewrote.
///
/// # Errors
///
/// The first script that could not be written, with why.
pub fn refresh(places: &Places, this: &Path, path: &OsStr) -> Result<Vec<PathBuf>, String> {
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    let Some(here) = id(this) else {
        return Ok(Vec::new());
    };
    let kept = places.keeps_path();
    let mut out = Vec::new();
    for (file, make) in [(&places.script, script as Maker), (&places.fish, fish)] {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let Some(tiles) = recorded(&text).filter(|t| id(t) == Some(here)) else {
            continue;
        };
        let wanted = make(&tiles, &defined(&text), own_line(&text, &tiles, kept, path));
        if text.starts_with(MARK) && text != wanted {
            fs::write(file, wanted).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            out.push(file.clone());
        }
    }
    Ok(out)
}

/// The `tiles` a Tiles script in `places` runs, read before [`undo`]
/// deletes the scripts, with whether that script puts its folder on `PATH`
/// itself, as a v0.3.0 script [`refresh`] brought up does.
#[must_use]
pub fn wired_tiles(places: &Places) -> Option<(PathBuf, bool)> {
    [&places.script, &places.fish].into_iter().find_map(|p| {
        let text = fs::read_to_string(p).ok()?;
        recorded(&text)
            .filter(|_| text.starts_with(MARK))
            .map(|t| (t, added(&text).is_some()))
    })
}

/// `tiles`, as [`wired_tiles`] read it, once [`undo`] ran, when a new
/// terminal tab of `shell`, with `path`, the `PATH` here, may not find it
/// by name: its folder is neither kept on `PATH` by the files [`undo`]
/// leaves nor on `path` without Tiles' scripts, which put it there when
/// `own`.
#[must_use]
pub fn lost_tiles(
    places: &Places,
    (tiles, own): (PathBuf, bool),
    shell: Option<Kind>,
    path: &OsStr,
) -> Option<PathBuf> {
    let dir = folder(&tiles)?;
    let on = !own && std::env::split_paths(path).any(|d| d == dir);
    (!on && !places.keeps_after_off(dir, shell)).then_some(tiles)
}

/// The last line of `tiles shell off`, once it removed the wiring: `tiles
/// setup` by name, or `tiles`, the one [`lost_tiles`] found, by its full
/// path, with `~` for `home`, since a new terminal tab may not find it by
/// name.
#[must_use]
pub fn off_line(tiles: Option<&Path>, home: &Path) -> String {
    let name = tiles.filter(|t| t.is_absolute()).map_or_else(
        || "tiles".to_string(),
        |t| match t.strip_prefix(home) {
            Ok(rest) if home.is_absolute() => format!("~/{}", rest.display()),
            _ => t.display().to_string(),
        },
    );
    format!(
        "Open a new terminal tab: claude, codex, opencode and pi start plain there. Installs and updates leave them so; {name} shell on wires them again."
    )
}

/// What `tiles shell on` did, or would do with `dry_run`, for `plan`: one
/// line per change, one per startup file left as it is, then the last line.
#[must_use]
pub fn on_lines(plan: Option<&Plan>, dry_run: bool) -> Vec<String> {
    let Some(plan) = plan else {
        return vec![
            "No zsh, bash or fish found: start each session with tiles run, such as tiles run claude."
                .to_string(),
        ];
    };
    let mut out: Vec<String> = plan
        .edits
        .iter()
        .map(|e| match (e, dry_run) {
            (Edit::Write(p, _), false) => format!("wrote {}", p.display()),
            (Edit::Write(p, _), true) => format!("would write {}", p.display()),
            (Edit::Append(p, _), false) => format!("added 2 lines to the end of {}", p.display()),
            (Edit::Append(p, _), true) => {
                format!("would add 2 lines to the end of {}", p.display())
            }
        })
        .collect();
    out.extend(plan.left.iter().map(|p| {
        format!(
            "left {}: its Tiles lines were changed; remove them by hand, then tiles shell on again",
            p.display()
        )
    }));
    let names: Vec<&str> = plan.shells.iter().map(|k| k.name()).collect();
    let names = crate::setup::listed(&names);
    if plan.edits.is_empty() {
        out.push(format!("Nothing to add: Tiles is already in {names}."));
    } else if !dry_run {
        let tools: Vec<&str> = crate::setup::in_said_order(plan.harnesses.iter().copied())
            .into_iter()
            .map(Harness::name)
            .collect();
        out.push(if tools.is_empty() {
            format!(
                "Added Tiles to {names}. No coding tool Tiles supports is on PATH yet; tiles setup adds one installed later."
            )
        } else {
            format!(
                "Added Tiles to {names}. Open a new terminal tab: {}, typed there, start with Tiles.",
                crate::setup::listed(&tools)
            )
        });
    }
    out
}

/// What [`undo`] did, or would do, to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undone {
    /// Removed the block from this startup file.
    Removed(PathBuf),
    /// Replaced the block in this startup file with a [`path_block`], which
    /// keeps `tiles` on `PATH`.
    Replaced(PathBuf),
    /// Deleted this file: a Tiles script, or a startup file setup created.
    Deleted(PathBuf),
    /// Left this startup file: its Tiles lines were changed by hand.
    Left(PathBuf),
    /// Wrote this [`path_file`] or [`fish_path_file`], which keeps `tiles`
    /// on `PATH` in place of a Tiles script that put it there itself.
    Kept(PathBuf),
}

impl Undone {
    /// The line for `tiles shell off`.
    #[must_use]
    pub fn describe(&self, dry_run: bool) -> String {
        let (done, path) = match (self, dry_run) {
            (Undone::Removed(p), false) => ("removed the Tiles lines from", p),
            (Undone::Removed(p), true) => ("would remove the Tiles lines from", p),
            (Undone::Deleted(p), false) => ("deleted", p),
            (Undone::Deleted(p), true) => ("would delete", p),
            (Undone::Replaced(p), _) => {
                let done = if dry_run { "would replace" } else { "replaced" };
                return format!(
                    "{done} the Tiles lines in {} with two that keep tiles on PATH",
                    p.display()
                );
            }
            (Undone::Kept(p), _) => {
                let done = if dry_run { "would write" } else { "wrote" };
                return format!("{done} {}, which keeps tiles on PATH", p.display());
            }
            (Undone::Left(p), _) => {
                return format!(
                    "left {}: its Tiles lines were changed; remove them by hand",
                    p.display()
                );
            }
        };
        format!("{done} {}", path.display())
    }
}

/// `text` without the block: the block and the newline before it, the block
/// that starts a file setup created, or `None` for a whole file that is only
/// the block, which setup created and undo deletes.
fn without(text: &str, block: &str) -> Option<String> {
    if text == block {
        return None;
    }
    let appended = format!("\n{block}");
    Some(if text.contains(&appended) {
        text.replacen(&appended, "", 1)
    } else {
        text.replacen(block, "", 1)
    })
}

/// Removes the wiring: the block from each startup file that holds it,
/// leaving every other byte as it was, a startup file that holds only the
/// block, and Tiles' scripts. The files and lines that put `tiles` on
/// `PATH` stay, so `tiles` still runs by name; a Tiles script that put its
/// folder there itself, as a v0.3.0 script [`refresh`] brought up does,
/// leaves the [`path_file`], read by a [`path_block`] in place of each
/// block, or the [`fish_path_file`] that does what it did. With `dry_run`,
/// says what it would do.
///
/// # Errors
///
/// The first file that could not be changed, with why.
pub fn undo(places: &Places, dry_run: bool) -> Result<Vec<Undone>, String> {
    let mut out = Vec::new();
    let rcs: Vec<&PathBuf> = [&places.zshrc, &places.bashrc]
        .into_iter()
        .chain(&places.bash_login)
        .collect();
    let own = |p: &Path| fs::read_to_string(p).ok().as_deref().and_then(added);
    let reads = rcs
        .iter()
        .any(|rc| held(fs::read_to_string(rc).ok().as_deref(), &places.block(rc)) == Held::Block);
    let sh_dir = own(&places.script).filter(|_| reads);
    for (file, text) in [
        (&places.path_sh, sh_dir.as_deref().map(path_file)),
        (
            &places.path_fish,
            own(&places.fish).as_deref().map(fish_path_file),
        ),
    ] {
        let Some(text) = text else {
            continue;
        };
        if !dry_run {
            fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        }
        out.push(Undone::Kept(file.clone()));
    }
    for rc in rcs {
        let Ok(text) = fs::read_to_string(rc) else {
            continue;
        };
        let block = places.block(rc);
        match held(Some(&text), &block) {
            Held::None => {}
            Held::Changed => out.push(Undone::Left(rc.clone())),
            Held::Block => {
                let mut kept = without(&text, &block);
                let path_block = places.path_block(rc);
                let replaced = sh_dir.is_some()
                    && !kept
                        .as_deref()
                        .is_some_and(|rest| rest.contains(&path_block));
                if replaced {
                    kept = Some(match kept.unwrap_or_default() {
                        rest if rest.is_empty() => path_block,
                        rest => format!("{rest}\n{path_block}"),
                    });
                }
                if !dry_run {
                    match &kept {
                        Some(kept) => fs::write(rc, kept),
                        None => fs::remove_file(rc),
                    }
                    .map_err(|e| format!("cannot change {}: {e}", rc.display()))?;
                }
                out.push(if replaced {
                    Undone::Replaced(rc.clone())
                } else if kept.is_some() {
                    Undone::Removed(rc.clone())
                } else {
                    Undone::Deleted(rc.clone())
                });
            }
        }
    }
    for script in [&places.script, &places.fish] {
        let ours = fs::read_to_string(script).is_ok_and(|t| t.starts_with(MARK));
        if ours {
            if !dry_run {
                fs::remove_file(script)
                    .map_err(|e| format!("cannot delete {}: {e}", script.display()))?;
            }
            out.push(Undone::Deleted(script.clone()));
        }
    }
    Ok(out)
}

/// `tiles doctor`'s line: the shells Tiles is in, through which files, and
/// the coding tools typed there that start with Tiles, or the `tiles` their
/// script runs when it is missing; then the shells and coding tools not set
/// up yet, a function for one no longer on `PATH`, and a `pi` on `PATH` that
/// answered `--version` as another program or gave no answer.
#[must_use]
pub fn status_line(plan: Option<&Plan>) -> String {
    let Some(plan) = plan else {
        return "shell: no zsh, bash or fish found; start each session with tiles run, such as tiles run claude"
            .to_string();
    };
    let mut wired: Vec<Kind> = Vec::new();
    for (k, _) in &plan.wired {
        if !wired.contains(k) {
            wired.push(*k);
        }
    }
    let names = |kinds: &[Kind]| {
        let names: Vec<&str> = kinds.iter().map(|k| k.name()).collect();
        crate::setup::listed(&names)
    };
    let pending: Vec<Kind> = plan
        .shells
        .iter()
        .copied()
        .filter(|k| !wired.contains(k))
        .collect();
    let mut line = if wired.is_empty() {
        format!(
            "shell: Tiles is not in {} yet, so a coding tool typed there starts without it; run tiles setup",
            names(&plan.shells)
        )
    } else {
        let files: Vec<String> = plan
            .wired
            .iter()
            .map(|(_, p)| p.display().to_string())
            .collect();
        let head = format!(
            "shell: Tiles is in {} ({})",
            names(&wired),
            files.join(", ")
        );
        match &plan.recorded {
            Some(tiles) if !runnable(tiles) => format!(
                "{head}, but {} is missing, so {}; run tiles setup",
                tiles.display(),
                typed(&plan.commands, " tab", "without Tiles")
            ),
            Some(tiles) if *tiles != plan.tiles => format!(
                "{head}: {}; tiles setup points them at this tiles",
                typed(&plan.commands, " tab", &format!("with {}", tiles.display()))
            ),
            _ => format!("{head}: {}", typed(&plan.commands, " tab", "with Tiles")),
        }
    };
    if !wired.is_empty() && !pending.is_empty() {
        let _ = write!(
            line,
            "; Tiles is not in {} yet: run tiles setup",
            names(&pending)
        );
    }
    harness_clauses(plan, !wired.is_empty(), &mut line);
    for p in &plan.left {
        let _ = write!(
            line,
            "; {} holds changed Tiles lines, left as they are",
            p.display()
        );
    }
    line
}

/// [`status_line`]'s clauses about the harnesses: those found since setup
/// ran or gone from `PATH` since, when a shell is `wired`, and a `pi` that
/// answered `--version` as another program or gave no answer in time.
fn harness_clauses(plan: &Plan, wired: bool, line: &mut String) {
    let commands = |hs: Vec<Harness>| {
        let names: Vec<&str> = hs.iter().map(|h| h.name()).collect();
        crate::setup::listed(&names)
    };
    if wired {
        let missing: Vec<Harness> = plan
            .harnesses
            .iter()
            .copied()
            .filter(|h| !plan.commands.contains(h))
            .collect();
        if !missing.is_empty() {
            let does = if missing.len() == 1 { "does" } else { "do" };
            let _ = write!(
                line,
                "; {} typed there {does} not start with Tiles yet: run tiles setup",
                commands(missing)
            );
        }
        let gone: Vec<Harness> = plan
            .commands
            .iter()
            .copied()
            .filter(|h| !plan.harnesses.contains(h) && !plan.others.contains(h))
            .collect();
        if !gone.is_empty() {
            let _ = write!(
                line,
                "; tiles setup removes the function for {}, no longer on PATH",
                commands(gone)
            );
        }
    }
    for h in &plan.others {
        let _ = write!(
            line,
            "; the {0} on PATH answered --version as another program, so tiles setup leaves {0} as it is",
            h.name()
        );
    }
    for h in &plan.unanswered {
        let _ = write!(
            line,
            "; the {0} on PATH gave no --version answer in time, so tiles setup sets up {0} anyway",
            h.name()
        );
    }
}

/// Claude Code's subcommands (2.1.337's `--help`); none opens a conversation
/// Tiles can join.
const CLAUDE_COMMANDS: &[&str] = &[
    "accept-program",
    "agents",
    "attach",
    "auth",
    "auto-mode",
    "config",
    "doctor",
    "gateway",
    "import",
    "install",
    "kill",
    "logs",
    "mcp",
    "migrate-installer",
    "plugin",
    "plugins",
    "purge",
    "respawn",
    "rm",
    "setup-token",
    "stop",
    "ultrareview",
    "update",
    "upgrade",
];

/// Codex's subcommands but `resume` and `fork`, which open a conversation
/// (codex-cli 0.180.0's `--help`).
const CODEX_COMMANDS: &[&str] = &[
    "a",
    "agents",
    "app",
    "app-server",
    "apply",
    "archive",
    "cloud",
    "completion",
    "debug",
    "delete",
    "doctor",
    "e",
    "exec",
    "exec-server",
    "features",
    "help",
    "login",
    "logout",
    "mcp",
    "mcp-server",
    "migrate-nfs-db",
    "migrate-rollouts",
    "plugin",
    "queue",
    "remote-control",
    "review",
    "sandbox",
    "unarchive",
    "update",
];

/// `OpenCode`'s subcommands; its default command takes a project directory.
const OPENCODE_COMMANDS: &[&str] = &[
    "acp",
    "agent",
    "attach",
    "auth",
    "completion",
    "db",
    "debug",
    "export",
    "github",
    "import",
    "mcp",
    "models",
    "plug",
    "plugin",
    "pr",
    "providers",
    "run",
    "serve",
    "session",
    "stats",
    "uninstall",
    "upgrade",
    "web",
];

/// Pi's subcommands (Pi 1.12.0's `--help`).
const PI_COMMANDS: &[&str] = &[
    "auth",
    "config",
    "install",
    "list",
    "mcp",
    "remove",
    "uninstall",
    "update",
];

/// Whether `tiles run --from-shell` starts the harness untouched for these
/// arguments: help and version flags, a one-shot or scripted mode, and the
/// subcommands that open no conversation. Only the interactive session gets
/// Tiles, the one `tiles run` was proved on. Arguments after `--` are the
/// conversation's, and a subcommand is the first argument not starting with
/// `-`.
#[must_use]
pub fn steps_aside(harness: Harness, args: &[String]) -> bool {
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .take_while(|a| *a != "--")
        .collect();
    let has = |flags: &[&str]| {
        args.iter().any(|a| {
            flags
                .iter()
                .any(|f| a == f || (f.starts_with("--") && a.starts_with(&format!("{f}="))))
        })
    };
    if has(&["-h", "--help", "-v", "-V", "--version"]) {
        return true;
    }
    let first = args.iter().find(|a| !a.starts_with('-')).copied();
    let command = |names: &[&str]| first.is_some_and(|f| names.contains(&f));
    match harness {
        Harness::Claude => {
            has(&["-p", "--print", "--output-format", "--input-format", "--bg"])
                || command(CLAUDE_COMMANDS)
        }
        Harness::Codex => command(CODEX_COMMANDS),
        Harness::OpenCode => command(OPENCODE_COMMANDS),
        Harness::Pi => {
            let scripted = args.windows(2).any(|w| w[0] == "--mode" && w[1] != "text")
                || args
                    .iter()
                    .any(|a| a.starts_with("--mode=") && *a != "--mode=text");
            scripted || has(&["-p", "--print", "--export", "--list-models"]) || command(PI_COMMANDS)
        }
    }
}

/// Runs `tiles shell off [--dry-run]`, which removes the wiring and records
/// that the shell is off, or `tiles shell on [--dry-run]`, which forgets
/// that and wires the shell as `tiles setup` does, asking nothing.
pub fn main(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (on, dry_run) = match args.as_slice() {
        [cmd @ ("off" | "on")] => (*cmd == "on", false),
        [cmd @ ("off" | "on"), "--dry-run"] => (*cmd == "on", true),
        [cmd @ ("off" | "on"), rest @ ..] => {
            let why = match rest.iter().find(|a| **a != "--dry-run") {
                Some(other) => crate::help::unexpected(&format!("shell {cmd}"), other),
                None => format!("shell {cmd} takes --dry-run once"),
            };
            return crate::help::Misuse::of("shell", why).exit();
        }
        _ => {
            return crate::help::Misuse::of(
                "shell",
                "the shell commands are tiles shell off and tiles shell on",
            )
            .exit();
        }
    };
    let env = crate::serve::env;
    let Some(dirs) = Dirs::from_env(&env) else {
        eprintln!("tiles: HOME is not set");
        return ExitCode::FAILURE;
    };
    let places = Places::new(&dirs, &env);
    let clean = |s: &str| tiles_term::sanitize::line(s, 600);
    // Whether the settings file now says what was asked; a failure leaves
    // the next install or update to wire the shell as it says. `last`, a
    // line that says installs and updates leave the shell off, is printed
    // only once that is so.
    let record =
        |off: bool, last: Option<&str>| match tiles_mcp::settings::save_shell_off(&env, off) {
            Ok(_) => {
                if let Some(line) = last {
                    println!("{}", clean(line));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                let then = if off {
                    "the next install or update adds the shell lines back"
                } else {
                    "installs and updates still leave the shell off"
                };
                eprintln!("tiles: {}; {then}", clean(&e.to_person()));
                ExitCode::FAILURE
            }
        };
    if on {
        let plan = plan(&places, &env, &this_tiles(), &found());
        if !dry_run && let Err(e) = apply(plan.as_ref().map_or(&[], |p| p.edits.as_slice())) {
            eprintln!("tiles: {}; then tiles shell on again", clean(&e));
            return ExitCode::FAILURE;
        }
        for line in on_lines(plan.as_ref(), dry_run) {
            println!("{}", clean(&line));
        }
        return if dry_run {
            ExitCode::SUCCESS
        } else {
            record(false, None)
        };
    }
    let wired = wired_tiles(&places);
    match undo(&places, dry_run) {
        Ok(done) if done.is_empty() => {
            if dry_run {
                println!("Nothing to remove: no shell is wired.");
                return ExitCode::SUCCESS;
            }
            record(
                true,
                Some(
                    "Nothing to remove: no shell is wired. Installs and updates leave it so; tiles shell on wires it.",
                ),
            )
        }
        Ok(done) => {
            for d in &done {
                println!("{}", clean(&d.describe(dry_run)));
            }
            if dry_run {
                return ExitCode::SUCCESS;
            }
            let tiles = wired.and_then(|w| {
                lost_tiles(
                    &places,
                    w,
                    login_shell(&env),
                    &std::env::var_os("PATH").unwrap_or_default(),
                )
            });
            record(true, Some(&off_line(tiles.as_deref(), &dirs.home)))
        }
        Err(e) => {
            eprintln!("tiles: {}", clean(&e));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
