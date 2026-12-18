//! `outline` (DESIGN §5.4): a file's sections with line ranges, so an agent reads only what it needs.
//!
//! ```text
//! src/OrderList.tsx (generic)
//!   imports 1–6
//!   OrderList component 8–52
//!     props 9
//!     store 10–11
//!     state & refs 12–14
//!     effects 16–24
//!     handlers 26–40
//!     return 42–51
//!   styles 54–70
//! ```

use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, Span};
use serde::Serialize;

use crate::analyze::{Placement, analyze_statement};
use crate::module::{FileKind, detect_kind};
use crate::options::Options;
use crate::parse::{ParseOutcome, parse_check, source_type_for};
use crate::sections::Section;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Range {
    /// What the lines hold: `imports`, a section (`effects`), `return`, `other`.
    pub label: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Symbol {
    pub name: String,
    /// `component`, `hook`, `function`, `class`, `constant`, `styles`, `type`, `interface`, `enum`,
    /// `export`, `statement`.
    pub kind: String,
    pub start: usize,
    pub end: usize,
    /// Body sections of components and hooks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Range>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outline {
    pub kind: FileKind,
    pub lines: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imports: Option<Range>,
    pub symbols: Vec<Symbol>,
}

struct Lines(Vec<usize>);

impl Lines {
    fn new(source: &str) -> Self {
        Lines(
            std::iter::once(0)
                .chain(source.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        )
    }

    /// 1-based line of a byte offset.
    fn at(&self, offset: u32) -> usize {
        self.0.partition_point(|&s| s <= offset as usize)
    }

    fn span(&self, span: Span) -> (usize, usize) {
        (
            self.at(span.start),
            self.at(span.end.saturating_sub(1).max(span.start)),
        )
    }
}

fn section_label(s: Section) -> &'static str {
    match s {
        Section::Props => "props",
        Section::Routing => "routing & context",
        Section::Store => "store",
        Section::Data => "server data",
        Section::State => "state & refs",
        Section::Derived => "derived",
        Section::Effects => "effects",
        Section::Handlers => "handlers",
        Section::Render => "render functions",
    }
}

fn is_styles(e: &Expression) -> bool {
    matches!(e, Expression::CallExpression(c)
        if crate::analyze::callee_path(&c.callee).is_some_and(|p| p.ends_with("StyleSheet.create") || p == "makeStyles" || p.starts_with("styled")))
}

fn declaration_names(d: &Declaration) -> (Vec<String>, &'static str) {
    match d {
        Declaration::VariableDeclaration(v) => {
            let names = v
                .declarations
                .iter()
                .filter_map(|d| d.id.get_identifier_name().map(|n| n.to_string()))
                .collect();
            let styles = v
                .declarations
                .iter()
                .any(|d| d.init.as_ref().is_some_and(is_styles));
            (names, if styles { "styles" } else { "constant" })
        }
        Declaration::FunctionDeclaration(f) => {
            (f.id.iter().map(|i| i.name.to_string()).collect(), "function")
        }
        Declaration::ClassDeclaration(c) => (c.id.iter().map(|i| i.name.to_string()).collect(), "class"),
        Declaration::TSTypeAliasDeclaration(t) => (vec![t.id.name.to_string()], "type"),
        Declaration::TSInterfaceDeclaration(t) => (vec![t.id.name.to_string()], "interface"),
        Declaration::TSEnumDeclaration(t) => (vec![t.id.name.to_string()], "enum"),
        _ => (vec![], "type"),
    }
}

fn statement_names(stmt: &Statement, source: &str) -> (Vec<String>, &'static str) {
    if let Some(d) = stmt.as_declaration() {
        return declaration_names(d);
    }
    match stmt {
        Statement::ExportDeclaration(e) => declaration_names(&e.declaration),
        Statement::ExportDefaultDeclaration(e) => match &e.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => (
                vec![f.id.as_ref().map_or("default".into(), |i| i.name.to_string())],
                "function",
            ),
            ExportDefaultDeclarationKind::ClassDeclaration(c) => (
                vec![c.id.as_ref().map_or("default".into(), |i| i.name.to_string())],
                "class",
            ),
            _ => (vec!["default".into()], "export"),
        },
        Statement::ExportNamedDeclaration(_) | Statement::ExportAllDeclaration(_) => {
            (vec![first_line(source, stmt.span())], "export")
        }
        Statement::ExpressionStatement(e) => {
            let name = match &e.expression {
                Expression::CallExpression(c) => crate::analyze::callee_path(&c.callee)
                    .map(|p| {
                        let arg = c.arguments.first().and_then(|a| match a {
                            Argument::StringLiteral(s) => Some(format!("('{}')", s.value.display())),
                            _ => None,
                        });
                        format!("{p}{}", arg.unwrap_or_default())
                    })
                    .unwrap_or_else(|| first_line(source, stmt.span())),
                _ => first_line(source, stmt.span()),
            };
            (vec![name], "statement")
        }
        _ => (vec![first_line(source, stmt.span())], "statement"),
    }
}

