//! Shared machinery for reordering a list of statements safely (DESIGN §7): statement chunks
//! with their comments, the dependency-respecting sort, and rebuilding the text of a segment.
//! Used for component / hook bodies (`organise`), top-level statements (`module`), and test blocks.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use oxc_ast::ast::Statement;
use oxc_semantic::SymbolId;
use oxc_span::{GetSpan, Span};

/// A statement with its leading comments and trailing same-line comments.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chunk {
    pub start: u32,
    pub end: u32,
    pub stmt: Span,
}

pub(crate) fn has_newline(source: &str, from: u32, to: u32) -> bool {
    source[from as usize..to as usize].contains('\n')
}

pub(crate) fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

/// Comments in `[from, before)`; when `from` is `None`, the comments directly above `before`
/// (contiguous, only whitespace between them).
pub(crate) fn leading_comments<'c>(
    source: &'c str,
    comments: &'c [Span],
    before: u32,
    from: Option<u32>,
) -> Box<dyn Iterator<Item = Span> + 'c> {
    match from {
        Some(from) => Box::new(
            comments
                .iter()
                .copied()
                .filter(move |c| c.start >= from && c.end <= before),
        ),
        None => {
            let mut picked = Vec::new();
            let mut cursor = before;
            for c in comments.iter().rev().filter(|c| c.end <= before) {
                if source[c.end as usize..cursor as usize].trim().is_empty() {
                    picked.push(*c);
                    cursor = c.start;
                } else {
                    break;
                }
            }
            Box::new(picked.into_iter().rev())
        }
    }
}

/// Chunks for `stmts`: each owns the comments between the previous chunk and itself (from `first_from`
/// for the first), plus same-line comments after it (up to `end`).
pub(crate) fn build_chunks(
    source: &str,
    comments: &[Span],
    stmts: &[Statement],
    first_from: u32,
    end: u32,
) -> Vec<Chunk> {
    let spans: Vec<Span> = stmts.iter().map(GetSpan::span).collect();
    build_chunks_for(source, comments, &spans, first_from, end)
}

/// [`build_chunks`] for any list of node spans (class members, …).
pub(crate) fn build_chunks_for(
    source: &str,
    comments: &[Span],
    spans: &[Span],
    first_from: u32,
    end: u32,
) -> Vec<Chunk> {
    let mut chunks: Vec<Chunk> = Vec::with_capacity(spans.len());
    for (i, &span) in spans.iter().enumerate() {
        let next_start = spans.get(i + 1).map_or(end, |s| s.start);
        let mut chunk_end = span.end;
        for c in comments
            .iter()
            .filter(|c| c.start >= span.end && c.end <= next_start)
        {
            if !has_newline(source, chunk_end, c.start) {
                chunk_end = c.end;
            } else {
                break;
            }
        }
        let from = chunks.last().map_or(first_from, |c: &Chunk| c.end);
        let start = leading_comments(source, comments, span.start, Some(from))
            .next()
            .map_or(span.start, |c| c.start);
        chunks.push(Chunk {
            start,
            end: chunk_end,
            stmt: span,
        });
    }
    chunks
}

/// One statement of a segment, as the sort sees it.
pub(crate) struct Node<'a> {
    /// Ideal position: (rank, anchor, sub). Most statements use `(rank, own index, 0)`; a statement
    /// attached to another (a `Props` type, `X.displayName = …`) uses the other's index as anchor.
    pub key: (usize, usize, usize),
    pub declared: &'a BTreeSet<SymbolId>,
    /// Effective eager references (after promotion through functions it calls).
    pub eager: &'a BTreeSet<SymbolId>,
    /// `function f() {}` is hoisted: using it needs no ordering edge.
    pub hoisted_function: bool,
    /// Statements that share a bit keep their relative order (effects, side effects, …).
    pub chains: u32,
    pub label: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoistReason {
    /// The later statement uses it (directly or through functions it calls).
    Dependency,
    /// Kept in its original order relative to another statement (effects, side effects).
    Order,
}

