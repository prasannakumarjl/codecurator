//! `curator notes extract` and `curator notes list`.

use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use curator_core::notes::{EntryKind, extract_kinds, merge_sidecar, sidecar_path};
use curator_core::{ConfigResolver, Entry, Finding, Origin, Resolved, Severity};
use rayon::prelude::*;

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
pub(crate) fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn today_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64 / 86_400)
}

fn days_of(date: &str) -> Option<i64> {
    let mut it = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    // Inverse of `civil`.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Line → commit, from one `git blame --porcelain`. Empty outside git or for uncommitted lines.
fn blame(path: &Path) -> HashMap<usize, Origin> {
    let Some(dir) = path.parent() else {
        return HashMap::new();
    };
    let Ok(out) = Process::new("git")
        .arg("-C")
        .arg(dir)
        .args(["blame", "--porcelain", "--"])
        .arg(path.file_name().unwrap_or_default())
        .output()
    else {
        return HashMap::new();
    };
    if !out.status.success() {
        return HashMap::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut dates: HashMap<String, String> = HashMap::new();
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut current = String::new();
    for l in text.lines() {
        if l.starts_with('\t') {
            continue;
        }
        let mut parts = l.split(' ');
        let first = parts.next().unwrap_or("");
        if first.len() == 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            current = first.to_owned();
            if let Some(line) = parts.nth(1).and_then(|n| n.parse().ok()) {
                lines.push((line, current.clone()));
            }
        } else if first == "author-time"
            && let Some(t) = parts.next().and_then(|t| t.parse::<i64>().ok())
        {
            dates.insert(current.clone(), civil(t.div_euclid(86_400)));
        }
    }
    lines
        .into_iter()
        .filter(|(_, h)| !h.starts_with("0000000"))
        .map(|(n, h)| {
            let date = dates.get(&h).cloned().unwrap_or_default();
            (
                n,
                Origin {
                    hash: h[..7].to_owned(),
                    date,
                },
            )
        })
        .collect()
}

pub fn project_root() -> PathBuf {
    Process::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

struct FileNotes {
    path: PathBuf,
    rel: PathBuf,
    root: PathBuf,
    source: String,
    output: Option<String>,
    entries: Vec<Entry>,
    findings: Vec<Finding>,
}

fn extract_file(path: &Path, top: &Path, configs: &ConfigResolver) -> Result<Option<FileNotes>> {
    extract_file_kinds(
        path,
        top,
        configs,
        &[EntryKind::Note, EntryKind::Todo, EntryKind::Graveyard],
    )
}

pub(crate) struct Moved {
    pub output: String,
    pub entries: usize,
}

/// Move comments of `kinds` out of one file and into its sidecars (for the after-edit hook).
pub(crate) fn extract_one(
    path: &Path,
    configs: &ConfigResolver,
    kinds: &[EntryKind],
) -> Result<Option<Moved>> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let Some(f) = extract_file_kinds(path, &top, configs, kinds)? else {
        return Ok(None);
    };
    let Some(output) = f.output else { return Ok(None) };
    let lang = f
        .rel
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("js")
        .to_owned();
    for kind in [EntryKind::Note, EntryKind::Todo, EntryKind::Graveyard] {
        let entries: Vec<&Entry> = f.entries.iter().filter(|e| e.kind == kind).collect();
        if entries.is_empty() {
            continue;
        }
        let target = sidecar_path(&f.root, &f.rel, kind);
        let existing = std::fs::read_to_string(&target).unwrap_or_default();
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            &target,
            merge_sidecar(&existing, &f.rel.display().to_string(), &entries, &lang),
        )?;
    }
    Ok(Some(Moved {
        output,
        entries: f.entries.len(),
    }))
}

fn extract_file_kinds(
    path: &Path,
    top: &Path,
    configs: &ConfigResolver,
    kinds: &[EntryKind],
) -> Result<Option<FileNotes>> {
    let settings = match configs.resolve(path).map_err(anyhow::Error::msg)? {
        Resolved::Ignored => return Ok(None),
        Resolved::Options(o) => o,
    };
    let source = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let rel = abs.strip_prefix(top).unwrap_or(path).to_path_buf();
    // Blame only files that move something: one `git blame` per such file.
    let origins: std::sync::OnceLock<HashMap<usize, Origin>> = std::sync::OnceLock::new();
    let today = Origin {
        hash: String::new(),
        date: civil(today_days()),
    };
    let result = extract_kinds(
        &rel,
        &source,
        &settings.notes,
        &|line| {
            Some(
                origins
                    .get_or_init(|| blame(&abs))
                    .get(&line)
                    .cloned()
                    .unwrap_or_else(|| today.clone()),
            )
        },
        kinds,
    );
    Ok(Some(FileNotes {
        path: path.to_path_buf(),
        rel,
        root: top.join(&settings.notes.root),
        source,
        output: result.output,
        entries: result.entries,
        findings: result.findings,
    }))
}

