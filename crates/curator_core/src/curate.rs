//! The full pipeline for one file: clean, then organise the cleaned text. Clean runs first because
//! both edit imports; organising last also lays out what clean left. When organise changes the text
//! (e.g. merges two imports of one module), clean runs again on it, so one run reaches the result
//! a second run would: `curate(curate(x)) == curate(x)`.

use std::path::Path;

use crate::clean::clean;
use crate::options::Settings;
use crate::organise::organise;
use crate::report::Finding;

/// Which parts to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passes {
    All,
    Organise,
    Clean,
}

/// Result of curating one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Curated {
    /// New file text, or `None` when nothing changes.
    pub output: Option<String>,
    pub findings: Vec<Finding>,
    /// Files to create (absolute path, text), e.g. styles moved out of a large file.
    pub new_files: Vec<(std::path::PathBuf, String)>,
}

/// Clean ⇄ organise rounds after the first, at most.
const MAX_ROUNDS: usize = 3;

/// Lines that start an import statement.
fn import_count(text: &str) -> usize {
    text.lines()
        .filter(|l| l.starts_with("import ") || l.starts_with("import{"))
        .count()
}

pub fn curate(path: &Path, source: &str, settings: &Settings, passes: Passes) -> Curated {
    let run_clean = passes != Passes::Organise && settings.clean.enabled;
    let run_organise = passes != Passes::Clean && settings.organise.enabled;
    // Clean findings: changes made (all rounds) and notes about the final text (last round).
    let mut changes: Vec<Finding> = Vec::new();
    let mut notes: Vec<Finding> = Vec::new();
    let mut organised: Vec<Finding> = Vec::new();
    let mut current: Option<String> = None;
    let mut new_files = Vec::new();
    if run_clean {
        let mut c = clean(path, source, &settings.clean);
        notes = c.findings.split_off(c.changes);
        changes = c.findings;
        current = c.output;
        new_files = c.new_files;
    }
    // A created file gets the same layout it would get on the next run.
    if run_organise {
        for (p, text) in &mut new_files {
            if let Some(o) = organise(p, text, &settings.organise).output {
                *text = o;
            }
        }
    }
    if run_organise {
        let mut rounds = 0;
        loop {
            let text = current.as_deref().unwrap_or(source);
            let o = organise(path, text, &settings.organise);
            for f in o.findings {
                if !organised.contains(&f) {
                    organised.push(f);
                }
            }
            let Some(out) = o.output else { break };
            // Only a merge of imports can leave a name unused; moving code never does.
            let merged = import_count(&out) < import_count(text);
            current = Some(out);
            if !run_clean || !merged || rounds == MAX_ROUNDS {
                break;
            }
            rounds += 1;
            let mut c = clean(path, current.as_deref().unwrap_or(source), &settings.clean);
            let c_notes = c.findings.split_off(c.changes);
            notes = c_notes;
            let Some(out) = c.output else { break };
            changes.extend(c.findings);
            new_files.extend(c.new_files);
            current = Some(out);
        }
    }
    let mut findings = changes;
    findings.extend(notes);
    findings.extend(organised);
    Curated {
        output: current.filter(|t| t != source),
        findings,
        new_files,
    }
}