pub(crate) struct Sorted {
    /// New order, as positions in the segment.
    pub order: Vec<usize>,
    /// (hoisted, needed by, why): placed above a statement of a lower rank.
    pub hoisted: Vec<(usize, usize, HoistReason)>,
}

/// Walk statements in ideal order; before emitting one, emit whatever it must come after.
/// Only what is needed moves up (§7.4 `hoist`). `extra` are additional (before, after) edges that
/// count as dependencies. `Err` names the statements in a cycle.
pub(crate) fn sort(nodes: &[Node], extra: &[(usize, usize)]) -> Result<Sorted, String> {
    let n = nodes.len();
    let mut edges: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    for a in 0..n {
        if nodes[a].hoisted_function {
            continue;
        }
        for b in 0..n {
            if a != b && nodes[a].declared.iter().any(|d| nodes[b].eager.contains(d)) {
                edges[a].insert(b);
            }
        }
    }
    for &(a, b) in extra {
        if a != b {
            edges[a].insert(b);
        }
    }
    let data_edges = edges.clone();
    for bit in 0..32 {
        let chain: Vec<usize> = (0..n).filter(|&k| nodes[k].chains & (1 << bit) != 0).collect();
        for w in chain.windows(2) {
            edges[w[0]].insert(w[1]);
        }
    }

    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, succ) in edges.iter().enumerate() {
        for &b in succ {
            preds[b].push(a);
        }
    }
    let key = |k: usize| (nodes[k].key, k);
    for p in &mut preds {
        p.sort_by_key(|&k| key(k));
    }
    let mut ideal: Vec<usize> = (0..n).collect();
    ideal.sort_by_key(|&k| key(k));

    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Visiting,
        Done,
    }
    /// Emit `k` after everything it needs. What it needs, directly or not, comes in ideal order (not
    /// direct needs first): the result then does not depend on where those statements started, so a
    /// second run changes nothing.
    fn emit(
        k: usize,
        preds: &[Vec<usize>],
        rank_pos: &[usize],
        marks: &mut [Mark],
        order: &mut Vec<usize>,
    ) -> Result<(), usize> {
        match marks[k] {
            Mark::Done => return Ok(()),
            Mark::Visiting => return Err(k),
            Mark::New => {}
        }
        marks[k] = Mark::Visiting;
        let mut needed: Vec<usize> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack: Vec<usize> = preds[k].clone();
        while let Some(p) = stack.pop() {
            // Done: already placed. Visiting: a cycle, which the recursion below reports in full.
            if marks[p] != Mark::New || !seen.insert(p) {
                continue;
            }
            needed.push(p);
            stack.extend(preds[p].iter().copied());
        }
        needed.sort_by_key(|&p| rank_pos[p]);
        for p in needed {
            emit(p, preds, rank_pos, marks, order)?;
        }
        if let Some(&p) = preds[k].iter().find(|&&p| marks[p] == Mark::Visiting) {
            return Err(p);
        }
        marks[k] = Mark::Done;
        order.push(k);
        Ok(())
    }
    // Place of each statement in the ideal order.
    let mut rank_pos = vec![0; n];
    for (p, &k) in ideal.iter().enumerate() {
        rank_pos[k] = p;
    }
    let mut marks = vec![Mark::New; n];
    let mut order = Vec::with_capacity(n);
    for &k in &ideal {
        if emit(k, &preds, &rank_pos, &mut marks, &mut order).is_err() {
            let stuck: Vec<&str> = (0..n)
                .filter(|&k| marks[k] == Mark::Visiting)
                .map(|k| nodes[k].label)
                .collect();
            return Err(stuck.join(" ↔ "));
        }
    }

    let reach = |edges: &[BTreeSet<usize>], from: usize, to: usize| {
        let mut stack = vec![from];
        let mut seen = vec![false; n];
        while let Some(x) = stack.pop() {
            if x == to {
                return true;
            }
            for &y in &edges[x] {
                if !seen[y] {
                    seen[y] = true;
                    stack.push(y);
                }
            }
        }
        false
    };
    let rank = |k: usize| nodes[k].key.0;
    let mut hoisted = Vec::new();
    for (p, &k) in order.iter().enumerate() {
        if let Some(&later) = order[p + 1..]
            .iter()
            .find(|&&q| rank(q) < rank(k) && reach(&edges, k, q))
        {
            let reason = if reach(&data_edges, k, later) {
                HoistReason::Dependency
            } else {
                HoistReason::Order
            };
            hoisted.push((k, later, reason));
        }
    }
    Ok(Sorted { order, hoisted })
}

