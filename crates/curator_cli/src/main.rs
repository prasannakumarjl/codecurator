//! `curator` command-line interface (wave v0.1).
//!
//! ```text
//! curator [paths]            clean, then organise, in place
//! curator organise [paths]   only reorder
//! curator clean [paths]      only remove unused imports
//! curator check [paths]      no writes; exit 1 if a file would change or on warnings/errors
//! curator notes extract [paths]   move history notes, TODOs and commented-out code to sidecars
//! curator notes list [--stale]    list TODOs from the sidecars
//! curator notes add <file> <symbol> <text> [--todo]
//! curator why <file> [symbol]      notes, TODOs and removed code recorded for a symbol
//! curator restore <file> <symbol> [--take N]   removed code from the graveyard
//! curator outline <file> [--json]    sections with line ranges
//! curator map [paths] [--markdown] [--stdout]   codebase map (.curator/map.json, CODEMAP.md)
//! curator context <ticket>      notes, TODOs and commits about a ticket, with where the code is now
//! curator hook                 after-edit hook (Claude Code PostToolUse / Cursor afterFileEdit JSON on stdin)
//! curator hooks install --claude|--cursor
//! curator lsp                  Language Server Protocol on stdio (diagnostics, code actions, CodeLens)
//! curator init                 write curator.config.json (detected stack, scope, base)
//! curator mcp                  MCP server on stdio (outline, map, summary, context, why, check, organise)
//! curator rules export [--target agents|claude|cursor|copilot|windsurf]   layout rules for AI agents
//!   (no paths)               the config's "scope": changed (default), staged or all
//!   --all                    every file
//!   --changed [--base main]  only files changed on this branch (committed or not) and new files
//!   --staged                 only staged files
//!   --fix-dry-run            print a diff instead of writing
//!   --on-unsafe-move hoist|skip|error   (overrides the config)
//!   --level off|report|safe|aggressive  clean level (overrides the config)
//!   --config <file>          use this config for every file
//!   --json  -v
//! ```

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use curator_core::parse::source_type_for;
use curator_core::{
    ConfigResolver, Finding, Level, OnUnsafeMove, Passes, Resolved, Settings, Severity, curate,
};
use ignore::WalkBuilder;
use rayon::prelude::*;
use serde_json::json;

mod ai_cmd;
mod context_cmd;
mod hook_cmd;
mod init_cmd;
mod lsp;
mod map_cmd;
mod mcp;
mod notes_cmd;
mod project;
mod report_cmd;
mod rules_cmd;
mod unused_cmd;

#[derive(Parser)]
#[command(
    name = "curator",
    version,
    about = "Prettier formats your code. Curator curates it."
)]
#[command(args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// With no command: clean, then organise.
    #[command(flatten)]
    fix: Fix,
}

