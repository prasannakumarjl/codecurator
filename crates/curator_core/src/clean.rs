//! Clean (DESIGN §5.2): the round driver and the `unusedImports` rule. Other rules are in
//! `clean_rules`.
//!
//! An import name is unused when semantic analysis finds no reference to it (value, type, JSX or
//! re-export). Removing some names of an import is always safe: the module is still loaded.
//! Removing a whole import can stop a module from loading, so:
//! - `import type …` is always removable (it never loads anything);
//! - TypeScript files: removable, because TypeScript (and Babel / esbuild) already drop imports whose
//!   names are unused, unless tsconfig sets `verbatimModuleSyntax` / `preserveValueImports` /
//!   `importsNotUsedAsValues: "preserve"`;
//! - otherwise kept and reported at `safe`, removed at `aggressive`.
//!
//! Guards: `React` from `react` in files with JSX (`keepReact`), `@jsx` / `@jsxFrag` pragma names,
//! names mentioned in comments (JSDoc types, `{@link}`), `// curator-ignore` on the import,
//! `curator-ignore-file` / `curator-disable clean`, files that call `eval`, imports with comments
//! inside, and the last import or export of a file (removing it would turn the module into a script).

use std::collections::BTreeSet;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::{GetSpan, Span};

use crate::options::{CleanOptions, KeepReact, Level};
use crate::parse::{ParseOutcome, parse_check, source_type_for};
use crate::report::{Finding, Severity};

/// Result of cleaning one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    /// New file text, or `None` when nothing changes.
    pub output: Option<String>,
    pub findings: Vec<Finding>,
    /// How many of `findings` (the first ones) are changes made; the rest are notes about what was
    /// left alone, true of the output.
    pub changes: usize,
    /// Files to create (absolute path, text): only with `allow_new_files`.
    pub new_files: Vec<(std::path::PathBuf, String)>,
}

impl Cleaned {
    fn unchanged(findings: Vec<Finding>) -> Self {
        Cleaned {
            output: None,
            changes: 0,
            findings,
            new_files: Vec::new(),
        }
    }
}

const CODE: &str = "unused-import";

/// Clean one file. Never panics on user input; never returns code that does not parse.
///
/// Rules run in rounds on a fresh parse, until a round changes nothing: removing one unused thing can
/// leave another unused (a local that was the only user of an import).
pub fn clean(path: &Path, source: &str, options: &CleanOptions) -> Cleaned {
    if crate::eol::crlf_only(source) {
        let mut c = clean_lf(path, &crate::eol::to_lf(source), options);
        c.output = c.output.map(|t| crate::eol::to_crlf(&t)).filter(|t| t != source);
        for (_, text) in &mut c.new_files {
            *text = crate::eol::to_crlf(text);
        }
        return c;
    }
    clean_lf(path, source, options)
}

fn clean_lf(path: &Path, source: &str, options: &CleanOptions) -> Cleaned {
    if !options.enabled || path.to_string_lossy().ends_with(".d.ts") {
        return Cleaned::unchanged(vec![]);
    }
    // Parse problems are reported by organise; clean stays quiet about them.
    if !matches!(parse_check(path, source), ParseOutcome::Ok { .. }) {
        return Cleaned::unchanged(vec![]);
    }
    let mut current = source.to_owned();
    let mut changes = Vec::new();
    let mut notes = Vec::new();
    let mut new_files = Vec::new();
    for _ in 0..MAX_ROUNDS {
        let round = round(path, &current, options);
        notes = round.notes;
        if round.edits.is_empty() {
            break;
        }
        let output = apply(&current, round.edits);
        if let Err(why) = verify(
            path,
            &current,
            &output,
            &round.removed_imports,
            &round.added_imports,
        ) {
            notes.push(Finding::file(
                Severity::Error,
                "verify-failed",
                format!("internal check failed, clean left the rest unchanged: {why}"),
            ));
            break;
        }
        if let Some((p, _)) = round
            .new_files
            .iter()
            .find(|(p, t)| !matches!(parse_check(p, t), ParseOutcome::Ok { .. }))
        {
            notes.push(Finding::file(
                Severity::Error,
                "verify-failed",
                format!(
                    "internal check failed, {} would not parse; clean left the rest unchanged",
                    p.display()
                ),
            ));
            break;
        }
        new_files.extend(round.new_files);
        changes.extend(round.changes);
        current = output;
    }
    let made = changes.len();
    changes.extend(notes);
    let output = (current != source).then_some(current);
    Cleaned {
        output,
        changes: made,
        findings: changes,
        new_files,
    }
}

