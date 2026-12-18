//! Clean rules other than unused imports (DESIGN §5.2).
//!
//! Fixing rules (`safe` by default): `unusedLocals`, `unusedState`, `emptyEffects`, `unusedStyles`.
//! Opt-in: `console`. Report-only: `unusedHookResults`, `unusedProps`, `lintSuppressions`,
//! `maxFileLines`, `magicTimers`, `emptyHandlers`, `hardcodedStrings`.

use std::collections::BTreeSet;

use oxc_ast::AstKind;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::SymbolId;
use oxc_span::{GetSpan, Span};

use crate::analyze::callee_path;
use crate::clean::{Ctx, Round, is_ignored, removal_edits, report_severity, text};
use crate::options::Level;
use crate::report::{Finding, Severity};

pub(crate) fn run(ctx: &Ctx, out: &mut Round) {
    let mut v = Walker {
        ctx,
        out,
        ui_strings: Vec::new(),
        translated_depth: 0,
        fixture_file: is_fixture_file(ctx.path),
        removals: Vec::new(),
        component_depth: 0,
    };
    v.visit_program(ctx.program);
    v.report_ui_strings();
    let removals = std::mem::take(&mut v.removals);
    out.edits
        .extend(removal_edits(ctx.source, ctx.comments, removals));
    unused_styles(ctx, out);
    lint_suppressions(ctx, out);
    crate::colors::hardcoded_colors(ctx, out);
}

/// Tests, mocks, stories and e2e files: literal UI strings and colours are expected there.
pub(crate) fn is_fixture_file(path: &std::path::Path) -> bool {
    let p = path.to_string_lossy();
    [
        ".test.",
        ".spec.",
        "__tests__",
        "__mocks__",
        ".stories.",
        "/e2e/",
        "__e2e__",
    ]
    .iter()
    .any(|m| p.contains(m))
}

/// Hooks whose unused result can go: they only hold state for this component.
const STATE_HOOKS: &[&str] = &[
    "useState",
    "useReducer",
    "useRef",
    "useCallback",
    "useTransition",
    "useId",
];
/// Hooks whose unused result is only reported: removing them changes re-renders or fetching.
const REPORT_HOOKS: &[&str] = &[
    "useSelector",
    "useAppSelector",
    "useQuery",
    "useInfiniteQuery",
    "useSuspenseQuery",
    "useMutation",
    "useMemo",
    "useContext",
    "useSWR",
    "useStore",
];
const EFFECT_HOOKS: &[&str] = &["useEffect", "useLayoutEffect", "useInsertionEffect"];

/// No side effects when evaluated (conservatively).
pub(crate) fn is_pure(e: &Expression) -> bool {
    match e {
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::Identifier(_)
        | Expression::ThisExpression(_)
        | Expression::ArrowFunctionExpression(_)
        | Expression::FunctionExpression(_) => true,
        Expression::TemplateLiteral(t) => t.expressions.iter().all(is_pure),
        Expression::ArrayExpression(a) => a.elements.iter().all(|el| match el {
            ArrayExpressionElement::SpreadElement(_) => false,
            ArrayExpressionElement::Elision(_) => true,
            other => other.as_expression().is_some_and(is_pure),
        }),
        Expression::ObjectExpression(o) => o.properties.iter().all(|p| match p {
            ObjectPropertyKind::ObjectProperty(p) => {
                p.key.as_expression().is_none_or(is_pure) && is_pure(&p.value)
            }
            ObjectPropertyKind::SpreadProperty(_) => false,
            // Methods, getters, setters: defined, not run.
            ObjectPropertyKind::MethodProperty(m) => m.key.as_expression().is_none_or(is_pure),
        }),
        Expression::StaticMemberExpression(m) => is_pure(&m.object),
        Expression::UnaryExpression(u) => u.operator != UnaryOperator::Delete && is_pure(&u.argument),
        Expression::BinaryExpression(b) => is_pure(&b.left) && is_pure(&b.right),
        Expression::LogicalExpression(l) => is_pure(&l.left) && is_pure(&l.right),
        Expression::ConditionalExpression(c) => {
            is_pure(&c.test) && is_pure(&c.consequent) && is_pure(&c.alternate)
        }
        Expression::ParenthesizedExpression(p) => is_pure(&p.expression),
        Expression::TSAsExpression(t) => is_pure(&t.expression),
        Expression::TSSatisfiesExpression(t) => is_pure(&t.expression),
        Expression::TSNonNullExpression(t) => is_pure(&t.expression),
        Expression::CallExpression(c) => {
            callee_path(&c.callee).is_some_and(|p| PURE_CALLS.contains(&p.as_str()))
                && c.arguments.iter().all(|a| a.as_expression().is_some_and(is_pure))
        }
        _ => false,
    }
}

