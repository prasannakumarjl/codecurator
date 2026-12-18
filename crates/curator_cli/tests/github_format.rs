//! `curator check --format github`: workflow annotations.

use std::process::Command;

#[test]
fn check_prints_annotations() {
    let dir = std::env::temp_dir().join(format!("curator-gh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("curator.config.json"),
        r#"{ "clean": { "rules": { "lintSuppressions": "report" } } }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/a.ts"),
        "export const a = 1;\n\n// eslint-disable-next-line\nexport const b = 2;\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/b.ts"),
        "import {x} from './x';\nexport const c = 3;\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_curator"))
        .args(["check", "--format", "github", "src"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!out.status.success());
    assert!(
        text.contains("::warning file=src/a.ts,line=3,title=curator lint-suppression::"),
        "{text}"
    );
    assert!(
        text.contains("::error file=src/b.ts,line=1,title=not curated::Curator would change this file"),
        "{text}"
    );
    assert!(text.contains("%0A-import {x} from './x';"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
