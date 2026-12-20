//! The function-component / custom-hook organiser (DESIGN §5.1, safety model §7).
//!
//! Pipeline per file: gate + parse once → find components and hooks → per body:
//! chunks (statement + its comments) → segments between barriers → stable topological sort
//! over eager edges with priority `(section rank, original index)` → span edits → re-parse
//! and verify the result. If anything is unexpected, the file is left unchanged.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan, Span};

use crate::analyze::{Placement, StmtInfo, analyze_statement};
use crate::layout::{HoistReason, Node, Sorted, apply_edits, build_chunks, leading_comments, rebuild, text};
use crate::options::{OnUnsafeMove, Options};
use crate::parse::{ParseOutcome, parse_check, source_type_for};
use crate::report::{Finding, Severity};

/// Result of organising one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organised {
    /// New file text, or `None` when nothing changes.
    pub output: Option<String>,
    pub findings: Vec<Finding>,
}

impl Organised {
    pub(crate) fn unchanged(findings: Vec<Finding>) -> Self {
        Organised {
            output: None,
            findings,
        }
    }
}

/// A component or hook whose body may be organised.
pub(crate) struct Target<'b, 'a> {
    pub(crate) name: String,
    pub(crate) body: &'b FunctionBody<'a>,
    /// Props parameter name, or the rest element of a destructured props parameter.
    pub(crate) props_names: Vec<String>,
    /// Span of the top-level statement that holds it (for `curator-ignore`).
    pub(crate) holder: Span,
}

/// Organise one file. Never panics on user input; never returns code that does not parse.
pub fn organise(path: &Path, source: &str, options: &Options) -> Organised {
    if crate::eol::crlf_only(source) {
        let mut o = organise_lf(path, &crate::eol::to_lf(source), options);
        o.output = o.output.map(|t| crate::eol::to_crlf(&t)).filter(|t| t != source);
        return o;
    }
    organise_lf(path, source, options)
}

fn organise_lf(path: &Path, source: &str, options: &Options) -> Organised {
    if let Some(sfc) = crate::sfc::sfc_kind(path) {
        return crate::sfc::organise_sfc(path, source, options, sfc);
    }
    #[cfg(feature = "native-packs")]
    if let Some(lang) = crate::native::native_kind(path) {
        return crate::native::organise_native(source, options, lang);
    }
    match parse_check(path, source) {
        ParseOutcome::Ok { .. } => {}
        ParseOutcome::UnsupportedExtension => return Organised::unchanged(vec![]),
        ParseOutcome::SkippedFlow => {
            return Organised::unchanged(vec![Finding::file(Severity::Info, "flow", "skipped (Flow)")]);
        }
        ParseOutcome::ParseErrors { errors, .. } => {
            let msg = errors.first().map_or("parse error".into(), |e| e.message.clone());
            return Organised::unchanged(vec![Finding::file(
                Severity::Error,
                "parse-error",
                format!("parse error, file left unchanged: {msg}"),
            )]);
        }
    }
    let source_type = source_type_for(path).expect("gated above");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    let semantic = SemanticBuilder::new().build(&program).semantic;
    let scoping = semantic.scoping();

    if comments
        .iter()
        .any(|c| text(source, *c).contains("curator-ignore-file"))
    {
        return Organised::unchanged(vec![]);
    }

    let mut findings = Vec::new();
    let mut edits: Vec<(Span, String)> = Vec::new();
    for target in find_targets(&program) {
        if leading_comments(source, &comments, target.holder.start, None)
            .any(|c| is_ignore_comment(text(source, c)))
        {
            continue;
        }
        let plan = plan_body(source, &comments, scoping, &target, options);
        findings.extend(plan.findings);
        edits.extend(plan.edits);
    }
    if options.imports.enabled {
        edits.extend(crate::imports::plan_imports(source, &comments, &program, options));
    }
    let mut output = None;
    if !edits.is_empty() {
        let text = apply_edits(source, edits);
        if let Err(why) = verify(path, source, &text) {
            findings.push(Finding::file(
                Severity::Error,
                "verify-failed",
                format!("internal check failed, file left unchanged: {why}"),
            ));
            return Organised::unchanged(findings);
        }
        output = Some(text);
    }
    // Pass 2: class component members; pass 3: top-level layout. Each on the result of the
    // previous pass, because their edits would overlap.
    drop(semantic);
    {
        let current = output.as_deref().unwrap_or(source);
        let (moved, class_findings) = class_pass(path, current, options);
        findings.extend(class_findings);
        if moved.is_some() {
            output = moved;
        }
    }
    if options.module.enabled {
        // Level 0: top-level statements; 1, 2, …: statements of `describe` blocks at that depth.
        for level in 0..=MAX_DESCRIBE_DEPTH {
            let current = output.as_deref().unwrap_or(source);
            let (moved, module_findings, kind) = module_pass(path, current, options, level);
            findings.extend(module_findings);
            if moved.is_some() {
                output = moved;
            }
            if kind != crate::module::FileKind::Test {
                break;
            }
        }
    }
    Organised { output, findings }
}

