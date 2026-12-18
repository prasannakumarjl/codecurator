//! Performance gate (DESIGN §9). Runs the release `curator` on fixed public corpora and fails when a
//! budget in `bench/budgets.json` is exceeded.
//!
//! ```text
//! curator-bench --curator target/release/curator --corpus-dir <dir> [--budgets bench/budgets.json] [--json out.json]
//! ```
//!
//! `<dir>/<name>` must be a git checkout of each corpus entry at its commit (`bench/fetch.sh`).
//!
//! Measured per corpus:
//! - `wholeRepo`: median wall time of `curator check <path>` (cold process, all files, parallel);
//! - `changed`: median wall time of `curator check --changed --base HEAD` with `changedFiles` files edited;
//! - `fileP99`: 99th percentile of one in-process `curate` call per file (the on-save case).
//!
//! The warm-cache budget is not gated: there is no cache yet.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use curator_core::{ConfigResolver, Passes, Resolved, curate};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Corpus {
    name: String,
    commit: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Budgets {
    corpus: Vec<Corpus>,
    budgets_ms: BudgetMs,
    runs: usize,
    changed_files: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetMs {
    whole_repo: f64,
    changed: f64,
    file_p99: f64,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn timed(cmd: &mut Command) -> Result<f64> {
    let start = Instant::now();
    let out = cmd.output().context("running curator")?;
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    // `check` exits 1 when files would change; 2 is a real failure.
    if out.status.code() == Some(2) {
        bail!("curator failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(ms)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ignore::WalkBuilder::new(dir)
        .build()
        .filter_map(|e| e.ok())
        .map(|e| e.into_path())
        .filter(|p| p.is_file() && curator_core::parse::source_type_for(p).is_some())
        .collect();
    out.sort();
    out
}

fn git_head(dir: &Path) -> Result<String> {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

struct Row {
    corpus: String,
    case: &'static str,
    ms: f64,
    budget: f64,
    detail: String,
}

fn run() -> Result<bool> {
    let mut args = std::env::args().skip(1);
    let (mut curator, mut corpus_dir, mut budgets, mut json_out) =
        (None, None, PathBuf::from("bench/budgets.json"), None);
    while let Some(a) = args.next() {
        let mut value = || args.next().context(format!("{a} needs a value"));
        match a.as_str() {
            "--curator" => curator = Some(PathBuf::from(value()?)),
            "--corpus-dir" => corpus_dir = Some(PathBuf::from(value()?)),
            "--budgets" => budgets = PathBuf::from(value()?),
            "--json" => json_out = Some(PathBuf::from(value()?)),
            other => bail!("unknown argument {other}"),
        }
    }
    let curator = std::fs::canonicalize(curator.context("--curator is required")?)?;
    let corpus_dir = corpus_dir.context("--corpus-dir is required")?;
    let config: Budgets = serde_json::from_str(&std::fs::read_to_string(&budgets)?)
        .with_context(|| format!("reading {}", budgets.display()))?;
    let b = &config.budgets_ms;
    let mut rows: Vec<Row> = Vec::new();

    for c in &config.corpus {
        let dir = std::fs::canonicalize(corpus_dir.join(&c.name))
            .with_context(|| format!("corpus {} missing (run bench/fetch.sh)", c.name))?;
        let head = git_head(&dir)?;
        if head != c.commit {
            bail!("{}: checked out at {head}, budgets are for {}", c.name, c.commit);
        }
        let target = dir.join(&c.path);
        let list = files(&target);

        // Whole repo, cold process.
        let mut runs = Vec::new();
        for _ in 0..config.runs {
            runs.push(timed(
                Command::new(&curator).arg("check").arg(&c.path).current_dir(&dir),
            )?);
        }
        rows.push(Row {
            corpus: c.name.clone(),
            case: "wholeRepo",
            ms: median(runs),
            budget: b.whole_repo,
            detail: format!("{} files", list.len()),
        });

        // `--changed` with a few edited files; originals restored afterwards.
        let edited: Vec<(PathBuf, String)> = list
            .iter()
            .step_by((list.len() / config.changed_files.max(1)).max(1))
            .take(config.changed_files)
            .map(|p| Ok((p.clone(), std::fs::read_to_string(p)?)))
            .collect::<Result<_>>()?;
        for (p, text) in &edited {
            std::fs::write(p, format!("{text}\n// bench edit\n"))?;
        }
        let mut runs = Vec::new();
        let result = (|| -> Result<()> {
            for _ in 0..config.runs {
                runs.push(timed(
                    Command::new(&curator)
                        .args(["check", "--changed", "--base", "HEAD"])
                        .current_dir(&dir),
                )?);
            }
            Ok(())
        })();
        for (p, text) in &edited {
            std::fs::write(p, text)?;
        }
        result?;
        rows.push(Row {
            corpus: c.name.clone(),
            case: "changed",
            ms: median(runs),
            budget: b.changed,
            detail: format!("{} files edited", edited.len()),
        });

        // One file at a time, in process (what an editor or the LSP pays per save).
        let configs = ConfigResolver::new(None).map_err(anyhow::Error::msg)?;
        let mut per_file: Vec<f64> = Vec::with_capacity(list.len());
        let mut slowest = (0.0, PathBuf::new());
        for p in &list {
            let Resolved::Options(settings) = configs.resolve(p).map_err(anyhow::Error::msg)? else {
                continue;
            };
            let source = std::fs::read_to_string(p)?;
            let start = Instant::now();
            let _ = curate(p, &source, &settings, Passes::All);
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            if ms > slowest.0 {
                slowest = (ms, p.clone());
            }
            per_file.push(ms);
        }
        per_file.sort_by(f64::total_cmp);
        rows.push(Row {
            corpus: c.name.clone(),
            case: "fileP99",
            ms: percentile(&per_file, 0.99),
            budget: b.file_p99,
            detail: format!(
                "median {:.2} ms, max {:.1} ms ({})",
                percentile(&per_file, 0.5),
                slowest.0,
                slowest.1.strip_prefix(&dir).unwrap_or(&slowest.1).display()
            ),
        });
    }

    let mut ok = true;
    println!("{:<11} {:<10} {:>9} {:>9}  ", "corpus", "case", "ms", "budget");
    for r in &rows {
        let pass = r.ms <= r.budget;
        ok &= pass;
        println!(
            "{:<11} {:<10} {:>9.1} {:>9.0}  {} {}",
            r.corpus,
            r.case,
            r.ms,
            r.budget,
            if pass { "ok  " } else { "OVER" },
            r.detail
        );
    }
    println!("warm cache: not gated (no cache yet)");
    if let Some(out) = json_out {
        let rows: Vec<_> = rows
            .iter()
            .map(|r| json!({ "corpus": r.corpus, "case": r.case, "ms": r.ms, "budgetMs": r.budget, "detail": r.detail }))
            .collect();
        std::fs::write(
            out,
            serde_json::to_string_pretty(&json!({ "ok": ok, "results": rows }))?,
        )?;
    }
    Ok(ok)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("curator-bench: a budget was exceeded");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("curator-bench: {e:#}");
            ExitCode::from(2)
        }
    }
}
