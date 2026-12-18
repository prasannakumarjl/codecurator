//! Helpers shared by the fixture harnesses.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn find_named(dir: &Path, stem: &str) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_stem().and_then(|s| s.to_str()) == Some(stem) && p.extension().is_some_and(|e| e != "json")
    })
}

pub fn bless() -> bool {
    std::env::var_os("CURATOR_BLESS").is_some()
}

/// Findings as JSON without messages, unless the expected entry has one.
pub fn compare_report(dir: &Path, actual: &[curator_core::Finding]) -> Result<(), String> {
    let actual: Vec<Value> = actual.iter().map(|f| serde_json::to_value(f).unwrap()).collect();
    let path = dir.join("report.json");
    if bless() && !actual.is_empty() {
        fs::write(&path, serde_json::to_string_pretty(&actual).unwrap() + "\n").unwrap();
    }
    let expected: Vec<Value> = if path.exists() {
        serde_json::from_str(&fs::read_to_string(&path).unwrap())
            .map_err(|e| format!("bad report.json: {e}"))?
    } else {
        vec![]
    };
    if expected.len() != actual.len() {
        return Err(format!(
            "expected {} findings, got {}:\n{}",
            expected.len(),
            actual.len(),
            serde_json::to_string_pretty(&actual).unwrap()
        ));
    }
    for (e, a) in expected.iter().zip(&actual) {
        for key in ["severity", "code", "component", "message"] {
            if let Some(ev) = e.get(key)
                && Some(ev) != a.get(key)
            {
                return Err(format!("finding `{key}`: expected {ev}, got {:?}", a.get(key)));
            }
        }
    }
    Ok(())
}

pub fn diff(expected: &str, actual: &str) -> String {
    similar::TextDiff::from_lines(expected, actual)
        .unified_diff()
        .header("expected", "actual")
        .to_string()
}
