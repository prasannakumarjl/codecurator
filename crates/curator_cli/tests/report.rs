//! `curator report`: numbers, JSON shape, history and trend.

use std::process::Command;

use serde_json::Value;

fn report(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_curator"))
        .arg("report")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn report_counts_and_history() {
    let dir = std::env::temp_dir().join(format!("curator-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    // Organised and clean.
    std::fs::write(dir.join("src/a.ts"), "export const a = 1;\n").unwrap();
    // An unused import: clean would change it.
    std::fs::write(
        dir.join("src/b.ts"),
        "import {x} from './x';\n\nexport const b = 2;\n",
    )
    .unwrap();

    let v: Value = serde_json::from_str(&report(&dir, &["--json", "--no-history"])).unwrap();
    assert_eq!(v["report"]["files"], 2);
    assert_eq!(v["report"]["clean"], 1);
    assert_eq!(v["report"]["byRule"]["unused-import"], 1);
    assert!(v["previous"].is_null());
    assert!(!dir.join(".curator/report-history.jsonl").exists());

    let first = report(&dir, &[]);
    assert!(first.contains("Score "), "{first}");
    std::fs::write(dir.join("src/b.ts"), "export const b = 2;\n").unwrap();
    let second = report(&dir, &[]);
    assert!(second.contains("since "), "{second}");
    let history = std::fs::read_to_string(dir.join(".curator/report-history.jsonl")).unwrap();
    assert_eq!(history.lines().count(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
