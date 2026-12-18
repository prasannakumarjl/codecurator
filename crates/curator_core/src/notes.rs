//! Notes, TODOs and graveyard (DESIGN §5.3): `curator notes extract`.
//!
//! Comments are sorted into:
//! - history (mentions a ticket, reads as a record): moved to `notes/<path>.notes.md`;
//! - TODO / FIXME / HACK / XXX: moved to `todos/<path>.todos.md`;
//! - commented-out code: moved to `graveyard/<path>.graveyard.md`;
//! - everything else stays: warnings ("must", "never", "don't", …), JSDoc, directives, file headers,
//!   ordinary explanations. Comments that ask to be kept ("keep", "temporarily", "do not delete")
//!   are reported, never moved.
//!
//! Entries are anchored to symbols (`OrderList.onPress`), never line numbers.

use std::collections::BTreeMap;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};
use regex::Regex;

use crate::options::NotesOptions;
use crate::parse::{ParseOutcome, parse_check, source_type_for};
use crate::report::{Finding, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryKind {
    Note,
    Todo,
    Graveyard,
}

/// Commit a comment line came from (from `git blame`), if known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    pub hash: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: EntryKind,
    /// Symbol path, e.g. `OrderList.onPress`; `(file)` when outside any symbol.
    pub symbol: String,
    /// Ticket id, for notes.
    pub ticket: Option<String>,
    /// Comment text without comment markers (code for the graveyard).
    pub text: String,
    pub origin: Origin,
}

#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub output: Option<String>,
    pub entries: Vec<Entry>,
    pub findings: Vec<Finding>,
}

/// One comment, or a run of `//` comments on consecutive lines with the same indentation.
#[derive(Debug, Clone)]
struct Group {
    spans: Vec<Span>,
    /// Text without markers, lines joined with `\n`.
    body: String,
    /// `/** … */`.
    jsdoc: bool,
    /// Shares its first line with code.
    trailing: bool,
}

fn strip_markers(raw: &str) -> (String, bool) {
    if let Some(rest) = raw.strip_prefix("//") {
        return (
            rest.strip_prefix(' ').unwrap_or(rest).trim_end().to_owned(),
            false,
        );
    }
    let jsdoc = raw.starts_with("/**");
    let inner = raw
        .trim_start_matches("/*")
        .trim_start_matches('*')
        .trim_end_matches("*/");
    let lines: Vec<String> = inner
        .lines()
        .map(|l| {
            let l = l.trim_end();
            // ` * text` lines lose the star; other lines keep their indentation (code).
            match l.trim_start().strip_prefix('*') {
                Some(r) => r.strip_prefix(' ').unwrap_or(r).to_owned(),
                None => l.to_owned(),
            }
        })
        .collect();
    let joined = lines.join("\n");
    (
        joined.trim_end().trim_start_matches(['\n', '\r']).to_owned(),
        jsdoc,
    )
}