pub(crate) fn indent_of(source: &str, at: u32) -> &str {
    let line_start = source[..at as usize].rfind('\n').map_or(0, |i| i + 1);
    let prefix = &source[line_start..at as usize];
    if prefix.trim().is_empty() { prefix } else { "" }
}

/// Text replacing one segment (chunk indices `segment`, in original order) with the chunks in
/// `order`. `group(i)`: statements of different groups get exactly one blank line between them.
pub(crate) fn rebuild(
    source: &str,
    chunks: &[Chunk],
    segment: &[usize],
    order: &[usize],
    group: &dyn Fn(usize) -> usize,
) -> (Span, String) {
    rebuild_with(source, chunks, segment, order, group, Spacing::Keep)
}

/// Blank lines between statements of one group that the reorder made adjacent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spacing {
    /// Only where the statement had one (or a comment above it).
    Keep,
    /// Also between two multi-line statements (class members).
    Blocks,
    /// Always (top-level declarations of Go, Kotlin).
    Always,
    /// Always, two blank lines (top-level definitions of Python, PEP 8).
    Wide,
}

/// [`rebuild`] with a [`Spacing`] for statements made adjacent.
pub(crate) fn rebuild_with(
    source: &str,
    chunks: &[Chunk],
    segment: &[usize],
    order: &[usize],
    group: &dyn Fn(usize) -> usize,
    spacing: Spacing,
) -> (Span, String) {
    let blank_before = |i: usize| {
        i > 0
            && source[chunks[i - 1].end as usize..chunks[i].start as usize]
                .matches('\n')
                .count()
                >= 2
    };
    let blank = if spacing == Spacing::Wide {
        "\n\n\n"
    } else {
        "\n\n"
    };
    let mut out = String::new();
    for (k, &i) in order.iter().enumerate() {
        if k > 0 {
            let prev = order[k - 1];
            let indent = indent_of(source, chunks[i].start);
            if group(prev) != group(i) {
                out.push_str(blank);
                out.push_str(indent);
            } else if prev + 1 == i {
                // Same group, originally adjacent: keep the gap as it was.
                out.push_str(&source[chunks[prev].end as usize..chunks[i].start as usize]);
            } else {
                // Same group, newly adjacent: keep the statement's own blank line, if it had one.
                // A statement with a comment above it also gets one, so the comment stays readable.
                let commented = chunks[i].start < chunks[i].stmt.start;
                let multi_line =
                    |c: usize| source[chunks[c].start as usize..chunks[c].end as usize].contains('\n');
                out.push_str(
                    if blank_before(i)
                        || commented
                        || matches!(spacing, Spacing::Always | Spacing::Wide)
                        || (spacing == Spacing::Blocks && multi_line(prev) && multi_line(i))
                    {
                        blank
                    } else {
                        "\n"
                    },
                );
                out.push_str(indent);
            }
        }
        out.push_str(&source[chunks[i].start as usize..chunks[i].end as usize]);
    }
    let first = segment[0];
    let last = *segment.last().unwrap();
    (Span::new(chunks[first].start, chunks[last].end), out)
}

pub(crate) fn apply_edits(source: &str, mut edits: Vec<(Span, String)>) -> String {
    edits.sort_by_key(|(span, _)| Reverse(span.start));
    let mut out = source.to_owned();
    for (span, replacement) in edits {
        out.replace_range(span.start as usize..span.end as usize, &replacement);
    }
    out
}
