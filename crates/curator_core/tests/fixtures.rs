//! Fixture harness for the organiser.
//!
//! Layout: `fixtures/organise/<category>/<case>/input.<ext>` and `output.<ext>`, plus optional
//! `options.json` (the `organise` block of a config file) and `report.json` (expected findings: `severity`, `code`,
//! `component`, and optionally `message`). Without `report.json` a case must report nothing.
//!
//! Every case checks:
//! 1. organising `input` gives exactly `output`,
//! 2. idempotence: organising `output` changes nothing,
//! 3. `output` parses (including semantic syntax checks); Flow files are skipped, never parsed,
//! 4. same statements and comments per body before and after, only reordered (DESIGN §7.9),
//! 5. the findings match `report.json`.
//!
//! Set `CURATOR_BLESS=1` to write actual output/report files for new cases (review them!).

use std::fs;
use std::path::{Path, PathBuf};

use curator_core::organise::{body_fingerprint, import_fingerprint_of};
use curator_core::{Options, ParseOutcome, organise, parse_check, sfc};

mod common;
use common::{compare_report, diff, find_named};

const CATEGORIES: [&str; 3] = ["in-order", "out-of-order", "unsafe"];

struct Case {
    name: String,
    dir: PathBuf,
    input: PathBuf,
    output: PathBuf,
}

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/organise")
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for cat in CATEGORIES {
        let dir = fixtures_root().join(cat);
        let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        for case_dir in entries {
            let name = format!("{cat}/{}", case_dir.file_name().unwrap().to_string_lossy());
            let input = find_named(&case_dir, "input").unwrap_or_else(|| panic!("{name}: missing input.*"));
            let output = find_named(&case_dir, "output").unwrap_or_else(|| {
                case_dir.join(format!("output.{}", input.extension().unwrap().to_string_lossy()))
            });
            out.push(Case {
                name,
                dir: case_dir,
                input,
                output,
            });
        }
    }
    out
}

fn options_for(case: &Case) -> Options {
    let p = case.dir.join("options.json");
    if p.exists() {
        let mut o: Options = serde_json::from_str(&fs::read_to_string(&p).unwrap())
            .unwrap_or_else(|e| panic!("{}: bad options.json: {e}", case.name));
        o.prepare().unwrap_or_else(|e| panic!("{}: {e}", case.name));
        o
    } else {
        Options::default()
    }
}

fn check_case(case: &Case) -> Result<(), String> {
    let options = options_for(case);
    let input = fs::read_to_string(&case.input).unwrap();
    let result = organise(&case.input, &input, &options);
    let actual = result.output.clone().unwrap_or_else(|| input.clone());

    if common::bless() && !case.output.exists() {
        fs::write(&case.output, &actual).unwrap();
    }
    let expected = fs::read_to_string(&case.output).map_err(|e| format!("output file: {e}"))?;

    // 1. expected output
    if actual != expected {
        return Err(format!("output differs:\n{}", diff(&expected, &actual)));
    }
    if case.name.starts_with("in-order/") && result.output.is_some() {
        return Err("in-order case was changed".into());
    }
    if case.name.starts_with("out-of-order/") && result.output.is_none() {
        return Err("out-of-order case was not changed".into());
    }
    // The same case with `\r\n` line endings gives the same output with `\r\n`.
    if !input.contains('\r') {
        let crlf = organise(&case.input, &input.replace('\n', "\r\n"), &options);
        let got = crlf.output.unwrap_or_else(|| input.replace('\n', "\r\n"));
        if got != expected.replace('\n', "\r\n") {
            return Err(format!(
                "differs with CRLF line endings:\n{}",
                diff(&expected, &got.replace("\r\n", "\n"))
            ));
        }
    }
    // 2. idempotence
    let again = organise(&case.output, &expected, &options);
    if let Some(second) = again.output {
        return Err(format!("not idempotent:\n{}", diff(&expected, &second)));
    }
    // Dart, Swift, Kotlin: the output parses with its grammar and holds the same lines.
    if curator_core::native::native_kind(&case.input).is_some() {
        let before =
            curator_core::native::line_fingerprint(&case.input, &input).ok_or("input does not parse")?;
        let after =
            curator_core::native::line_fingerprint(&case.output, &expected).ok_or("output does not parse")?;
        if before != after {
            return Err("lines differ between input and output".into());
        }
        return compare_report(&case.dir, &result.findings);
    }
    // Component files: the checks below run on each script block.
    let pairs: Vec<((PathBuf, String), (PathBuf, String))> = match (
        sfc::scripts(&case.input, &input),
        sfc::scripts(&case.output, &expected),
    ) {
        (Some(a), Some(b)) if a.len() == b.len() => a.into_iter().zip(b).collect(),
        (Some(_), _) | (_, Some(_)) => return Err("script blocks differ".into()),
        _ => vec![(
            (case.input.clone(), input.clone()),
            (case.output.clone(), expected.clone()),
        )],
    };
    for ((in_path, in_text), (out_path, out_text)) in &pairs {
        // 3. output parses
        if !matches!(
            parse_check(out_path, out_text),
            ParseOutcome::Ok { .. } | ParseOutcome::SkippedFlow
        ) {
            return Err("output does not parse".into());
        }
        // 4. same statements, only reordered
        if body_fingerprint(in_path, in_text)? != body_fingerprint(out_path, out_text)? {
            return Err("statements differ between input and output".into());
        }
        if import_fingerprint_of(in_path, in_text)? != import_fingerprint_of(out_path, out_text)? {
            return Err("imports bind different names between input and output".into());
        }
    }
    // 5. findings
    compare_report(&case.dir, &result.findings)
}

#[test]
fn every_category_has_cases() {
    let all = cases();
    for cat in CATEGORIES {
        assert!(
            all.iter().any(|c| c.name.starts_with(cat)),
            "no fixtures in {cat}"
        );
    }
}

#[test]
fn fixtures() {
    let all = cases();
    let failures: Vec<String> = all
        .iter()
        .filter_map(|case| {
            check_case(case)
                .err()
                .map(|e| format!("── {} ──\n{e}", case.name))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} fixtures failed:\n\n{}",
        failures.len(),
        all.len(),
        failures.join("\n\n")
    );
}