/// Remove the indentation all non-blank lines share.
fn dedent(text: &str) -> String {
    let indent = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.get(indent..).unwrap_or(l.trim_start()))
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn line_start(source: &str, at: usize) -> usize {
    source[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn groups(source: &str, comments: &[Span]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for &c in comments {
        let raw = &source[c.start as usize..c.end as usize];
        let ls = line_start(source, c.start as usize);
        let trailing = !source[ls..c.start as usize].trim().is_empty();
        let (body, jsdoc) = strip_markers(raw);
        let is_line = raw.starts_with("//");
        if let Some(last) = out.last_mut()
            && is_line
            && !trailing
            && !last.trailing
            && !last.jsdoc
            && source[last.spans.last().unwrap().start as usize..].starts_with("//")
        {
            let prev = *last.spans.last().unwrap();
            let between = &source[prev.end as usize..c.start as usize];
            let prev_indent = prev.start as usize - line_start(source, prev.start as usize);
            let indent = c.start as usize - ls;
            if between.trim().is_empty() && between.matches('\n').count() == 1 && prev_indent == indent {
                last.spans.push(c);
                last.body.push('\n');
                last.body.push_str(&body);
                continue;
            }
        }
        out.push(Group {
            spans: vec![c],
            body,
            jsdoc,
            trailing,
        });
    }
    out
}

const DIRECTIVES: &[&str] = &[
    "eslint",
    "@ts-",
    "prettier-ignore",
    "curator-",
    "istanbul",
    "c8 ",
    "webpack",
    "@flow",
    "@format",
    "@jsx",
    "@refresh",
    "biome-ignore",
    "global ",
    "#region",
    "#endregion",
    "@license",
    "@preserve",
];

const WARNING_WORDS: &[&str] = &[
    "must",
    "don't",
    "dont",
    "do not",
    "never",
    "required",
    "requires",
    "otherwise",
    "before",
    "after",
    "careful",
    "warning",
    "important",
    "always",
    "only",
];

const KEEP_WORDS: &[&str] = &[
    "uncomment",
    "keep",
    "temporarily",
    "temporary",
    "do not delete",
    "don't delete",
    "dont delete",
];

fn has_word(text: &str, word: &str) -> bool {
    let lower = text.to_lowercase();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    lower.match_indices(word).any(|(i, _)| {
        !lower[..i].chars().next_back().is_some_and(is_word)
            && !lower[i + word.len()..].chars().next().is_some_and(is_word)
    })
}

/// The ticket a comment starts with (`ABC-12: …`, `[ABC-12] …`, `(ABC-12) …`). A ticket cited
/// later in an explanation does not make the comment a history note.
fn leading_ticket<'t>(ticket: &Regex, body: &'t str) -> Option<&'t str> {
    let t = body.trim_start().trim_start_matches(['[', '(']);
    // `ABC-12: …`, `ABC-12 - …`, `ABC-12 https://…`; not `PG-13 equivalent`.
    let m = ticket.find(t).filter(|m| m.start() == 0)?;
    let rest = &t[m.end()..];
    let after = rest.trim_start_matches([' ', '\t']);
    let labelled = rest.is_empty()
        || rest.starts_with([':', ']', ')', ',', '\n'])
        || after.starts_with(['-', '—', '\n'])
        || after.starts_with("http");
    labelled.then(|| m.as_str())
}

