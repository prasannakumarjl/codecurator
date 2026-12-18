//! Theme-token colours (DESIGN §5.2 `hardcodedColors`): with `"tokens": "src/theme/colors.ts"`, a colour
//! literal that exactly matches a token is replaced by the token (`'#FFF'` → `colors.white`) and the token
//! object is imported; other colour literals are reported. Without a tokens file the rule does nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, Span};

use crate::clean::{Ctx, Round, report_severity};
use crate::options::Level;
use crate::parse::source_type_for;
use crate::report::{Finding, Severity};

/// Colours of a theme file: normalised value → token expressions (`colors.gray[500]`), by export name.
#[derive(Debug, Clone, Default)]
pub struct ColorTokens {
    /// Absolute path of the tokens file.
    pub file: PathBuf,
    /// Specifier for new imports (`importFrom`, e.g. `#/lib/styles`); default a relative path.
    pub import_from: Option<String>,
    pub by_value: BTreeMap<String, Vec<Token>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Exported object, e.g. `colors`.
    pub export: String,
    /// Expression, e.g. `colors.gray[500]`.
    pub expr: String,
}

const NAMED: &[(&str, &str)] = &[("white", "#ffffff"), ("black", "#000000")];

/// Canonical form of a colour string, or `None` if it is not one: `#FFF` → `#ffffff`, `#ffffffff` →
/// `#ffffff`, `rgb( 0, 0, 0 )` → `rgb(0,0,0)`, `white` → `#ffffff`.
pub fn normalize(s: &str) -> Option<String> {
    let t = s.trim().to_ascii_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let full = match hex.len() {
            3 | 4 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 | 8 => hex.to_owned(),
            _ => return None,
        };
        let full = full
            .strip_suffix("ff")
            .filter(|f| f.len() == 6)
            .unwrap_or(&full)
            .to_owned();
        return Some(format!("#{full}"));
    }
    for f in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if t.starts_with(f) && t.ends_with(')') {
            return Some(t.chars().filter(|c| !c.is_whitespace()).collect());
        }
    }
    NAMED.iter().find(|(n, _)| *n == t).map(|(_, v)| (*v).to_owned())
}

fn key_name(key: &PropertyKey) -> Option<String> {
    key.static_name().map(|n| n.display().to_string())
}

fn member(base: &str, key: &str) -> String {
    let ident = key
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if ident {
        format!("{base}.{key}")
    } else if key.chars().all(|c| c.is_ascii_digit()) {
        format!("{base}[{key}]")
    } else {
        format!("{base}['{key}']")
    }
}

fn collect(obj: &ObjectExpression, export: &str, base: &str, out: &mut BTreeMap<String, Vec<Token>>) {
    for p in &obj.properties {
        let ObjectPropertyKind::ObjectProperty(p) = p else {
            continue;
        };
        let Some(key) = key_name(&p.key) else { continue };
        let expr = member(base, &key);
        match p.value.get_inner_expression() {
            Expression::StringLiteral(s) => {
                if let Some(v) = normalize(&s.value.display().to_string()) {
                    out.entry(v).or_default().push(Token {
                        export: export.to_owned(),
                        expr,
                    });
                }
            }
            Expression::ObjectExpression(o) => collect(o, export, &expr, out),
            _ => {}
        }
    }
}

/// Read the colour tokens of a theme file: every `export const x = { … }` (nested objects allowed).
pub fn parse_tokens(file: &Path, source: &str) -> Result<ColorTokens, String> {
    let st = source_type_for(file).ok_or_else(|| format!("{}: not a JS/TS file", file.display()))?;
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, st).parse();
    if !ret.diagnostics.is_empty() {
        return Err(format!("{}: does not parse", file.display()));
    }
    let mut by_value = BTreeMap::new();
    for stmt in &ret.program.body {
        let Statement::ExportDeclaration(e) = stmt else {
            continue;
        };
        let Declaration::VariableDeclaration(v) = &e.declaration else {
            continue;
        };
        for d in &v.declarations {
            let (Some(name), Some(init)) = (d.id.get_identifier_name(), &d.init) else {
                continue;
            };
            if let Expression::ObjectExpression(o) = init.get_inner_expression() {
                collect(o, name.as_ref(), name.as_ref(), &mut by_value);
            }
        }
    }
    if by_value.is_empty() {
        return Err(format!("{}: no exported colour objects found", file.display()));
    }
    Ok(ColorTokens {
        file: file.to_path_buf(),
        import_from: None,
        by_value,
    })
}