pub fn extract_cmd(
    files: &[PathBuf],
    configs: &ConfigResolver,
    dry_run: bool,
    verbose: bool,
) -> Result<ExitCode> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let results: Vec<Result<Option<FileNotes>>> =
        files.par_iter().map(|p| extract_file(p, &top, configs)).collect();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut counts: BTreeMap<EntryKind, usize> = BTreeMap::new();
    let mut changed = 0;
    let mut failed = false;
    // Sidecar path → (title, language, entries), merged after all files are read.
    let mut sidecars: BTreeMap<PathBuf, (String, String, Vec<Entry>)> = BTreeMap::new();
    for r in results {
        let f = match r {
            Ok(Some(f)) => f,
            Ok(None) => continue,
            Err(e) => {
                eprintln!("curator: {e:#}");
                failed = true;
                continue;
            }
        };
        for finding in &f.findings {
            failed |= finding.severity == Severity::Error;
            if finding.severity != Severity::Info || verbose {
                writeln!(
                    out,
                    "{}: [{}] {}",
                    f.path.display(),
                    finding.code,
                    finding.message
                )?;
            }
        }
        let Some(output) = &f.output else { continue };
        changed += 1;
        let lang = f
            .rel
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("js")
            .to_owned();
        for e in &f.entries {
            *counts.entry(e.kind).or_default() += 1;
            let target = sidecar_path(&f.root, &f.rel, e.kind);
            sidecars
                .entry(target)
                .or_insert_with(|| (f.rel.display().to_string(), lang.clone(), Vec::new()))
                .2
                .push(e.clone());
        }
        if dry_run {
            let name = f.path.display().to_string();
            write!(
                out,
                "{}",
                similar::TextDiff::from_lines(&f.source, output)
                    .unified_diff()
                    .header(&name, &name)
            )?;
        } else {
            std::fs::write(&f.path, output).with_context(|| format!("writing {}", f.path.display()))?;
            writeln!(out, "extracted {}", f.path.display())?;
        }
    }
    for (target, (title, lang, entries)) in &sidecars {
        let existing = std::fs::read_to_string(target).unwrap_or_default();
        let refs: Vec<&Entry> = entries.iter().collect();
        let merged = merge_sidecar(&existing, title, &refs, lang);
        if dry_run {
            writeln!(out, "would write {}", target.display())?;
            continue;
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        std::fs::write(target, merged).with_context(|| format!("writing {}", target.display()))?;
    }
    let n = |k| counts.get(&k).copied().unwrap_or(0);
    writeln!(
        out,
        "{} files checked, {changed} {}: {} notes, {} TODOs, {} graveyard blocks",
        files.len(),
        if dry_run { "would change" } else { "changed" },
        n(EntryKind::Note),
        n(EntryKind::Todo),
        n(EntryKind::Graveyard)
    )?;
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Print the TODOs in the sidecars, marking those older than `todoStaleDays`.
pub fn list_cmd(configs: &ConfigResolver, stale_only: bool) -> Result<ExitCode> {
    let top = project_root();
    let settings = match configs
        .resolve(&top.join("index.ts"))
        .map_err(anyhow::Error::msg)?
    {
        Resolved::Options(o) => o,
        Resolved::Ignored => return Ok(ExitCode::SUCCESS),
    };
    let dir = top.join(&settings.notes.root).join("todos");
    let today = today_days();
    let stale_days = i64::from(settings.notes.todo_stale_days);
    let mut sidecars: Vec<PathBuf> = ignore::WalkBuilder::new(&dir)
        .standard_filters(false)
        .build()
        .filter_map(|e| e.ok())
        .map(|e| e.into_path())
        .filter(|p| p.to_string_lossy().ends_with(".todos.md"))
        .collect();
    sidecars.sort();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let (mut total, mut stale) = (0, 0);
    for s in sidecars {
        let text = std::fs::read_to_string(&s)?;
        let mut file = String::new();
        let mut symbol = String::new();
        for line in text.lines() {
            if let Some(t) = line.strip_prefix("# ") {
                file = t.to_owned();
            } else if let Some(t) = line.strip_prefix("## ") {
                symbol = t.to_owned();
            } else if let Some(item) = line.strip_prefix("- ") {
                total += 1;
                let date = item.split(" · ").nth(1).unwrap_or("");
                let age = days_of(date).map(|d| today - d);
                let is_stale = age.is_some_and(|a| a > stale_days);
                stale += usize::from(is_stale);
                if stale_only && !is_stale {
                    continue;
                }
                let mark = if is_stale {
                    format!(" (stale, {} days)", age.unwrap_or(0))
                } else {
                    String::new()
                };
                writeln!(out, "{file} {symbol}{mark}: {item}")?;
            }
        }
    }
    writeln!(out, "{total} TODOs, {stale} older than {stale_days} days")?;
    Ok(ExitCode::SUCCESS)
}

/// Notes root and project-relative path for a source file.
fn locate(file: &Path, configs: &ConfigResolver) -> Result<(PathBuf, PathBuf, curator_core::NotesOptions)> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let abs = std::fs::canonicalize(file).with_context(|| format!("no such file: {}", file.display()))?;
    let rel = abs
        .strip_prefix(&top)
        .map(Path::to_path_buf)
        .map_err(|_| anyhow::anyhow!("{} is outside the project", file.display()))?;
    let notes = match configs.resolve(&abs).map_err(anyhow::Error::msg)? {
        Resolved::Options(o) => o.notes.clone(),
        Resolved::Ignored => Default::default(),
    };
    Ok((top.join(&notes.root), rel, notes))
}