const PURE_CALLS: &[&str] = &[
    "StyleSheet.create",
    "Platform.select",
    "Object.keys",
    "Object.values",
    "Object.entries",
    "Object.freeze",
    "Array.isArray",
    "Number",
    "String",
    "Boolean",
    "Math.min",
    "Math.max",
    "Math.round",
    "Math.floor",
    "Math.ceil",
    "Math.abs",
];

/// `() => {}` / `function () {}` with nothing inside (not even a comment).
fn is_empty_function(e: &Expression, comments: &[Span]) -> bool {
    let body = match e.get_inner_expression() {
        Expression::ArrowFunctionExpression(f) => match &f.body {
            ArrowFunctionBody::FunctionBody(b) => b,
            _ => return false,
        },
        Expression::FunctionExpression(f) => match &f.body {
            Some(b) => b,
            None => return false,
        },
        _ => return false,
    };
    body.statements.is_empty()
        && body.directives.is_empty()
        && !comments
            .iter()
            .any(|c| c.start >= body.span.start && c.end <= body.span.end)
}

pub(crate) fn is_handler_name(name: &str) -> bool {
    ["on", "handle"].iter().any(|p| {
        name.strip_prefix(p)
            .and_then(|r| r.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase())
    })
}

/// JSX attributes that hold text people read.
/// Elements whose text is a translation source (Lingui, react-intl, react-i18next).
const TRANSLATION_ELEMENTS: &[&str] = &[
    "Trans",
    "FormattedMessage",
    "Translation",
    "T",
    "Plural",
    "Select",
];

const TEXT_ATTRIBUTES: &[&str] = &[
    "title",
    "label",
    "placeholder",
    "accessibilityLabel",
    "accessibilityHint",
    "aria-label",
    "alt",
    "subtitle",
    "message",
    "buttonText",
];

struct Walker<'c, 's, 'a> {
    ctx: &'c Ctx<'s, 'a>,
    out: &'c mut Round,
    /// Hardcoded UI strings: (offset, text).
    ui_strings: Vec<(u32, String)>,
    /// Inside a translation element (`<Trans>`, `<FormattedMessage>`): text there is translated.
    translated_depth: u32,
    /// Tests and stories: placeholder labels and no-op handlers are expected there.
    fixture_file: bool,
    /// Whole statements to delete.
    removals: Vec<Span>,
    component_depth: u32,
}

