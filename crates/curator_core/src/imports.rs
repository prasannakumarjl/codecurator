//! Import grouping (DESIGN §5.1, "Imports (every file)").
//!
//! A run of consecutive import declarations is sorted into groups (react → external → alias →
//! relative → styles → assets by default), stable inside a group, groups separated by one blank line.
//! Nothing crosses a barrier: side-effect imports (`import 'x'`), any other statement, and imports
//! marked `// curator-ignore`. Module evaluation order of side-effect imports never changes.
//!
//! Comments travel with their import, except the comments above the first import of a run: those
//! stay at the top (file headers, `// @ts-nocheck`, `/* eslint-disable */`).
//! Imports of one module merge when it is unambiguous: same kind (value / type), no namespace
//! import, at most one default, no import attributes, no comments involved.

use std::collections::BTreeMap;

use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use crate::options::{ImportGroup, Options};

const ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "avif", "heic", "ttf", "otf", "woff", "woff2",
    "mp3", "mp4", "wav", "m4a", "mov", "webm", "json", "lottie", "riv", "pdf", "txt", "md",
];
const STYLE_EXTENSIONS: &[&str] = &["css", "scss", "sass", "less", "styl", "pcss"];

/// Which group an import specifier belongs to.
pub fn classify(specifier: &str, options: &Options) -> ImportGroup {
    let last = specifier.rsplit('/').next().unwrap_or(specifier);
    let ext = last.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let local = specifier.starts_with('.') || options.imports.is_alias(specifier);
    if let Some(ext) = &ext {
        if ASSET_EXTENSIONS.contains(&ext.as_str()) {
            return ImportGroup::Assets;
        }
        if STYLE_EXTENSIONS.contains(&ext.as_str()) {
            return ImportGroup::Styles;
        }
    }
    if local && is_style_module(last) {
        return ImportGroup::Styles;
    }
    if specifier.starts_with('.') {
        return ImportGroup::Relative;
    }
    // SvelteKit's `$app/…`, `$lib/…`, `$env/…` are project aliases.
    if options.imports.is_alias(specifier) || specifier.starts_with('$') {
        return ImportGroup::Alias;
    }
    let package = specifier.split('/').next().unwrap_or(specifier);
    // The framework group: React, React Native, Vue, Svelte, Angular.
    if matches!(
        package,
        "react" | "react-native" | "react-dom" | "vue" | "svelte" | "@angular"
    ) {
        return ImportGroup::React;
    }
    ImportGroup::External
}

/// `styles`, `OrderList.styles`, `Button.style`, `theme-styles`.
fn is_style_module(last_segment: &str) -> bool {
    let base = last_segment.to_ascii_lowercase();
    let base = base
        .strip_suffix(".js")
        .or_else(|| base.strip_suffix(".ts"))
        .unwrap_or(&base);
    ["styles", "style"].iter().any(|s| {
        base == *s
            || base
                .strip_suffix(s)
                .is_some_and(|rest| rest.ends_with(['.', '-', '_']))
    })
}

struct Item<'b, 'a> {
    decl: &'b ImportDeclaration<'a>,
    /// Chunk: the import with the comments that travel with it.
    start: u32,
    end: u32,
    group: ImportGroup,
}

fn text(source: &str, start: u32, end: u32) -> &str {
    &source[start as usize..end as usize]
}

fn movable(decl: &ImportDeclaration) -> bool {
    decl.specifiers.as_ref().is_some_and(|s| !s.is_empty()) && decl.phase.is_none()
}

/// Edits for every import run in the file.
pub fn plan_imports(
    source: &str,
    comments: &[Span],
    program: &Program,
    options: &Options,
) -> Vec<(Span, String)> {
    let stmts = &program.body;
    let mut edits = Vec::new();
    let mut run: Vec<Item> = Vec::new();
    let mut prev_end: u32 = program.directives.last().map_or(0, |d| d.span.end);

    for (i, stmt) in stmts.iter().enumerate() {
        let span = stmt.span();
        let next_start = stmts.get(i + 1).map_or(source.len() as u32, |s| s.span().start);
        let leading: Vec<Span> = comments
            .iter()
            .copied()
            .filter(|c| c.start >= prev_end && c.end <= span.start)
            .collect();
        let ignored = leading.iter().any(|c| {
            let t = text(source, c.start, c.end);
            t.contains("curator-ignore") && !t.contains("curator-ignore-file")
        });
        // Same-line trailing comments.
        let mut end = span.end;
        for c in comments
            .iter()
            .filter(|c| c.start >= span.end && c.end <= next_start)
        {
            if text(source, end, c.start).contains('\n') {
                break;
            }
            end = c.end;
        }
        match stmt {
            Statement::ImportDeclaration(decl) if movable(decl) && !ignored => {
                // The first import of a run keeps its leading comments in place.
                let start = if run.is_empty() {
                    span.start
                } else {
                    leading.first().map_or(span.start, |c| c.start)
                };
                let group = classify(&import_source(source, decl), options);
                run.push(Item {
                    decl,
                    start,
                    end,
                    group,
                });
            }
            _ => {
                if let Some(e) = plan_run(source, comments, &run, options) {
                    edits.push(e);
                }
                run.clear();
            }
        }
        prev_end = end;
    }
    if let Some(e) = plan_run(source, comments, &run, options) {
        edits.push(e);
    }
    edits
}