const MAX_ROUNDS: usize = 6;

/// What one round of rules found.
#[derive(Default)]
pub(crate) struct Round {
    pub edits: Vec<(Span, String)>,
    /// Findings about changes made (kept only if the round is applied).
    pub changes: Vec<Finding>,
    /// Findings about things left alone (taken from the last round).
    pub notes: Vec<Finding>,
    pub removed_imports: BTreeSet<String>,
    /// Names a rule imports on purpose (e.g. a theme token object).
    pub added_imports: BTreeSet<String>,
    /// Files a rule creates (absolute path, text).
    pub new_files: Vec<(std::path::PathBuf, String)>,
}

/// One parse of the file, shared by the rules of a round.
pub(crate) struct Ctx<'s, 'a> {
    pub path: &'s Path,
    pub source: &'s str,
    pub program: &'s Program<'a>,
    pub semantic: &'s oxc_semantic::Semantic<'a>,
    pub comments: &'s [Span],
    pub comment_text: Vec<&'s str>,
    pub options: &'s CleanOptions,
    pub is_ts: bool,
}

impl Ctx<'_, '_> {
    /// Level of a rule, or `Off` when a comment disables it for this file.
    pub fn level(&self, rule: &str, kebab: &str) -> Level {
        if self.comment_text.iter().any(|c| disables_rule(c, kebab)) {
            return Level::Off;
        }
        self.options.rule_level(rule).unwrap_or(Level::Off)
    }
}

/// Severity of a report-only finding: a warning when the user asked for the report, else info.
pub(crate) fn report_severity(options: &CleanOptions, rule: &str) -> Severity {
    if options.is_explicit(rule) {
        Severity::Warning
    } else {
        Severity::Info
    }
}

fn round(path: &Path, source: &str, options: &CleanOptions) -> Round {
    let mut out = Round::default();
    let source_type = source_type_for(path).expect("gated above");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    let comment_text: Vec<&str> = comments.iter().map(|c| text(source, *c)).collect();
    if comment_text.iter().any(|c| c.contains("curator-ignore-file")) {
        return out;
    }
    let semantic = SemanticBuilder::new()
        .with_build_nodes(true)
        .build(&program)
        .semantic;
    if semantic
        .scoping()
        .root_unresolved_references()
        .contains_key("eval")
    {
        out.notes.push(Finding::file(
            Severity::Info,
            "clean-skipped",
            "not cleaned: the file calls eval, which can use any name",
        ));
        return out;
    }
    let ctx = Ctx {
        path,
        source,
        program: &program,
        semantic: &semantic,
        comments: &comments,
        comment_text,
        options,
        is_ts: source_type.is_typescript(),
    };
    crate::clean_rules::run(&ctx, &mut out);
    let level = ctx.level("unusedImports", "unused-imports");
    if level != Level::Off {
        let mut imports = Round::default();
        unused_imports(&ctx, level, &mut imports);
        out.changes.extend(imports.changes);
        out.notes.extend(imports.notes);
        out.removed_imports = imports.removed_imports;
        out.edits.extend(imports.edits);
    }
    // Inline styles touch the StyleSheet object and the react-native import: only in a round with no other
    // edit, so the two never overlap (rounds repeat until nothing changes).
    if out.edits.is_empty() {
        crate::inline_styles::inline_styles(&ctx, &mut out);
    }
    crate::split::file_too_large(&ctx, &mut out);
    out.edits = drop_nested(out.edits);
    out
}

