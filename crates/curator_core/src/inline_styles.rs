//! Inline static styles (DESIGN §5.2 `inlineStyles`): in a React Native file, a `style={{ … }}` object (or
//! an object inside `style={[ … ]}`) whose values are all literals moves to the file's
//! `StyleSheet.create`, under a key named after the element (`view`, `text2`, `flatListContentContainer`).
//! Identical objects share one key. Dynamic objects stay where they are.
//!
//! Safety: only inside functions (a module-level use could run before `styles` exists); skipped when
//! `styles` is bound by anything other than a top-level `StyleSheet.create`, or rebound in an inner scope;
//! runs only in a round where no other rule changed the file, so its edits never meet theirs.

use std::collections::{BTreeMap, BTreeSet};

use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;

use crate::clean::{Ctx, Round, report_severity, text};
use crate::options::Level;
use crate::report::{Finding, Severity};

fn is_static(e: &Expression) -> bool {
    match e {
        Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_) => true,
        Expression::TemplateLiteral(t) => t.expressions.is_empty(),
        Expression::UnaryExpression(u) => {
            matches!(
                u.operator,
                UnaryOperator::UnaryNegation | UnaryOperator::UnaryPlus
            ) && matches!(u.argument, Expression::NumericLiteral(_))
        }
        Expression::ArrayExpression(a) => a
            .elements
            .iter()
            .all(|el| el.as_expression().is_some_and(is_static)),
        Expression::ObjectExpression(o) => is_static_object(o),
        _ => false,
    }
}

fn is_static_object(o: &ObjectExpression) -> bool {
    !o.properties.is_empty()
        && o.properties.iter().all(|p| match p {
            ObjectPropertyKind::ObjectProperty(p) => {
                !p.shorthand
                    && matches!(
                        p.key,
                        PropertyKey::StaticIdentifier(_) | PropertyKey::StaticStringLiteral(_)
                    )
                    && is_static(&p.value)
            }
            ObjectPropertyKind::MethodProperty(_) | ObjectPropertyKind::SpreadProperty(_) => false,
        })
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_lowercase().collect::<String>() + c.as_str())
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn element_name(name: &JSXElementName) -> String {
    match name {
        JSXElementName::Identifier(i) => i.name.to_string(),
        JSXElementName::IdentifierReference(i) => i.name.to_string(),
        JSXElementName::MemberExpression(m) => m.property.name.to_string(),
        JSXElementName::NamespacedName(n) => n.name.name.to_string(),
        JSXElementName::ThisExpression(_) => "this".into(),
    }
}

struct Found {
    /// The object literal to replace.
    span: Span,
    /// Its properties, copied as written.
    props: Vec<Span>,
    base: String,
}

#[derive(Default)]
struct Finder {
    function_depth: usize,
    element: Vec<String>,
    found: Vec<Found>,
}

impl Finder {
    fn object(&mut self, e: &Expression, base: &str) {
        if let Expression::ObjectExpression(o) = e
            && is_static_object(o)
        {
            self.found.push(Found {
                span: o.span,
                props: o.properties.iter().map(GetSpan::span).collect(),
                base: base.to_owned(),
            });
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.function_depth += 1;
        walk::walk_function(self, it, flags);
        self.function_depth -= 1;
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.function_depth += 1;
        walk::walk_arrow_function_expression(self, it);
        self.function_depth -= 1;
    }

    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        self.element.push(element_name(&it.name));
        walk::walk_jsx_opening_element(self, it);
        self.element.pop();
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        // DOM elements (`<div>` in `.web.tsx`) take plain style objects, not StyleSheet entries.
        let component = self
            .element
            .last()
            .is_some_and(|e| e.starts_with(|c: char| c.is_ascii_uppercase()));
        if self.function_depth > 0
            && component
            && let JSXAttributeName::Identifier(n) = &it.name
            && (n.name == "style" || n.name.ends_with("Style"))
            && let Some(JSXAttributeValue::ExpressionContainer(c)) = &it.value
            && let Some(e) = c.expression.as_expression()
        {
            let element = self.element.last().map_or("element", String::as_str);
            let mut base = lower_first(element);
            if n.name != "style" {
                base.push_str(&upper_first(n.name.trim_end_matches("Style")));
            }
            match e {
                Expression::ArrayExpression(a) => {
                    for el in &a.elements {
                        if let Some(e) = el.as_expression() {
                            self.object(e, &base);
                        }
                    }
                }
                e => self.object(e, &base),
            }
        }
        walk::walk_jsx_attribute(self, it);
    }
}

