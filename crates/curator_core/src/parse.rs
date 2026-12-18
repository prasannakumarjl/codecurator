//! Parsing and file gating.
//!
//! Every file is parsed exactly once with `oxc_parser`. Files Curator must not touch are
//! rejected here, before any analysis: unknown extensions and Flow files (oxc does not parse
//! Flow, and stripping types would break byte-identical span edits).

use std::path::Path;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use serde::Serialize;

/// The language variant a file was parsed as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Js,
    Jsx,
    Ts,
    Tsx,
}

/// One parse diagnostic, reduced to what reports need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParseError {
    pub message: String,
}

/// Result of gating and parsing a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum ParseOutcome {
    /// Parsed with no errors; safe to analyse.
    Ok { language: Language },
    /// Not a JS/TS file Curator handles.
    UnsupportedExtension,
    /// Flow-annotated file; skipped and reported, never touched.
    SkippedFlow,
    /// The parser reported errors; the file is left untouched.
    ParseErrors {
        language: Language,
        errors: Vec<ParseError>,
    },
}

impl ParseOutcome {
    pub fn is_ok(&self) -> bool {
        matches!(self, ParseOutcome::Ok { .. })
    }
}

/// Returns the source type for a path, or `None` when Curator does not handle the extension.
pub fn source_type_for(path: &Path) -> Option<SourceType> {
    let ext = path.extension()?.to_str()?;
    if !matches!(ext, "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts") {
        return None;
    }
    let st = SourceType::from_path(path).ok()?;
    // Plain `.js` in React / React Native projects routinely contains JSX.
    Some(if matches!(ext, "js" | "mjs" | "cjs") {
        st.with_jsx(true)
    } else {
        st
    })
}

fn language_of(st: SourceType) -> Language {
    match (st.is_typescript(), st.is_jsx()) {
        (true, true) => Language::Tsx,
        (true, false) => Language::Ts,
        (false, true) => Language::Jsx,
        (false, false) => Language::Js,
    }
}

/// True when the file declares Flow (`@flow` / `@noflow` pragma in the leading comments).
///
/// Only the header (before the first non-comment token) is inspected, as Flow requires.
pub fn is_flow(source: &str) -> bool {
    let mut rest = source.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("//") {
            let (line, tail) = after.split_once('\n').unwrap_or((after, ""));
            if has_flow_pragma(line) {
                return true;
            }
            rest = tail;
        } else if let Some(after) = rest.strip_prefix("/*") {
            let Some((block, tail)) = after.split_once("*/") else {
                return false;
            };
            if has_flow_pragma(block) {
                return true;
            }
            rest = tail;
        } else {
            return false;
        }
    }
}

fn has_flow_pragma(comment: &str) -> bool {
    comment
        .split(|c: char| c.is_whitespace() || c == '*')
        .any(|w| w == "@flow" || w == "@noflow")
}

/// Gate and parse a file. Does not modify anything.
pub fn parse_check(path: &Path, source: &str) -> ParseOutcome {
    let Some(source_type) = source_type_for(path) else {
        return ParseOutcome::UnsupportedExtension;
    };
    if is_flow(source) {
        return ParseOutcome::SkippedFlow;
    }
    let language = language_of(source_type);
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, source_type).parse();
    if ret.is_flow_language {
        return ParseOutcome::SkippedFlow;
    }
    let mut errors: Vec<ParseError> = ret
        .diagnostics
        .errors()
        .map(|e| ParseError {
            message: e.to_string(),
        })
        .collect();
    if ret.fatal_error && errors.is_empty() {
        errors.push(ParseError {
            message: "parser aborted".into(),
        });
    }
    if errors.is_empty() {
        // Some syntax errors are only detected during semantic analysis (e.g. duplicate
        // declarations). Curator must never accept, or produce, such a file.
        let sem = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .build(&ret.program);
        errors.extend(sem.diagnostics.errors().map(|e| ParseError {
            message: e.to_string(),
        }));
    }
    if !errors.is_empty() {
        return ParseOutcome::ParseErrors { language, errors };
    }
    ParseOutcome::Ok { language }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_flow_pragma_in_header_only() {
        assert!(is_flow("// @flow\nconst a = 1;"));
        assert!(is_flow(
            "/**\n * Copyright\n * @flow strict\n */\nimport x from 'y';"
        ));
        assert!(!is_flow("const a = 1; // @flow"));
        assert!(!is_flow("// flow control helper\nconst a = 1;"));
    }

    #[test]
    fn js_files_allow_jsx() {
        let out = parse_check(Path::new("A.js"), "const A = () => <View />;");
        assert_eq!(
            out,
            ParseOutcome::Ok {
                language: Language::Jsx
            }
        );
    }

    #[test]
    fn reports_parse_errors_and_skips() {
        assert!(matches!(
            parse_check(Path::new("A.tsx"), "const = ;"),
            ParseOutcome::ParseErrors { .. }
        ));
        // Only caught by semantic analysis.
        assert!(matches!(
            parse_check(Path::new("A.ts"), "let a = 1; let a = 2;"),
            ParseOutcome::ParseErrors { .. }
        ));
        assert_eq!(
            parse_check(Path::new("a.css"), ""),
            ParseOutcome::UnsupportedExtension
        );
        assert_eq!(
            parse_check(Path::new("a.js"), "// @flow\nconst a: number = 1;"),
            ParseOutcome::SkippedFlow
        );
    }
}