const MAX_DESCRIBE_DEPTH: usize = 4;

/// Top-level layout (`module`), verified on its own.
fn module_pass(
    path: &Path,
    source: &str,
    options: &Options,
    level: usize,
) -> (Option<String>, Vec<Finding>, crate::module::FileKind) {
    let source_type = source_type_for(path).expect("gated above");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    let semantic = SemanticBuilder::new().build(&program).semantic;
    let main_spans: BTreeSet<u32> = find_targets(&program).iter().map(|t| t.holder.start).collect();
    let (kind, plan) = crate::module::plan_module(
        path,
        source,
        &program,
        semantic.scoping(),
        &comments,
        &main_spans,
        options,
        level,
    );
    let mut findings = plan.findings;
    if plan.edits.is_empty() {
        return (None, findings, kind);
    }
    let output = apply_edits(source, plan.edits);
    if let Err(why) = check_reorder(path, source, &output) {
        findings.push(Finding::file(
            Severity::Error,
            "verify-failed",
            format!("internal check failed, top-level layout left unchanged: {why}"),
        ));
        return (None, findings, kind);
    }
    (Some(output), findings, kind)
}

/// Class component members, verified on their own.
fn class_pass(path: &Path, source: &str, options: &Options) -> (Option<String>, Vec<Finding>) {
    let source_type = source_type_for(path).expect("gated above");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    let (edits, mut findings) = crate::classes::plan_classes(source, &comments, &program, options);
    if edits.is_empty() {
        return (None, findings);
    }
    let output = apply_edits(source, edits);
    if let Err(why) = check_reorder(path, source, &output) {
        findings.push(Finding::file(
            Severity::Error,
            "verify-failed",
            format!("internal check failed, class members left unchanged: {why}"),
        ));
        return (None, findings);
    }
    (Some(output), findings)
}

/// A pure reorder: the output parses, has the same lines, and the same component bodies and imports.
fn check_reorder(path: &Path, before: &str, after: &str) -> Result<(), String> {
    match parse_check(path, after) {
        ParseOutcome::Ok { .. } => {}
        other => return Err(format!("output does not parse: {other:?}")),
    }
    if crate::module::line_fingerprint(before) != crate::module::line_fingerprint(after) {
        return Err("lines differ after reordering".into());
    }
    if body_fingerprint(path, before)? != body_fingerprint(path, after)? {
        return Err("component bodies changed while reordering".into());
    }
    if import_fingerprint_of(path, before)? != import_fingerprint_of(path, after)? {
        return Err("imports changed while reordering".into());
    }
    Ok(())
}

fn is_ignore_comment(comment: &str) -> bool {
    comment.contains("curator-ignore") && !comment.contains("curator-ignore-file")
}

// ---------------------------------------------------------------------------------------------
// Targets

pub(crate) fn find_targets<'b, 'a>(program: &'b Program<'a>) -> Vec<Target<'b, 'a>> {
    let mut out = Vec::new();
    for stmt in &program.body {
        let holder = stmt.span();
        match stmt {
            Statement::FunctionDeclaration(f) => consider_function(&mut out, None, f, holder),
            Statement::VariableDeclaration(v) => consider_variables(&mut out, v, holder),
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::FunctionDeclaration(f) => consider_function(&mut out, None, f, holder),
                Declaration::VariableDeclaration(v) => consider_variables(&mut out, v, holder),
                _ => {}
            },
            Statement::ExportDefaultDeclaration(e) => match &e.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                    consider_function(&mut out, None, f, holder)
                }
                other => {
                    if let Some(expr) = other.as_expression() {
                        consider_expression(&mut out, None, expr, holder, 0);
                    }
                }
            },
            _ => {}
        }
    }
    out
}