/// The top-level `const styles = StyleSheet.create({ … })`: its object.
fn styles_object<'p, 'a>(program: &'p Program<'a>) -> Option<&'p ObjectExpression<'a>> {
    program.body.iter().find_map(|s| {
        let decl = match s {
            Statement::VariableDeclaration(v) => v,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::VariableDeclaration(v) => v,
                _ => return None,
            },
            _ => return None,
        };
        decl.declarations.iter().find_map(|d| {
            if d.id.get_identifier_name()?.as_str() != "styles" {
                return None;
            }
            let Expression::CallExpression(call) = d.init.as_ref()?.get_inner_expression() else {
                return None;
            };
            let Expression::StaticMemberExpression(m) = &call.callee else {
                return None;
            };
            let Expression::Identifier(obj) = &m.object else {
                return None;
            };
            if obj.name != "StyleSheet" || m.property.name != "create" || call.arguments.len() != 1 {
                return None;
            }
            match call.arguments[0].as_expression()? {
                Expression::ObjectExpression(o) => Some(&**o),
                _ => None,
            }
        })
    })
}

fn react_native_import<'p, 'a>(program: &'p Program<'a>) -> Option<&'p ImportDeclaration<'a>> {
    program.body.iter().find_map(|s| match s {
        Statement::ImportDeclaration(i) if i.source.value == "react-native" && i.import_kind.is_value() => {
            Some(&**i)
        }
        _ => None,
    })
}

