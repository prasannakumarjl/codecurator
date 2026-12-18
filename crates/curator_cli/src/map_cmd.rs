//! `curator map`: `.curator/map.json` (and `CODEMAP.md` with `--markdown`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use curator_core::map::{FileMap, file_map, link_with, markdown};
use curator_core::summaries::folder_summaries;
use curator_core::{ConfigResolver, Resolved};
use rayon::prelude::*;
use serde_json::json;

use crate::notes_cmd::project_root;

/// Map of `files`, keyed by path relative to `top` (forward slashes); files the config ignores are left out.
pub fn build(top: &Path, files: &[PathBuf], configs: &ConfigResolver) -> BTreeMap<String, FileMap> {
    let mut map: BTreeMap<String, FileMap> = files
        .par_iter()
        .filter_map(|p| {
            if !matches!(configs.resolve(p), Ok(Resolved::Options(_))) {
                return None;
            }
            let source = std::fs::read_to_string(p).ok()?;
            let abs = std::fs::canonicalize(p).ok()?;
            let rel = abs.strip_prefix(top).ok()?.to_string_lossy().replace('\\', "/");
            Some((rel, file_map(p, &source)?))
        })
        .collect();
    let project = crate::project::Project::load(top);
    let files: std::collections::BTreeSet<String> = map.keys().cloned().collect();
    link_with(&mut map, |from, spec| project.resolve(from, spec, &files));
    map
}

pub fn map_cmd(paths: &[PathBuf], configs: &ConfigResolver, md: bool, stdout: bool) -> Result<ExitCode> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let roots = if paths.is_empty() {
        vec![top.clone()]
    } else {
        paths.to_vec()
    };
    let files = crate::walk(&roots);
    let map = build(&top, &files, configs);
    if stdout {
        print!(
            "{}",
            if md {
                markdown(&map)
            } else {
                serde_json::to_string_pretty(&map)? + "\n"
            }
        );
        return Ok(ExitCode::SUCCESS);
    }
    let notes_root = match configs
        .resolve(&top.join("index.tsx"))
        .map_err(anyhow::Error::msg)?
    {
        Resolved::Options(o) => o.notes.root.clone(),
        Resolved::Ignored => ".curator".into(),
    };
    let dir = top.join(notes_root);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let out = dir.join("map.json");
    let doc = json!({ "version": 1, "files": map });
    std::fs::write(&out, serde_json::to_string_pretty(&doc)? + "\n")?;
    println!(
        "wrote {} ({} files)",
        out.strip_prefix(&top).unwrap_or(&out).display(),
        map.len()
    );
    if md {
        std::fs::write(top.join("CODEMAP.md"), markdown(&map))?;
        println!("wrote CODEMAP.md");
    }
    let wants_summaries =
        matches!(configs.resolve(&top.join("index.tsx")), Ok(Resolved::Options(o)) if o.ai.folder_summaries);
    if wants_summaries {
        let n = write_summaries(&dir.join("summaries"), &top, &map)?;
        println!(
            "wrote {n} folder summaries to {}",
            dir.join("summaries").display()
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// `<dir>/<folder>.md` per folder (`_root.md` for the project root); stale pages are removed.
/// Folder summaries with packages told apart from aliased project imports.
pub fn summaries(top: &Path, map: &BTreeMap<String, FileMap>) -> BTreeMap<String, String> {
    let project = crate::project::Project::load(top);
    let files: std::collections::BTreeSet<String> = map.keys().cloned().collect();
    folder_summaries(map, |from, spec| project.resolve(from, spec, &files).is_empty())
}

fn write_summaries(dir: &Path, top: &Path, map: &BTreeMap<String, FileMap>) -> Result<usize> {
    const MARK: &str = "<!-- curator:summary -->";
    let pages = summaries(top, map);
    let mut written = std::collections::BTreeSet::new();
    for (folder, text) in &pages {
        let path = dir.join(if folder.is_empty() {
            "_root.md".to_owned()
        } else {
            format!("{folder}.md")
        });
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, format!("{text}\n{MARK}\n"))
            .with_context(|| format!("writing {}", path.display()))?;
        written.insert(path);
    }
    // Pages of folders that are gone: only files Curator wrote (they carry the mark).
    for entry in ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .build()
        .flatten()
    {
        let p = entry.path();
        if p.extension().is_some_and(|e| e == "md")
            && !written.contains(p)
            && std::fs::read_to_string(p).is_ok_and(|t| t.trim_end().ends_with(MARK))
        {
            std::fs::remove_file(p)?;
        }
    }
    // Folders left empty by that (deepest first; `remove_dir` only removes empty ones).
    let mut dirs: Vec<PathBuf> = ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_dir()) && e.path() != dir)
        .map(|e| e.into_path())
        .collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in dirs {
        let _ = std::fs::remove_dir(&d);
    }
    Ok(pages.len())
}

/// `curator summaries [paths]`: write `.curator/summaries/`, or print the pages under `paths` with `--stdout`.
pub fn summaries_cmd(paths: &[PathBuf], configs: &ConfigResolver, stdout: bool) -> Result<ExitCode> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let map = build(&top, &crate::walk(std::slice::from_ref(&top)), configs);
    if stdout {
        let prefixes: Vec<String> = paths
            .iter()
            .map(|p| {
                let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                abs.strip_prefix(&top)
                    .unwrap_or(&abs)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        for (folder, text) in summaries(&top, &map) {
            let wanted = prefixes.is_empty()
                || prefixes
                    .iter()
                    .any(|p| p.is_empty() || folder == *p || folder.starts_with(&format!("{p}/")));
            if wanted {
                println!("{text}");
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let notes_root = match configs
        .resolve(&top.join("index.tsx"))
        .map_err(anyhow::Error::msg)?
    {
        Resolved::Options(o) => o.notes.root.clone(),
        Resolved::Ignored => ".curator".into(),
    };
    let dir = top.join(notes_root).join("summaries");
    let n = write_summaries(&dir, &top, &map)?;
    println!("wrote {n} folder summaries to {}", dir.display());
    Ok(ExitCode::SUCCESS)
}