fn consider_variables<'b, 'a>(out: &mut Vec<Target<'b, 'a>>, v: &'b VariableDeclaration<'a>, holder: Span) {
    for d in &v.declarations {
        if let (Some(name), Some(init)) = (d.id.get_identifier_name(), &d.init) {
            consider_expression(out, Some(name.as_str().to_owned()), init, holder, 0);
        }
    }
}

fn consider_expression<'b, 'a>(
    out: &mut Vec<Target<'b, 'a>>,
    name: Option<String>,
    expr: &'b Expression<'a>,
    holder: Span,
    depth: u8,
) {
    match expr.get_inner_expression() {
        Expression::ArrowFunctionExpression(arrow) => {
            if let ArrowFunctionBody::FunctionBody(body) = &arrow.body {
                consider_body(out, name, body, &arrow.params, holder);
            }
        }
        Expression::FunctionExpression(f) => {
            let name = name.or_else(|| f.id.as_ref().map(|i| i.name.as_str().to_owned()));
            if let Some(body) = &f.body {
                consider_body(out, name, body, &f.params, holder);
            }
        }
        // Wrappers: `memo(…)`, `forwardRef(…)`, `observer(…)`, `withX(…)`, `memo(forwardRef(…))`.
        Expression::CallExpression(call) if depth < 3 => {
            for arg in &call.arguments {
                if let Some(e) = arg.as_expression()
                    && matches!(
                        e.get_inner_expression(),
                        Expression::ArrowFunctionExpression(_)
                            | Expression::FunctionExpression(_)
                            | Expression::CallExpression(_)
                    )
                {
                    consider_expression(out, name.clone(), e, holder, depth + 1);
                    break;
                }
            }
        }
        _ => {}
    }
}

fn consider_function<'b, 'a>(
    out: &mut Vec<Target<'b, 'a>>,
    name: Option<String>,
    f: &'b Function<'a>,
    holder: Span,
) {
    let name = name.or_else(|| f.id.as_ref().map(|i| i.name.as_str().to_owned()));
    if let Some(body) = &f.body {
        consider_body(out, name, body, &f.params, holder);
    }
}

fn consider_body<'b, 'a>(
    out: &mut Vec<Target<'b, 'a>>,
    name: Option<String>,
    body: &'b FunctionBody<'a>,
    params: &'b FormalParameters<'a>,
    holder: Span,
) {
    let is_hook = name.as_deref().is_some_and(crate::sections::is_hook_name);
    let is_component = !is_hook
        && name
            .as_deref()
            .is_none_or(|n| n.starts_with(|c: char| c.is_ascii_uppercase()))
        && contains_jsx(body);
    if !is_hook && !is_component {
        return;
    }
    let props_names: Vec<String> = match params.items.first().map(|p| &p.pattern) {
        Some(BindingPattern::BindingIdentifier(id)) => vec![id.name.as_str().to_owned()],
        Some(BindingPattern::ObjectPattern(obj)) => obj
            .rest
            .iter()
            .filter_map(|r| r.argument.get_identifier_name())
            .map(|n| n.as_str().to_owned())
            .collect(),
        _ => vec![],
    };
    out.push(Target {
        name: name.unwrap_or_else(|| "default".into()),
        body,
        props_names,
        holder,
    });
}

fn contains_jsx(body: &FunctionBody) -> bool {
    #[derive(Default)]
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
    let mut f = Finder::default();
    f.visit_function_body(body);
    f.0
}

// ---------------------------------------------------------------------------------------------
// Chunks: a statement with its leading comments and same-line trailing comments (§7.7) are in
// `layout`.

// ---------------------------------------------------------------------------------------------
// Planning

struct Plan {
    edits: Vec<(Span, String)>,
    findings: Vec<Finding>,
}

