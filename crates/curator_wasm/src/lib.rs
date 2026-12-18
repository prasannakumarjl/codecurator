//! Curator for the browser (DESIGN §8: WASM for the playground).
//!
//! ABI, all byte buffers in the module's memory:
//! - `curator_alloc(len) -> ptr`, `curator_free(ptr, len)`;
//! - `curator_run(ptr, len) -> ptr`: input is JSON `{ path, source, passes?: "all" | "organise" | "clean",
//!   settings?: { organise, clean, notes } }`; the result is a 4-byte little-endian length followed by JSON
//!   `{ output, changed, findings, outline, kind, error }`. Free it with `curator_free(ptr, 4 + length)`.

use std::path::Path;

use curator_core::outline::{outline, render};
use curator_core::{Passes, Settings, curate};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Input {
    path: String,
    source: String,
    #[serde(default)]
    passes: Option<String>,
    #[serde(default)]
    settings: Option<Value>,
}

/// The playground's work, as JSON (also used by tests without WebAssembly).
pub fn run_json(input: &str) -> Value {
    let input: Input = match serde_json::from_str(input) {
        Ok(i) => i,
        Err(e) => return json!({ "error": format!("bad input: {e}") }),
    };
    let mut settings: Settings = match input.settings {
        Some(v) => match serde_json::from_value(v) {
            Ok(s) => s,
            Err(e) => return json!({ "error": format!("settings: {e}") }),
        },
        None => Settings::default(),
    };
    if let Err(e) = settings.prepare() {
        return json!({ "error": format!("settings: {e}") });
    }
    let passes = match input.passes.as_deref().unwrap_or("all") {
        "organise" | "organize" => Passes::Organise,
        "clean" => Passes::Clean,
        _ => Passes::All,
    };
    let path = Path::new(&input.path);
    let r = curate(path, &input.source, &settings, passes);
    let text = r.output.as_deref().unwrap_or(&input.source);
    let o = outline(path, text, &settings.organise);
    json!({
        "changed": r.output.is_some(),
        "output": text,
        "findings": r.findings,
        "kind": o.as_ref().map(|o| o.kind),
        "outline": o.as_ref().map(|o| render(&input.path, o)),
        "error": Value::Null,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn curator_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from `curator_alloc(len)` or a `curator_run` result (`4 + length`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn curator_free(ptr: *mut u8, len: usize) {
    unsafe { drop(Vec::from_raw_parts(ptr, 0, len.max(1))) };
}

/// # Safety
/// `ptr..ptr + len` must be a buffer from `curator_alloc` holding UTF-8 JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn curator_run(ptr: *const u8, len: usize) -> *mut u8 {
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let result = match std::str::from_utf8(bytes) {
        Ok(s) => run_json(s),
        Err(_) => json!({ "error": "input is not UTF-8" }),
    };
    let body = result.to_string().into_bytes();
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    let ptr = out.as_mut_ptr();
    std::mem::forget(out);
    ptr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curates_and_outlines() {
        let v = run_json(&json!({
            "path": "src/Card.tsx",
            "source": "import {useState} from 'react';\nimport {x} from './x';\nexport function Card() {\n  const on = () => set(!v);\n  const [v, set] = useState(false);\n  return <B on={on} />;\n}\n"
        }).to_string());
        assert_eq!(v["changed"], true);
        assert!(!v["output"].as_str().unwrap().contains("./x"));
        assert!(v["outline"].as_str().unwrap().contains("Card component"));
        let bad = run_json(r#"{"path":"a.ts","source":"","settings":{"clean":{"nope":1}}}"#);
        assert!(bad["error"].as_str().unwrap().starts_with("settings:"));
    }
}