fn line_indent(source: &str, offset: u32) -> &str {
    let start = source[..offset as usize].rfind('\n').map_or(0, |i| i + 1);
    let line = &source[start..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// `key: {` + properties one per line + `}` at `indent`; `comma` after the last property.
fn entry(source: &str, props: &[Span], key: &str, indent: &str, comma: bool) -> String {
    let mut s = format!("{indent}{key}: {{\n");
    for (k, p) in props.iter().enumerate() {
        let sep = if k + 1 < props.len() || comma { "," } else { "" };
        s.push_str(&format!("{indent}{indent}{}{sep}\n", text(source, *p)));
    }
    s.push_str(&format!("{indent}}},"));
    s
}

/// One indentation level of the file: from its first indented line, else two spaces.
fn file_indent(source: &str) -> String {
    source
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| &l[..l.len() - l.trim_start_matches([' ', '\t']).len()])
        .find(|i| !i.is_empty())
        .map_or_else(
            || "  ".to_owned(),
            |i| {
                if i.starts_with('\t') {
                    "\t".into()
                } else {
                    i.to_owned()
                }
            },
        )
}

pub(crate) fn inline_styles(ctx: &Ctx, out: &mut Round) {
    let level = ctx.level("inlineStyles", "inline-styles");
    if level == Level::Off || crate::clean_rules::is_fixture_file(ctx.path) {
        return;
    }
    let Some(rn) = react_native_import(ctx.program) else {
        return;
    };
    let mut finder = Finder::default();
    finder.visit_program(ctx.program);
    let found: Vec<Found> = finder
        .found
        .into_iter()
        .filter(|f| !crate::clean::ignored_line(ctx.source, ctx.comments, f.span))
        .collect();
    if found.is_empty() {
        return;
    }
    let skip = |why: &str| {
        Finding::file(
            Severity::Info,
            "inline-style",
            format!(
                "{} inline static style{} left inline: {why}",
                found.len(),
                if found.len() == 1 { "" } else { "s" }
            ),
        )
    };
    if level < Level::Safe {
        out.notes.push(Finding::file(
            report_severity(ctx.options, "inlineStyles"),
            "inline-style",
            format!(
                "{} inline static style{} could move to StyleSheet.create (first at line {})",
                found.len(),
                if found.len() == 1 { "" } else { "s" },
                ctx.source[..found[0].span.start as usize].matches('\n').count() + 1
            ),
        ));
        return;
    }
    let scoping = ctx.semantic.scoping();
    let root = scoping.root_scope_id();
    // `styles` must mean the same thing everywhere it is used.
    if scoping
        .symbol_ids()
        .any(|s| scoping.symbol_name(s) == "styles" && scoping.symbol_scope_id(s) != root)
    {
        out.notes.push(skip("`styles` is also a local name"));
        return;
    }
    let existing = styles_object(ctx.program);
    let styles_bound = scoping.get_root_binding("styles".into()).is_some();
    if styles_bound && existing.is_none() {
        out.notes.push(skip("`styles` is not a StyleSheet.create object"));
        return;
    }
    let mut taken: BTreeSet<String> = existing
        .map(|o| {
            o.properties
                .iter()
                .filter_map(|p| match p {
                    ObjectPropertyKind::ObjectProperty(p) => {
                        p.key.static_name().map(|n| n.display().to_string())
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if existing.is_some_and(|o| {
        o.properties
            .iter()
            .any(|p| matches!(p, ObjectPropertyKind::SpreadProperty(_)))
    }) {
        out.notes.push(skip("the StyleSheet object has a spread"));
        return;
    }
    let mut need_stylesheet = false;
    if existing.is_none() {
        match scoping.get_root_binding("StyleSheet".into()) {
            Some(_) => {
                let from_rn = rn
                    .specifiers
                    .iter()
                    .flatten()
                    .any(|s| s.local().name == "StyleSheet");
                if !from_rn {
                    out.notes.push(skip("`StyleSheet` is not React Native's"));
                    return;
                }
            }
            None => {
                let named = rn
                    .specifiers
                    .iter()
                    .flatten()
                    .any(|s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(_)));
                if !named {
                    out.notes
                        .push(skip("no named react-native import to add StyleSheet to"));
                    return;
                }
                need_stylesheet = true;
            }
        }
    }

    // Keys: one per distinct object text.
    let mut by_text: BTreeMap<String, String> = BTreeMap::new();
    let mut new_entries: Vec<(String, &[Span])> = Vec::new();
    let found: Vec<&Found> = found
        .iter()
        .filter(|f| {
            // The key is not known yet: `styles.` + the base name is its shortest form.
            let shortest = format!("styles.{}", f.base);
            let over = ctx.options.format.overflows(ctx.source, (f.span.start, f.span.end), &shortest);
            if over {
                out.notes.push(Finding::file(
                    Severity::Info,
                    "inline-style",
                    format!(
                        "inline style on line {} left: moving it would make the line longer than the formatter's line width",
                        ctx.source[..f.span.start as usize].matches('\n').count() + 1
                    ),
                ));
            }
            !over
        })
        .collect();
    if found.is_empty() {
        return;
    }
    for f in &found {
        let norm: String = text(ctx.source, f.span)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let key = by_text.entry(norm).or_insert_with(|| {
            let mut key = f.base.clone();
            let mut n = 2;
            while taken.contains(&key) || is_reserved(&key) {
                key = format!("{}{n}", f.base);
                n += 1;
            }
            taken.insert(key.clone());
            new_entries.push((key.clone(), &f.props));
            key
        });
        out.edits.push((f.span, format!("styles.{key}")));
    }

    // Layout of the new entries: the existing StyleSheet's indent, else the formatter's, else the
    // file's own. Trailing commas follow the formatter (default: yes).
    let format = &ctx.options.format;
    let indent = existing
        .and_then(|o| o.properties.first())
        .map(|p| line_indent(ctx.source, p.span().start).to_owned())
        .filter(|i| !i.is_empty())
        .unwrap_or_else(|| {
            if format.formatter {
                format.indent.clone()
            } else {
                file_indent(ctx.source)
            }
        });
    let comma = !format.formatter || format.trailing_comma;
    let objects: Vec<String> = new_entries
        .iter()
        .map(|(key, props)| entry(ctx.source, props, key, &indent, comma))
        .collect();
    let mut block = objects.join("\n");
    if !comma {
        block = block.trim_end_matches(',').to_owned();
    }
    match existing {
        Some(o) => match o.properties.last() {
            Some(last) => {
                let end = last.span().end as usize;
                let rest = &ctx.source[end..o.span.end as usize];
                let comma = rest.trim_start().starts_with(',');
                if comma {
                    let at = end + rest.find(',').expect("comma") + 1;
                    out.edits
                        .push((Span::new(at as u32, at as u32), format!("\n{block}")));
                } else {
                    out.edits.push((
                        Span::new(end as u32, end as u32),
                        format!(",\n{}", block.trim_end_matches(',')),
                    ));
                }
            }
            None => {
                let at = o.span.start + 1;
                out.edits.push((Span::new(at, at), format!("\n{block}\n")));
            }
        },
        None => {
            let semi = if ctx.source[..rn.span.end as usize].ends_with(';') {
                ";"
            } else {
                ""
            };
            let sep = if ctx.source.ends_with('\n') { "\n" } else { "\n\n" };
            let at = ctx.source.len() as u32;
            out.edits.push((
                Span::new(at, at),
                format!("{sep}const styles = StyleSheet.create({{\n{block}\n}}){semi}\n"),
            ));
        }
    }
    if need_stylesheet {
        let first = rn
            .specifiers
            .iter()
            .flatten()
            .find(|s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(_)))
            .expect("checked above");
        let at = first.span().start;
        let decl = crate::clean::text(ctx.source, rn.span);
        let insert = if decl.contains('\n') {
            // A wrapped import stays one name per line.
            format!("StyleSheet,\n{}", line_indent(ctx.source, at))
        } else {
            "StyleSheet, ".to_owned()
        };
        let longer = format!(
            "{}{insert}{}",
            &decl[..(at - rn.span.start) as usize],
            &decl[(at - rn.span.start) as usize..]
        );
        if !decl.contains('\n') && format.overflows(ctx.source, (rn.span.start, rn.span.end), &longer) {
            // Too long for one line now: lay the import out as the formatter would.
            let names: Vec<&str> = std::iter::once("StyleSheet")
                .chain(rn.specifiers.iter().flatten().filter_map(|s| match s {
                    ImportDeclarationSpecifier::ImportSpecifier(n) => {
                        Some(crate::clean::text(ctx.source, n.span))
                    }
                    _ => None,
                }))
                .collect();
            let head = match rn.specifiers.iter().flatten().find_map(|s| match s {
                ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                    Some(crate::clean::text(ctx.source, d.span))
                }
                _ => None,
            }) {
                Some(d) => format!("import {d}, "),
                None => "import ".to_owned(),
            };
            let semi = if decl.ends_with(';') { ";" } else { "" };
            let tail = format!(" from {}{semi}", crate::clean::text(ctx.source, rn.source.span));
            out.edits
                .push((rn.span, format.named_import(&head, &names, &tail)));
        } else {
            out.edits.push((Span::new(at, at), insert));
        }
        out.added_imports.insert("StyleSheet".into());
    }
    out.changes.push(Finding::file(
        Severity::Info,
        "inline-style",
        format!(
            "moved {} inline static style{} to StyleSheet.create",
            found.len(),
            if found.len() == 1 { "" } else { "s" }
        ),
    ));
}

fn is_reserved(key: &str) -> bool {
    matches!(
        key,
        "constructor" | "__proto__" | "prototype" | "toString" | "hasOwnProperty"
    )
}