fn import_source(source: &str, decl: &ImportDeclaration) -> String {
    let raw = text(source, decl.source.span.start, decl.source.span.end);
    raw.trim_matches(|c| c == '\'' || c == '"').to_owned()
}

fn is_type_import(decl: &ImportDeclaration) -> bool {
    matches!(decl.import_kind, ImportOrExportKind::Type)
}

fn has_inner_comment(comments: &[Span], span: Span) -> bool {
    comments
        .iter()
        .any(|c| c.start >= span.start && c.end <= span.end)
}

/// Merged text for imports of one module, or `None` when merging is not clearly safe.
fn merge_text(
    source: &str,
    comments: &[Span],
    items: &[&Item],
    format: &crate::format::Format,
) -> Option<String> {
    let mut default: Option<&str> = None;
    let mut named: Vec<&str> = Vec::new();
    let mut multiline = false;
    for (k, item) in items.iter().enumerate() {
        let d = item.decl;
        let span = d.span;
        if d.with_clause.is_some() || has_inner_comment(comments, span) {
            return None;
        }
        // Only the first keeps its comments; the others must have none of their own.
        if k > 0 && (item.start != span.start || item.end != span.end) {
            return None;
        }
        multiline |= text(source, span.start, span.end).contains('\n');
        for s in d.specifiers.as_ref()? {
            match s {
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => return None,
                ImportDeclarationSpecifier::ImportDefaultSpecifier(def) => {
                    let t = text(source, def.span.start, def.span.end);
                    if default.is_some_and(|d| d != t) {
                        return None;
                    }
                    default = Some(t);
                }
                ImportDeclarationSpecifier::ImportSpecifier(spec) => {
                    let t = text(source, spec.span.start, spec.span.end);
                    if !named.contains(&t) {
                        named.push(t);
                    }
                }
            }
        }
    }
    let first = items[0].decl;
    // TypeScript forbids `import type D, { X } from …`.
    if is_type_import(first) && default.is_some() && !named.is_empty() {
        return None;
    }
    let keyword = if is_type_import(first) {
        "import type "
    } else {
        "import "
    };
    let from = text(source, first.source.span.start, first.source.span.end);
    let semi = if text(source, first.span.start, first.span.end).ends_with(';') {
        ";"
    } else {
        ""
    };
    let mut head = String::from(keyword);
    if let Some(d) = default {
        head.push_str(d);
        if !named.is_empty() {
            head.push_str(", ");
        }
    }
    if format.formatter && !named.is_empty() {
        return Some(format.named_import(&head, &named, &format!(" from {from}{semi}")));
    }
    let one_line = format!("{head}{} from {from}{semi}", braces(&named, None));
    if !multiline && one_line.len() <= 100 {
        return Some(one_line);
    }
    Some(format!("{head}{} from {from}{semi}", braces(&named, Some("  "))))
}

fn braces(named: &[&str], indent: Option<&str>) -> String {
    if named.is_empty() {
        return String::new();
    }
    match indent {
        None => format!("{{ {} }}", named.join(", ")),
        Some(ind) => {
            let mut s = String::from("{\n");
            for n in named {
                s.push_str(ind);
                s.push_str(n);
                s.push_str(",\n");
            }
            s.push('}');
            s
        }
    }
}

