//! `curator lsp`: Language Server Protocol over stdio (DESIGN §8, §9: < 10 ms per file on save).
//!
//! - Documents are kept in memory (full sync).
//! - Diagnostics: Curator's findings, plus a hint on line 1 when the file is not in the standard layout.
//! - Code actions: `source.fixAll.curator` (clean + organise) and `source.organizeImports.curator`
//!   (organise only), both whole-document edits; usable from `editor.codeActionsOnSave`.
//! - CodeLens: above symbols with recorded notes / TODOs / removed code (`📝 2 notes · 1 TODO`), running
//!   the client command `curator.why` with the file and symbol.
//! - Request `curator/why` `{ uri, symbol? }` → Markdown.
//!
//! Not a formatter: Prettier (or any formatter) keeps that role.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, anyhow};
use curator_core::notes::{EntryKind, sidecar_path};
use curator_core::{ConfigResolver, Passes, Resolved, Settings, Severity, curate};
use serde_json::{Value, json};

use crate::notes_cmd::project_root;

fn read_message(r: &mut impl BufRead) -> Result<Option<Value>> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = Some(v.trim().parse::<usize>()?);
        }
    }
    let len = len.ok_or(anyhow!("missing Content-Length"))?;
    let mut buf = vec![0; len];
    r.read_exact(&mut buf)?;
    Ok(Some(serde_json::from_slice(&buf)?))
}

fn write_message(w: &mut impl Write, v: &Value) -> Result<()> {
    let body = v.to_string();
    write!(w, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    w.flush()?;
    Ok(())
}

/// `file:///a%20b/c.tsx` → `/a b/c.tsx`.
fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut out = Vec::new();
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&rest[i + 1..i + 3], 16)
        {
            out.push(x);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    let s = String::from_utf8(out).ok()?;
    // Windows: `/C:/x` → `C:/x`.
    let s = if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s[1..].to_owned()
    } else {
        s
    };
    Some(PathBuf::from(s))
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Range covering the whole text.
fn whole(text: &str) -> Value {
    let lines = text.split('\n').count() - 1;
    let last = text.rsplit('\n').next().unwrap_or("");
    json!({ "start": { "line": 0, "character": 0 }, "end": { "line": lines, "character": utf16_len(last) } })
}

fn line_range(text: &str, line: usize) -> Value {
    let l = line.saturating_sub(1);
    let len = text
        .split('\n')
        .nth(l)
        .map_or(0, |t| utf16_len(t.trim_end_matches('\r')));
    json!({ "start": { "line": l, "character": 0 }, "end": { "line": l, "character": len } })
}

/// `line 12: …` in a finding message, or the line of the component it names.
fn finding_line(message: &str, component: Option<&str>, text: &str) -> usize {
    if let Some(rest) = message.strip_prefix("line ")
        && let Some(n) = rest
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|n| n.parse().ok())
    {
        return n;
    }
    if let Some(c) = component {
        for (i, l) in text.lines().enumerate() {
            let t = l
                .trim_start()
                .trim_start_matches("export ")
                .trim_start_matches("default ");
            if t.starts_with(&format!("function {c}"))
                || t.starts_with(&format!("const {c} "))
                || t.starts_with(&format!("const {c}:"))
                || t.starts_with(&format!("class {c}"))
            {
                return i + 1;
            }
        }
    }
    1
}

struct Server {
    configs: ConfigResolver,
    root: PathBuf,
    docs: HashMap<String, String>,
}

impl Server {
    fn settings(&self, path: &Path) -> Option<std::sync::Arc<Settings>> {
        match self.configs.resolve(path) {
            Ok(Resolved::Options(o)) => Some(o),
            _ => None,
        }
    }

    fn diagnostics(&self, uri: &str) -> Value {
        let Some(text) = self.docs.get(uri) else {
            return json!([]);
        };
        let Some(path) = uri_to_path(uri) else {
            return json!([]);
        };
        if !crate::is_candidate(&path) {
            return json!([]);
        }
        let Some(settings) = self.settings(&path) else {
            return json!([]);
        };
        let r = curate(&path, text, &settings, Passes::All);
        let mut out = Vec::new();
        if r.output.is_some() {
            out.push(json!({
                "range": line_range(text, 1),
                "severity": 4,
                "source": "curator",
                "code": "not-curated",
                "message": "Not in the standard layout: run \"Curator: organise and clean\" (source.fixAll.curator)."
            }));
        }
        for f in &r.findings {
            let severity = match f.severity {
                Severity::Error => 1,
                Severity::Warning => 2,
                Severity::Info => continue,
            };
            let line = finding_line(&f.message, f.component.as_deref(), text);
            let who = f
                .component
                .as_deref()
                .map(|c| format!("{c}: "))
                .unwrap_or_default();
            out.push(json!({
                "range": line_range(text, line),
                "severity": severity,
                "source": "curator",
                "code": f.code,
                "message": format!("{who}{}", f.message)
            }));
        }
        Value::Array(out)
    }

