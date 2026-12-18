//! The full pipeline (clean, then organise) is idempotent: curating its own output changes nothing,
//! so `curator check` passes right after `curator`. Runs on every organise and clean fixture input,
//! at levels `safe` and `aggressive`.

use std::fs;
use std::path::{Path, PathBuf};

use curator_core::options::Level;
use curator_core::{Passes, Settings, curate};

fn inputs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut out = Vec::new();
    let mut dirs = vec![root.join("organise"), root.join("clean")];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.file_stem().is_some_and(|s| s == "input") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn check(path: &Path, source: &str, settings: &Settings) -> Result<(), String> {
    let Some(once) = curate(path, source, settings, Passes::All).output else {
        return Ok(());
    };
    match curate(path, &once, settings, Passes::All).output {
        None => Ok(()),
        Some(twice) => Err(format!(
            "{}: a second run changes the file\n--- once\n{once}\n--- twice\n{twice}",
            path.display()
        )),
    }
}

#[test]
fn curate_twice_changes_nothing() {
    let mut failures = Vec::new();
    let mut count = 0;
    for level in [Level::Safe, Level::Aggressive] {
        let mut settings = Settings::default();
        settings.clean.level = level;
        for input in inputs() {
            let source = fs::read_to_string(&input).unwrap();
            count += 1;
            if let Err(e) = check(&input, &source, &settings) {
                failures.push(e);
            }
        }
    }
    assert!(count > 100, "found only {count} fixture inputs");
    assert!(
        failures.is_empty(),
        "{} not idempotent:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// Organise merges two imports of one module; the merged import then has an unused name, which
/// clean must remove in the same run.
#[test]
fn merged_import_is_cleaned_in_the_same_run() {
    let source = "import React from 'react';\nimport { Text } from 'react-native';\nimport { PAGE_SIZE } from './constants';\nimport { FILTER_MODE } from './constants';\n\nexport default function Panel({ title }) {\n  return <Text>{title} {PAGE_SIZE}</Text>;\n}\n";
    let path = Path::new("src/Panel.js");
    let settings = Settings::default();
    let c = curate(path, source, &settings, Passes::All);
    let out = c.output.expect("changes");
    assert!(out.contains("import { PAGE_SIZE } from './constants';"), "{out}");
    assert!(!out.contains("FILTER_MODE"), "{out}");
    // The note "kept: side effects" from before the merge no longer holds.
    assert!(
        !c.findings
            .iter()
            .any(|f| f.message.contains("FILTER_MODE") && f.message.contains("kept")),
        "{:?}",
        c.findings
    );
    assert!(curate(path, &out, &settings, Passes::All).output.is_none());
}
