//! `curator rules export` and `curator rules print`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use curator_core::rules::{Target, apply, imports_agents, render};
use curator_core::{ConfigResolver, Resolved, Settings};

use crate::notes_cmd::project_root;

/// Settings at the project root (as for a file there), so the rules match what `curator` does.
fn root_settings(root: &Path, configs: &ConfigResolver) -> Result<Settings> {
    Ok(
        match configs
            .resolve(&root.join("index.tsx"))
            .map_err(anyhow::Error::msg)?
        {
            Resolved::Options(o) => (*o).clone(),
            Resolved::Ignored => Settings::default(),
        },
    )
}

pub fn print_cmd(configs: &ConfigResolver) -> Result<ExitCode> {
    let root = project_root();
    let settings = root_settings(&root, configs)?;
    println!("{}", render(&settings));
    Ok(ExitCode::SUCCESS)
}

pub fn export_cmd(configs: &ConfigResolver, targets: &[String], dry_run: bool) -> Result<ExitCode> {
    let root = project_root();
    let settings = root_settings(&root, configs)?;
    let names: Vec<String> = if !targets.is_empty() {
        targets.to_vec()
    } else if !settings.ai.rules.is_empty() {
        settings.ai.rules.clone()
    } else {
        // `agents` plus every agent whose setup already exists.
        Target::ALL
            .iter()
            .filter(|t| **t == Target::Agents || root.join(t.marker()).exists())
            .map(|t| format!("{t:?}").to_lowercase())
            .collect()
    };
    let mut chosen: Vec<Target> = Vec::new();
    for n in &names {
        let Some(t) = Target::parse(n) else {
            bail!("unknown rules target `{n}` (use agents, claude, cursor, copilot, windsurf)");
        };
        if !chosen.contains(&t) {
            chosen.push(t);
        }
    }
    let mut body = render(&settings);
    // Point agents at the map, summaries and MCP tools when the project has them.
    if let Some(ctx) = crate::ai_cmd::context_section(&root, &settings.notes.root) {
        body = format!("{body}\n\n{}", ctx.trim_end());
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut changed = 0;
    for t in chosen {
        let path: PathBuf = root.join(t.path());
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        if t == Target::Claude && imports_agents(&existing) && !existing.contains("<!-- curator:start") {
            writeln!(out, "skipped CLAUDE.md (it imports @AGENTS.md)")?;
            continue;
        }
        let text = apply(t, &existing, &body);
        if text == existing {
            writeln!(out, "unchanged {}", t.path().display())?;
            continue;
        }
        changed += 1;
        if dry_run {
            let name = t.path().display().to_string();
            write!(
                out,
                "{}",
                similar::TextDiff::from_lines(&existing, &text)
                    .unified_diff()
                    .header(&name, &name)
            )?;
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        writeln!(out, "wrote {}", t.path().display())?;
    }
    if changed == 0 {
        writeln!(out, "rules up to date")?;
    }
    Ok(ExitCode::SUCCESS)
}