    fn publish(&self, uri: &str, out: &mut impl Write) -> Result<()> {
        write_message(
            out,
            &json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                     "params": { "uri": uri, "diagnostics": self.diagnostics(uri) } }),
        )
    }

    fn code_actions(&self, params: &Value) -> Value {
        let uri = params
            .pointer("/textDocument/uri")
            .and_then(Value::as_str)
            .unwrap_or("");
        let only: Vec<&str> = params
            .pointer("/context/only")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let wanted = |kind: &str| only.is_empty() || only.iter().any(|o| kind.starts_with(o));
        let (Some(text), Some(path)) = (self.docs.get(uri), uri_to_path(uri)) else {
            return json!([]);
        };
        if !crate::is_candidate(&path) {
            return json!([]);
        }
        let Some(settings) = self.settings(&path) else {
            return json!([]);
        };
        let mut actions = Vec::new();
        for (kind, title, passes) in [
            (
                "source.fixAll.curator",
                "Curator: organise and clean",
                Passes::All,
            ),
            (
                "source.organizeImports.curator",
                "Curator: organise",
                Passes::Organise,
            ),
        ] {
            if !wanted(kind) {
                continue;
            }
            if let Some(new_text) = curate(&path, text, &settings, passes).output {
                actions.push(json!({
                    "title": title,
                    "kind": kind,
                    "edit": { "changes": { uri: [{ "range": whole(text), "newText": new_text }] } }
                }));
            }
        }
        Value::Array(actions)
    }

    fn rel(&self, path: &Path) -> PathBuf {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        abs.strip_prefix(&self.root).map(Path::to_path_buf).unwrap_or(abs)
    }

    fn notes_root(&self, path: &Path) -> PathBuf {
        let root = self
            .settings(path)
            .map_or(".curator".into(), |s| s.notes.root.clone());
        self.root.join(root)
    }

    fn code_lenses(&self, params: &Value) -> Value {
        let uri = params
            .pointer("/textDocument/uri")
            .and_then(Value::as_str)
            .unwrap_or("");
        let (Some(text), Some(path)) = (self.docs.get(uri), uri_to_path(uri)) else {
            return json!([]);
        };
        let rel = self.rel(&path);
        let notes_root = self.notes_root(&path);
        // symbol → [notes, todos, removed]
        let mut counts: std::collections::BTreeMap<String, [usize; 3]> = Default::default();
        for (i, kind) in [EntryKind::Note, EntryKind::Todo, EntryKind::Graveyard]
            .into_iter()
            .enumerate()
        {
            let Ok(t) = std::fs::read_to_string(sidecar_path(&notes_root, &rel, kind)) else {
                continue;
            };
            let mut symbol = String::new();
            for l in t.lines() {
                if let Some(s) = l.strip_prefix("## ") {
                    symbol = s.trim().to_owned();
                } else if (kind != EntryKind::Graveyard && l.starts_with("- "))
                    || (kind == EntryKind::Graveyard && l.starts_with("### "))
                {
                    counts.entry(symbol.clone()).or_default()[i] += 1;
                }
            }
        }
        if counts.is_empty() {
            return json!([]);
        }
        let outline = self
            .settings(&path)
            .and_then(|s| curator_core::outline::outline(&path, text, &s.organise));
        let mut lenses = Vec::new();
        for (symbol, [n, t, g]) in counts {
            let head = symbol.split('.').next().unwrap_or(&symbol);
            let line = outline
                .as_ref()
                .and_then(|o| o.symbols.iter().find(|s| s.name.split(", ").any(|x| x == head)))
                .map_or(1, |s| s.start);
            let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            let mut parts = Vec::new();
            if n > 0 {
                parts.push(plural(n, "note", "notes"));
            }
            if t > 0 {
                parts.push(plural(t, "TODO", "TODOs"));
            }
            if g > 0 {
                parts.push(plural(g, "removed block", "removed blocks"));
            }
            let label = if symbol == "(file)" {
                String::new()
            } else {
                format!(" {symbol}:")
            };
            lenses.push(json!({
                "range": line_range(text, line),
                "command": {
                    "title": format!("📝{label} {}", parts.join(" · ")),
                    "command": "curator.why",
                    "arguments": [uri, symbol]
                }
            }));
        }
        Value::Array(lenses)
    }

    fn why(&self, params: &Value) -> Value {
        let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
        let symbol = params
            .get("symbol")
            .and_then(Value::as_str)
            .filter(|s| *s != "(file)");
        let Some(path) = uri_to_path(uri) else {
            return json!("");
        };
        json!(curator_core::notes::why(
            &self.notes_root(&path),
            &self.rel(&path),
            symbol
        ))
    }

    /// Handle one message; returns the response for requests.
    fn handle(&mut self, msg: &Value, out: &mut impl Write) -> Result<Option<Value>> {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let uri = params
            .pointer("/textDocument/uri")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let result = match method {
            "initialize" => json!({
                "capabilities": {
                    "textDocumentSync": { "openClose": true, "change": 1, "save": false },
                    "codeActionProvider": { "codeActionKinds": ["source.fixAll.curator", "source.organizeImports.curator"] },
                    "codeLensProvider": { "resolveProvider": false }
                },
                "serverInfo": { "name": "curator", "version": env!("CARGO_PKG_VERSION") }
            }),
            "shutdown" => Value::Null,
            "textDocument/didOpen" => {
                if let (Some(u), Some(t)) =
                    (&uri, params.pointer("/textDocument/text").and_then(Value::as_str))
                {
                    self.docs.insert(u.clone(), t.to_owned());
                    self.publish(u, out)?;
                }
                return Ok(None);
            }
            "textDocument/didChange" => {
                let text = params
                    .get("contentChanges")
                    .and_then(Value::as_array)
                    .and_then(|c| c.last())
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str);
                if let (Some(u), Some(t)) = (&uri, text) {
                    self.docs.insert(u.clone(), t.to_owned());
                    self.publish(u, out)?;
                }
                return Ok(None);
            }
            "textDocument/didClose" => {
                if let Some(u) = &uri {
                    self.docs.remove(u);
                    write_message(
                        out,
                        &json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                                 "params": { "uri": u, "diagnostics": [] } }),
                    )?;
                }
                return Ok(None);
            }
            "textDocument/codeAction" => self.code_actions(&params),
            "textDocument/codeLens" => self.code_lenses(&params),
            "curator/why" => self.why(&params),
            _ => {
                if msg.get("id").is_some() {
                    return Ok(Some(json!({ "jsonrpc": "2.0", "id": msg["id"],
                        "error": { "code": -32601, "message": format!("method not found: {method}") } })));
                }
                return Ok(None);
            }
        };
        Ok(msg
            .get("id")
            .map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": result })))
    }
}

