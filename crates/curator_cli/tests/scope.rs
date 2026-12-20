//! Default scope (DESIGN §14.3): without paths, only changed files; `--all`, paths and `"scope"` widen it.

use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_curator"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        // Whatever the developer's own git config says about signing.
        .args([
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn changed_by_default_all_on_request() {
    let dir = std::env::temp_dir().join(format!("curator-scope-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let messy = "import {b} from './b';\nexport const a = 1;\n";
    std::fs::write(dir.join("src/old.ts"), messy).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "base"]);
    git(&dir, &["checkout", "-qb", "feature"]);
    std::fs::write(dir.join("src/new.ts"), messy).unwrap();

    // No paths: only the new file, and the summary says why.
    let out = run(&dir, &["check"]);
    assert!(out.contains("1 files checked"), "{out}");
    assert!(out.contains("changed files only (scope)"), "{out}");
    // --all, or naming a folder: every file.
    assert!(run(&dir, &["check", "--all"]).contains("2 files checked"));
    assert!(run(&dir, &["check", "src"]).contains("2 files checked"));
    // The config can make `all` the default.
    std::fs::write(dir.join("curator.config.json"), r#"{ "scope": "all" }"#).unwrap();
    assert!(run(&dir, &["check"]).contains("2 files checked"));
    std::fs::write(dir.join("curator.config.json"), r#"{ "scope": "everything" }"#).unwrap();
    assert!(run(&dir, &["check"]).contains("scope: expected"));
    std::fs::remove_dir_all(&dir).unwrap();

    // Outside git: every file, with a note.
    let plain = std::env::temp_dir().join(format!("curator-scope-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&plain);
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("a.ts"), messy).unwrap();
    let out = run(&plain, &["check"]);
    assert!(
        out.contains("1 files checked") && out.contains("not a git repository"),
        "{out}"
    );
    std::fs::remove_dir_all(&plain).unwrap();
}

#[test]
fn init_writes_config_once() {
    let dir = std::env::temp_dir().join(format!("curator-init-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("package.json"),
        r#"{ "dependencies": { "react-native": "0.76", "react": "18", "zustand": "5" } }"#,
    )
    .unwrap();
    let out = run(&dir, &["init", "--base", "develop"]);
    assert!(out.contains("react, react-native, zustand"), "{out}");
    let text = std::fs::read_to_string(dir.join("curator.config.json")).unwrap();
    assert!(
        text.contains(r#""scope": "changed""#) && text.contains(r#""base": "develop""#),
        "{text}"
    );
    // The written file is a valid configuration that check accepts.
    let out = run(&dir, &["check", "--all"]);
    assert!(!out.contains("error"), "{out}");
    // A second init refuses to overwrite.
    let out = run(&dir, &["init"]);
    assert!(out.contains("already exists"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