#[derive(Subcommand)]
enum Command {
    /// Only reorder imports, components and hooks into the standard layout, in place.
    #[command(visible_alias = "organize")]
    Organise {
        #[command(flatten)]
        fix: Fix,
    },
    /// Only clean: remove unused imports, in place.
    Clean {
        #[command(flatten)]
        fix: Fix,
    },
    /// Report what `curator` would change, without writing. Exits 1 if anything would change,
    /// or on warnings / errors.
    Check {
        #[command(flatten)]
        common: Common,
    },
    /// Notes, TODOs and removed code recorded for a file or one symbol (`OrderList.onPress`).
    Why {
        file: PathBuf,
        symbol: Option<String>,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Print code removed to the graveyard for a symbol; `--take N` also removes block N from it.
    Restore {
        file: PathBuf,
        symbol: String,
        #[arg(long, value_name = "N")]
        take: Option<usize>,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Sections of a file with line ranges (imports, symbols, component sections).
    Outline {
        file: PathBuf,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Codebase map: per file its kind, components, hooks, exports, imports and who imports it.
    /// Writes `.curator/map.json`; `--markdown` also writes `CODEMAP.md`.
    Map {
        /// Files or folders (default: the whole project).
        paths: Vec<PathBuf>,
        #[arg(long)]
        markdown: bool,
        /// Print instead of writing.
        #[arg(long)]
        stdout: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// How curated the project is: organised %, clean %, files without advice, a 0–100 score, what is left
    /// by rule, the largest and noisiest files, and the trend (`.curator/report-history.jsonl`).
    Report {
        /// Files or folders (default: the whole project).
        paths: Vec<PathBuf>,
        /// Print JSON (for dashboards and CI).
        #[arg(long)]
        json: bool,
        /// Do not append this run to the history.
        #[arg(long)]
        no_history: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Exports, files and dependencies nothing uses, across the project (report only). Entry points
    /// (routes, `index`, `App`, configs, tests, stories) are never unused.
    Unused {
        /// Files or folders (default: the whole project).
        paths: Vec<PathBuf>,
        /// More entry points (globs, project-relative), added to `"unused": { "entries": [...] }`.
        #[arg(long = "entry")]
        entries: Vec<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Folder summaries: one Markdown page per folder (what it holds, who uses it, what it needs), written to
    /// `.curator/summaries/`; `--stdout` prints the pages under `paths`.
    Summaries {
        /// Folders to print with `--stdout` (default: all).
        paths: Vec<PathBuf>,
        #[arg(long)]
        stdout: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Everything about a ticket in one read: notes and TODOs that mention it (with where their symbol
    /// is now) and the commits that mention it, with the files they touched.
    Context {
        ticket: String,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// After-edit hook for AI agents: reads the hook event (Claude Code `PostToolUse` or Cursor
    /// `afterFileEdit`) as JSON on stdin and curates the edited file. Never blocks the agent.
    Hook,
    /// Set up agent hooks.
    Hooks {
        #[command(subcommand)]
        command: HooksCommand,
    },
    /// Language server on stdio: diagnostics, `source.fixAll.curator` / `source.organizeImports.curator`
    /// code actions, CodeLens for symbols with notes.
    Lsp {
        /// Use this configuration file for every file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
        /// Accepted for clients that pass it (stdio is the only transport).
        #[arg(long, hide = true)]
        stdio: bool,
    },
    /// Write a starting curator.config.json here: detected stack, scope "changed", base branch. When AI
    /// agents are set up, offers to share Curator's context with them (`curator ai setup`).
    Init {
        /// The branch `curator` compares with (default: main, master or origin's default branch).
        #[arg(long)]
        base: Option<String>,
        /// Also share Curator's context with the project's AI agents, without asking.
        #[arg(long, conflicts_with = "no_ai")]
        ai: bool,
        /// Do not offer to share context with AI agents.
        #[arg(long)]
        no_ai: bool,
    },
    /// AI agents: what is shared with them (`status`) and sharing Curator's context with them (`setup`):
    /// rules, codebase map, folder summaries, MCP server, after-edit hook.
    Ai {
        #[command(subcommand)]
        command: AiCommand,
    },
    /// Model Context Protocol server on stdio, for AI agents (tools: outline, map, summary, context, why, check, organise).
    Mcp {
        /// Use this configuration file for every file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Layout and conventions for AI agents (AGENTS.md, CLAUDE.md, Cursor, Copilot, Windsurf).
    Rules {
        #[command(subcommand)]
        command: RulesCommand,
    },
    /// Notes, TODOs and the graveyard: sidecar Markdown files next to the code (`.curator/`).
    Notes {
        #[command(subcommand)]
        command: NotesCommand,
    },
}

#[derive(Subcommand)]
enum AiCommand {
    /// A prompt to paste into any coding agent: install Curator, set it up and share its context.
    Prompt,
    /// AI agents set up in the project (Claude Code, Cursor, Copilot, Windsurf, AGENTS.md) and which of
    /// Curator's context they already have.
    Status {
        #[arg(long)]
        json: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Share Curator's context with the project's agents, so they have it from their first session:
    /// rules in each agent's instructions file, CODEMAP.md + .curator/map.json, folder summaries, the
    /// `curator mcp` server in each agent's project MCP configuration, the after-edit hook. Asks first in
    /// a terminal; re-running only updates.
    Setup {
        /// claude, cursor, copilot, windsurf, agents (repeatable; default: the agents set up here).
        #[arg(long = "agent", value_name = "AGENT")]
        agents: Vec<String>,
        /// Only these parts: rules, map, summaries, mcp, hooks (comma-separated or repeated).
        #[arg(long, value_name = "PARTS")]
        only: Vec<String>,
        /// Leave out these parts.
        #[arg(long, value_name = "PARTS")]
        skip: Vec<String>,
        /// Do not ask.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Show what would be shared; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum HooksCommand {
    /// Add `curator hook` to `.claude/settings.json` (`--claude`) and/or `.cursor/hooks.json` (`--cursor`).
    Install {
        #[arg(long)]
        claude: bool,
        #[arg(long)]
        cursor: bool,
    },
}

#[derive(Subcommand)]
enum RulesCommand {
    /// Write the rules into the agents' files, inside a `curator:start` / `curator:end` block
    /// (the rest of each file is kept). Targets: `--target`, else `ai.rules`, else `agents` plus
    /// every agent already set up in the project.
    Export {
        /// agents, claude, cursor, copilot, windsurf (repeatable).
        #[arg(long = "target", value_name = "TARGET")]
        targets: Vec<String>,
        /// Print a diff instead of writing.
        #[arg(long)]
        fix_dry_run: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Print the rules.
    Print {
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum NotesCommand {
    /// Move history notes (ticket comments), TODOs and commented-out code into sidecar files,
    /// anchored to symbols. Warnings stay in the code.
    Extract {
        #[command(flatten)]
        fix: Fix,
    },
    /// Record a note (or a TODO) for a symbol in the sidecar, without touching the code.
    Add {
        file: PathBuf,
        /// Symbol path, e.g. `OrderList.onPress`.
        symbol: String,
        text: String,
        /// Record a TODO instead of a note.
        #[arg(long)]
        todo: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// List the TODOs in the sidecars, marking stale ones.
    List {
        /// Only TODOs older than `notes.todoStaleDays`.
        #[arg(long)]
        stale: bool,
        /// Use this configuration file instead of looking one up.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Args)]
struct Fix {
    #[command(flatten)]
    common: Common,
    /// Print a unified diff instead of writing files.
    #[arg(long)]
    fix_dry_run: bool,
    /// Read the source from stdin and print the result to stdout, using this path for the
    /// config and the file kind (for editors and the Prettier plugin). Findings go to stderr.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["fix_dry_run", "changed", "staged"])]
    stdin_filepath: Option<PathBuf>,
}

#[derive(Args)]
struct Common {
    /// Files or folders: every file under them. Without paths, the config's `"scope"` decides
    /// (default `changed`). `.gitignore` is respected; `node_modules` skipped.
    paths: Vec<PathBuf>,
    /// Only files changed on this branch since it left `--base` (committed, staged, unstaged) and new files.
    #[arg(long, conflicts_with = "staged")]
    changed: bool,
    /// Every file under the current folder (or the paths), whatever the config's `"scope"`.
    #[arg(long, conflicts_with_all = ["changed", "staged"])]
    all: bool,
    /// Base branch for changed files (default: the config's `"base"`, else `main`, `master` or `origin/HEAD`).
    #[arg(long)]
    base: Option<String>,
    /// Only staged files (pre-commit).
    #[arg(long)]
    staged: bool,
    /// What to do when a dependency forces a statement above its section (overrides the config;
    /// default `hoist`).
    #[arg(long, value_enum)]
    on_unsafe_move: Option<UnsafeMove>,
    /// How far clean goes (overrides the config; default `safe`): `report` never changes code,
    /// `aggressive` also removes whole unused imports that `safe` keeps.
    #[arg(long, value_enum)]
    level: Option<CleanLevel>,
    /// Use this configuration file for every file instead of looking one up per folder.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Print results as JSON (same as `--format json`).
    #[arg(long)]
    json: bool,
    /// Output format: `github` prints workflow annotations (`::error file=…,line=…::…`) for CI.
    #[arg(long, value_enum)]
    format: Option<OutputFormat>,
    /// Also print info findings (hoists, Flow skips).
    #[arg(long, short)]
    verbose: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
    Github,
}

/// GitHub workflow-command escaping: `data` escapes `%`, CR, LF; properties also `:` and `,`.
fn gh_escape(s: &str, property: bool) -> String {
    let s = s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A");
    if property {
        s.replace(':', "%3A").replace(',', "%2C")
    } else {
        s
    }
}

/// Line a finding names (`(line 12)`, `line 12: …`), else 1.
fn finding_line(message: &str) -> usize {
    message
        .split("line ")
        .skip(1)
        .find_map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .unwrap_or(1)
}

fn github_annotations(
    out: &mut impl std::io::Write,
    r: &FileResult,
    mode: Mode,
    verbose: bool,
) -> Result<()> {
    // GitHub matches annotation paths with forward slashes, on Windows runners too.
    let file = r.path.to_string_lossy();
    let file = if cfg!(windows) {
        file.replace('\\', "/")
    } else {
        file.into_owned()
    };
    let file = gh_escape(file.strip_prefix("./").unwrap_or(&file), true);
    if r.changed && mode == Mode::Check {
        let mut body = String::from("Curator would change this file; run `curator` on it.");
        if let Some(d) = &r.diff {
            let lines: Vec<&str> = d.lines().skip(2).take(30).collect();
            body.push_str("\n\n");
            body.push_str(&lines.join("\n"));
        }
        writeln!(
            out,
            "::error file={file},line=1,title=not curated::{}",
            gh_escape(&body, false)
        )?;
    }
    for f in &r.findings {
        let level = match f.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info if verbose => "notice",
            Severity::Info => continue,
        };
        writeln!(
            out,
            "::{level} file={file},line={},title={}::{}",
            finding_line(&f.message),
            gh_escape(&format!("curator {}", f.code), true),
            gh_escape(&f.message, false)
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
enum UnsafeMove {
    Hoist,
    Skip,
    Error,
}

impl From<UnsafeMove> for OnUnsafeMove {
    fn from(m: UnsafeMove) -> Self {
        match m {
            UnsafeMove::Hoist => OnUnsafeMove::Hoist,
            UnsafeMove::Skip => OnUnsafeMove::Skip,
            UnsafeMove::Error => OnUnsafeMove::Error,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CleanLevel {
    Off,
    Report,
    Safe,
    Aggressive,
}

impl From<CleanLevel> for Level {
    fn from(l: CleanLevel) -> Self {
        match l {
            CleanLevel::Off => Level::Off,
            CleanLevel::Report => Level::Report,
            CleanLevel::Safe => Level::Safe,
            CleanLevel::Aggressive => Level::Aggressive,
        }
    }
}

/// Command-line settings that override the config.
#[derive(Clone, Copy)]
struct Flags {
    on_unsafe_move: Option<OnUnsafeMove>,
    level: Option<Level>,
    passes: Passes,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Write,
    DryRun,
    Check,
}

struct FileResult {
    path: PathBuf,
    changed: bool,
    diff: Option<String>,
    findings: Vec<Finding>,
}

fn is_candidate(path: &Path) -> bool {
    !path.to_string_lossy().ends_with(".d.ts")
        && (source_type_for(path).is_some()
            || curator_core::sfc::sfc_kind(path).is_some()
            || curator_core::native::native_kind(path).is_some())
        && !path.components().any(|c| c.as_os_str() == "node_modules")
}

fn walk(paths: &[PathBuf]) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.to_vec()
    };
    let mut files = Vec::new();
    for root in roots {
        let walker = WalkBuilder::new(&root)
            .require_git(false)
            .filter_entry(|e| e.file_name() != "node_modules")
            .build();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|t| t.is_file()) && is_candidate(entry.path()) {
                files.push(entry.path().to_path_buf());
            }
        }
    }
    files
}

fn git(args: &[&str]) -> Result<String> {
    let out = Process::new("git").args(args).output().context("running git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Top level of the git work tree: the nearest folder holding `.git` (no process).
fn git_top() -> Result<PathBuf> {
    let cwd = std::fs::canonicalize(".")?;
    match cwd.ancestors().find(|d| d.join(".git").exists()) {
        Some(d) => Ok(d.to_path_buf()),
        None => Ok(PathBuf::from(git(&["rev-parse", "--show-toplevel"])?.trim())),
    }
}

/// Files from git for `--changed` / `--staged`, limited to `paths` when given. Each git call costs
/// ~35 ms on a large repo, so there are at most two and they run in parallel (DESIGN §9: < 100 ms).
fn git_files(common: &Common, staged: bool, base: &str) -> Result<Vec<PathBuf>> {
    let top = git_top()?;
    let mut names = BTreeSet::new();
    if staged {
        names.extend(
            git(&["diff", "--name-only", "--cached", "--diff-filter=ACMR"])?
                .lines()
                .map(String::from),
        );
    } else {
        // Committed on the branch + staged + unstaged (`--merge-base` finds the fork point), and new files.
        let (changed, untracked) = std::thread::scope(|s| {
            let untracked =
                s.spawn(|| git(&["ls-files", "--others", "--exclude-standard", "--full-name", ":/"]));
            let changed = git(&["diff", "--name-only", "--diff-filter=ACMR", "--merge-base", base])
                .with_context(|| format!("finding where this branch left `{base}` (use --base)"));
            (changed, untracked.join().expect("git thread"))
        });
        names.extend(changed?.lines().map(String::from));
        names.extend(untracked?.lines().map(String::from));
    }
    let limits: Vec<PathBuf> = common
        .paths
        .iter()
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
        .collect();
    Ok(names
        .into_iter()
        .map(|n| top.join(n))
        .filter(|p| p.is_file() && is_candidate(p))
        .filter(|p| limits.is_empty() || limits.iter().any(|l| p.starts_with(l)))
        .collect())
}

/// Which files a run covers (DESIGN §14.3: `changed` unless the config or a flag says otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Changed,
    Staged,
}

/// The scope and base branch: flags first, then explicit paths (every file under them), then the
/// configuration's `"scope"` / `"base"` for the current folder.
fn scope_of(common: &Common, configs: &ConfigResolver) -> Result<(Scope, Option<String>, bool)> {
    let config = configs
        .config_for(&std::env::current_dir()?.join("curator.config.json"))
        .map_err(anyhow::Error::msg)?;
    let base = common.base.clone().or_else(|| {
        config
            .as_ref()
            .and_then(|c| c.section("base"))
            .and_then(|b| b.as_str())
            .map(str::to_owned)
    });
    let explicit = common.all || common.changed || common.staged || !common.paths.is_empty();
    let scope = if common.all || (!common.changed && !common.staged && !common.paths.is_empty()) {
        Scope::All
    } else if common.staged {
        Scope::Staged
    } else if common.changed {
        Scope::Changed
    } else {
        match config.as_ref().and_then(|c| c.section("scope")) {
            None => Scope::Changed,
            Some(v) => match v.as_str() {
                Some("changed") => Scope::Changed,
                Some("staged") => Scope::Staged,
                Some("all") => Scope::All,
                _ => anyhow::bail!(
                    "{}: scope: expected \"changed\", \"staged\" or \"all\"",
                    config
                        .as_ref()
                        .map_or(String::new(), |c| c.path.display().to_string())
                ),
            },
        }
    };
    Ok((scope, base, !explicit))
}

/// The branch to compare with: `main`, else `master`, else what `origin/HEAD` points to.
fn default_base() -> Option<String> {
    for b in ["main", "master"] {
        if git(&["rev-parse", "--verify", "--quiet", &format!("{b}^{{commit}}")]).is_ok() {
            return Some(b.to_owned());
        }
    }
    git(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// The files of a run, and a note for the summary when the scope came from the configuration
/// (so `0 files checked` on a clean branch explains itself).
fn collect_files(common: &Common, configs: &ConfigResolver) -> Result<(Vec<PathBuf>, Option<&'static str>)> {
    let (scope, base, implicit) = scope_of(common, configs)?;
    let mut note = None;
    let mut files = match scope {
        Scope::All => walk(&common.paths),
        Scope::Staged => git_files(common, true, "")?,
        Scope::Changed => {
            let in_git = git_top().is_ok();
            let base = base.or_else(|| in_git.then(default_base).flatten());
            match (in_git, base) {
                (true, Some(base)) => {
                    if implicit {
                        note = Some("changed files only (scope); --all for every file");
                    }
                    git_files(common, false, &base)?
                }
                // Asked for explicitly: say why it cannot be done.
                (false, _) if !implicit => anyhow::bail!("--changed needs a git repository"),
                (true, None) if !implicit => {
                    anyhow::bail!("no base branch found (no main, master or origin/HEAD): use --base")
                }
                // The default: with nothing to compare with, every file is the only sensible scope.
                (false, _) => {
                    note = Some("not a git repository: every file");
                    walk(&common.paths)
                }
                (true, None) => {
                    note = Some(
                        "no base branch (main, master, origin/HEAD): every file; set \"base\" in the config",
                    );
                    walk(&common.paths)
                }
            }
        }
    };
    files.sort();
    files.dedup();
    Ok((files, note))
}

/// Settings for a file with the command-line overrides applied; `None` when the config ignores it.
fn settings_for(path: &Path, configs: &ConfigResolver, flags: Flags) -> Result<Option<Arc<Settings>>> {
    let mut settings = match configs.resolve(path).map_err(anyhow::Error::msg)? {
        Resolved::Ignored => return Ok(None),
        Resolved::Options(o) => o,
    };
    if let Some(m) = flags
        .on_unsafe_move
        .filter(|m| *m != settings.organise.on_unsafe_move)
    {
        Arc::make_mut(&mut settings).organise.on_unsafe_move = m;
    }
    if let Some(l) = flags.level {
        let clean = &mut Arc::make_mut(&mut settings).clean;
        clean.level = l;
        clean.rules.remove("unusedImports");
    }
    Ok(Some(settings))
}

fn process(path: &Path, configs: &ConfigResolver, flags: Flags, mode: Mode) -> Result<Option<FileResult>> {
    let Some(settings) = settings_for(path, configs, flags)? else {
        return Ok(None);
    };
    let source = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let result = curate(path, &source, &settings, flags.passes);
    let mut diff = None;
    if let Some(output) = &result.output {
        match mode {
            Mode::Write => {
                for (p, text) in &result.new_files {
                    // create_new: never overwrite a file that appeared since the check.
                    use std::io::Write;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(p)
                        .and_then(|mut f| f.write_all(text.as_bytes()))
                        .with_context(|| format!("creating {}", p.display()))?;
                }
                std::fs::write(path, output).with_context(|| format!("writing {}", path.display()))?
            }
            Mode::DryRun | Mode::Check => {
                let name = path.display().to_string();
                let mut d = similar::TextDiff::from_lines(&source, output)
                    .unified_diff()
                    .context_radius(3)
                    .header(&name, &name)
                    .to_string();
                for (p, text) in &result.new_files {
                    d.push_str(
                        &similar::TextDiff::from_lines("", text.as_str())
                            .unified_diff()
                            .header("/dev/null", &p.display().to_string())
                            .to_string(),
                    );
                }
                diff = Some(d);
            }
        }
    }
    Ok(Some(FileResult {
        path: path.to_path_buf(),
        changed: result.output.is_some(),
        diff,
        findings: result.findings,
    }))
}

fn done_word(passes: Passes) -> &'static str {
    match passes {
        Passes::All => "curated",
        Passes::Organise => "organised",
        Passes::Clean => "cleaned",
    }
}

fn severity_word(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

fn run(common: &Common, mode: Mode, passes: Passes) -> Result<ExitCode> {
    let started = Instant::now();
    let configs = ConfigResolver::new(common.config.as_deref())
        .map_err(anyhow::Error::msg)?
        .allowing_new_files();
    let flags = Flags {
        on_unsafe_move: common.on_unsafe_move.map(OnUnsafeMove::from),
        level: common.level.map(Level::from),
        passes,
    };
    let (files, scope_note) = collect_files(common, &configs)?;
    let results: Vec<Result<FileResult>> = files
        .par_iter()
        .filter_map(|p| process(p, &configs, flags, mode).transpose())
        .collect();
    let checked = results.len();

    let json_out = common.json || common.format == Some(OutputFormat::Json);
    let mut changed = 0usize;
    let mut worst: Option<Severity> = None;
    let mut errors = 0usize;
    let mut error_messages = BTreeSet::new();
    let mut json_files = Vec::new();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for r in &results {
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                errors += 1;
                // One bad config affects many files: report each message once.
                error_messages.insert(format!("{e:#}"));
                continue;
            }
        };
        if r.changed {
            changed += 1;
        }
        for f in &r.findings {
            worst = worst.max(Some(f.severity));
        }
        if common.format == Some(OutputFormat::Github) {
            github_annotations(&mut out, r, mode, common.verbose)?;
            if r.changed && mode == Mode::Write {
                writeln!(out, "{} {}", done_word(passes), r.path.display())?;
            }
            continue;
        }
        if json_out {
            if r.changed || !r.findings.is_empty() {
                json_files.push(json!({
                    "file": r.path,
                    "changed": r.changed,
                    "findings": r.findings,
                    "diff": if mode == Mode::Write { None } else { r.diff.clone() },
                }));
            }
            continue;
        }
        if r.changed {
            match mode {
                Mode::Write => writeln!(out, "{} {}", done_word(passes), r.path.display())?,
                Mode::Check => writeln!(out, "would change {}", r.path.display())?,
                Mode::DryRun => {}
            }
            if mode == Mode::DryRun
                && let Some(d) = &r.diff
            {
                write!(out, "{d}")?;
            }
        }
        for f in &r.findings {
            if f.severity == Severity::Info && !common.verbose {
                continue;
            }
            let who = f
                .component
                .as_deref()
                .map(|c| format!(" {c}:"))
                .unwrap_or_default();
            writeln!(
                out,
                "{}:{who} {} [{}] {}",
                r.path.display(),
                severity_word(f.severity),
                f.code,
                f.message
            )?;
        }
    }

    for m in &error_messages {
        eprintln!("curator: {m}");
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let ignored = files.len() - checked;
    if json_out {
        let summary = json!({
            "files": checked,
            "ignored": ignored,
            "changed": changed,
            "elapsedMs": elapsed_ms,
            "results": json_files,
        });
        writeln!(out, "{}", serde_json::to_string_pretty(&summary)?)?;
    } else {
        let verb = if mode == Mode::Write {
            done_word(passes)
        } else {
            "would change"
        };
        let ignored = if ignored > 0 {
            format!(" ({ignored} ignored by config)")
        } else {
            String::new()
        };
        let scope = scope_note.map_or(String::new(), |n| format!(" [{n}]"));
        writeln!(
            out,
            "{checked} files checked{ignored}, {changed} {verb} in {elapsed_ms:.0} ms{scope}"
        )?;
    }

    let failed = errors > 0
        || worst == Some(Severity::Error)
        || (mode == Mode::Check && (changed > 0 || worst == Some(Severity::Warning)));
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// `--stdin-filepath`: one file through stdin → stdout. The input comes back unchanged when
/// the file is ignored, not JS/TS, or a check fails.
fn run_stdin(common: &Common, path: &Path, passes: Passes) -> Result<ExitCode> {
    let configs = ConfigResolver::new(common.config.as_deref()).map_err(anyhow::Error::msg)?;
    let flags = Flags {
        on_unsafe_move: common.on_unsafe_move.map(OnUnsafeMove::from),
        level: common.level.map(Level::from),
        passes,
    };
    let mut source = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut source).context("reading stdin")?;
    let settings = if is_candidate(path) {
        settings_for(path, &configs, flags)?
    } else {
        None
    };
    if common.json || common.format == Some(OutputFormat::Json) {
        // For editors and lint plugins: the curated text (or null when unchanged) and every finding.
        let result = settings.map(|s| curate(path, &source, &s, passes));
        let doc = json!({
            "output": result.as_ref().and_then(|r| r.output.clone()),
            "findings": result.as_ref().map_or(&[][..], |r| &r.findings[..]),
        });
        println!("{doc}");
        return Ok(ExitCode::SUCCESS);
    }
    let mut failed = false;
    let output = match settings {
        Some(settings) => {
            let result = curate(path, &source, &settings, passes);
            for f in &result.findings {
                failed |= f.severity == Severity::Error;
                if f.severity != Severity::Info || common.verbose {
                    eprintln!(
                        "{}: {} [{}] {}",
                        path.display(),
                        severity_word(f.severity),
                        f.code,
                        f.message
                    );
                }
            }
            result.output.unwrap_or(source)
        }
        None => source,
    };
    std::io::stdout().lock().write_all(output.as_bytes())?;
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn outline_cmd(file: &Path, as_json: bool, config: Option<&Path>) -> Result<ExitCode> {
    let configs = ConfigResolver::new(config).map_err(anyhow::Error::msg)?;
    let settings = match configs.resolve(file).map_err(anyhow::Error::msg)? {
        Resolved::Options(o) => o,
        Resolved::Ignored => Arc::new(Settings::default()),
    };
    let source = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let Some(o) = curator_core::outline::outline(file, &source, &settings.organise) else {
        bail!("{}: not a JS/TS file, or it does not parse", file.display());
    };
    if as_json {
        println!("{}", serde_json::to_string_pretty(&o)?);
    } else {
        print!(
            "{}",
            curator_core::outline::render(&file.display().to_string(), &o)
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// Where Curator keeps per-user state (not per project).
fn user_state_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d).join("curator"));
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("curator"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state/curator"))
}

/// The first time a person runs `curator` in a terminal: what it can do, once, on stderr. Never for
/// editors, agents or CI (no terminal), `CURATOR_NO_WELCOME`, or the machine-facing commands.
fn welcome_once(cli: &Cli) {
    use std::io::IsTerminal as _;
    let machine = matches!(
        cli.command,
        Some(Command::Mcp { .. } | Command::Lsp { .. } | Command::Hook)
    ) || cli.fix.stdin_filepath.is_some();
    if machine || !std::io::stderr().is_terminal() || std::env::var_os("CURATOR_NO_WELCOME").is_some() {
        return;
    }
    let Some(dir) = user_state_dir() else { return };
    let mark = dir.join("welcomed");
    if mark.exists()
        || std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&mark, "1\n"))
            .is_err()
    {
        return;
    }
    let agents = ai_cmd::detect(&notes_cmd::project_root());
    let mut text = String::from(
        "curator: organise, clean and document your code. Prettier formats your code; Curator curates it.\n\
         \n  curator                 organise + clean the files changed on this branch\n\
         \x20 curator check           what would change, without writing (CI)\n\
         \x20 curator notes extract   TODOs and history into sidecars next to the code\n\
         \x20 curator outline <file>  a file's sections with line ranges\n\
         \x20 curator map --markdown  CODEMAP.md: every file, its exports, who imports it\n\
         \x20 curator init            a starting curator.config.json\n",
    );
    if agents.is_empty() {
        text.push_str("  curator ai setup        share rules, map and the MCP server with AI agents\n");
    } else {
        let names: Vec<&str> = agents.iter().map(|a| a.label()).collect();
        text.push_str(&format!(
            "\nAI agents found here ({}): `curator ai setup` gives them Curator's rules, codebase map,\n\
             folder summaries and MCP server, so they have it from their first session.\n",
            names.join(", ")
        ));
    }
    text.push_str(
        "\n`curator ai prompt` prints a prompt that has any coding agent set Curator up for you.\n\
         Docs: https://prasannakumarjl.github.io/codecurator/ (shown once)\n\n",
    );
    eprint!("{text}");
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    welcome_once(&cli);
    let fix = |f: &Fix, passes| {
        if let Some(path) = &f.stdin_filepath {
            return run_stdin(&f.common, path, passes);
        }
        run(
            &f.common,
            if f.fix_dry_run { Mode::DryRun } else { Mode::Write },
            passes,
        )
    };
    let result = match &cli.command {
        None => fix(&cli.fix, Passes::All),
        Some(Command::Organise { fix: f }) => fix(f, Passes::Organise),
        Some(Command::Clean { fix: f }) => fix(f, Passes::Clean),
        Some(Command::Check { common }) => run(common, Mode::Check, Passes::All),
        Some(Command::Notes {
            command: NotesCommand::Extract { fix },
        }) => ConfigResolver::new(fix.common.config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|configs| {
                let (files, _) = collect_files(&fix.common, &configs)?;
                notes_cmd::extract_cmd(&files, &configs, fix.fix_dry_run, fix.common.verbose)
            }),
        Some(Command::Notes {
            command: NotesCommand::List { stale, config },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|configs| notes_cmd::list_cmd(&configs, *stale)),
        Some(Command::Mcp { config }) => mcp::serve(config.as_deref()),
        Some(Command::Init { base, ai, no_ai }) => std::env::current_dir()
            .map_err(anyhow::Error::from)
            .and_then(|dir| match init_cmd::init_cmd(&dir, base.clone()) {
                // `init --ai` on a configured project still shares the context.
                Err(e) if *ai && e.to_string().contains("already") => {
                    println!("{}; kept it", e.to_string().split(':').next().unwrap_or("config"));
                    Ok(())
                }
                r => r,
            })
            .and_then(|()| {
                if *no_ai {
                    return Ok(ExitCode::SUCCESS);
                }
                let root = notes_cmd::project_root();
                if ai_cmd::detect(&root).is_empty() && !*ai {
                    return Ok(ExitCode::SUCCESS);
                }
                let configs = ConfigResolver::new(None).map_err(anyhow::Error::msg)?;
                println!();
                ai_cmd::setup_cmd(
                    &configs,
                    &ai_cmd::SetupArgs {
                        agents: &[],
                        only: &[],
                        skip: &[],
                        yes: *ai,
                        dry_run: false,
                    },
                )
            }),
        Some(Command::Ai {
            command: AiCommand::Prompt,
        }) => {
            print!("{}", ai_cmd::SETUP_PROMPT);
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Ai {
            command: AiCommand::Status { json, config },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| ai_cmd::status_cmd(&c, *json)),
        Some(Command::Ai {
            command:
                AiCommand::Setup {
                    agents,
                    only,
                    skip,
                    yes,
                    dry_run,
                    config,
                },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| {
                ai_cmd::setup_cmd(
                    &c,
                    &ai_cmd::SetupArgs {
                        agents,
                        only,
                        skip,
                        yes: *yes,
                        dry_run: *dry_run,
                    },
                )
            }),
        Some(Command::Hook) => hook_cmd::hook_cmd(),
        Some(Command::Lsp { config, .. }) => lsp::serve(config.as_deref()),
        Some(Command::Hooks {
            command: HooksCommand::Install { claude, cursor },
        }) => hook_cmd::install_cmd(*claude, *cursor),
        Some(Command::Context { ticket, config }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| context_cmd::context_cmd(ticket, &c)),
        Some(Command::Unused {
            paths,
            entries,
            json,
            config,
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| {
                let top = notes_cmd::project_root();
                let mut all = entries.clone();
                if let Ok(Some(cfg)) = c.config_for(&top.join("index.ts"))
                    && let Some(list) = cfg
                        .section("unused")
                        .and_then(|u| u.get("entries"))
                        .and_then(|e| e.as_array())
                {
                    all.extend(list.iter().filter_map(|v| v.as_str().map(str::to_owned)));
                }
                unused_cmd::unused_cmd(paths, &c, &all, *json)
            }),
        Some(Command::Summaries {
            paths,
            stdout,
            config,
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| map_cmd::summaries_cmd(paths, &c, *stdout)),
        Some(Command::Report {
            paths,
            json,
            no_history,
            config,
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| report_cmd::report_cmd(paths, &c, *json, !*no_history)),
        Some(Command::Map {
            paths,
            markdown,
            stdout,
            config,
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| map_cmd::map_cmd(paths, &c, *markdown, *stdout)),
        Some(Command::Why { file, symbol, config }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| notes_cmd::why_cmd(file, symbol.as_deref(), &c)),
        Some(Command::Restore {
            file,
            symbol,
            take,
            config,
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| notes_cmd::restore_cmd(file, symbol, *take, &c)),
        Some(Command::Notes {
            command:
                NotesCommand::Add {
                    file,
                    symbol,
                    text,
                    todo,
                    config,
                },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| notes_cmd::add_cmd(file, symbol, text, *todo, &c)),
        Some(Command::Outline { file, json, config }) => outline_cmd(file, *json, config.as_deref()),
        Some(Command::Rules {
            command:
                RulesCommand::Export {
                    targets,
                    fix_dry_run,
                    config,
                },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| rules_cmd::export_cmd(&c, targets, *fix_dry_run)),
        Some(Command::Rules {
            command: RulesCommand::Print { config },
        }) => ConfigResolver::new(config.as_deref())
            .map_err(anyhow::Error::msg)
            .and_then(|c| rules_cmd::print_cmd(&c)),
    };
    result.unwrap_or_else(|e| {
        eprintln!("curator: {e:#}");
        ExitCode::from(2)
    })
}
