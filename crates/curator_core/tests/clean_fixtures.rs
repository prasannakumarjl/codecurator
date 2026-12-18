//! Fixture harness for clean.
//!
//! Layout: `fixtures/clean/<case>/input.<ext>` and `output.<ext>` (absent output = unchanged), plus
//! optional `options.json` (`{ "clean": { … }, "tsPreservesImports": true }`; a `hardcodedColors.tokens`
//! path is read relative to the case) and `report.json`.
//!
//! Every case checks: the output, idempotence, that the output parses, and the findings.

use std::fs;
use std::path::{Path, PathBuf};

use curator_core::{CleanOptions, ParseOutcome, clean, parse_check};
use serde_json::Value;

mod common;
use common::{compare_report, diff, find_named};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/clean")
}

fn options_for(dir: &Path) -> CleanOptions {
    let p = dir.join("options.json");
    if !p.exists() {
        return CleanOptions::default();
    }
    let v: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
    let mut o: CleanOptions = v
        .get("clean")
        .map(|c| serde_json::from_value(c.clone()).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .unwrap_or_default();
    o.ts_preserves_imports = v
        .get("tsPreservesImports")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if let Some(t) = o
        .rules
        .get("hardcodedColors")
        .and_then(|r| r.get("tokens"))
        .and_then(Value::as_str)
    {
        let file = std::path::absolute(dir.join(t)).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        o.color_tokens = Some(std::sync::Arc::new(
            curator_core::colors::parse_tokens(&file, &text).unwrap(),
        ));
    }
    o.allow_new_files = v.get("allowNewFiles").and_then(Value::as_bool).unwrap_or(false);
    o.validate().unwrap();
    o
}

fn check_case(dir: &Path) -> Result<(), String> {
    let input_path = find_named(dir, "input").ok_or("missing input.*")?;
    let output_path = find_named(dir, "output").unwrap_or_else(|| {
        dir.join(format!(
            "output.{}",
            input_path.extension().unwrap().to_string_lossy()
        ))
    });
    let options = options_for(dir);
    let input = fs::read_to_string(&input_path).unwrap();
    let result = clean(&input_path, &input, &options);
    let actual = result.output.clone().unwrap_or_else(|| input.clone());
    if common::bless() && !output_path.exists() && result.output.is_some() {
        fs::write(&output_path, &actual).unwrap();
    }
    let expected = if output_path.exists() {
        fs::read_to_string(&output_path).unwrap()
    } else {
        input.clone()
    };
    if actual != expected {
        return Err(format!("output differs:\n{}", diff(&expected, &actual)));
    }
    // The same case with `\r\n` line endings gives the same output with `\r\n`.
    if !input.contains('\r') {
        let crlf = clean(&input_path, &input.replace('\n', "\r\n"), &options);
        let got = crlf.output.unwrap_or_else(|| input.replace('\n', "\r\n"));
        if got != expected.replace('\n', "\r\n") {
            return Err(format!(
                "differs with CRLF line endings:\n{}",
                diff(&expected, &got.replace("\r\n", "\n"))
            ));
        }
    }
    // Created files are compared with `created/<name>` (the real path must not exist, or no file is made).
    let created_dir = dir.join("created");
    let mut created: Vec<String> = Vec::new();
    for (p, text) in &result.new_files {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let want = created_dir.join(&name);
        if common::bless() && !want.exists() {
            fs::create_dir_all(&created_dir).unwrap();
            fs::write(&want, text).unwrap();
        }
        let expected = fs::read_to_string(&want).map_err(|_| format!("unexpected new file {name}"))?;
        if &expected != text {
            return Err(format!("{name} differs:\n{}", diff(&expected, text)));
        }
        created.push(name);
    }
    if created_dir.exists() {
        for e in fs::read_dir(&created_dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !created.contains(&name) {
                return Err(format!("{name} was not created"));
            }
        }
    }
    if let Some(second) = clean(&output_path, &expected, &options).output {
        return Err(format!("not idempotent:\n{}", diff(&expected, &second)));
    }
    if !matches!(parse_check(&output_path, &expected), ParseOutcome::Ok { .. }) {
        return Err("output does not parse".into());
    }
    compare_report(dir, &result.findings)
}

#[test]
fn clean_fixtures() {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty());
    let failures: Vec<String> = dirs
        .iter()
        .filter_map(|d| {
            check_case(d)
                .err()
                .map(|e| format!("── {} ──\n{e}", d.file_name().unwrap().to_string_lossy()))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} clean fixtures failed:\n\n{}",
        failures.len(),
        dirs.len(),
        failures.join("\n\n")
    );
}
