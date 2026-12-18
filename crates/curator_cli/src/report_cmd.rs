//! `curator report`: how curated a project is — organised %, clean %, files without advice, a 0–100 score,
//! clutter remaining by rule, the largest and noisiest files — and the trend, from
//! `.curator/report-history.jsonl` (one line per run, `--no-history` to skip). Never changes source files.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode};

use anyhow::{Context, Result};
use curator_core::{ConfigResolver, Passes, Resolved, Severity, curate};
use rayon::prelude::*;
use serde_json::{Value, json};

use crate::notes_cmd::{civil, project_root, today_days};

struct FileStats {
    rel: String,
    lines: usize,
    organised: bool,
    clean: bool,
    findings: Vec<(String, Severity)>,
}

fn stats(path: &Path, top: &Path, configs: &ConfigResolver) -> Option<FileStats> {
    let Ok(Resolved::Options(settings)) = configs.resolve(path) else {
        return None;
    };
    let source = std::fs::read_to_string(path).ok()?;
    let organised = curate(path, &source, &settings, Passes::Organise);
    let cleaned = curate(path, &source, &settings, Passes::Clean);
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let rel = abs
        .strip_prefix(top)
        .unwrap_or(&abs)
        .to_string_lossy()
        .replace('\\', "/");
    Some(FileStats {
        rel,
        lines: source.lines().count(),
        organised: organised.output.is_none()
            && organised.findings.iter().all(|f| f.severity != Severity::Error),
        clean: cleaned.output.is_none(),
        // Organise info (hoists, Flow skips) explains layout; it is not clutter.
        findings: organised
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .chain(&cleaned.findings)
            .map(|f| (f.code.clone(), f.severity))
            .collect(),
    })
}

/// Score: half organised, 30 % clean, 20 % files without advice.
fn score(files: usize, organised: usize, clean: usize, quiet: usize) -> u32 {
    if files == 0 {
        return 100;
    }
    let r = |n: usize| n as f64 / files as f64;
    (100.0 * (0.5 * r(organised) + 0.3 * r(clean) + 0.2 * r(quiet))).round() as u32
}

fn pct(n: usize, of: usize) -> String {
    if of == 0 {
        "100.0%".into()
    } else {
        format!("{:.1}%", 100.0 * n as f64 / of as f64)
    }
}

fn short_head(top: &Path) -> Option<String> {
    let out = Process::new("git")
        .arg("-C")
        .arg(top)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

pub fn report_cmd(
    paths: &[PathBuf],
    configs: &ConfigResolver,
    as_json: bool,
    history: bool,
) -> Result<ExitCode> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let roots = if paths.is_empty() {
        vec![top.clone()]
    } else {
        paths.to_vec()
    };
    let scope = if paths.is_empty() {
        ".".to_owned()
    } else {
        let mut s: Vec<String> = paths
            .iter()
            .map(|p| {
                let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                abs.strip_prefix(&top)
                    .unwrap_or(&abs)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        s.sort();
        s.join(" ")
    };
    let files = crate::walk(&roots);
    let mut all: Vec<FileStats> = files.par_iter().filter_map(|p| stats(p, &top, configs)).collect();
    all.sort_by(|a, b| a.rel.cmp(&b.rel));

    let n = all.len();
    let organised = all.iter().filter(|f| f.organised).count();
    let clean = all.iter().filter(|f| f.clean).count();
    let quiet = all.iter().filter(|f| f.findings.is_empty()).count();
    let total = score(n, organised, clean, quiet);
    let mut by_rule: BTreeMap<String, usize> = BTreeMap::new();
    for f in &all {
        for (code, _) in &f.findings {
            *by_rule.entry(code.clone()).or_default() += 1;
        }
    }
    let mut rules: Vec<(&String, &usize)> = by_rule.iter().collect();
    rules.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut largest: Vec<&FileStats> = all.iter().collect();
    largest.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.rel.cmp(&b.rel)));
    largest.truncate(5);
    let mut noisiest: Vec<&FileStats> = all.iter().filter(|f| !f.findings.is_empty()).collect();
    noisiest.sort_by(|a, b| b.findings.len().cmp(&a.findings.len()).then(a.rel.cmp(&b.rel)));
    noisiest.truncate(5);

    // History lives in the notes root of the project (`.curator` by default).
    let notes_root = match configs.resolve(&top.join("index.tsx")) {
        Ok(Resolved::Options(o)) => o.notes.root.clone(),
        _ => ".curator".into(),
    };
    let history_path = top.join(notes_root).join("report-history.jsonl");
    let previous: Option<Value> = std::fs::read_to_string(&history_path).ok().and_then(|t| {
        t.lines()
            .rev()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v["scope"] == scope.as_str())
    });
    let date = civil(today_days());
    let entry = json!({
        "date": date,
        "commit": short_head(&top),
        "scope": scope,
        "files": n,
        "organised": organised,
        "clean": clean,
        "quiet": quiet,
        "score": total,
        "byRule": by_rule,
    });

    if as_json {
        let doc = json!({
            "report": entry,
            "previous": previous,
            "largest": largest.iter().map(|f| json!({"file": f.rel, "lines": f.lines})).collect::<Vec<_>>(),
            "noisiest": noisiest.iter().map(|f| json!({"file": f.rel, "findings": f.findings.len()})).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&doc)?);
    } else {
        let mut out = std::io::stdout().lock();
        writeln!(out, "Curator report: {n} files ({scope})")?;
        let trend = previous.as_ref().and_then(|p| {
            let before = p["score"].as_i64()?;
            let delta = i64::from(total) - before;
            Some(format!(
                " ({}{delta} since {})",
                if delta >= 0 { "+" } else { "" },
                p["date"].as_str()?
            ))
        });
        writeln!(out, "Score {total}/100{}", trend.unwrap_or_default())?;
        writeln!(out, "  organised  {organised:>6} / {n}  {}", pct(organised, n))?;
        writeln!(out, "  clean      {clean:>6} / {n}  {}", pct(clean, n))?;
        writeln!(out, "  no advice  {quiet:>6} / {n}  {}", pct(quiet, n))?;
        if !rules.is_empty() {
            writeln!(out, "\nRemaining, by rule")?;
            for (code, count) in rules.iter().take(12) {
                writeln!(out, "  {count:>6}  {code}")?;
            }
        }
        if !largest.is_empty() {
            writeln!(out, "\nLargest files")?;
            for f in &largest {
                writeln!(out, "  {:>6}  {}", f.lines, f.rel)?;
            }
        }
        if !noisiest.is_empty() {
            writeln!(out, "\nMost findings")?;
            for f in &noisiest {
                writeln!(out, "  {:>6}  {}", f.findings.len(), f.rel)?;
            }
        }
    }
    if history {
        if let Some(dir) = history_path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&history_path)
            .with_context(|| format!("writing {}", history_path.display()))?;
        writeln!(f, "{}", serde_json::to_string(&entry)?)?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn scores() {
        assert_eq!(score(0, 0, 0, 0), 100);
        assert_eq!(score(10, 10, 10, 10), 100);
        assert_eq!(score(10, 5, 10, 0), 55);
    }
}
