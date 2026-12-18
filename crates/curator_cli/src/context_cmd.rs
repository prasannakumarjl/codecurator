//! `curator context <ticket>` (DESIGN §5.4): everything about a ticket in one read — notes and TODOs that
//! mention it (with where their symbol is now), and the commits that mention it with the files they touched.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::Result;
use curator_core::outline::outline;
use curator_core::{ConfigResolver, Resolved};

use crate::notes_cmd::project_root;

const MAX_COMMITS: usize = 30;

struct Hit {
    file: String,
    symbol: String,
    kind: &'static str,
    line: String,
}

/// Lines of notes / TODO sidecars that mention `ticket` (whole word).
fn sidecar_hits(notes_root: &Path, ticket: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    for (dir, kind) in [("notes", "note"), ("todos", "TODO")] {
        let base = notes_root.join(dir);
        if !base.is_dir() {
            continue;
        }
        let mut files: Vec<_> = ignore::WalkBuilder::new(&base)
            .standard_filters(false)
            .build()
            .filter_map(|e| e.ok())
            .map(|e| e.into_path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        files.sort();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            let (mut file, mut symbol) = (String::new(), String::new());
            for l in text.lines() {
                if let Some(t) = l.strip_prefix("# ") {
                    file = t.trim().to_owned();
                } else if let Some(t) = l.strip_prefix("## ") {
                    symbol = t.trim().to_owned();
                } else if l.starts_with("- ") && mentions(l, ticket) {
                    out.push(Hit {
                        file: file.clone(),
                        symbol: symbol.clone(),
                        kind,
                        line: l[2..].to_owned(),
                    });
                }
            }
        }
    }
    out
}

fn mentions(text: &str, ticket: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.match_indices(ticket).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(is_word)
            && !text[i + ticket.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
    })
}

struct Commit {
    hash: String,
    date: String,
    subject: String,
    files: Vec<String>,
}

fn commits(top: &Path, ticket: &str) -> Vec<Commit> {
    let Ok(out) = Command::new("git")
        .current_dir(top)
        .args([
            "log",
            "--all",
            "-i",
            &format!("--grep={ticket}"),
            "--date=short",
            "--format=\u{1}%h\u{2}%ad\u{2}%s",
            "--name-only",
            &format!("-{MAX_COMMITS}"),
        ])
        .output()
    else {
        return vec![];
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut list: Vec<Commit> = Vec::new();
    for l in text.lines() {
        if let Some(head) = l.strip_prefix('\u{1}') {
            let mut p = head.split('\u{2}');
            list.push(Commit {
                hash: p.next().unwrap_or("").into(),
                date: p.next().unwrap_or("").into(),
                subject: p.next().unwrap_or("").into(),
                files: vec![],
            });
        } else if !l.trim().is_empty()
            && let Some(c) = list.last_mut()
        {
            c.files.push(l.trim().to_owned());
        }
    }
    list.retain(|c| {
        mentions(&c.subject, ticket) || c.subject.to_lowercase().contains(&ticket.to_lowercase())
    });
    list
}

/// Where a symbol is now: `OrderList.onPress` → the `OrderList` range (outline is per top-level symbol).
fn where_now(top: &Path, file: &str, symbol: &str, configs: &ConfigResolver) -> Option<String> {
    let path = top.join(file);
    let source = std::fs::read_to_string(&path).ok()?;
    let settings = match configs.resolve(&path).ok()? {
        Resolved::Options(o) => o,
        Resolved::Ignored => return None,
    };
    let o = outline(&path, &source, &settings.organise)?;
    let head = symbol.split('.').next()?;
    let s = o.symbols.iter().find(|s| s.name.split(", ").any(|n| n == head))?;
    Some(format!("lines {}–{}", s.start, s.end))
}

/// The context pack as Markdown.
pub fn pack(ticket: &str, configs: &ConfigResolver) -> Result<String> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let notes_root = match configs
        .resolve(&top.join("index.tsx"))
        .map_err(anyhow::Error::msg)?
    {
        Resolved::Options(o) => top.join(&o.notes.root),
        Resolved::Ignored => top.join(".curator"),
    };
    let hits = sidecar_hits(&notes_root, ticket);
    let mut log = commits(&top, ticket);
    // Sidecar edits are bookkeeping, not code the ticket touched.
    let sidecars = notes_root
        .strip_prefix(&top)
        .unwrap_or(&notes_root)
        .to_string_lossy()
        .into_owned();
    for c in &mut log {
        c.files.retain(|f| !f.starts_with(&format!("{sidecars}/")));
    }
    let mut out = format!("# {ticket}\n");
    if hits.is_empty() && log.is_empty() {
        out.push_str("\nNothing recorded: no notes, TODOs or commits mention it.\n");
        return Ok(out);
    }
    let mut by_file: BTreeMap<&str, Vec<&Hit>> = BTreeMap::new();
    for h in &hits {
        by_file.entry(&h.file).or_default().push(h);
    }
    if !hits.is_empty() {
        out.push_str("\n## Code it touched\n");
        for (file, list) in by_file {
            out.push_str(&format!("\n### {file}\n\n"));
            let mut seen = BTreeSet::new();
            for h in list {
                if seen.insert(&h.symbol) {
                    let now = where_now(&top, file, &h.symbol, configs)
                        .map(|w| format!(" ({w})"))
                        .unwrap_or_else(|| " (no longer found)".into());
                    out.push_str(&format!("- `{}`{now}\n", h.symbol));
                }
                out.push_str(&format!("  - {}: {}\n", h.kind, h.line));
            }
        }
    }
    if !log.is_empty() {
        out.push_str("\n## Commits\n\n");
        for c in &log {
            out.push_str(&format!("- {} {} {}\n", c.hash, c.date, c.subject));
            if !c.files.is_empty() {
                let shown: Vec<&str> = c.files.iter().take(8).map(String::as_str).collect();
                let more = if c.files.len() > 8 {
                    format!(", +{}", c.files.len() - 8)
                } else {
                    String::new()
                };
                out.push_str(&format!("  {}{more}\n", shown.join(", ")));
            }
        }
        if log.len() == MAX_COMMITS {
            out.push_str(&format!("\n(first {MAX_COMMITS} commits)\n"));
        }
    }
    Ok(out)
}

pub fn context_cmd(ticket: &str, configs: &ConfigResolver) -> Result<ExitCode> {
    print!("{}", pack(ticket, configs)?);
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::mentions;

    #[test]
    fn whole_ticket_only() {
        assert!(mentions("- ABC-12 · fix", "ABC-12"));
        assert!(mentions("[ABC-12] fix", "ABC-12"));
        assert!(!mentions("ABC-123 fix", "ABC-12"));
        assert!(!mentions("XABC-12 fix", "ABC-12"));
    }
}