/// `curator why <file> [symbol]`.
pub fn why_cmd(file: &Path, symbol: Option<&str>, configs: &ConfigResolver) -> Result<ExitCode> {
    let (root, rel, _) = locate(file, configs)?;
    println!("{}", curator_core::notes::why(&root, &rel, symbol));
    Ok(ExitCode::SUCCESS)
}

/// `curator notes add <file> <symbol> <text> [--todo]`.
pub fn add_cmd(
    file: &Path,
    symbol: &str,
    text: &str,
    todo: bool,
    configs: &ConfigResolver,
) -> Result<ExitCode> {
    let (root, rel, options) = locate(file, configs)?;
    let kind = if todo { EntryKind::Todo } else { EntryKind::Note };
    let entry = curator_core::notes::manual_entry(kind, symbol, text, &options, &civil(today_days()));
    let target = sidecar_path(&root, &rel, kind);
    let existing = std::fs::read_to_string(&target).unwrap_or_default();
    let lang = rel.extension().and_then(|e| e.to_str()).unwrap_or("js");
    let merged = merge_sidecar(&existing, &rel.display().to_string(), &[&entry], lang);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&target, merged)?;
    println!(
        "added to {}",
        target.strip_prefix(project_root()).unwrap_or(&target).display()
    );
    Ok(ExitCode::SUCCESS)
}

/// `curator restore <file> <symbol> [--take N]`: print removed code; `--take` also deletes it from
/// the graveyard (paste it back yourself: the sidecar does not record where it was).
pub fn restore_cmd(
    file: &Path,
    symbol: &str,
    take: Option<usize>,
    configs: &ConfigResolver,
) -> Result<ExitCode> {
    let (root, rel, _) = locate(file, configs)?;
    let target = sidecar_path(&root, &rel, EntryKind::Graveyard);
    let text = std::fs::read_to_string(&target).unwrap_or_default();
    let blocks = curator_core::notes::buried(&text, symbol);
    if blocks.is_empty() {
        println!("no removed code recorded for {} {symbol}", rel.display());
        return Ok(ExitCode::SUCCESS);
    }
    match take {
        None => {
            for (i, b) in blocks.iter().enumerate() {
                println!("[{}] {} ({})\n{}\n", i + 1, b.symbol, b.origin, b.code);
            }
            println!(
                "`curator restore {} {symbol} --take N` prints block N and removes it from the graveyard.",
                file.display()
            );
        }
        Some(n) => {
            let Some(b) = n.checked_sub(1).and_then(|i| blocks.get(i)) else {
                anyhow::bail!(
                    "there are {} blocks; --take takes 1 to {}",
                    blocks.len(),
                    blocks.len()
                );
            };
            println!("{}", b.code);
            let rest = curator_core::notes::unbury(&text, b);
            if rest.lines().any(|l| l.starts_with("## ")) {
                std::fs::write(&target, rest)?;
            } else {
                std::fs::remove_file(&target)?;
            }
            eprintln!(
                "removed block {n} from {}",
                target.strip_prefix(project_root()).unwrap_or(&target).display()
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(20_440), "2025-12-18");
        for d in [0, 59, 60, 11_016, 20_440, 30_000] {
            assert_eq!(days_of(&civil(d)), Some(d));
        }
    }
}
