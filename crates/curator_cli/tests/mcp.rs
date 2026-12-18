//! `curator mcp` end to end: one session over stdio in a temporary project (no git).

use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn mcp_session() {
    let dir = std::env::temp_dir().join(format!("curator-mcp-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let file = dir.join("src/Card.tsx");
    std::fs::write(
        &file,
        "import {useState} from 'react';\nimport {gone} from './gone';\n\nexport function Card() {\n  const onPress = () => setOpen(!open);\n  const [open, setOpen] = useState(false);\n  return <B onPress={onPress} />;\n}\n",
    )
    .unwrap();
    let call = |id: u32, name: &str, args: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let msgs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        call(3, "outline", json!({"file": "src/Card.tsx"})),
        call(4, "check", json!({})),
        call(5, "organise", json!({"file": "src/Card.tsx", "write": true})),
        call(6, "check", json!({"paths": ["src"]})),
        call(7, "why", json!({"file": "src/Card.tsx", "symbol": "Card"})),
        call(8, "outline", json!({"file": "../.."})),
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_curator"))
        .arg("mcp")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input: String = msgs.iter().map(|m| format!("{m}\n")).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        replies.len(),
        8,
        "one reply per request, none for the notification"
    );
    let text = |i: usize| {
        replies[i]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "curator");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 7);
    assert!(
        text(2).contains("Card component 4–8\n    handlers 5\n    state & refs 6\n    return 7"),
        "{}",
        text(2)
    );
    assert!(
        text(3).ends_with("1 files checked, 1 would change"),
        "{}",
        text(3)
    );
    assert!(
        text(4).contains("-import {gone} from './gone';") && text(4).ends_with("wrote src/Card.tsx"),
        "{}",
        text(4)
    );
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("useState(false);\n\n  const onPress")
    );
    assert!(
        text(5).ends_with("1 files checked, 0 would change"),
        "{}",
        text(5)
    );
    assert!(text(6).starts_with("No notes"));
    assert_eq!(replies[7]["result"]["isError"], true);
    assert!(text(7).contains("outside the project"), "{}", text(7));
    std::fs::remove_dir_all(&dir).unwrap();
}