/// Edits inside another edit are dropped (the outer one removes or replaces that text anyway).
fn drop_nested(mut edits: Vec<(Span, String)>) -> Vec<(Span, String)> {
    edits.sort_by_key(|(s, _)| (s.start, std::cmp::Reverse(s.end)));
    let mut out: Vec<(Span, String)> = Vec::new();
    for e in edits {
        if out.last().is_some_and(|(last, _)| e.0.start < last.end) {
            continue;
        }
        out.push(e);
    }
    out
}

fn apply(source: &str, mut edits: Vec<(Span, String)>) -> String {
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    let mut output = source.to_owned();
    for (span, replacement) in edits {
        output.replace_range(span.start as usize..span.end as usize, &replacement);
    }
    output
}

fn unused_imports(ctx: &Ctx, level: Level, out: &mut Round) {
    let (source, comments, options) = (ctx.source, ctx.comments, ctx.options);
    let scoping = ctx.semantic.scoping();
    let is_ts = ctx.is_ts;
    let keep_react = match options.keep_react().unwrap_or_default() {
        KeepReact::Always => true,
        KeepReact::Never => false,
        KeepReact::Jsx => has_jsx(ctx.program),
    };
    let pragma_names = jsx_pragma_names(&ctx.comment_text);
    let module_items = ctx
        .program
        .body
        .iter()
        .filter(|s| s.is_module_declaration())
        .count();

    let mut partial: Vec<(Span, String)> = Vec::new();
    let mut whole: Vec<Span> = Vec::new(); // whole imports to remove

    for stmt in &ctx.program.body {
        let Statement::ImportDeclaration(decl) = stmt else {
            continue;
        };
        let Some(specifiers) = decl.specifiers.as_ref().filter(|s| !s.is_empty()) else {
            continue;
        };
        if is_ignored(source, comments, decl.span) {
            continue;
        }
        let module = text(source, decl.source.span);
        let unused: Vec<&ImportDeclarationSpecifier> = specifiers
            .iter()
            .filter(|s| is_unused(s, scoping, module, keep_react, &pragma_names, &ctx.comment_text))
            .collect();
        if unused.is_empty() {
            continue;
        }
        let names: Vec<String> = unused.iter().map(|s| describe(source, s)).collect();
        let list = names.join("`, `");
        if level == Level::Report {
            out.notes.push(Finding::file(
                report_severity(options, "unusedImports"),
                CODE,
                format!("unused import `{list}` from {module}"),
            ));
            continue;
        }
        if comments
            .iter()
            .any(|c| c.start > decl.span.start && c.end < decl.span.end)
        {
            out.notes.push(Finding::file(
                Severity::Warning,
                CODE,
                format!("unused import `{list}` from {module} not removed: the import has comments inside"),
            ));
            continue;
        }

        if unused.len() < specifiers.len() {
            let keep: Vec<&ImportDeclarationSpecifier> = specifiers
                .iter()
                .filter(|s| !unused.iter().any(|u| u.span() == s.span()))
                .collect();
            partial.push((decl.span, rebuild(source, decl, &keep, &options.format)));
            out.removed_imports
                .extend(unused.iter().map(|s| s.local().name.to_string()));
            out.changes.push(Finding::file(
                Severity::Info,
                CODE,
                format!("removed unused `{list}` from {module}"),
            ));
            continue;
        }

        // The whole import is unused.
        let all_inline_types = specifiers
            .iter()
            .all(|s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type()));
        let removable = matches!(decl.import_kind, ImportOrExportKind::Type)
            || level == Level::Aggressive
            || (is_ts && !options.ts_preserves_imports && (decl.import_kind.is_value() || all_inline_types));
        let why_kept = if !removable {
            Some(if is_ts {
                "tsconfig keeps unused imports (verbatimModuleSyntax), so the module may be loaded for its side effects"
            } else {
                "the module may be loaded for its side effects; level `aggressive` removes it"
            })
        } else if whole.len() + 1 >= module_items {
            Some("it is the file's last import or export, and removing it would make the file a script")
        } else {
            None
        };
        match why_kept {
            Some(why) => out.notes.push(Finding::file(
                Severity::Info,
                CODE,
                format!("unused import `{list}` from {module} kept: {why}"),
            )),
            None => {
                whole.push(decl.span);
                out.changes.push(Finding::file(
                    Severity::Info,
                    CODE,
                    format!("removed unused import `{list}` from {module}"),
                ));
                out.removed_imports
                    .extend(unused.iter().map(|s| s.local().name.to_string()));
            }
        }
    }

    let mut edits = partial;
    edits.extend(removal_edits(source, comments, whole));
    out.edits.extend(edits);
}