pub fn serve(config: Option<&Path>) -> Result<ExitCode> {
    let root = std::fs::canonicalize(project_root()).unwrap_or_else(|_| project_root());
    let mut server = Server {
        configs: ConfigResolver::new(config).map_err(anyhow::Error::msg)?,
        root,
        docs: HashMap::new(),
    };
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut out = std::io::stdout().lock();
    let mut shutdown = false;
    while let Some(msg) = read_message(&mut input)? {
        match msg.get("method").and_then(Value::as_str) {
            Some("exit") => {
                return Ok(if shutdown {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                });
            }
            Some("shutdown") => shutdown = true,
            _ => {}
        }
        if let Some(reply) = server.handle(&msg, &mut out)? {
            write_message(&mut out, &reply)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_and_ranges() {
        assert_eq!(
            uri_to_path("file:///a%20b/c.tsx"),
            Some(PathBuf::from("/a b/c.tsx"))
        );
        assert_eq!(uri_to_path("file:///C:/x/y.ts"), Some(PathBuf::from("C:/x/y.ts")));
        assert_eq!(
            whole("ab\ncé\n"),
            json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 2, "character": 0 } })
        );
        assert_eq!(
            whole("ab\n😀"),
            json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 1, "character": 2 } })
        );
        assert_eq!(finding_line("line 7: x", None, ""), 7);
        assert_eq!(
            finding_line("cycle", Some("Card"), "import x;\nexport function Card() {}\n"),
            2
        );
    }
}
