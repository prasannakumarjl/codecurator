//! Class component members (DESIGN §5.1 "Class component"):
//! statics → constructor / state → lifecycle (React call order) → handlers → `render*` → `render()`.
//!
//! Angular classes (`@Component`, `@Directive`, `@Injectable`, `@Pipe`): statics → `inject()` → inputs →
//! outputs → queries → state → accessors → constructor → lifecycle (Angular call order) → `@HostListener`s →
//! public methods → private / protected methods. Field initialisers that only create (`input()`, `signal()`,
//! `computed()`, `inject()`, literals) may move among fields; other initialisers keep their order.
//!
//! Safety: methods are all defined when the class is created, so their order never matters. Instance
//! fields run in order on construction and static fields / blocks in order at class creation, so each
//! of those keeps its relative order, except fields holding a function, which run nothing. A field that
//! mentions another member (`this.x`) keeps its order with it. Classes with computed keys, decorators,
//! overload signatures or duplicate member names are left alone.

use std::collections::{BTreeMap, BTreeSet};

use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use crate::layout::{HoistReason, Node, Spacing, build_chunks_for, rebuild_with, text};
use crate::options::{OnUnsafeMove, Options};
use crate::report::{Finding, Severity};

/// React lifecycle methods in call order.
const LIFECYCLE: &[&str] = &[
    "getDerivedStateFromProps",
    "UNSAFE_componentWillMount",
    "componentWillMount",
    "componentDidMount",
    "UNSAFE_componentWillReceiveProps",
    "componentWillReceiveProps",
    "shouldComponentUpdate",
    "UNSAFE_componentWillUpdate",
    "componentWillUpdate",
    "getSnapshotBeforeUpdate",
    "componentDidUpdate",
    "componentWillUnmount",
    "getDerivedStateFromError",
    "componentDidCatch",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Statics,
    State,
    Lifecycle,
    Handlers,
    RenderHelpers,
    Render,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Statics => "statics",
            Group::State => "state",
            Group::Lifecycle => "lifecycle",
            Group::Handlers => "handlers",
            Group::RenderHelpers => "render helpers",
            Group::Render => "render",
        }
    }
}

const CHAIN_FIELDS: u32 = 1;
const CHAIN_STATIC: u32 = 1 << 1;

/// Angular lifecycle hooks in call order.
const NG_LIFECYCLE: &[&str] = &[
    "ngOnChanges",
    "ngOnInit",
    "ngDoCheck",
    "ngAfterContentInit",
    "ngAfterContentChecked",
    "ngAfterViewInit",
    "ngAfterViewChecked",
    "ngOnDestroy",
];

const NG_CLASS_DECORATORS: &[&str] = &["Component", "Directive", "Injectable", "Pipe"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NgGroup {
    Statics,
    Inject,
    Inputs,
    Outputs,
    Queries,
    State,
    Accessors,
    Constructor,
    Lifecycle,
    HostListeners,
    Public,
    Private,
}

impl NgGroup {
    fn name(self) -> &'static str {
        match self {
            NgGroup::Statics => "statics",
            NgGroup::Inject => "injected",
            NgGroup::Inputs => "inputs",
            NgGroup::Outputs => "outputs",
            NgGroup::Queries => "queries",
            NgGroup::State => "state",
            NgGroup::Accessors => "accessors",
            NgGroup::Constructor => "constructor",
            NgGroup::Lifecycle => "lifecycle",
            NgGroup::HostListeners => "host listeners",
            NgGroup::Public => "public methods",
            NgGroup::Private => "private methods",
        }
    }
}

struct Member {
    rank: usize,
    group_name: &'static str,
    /// Position in the lifecycle list, for lifecycle methods.
    sub: usize,
    name: String,
    chains: u32,
    /// Runs code at construction / class creation (a field with a non-function value).
    runs: bool,
    /// Parts of the value that run later (callbacks of `computed`, `effect` …): mentions there are lazy.
    lazy: Vec<Span>,
}

fn is_component_class(c: &Class) -> bool {
    c.heritage
        .as_ref()
        .and_then(|h| crate::analyze::callee_path(&h.expression))
        .is_some_and(|p| {
            matches!(
                p.as_str(),
                "Component" | "PureComponent" | "React.Component" | "React.PureComponent"
            )
        })
}