pub(crate) fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

/// `curator-disable`, `curator-disable clean` or `curator-disable clean/<rule>`.
pub(crate) fn disables_rule(comment: &str, kebab: &str) -> bool {
    comment.split("curator-disable").skip(1).any(|rest| {
        let rest = rest.trim_start();
        rest.is_empty()
            || rest.starts_with("clean") && !rest.starts_with("clean/")
            || rest.starts_with(&format!("clean/{kebab}"))
    })
}

/// `curator-ignore` on the node's line or on the line above (`{/* curator-ignore */}` in JSX).
pub(crate) fn ignored_line(source: &str, comments: &[Span], span: Span) -> bool {
    let line_of = |o: u32| source[..o as usize].matches('\n').count();
    let line = line_of(span.start);
    comments.iter().any(|c| {
        let l = line_of(c.end);
        (l == line || l + 1 == line) && source[c.start as usize..c.end as usize].contains("curator-ignore")
    })
}

/// `// curator-ignore` directly above the import or at the end of its line.
pub(crate) fn is_ignored(source: &str, comments: &[Span], span: Span) -> bool {
    let line_end = source[span.end as usize..]
        .find('\n')
        .map_or(source.len(), |i| span.end as usize + i);
    comments.iter().any(|c| {
        let t = text(source, *c);
        if !t.contains("curator-ignore") {
            return false;
        }
        let after = c.start >= span.end && (c.start as usize) < line_end;
        let before = c.end <= span.start && source[c.end as usize..span.start as usize].trim().is_empty();
        after || before
    })
}

fn is_unused(
    spec: &ImportDeclarationSpecifier,
    scoping: &Scoping,
    module: &str,
    keep_react: bool,
    pragma_names: &[String],
    comments: &[&str],
) -> bool {
    let local = spec.local();
    let Some(sym) = local.symbol_id.get() else {
        return false;
    };
    if !scoping.get_resolved_reference_ids(sym).is_empty() {
        return false;
    }
    let name = local.name.as_str();
    if keep_react && name == "React" && module.trim_matches(['\'', '"']) == "react" {
        return false;
    }
    if pragma_names.iter().any(|p| p == name) {
        return false;
    }
    !comments.iter().any(|c| mentions(c, name))
}

