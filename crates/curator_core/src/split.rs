//! Large files (DESIGN §5.2 `maxFileLines`): the report names what to split, measured — the styles object
//! (→ `Card.styles.ts`), `render*` functions (→ subcomponents) and handlers (→ `useCardHandlers`).
//! At `aggressive`, and only where the caller can create files (the CLI), the styles object moves to its
//! own file: `export const styles = …` with the imports it uses, and `import {styles} from './Card.styles'`
//! in the original.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

use crate::clean::{Ctx, Round, removal_edits, report_severity, text};
use crate::options::Level;
use crate::report::Finding;

/// Parts below this many lines are not worth naming.
const MIN_PART_LINES: usize = 10;

fn lines_of(source: &str, span: Span) -> usize {
    text(source, span).matches('\n').count() + 1
}

fn is_component_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
}

fn is_render_name(n: &str) -> bool {
    n.strip_prefix("render")
        .and_then(|r| r.chars().next())
        .is_some_and(|c| c.is_ascii_uppercase())
}

/// Top-level components: `function Card() {}` and `const Card = () => {}` / `memo(…)`-free forms, exported
/// or not, with their body statements.
fn components<'p, 'a>(program: &'p Program<'a>) -> Vec<(String, &'p [Statement<'a>])> {
    let mut out = Vec::new();
    let from_decl = |d: &'p Declaration<'a>, out: &mut Vec<(String, &'p [Statement<'a>])>| match d {
        Declaration::FunctionDeclaration(f) => {
            if let (Some(id), Some(body)) = (&f.id, &f.body)
                && is_component_name(&id.name)
            {
                out.push((id.name.to_string(), &body.statements[..]));
            }
        }
        Declaration::VariableDeclaration(v) => {
            for d in &v.declarations {
                let Some(name) = d.id.get_identifier_name() else {
                    continue;
                };
                if !is_component_name(&name) {
                    continue;
                }
                match d.init.as_ref().map(Expression::get_inner_expression) {
                    Some(Expression::ArrowFunctionExpression(a)) => {
                        if let ArrowFunctionBody::FunctionBody(b) = &a.body {
                            out.push((name.to_string(), &b.statements[..]));
                        }
                    }
                    Some(Expression::FunctionExpression(f)) => {
                        if let Some(body) = &f.body {
                            out.push((name.to_string(), &body.statements[..]));
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    };
    for s in &program.body {
        match s {
            Statement::FunctionDeclaration(_) | Statement::VariableDeclaration(_) => {
                if let Some(d) = s.as_declaration() {
                    from_decl(d, &mut out);
                }
            }
            Statement::ExportDeclaration(e) => from_decl(&e.declaration, &mut out),
            Statement::ExportDefaultDeclaration(e) => {
                if let ExportDefaultDeclarationKind::FunctionDeclaration(f) = &e.declaration
                    && let Some(body) = &f.body
                {
                    let name =
                        f.id.as_ref()
                            .map_or("Component".to_owned(), |i| i.name.to_string());
                    out.push((name, &body.statements[..]));
                }
            }
            _ => {}
        }
    }
    out
}

/// Named functions in a component body: `function renderRow() {}` and `const onPress = () => {}`.
fn inner_functions(body: &[Statement]) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    for s in body {
        match s {
            Statement::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    out.push((id.name.to_string(), f.span));
                }
            }
            Statement::VariableDeclaration(v) => {
                for d in &v.declarations {
                    let Some(name) = d.id.get_identifier_name() else {
                        continue;
                    };
                    let Some(init) = &d.init else { continue };
                    let f = match init.get_inner_expression() {
                        Expression::CallExpression(c) => {
                            c.arguments.first().and_then(Argument::as_expression)
                        }
                        e => Some(e),
                    };
                    if matches!(
                        f,
                        Some(Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_))
                    ) {
                        out.push((name.to_string(), v.span));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The top-level `const styles = StyleSheet.create({ … })` statement, not exported, one declarator.
fn styles_statement<'p, 'a>(program: &'p Program<'a>) -> Option<(&'p Statement<'a>, &'p Expression<'a>)> {
    program.body.iter().find_map(|s| {
        let Statement::VariableDeclaration(v) = s else {
            return None;
        };
        let [d] = &v.declarations[..] else { return None };
        if d.id.get_identifier_name()?.as_str() != "styles" {
            return None;
        }
        let init = d.init.as_ref()?;
        let Expression::CallExpression(call) = init.get_inner_expression() else {
            return None;
        };
        let Expression::StaticMemberExpression(m) = &call.callee else {
            return None;
        };
        (matches!(&m.object, Expression::Identifier(o) if o.name == "StyleSheet")
            && m.property.name == "create")
            .then_some((s, init))
    })
}

/// `Card.tsx` → `Card.styles.ts`; platform files (`Card.ios.tsx`) and `index` files give `None`.
fn styles_file(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.contains('.') || stem == "index" {
        return None;
    }
    let ext = match ext {
        "tsx" | "ts" => "ts",
        "jsx" | "js" => "js",
        _ => return None,
    };
    Some(path.with_file_name(format!("{stem}.styles.{ext}")))
}

pub(crate) fn file_too_large(ctx: &Ctx, out: &mut Round) {
    let level = ctx.level("maxFileLines", "max-file-lines");
    if level == Level::Off {
        return;
    }
    let max = ctx.options.rule_number("maxFileLines", "max").unwrap_or(500) as usize;
    let lines = ctx.source.lines().count();
    if lines <= max {
        return;
    }
    let comps = components(ctx.program);
    let main = comps
        .iter()
        .max_by_key(|(_, body)| body.len())
        .map(|(n, _)| n.clone());
    let mut parts: Vec<String> = Vec::new();
    let styles = styles_statement(ctx.program);
    let target = styles_file(ctx.path);
    if let Some((s, _)) = styles {
        let n = lines_of(ctx.source, s.span());
        if n >= MIN_PART_LINES {
            let to = target
                .as_ref()
                .and_then(|t| t.file_name())
                .map_or("a styles file".to_owned(), |f| f.to_string_lossy().into_owned());
            parts.push(format!("styles ({n} lines) → {to}"));
        }
    }
    let (mut renders, mut render_lines, mut handlers, mut handler_lines) = (Vec::new(), 0, 0, 0);
    for (_, body) in &comps {
        for (name, span) in inner_functions(body) {
            if is_render_name(&name) {
                render_lines += lines_of(ctx.source, span);
                renders.push(name);
            } else if crate::clean_rules::is_handler_name(&name) {
                handler_lines += lines_of(ctx.source, span);
                handlers += 1;
            }
        }
    }
    if render_lines >= MIN_PART_LINES {
        let shown = if renders.len() > 3 {
            format!("{}, … ({} functions", renders[..3].join(", "), renders.len())
        } else {
            format!("{} (", renders.join(", "))
        };
        let sep = if renders.len() > 3 { ", " } else { "" };
        parts.push(format!("{shown}{sep}{render_lines} lines) → subcomponents"));
    }
    if handler_lines >= MIN_PART_LINES {
        let hook = main
            .as_deref()
            .map_or("useHandlers".to_owned(), |m| format!("use{m}Handlers"));
        parts.push(format!(
            "{handlers} handler{} ({handler_lines} lines) → {hook}",
            if handlers == 1 { "" } else { "s" }
        ));
    }
    let message = if parts.is_empty() {
        format!("{lines} lines (max {max}): no large styles, render functions or handlers to move")
    } else {
        format!("{lines} lines (max {max}); split: {}", parts.join("; "))
    };
    out.notes.push(Finding::file(
        report_severity(ctx.options, "maxFileLines"),
        "file-too-large",
        message,
    ));

    // The fix: aggressive (the rule's own level, or the block level when the rule sets none), files allowed,
    // and nothing else edited this round.
    let own_level = ctx
        .options
        .rules
        .get("maxFileLines")
        .and_then(|r| r.as_str().or_else(|| r.get("level").and_then(|l| l.as_str())))
        .is_some();
    let aggressive = level == Level::Aggressive || (!own_level && ctx.options.level == Level::Aggressive);
    if !aggressive || !ctx.options.allow_new_files || !out.edits.is_empty() {
        return;
    }
    let (Some((stmt, init)), Some(target)) = (styles, target) else {
        return;
    };
    if lines_of(ctx.source, stmt.span()) < MIN_PART_LINES || target.exists() {
        return;
    }
    let Some(imports) = imports_used_by(ctx, init) else {
        return;
    };
    // Comments directly above the statement travel with it.
    let start = leading_comments_start(ctx.source, ctx.comments, stmt.span().start);
    let moved = &ctx.source[start as usize..stmt.span().end as usize];
    let last_import = ctx.program.body.iter().rev().find_map(|s| match s {
        Statement::ImportDeclaration(i) => Some(i),
        _ => None,
    });
    let (quote, semi) = last_import.map_or(('\'', ";"), |i| {
        let q = if ctx.source.as_bytes()[i.source.span.start as usize] == b'"' {
            '"'
        } else {
            '\''
        };
        (
            q,
            if ctx.source[..i.span.end as usize].ends_with(';') {
                ";"
            } else {
                ""
            },
        )
    });
    let decl_start = stmt.span().start as usize - start as usize;
    let content = format!(
        "{}\n\n{}export {}\n",
        imports.join("\n"),
        &moved[..decl_start],
        &moved[decl_start..]
    );
    let stem = target.file_stem().expect("named").to_string_lossy().into_owned();
    let import_line = format!("import {{styles}} from {quote}./{stem}{quote}{semi}\n");
    let at = last_import.map_or(0, |i| {
        let end = i.span.end as usize;
        ctx.source[end..]
            .find('\n')
            .map_or(ctx.source.len(), |n| end + n + 1)
    });
    out.edits.extend(removal_edits(
        ctx.source,
        ctx.comments,
        vec![Span::new(start, stmt.span().end)],
    ));
    out.edits.push((Span::new(at as u32, at as u32), import_line));
    out.added_imports.insert("styles".into());
    out.new_files.push((target.clone(), content));
    out.changes.push(Finding::file(
        crate::report::Severity::Info,
        "file-too-large",
        format!(
            "moved styles to {}",
            target.file_name().expect("named").to_string_lossy()
        ),
    ));
}

fn leading_comments_start(source: &str, comments: &[Span], mut start: u32) -> u32 {
    for c in comments.iter().rev() {
        if c.end <= start && source[c.end as usize..start as usize].trim().is_empty() {
            // A blank line separates a file header from the statement.
            if source[c.end as usize..start as usize].matches('\n').count() > 1 {
                break;
            }
            start = c.start;
        }
    }
    start
}

/// Import lines for the names `init` uses, or `None` when it uses a top-level name that is not an import.
fn imports_used_by(ctx: &Ctx, init: &Expression) -> Option<Vec<String>> {
    #[derive(Default)]
    struct Refs(Vec<oxc_syntax::reference::ReferenceId>);
    impl<'a> Visit<'a> for Refs {
        fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
            if let Some(r) = it.reference_id.get() {
                self.0.push(r);
            }
            walk::walk_identifier_reference(self, it);
        }
    }
    let mut refs = Refs::default();
    refs.visit_expression(init);
    let scoping = ctx.semantic.scoping();
    let root = scoping.root_scope_id();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for r in refs.0 {
        let Some(sym) = scoping.get_reference(r).symbol_id() else {
            continue;
        };
        if scoping.symbol_scope_id(sym) != root {
            continue; // a parameter or local inside the styles expression
        }
        if !scoping.symbol_flags(sym).is_import() {
            return None;
        }
        used.insert(scoping.symbol_name(sym).to_owned());
    }
    let mut lines = Vec::new();
    for s in &ctx.program.body {
        let Statement::ImportDeclaration(i) = s else {
            continue;
        };
        let Some(specs) = &i.specifiers else { continue };
        let mut default = None;
        let mut namespace = None;
        let mut named = Vec::new();
        for sp in specs {
            let local = sp.local().name.to_string();
            if !used.contains(&local) {
                continue;
            }
            match sp {
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => default = Some(local),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => namespace = Some(local),
                ImportDeclarationSpecifier::ImportSpecifier(n) => {
                    let imported = n.imported.name().to_string();
                    let ty = if n.import_kind.is_type() { "type " } else { "" };
                    named.push(if imported == local {
                        format!("{ty}{local}")
                    } else {
                        format!("{ty}{imported} as {local}")
                    });
                }
            }
        }
        if default.is_none() && namespace.is_none() && named.is_empty() {
            continue;
        }
        let kw = if i.import_kind.is_type() {
            "import type"
        } else {
            "import"
        };
        let src = text(ctx.source, i.source.span);
        let semi = if text(ctx.source, i.span).ends_with(';') {
            ";"
        } else {
            ""
        };
        let mut what = Vec::new();
        if let Some(d) = default {
            what.push(d);
        }
        if let Some(n) = namespace {
            what.push(format!("* as {n}"));
        }
        if !named.is_empty() {
            what.push(format!("{{{}}}", named.join(", ")));
        }
        lines.push(format!("{kw} {} from {src}{semi}", what.join(", ")));
    }
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_file_names() {
        assert_eq!(
            styles_file(Path::new("/a/Card.tsx")),
            Some(PathBuf::from("/a/Card.styles.ts"))
        );
        assert_eq!(
            styles_file(Path::new("/a/Card.js")),
            Some(PathBuf::from("/a/Card.styles.js"))
        );
        assert_eq!(styles_file(Path::new("/a/Card.ios.tsx")), None);
        assert_eq!(styles_file(Path::new("/a/index.tsx")), None);
    }
}