/// `./theme/colors` style specifier from `from` (a file) to `to` (a file), without the extension.
pub fn relative_specifier(from: &Path, to: &Path) -> String {
    let from_dir: Vec<Component> = from.parent().unwrap_or(Path::new("")).components().collect();
    let to_stem = to.with_extension("");
    let to_parts: Vec<Component> = to_stem.components().collect();
    let common = from_dir.iter().zip(&to_parts).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); from_dir.len() - common];
    parts.extend(
        to_parts[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    let joined = parts.join("/");
    let joined = joined.strip_suffix("/index").unwrap_or(&joined).to_owned();
    if joined.starts_with("..") {
        joined
    } else {
        format!("./{joined}")
    }
}

fn is_color_key(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("color") || matches!(l.as_str(), "fill" | "stroke" | "tint" | "background")
}

struct Found {
    span: Span,
    normalized: String,
    literal: String,
    /// JSX attribute value `color="#fff"`: the replacement needs braces.
    jsx_attr: bool,
}

#[derive(Default)]
struct Finder(Vec<Found>);

impl Finder {
    fn literal(&mut self, s: &StringLiteral, jsx_attr: bool) {
        let raw = s.value.display().to_string();
        if let Some(n) = normalize(&raw) {
            self.0.push(Found {
                span: s.span,
                normalized: n,
                literal: raw,
                jsx_attr,
            });
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if key_name(&it.key).is_some_and(|k| is_color_key(&k))
            && let Expression::StringLiteral(s) = &it.value
        {
            self.literal(s, false);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(n) = &it.name
            && is_color_key(&n.name)
        {
            match &it.value {
                Some(JSXAttributeValue::StringLiteral(s)) => self.literal(s, true),
                Some(JSXAttributeValue::ExpressionContainer(c)) => {
                    if let Some(Expression::StringLiteral(s)) = c.expression.as_expression() {
                        self.literal(s, false);
                    }
                }
                _ => {}
            }
        }
        walk::walk_jsx_attribute(self, it);
    }
}

/// Local name of `export` from the tokens module, if the file already imports it.
fn imported_as(ctx: &Ctx, tokens: &ColorTokens, export: &str, file_abs: &Path) -> Option<String> {
    let want = relative_specifier(file_abs, &tokens.file);
    for stmt in &ctx.program.body {
        let Statement::ImportDeclaration(i) = stmt else {
            continue;
        };
        let spec = i.source.value.display().to_string();
        let same = spec == want
            || tokens.import_from.as_deref() == Some(spec.as_str())
            || alias_tail(&spec).is_some_and(|tail| tokens.file.with_extension("").ends_with(tail))
            || file_abs
                .parent()
                .map(|d| d.join(&spec))
                .is_some_and(|p| p.with_extension("") == tokens.file.with_extension(""));
        if !same {
            continue;
        }
        for s in i.specifiers.iter().flatten() {
            if let ImportDeclarationSpecifier::ImportSpecifier(s) = s
                && s.imported.name() == export
            {
                return Some(s.local.name.to_string());
            }
        }
    }
    None
}

/// `lib/styles` of an alias specifier (`#/lib/styles`, `@/lib/styles`, `~/lib/styles`); relative and
/// package specifiers give `None`.
fn alias_tail(spec: &str) -> Option<&str> {
    let (head, tail) = spec.split_once('/')?;
    (matches!(head, "#" | "@" | "~" | "src" | "app") && !tail.is_empty()).then_some(tail)
}

pub(crate) fn hardcoded_colors(ctx: &Ctx, out: &mut Round) {
    let Some(tokens) = ctx.options.color_tokens.as_deref() else {
        return;
    };
    let level = ctx.level("hardcodedColors", "hardcoded-colors");
    if level == Level::Off {
        return;
    }
    let file_abs = std::path::absolute(ctx.path).unwrap_or_else(|_| ctx.path.to_path_buf());
    if file_abs.with_extension("") == tokens.file.with_extension("")
        || crate::clean_rules::is_fixture_file(ctx.path)
    {
        return;
    }
    let mut finder = Finder::default();
    finder.visit_program(ctx.program);
    if finder.0.is_empty() {
        return;
    }
    let root_names: BTreeSet<String> = ctx
        .semantic
        .scoping()
        .iter_bindings_in(ctx.semantic.scoping().root_scope_id())
        .map(|s| ctx.semantic.scoping().symbol_name(s).to_owned())
        .collect();
    let mut unmatched: Vec<&Found> = Vec::new();
    let mut to_import: BTreeSet<String> = BTreeSet::new();
    let mut replaced = 0;
    let mut fixable: Vec<(&Found, &Token)> = Vec::new();
    for f in &finder.0 {
        if crate::clean::ignored_line(ctx.source, ctx.comments, f.span) {
            continue;
        }
        let Some(options) = tokens.by_value.get(&f.normalized) else {
            unmatched.push(f);
            continue;
        };
        // Several tokens with this value: the shortest expression (`colors.white` over `colors.bg.card`).
        let token = options
            .iter()
            .min_by_key(|t| (t.expr.len(), t.expr.clone()))
            .expect("non-empty");
        if level < Level::Safe {
            fixable.push((f, token));
            continue;
        }
        let local = match imported_as(ctx, tokens, &token.export, &file_abs) {
            Some(l) => l,
            None if root_names.contains(&token.export) => {
                unmatched.push(f);
                continue;
            }
            None => {
                to_import.insert(token.export.clone());
                token.export.clone()
            }
        };
        let expr = format!("{local}{}", &token.expr[token.export.len()..]);
        let replacement = if f.jsx_attr { format!("{{{expr}}}") } else { expr };
        if ctx
            .options
            .format
            .overflows(ctx.source, (f.span.start, f.span.end), &replacement)
        {
            out.notes.push(Finding::file(
                Severity::Info,
                "hardcoded-color",
                format!(
                    "{} left on line {}: `{replacement}` would make the line longer than the formatter's line width",
                    f.literal,
                    ctx.source[..f.span.start as usize].matches('\n').count() + 1
                ),
            ));
            continue;
        }
        out.edits.push((f.span, replacement));
        replaced += 1;
    }
    if !to_import.is_empty() {
        let names: Vec<&str> = to_import.iter().map(String::as_str).collect();
        let last_import = ctx.program.body.iter().rev().find_map(|s| match s {
            Statement::ImportDeclaration(i) => Some(i),
            _ => None,
        });
        // Follow the file's style: quotes and semicolons of its last import.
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
        let spec = tokens
            .import_from
            .clone()
            .unwrap_or_else(|| relative_specifier(&file_abs, &tokens.file));
        let line = format!(
            "import {{{}}} from {quote}{spec}{quote}{semi}\n",
            names.join(", ")
        );
        let at = ctx
            .program
            .body
            .iter()
            .filter(|s| matches!(s, Statement::ImportDeclaration(_)))
            .map(|s| s.span().end as usize)
            .max()
            .map(|end| {
                ctx.source[end..]
                    .find('\n')
                    .map_or(ctx.source.len(), |i| end + i + 1)
            })
            .unwrap_or_else(|| {
                ctx.program.directives.last().map_or(0, |d| {
                    let e = d.span.end as usize;
                    ctx.source[e..].find('\n').map_or(ctx.source.len(), |i| e + i + 1)
                })
            });
        out.edits.push((Span::new(at as u32, at as u32), line));
        out.added_imports.extend(to_import);
    }
    if replaced > 0 {
        out.changes.push(Finding::file(
            Severity::Info,
            "hardcoded-color",
            format!(
                "replaced {replaced} colour literal{} with theme tokens",
                if replaced == 1 { "" } else { "s" }
            ),
        ));
    }
    if let Some((f, t)) = fixable.first() {
        let more = if fixable.len() > 1 {
            format!(" and {} more", fixable.len() - 1)
        } else {
            String::new()
        };
        out.notes.push(Finding::file(
            report_severity(ctx.options, "hardcodedColors"),
            "hardcoded-color",
            format!(
                "{} colour literal{} match theme tokens: {} → {} (line {}){more}",
                fixable.len(),
                if fixable.len() == 1 { "" } else { "s" },
                f.literal,
                t.expr,
                ctx.source[..f.span.start as usize].matches('\n').count() + 1
            ),
        ));
    }
    if !unmatched.is_empty() {
        let first = unmatched[0];
        let line = ctx.source[..first.span.start as usize].matches('\n').count() + 1;
        let more = if unmatched.len() > 1 {
            format!(" and {} more", unmatched.len() - 1)
        } else {
            String::new()
        };
        out.notes.push(Finding::file(
            report_severity(ctx.options, "hardcodedColors"),
            "hardcoded-color",
            format!(
                "{} colour literal{} not in the theme: {} (line {line}){more}",
                unmatched.len(),
                if unmatched.len() == 1 { "" } else { "s" },
                first.literal
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises() {
        assert_eq!(normalize("#FFF").as_deref(), Some("#ffffff"));
        assert_eq!(normalize("#ffffffff").as_deref(), Some("#ffffff"));
        assert_eq!(normalize("#0008").as_deref(), Some("#00000088"));
        assert_eq!(
            normalize("rgba(0, 0, 0, 0.5)").as_deref(),
            Some("rgba(0,0,0,0.5)")
        );
        assert_eq!(normalize("White").as_deref(), Some("#ffffff"));
        assert_eq!(normalize("#ggg"), None);
        assert_eq!(normalize("red"), None);
    }

    #[test]
    fn tokens_and_paths() {
        let t = parse_tokens(
            Path::new("/p/src/theme/colors.ts"),
            "export const colors = { white: '#fff', gray: { 500: '#888888' }, 'brand-blue': '#00f' } as const;\nconst x = {a: '#111'};\n",
        )
        .unwrap();
        let exprs: Vec<&str> = t.by_value.values().flatten().map(|t| t.expr.as_str()).collect();
        assert_eq!(
            exprs,
            vec!["colors['brand-blue']", "colors.gray[500]", "colors.white"]
        );
        assert_eq!(
            relative_specifier(
                Path::new("/p/src/ui/Card.tsx"),
                Path::new("/p/src/theme/colors.ts")
            ),
            "../theme/colors"
        );
        assert_eq!(
            relative_specifier(Path::new("/p/src/App.tsx"), Path::new("/p/src/theme/index.ts")),
            "./theme"
        );
    }

    #[test]
    fn alias_tails() {
        assert_eq!(alias_tail("#/lib/styles"), Some("lib/styles"));
        assert_eq!(alias_tail("@/theme/colors"), Some("theme/colors"));
        assert_eq!(alias_tail("@scope/pkg"), None);
        assert_eq!(alias_tail("./colors"), None);
        assert_eq!(alias_tail("react-native"), None);
    }
}