fn plan_body(source: &str, comments: &[Span], scoping: &Scoping, target: &Target, options: &Options) -> Plan {
    let mut plan = Plan {
        edits: vec![],
        findings: vec![],
    };
    let stmts = &target.body.statements;
    if stmts.len() < 2 {
        return plan;
    }
    let chunks = body_chunks(source, comments, target.body);
    let infos: Vec<StmtInfo> = stmts
        .iter()
        .zip(&chunks)
        .map(|(stmt, chunk)| {
            let ignored = leading_comments(source, comments, chunk.stmt.start, Some(chunk.start))
                .any(|c| is_ignore_comment(text(source, c)));
            let mut info = analyze_statement(stmt, source, scoping, &target.props_names, options);
            if ignored {
                info.placement = Placement::Barrier;
            }
            info
        })
        .collect();

    // Names declared by function-like statements → that statement (for promotion, §7.2).
    let mut function_of: BTreeMap<SymbolId, usize> = BTreeMap::new();
    for (i, info) in infos.iter().enumerate() {
        if info.function_like {
            for n in &info.declared {
                function_of.insert(*n, i);
            }
        }
    }
    let effective_eager: Vec<BTreeSet<SymbolId>> = (0..infos.len())
        .map(|i| promote(&infos, &function_of, i))
        .collect();

    let mut new_orders: Vec<(Vec<usize>, Vec<usize>)> = Vec::new(); // (segment, new order)
    let mut segment: Vec<usize> = Vec::new();
    let flush =
        |segment: &mut Vec<usize>, plan: &mut Plan, new_orders: &mut Vec<(Vec<usize>, Vec<usize>)>| {
            if segment.len() >= 2 {
                match sort_body(segment, &infos, &effective_eager, options) {
                    Ok(sorted) => {
                        if !sorted.hoisted.is_empty() {
                            report_hoists(plan, target, &infos, &sorted, options);
                        }
                        if sorted.order != *segment {
                            new_orders.push((segment.clone(), sorted.order));
                        }
                    }
                    Err(cycle) => plan.findings.push(Finding::component(
                        &target.name,
                        Severity::Warning,
                        "cycle",
                        format!("left unchanged: statements depend on each other in a cycle ({cycle})"),
                    )),
                }
            }
            segment.clear();
        };
    for (i, info) in infos.iter().enumerate() {
        match info.placement {
            Placement::Item(_) => segment.push(i),
            Placement::Barrier => flush(&mut segment, &mut plan, &mut new_orders),
        }
    }
    flush(&mut segment, &mut plan, &mut new_orders);

    let blocked = plan.findings.iter().any(|f| f.code == "cycle")
        || (options.on_unsafe_move != OnUnsafeMove::Hoist
            && plan.findings.iter().any(|f| f.code == "unsafe-move"));
    if blocked {
        return plan;
    }
    for (segment, order) in new_orders {
        let (span, mut text) = rebuild(source, &chunks, &segment, &order, &|i| {
            infos[i].section().map_or(usize::MAX, |s| options.rank(s))
        });
        // The final `return` is the render section: like every other section, it gets one blank
        // line above it when the statements before it were reordered (DESIGN §16 decision 2).
        let last = *segment.last().expect("segment");
        if last + 2 == stmts.len()
            && matches!(stmts[last + 1], Statement::ReturnStatement(_))
            && source[chunks[last].end as usize..chunks[last + 1].start as usize]
                .matches('\n')
                .count()
                == 1
        {
            text.push('\n');
        }
        plan.edits.push((span, text));
    }
    plan
}

/// Eager references of statement `i`, plus the lazy references of every function it uses
/// eagerly (transitively).
fn promote(infos: &[StmtInfo], function_of: &BTreeMap<SymbolId, usize>, i: usize) -> BTreeSet<SymbolId> {
    let mut result = infos[i].eager.clone();
    let mut seen_fns = BTreeSet::new();
    let mut work: Vec<SymbolId> = result.iter().copied().collect();
    while let Some(symbol) = work.pop() {
        if let Some(&f) = function_of.get(&symbol)
            && f != i
            && seen_fns.insert(f)
        {
            for n in infos[f].lazy.iter().chain(infos[f].eager.iter()) {
                if result.insert(*n) {
                    work.push(*n);
                }
            }
        }
    }
    result
}