impl Walker<'_, '_, '_> {
    fn unused(&self, sym: Option<SymbolId>) -> bool {
        sym.is_some_and(|s| {
            self.ctx
                .semantic
                .scoping()
                .get_resolved_reference_ids(s)
                .is_empty()
        })
    }

    fn ignored(&self, span: Span) -> bool {
        is_ignored(self.ctx.source, self.ctx.comments, span)
    }

    fn change(&mut self, code: &str, message: String) {
        self.out
            .changes
            .push(Finding::file(Severity::Info, code, message));
    }

    fn note(&mut self, rule: &str, code: &str, message: String) {
        let severity = report_severity(self.ctx.options, rule);
        self.out.notes.push(Finding::file(severity, code, message));
    }

    fn line(&self, offset: u32) -> usize {
        self.ctx.source[..offset as usize].matches('\n').count() + 1
    }

    fn empty_handler(&mut self, name: &str, span: Span) {
        if self.fixture_file
            || self.ignored(span)
            || self.ctx.level("emptyHandlers", "empty-handlers") == Level::Off
        {
            return;
        }
        let line = self.line(span.start);
        self.note(
            "emptyHandlers",
            "empty-handler",
            format!("line {line}: `{name}` does nothing (remove it, or say why it is empty)"),
        );
    }

    fn report_ui_strings(&mut self) {
        if self.ui_strings.is_empty() || self.ctx.level("hardcodedStrings", "hardcoded-strings") == Level::Off
        {
            return;
        }
        let (offset, first) = self.ui_strings[0].clone();
        let line = self.line(offset);
        let n = self.ui_strings.len();
        let more = if n > 1 {
            format!(" and {} more", n - 1)
        } else {
            String::new()
        };
        self.note(
            "hardcodedStrings",
            "hardcoded-string",
            format!(
                "{n} hardcoded UI string{}: \"{first}\" (line {line}){more}; move them to translations",
                if n > 1 { "s" } else { "" }
            ),
        );
    }

    fn ui_string(&mut self, offset: u32, text: &str) {
        if self.fixture_file || self.translated_depth > 0 {
            return;
        }
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // HTML entities (`&middot;`) are not words.
        let words: String = t
            .split('&')
            .enumerate()
            .map(|(i, part)| {
                if i == 0 {
                    part
                } else {
                    part.split_once(';').map_or(part, |(_, rest)| rest)
                }
            })
            .collect();
        if words.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            return;
        }
        let short: String = t.chars().take(40).collect();
        self.ui_strings.push((offset, short));
    }

    /// One statement of a statement list.
    fn statement(&mut self, stmt: &Statement, module_level: bool) {
        match stmt {
            Statement::VariableDeclaration(d) => self.variable(d, module_level),
            Statement::FunctionDeclaration(f) => self.function(f),
            Statement::ExpressionStatement(es) => self.expression_statement(es),
            Statement::DebuggerStatement(d)
                if self.ctx.level("console", "console") >= Level::Safe && !self.ignored(d.span) =>
            {
                self.removals.push(d.span);
                self.change("console", "removed `debugger`".into());
            }
            _ => {}
        }
    }

    fn variable(&mut self, d: &VariableDeclaration, module_level: bool) {
        if d.kind == VariableDeclarationKind::Var
            || d.declare
            || d.declarations.len() != 1
            || self.ignored(d.span)
        {
            return;
        }
        let decl = &d.declarations[0];
        let names: Vec<&BindingIdentifier> = decl.id.get_binding_identifiers();
        if names.is_empty() || names.iter().any(|b| b.name.starts_with('_')) {
            return;
        }
        if !names.iter().all(|b| self.unused(b.symbol_id.get())) {
            return;
        }
        let label = text(self.ctx.source, decl.id.span()).to_owned();
        let _ = module_level;
        let Some(init) = &decl.init else {
            if self.ctx.level("unusedLocals", "unused-locals") >= Level::Safe {
                self.removals.push(d.span);
                self.change("unused-local", format!("removed unused `{label}`"));
            } else if self.ctx.level("unusedLocals", "unused-locals") == Level::Report {
                self.note("unusedLocals", "unused-local", format!("unused `{label}`"));
            }
            return;
        };
        // Hook results.
        if let Expression::CallExpression(call) = init.get_inner_expression()
            && let Some(path) = callee_path(&call.callee)
        {
            let hook = path.rsplit('.').next().unwrap_or(&path).to_owned();
            if STATE_HOOKS.contains(&hook.as_str()) {
                match self.ctx.level("unusedState", "unused-state") {
                    Level::Off => {}
                    Level::Report => self.note(
                        "unusedState",
                        "unused-state",
                        format!("unused `{label}` from {hook}"),
                    ),
                    _ => {
                        self.removals.push(d.span);
                        self.change("unused-state", format!("removed unused `{label}` ({hook})"));
                    }
                }
                return;
            }
            if REPORT_HOOKS.contains(&hook.as_str()) {
                if self.ctx.level("unusedHookResults", "unused-hook-results") != Level::Off {
                    self.note(
                        "unusedHookResults",
                        "unused-hook-result",
                        format!(
                            "`{label}` from {hook} is never used (removing it changes re-renders or fetching)"
                        ),
                    );
                }
                return;
            }
        }
        let level = self.ctx.level("unusedLocals", "unused-locals");
        if level == Level::Off {
            return;
        }
        if level == Level::Report {
            self.note("unusedLocals", "unused-local", format!("unused `{label}`"));
            return;
        }
        if is_pure(init) {
            self.removals.push(d.span);
            self.change("unused-local", format!("removed unused `{label}`"));
            return;
        }
        // Keep the side effect, drop the binding: `const x = doX();` → `doX();`.
        let keeps_call = matches!(
            init.get_inner_expression(),
            Expression::CallExpression(_) | Expression::AwaitExpression(_) | Expression::NewExpression(_)
        );
        let expr_text = text(self.ctx.source, init.span());
        let starts_safely =
            !expr_text.starts_with(['(', '[', '`', '+', '-', '/', '{']) && !expr_text.starts_with("function");
        let has_comments = self
            .ctx
            .comments
            .iter()
            .any(|c| c.start > d.span.start && c.end < init.span().start);
        if keeps_call && starts_safely && !has_comments {
            let semi = if text(self.ctx.source, d.span).ends_with(';') {
                ";"
            } else {
                ""
            };
            self.out.edits.push((d.span, format!("{expr_text}{semi}")));
            self.change("unused-local", format!("removed unused `{label}`, kept its call"));
        } else {
            self.note(
                "unusedLocals",
                "unused-local",
                format!("unused `{label}` kept: its value may run code"),
            );
        }
    }

    fn function(&mut self, f: &Function) {
        let Some(id) = &f.id else { return };
        if id.name.starts_with('_')
            || f.declare
            || f.body.is_none()
            || self.ignored(f.span)
            || !self.unused(id.symbol_id.get())
        {
            return;
        }
        match self.ctx.level("unusedLocals", "unused-locals") {
            Level::Off => {}
            Level::Report => self.note(
                "unusedLocals",
                "unused-local",
                format!("unused function `{}`", id.name),
            ),
            _ => {
                self.removals.push(f.span);
                self.change("unused-local", format!("removed unused function `{}`", id.name));
            }
        }
    }

    fn expression_statement(&mut self, es: &ExpressionStatement) {
        let Expression::CallExpression(call) = &es.expression else {
            return;
        };
        let Some(path) = callee_path(&call.callee) else {
            return;
        };
        if self.ignored(es.span) {
            return;
        }
        let name = path.rsplit('.').next().unwrap_or(&path);
        // `useEffect(() => {}, [deps])`.
        if EFFECT_HOOKS.contains(&name)
            && let Some(Expression::ArrowFunctionExpression(f)) =
                call.arguments.first().and_then(|a| a.as_expression())
            && let ArrowFunctionBody::FunctionBody(body) = &f.body
            && body.statements.is_empty()
            && body.directives.is_empty()
            && !self
                .ctx
                .comments
                .iter()
                .any(|c| c.start >= body.span.start && c.end <= body.span.end)
            && call
                .arguments
                .iter()
                .skip(1)
                .all(|a| a.as_expression().is_some_and(is_pure))
        {
            match self.ctx.level("emptyEffects", "empty-effects") {
                Level::Off => {}
                Level::Report => self.note("emptyEffects", "empty-effect", format!("empty `{name}`")),
                _ => {
                    self.removals.push(es.span);
                    self.change("empty-effect", format!("removed empty `{name}`"));
                }
            }
            return;
        }
        // `console.log(…)` (opt-in).
        let methods = self
            .ctx
            .options
            .rule_strings("console", "methods")
            .unwrap_or_else(|| {
                ["log", "debug", "info", "trace", "table", "dir"]
                    .map(String::from)
                    .to_vec()
            });
        if let Some(m) = path.strip_prefix("console.")
            && methods.iter().any(|x| x == m)
        {
            match self.ctx.level("console", "console") {
                Level::Off => {}
                Level::Report => self.note("console", "console", format!("`{path}` call")),
                _ if call
                    .arguments
                    .iter()
                    .all(|a| a.as_expression().is_some_and(is_pure)) =>
                {
                    self.removals.push(es.span);
                    self.change("console", format!("removed `{path}(…)`"));
                }
                _ => self.note(
                    "console",
                    "console",
                    format!("`{path}(…)` kept: its arguments may run code"),
                ),
            }
        }
    }

    fn statements(&mut self, stmts: &[Statement], module_level: bool) {
        for s in stmts {
            if !module_level
                || !matches!(
                    s,
                    Statement::ExportDeclaration(_) | Statement::ExportDefaultDeclaration(_)
                )
            {
                self.statement(s, module_level);
            }
        }
    }

    /// Destructured props a component never uses.
    fn props(&mut self, name: &str, params: &FormalParameters) {
        if self.ctx.level("unusedProps", "unused-props") == Level::Off {
            return;
        }
        let Some(first) = params.items.first() else { return };
        let BindingPattern::ObjectPattern(obj) = &first.pattern else {
            return;
        };
        if obj.rest.is_some() {
            return;
        }
        let unused: Vec<String> = obj
            .properties
            .iter()
            .flat_map(|p| p.value.get_binding_identifiers())
            .filter(|b| !b.name.starts_with('_') && self.unused(b.symbol_id.get()))
            .map(|b| b.name.to_string())
            .collect();
        if !unused.is_empty() {
            self.note(
                "unusedProps",
                "unused-prop",
                format!("{name}: props `{}` are never used", unused.join("`, `")),
            );
        }
    }
}

