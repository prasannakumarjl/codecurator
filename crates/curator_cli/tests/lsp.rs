//! `curator lsp` end to end over stdio.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn send(w: &mut impl Write, v: Value) {
    let body = v.to_string();
    write!(w, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    w.flush().unwrap();
}

fn recv(r: &mut BufReader<ChildStdout>) -> Value {
    let mut len = 0;
    loop {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse().unwrap();
        }
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf).unwrap();
    serde_json::from_slice(&buf).unwrap()
}

#[test]
fn lsp_session() {
    let dir = std::env::temp_dir().join(format!("curator-lsp-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join(".curator/notes/src")).unwrap();
    std::fs::write(
        dir.join(".curator/notes/src/Card.notes.md"),
        "# src/Card.tsx\n\n## Card\n\n- ABC-1 · 2026-01-01 · abc1234 — moved totals\n- ABC-2 · 2026-01-02 · def5678 — rounding\n",
    )
    .unwrap();
    let text = "import {useState} from 'react';\nimport {gone} from './gone';\n\nexport function Card() {\n  const onPress = () => setOpen(!open);\n  const [open, setOpen] = useState(false);\n  return <B onPress={onPress} />;\n}\n";
    let path = dir.join("src/Card.tsx");
    std::fs::write(&path, text).unwrap();
    let uri = format!("file://{}", std::fs::canonicalize(&path).unwrap().display());

    let mut child = Command::new(env!("CARGO_BIN_EXE_curator"))
        .arg("lsp")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut w = child.stdin.take().unwrap();
    let mut r = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut w,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
    );
    let init = recv(&mut r);
    assert_eq!(init["result"]["serverInfo"]["name"], "curator");
    send(
        &mut w,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    send(
        &mut w,
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {"uri": uri, "languageId": "typescriptreact", "version": 1, "text": text}}}),
    );
    let diags = recv(&mut r);
    assert_eq!(diags["method"], "textDocument/publishDiagnostics");
    assert_eq!(diags["params"]["diagnostics"][0]["code"], "not-curated");

    send(
        &mut w,
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/codeAction",
        "params": {"textDocument": {"uri": uri}, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                   "context": {"diagnostics": [], "only": ["source.fixAll"]}}}),
    );
    let actions = recv(&mut r);
    let list = actions["result"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{actions}");
    let new_text = list[0]["edit"]["changes"][&uri][0]["newText"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!new_text.contains("./gone") && new_text.contains("useState(false);\n\n  const onPress"));

    send(
        &mut w,
        json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/codeLens", "params": {"textDocument": {"uri": uri}}}),
    );
    let lens = recv(&mut r);
    assert_eq!(lens["result"][0]["command"]["title"], "📝 Card: 2 notes");
    assert_eq!(lens["result"][0]["range"]["start"]["line"], 3);

    send(
        &mut w,
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": new_text}]}}),
    );
    let diags = recv(&mut r);
    assert_eq!(
        diags["params"]["diagnostics"],
        json!([]),
        "curated text has nothing to report"
    );

    send(
        &mut w,
        json!({"jsonrpc": "2.0", "id": 4, "method": "curator/why", "params": {"uri": uri, "symbol": "Card"}}),
    );
    let why = recv(&mut r);
    assert!(why["result"].as_str().unwrap().contains("ABC-2"));

    send(&mut w, json!({"jsonrpc": "2.0", "id": 5, "method": "shutdown"}));
    assert_eq!(recv(&mut r)["id"], 5);
    send(&mut w, json!({"jsonrpc": "2.0", "method": "exit"}));
    assert!(child.wait().unwrap().success());
    std::fs::remove_dir_all(&dir).unwrap();
}