fn todo_tag(body: &str) -> Option<&'static str> {
    let first = body.trim_start();
    ["TODO", "FIXME", "HACK", "XXX"].into_iter().find(|t| {
        first.starts_with(t)
            && !first[t.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// The text parses as statements and looks like code, not prose.
fn is_code(body: &str, source_type: SourceType) -> bool {
    let t = body.trim();
    if t.is_empty() || !t.contains(['(', ';', '=', '{', '<']) {
        return false;
    }
    // Prose with a parenthesis still has spaces between plain words: require code-ish endings.
    let code_like_lines = t
        .lines()
        .filter(|l| {
            let l = l.trim();
            l.ends_with([';', '{', '}', ')', ',', '(', '>', ']']) || l.starts_with(['}', '<', ')'])
        })
        .count();
    if code_like_lines * 2 < t.lines().count() {
        return false;
    }
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, t, source_type).parse();
    ret.diagnostics.is_empty() && !ret.program.body.is_empty()
}

// ---------------------------------------------------------------------------------------------
// Anchors

#[derive(Default)]
struct Symbols {
    /// (span, name) of named things, in source order (outer before inner).
    named: Vec<(Span, String)>,
}

impl<'a> Visit<'a> for Symbols {
    fn visit_function(&mut self, it: &Function<'a>, flags: oxc_syntax::scope::ScopeFlags) {
        if let Some(id) = &it.id {
            self.named.push((it.span, id.name.to_string()));
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        if let Some(id) = &it.id {
            self.named.push((it.span, id.name.to_string()));
        }
        walk::walk_class(self, it);
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        // `const [busy, setBusy] = …` → `busy`.
        if let Some(first) = it.id.get_binding_identifiers().first() {
            self.named.push((it.span, first.name.to_string()));
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if let Some(name) = it.key.name() {
            self.named.push((it.span, name.display().to_string()));
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        if let Some(name) = it.key.name() {
            self.named.push((it.span, name.display().to_string()));
        }
        walk::walk_property_definition(self, it);
    }
}

impl Symbols {
    /// Names of everything containing `at`, outermost first, deduplicated (`const X = function X`).
    fn path_at(&self, at: u32) -> Vec<String> {
        let mut path: Vec<String> = Vec::new();
        for (span, name) in &self.named {
            if span.start <= at && at < span.end && path.last() != Some(name) {
                path.push(name.clone());
            }
        }
        path
    }

    /// The anchor of a comment: what contains it, plus the declaration directly below it.
    fn anchor(&self, source: &str, comment_end: u32) -> String {
        let mut path = self.path_at(comment_end);
        let next = self
            .named
            .iter()
            .filter(|(s, _)| {
                s.start >= comment_end && source[comment_end as usize..s.start as usize].trim().len() < 40
            })
            .min_by_key(|(s, _)| s.start);
        if let Some((s, name)) = next
            && !source[comment_end as usize..s.start as usize].contains("\n\n")
            && path.last() != Some(name)
        {
            path.push(name.clone());
        }
        if path.is_empty() {
            "(file)".into()
        } else {
            path.join(".")
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Extraction

/// Sort the comments of one file. `blame(line)` gives the commit of a 1-based line, if known.
pub fn extract(
    path: &Path,
    source: &str,
    options: &NotesOptions,
    blame: &dyn Fn(usize) -> Option<Origin>,
) -> Extracted {
    extract_kinds(
        path,
        source,
        options,
        blame,
        &[EntryKind::Note, EntryKind::Todo, EntryKind::Graveyard],
    )
}

/// [`extract`], moving only comments of the given kinds (the after-edit hook moves only ticket notes).
pub fn extract_kinds(
    path: &Path,
    source: &str,
    options: &NotesOptions,
    blame: &dyn Fn(usize) -> Option<Origin>,
    kinds: &[EntryKind],
) -> Extracted {
    let mut result = Extracted::default();
    if !options.enabled || !matches!(parse_check(path, source), ParseOutcome::Ok { .. }) {
        return result;
    }
    let Ok(ticket) = Regex::new(&options.ticket_pattern) else {
        return result;
    };
    let source_type = source_type_for(path).expect("gated above");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let comments: Vec<Span> = program.comments.iter().map(|c| c.span).collect();
    if comments
        .iter()
        .any(|c| source[c.start as usize..c.end as usize].contains("curator-ignore-file"))
    {
        return result;
    }
    let mut symbols = Symbols::default();
    symbols.visit_program(&program);
    let first_code = program
        .body
        .first()
        .map_or(source.len() as u32, |s| s.span().start);

    let mut removals: Vec<Span> = Vec::new();
    for g in groups(source, &comments) {
        let start = g.spans[0].start;
        let end = g.spans.last().unwrap().end;
        let body = dedent(&g.body);
        let body = body.as_str();
        // File headers (comments before the first statement), JSDoc and tool directives always stay.
        if end <= first_code {
            continue;
        }
        if g.jsdoc || body.is_empty() || DIRECTIVES.iter().any(|d| body.contains(d)) {
            continue;
        }
        let line = source[..start as usize].matches('\n').count() + 1;
        let symbol = symbols.anchor(source, end);
        let wants_keeping = KEEP_WORDS.iter().any(|w| has_word(body, w));
        let warning = WARNING_WORDS.iter().any(|w| has_word(body, w));

        let kind = if let Some(tag) = todo_tag(body) {
            // A bare `TODO` says nothing away from its line: leave it.
            let rest = body.trim_start()[tag.len()..].trim_matches(|c: char| c.is_whitespace() || c == ':');
            (!rest.is_empty()).then_some(EntryKind::Todo)
        } else if is_code(body, source_type) {
            Some(EntryKind::Graveyard)
        } else if leading_ticket(&ticket, body).is_some() && !warning {
            Some(EntryKind::Note)
        } else {
            None
        };
        let kind = kind.filter(|k| kinds.contains(k));
        let Some(kind) = kind else {
            if leading_ticket(&ticket, body).is_some() && warning {
                result.findings.push(Finding::file(
                    Severity::Info,
                    "note-kept",
                    format!("line {line} ({symbol}): reads as a warning, kept in the code"),
                ));
            }
            continue;
        };
        if wants_keeping {
            result.findings.push(Finding::file(
                Severity::Info,
                "note-kept",
                format!("line {line} ({symbol}): asks to be kept, left in the code"),
            ));
            continue;
        }
        if g.trailing && kind == EntryKind::Graveyard {
            continue;
        }
        result.entries.push(Entry {
            kind,
            symbol,
            ticket: leading_ticket(&ticket, body)
                .or_else(|| ticket.find(body).map(|m| m.as_str()))
                .map(str::to_owned),
            text: body.to_owned(),
            origin: blame(line).unwrap_or_default(),
        });
        removals.extend(g.spans.iter().copied());
    }
    if removals.is_empty() {
        return result;
    }
    let output = remove_comments(source, &removals);
    if let Err(why) = verify(path, source, &output, &removals) {
        result.entries.clear();
        result.findings.push(Finding::file(
            Severity::Error,
            "verify-failed",
            format!("internal check failed, comments left in place: {why}"),
        ));
        return result;
    }
    result.output = Some(output);
    result
}

/// Delete comments: a comment alone on its line takes the line; a trailing one takes the spaces
/// before it.
fn remove_comments(source: &str, spans: &[Span]) -> String {
    let mut ranges: Vec<(usize, usize)> = spans
        .iter()
        .map(|c| {
            let (s, e) = (c.start as usize, c.end as usize);
            let ls = line_start(source, s);
            let le = source[e..].find('\n').map_or(source.len(), |i| e + i);
            if source[ls..s].trim().is_empty() && source[e..le].trim().is_empty() {
                (ls, (le + 1).min(source.len()))
            } else {
                let mut s2 = s;
                while s2 > ls && matches!(source.as_bytes()[s2 - 1], b' ' | b'\t') {
                    s2 -= 1;
                }
                (s2, e)
            }
        })
        .collect();
    ranges.sort();
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for (s, e) in ranges {
        if s < at {
            continue;
        }
        out.push_str(&source[at..s]);
        at = e;
    }
    out.push_str(&source[at..]);
    // Never leave three newlines in a row where there were none.
    if !source.contains("\n\n\n") {
        while out.contains("\n\n\n") {
            out = out.replace("\n\n\n", "\n\n");
        }
    }
    out
}

/// The output parses and differs from the input only in the removed comments (and blank lines).
fn verify(path: &Path, before: &str, after: &str, removed: &[Span]) -> Result<(), String> {
    if !matches!(parse_check(path, after), ParseOutcome::Ok { .. }) {
        return Err("output does not parse".into());
    }
    let mut stripped = String::new();
    let mut at = 0;
    let mut sorted = removed.to_vec();
    sorted.sort_by_key(|s| s.start);
    for s in sorted {
        stripped.push_str(&before[at..s.start as usize]);
        at = s.end as usize;
    }
    stripped.push_str(&before[at..]);
    let squash = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    if squash(&stripped) != squash(after) {
        return Err("code changed while moving comments".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Sidecars

/// Sidecar file for a source file: `<root>/notes/src/menu/CategoryList.notes.md`.
pub fn sidecar_path(root: &Path, rel: &Path, kind: EntryKind) -> std::path::PathBuf {
    let (dir, ext) = match kind {
        EntryKind::Note => ("notes", "notes"),
        EntryKind::Todo => ("todos", "todos"),
        EntryKind::Graveyard => ("graveyard", "graveyard"),
    };
    let stem = rel.with_extension("");
    root.join(dir).join(format!("{}.{ext}.md", stem.display()))
}

fn entry_lines(e: &Entry, lang: &str) -> String {
    let date = if e.origin.date.is_empty() {
        "—"
    } else {
        &e.origin.date
    };
    let hash = if e.origin.hash.is_empty() {
        "—"
    } else {
        &e.origin.hash
    };
    match e.kind {
        EntryKind::Graveyard => format!("### {date} · {hash}\n\n```{lang}\n{}\n```\n", e.text),
        _ => {
            let tag = todo_tag(&e.text);
            let first = match (tag, e.ticket.as_deref()) {
                (Some(t), Some(ticket)) => format!("{t} {ticket}"),
                (Some(t), None) => t.to_owned(),
                (None, Some(ticket)) => ticket.to_owned(),
                (None, None) if e.kind == EntryKind::Todo => "TODO".to_owned(),
                (None, None) => "note".to_owned(),
            };
            // Drop the label from the text when it leads it: `TODO(ABC-1): x` → `x`.
            let mut text = e.text.trim_start();
            if let Some(t) = tag {
                text = text[t.len()..].trim_start();
                if let Some(rest) = text.strip_prefix('(').and_then(|r| r.split_once(')')) {
                    text = rest.1.trim_start();
                }
            }
            if let Some(ticket) = e.ticket.as_deref() {
                text = text.strip_prefix(ticket).unwrap_or(text).trim_start();
            }
            let text = text
                .trim_start_matches([':', '-', '—'])
                .trim_start()
                .replace('\n', " ");
            format!("- {first} · {date} · {hash} — {text}\n")
        }
    }
}

/// Merge entries into a sidecar's Markdown: one `## symbol` section each, entries appended once.
pub fn merge_sidecar(existing: &str, title: &str, entries: &[&Entry], lang: &str) -> String {
    let mut sections: BTreeMap<String, String> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for line in existing.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            current = Some(name.trim().to_owned());
            if !order.contains(&name.trim().to_owned()) {
                order.push(name.trim().to_owned());
            }
            continue;
        }
        if let Some(c) = &current {
            let s = sections.entry(c.clone()).or_default();
            s.push_str(line);
            s.push('\n');
        }
    }
    let before = sections.clone();
    for e in entries {
        let block = entry_lines(e, lang);
        let known = before.get(&e.symbol).is_some_and(|b| b.contains(block.trim()));
        let s = sections.entry(e.symbol.clone()).or_default();
        if !known {
            if !s.is_empty() && !s.ends_with("\n\n") && e.kind == EntryKind::Graveyard {
                s.push('\n');
            }
            s.push_str(&block);
        }
        if !order.contains(&e.symbol) {
            order.push(e.symbol.clone());
        }
    }
    let mut out = format!("# {title}\n");
    for name in order {
        let body = sections.get(&name).map(|s| s.trim()).unwrap_or("");
        out.push_str(&format!("\n## {name}\n\n{body}\n"));
    }
    out
}

/// `## symbol` sections of a sidecar that match `symbol` (itself, its parents and its children).
pub fn select_sections(text: &str, symbol: Option<&str>) -> String {
    let mut out = String::new();
    let mut keep = false;
    for line in text.lines() {
        if line.starts_with("# ") {
            continue;
        }
        if let Some(name) = line.strip_prefix("## ") {
            let name = name.trim();
            keep = match symbol {
                None => true,
                Some(s) => {
                    name == s
                        || name.starts_with(&format!("{s}."))
                        || s.starts_with(&format!("{name}."))
                        || name == "(file)"
                }
            };
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

/// Everything recorded for a file, or one symbol of it: notes, TODOs and removed code, as Markdown.
pub fn why(notes_root: &Path, rel: &Path, symbol: Option<&str>) -> String {
    let mut out = String::new();
    for (kind, title) in [
        (EntryKind::Note, "Notes"),
        (EntryKind::Todo, "TODOs"),
        (EntryKind::Graveyard, "Removed code"),
    ] {
        let Ok(text) = std::fs::read_to_string(sidecar_path(notes_root, rel, kind)) else {
            continue;
        };
        let sections = select_sections(&text, symbol);
        if !sections.is_empty() {
            out.push_str(&format!("# {title}\n\n{sections}\n\n"));
        }
    }
    if out.is_empty() {
        return format!(
            "No notes, TODOs or removed code recorded for {}{}.",
            rel.display(),
            symbol.map(|s| format!(" {s}")).unwrap_or_default()
        );
    }
    out.trim_end().to_owned()
}

/// One removed code block of a graveyard sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buried {
    pub symbol: String,
    /// `2026-01-05 · 0cc6f23`.
    pub origin: String,
    pub code: String,
    /// Byte range of the block (heading to closing fence) in the sidecar.
    pub range: (usize, usize),
}

/// Graveyard blocks of `symbol` (and its children), in file order.
pub fn buried(text: &str, symbol: &str) -> Vec<Buried> {
    let mut out = Vec::new();
    let mut section = String::new();
    let mut at = 0;
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let start = at;
        at += line.len();
        if let Some(name) = line.strip_prefix("## ") {
            section = name.trim().to_owned();
            continue;
        }
        let Some(origin) = line.strip_prefix("### ") else {
            continue;
        };
        // Heading, blank line, fence, code, fence.
        let mut code = String::new();
        let mut in_code = false;
        let mut end = at;
        while let Some(l) = lines.peek() {
            if l.starts_with("## ") || (l.starts_with("### ") && !in_code) {
                break;
            }
            let l = lines.next().unwrap();
            at += l.len();
            end = at;
            if l.starts_with("```") {
                if in_code {
                    break;
                }
                in_code = true;
                continue;
            }
            if in_code {
                code.push_str(l);
            }
        }
        if section == symbol || section.starts_with(&format!("{symbol}.")) {
            out.push(Buried {
                symbol: section.clone(),
                origin: origin.trim().to_owned(),
                code: code.trim_end().to_owned(),
                range: (start, end),
            });
        }
    }
    out
}

/// The sidecar without one block; a `## symbol` heading left with nothing under it goes too.
pub fn unbury(text: &str, block: &Buried) -> String {
    let mut out = format!("{}{}", &text[..block.range.0], &text[block.range.1..]);
    loop {
        let lines: Vec<&str> = out.lines().collect();
        let mut drop = None;
        for (i, l) in lines.iter().enumerate() {
            if l.starts_with("## ") {
                let next = lines[i + 1..].iter().find(|x| !x.trim().is_empty());
                if next.is_none_or(|x| x.starts_with("## ")) {
                    drop = Some(i);
                    break;
                }
            }
        }
        let Some(i) = drop else { break };
        let mut kept: Vec<&str> = lines[..i].to_vec();
        kept.extend(lines[i + 1..].iter().skip_while(|x| x.trim().is_empty()));
        out = kept.join("\n") + "\n";
    }
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out
}

/// A note or TODO written by hand (`curator notes add`).
pub fn manual_entry(kind: EntryKind, symbol: &str, text: &str, options: &NotesOptions, date: &str) -> Entry {
    let ticket = Regex::new(&options.ticket_pattern)
        .ok()
        .and_then(|re| re.find(text).map(|m| m.as_str().to_owned()));
    Entry {
        kind,
        symbol: symbol.to_owned(),
        ticket,
        text: text.to_owned(),
        origin: Origin {
            hash: String::new(),
            date: date.to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str) -> Extracted {
        extract(Path::new("src/List.tsx"), src, &NotesOptions::default(), &|_| {
            None
        })
    }

    const SRC: &str = r#"// Copyright header stays.
import React from 'react';

export function OrderList({ orders }) {
  // ABC-1234: totals moved server-side in the March release.
  const total = orders.length;
  // TODO: paginate once the API supports it
  const onPress = () => {
    // ABC-99: never call this before the socket connects, otherwise orders are lost.
    send(total); // FIXME use a queue
  };
  // const legacy = computeLegacy(orders);
  // console.log(legacy);

  // keep: renders twice in strict mode
  return <View onPress={onPress} />;
}
"#;

    #[test]
    fn sorts_comments_and_removes_moved_ones() {
        let out = run(SRC);
        let kinds: Vec<(EntryKind, &str)> = out.entries.iter().map(|e| (e.kind, e.symbol.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (EntryKind::Note, "OrderList.total"),
                (EntryKind::Todo, "OrderList.onPress"),
                (EntryKind::Todo, "OrderList.onPress"),
                (EntryKind::Graveyard, "OrderList"),
            ]
        );
        assert_eq!(out.entries[0].ticket.as_deref(), Some("ABC-1234"));
        let code = out.output.expect("changed");
        assert!(code.starts_with("// Copyright header stays."));
        assert!(code.contains("ABC-99: never call"), "warnings stay inline");
        assert!(code.contains("// keep: renders twice"));
        assert!(
            code.contains("    send(total);\n"),
            "trailing comment removed with its spaces"
        );
        assert!(!code.contains("TODO") && !code.contains("legacy") && !code.contains("ABC-1234"));
        assert_eq!(run(&code).output, None, "idempotent");
    }

    #[test]
    fn tickets_must_lead_the_comment() {
        let out = run(
            "const a = 1; // rated PG-13 equivalent\n// Each image holds a bitmap (APP-3190).\nconst b = 2;\n// [ABC-12] moved to server\nconst c = 3;\n",
        );
        let notes: Vec<&str> = out
            .entries
            .iter()
            .map(|e| e.ticket.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(notes, vec!["ABC-12"]);
    }

    #[test]
    fn block_comment_code_keeps_its_indentation() {
        let out = run("function f() {\n  /*\n  if (a) {\n    go();\n  }\n  */\n  return 1;\n}\n");
        assert_eq!(out.entries[0].text, "if (a) {\n  go();\n}");
        let out =
            run("function f() {\n  // throw new Error('UNCOMMENT TO TEST');\n  // TODO\n  return 1;\n}\n");
        assert!(out.entries.is_empty());
    }

    #[test]
    fn prose_with_parentheses_is_not_code() {
        let out = run("function f() {\n  // Uses the cached value (see the hook above).\n  return 1;\n}\n");
        assert!(out.entries.is_empty() && out.output.is_none());
    }

    #[test]
    fn sections_for_a_symbol() {
        let text =
            "# a.tsx\n\n## (file)\n\n- x\n\n## List\n\n- a\n\n## List.onPress\n\n- b\n\n## Other\n\n- c\n";
        let s = select_sections(text, Some("List.onPress"));
        assert!(s.contains("- a") && s.contains("- b") && s.contains("- x") && !s.contains("- c"));
        assert!(select_sections(text, Some("List")).contains("- b"));
    }

    #[test]
    fn graveyard_blocks_come_out() {
        let text = "# a.tsx\n\n## List\n\n### 2026-01-02 · abc\n\n```tsx\nold();\n  more();\n```\n\n### — · —\n\n```tsx\nx();\n```\n\n## Other\n\n### — · —\n\n```tsx\ny();\n```\n";
        let b = buried(text, "List");
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].code, "old();\n  more();");
        assert_eq!(b[1].origin, "— · —");
        let once = unbury(text, &b[0]);
        assert!(!once.contains("old()") && once.contains("x();") && once.contains("## List"));
        let twice = unbury(&once, &buried(&once, "List")[0]);
        assert!(
            !twice.contains("## List") && twice.contains("## Other\n\n### — · —"),
            "{twice}"
        );
    }

    #[test]
    fn sidecar_merge_appends_once() {
        let e = Entry {
            kind: EntryKind::Todo,
            symbol: "OrderList".into(),
            ticket: Some("ABC-7".into()),
            text: "TODO(ABC-7): paginate".into(),
            origin: Origin {
                hash: "abc1234".into(),
                date: "2026-01-02".into(),
            },
        };
        let first = merge_sidecar("", "src/List.tsx", &[&e], "tsx");
        assert_eq!(
            first,
            "# src/List.tsx\n\n## OrderList\n\n- TODO ABC-7 · 2026-01-02 · abc1234 — paginate\n"
        );
        assert_eq!(merge_sidecar(&first, "src/List.tsx", &[&e], "tsx"), first);
        assert_eq!(
            sidecar_path(
                Path::new(".curator"),
                Path::new("src/List.tsx"),
                EntryKind::Graveyard
            ),
            Path::new(".curator/graveyard/src/List.graveyard.md")
        );
    }
}
