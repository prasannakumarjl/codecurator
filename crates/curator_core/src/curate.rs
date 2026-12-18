//! The full pipeline for one file: clean, then organise the cleaned text. Clean runs first because
//! both edit imports; organising last also lays out what clean left.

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

pub fn curate(path: &Path, source: &str, settings: &Settings, passes: Passes) -> Curated {
    let mut findings = Vec::new();
    let mut current: Option<String> = None;
    let mut new_files = Vec::new();
    if passes != Passes::Organise && settings.clean.enabled {
        let c = clean(path, source, &settings.clean);
        findings.extend(c.findings);
        current = c.output;
        new_files = c.new_files;
    }
    // A created file gets the same layout it would get on the next run.
    if passes != Passes::Clean && settings.organise.enabled {
        for (p, text) in &mut new_files {
            if let Some(o) = organise(p, text, &settings.organise).output {
                *text = o;
            }
        }
    }
    if passes != Passes::Clean && settings.organise.enabled {
        let text = current.as_deref().unwrap_or(source);
        let o = organise(path, text, &settings.organise);
        findings.extend(o.findings);
        if o.output.is_some() {
            current = o.output;
        }
    }
    Curated {
        output: current.filter(|t| t != source),
        findings,
        new_files,
    }
}