fn is_function_value(v: Option<&Expression>) -> bool {
    v.is_some_and(|e| {
        matches!(
            e.get_inner_expression(),
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
        )
    })
}

fn is_render_helper(name: &str) -> bool {
    name.strip_prefix("render")
        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_uppercase() || c == '_'))
}

/// `[expr]` keys run when the class is created.
fn computed(source: &str, key: &PropertyKey) -> bool {
    source[..key.span().start as usize].trim_end().ends_with('[')
}

fn classify(source: &str, el: &ClassElement) -> Option<Member> {
    let member = |group: Group, name: &str, chains, runs| Member {
        rank: group as usize,
        group_name: group.name(),
        sub: 0,
        name: name.to_owned(),
        chains,
        runs,
        lazy: Vec::new(),
    };
    match el {
        ClassElement::MethodDefinition(m) => {
            if computed(source, &m.key) || !m.decorators.is_empty() || m.value.body.is_none() {
                return None;
            }
            let name = text(source, m.key.span());
            if m.kind == MethodDefinitionKind::Constructor {
                return Some(member(Group::State, "constructor", 0, false));
            }
            if let Some(i) = LIFECYCLE.iter().position(|l| *l == name) {
                return Some(Member {
                    lazy: Vec::new(),
                    sub: i,
                    ..member(Group::Lifecycle, name, 0, false)
                });
            }
            let group = if m.r#static {
                Group::Statics
            } else if name == "render" {
                Group::Render
            } else if is_render_helper(name) {
                Group::RenderHelpers
            } else {
                Group::Handlers
            };
            Some(member(group, name, 0, false))
        }
        ClassElement::PropertyDefinition(p) => {
            if computed(source, &p.key) || !p.decorators.is_empty() {
                return None;
            }
            let name = text(source, p.key.span());
            let is_fn = is_function_value(p.value.as_ref());
            let runs = p.value.is_some() && !is_fn;
            let chains = match (runs, p.r#static) {
                (false, _) => 0,
                (true, true) => CHAIN_STATIC,
                (true, false) => CHAIN_FIELDS,
            };
            let group = if p.r#static {
                Group::Statics
            } else if is_fn && is_render_helper(name) {
                Group::RenderHelpers
            } else if is_fn {
                Group::Handlers
            } else {
                Group::State
            };
            Some(member(group, name, chains, runs))
        }
        ClassElement::AccessorProperty(a) => {
            if computed(source, &a.key) || !a.decorators.is_empty() {
                return None;
            }
            let name = text(source, a.key.span());
            let chains = if a.r#static { CHAIN_STATIC } else { CHAIN_FIELDS };
            let group = if a.r#static { Group::Statics } else { Group::State };
            Some(member(group, name, chains, true))
        }
        ClassElement::StaticBlock(_) => Some(member(Group::Statics, "static {}", CHAIN_STATIC, true)),
        ClassElement::TSIndexSignature(_) => Some(member(Group::State, "[index]", 0, false)),
    }
}

fn decorator_name(d: &Decorator) -> Option<String> {
    let e = match &d.expression {
        Expression::CallExpression(c) => &c.callee,
        e => e,
    };
    match e {
        Expression::Identifier(i) => Some(i.name.to_string()),
        Expression::StaticMemberExpression(m) => Some(m.property.name.to_string()),
        _ => None,
    }
}

fn is_angular_class(c: &Class) -> bool {
    !c.decorators.is_empty()
        && c.decorators
            .iter()
            .all(|d| decorator_name(d).is_some_and(|n| NG_CLASS_DECORATORS.contains(&n.as_str())))
}

