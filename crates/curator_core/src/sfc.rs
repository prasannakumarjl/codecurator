//! Single-file components (DESIGN §8 adapter packs): Vue `.vue` and Svelte `.svelte`.
//!
//! The file is split into its top-level blocks (`<script>`, `<script setup>`, `<template>`, `<style>`, custom
//! blocks). Each script is organised as a module of its own kind — `<script setup>` as `vue-setup`, a Svelte
//! instance script as `svelte`, a plain or `context="module"` script as `generic` — with imports grouped.
//! Blocks are put in the configured order (default: scripts, template / markup, styles, custom blocks).
//!
//! Clean does not run on component files yet: an import used only by the template looks unused to a
//! script-only analysis.

use std::path::{Path, PathBuf};

use crate::module::FileKind;
use crate::options::Options;
use crate::organise::{Organised, organise};
use crate::report::{Finding, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfc {
    Vue,
    Svelte,
}

pub fn sfc_kind(path: &Path) -> Option<Sfc> {
    match path.extension()?.to_str()? {
        "vue" => Some(Sfc::Vue),
        "svelte" => Some(Sfc::Svelte),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct Block {
    tag: String,
    attrs: String,
    /// Whole block, `<tag …>` to `</tag>`.
    start: usize,
    end: usize,
    /// Between the tags.
    content_start: usize,
    content_end: usize,
}

/// Top-level blocks, or `None` when the file has text between blocks other than whitespace and HTML
/// comments, or a block does not close. In Svelte, markup outside blocks is normal: it is one
/// pseudo-block (`markup`).
fn blocks(source: &str, sfc: Sfc) -> Option<Vec<Block>> {
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = source.as_bytes();
    let mut markup_start: Option<usize> = None;
    while i < source.len() {
        let rest = &source[i..];
        let ws = rest.len() - rest.trim_start().len();
        if ws > 0 {
            i += ws;
            continue;
        }
        if rest.starts_with("<!--") {
            let close = rest.find("-->")? + 3;
            if sfc == Sfc::Svelte && markup_start.is_none() {
                markup_start = Some(i);
            }
            i += close;
            continue;
        }
        let tag_name: String = if bytes[i] == b'<' {
            rest[1..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect()
        } else {
            String::new()
        };
        let is_block = match sfc {
            Sfc::Vue => !tag_name.is_empty(),
            Sfc::Svelte => matches!(tag_name.as_str(), "script" | "style"),
        };
        if !is_block {
            if sfc == Sfc::Vue {
                return None;
            }
            // Svelte markup: runs until the next top-level <script> / <style> at a line start.
            if markup_start.is_none() {
                markup_start = Some(i);
            }
            i = next_block_start(source, i);
            continue;
        }
        if let Some(m) = markup_start.take() {
            let end = source[..i].trim_end().len();
            out.push(Block {
                tag: "markup".into(),
                attrs: String::new(),
                start: m,
                end,
                content_start: m,
                content_end: end,
            });
        }
        let open_end = i + rest.find('>')? + 1;
        let attrs = source[i + 1 + tag_name.len()..open_end - 1].to_owned();
        let close = format!("</{tag_name}>");
        let content_start = open_end;
        let content_end = if tag_name == "template" {
            // Templates nest `<template>` tags.
            let mut depth = 1;
            let mut j = content_start;
            loop {
                let r = &source[j..];
                let open = r.find("<template").map(|n| j + n);
                let shut = r.find(&close).map(|n| j + n)?;
                match open {
                    Some(o) if o < shut => {
                        depth += 1;
                        j = o + 9;
                    }
                    _ => {
                        depth -= 1;
                        if depth == 0 {
                            break shut;
                        }
                        j = shut + close.len();
                    }
                }
            }
        } else {
            content_start + source[content_start..].find(&close)?
        };
        let end = content_end + close.len();
        out.push(Block {
            tag: tag_name,
            attrs,
            start: i,
            end,
            content_start,
            content_end,
        });
        i = end;
    }
    if let Some(m) = markup_start {
        let end = source.trim_end().len();
        out.push(Block {
            tag: "markup".into(),
            attrs: String::new(),
            start: m,
            end,
            content_start: m,
            content_end: end,
        });
    }
    Some(out)
}

/// Start of the next top-level `<script` / `<style` at a line start after `from`, skipping HTML comments
/// (a commented-out block is markup); the end of the file when there is none.
fn next_block_start(source: &str, from: usize) -> usize {
    let mut j = from;
    loop {
        let rest = &source[j..];
        let block = ["\n<script", "\n<style"]
            .iter()
            .filter_map(|m| rest.find(m))
            .min();
        let comment = rest.find("<!--");
        match (block, comment) {
            (Some(b), Some(c)) if c < b => match rest[c..].find("-->") {
                Some(e) => j += c + e + 3,
                None => return source.len(),
            },
            (Some(b), _) => return j + b + 1,
            (None, _) => return source.len(),
        }
    }
}

fn attr(attrs: &str, name: &str) -> Option<String> {
    let at = attrs.find(&format!("{name}="))?;
    let rest = &attrs[at + name.len() + 1..];
    let q = rest.chars().next()?;
    if q == '"' || q == '\'' {
        rest[1..].split(q).next().map(str::to_owned)
    } else {
        rest.split_whitespace().next().map(str::to_owned)
    }
}

fn has_flag(attrs: &str, name: &str) -> bool {
    attrs
        .split(|c: char| c.is_whitespace() || c == '/')
        .any(|a| a == name)
}

/// Script blocks as (virtual path with the script's extension, content), in file order; `None` when the
/// file does not split into blocks.
pub fn scripts(path: &Path, source: &str) -> Option<Vec<(PathBuf, String)>> {
    let sfc = sfc_kind(path)?;
    Some(
        blocks(source, sfc)?
            .iter()
            .filter(|b| b.tag == "script")
            .map(|b| {
                let ext = match attr(&b.attrs, "lang").as_deref() {
                    Some("ts" | "typescript") => "ts",
                    Some("tsx") => "tsx",
                    Some("jsx") => "jsx",
                    _ => "js",
                };
                (
                    PathBuf::from(format!("{}.{ext}", path.display())),
                    source[b.content_start..b.content_end].to_owned(),
                )
            })
            .collect(),
    )
}

/// Rank of a block in the default order.
fn block_rank(b: &Block) -> usize {
    match b.tag.as_str() {
        "script" => 0,
        "template" | "markup" => 1,
        "style" => 2,
        _ => 3,
    }
}

/// Organise a `.vue` / `.svelte` file: each script block, then the block order.
pub fn organise_sfc(path: &Path, source: &str, options: &Options, sfc: Sfc) -> Organised {
    let Some(mut list) = blocks(source, sfc) else {
        return Organised::unchanged(vec![Finding::file(
            Severity::Info,
            "sfc-skipped",
            "left unchanged: text outside the component's blocks",
        )]);
    };
    let mut findings = Vec::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for b in list.iter().filter(|b| b.tag == "script") {
        let lang = attr(&b.attrs, "lang").unwrap_or_else(|| "js".into());
        let ext = match lang.as_str() {
            "ts" | "typescript" => "ts",
            "tsx" => "tsx",
            "jsx" => "jsx",
            _ => "js",
        };
        let module_script =
            attr(&b.attrs, "context").as_deref() == Some("module") || has_flag(&b.attrs, "module");
        let kind = match sfc {
            Sfc::Vue if has_flag(&b.attrs, "setup") => FileKind::VueSetup,
            Sfc::Svelte if !module_script => FileKind::Svelte,
            _ => FileKind::Generic,
        };
        let mut opts = options.clone();
        opts.module.kind = Some(kind);
        let virtual_path = PathBuf::from(format!("{}.{ext}", path.display()));
        let content = &source[b.content_start..b.content_end];
        let result = organise(&virtual_path, content, &opts);
        findings.extend(result.findings);
        if let Some(out) = result.output {
            edits.push((b.content_start, b.content_end, out));
        }
    }
    // Apply script edits (back to front), then re-split for the block order.
    let mut text = source.to_owned();
    for (s, e, t) in edits.iter().rev() {
        text.replace_range(*s..*e, t);
    }
    if !edits.is_empty() {
        list = match blocks(&text, sfc) {
            Some(l) => l,
            None => return Organised::unchanged(findings),
        };
    }
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|&i| (block_rank(&list[i]), i));
    if order.iter().enumerate().any(|(k, &i)| k != i) {
        // Comments directly above a block travel with it.
        let starts: Vec<usize> = list
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let prev_end = if k == 0 { 0 } else { list[k - 1].end };
                let between = &text[prev_end..b.start];
                between.find("<!--").map_or(b.start, |c| prev_end + c)
            })
            .collect();
        let head = &text[..starts[0]];
        let parts: Vec<&str> = order
            .iter()
            .map(|&i| text[starts[i]..list[i].end].trim())
            .collect();
        let tail = &text[list.last().expect("blocks").end..];
        let rebuilt = format!(
            "{head}{}{}",
            parts.join("\n\n"),
            if tail.trim().is_empty() { "\n" } else { tail }
        );
        if fingerprint(&rebuilt) == fingerprint(&text) {
            text = rebuilt;
        } else {
            findings.push(Finding::file(
                Severity::Error,
                "verify-failed",
                "internal check failed, block order left unchanged",
            ));
        }
    }
    Organised {
        output: (text != source).then_some(text),
        findings,
    }
}

/// Non-blank lines, trimmed and sorted: block moves keep every line.
fn fingerprint(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    v.sort_unstable();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_vue_blocks() {
        let src = "<template>\n  <div><template v-if=\"a\">x</template></div>\n</template>\n\n<script setup lang=\"ts\">\nconst a = 1\n</script>\n\n<style scoped>\n.a{}\n</style>\n";
        let b = blocks(src, Sfc::Vue).unwrap();
        let tags: Vec<&str> = b.iter().map(|b| b.tag.as_str()).collect();
        assert_eq!(tags, vec!["template", "script", "style"]);
        assert!(has_flag(&b[1].attrs, "setup"));
        assert_eq!(attr(&b[1].attrs, "lang").as_deref(), Some("ts"));
        assert!(src[b[0].content_start..b[0].content_end].contains("v-if"));
    }

    #[test]
    fn splits_svelte_markup() {
        let src = "<script>\n  let n = $state(0);\n</script>\n\n<button onclick={() => n++}>{n}</button>\n\n<style>\n  button {}\n</style>\n";
        let b = blocks(src, Sfc::Svelte).unwrap();
        let tags: Vec<&str> = b.iter().map(|b| b.tag.as_str()).collect();
        assert_eq!(tags, vec!["script", "markup", "style"]);
        let commented = "<script>\n  let a = 1;\n</script>\n\n<p>x</p>\n<!-- <script>\n</script>\n<style>\n</style> -->\n";
        let b = blocks(commented, Sfc::Svelte).unwrap();
        let tags: Vec<&str> = b.iter().map(|b| b.tag.as_str()).collect();
        assert_eq!(tags, vec!["script", "markup"]);
    }
}