fn plan_run(source: &str, comments: &[Span], run: &[Item], options: &Options) -> Option<(Span, String)> {
    if run.len() < 2 {
        return None;
    }
    // Merge imports of the same module.
    let mut replacement: BTreeMap<usize, Option<String>> = BTreeMap::new(); // index → merged text / removed
    if options.imports.merge_duplicates {
        let mut by_module: BTreeMap<(String, bool), Vec<usize>> = BTreeMap::new();
        for (i, item) in run.iter().enumerate() {
            by_module
                .entry((import_source(source, item.decl), is_type_import(item.decl)))
                .or_default()
                .push(i);
        }
        for idx in by_module.values().filter(|v| v.len() > 1) {
            let items: Vec<&Item> = idx.iter().map(|&i| &run[i]).collect();
            if let Some(merged) = merge_text(source, comments, &items, &options.imports.format) {
                let first_text = text(source, items[0].start, items[0].decl.span.start).to_owned();
                let trailing = text(source, items[0].decl.span.end, items[0].end).to_owned();
                replacement.insert(idx[0], Some(format!("{first_text}{merged}{trailing}")));
                for &i in &idx[1..] {
                    replacement.insert(i, None);
                }
            }
        }
    }

    let mut order: Vec<usize> = (0..run.len())
        .filter(|i| !matches!(replacement.get(i), Some(None)))
        .collect();
    order.sort_by_key(|&i| (options.imports.rank(run[i].group), i));

    let mut out = String::new();
    let mut prev_group: Option<ImportGroup> = None;
    for &i in &order {
        if let Some(g) = prev_group {
            out.push_str(if g == run[i].group { "\n" } else { "\n\n" });
        }
        match replacement.get(&i) {
            Some(Some(merged)) => out.push_str(merged),
            _ => out.push_str(text(source, run[i].start, run[i].end)),
        }
        prev_group = Some(run[i].group);
    }
    let (start, end) = (run[0].start, run[run.len() - 1].end);
    (out != text(source, start, end)).then(|| (Span::new(start, end), out))
}

/// What the imports of a file bind, for verification: every binding (module, kinds, imported, local),
/// sorted, plus the side-effect imports in order.
pub fn import_fingerprint(source: &str, program: &Program) -> (Vec<String>, Vec<String>) {
    let mut bindings = Vec::new();
    let mut side_effects = Vec::new();
    for stmt in &program.body {
        let Statement::ImportDeclaration(d) = stmt else {
            continue;
        };
        let module = import_source(source, d);
        match &d.specifiers {
            Some(specs) if !specs.is_empty() => {
                for s in specs {
                    let what = match s {
                        ImportDeclarationSpecifier::ImportSpecifier(x) => format!(
                            "{}:{}:{}",
                            if matches!(x.import_kind, ImportOrExportKind::Type) {
                                "type"
                            } else {
                                "value"
                            },
                            x.imported.name(),
                            x.local.name
                        ),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(x) => {
                            format!("default:{}", x.local.name)
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(x) => {
                            format!("*:{}", x.local.name)
                        }
                    };
                    bindings.push(format!("{module}|{}|{what}", is_type_import(d)));
                }
            }
            _ => side_effects.push(module),
        }
    }
    bindings.sort();
    (bindings, side_effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups() {
        let o = Options::default();
        let g = |s| classify(s, &o);
        assert_eq!(g("react"), ImportGroup::React);
        assert_eq!(g("react-native"), ImportGroup::React);
        assert_eq!(g("react-native/Libraries/Utilities/Platform"), ImportGroup::React);
        assert_eq!(g("react-native-reanimated"), ImportGroup::External);
        assert_eq!(g("vue"), ImportGroup::React);
        assert_eq!(g("svelte/store"), ImportGroup::React);
        assert_eq!(g("@angular/core"), ImportGroup::React);
        assert_eq!(g("vue-router"), ImportGroup::External);
        assert_eq!(g("$lib/utils"), ImportGroup::Alias);
        assert_eq!(g("@react-navigation/native"), ImportGroup::External);
        assert_eq!(g("styled-components"), ImportGroup::External);
        assert_eq!(g("node:path"), ImportGroup::External);
        assert_eq!(g("@/components/Button"), ImportGroup::Alias);
        assert_eq!(g("../api/orders"), ImportGroup::Relative);
        assert_eq!(g("./OrderList.styles"), ImportGroup::Styles);
        assert_eq!(g("./styles"), ImportGroup::Styles);
        assert_eq!(g("@/theme/button-styles"), ImportGroup::Styles);
        assert_eq!(g("./App.module.css"), ImportGroup::Styles);
        assert_eq!(g("../assets/logo.png"), ImportGroup::Assets);
        assert_eq!(g("./data.json"), ImportGroup::Assets);
        assert_eq!(g("./stylesheetUtils"), ImportGroup::Relative);
    }
}