fn first_line(source: &str, span: Span) -> String {
    let t = &source[span.start as usize..span.end as usize];
    let line = t.lines().next().unwrap_or("").trim();
    if line.chars().count() > 50 {
        format!("{}…", line.chars().take(50).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// Outline of a file, or `None` when it is not JS / TS or does not parse.
pub fn outline(path: &Path, source: &str, options: &Options) -> Option<Outline> {
    if !matches!(parse_check(path, source), ParseOutcome::Ok { .. }) {
        return None;
    }
    let source_type = source_type_for(path)?;
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let semantic = SemanticBuilder::new().build(&program).semantic;
    let scoping = semantic.scoping();
    let lines = Lines::new(source);
    let targets = crate::organise::find_targets(&program);

    let mut imports: Option<Range> = None;
    let mut symbols: Vec<Symbol> = Vec::new();
    for stmt in &program.body {
        let (start, end) = lines.span(stmt.span());
        if matches!(stmt, Statement::ImportDeclaration(_)) {
            let r = imports.get_or_insert(Range {
                label: "imports".into(),
                start,
                end,
            });
            r.end = end;
            continue;
        }
        let held: Vec<_> = targets.iter().filter(|t| t.holder == stmt.span()).collect();
        if !held.is_empty() {
            for t in held {
                let kind = if crate::sections::is_hook_name(&t.name) {
                    "hook"
                } else {
                    "component"
                };
                symbols.push(Symbol {
                    name: t.name.clone(),
                    kind: kind.into(),
                    start,
                    end,
                    sections: body_sections(t, source, scoping, options, &lines),
                });
            }
            continue;
        }
        let (names, kind) = statement_names(stmt, source);
        symbols.push(Symbol {
            name: names.join(", "),
            kind: kind.into(),
            start,
            end,
            sections: vec![],
        });
    }
    Some(Outline {
        kind: detect_kind(path, source, &program),
        lines: source.lines().count(),
        imports,
        symbols,
    })
}

fn body_sections(
    t: &crate::organise::Target,
    source: &str,
    scoping: &oxc_semantic::Scoping,
    options: &Options,
    lines: &Lines,
) -> Vec<Range> {
    let mut out: Vec<Range> = Vec::new();
    for stmt in &t.body.statements {
        let label = match stmt {
            Statement::ReturnStatement(_) => "return",
            _ => match analyze_statement(stmt, source, scoping, &t.props_names, options).placement {
                Placement::Item(s) => section_label(s),
                Placement::Barrier => "other",
            },
        };
        let (start, end) = lines.span(stmt.span());
        match out.last_mut() {
            Some(last) if last.label == label => last.end = end,
            _ => out.push(Range {
                label: label.into(),
                start,
                end,
            }),
        }
    }
    out
}

fn range_text(start: usize, end: usize) -> String {
    if start == end {
        start.to_string()
    } else {
        format!("{start}–{end}")
    }
}

/// Plain-text form (what the CLI and MCP print).
pub fn render(path: &str, o: &Outline) -> String {
    let kind = serde_json::to_value(o.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    let mut out = format!("{path} ({kind}, {} lines)\n", o.lines);
    if let Some(i) = &o.imports {
        out.push_str(&format!("  imports {}\n", range_text(i.start, i.end)));
    }
    for s in &o.symbols {
        out.push_str(&format!(
            "  {} {} {}\n",
            s.name,
            s.kind,
            range_text(s.start, s.end)
        ));
        for r in &s.sections {
            out.push_str(&format!("    {} {}\n", r.label, range_text(r.start, r.end)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_get_section_ranges() {
        let src = "import React from 'react';\nimport {View} from 'react-native';\n\nconst LIMIT = 3;\n\nexport function List({items}) {\n  const nav = useNavigation();\n  const [open, setOpen] = useState(false);\n  const [x, setX] = useState(0);\n  useEffect(() => {\n    nav.go();\n  }, []);\n  const onPress = () => setOpen(!open);\n  return <View onPress={onPress} />;\n}\n\nconst styles = StyleSheet.create({a: {}});\n";
        let o = outline(Path::new("src/List.tsx"), src, &Options::default()).unwrap();
        let text = render("src/List.tsx", &o);
        assert_eq!(
            text,
            "src/List.tsx (generic, 17 lines)\n  imports 1–2\n  LIMIT constant 4\n  List component 6–15\n    routing & context 7\n    state & refs 8–9\n    effects 10–12\n    handlers 13\n    return 14\n  styles styles 17\n"
        );
    }
}
