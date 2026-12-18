//! `curator mcp`: a Model Context Protocol server over stdio (newline-delimited JSON-RPC 2.0).
//!
//! Tools: `outline`, `why`, `check`, `organise`. Paths are relative to the project root (git top level,
//! else the folder the server started in); paths outside it are refused.

use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, anyhow, bail};
use curator_core::notes::why;
use curator_core::outline::{outline, render};
use curator_core::{ConfigResolver, Passes, Resolved, Severity, curate};
use serde_json::{Value, json};

use crate::notes_cmd::project_root;

const PROTOCOL: &str = "2025-06-18";
const MAX_CHECK_FILES: usize = 200;

struct Server {
    root: PathBuf,
    configs: ConfigResolver,
}

fn tools() -> Value {
    let file = json!({ "type": "string", "description": "File path, relative to the project root." });
    json!([
        {
            "name": "outline",
            "title": "Outline a file",
            "description": "Sections of a JS/TS file with line ranges: imports, each top-level symbol, and inside every component and hook its sections (props, store, state & refs, effects, handlers, return …). Read only the lines you need.",
            "inputSchema": { "type": "object", "properties": { "file": file }, "required": ["file"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "why",
            "title": "History of a symbol",
            "description": "Notes (past fixes with tickets), TODOs and removed code recorded for a file or one symbol (e.g. `OrderList.onPress`) in the project's .curator sidecars. Read before changing that code.",
            "inputSchema": { "type": "object", "properties": {
                "file": file,
                "symbol": { "type": "string", "description": "Symbol path, e.g. `OrderList` or `OrderList.onPress`. Omit for the whole file." }
            }, "required": ["file"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "map",
            "title": "Codebase map",
            "description": "Per file under a folder: kind (component file, slice, saga, test, route …), components, hooks, exports and which project files import it. Use it to find where something lives before searching.",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string", "description": "Folder or file, relative to the project root (default: the whole project)." }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "summary",
            "title": "Folder summary",
            "description": "What a folder holds (file kinds, components, hooks), which folders use it, what it depends on (folders and packages), its largest files and subfolders. Read it before opening files in an unfamiliar folder.",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string", "description": "Folder, relative to the project root (default: the project root)." }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "context",
            "title": "Context for a ticket",
            "description": "Everything about a ticket (e.g. ABC-123) in one read: notes and TODOs that mention it, the symbols they belong to and where those are now, and the commits that mention it with the files they touched.",
            "inputSchema": { "type": "object", "properties": {
                "ticket": { "type": "string", "description": "Ticket id, e.g. ABC-123." }
            }, "required": ["ticket"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "check",
            "title": "Check layout and clean-up",
            "description": "Which files Curator would change (order, unused code) and its warnings, without writing.",
            "inputSchema": { "type": "object", "properties": {
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Files or folders (default: the whole project)." }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "organise",
            "title": "Organise and clean a file",
            "description": "Put a file in the project's standard layout and remove unused code. Returns the diff; writes the file only with `write: true`. Never changes behaviour.",
            "inputSchema": { "type": "object", "properties": {
                "file": file,
                "write": { "type": "boolean", "description": "Write the result (default false: only show the diff)." },
                "passes": { "type": "string", "enum": ["all", "organise", "clean"], "description": "all (default): clean, then organise." }
            }, "required": ["file"] },
            "annotations": { "destructiveHint": false, "idempotentHint": true }
        }
    ])
}

impl Server {
    /// A path inside the project root.
    fn path(&self, p: &str) -> Result<PathBuf> {
        let joined = self.root.join(p);
        let abs = std::fs::canonicalize(&joined).map_err(|_| anyhow!("no such file: {p}"))?;
        if !abs.starts_with(&self.root) {
            bail!("{p} is outside the project");
        }
        Ok(abs)
    }

    fn rel(&self, p: &Path) -> String {
        // Forward slashes on every OS: agents compare and reuse these paths.
        let s = p.strip_prefix(&self.root).unwrap_or(p).display().to_string();
        if cfg!(windows) { s.replace('\\', "/") } else { s }
    }

    fn settings(&self, path: &Path) -> Result<Option<std::sync::Arc<curator_core::Settings>>> {
        Ok(match self.configs.resolve(path).map_err(anyhow::Error::msg)? {
            Resolved::Ignored => None,
            Resolved::Options(o) => Some(o),
        })
    }

    fn call(&self, name: &str, args: &Value) -> Result<(String, Option<Value>)> {
        let arg = |k: &str| args.get(k).and_then(Value::as_str);
        match name {
            "outline" => {
                let file = arg("file").ok_or(anyhow!("`file` is required"))?;
                let path = self.path(file)?;
                let source = std::fs::read_to_string(&path)?;
                let settings = self.settings(&path)?.unwrap_or_default();
                let o = outline(&path, &source, &settings.organise)
                    .ok_or(anyhow!("{file}: not a JS/TS file, or it does not parse"))?;
                Ok((render(&self.rel(&path), &o), Some(serde_json::to_value(&o)?)))
            }
            "why" => {
                let file = arg("file").ok_or(anyhow!("`file` is required"))?;
                let path = self.path(file)?;
                let settings = self.settings(&path)?.unwrap_or_default();
                let rel = PathBuf::from(self.rel(&path));
                let out = why(&self.root.join(&settings.notes.root), &rel, arg("symbol"));
                Ok((out, None))
            }
            "map" => {
                let target = match arg("path") {
                    Some(p) => self.path(p)?,
                    None => self.root.clone(),
                };
                // `usedBy` needs the whole project; the listing is limited to `path`.
                let all = crate::map_cmd::build(
                    &self.root,
                    &crate::walk(std::slice::from_ref(&self.root)),
                    &self.configs,
                );
                let prefix = self.rel(&target);
                let picked: std::collections::BTreeMap<_, _> = all
                    .into_iter()
                    .filter(|(k, _)| {
                        prefix.is_empty() || *k == prefix || k.starts_with(&format!("{prefix}/"))
                    })
                    .collect();
                let n = picked.len();
                Ok((curator_core::map::markdown(&picked), Some(json!({ "files": n }))))
            }
            "summary" => {
                let target = match arg("path") {
                    Some(p) => self.path(p)?,
                    None => self.root.clone(),
                };
                let all = crate::map_cmd::build(
                    &self.root,
                    &crate::walk(std::slice::from_ref(&self.root)),
                    &self.configs,
                );
                let folder = self.rel(&target);
                let pages = crate::map_cmd::summaries(&self.root, &all);
                match pages.get(&folder) {
                    Some(page) => Ok((page.clone(), None)),
                    None => {
                        let subs: Vec<&String> = pages
                            .keys()
                            .filter(|k| folder.is_empty() || k.starts_with(&format!("{folder}/")))
                            .take(30)
                            .collect();
                        Ok((
                            format!("No source files directly in `{folder}`. Folders below it: {subs:?}"),
                            None,
                        ))
                    }
                }
            }
            "context" => {
                let ticket = arg("ticket").ok_or(anyhow!("`ticket` is required"))?;
                Ok((crate::context_cmd::pack(ticket, &self.configs)?, None))
            }
            "check" => {
                let paths: Vec<PathBuf> = match args.get("paths").and_then(Value::as_array) {
                    Some(list) => list
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|p| self.path(p))
                        .collect::<Result<_>>()?,
                    None => vec![self.root.clone()],
                };
                let files = crate::walk(&paths);
                let mut lines = Vec::new();
                let mut changed = 0;
                for f in &files {
                    let Some(settings) = self.settings(f)? else {
                        continue;
                    };
                    let Ok(source) = std::fs::read_to_string(f) else {
                        continue;
                    };
                    let r = curate(f, &source, &settings, Passes::All);
                    let notes: Vec<String> = r
                        .findings
                        .iter()
                        .filter(|x| x.severity != Severity::Info)
                        .map(|x| {
                            format!(
                                "    {} [{}] {}",
                                crate::severity_word(x.severity),
                                x.code,
                                x.message
                            )
                        })
                        .collect();
                    if r.output.is_some() {
                        changed += 1;
                    }
                    if (r.output.is_some() || !notes.is_empty()) && lines.len() < MAX_CHECK_FILES {
                        let state = if r.output.is_some() { "would change" } else { "ok" };
                        lines.push(format!("{} {state}", self.rel(f)));
                        lines.extend(notes);
                    }
                }
                lines.push(format!("{} files checked, {changed} would change", files.len()));
                Ok((
                    lines.join("\n"),
                    Some(json!({ "files": files.len(), "wouldChange": changed })),
                ))
            }
            "organise" => {
                let file = arg("file").ok_or(anyhow!("`file` is required"))?;
                let path = self.path(file)?;
                let passes = match arg("passes").unwrap_or("all") {
                    "all" => Passes::All,
                    "organise" => Passes::Organise,
                    "clean" => Passes::Clean,
                    other => bail!("unknown passes `{other}`"),
                };
                let write = args.get("write").and_then(Value::as_bool).unwrap_or(false);
                let Some(settings) = self.settings(&path)? else {
                    return Ok((format!("{file} is ignored by the Curator config."), None));
                };
                let source = std::fs::read_to_string(&path)?;
                let r = curate(&path, &source, &settings, passes);
                let mut out = String::new();
                for f in r.findings.iter().filter(|f| f.severity != Severity::Info) {
                    out.push_str(&format!(
                        "{} [{}] {}\n",
                        crate::severity_word(f.severity),
                        f.code,
                        f.message
                    ));
                }
                match &r.output {
                    None => out.push_str(&format!("{file}: already in order, nothing to change.")),
                    Some(text) => {
                        let name = self.rel(&path);
                        out.push_str(
                            &similar::TextDiff::from_lines(&source, text)
                                .unified_diff()
                                .header(&name, &name)
                                .to_string(),
                        );
                        if write {
                            std::fs::write(&path, text)?;
                            out.push_str(&format!("\nwrote {name}"));
                        }
                    }
                }
                Ok((
                    out,
                    Some(json!({ "changed": r.output.is_some(), "written": write && r.output.is_some() })),
                ))
            }
            other => bail!("unknown tool `{other}`"),
        }
    }

    fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned()?; // notifications get no reply
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "curator", "title": "Curator", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Curator keeps React / React Native files in one standard layout. Use `outline` before reading a large file, `why` before changing a symbol, and `organise` on files you edited."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(name, &args) {
                    Ok((text, structured)) => {
                        let mut r =
                            json!({ "content": [{ "type": "text", "text": text }], "isError": false });
                        if let Some(s) = structured {
                            r["structuredContent"] = s;
                        }
                        r
                    }
                    Err(e) => {
                        json!({ "content": [{ "type": "text", "text": format!("{e:#}") }], "isError": true })
                    }
                })
            }
            _ => Err(json!({ "code": -32601, "message": format!("method not found: {method}") })),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
        })
    }
}

pub fn serve(config: Option<&Path>) -> Result<ExitCode> {
    let root = project_root();
    let server = Server {
        root: std::fs::canonicalize(&root).unwrap_or(root),
        configs: ConfigResolver::new(config).map_err(anyhow::Error::msg)?,
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| server.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(msg) => server.handle(&msg),
            Err(e) => Some(
                json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {e}") } }),
            ),
        };
        if let Some(r) = reply {
            writeln!(stdout, "{r}")?;
            stdout.flush()?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