fn is_component_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
}

impl<'a> Visit<'a> for Walker<'_, '_, '_> {
    fn visit_program(&mut self, it: &Program<'a>) {
        self.statements(&it.body, true);
        walk::walk_program(self, it);
    }

    fn visit_function_body(&mut self, it: &FunctionBody<'a>) {
        self.statements(&it.statements, false);
        walk::walk_function_body(self, it);
    }

    fn visit_block_statement(&mut self, it: &BlockStatement<'a>) {
        self.statements(&it.body, false);
        walk::walk_block_statement(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: oxc_syntax::scope::ScopeFlags) {
        if let Some(id) = &it.id
            && is_component_name(&id.name)
        {
            self.props(&id.name, &it.params);
        }
        self.component_depth += 1;
        walk::walk_function(self, it, flags);
        self.component_depth -= 1;
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        // `setTimeout(fn, 3000)`.
        if let Some(path) = callee_path(&call.callee) {
            let name = path.rsplit('.').next().unwrap_or(&path);
            if matches!(name, "setTimeout" | "setInterval")
                && let Some(Expression::NumericLiteral(n)) =
                    call.arguments.get(1).and_then(|a| a.as_expression())
                && n.value >= 100.0
                && self.ctx.level("magicTimers", "magic-timers") != Level::Off
            {
                self.note(
                    "magicTimers",
                    "magic-timer",
                    format!(
                        "`{name}` uses a bare {} ms: name it (e.g. `const REFRESH_MS = {}`)",
                        n.value, n.value
                    ),
                );
            }
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        let name = match &it.name {
            JSXAttributeName::Identifier(i) => i.name.to_string(),
            JSXAttributeName::NamespacedName(n) => format!("{}:{}", n.namespace.name, n.name.name),
        };
        match &it.value {
            Some(JSXAttributeValue::ExpressionContainer(c)) => {
                if is_handler_name(&name)
                    && let Some(e) = c.expression.as_expression()
                    && is_empty_function(e, self.ctx.comments)
                {
                    self.empty_handler(&name, it.span);
                }
                if TEXT_ATTRIBUTES.contains(&name.as_str())
                    && let Some(Expression::StringLiteral(sl)) = c.expression.as_expression()
                {
                    self.ui_string(sl.span.start, &sl.value.display().to_string());
                }
            }
            Some(JSXAttributeValue::StringLiteral(sl)) if TEXT_ATTRIBUTES.contains(&name.as_str()) => {
                self.ui_string(sl.span.start, &sl.value.display().to_string());
            }
            _ => {}
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
        let name = text(self.ctx.source, it.opening_element.name.span());
        let translated = TRANSLATION_ELEMENTS.contains(&name.rsplit('.').next().unwrap_or(name));
        self.translated_depth += u32::from(translated);
        walk::walk_jsx_element(self, it);
        self.translated_depth -= u32::from(translated);
    }

    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
        let raw = text(self.ctx.source, it.span);
        if !raw.trim().is_empty() {
            let lead = (raw.len() - raw.trim_start().len()) as u32;
            self.ui_string(it.span.start + lead, raw);
        }
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        // `const onPress = () => {}` / `useCallback(() => {}, [])`.
        if let Some(name) = it.id.get_identifier_name()
            && is_handler_name(&name)
            && let Some(init) = &it.init
        {
            let empty = is_empty_function(init, self.ctx.comments)
                || matches!(init.get_inner_expression(), Expression::CallExpression(c)
                    if callee_path(&c.callee).is_some_and(|p| p.ends_with("useCallback"))
                        && c.arguments.first().and_then(|a| a.as_expression()).is_some_and(|e| is_empty_function(e, self.ctx.comments)));
            if empty {
                self.empty_handler(name.as_ref(), it.span);
            }
        }
        if let Some(name) = it.id.get_identifier_name()
            && is_component_name(&name)
            && let Some(Expression::ArrowFunctionExpression(f)) =
                it.init.as_ref().map(|e| e.get_inner_expression())
        {
            self.props(name.as_ref(), &f.params);
        }
        walk::walk_variable_declarator(self, it);
    }
}

/// `const styles = StyleSheet.create({…})` keys nothing reads.
fn unused_styles(ctx: &Ctx, out: &mut Round) {
    let level = ctx.level("unusedStyles", "unused-styles");
    if level == Level::Off {
        return;
    }
    let scoping = ctx.semantic.scoping();
    let nodes = ctx.semantic.nodes();
    for stmt in &ctx.program.body {
        let Statement::VariableDeclaration(d) = stmt else {
            continue;
        };
        if d.declarations.len() != 1 || is_ignored(ctx.source, ctx.comments, d.span) {
            continue;
        }
        let decl = &d.declarations[0];
        let BindingPattern::BindingIdentifier(id) = &decl.id else {
            continue;
        };
        let Some(Expression::CallExpression(call)) = decl.init.as_ref().map(|e| e.get_inner_expression())
        else {
            continue;
        };
        if callee_path(&call.callee).as_deref() != Some("StyleSheet.create") || call.arguments.len() != 1 {
            continue;
        }
        let Some(Expression::ObjectExpression(obj)) = call.arguments[0]
            .as_expression()
            .map(|e| e.get_inner_expression())
        else {
            continue;
        };
        let Some(sym) = id.symbol_id.get() else { continue };
        // Every use must be `styles.key`; anything else (passed on, `styles[x]`, spread) → skip.
        let mut used = BTreeSet::new();
        let mut dynamic = false;
        for &r in scoping.get_resolved_reference_ids(sym) {
            let node = scoping.get_reference(r).node_id();
            match nodes.parent_kind(node) {
                AstKind::StaticMemberExpression(m) if matches!(&m.object, Expression::Identifier(i) if i.name == id.name) =>
                {
                    used.insert(m.property.name.to_string());
                }
                _ => dynamic = true,
            }
        }
        if dynamic {
            continue;
        }
        let mut removals = Vec::new();
        let mut names = Vec::new();
        let mut plain = true;
        for p in &obj.properties {
            let ObjectPropertyKind::ObjectProperty(p) = p else {
                plain = false;
                break;
            };
            if ctx.source[..p.key.span().start as usize]
                .trim_end()
                .ends_with('[')
            {
                plain = false;
                break;
            }
            let key = text(ctx.source, p.key.span())
                .trim_matches(['\'', '"'])
                .to_owned();
            if !used.contains(&key) {
                names.push(key);
                removals.push(p.span);
            }
        }
        if !plain {
            continue;
        }
        if names.is_empty() {
            continue;
        }
        if level == Level::Report {
            out.notes.push(Finding::file(
                report_severity(ctx.options, "unusedStyles"),
                "unused-style",
                format!("unused styles `{}` in `{}`", names.join("`, `"), id.name),
            ));
            continue;
        }
        match property_removals(ctx.source, ctx.comments, &removals) {
            Some(edits) => {
                out.edits.extend(edits);
                out.changes.push(Finding::file(
                    Severity::Info,
                    "unused-style",
                    format!(
                        "removed unused styles `{}` from `{}`",
                        names.join("`, `"),
                        id.name
                    ),
                ));
            }
            None => out.notes.push(Finding::file(
                Severity::Info,
                "unused-style",
                format!(
                    "unused styles `{}` in `{}` kept: not one per line",
                    names.join("`, `"),
                    id.name
                ),
            )),
        }
    }
}

/// Delete object properties that each sit on their own lines (`key: {…},`), with comments directly
/// above them. `None` when a property shares a line with something else.
fn property_removals(source: &str, comments: &[Span], props: &[Span]) -> Option<Vec<(Span, String)>> {
    let mut edits = Vec::new();
    for p in props {
        let line_start = source[..p.start as usize].rfind('\n').map_or(0, |i| i + 1);
        if !source[line_start..p.start as usize].trim().is_empty() {
            return None;
        }
        let rest = &source[p.end as usize..];
        let line_end = rest.find('\n').map_or(source.len(), |i| p.end as usize + i);
        let after = source[p.end as usize..line_end].trim();
        if !(after.is_empty() || after == ",") {
            return None;
        }
        // Comments directly above go too.
        let mut start = line_start;
        for c in comments.iter().rev().filter(|c| (c.end as usize) <= line_start) {
            let gap = &source[c.end as usize..start];
            let c_line = source[..c.start as usize].rfind('\n').map_or(0, |i| i + 1);
            if gap.trim().is_empty()
                && !gap.contains("\n\n")
                && source[c_line..c.start as usize].trim().is_empty()
            {
                start = c_line;
            } else {
                break;
            }
        }
        let end = (line_end + 1).min(source.len());
        edits.push((Span::new(start as u32, end as u32), String::new()));
    }
    Some(edits)
}

/// `eslint-disable…` without `-- reason`, `@ts-ignore` / `@ts-expect-error` without a description.
fn lint_suppressions(ctx: &Ctx, out: &mut Round) {
    if ctx.level("lintSuppressions", "lint-suppressions") == Level::Off {
        return;
    }
    for (c, t) in ctx.comments.iter().zip(&ctx.comment_text) {
        let body = t
            .trim_start_matches("//")
            .trim_start_matches("/*")
            .trim_end_matches("*/")
            .trim();
        let bare = if body.starts_with("eslint-disable") {
            !body.contains("--")
        } else if let Some(rest) = body
            .strip_prefix("@ts-ignore")
            .or_else(|| body.strip_prefix("@ts-expect-error"))
        {
            rest.trim().trim_start_matches([':', '-']).trim().is_empty()
        } else {
            false
        };
        if bare {
            let line = ctx.source[..c.start as usize].matches('\n').count() + 1;
            out.notes.push(Finding::file(
                report_severity(ctx.options, "lintSuppressions"),
                "lint-suppression",
                format!(
                    "line {line}: `{}` has no reason",
                    body.split_whitespace().next().unwrap_or(body)
                ),
            ));
        }
    }
}