fn body_chunks(source: &str, comments: &[Span], body: &FunctionBody) -> Vec<crate::layout::Chunk> {
    let mut first_from = body.span.start + 1; // after `{`
    if let Some(d) = body.directives.last() {
        first_from = first_from.max(d.span.end);
    }
    build_chunks(
        source,
        comments,
        &body.statements,
        first_from,
        body.span.end.saturating_sub(1),
    )
}

/// Sort one segment of a body; positions in the result are statement indices.
fn sort_body(
    segment: &[usize],
    infos: &[StmtInfo],
    eager: &[BTreeSet<SymbolId>],
    options: &Options,
) -> Result<Sorted, String> {
    let nodes: Vec<Node> = segment
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let info = &infos[i];
            Node {
                key: (options.rank(info.section().expect("items only")), k, 0),
                declared: &info.declared,
                eager: &eager[i],
                hoisted_function: info.hoisted_function,
                chains: u32::from(info.registers_effects) | (u32::from(info.render_side_effects) << 1),
                label: &info.label,
            }
        })
        .collect();
    let sorted = crate::layout::sort(&nodes, &[])?;
    Ok(Sorted {
        order: sorted.order.iter().map(|&k| segment[k]).collect(),
        hoisted: sorted
            .hoisted
            .iter()
            .map(|&(a, b, r)| (segment[a], segment[b], r))
            .collect(),
    })
}

fn report_hoists(plan: &mut Plan, target: &Target, infos: &[StmtInfo], sorted: &Sorted, options: &Options) {
    for &(h, needed_by, reason) in &sorted.hoisted {
        let (hi, ni) = (&infos[h], &infos[needed_by]);
        let (hs, ns) = (hi.section().unwrap().name(), ni.section().unwrap().name());
        let why = match reason {
            HoistReason::Dependency => "which needs it first",
            HoistReason::Order => "to keep effects and render-time calls in their original order",
        };
        let what = format!("`{}` ({hs}) kept above `{}` ({ns}), {why}", hi.label, ni.label);
        let finding = match options.on_unsafe_move {
            OnUnsafeMove::Hoist => Finding::component(&target.name, Severity::Info, "hoist", what),
            OnUnsafeMove::Skip => Finding::component(
                &target.name,
                Severity::Warning,
                "unsafe-move",
                format!("left unchanged: {what}"),
            ),
            OnUnsafeMove::Error => Finding::component(
                &target.name,
                Severity::Error,
                "unsafe-move",
                format!("left unchanged: {what}"),
            ),
        };
        plan.findings.push(finding);
    }
}

// ---------------------------------------------------------------------------------------------
// Edits

// ---------------------------------------------------------------------------------------------
// Verification (§7.9): the output parses, and every organised body holds the same statements
// (with their comments) as before, only reordered.

/// Statement chunk texts per target body, each list sorted.
pub fn body_fingerprint(path: &Path, source: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let st = source_type_for(path).ok_or("unsupported extension")?;
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, st).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    let mut bodies: Vec<(String, Vec<String>)> = find_targets(&program)
        .iter()
        .map(|t| {
            let mut texts: Vec<String> = body_chunks(source, &comments, t.body)
                .iter()
                .map(|c| source[c.start as usize..c.end as usize].to_owned())
                .collect();
            texts.sort();
            (t.name.clone(), texts)
        })
        .collect();
    // The top-level pass may move whole components (an `ErrorBoundary` after the default export):
    // compare them as a set, not by position.
    bodies.sort();
    Ok(bodies)
}

/// Import bindings and side-effect import order of a file (see `imports::import_fingerprint`).
pub fn import_fingerprint_of(path: &Path, source: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let st = source_type_for(path).ok_or("unsupported extension")?;
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, st).parse().program;
    Ok(crate::imports::import_fingerprint(source, &program))
}

fn verify(path: &Path, before: &str, after: &str) -> Result<(), String> {
    match parse_check(path, after) {
        ParseOutcome::Ok { .. } => {}
        other => return Err(format!("output does not parse: {other:?}")),
    }
    let (a, b) = (body_fingerprint(path, before)?, body_fingerprint(path, after)?);
    if a != b {
        return Err("statements differ after reordering".into());
    }
    if import_fingerprint_of(path, before)? != import_fingerprint_of(path, after)? {
        return Err("imports bind different names after grouping".into());
    }
    Ok(())
}
