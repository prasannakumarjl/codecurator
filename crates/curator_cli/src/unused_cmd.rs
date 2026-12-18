//! `curator unused`: exports, files and dependencies nothing uses (report only, never edits).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use curator_core::unused::{ModuleFacts, analyze, is_entry, module_facts, package_of};
use curator_core::{ConfigResolver, Resolved};
use globset::{Glob, GlobSetBuilder};
use rayon::prelude::*;
use serde_json::json;

use crate::notes_cmd::project_root;

/// Root config files whose text may name a package used without an import (plugins, presets).
const CONFIG_TEXT: &[&str] = &[
    "package.json",
    "app.json",
    "app.config.js",
    "app.config.ts",
    "babel.config.js",
    "metro.config.js",
    "next.config.js",
    "next.config.mjs",
    "next.config.ts",
    "tailwind.config.js",
    "tailwind.config.ts",
    "postcss.config.js",
    "postcss.config.mjs",
    "vite.config.ts",
    "vite.config.js",
    "jest.config.js",
    "react-native.config.js",
    ".babelrc",
    ".eslintrc.js",
    ".eslintrc.json",
    "eslint.config.js",
    "eslint.config.mjs",
    "tsconfig.json",
];

pub fn unused_cmd(
    paths: &[PathBuf],
    configs: &ConfigResolver,
    entries: &[String],
    as_json: bool,
) -> Result<ExitCode> {
    let top = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let roots = if paths.is_empty() {
        vec![top.clone()]
    } else {
        paths.to_vec()
    };
    let mut globs = GlobSetBuilder::new();
    for e in entries {
        globs.add(Glob::new(e)?);
    }
    let globs = globs.build()?;
    let files = crate::walk(&roots);
    let facts: BTreeMap<String, ModuleFacts> = files
        .par_iter()
        .filter_map(|p| {
            if !matches!(configs.resolve(p), Ok(Resolved::Options(_))) {
                return None;
            }
            let source = std::fs::read_to_string(p).ok()?;
            let abs = std::fs::canonicalize(p).ok()?;
            let rel = abs.strip_prefix(&top).ok()?.to_string_lossy().replace('\\', "/");
            Some((rel, module_facts(p, &source)?))
        })
        .collect();
    let project = crate::project::Project::load(&top);
    let names: BTreeSet<String> = facts.keys().cloned().collect();
    let entry_files = project.entry_files(&names);
    let result = analyze(
        &facts,
        |from, spec| project.resolve(from, spec, &names),
        |rel| is_entry(rel) || entry_files.contains(rel) || globs.is_match(rel),
    );

    // Dependencies: `dependencies` of the root package.json no file imports and no root config names.
    let mut deps_unused: Vec<String> = Vec::new();
    if let Ok(pkg) = std::fs::read_to_string(top.join("package.json"))
        && let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&pkg)
        && let Some(deps) = pkg.get("dependencies").and_then(|d| d.as_object())
    {
        let imported: BTreeSet<&str> = facts
            .values()
            .flat_map(|f| {
                f.imports
                    .iter()
                    .map(|(s, _)| s)
                    .chain(f.reexports.iter().map(|(s, _, _)| s))
                    .chain(f.stars.iter())
            })
            .filter_map(|s| package_of(s))
            .collect();
        let config_text: String = CONFIG_TEXT
            .iter()
            .filter(|n| **n != "package.json")
            .filter_map(|n| std::fs::read_to_string(top.join(n)).ok())
            .collect::<Vec<_>>()
            .join("\n");
        let scripts = pkg.get("scripts").map(|s| s.to_string()).unwrap_or_default();
        for name in deps.keys() {
            let in_config = config_text.contains(&format!("'{name}"))
                || config_text.contains(&format!("\"{name}"))
                || scripts.contains(name.as_str());
            if !imported.contains(name.as_str()) && !name.starts_with("@types/") && !in_config {
                deps_unused.push(name.clone());
            }
        }
    }

    if as_json {
        let doc = json!({
            "exports": result.exports,
            "files": result.files,
            "dependencies": deps_unused,
        });
        println!("{}", serde_json::to_string_pretty(&doc)?);
        return Ok(ExitCode::SUCCESS);
    }
    let mut out = std::io::stdout().lock();
    let export_count: usize = result.exports.values().map(Vec::len).sum();
    writeln!(
        out,
        "{} files, {export_count} unused exports in {} files, {} unused files, {} unused dependencies",
        facts.len(),
        result.exports.len(),
        result.files.len(),
        deps_unused.len()
    )?;
    if !result.exports.is_empty() {
        writeln!(out, "\nUnused exports")?;
        for (file, names) in &result.exports {
            writeln!(out, "  {file}: {}", names.join(", "))?;
        }
    }
    if !result.files.is_empty() {
        writeln!(
            out,
            "\nFiles nothing imports (add entry points with --entry or \"unused\": {{ \"entries\": [...] }})"
        )?;
        for f in &result.files {
            writeln!(out, "  {f}")?;
        }
    }
    if !deps_unused.is_empty() {
        writeln!(out, "\nDependencies no file imports")?;
        for d in &deps_unused {
            writeln!(out, "  {d}")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