/// `input`, `input.required`, `signal` … → `input`, `input`, `signal`.
fn factory_name(v: Option<&Expression>) -> Option<String> {
    let Expression::CallExpression(c) = v?.get_inner_expression() else {
        return match v?.get_inner_expression() {
            Expression::NewExpression(n) => {
                crate::analyze::callee_path(&n.callee).map(|p| format!("new {p}"))
            }
            _ => None,
        };
    };
    match c.callee.get_inner_expression() {
        Expression::Identifier(i) => Some(i.name.to_string()),
        Expression::StaticMemberExpression(m) => match &m.object {
            Expression::Identifier(o) => Some(o.name.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// A literal (or array / object of literals): creating it runs nothing.
fn is_literal(e: &Expression) -> bool {
    match e.get_inner_expression() {
        Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::BigIntLiteral(_) => true,
        Expression::TemplateLiteral(t) => t.expressions.is_empty(),
        Expression::Identifier(i) => i.name == "undefined",
        Expression::UnaryExpression(u) => is_literal(&u.argument),
        Expression::ArrayExpression(a) => a
            .elements
            .iter()
            .all(|e| e.as_expression().is_some_and(is_literal)),
        Expression::ObjectExpression(o) => o.properties.iter().all(|p| match p {
            ObjectPropertyKind::ObjectProperty(p) => !p.key.is_expression() && is_literal(&p.value),
            _ => false,
        }),
        _ => false,
    }
}

const NG_PURE_FACTORIES: &[&str] = &[
    "inject",
    "input",
    "model",
    "output",
    "signal",
    "computed",
    "linkedSignal",
    "viewChild",
    "viewChildren",
    "contentChild",
    "contentChildren",
    "new EventEmitter",
    "new Subject",
    "new BehaviorSubject",
];

/// Angular factories that only store their callbacks: none runs while the class is constructed.
const NG_LAZY_CALLBACKS: &[&str] = &[
    "computed",
    "effect",
    "linkedSignal",
    "resource",
    "rxResource",
    "afterRender",
    "afterNextRender",
];

fn lazy_callbacks(v: Option<&Expression>, factory: Option<&str>) -> Vec<Span> {
    let (Some(Expression::CallExpression(c)), Some(f)) = (v.map(|v| v.get_inner_expression()), factory)
    else {
        return Vec::new();
    };
    if !NG_LAZY_CALLBACKS.contains(&f) {
        return Vec::new();
    }
    c.arguments
        .iter()
        .filter_map(|a| a.as_expression())
        .filter(|e| {
            matches!(
                e,
                Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
            )
        })
        .map(GetSpan::span)
        .collect()
}

fn is_private(accessibility: Option<TSAccessibility>, key: &PropertyKey) -> bool {
    matches!(
        accessibility,
        Some(TSAccessibility::Private | TSAccessibility::Protected)
    ) || matches!(key, PropertyKey::PrivateIdentifier(_))
}

fn classify_angular(source: &str, el: &ClassElement) -> Option<Member> {
    let member = |group: NgGroup, sub: usize, name: &str, chains: u32, runs: bool| Member {
        rank: group as usize,
        group_name: group.name(),
        sub,
        name: name.to_owned(),
        chains,
        runs,
        lazy: Vec::new(),
    };
    match el {
        ClassElement::MethodDefinition(m) => {
            if computed(source, &m.key) || m.value.body.is_none() {
                return None;
            }
            let decorators: Vec<String> = m.decorators.iter().filter_map(decorator_name).collect();
            let accessor = matches!(m.kind, MethodDefinitionKind::Get | MethodDefinitionKind::Set);
            let decorator = match decorators.as_slice() {
                _ if decorators.len() != m.decorators.len() => return None,
                [] => None,
                [d] if d == "HostListener" && !accessor => Some(NgGroup::HostListeners),
                [d] if d == "Input" && accessor => Some(NgGroup::Inputs),
                [d] if d == "HostBinding" && accessor => Some(NgGroup::State),
                _ => return None,
            };
            let name = text(source, m.key.span());
            if m.kind == MethodDefinitionKind::Constructor {
                return Some(member(NgGroup::Constructor, 0, "constructor", 0, false));
            }
            let group = if let Some(g) = decorator {
                g
            } else if m.r#static {
                NgGroup::Statics
            } else if accessor {
                NgGroup::Accessors
            } else if let Some(i) = NG_LIFECYCLE.iter().position(|l| *l == name) {
                return Some(member(NgGroup::Lifecycle, i, name, 0, false));
            } else if is_private(m.accessibility, &m.key) {
                NgGroup::Private
            } else {
                NgGroup::Public
            };
            Some(member(group, 0, name, 0, false))
        }
        ClassElement::PropertyDefinition(p) => {
            if computed(source, &p.key) {
                return None;
            }
            let name = text(source, p.key.span());
            let decorators: Vec<String> = p.decorators.iter().filter_map(decorator_name).collect();
            if decorators.len() != p.decorators.len() || decorators.len() > 1 {
                return None;
            }
            let is_fn = is_function_value(p.value.as_ref());
            let factory = factory_name(p.value.as_ref());
            let pure = p.value.as_ref().is_none_or(is_literal)
                || factory.as_deref().is_some_and(|f| NG_PURE_FACTORIES.contains(&f));
            let runs = p.value.is_some() && !is_fn;
            let chains = match (runs && !pure, p.r#static) {
                (false, _) => 0,
                (true, true) => CHAIN_STATIC,
                (true, false) => CHAIN_FIELDS,
            };
            let group = match decorators.first().map(String::as_str) {
                Some("Input") => NgGroup::Inputs,
                Some("Output") => NgGroup::Outputs,
                Some("ViewChild" | "ViewChildren" | "ContentChild" | "ContentChildren") => NgGroup::Queries,
                Some("HostBinding") => NgGroup::State,
                Some(_) => return None,
                None if p.r#static => NgGroup::Statics,
                None if is_fn => {
                    if is_private(p.accessibility, &p.key) {
                        NgGroup::Private
                    } else {
                        NgGroup::Public
                    }
                }
                None => match factory.as_deref() {
                    Some("inject") => NgGroup::Inject,
                    Some("input" | "model") => NgGroup::Inputs,
                    Some("output" | "outputFromObservable" | "new EventEmitter") => NgGroup::Outputs,
                    Some("viewChild" | "viewChildren" | "contentChild" | "contentChildren") => {
                        NgGroup::Queries
                    }
                    _ => NgGroup::State,
                },
            };
            let mut m = member(group, 0, name, chains, runs);
            m.lazy = lazy_callbacks(p.value.as_ref(), factory.as_deref());
            Some(m)
        }
        ClassElement::AccessorProperty(a) => {
            if computed(source, &a.key) || !a.decorators.is_empty() {
                return None;
            }
            let chains = if a.r#static { CHAIN_STATIC } else { CHAIN_FIELDS };
            Some(member(
                NgGroup::State,
                0,
                text(source, a.key.span()),
                chains,
                true,
            ))
        }
        ClassElement::StaticBlock(_) => Some(member(NgGroup::Statics, 0, "static {}", CHAIN_STATIC, true)),
        ClassElement::TSIndexSignature(_) => Some(member(NgGroup::State, 0, "[index]", 0, false)),
    }
}

/// Edits ordering the members of every class component declared at the top level of `program`.
pub(crate) fn plan_classes(
    source: &str,
    comments: &[Span],
    program: &Program,
    options: &Options,
) -> (Vec<(Span, String)>, Vec<Finding>) {
    let mut edits = Vec::new();
    let mut findings = Vec::new();
    for stmt in &program.body {
        let class = match stmt {
            Statement::ClassDeclaration(c) => c,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::ClassDeclaration(c) => c,
                _ => continue,
            },
            Statement::ExportDefaultDeclaration(e) => match &e.declaration {
                ExportDefaultDeclarationKind::ClassDeclaration(c) => c,
                _ => continue,
            },
            _ => continue,
        };
        let angular = is_angular_class(class);
        if !angular && (!is_component_class(class) || !class.decorators.is_empty()) {
            continue;
        }
        let ignored = crate::layout::leading_comments(source, comments, stmt.span().start, None).any(|c| {
            let t = text(source, c);
            t.contains("curator-ignore") && !t.contains("curator-ignore-file")
        });
        if ignored {
            continue;
        }
        let name = class
            .id
            .as_ref()
            .map_or("class".to_owned(), |i| i.name.to_string());
        if let Some((edit, mut f)) = plan_class(source, comments, class, &name, options, angular) {
            findings.append(&mut f);
            if let Some(e) = edit {
                edits.push(e);
            }
        }
    }
    (edits, findings)
}

/// An edit for the class body (if it changes) and findings.
type ClassPlan = (Option<(Span, String)>, Vec<Finding>);

fn plan_class(
    source: &str,
    comments: &[Span],
    class: &Class,
    name: &str,
    options: &Options,
    angular: bool,
) -> Option<ClassPlan> {
    let elements = &class.body.body;
    if elements.len() < 2 {
        return None;
    }
    let members: Vec<Member> = elements
        .iter()
        .map(|e| {
            if angular {
                classify_angular(source, e)
            } else {
                classify(source, e)
            }
        })
        .collect::<Option<_>>()?;
    // Getters and setters share a name; anything else defined twice: the last one wins, so keep order.
    let mut seen = BTreeSet::new();
    for (e, m) in elements.iter().zip(&members) {
        let accessor = matches!(e, ClassElement::MethodDefinition(md) if matches!(md.kind, MethodDefinitionKind::Get | MethodDefinitionKind::Set));
        let is_static = match e {
            ClassElement::MethodDefinition(md) => md.r#static,
            ClassElement::PropertyDefinition(p) => p.r#static,
            _ => false,
        };
        if !accessor
            && !seen.insert((m.name.clone(), is_static))
            && m.name != "static {}"
            && m.name != "[index]"
        {
            return None;
        }
    }

    let spans: Vec<Span> = elements.iter().map(GetSpan::span).collect();
    let chunks = build_chunks_for(
        source,
        comments,
        &spans,
        class.body.span.start + 1,
        class.body.span.end.saturating_sub(1),
    );
    // A field whose value mentions another member (`this.x`, `Foo.x`) keeps its order with it.
    let mut extra = Vec::new();
    for (i, mi) in members.iter().enumerate() {
        if !mi.runs {
            continue;
        }
        let base = spans[i].start;
        let value = text(source, spans[i]);
        let lazy = |p: usize| {
            let at = base + p as u32;
            mi.lazy.iter().any(|s| s.start <= at && at < s.end)
        };
        for (j, mj) in members.iter().enumerate() {
            if i == j || mj.name.is_empty() {
                continue;
            }
            let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '#';
            let mentions = value.match_indices(mj.name.as_str()).any(|(p, _)| {
                !lazy(p)
                    && value[..p].ends_with('.')
                    && !value[p + mj.name.len()..].chars().next().is_some_and(is_word)
            });
            if mentions {
                extra.push(if j < i { (j, i) } else { (i, j) });
            }
        }
    }

    let empty = BTreeSet::new();
    let nodes: Vec<Node> = members
        .iter()
        .enumerate()
        .map(|(k, m)| Node {
            key: (m.rank, m.sub, k),
            declared: &empty,
            eager: &empty,
            hoisted_function: true,
            chains: m.chains,
            label: &m.name,
        })
        .collect();
    let sorted = crate::layout::sort(&nodes, &extra).ok()?;
    let mut findings = Vec::new();
    let mut blocked = false;
    for &(h, needed, reason) in &sorted.hoisted {
        let why = match reason {
            HoistReason::Dependency => "which uses it",
            HoistReason::Order => "because fields run in order",
        };
        let what = format!(
            "`{}` ({}) kept above `{}` ({}), {why}",
            members[h].name, members[h].group_name, members[needed].name, members[needed].group_name
        );
        findings.push(match options.on_unsafe_move {
            OnUnsafeMove::Hoist => Finding::component(name, Severity::Info, "hoist", what),
            OnUnsafeMove::Skip => {
                blocked = true;
                Finding::component(
                    name,
                    Severity::Warning,
                    "unsafe-move",
                    format!("left unchanged: {what}"),
                )
            }
            OnUnsafeMove::Error => {
                blocked = true;
                Finding::component(
                    name,
                    Severity::Error,
                    "unsafe-move",
                    format!("left unchanged: {what}"),
                )
            }
        });
    }
    let all: Vec<usize> = (0..members.len()).collect();
    if blocked || sorted.order == all {
        return Some((None, findings));
    }
    let groups: BTreeMap<usize, usize> = members.iter().enumerate().map(|(k, m)| (k, m.rank)).collect();
    let edit = rebuild_with(
        source,
        &chunks,
        &all,
        &sorted.order,
        &|i| groups[&i],
        Spacing::Blocks,
    );
    Some((Some(edit), findings))
}