/// `name` appears in `comment` as a whole word (JSDoc `{Foo}`, `{@link Foo}`, `Foo.bar`).
fn mentions(comment: &str, name: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    comment.match_indices(name).any(|(i, _)| {
        let before = comment[..i].chars().next_back();
        let after = comment[i + name.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

fn jsx_pragma_names(comments: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for c in comments {
        for key in ["@jsx ", "@jsxFrag "] {
            for (i, _) in c.match_indices(key) {
                let rest = c[i + key.len()..].trim_start();
                let name: String = rest
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '$')
                    .collect();
                if !name.is_empty() {
                    out.push(name);
                }
            }
        }
    }
    out
}

fn has_jsx(program: &Program) -> bool {
    struct Finder(bool);
    impl<'a> Visit<'a> for Finder {
        fn visit_jsx_element(&mut self, _: &JSXElement<'a>) {
            self.0 = true;
        }
        fn visit_jsx_fragment(&mut self, _: &JSXFragment<'a>) {
            self.0 = true;
        }
        fn visit_expression(&mut self, it: &Expression<'a>) {
            if !self.0 {
                walk::walk_expression(self, it);
            }
        }
    }
    let mut f = Finder(false);
    f.visit_program(program);
    f.0
}

fn describe(source: &str, spec: &ImportDeclarationSpecifier) -> String {
    match spec {
        ImportDeclarationSpecifier::ImportSpecifier(s) => {
            text(source, s.span).trim_start_matches("type ").to_owned()
        }
        _ => spec.local().name.to_string(),
    }
}

/// The import with only `keep` left, in the original style.
fn rebuild(
    source: &str,
    decl: &ImportDeclaration,
    keep: &[&ImportDeclarationSpecifier],
    format: &crate::format::Format,
) -> String {
    let original = text(source, decl.span);
    let mut tail = format!(" from {}", text(source, decl.source.span));
    if let Some(with) = &decl.with_clause {
        tail.push(' ');
        tail.push_str(text(source, with.span));
    }
    if original.ends_with(';') {
        tail.push(';');
    }
    let mut head = String::from(if matches!(decl.import_kind, ImportOrExportKind::Type) {
        "import type "
    } else {
        "import "
    });
    let mut first: Vec<String> = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    let mut named_indent: Option<&str> = None;
    for s in keep {
        match s {
            ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                first.insert(0, text(source, d.span).to_owned())
            }
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(n) => {
                first.push(text(source, n.span).to_owned())
            }
            ImportDeclarationSpecifier::ImportSpecifier(n) => {
                named.push(text(source, n.span));
                if named_indent.is_none() {
                    let line_start = source[..n.span.start as usize].rfind('\n').map_or(0, |i| i + 1);
                    let ind = &source[line_start..n.span.start as usize];
                    if ind.trim().is_empty() && line_start > decl.span.start as usize {
                        named_indent = Some(ind);
                    }
                }
            }
        }
    }
    head.push_str(&first.join(", "));
    if !named.is_empty() {
        if !first.is_empty() {
            head.push_str(", ");
        }
        // With a formatter: exactly what it would print.
        if format.formatter {
            return format.named_import(&head, &named, &tail);
        }
        // Keep the original style: `{ a }` or `{a}`, and for multi-line lists the trailing comma
        // and the closing brace's indentation.
        let open = original.find('{').unwrap_or(0);
        let close = original.rfind('}').unwrap_or(original.len());
        let pad = if original[open + 1..].starts_with(' ') {
            " "
        } else {
            ""
        };
        if let Some(ind) = named_indent {
            let last_end = decl
                .specifiers
                .iter()
                .flatten()
                .map(|s| s.span().end)
                .max()
                .unwrap_or(decl.span.start);
            let trailing = source[last_end as usize..decl.span.start as usize + close].contains(',');
            let close_line = original[..close].rfind('\n').map_or(0, |i| i + 1);
            let close_indent = &original[close_line..close];
            let close_indent = if close_indent.trim().is_empty() {
                close_indent
            } else {
                ""
            };
            head.push_str("{\n");
            for (k, n) in named.iter().enumerate() {
                head.push_str(ind);
                head.push_str(n);
                if k + 1 < named.len() || trailing {
                    head.push(',');
                }
                head.push('\n');
            }
            head.push_str(close_indent);
            head.push('}');
        } else {
            head.push_str(&format!("{{{pad}{}{pad}}}", named.join(", ")));
        }
    }
    head.push_str(&tail);
    head
}

/// Line comments that only apply to the next line (and would move onto another line).
fn is_next_line_directive(comment: &str) -> bool {
    [
        "eslint-disable-next-line",
        "@ts-ignore",
        "@ts-expect-error",
        "prettier-ignore",
        "biome-ignore",
    ]
    .iter()
    .any(|d| comment.contains(d))
}

/// Edits that delete whole import statements: each line it sits on (with a trailing comment on
/// that line and a next-line directive right above), without leaving a double blank line.
pub(crate) fn removal_edits(source: &str, comments: &[Span], spans: Vec<Span>) -> Vec<(Span, String)> {
    let bytes = source.as_bytes();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for span in spans {
        let (mut start, mut end) = (span.start as usize, span.end as usize);
        let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = source[end..].find('\n').map_or(source.len(), |i| end + i);
        // A trailing comment on the same line goes with it.
        for c in comments {
            if c.start as usize >= end
                && (c.end as usize) <= line_end
                && source[end..c.start as usize].trim().is_empty()
            {
                end = c.end as usize;
            }
        }
        let alone = source[line_start..start].trim().is_empty() && source[end..line_end].trim().is_empty();
        if alone {
            start = line_start;
            end = if line_end < source.len() {
                line_end + 1
            } else {
                line_end
            };
            // A next-line directive directly above goes too.
            if let Some(c) = comments.iter().rev().find(|c| (c.end as usize) <= start) {
                let (cs, ce) = (c.start as usize, c.end as usize);
                let c_line = source[..cs].rfind('\n').map_or(0, |i| i + 1);
                if source[ce..start].trim().is_empty()
                    && !source[ce..start].contains("\n\n")
                    && source[c_line..cs].trim().is_empty()
                    && is_next_line_directive(text(source, *c))
                {
                    start = c_line;
                }
            }
        } else {
            while end < line_end && (bytes[end] == b' ' || bytes[end] == b'\t') {
                end += 1;
            }
        }
        ranges.push((start, end));
    }
    ranges.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        match merged.last_mut() {
            Some(last) if last.1 >= s => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
        .into_iter()
        .map(|(mut s, mut e)| {
            let at_line_start = s == 0 || bytes[s - 1] == b'\n';
            // The last statement goes: so do the blank lines above it (no blank line at the end of the file).
            if at_line_start && e == source.len() {
                while s >= 2 && bytes[s - 1] == b'\n' && bytes[s - 2] == b'\n' {
                    s -= 1;
                }
            }
            if at_line_start {
                let blank_before = s == 0 || (s >= 2 && bytes[s - 2] == b'\n');
                let blank_after = e < source.len() && bytes[e] == b'\n';
                if blank_before && blank_after {
                    e += 1;
                }
            }
            (Span::new(s as u32, e as u32), String::new())
        })
        .collect()
}

/// The output parses, references nothing new, and its imports bind exactly the old names minus the
/// removed ones.
fn verify(
    path: &Path,
    before: &str,
    after: &str,
    removed: &BTreeSet<String>,
    added: &BTreeSet<String>,
) -> Result<(), String> {
    if !matches!(parse_check(path, after), ParseOutcome::Ok { .. }) {
        return Err("output does not parse".into());
    }
    let (b_unresolved, b_bindings, b_side) = facts(path, before)?;
    let (a_unresolved, a_bindings, a_side) = facts(path, after)?;
    if !a_unresolved.is_subset(&b_unresolved) {
        let new: Vec<_> = a_unresolved.difference(&b_unresolved).collect();
        return Err(format!("names became unresolved: {new:?}"));
    }
    let gone: BTreeSet<String> = b_bindings.difference(&a_bindings).cloned().collect();
    let new: BTreeSet<String> = a_bindings.difference(&b_bindings).cloned().collect();
    if &gone != removed || &new != added {
        return Err("imports bind different names than expected".into());
    }
    if a_side != b_side {
        return Err("side-effect imports changed".into());
    }
    Ok(())
}

type Facts = (BTreeSet<String>, BTreeSet<String>, Vec<String>);

fn facts(path: &Path, source: &str) -> Result<Facts, String> {
    let st = source_type_for(path).ok_or("unsupported extension")?;
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, st).parse().program;
    let semantic = SemanticBuilder::new().build(&program).semantic;
    let unresolved = semantic
        .scoping()
        .root_unresolved_references()
        .keys()
        .map(|k| k.to_string())
        .collect();
    let mut bindings = BTreeSet::new();
    let mut side = Vec::new();
    for stmt in &program.body {
        if let Statement::ImportDeclaration(d) = stmt {
            match &d.specifiers {
                Some(specs) if !specs.is_empty() => {
                    bindings.extend(specs.iter().map(|s| s.local().name.to_string()));
                }
                _ => side.push(text(source, d.source.span).to_owned()),
            }
        }
    }
    Ok((unresolved, bindings, side))
}
