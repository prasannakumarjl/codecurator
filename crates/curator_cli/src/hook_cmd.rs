//! After-edit hooks for AI agents (DESIGN §5.4).
//!
//! `curator hook` reads the hook event from stdin — Claude Code `PostToolUse` (`tool_input.file_path`)
//! or Cursor `afterFileEdit` (`file_path`) — curates that file (clean + organise) and moves the ticket
//! notes the agent wrote into `.curator/notes/`. It never blocks the agent: problems go to stderr and the
//! exit code is 0. For Claude Code it adds a line of context when the file changed, so the agent re-reads it.
//!
//! `curator hooks install --claude | --cursor` adds the hook to `.claude/settings.json` /
//! `.cursor/hooks.json`, keeping everything else in those files.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use curator_core::notes::EntryKind;
use curator_core::{ConfigResolver, Passes, Resolved, Severity, curate};
use serde_json::{Value, json};

use crate::notes_cmd::{extract_one, project_root};

const COMMAND: &str = "curator hook";

type AddHook = fn(&mut Value) -> Result<bool>;

fn file_of(event: &Value) -> Option<PathBuf> {
    event
        .pointer("/tool_input/file_path")
        .or_else(|| event.get("file_path"))
        .and_then(Value::as_str)
        .map(PathBuf::from)
}

/// What the hook did to one file.
fn run(event: &Value) -> Result<Option<String>> {
    if let Some(cwd) = event.get("cwd").and_then(Value::as_str) {
        let _ = std::env::set_current_dir(cwd);
    }
    let Some(path) = file_of(event) else {
        return Ok(None);
    };
    if !path.is_file() || !crate::is_candidate(&path) {
        return Ok(None);
    }
    let configs = ConfigResolver::new(None).map_err(anyhow::Error::msg)?;
    let Resolved::Options(settings) = configs.resolve(&path).map_err(anyhow::Error::msg)? else {
        return Ok(None);
    };
    let source = std::fs::read_to_string(&path)?;
    let curated = curate(&path, &source, &settings, Passes::All);
    for f in curated.findings.iter().filter(|f| f.severity != Severity::Info) {
        eprintln!("curator: {}: [{}] {}", path.display(), f.code, f.message);
    }
    let mut done = Vec::new();
    if let Some(text) = &curated.output {
        std::fs::write(&path, text)?;
        done.push("put it in the standard layout and removed unused code".to_owned());
    }
    if let Some(moved) = extract_one(&path, &configs, &[EntryKind::Note])? {
        std::fs::write(&path, &moved.output)?;
        done.push(format!(
            "moved {} ticket note(s) to .curator/notes",
            moved.entries
        ));
    }
    if done.is_empty() {
        return Ok(None);
    }
    let shown = path
        .strip_prefix(project_root())
        .unwrap_or(&path)
        .display()
        .to_string();
    Ok(Some(format!(
        "Curator {} in {shown}; re-read it before editing it again.",
        done.join(" and ")
    )))
}

pub fn hook_cmd() -> Result<ExitCode> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let Ok(event) = serde_json::from_str::<Value>(&input) else {
        eprintln!("curator hook: expected the hook event as JSON on stdin");
        return Ok(ExitCode::SUCCESS);
    };
    match run(&event) {
        Ok(Some(message)) => {
            if event.get("hook_event_name").and_then(Value::as_str) == Some("PostToolUse") {
                let out = json!({ "hookSpecificOutput": { "hookEventName": "PostToolUse", "additionalContext": message } });
                println!("{out}");
            } else {
                eprintln!("{message}");
            }
        }
        Ok(None) => {}
        Err(e) => eprintln!("curator hook: {e:#}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn read_json(path: &Path) -> Result<Value> {
    match std::fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => serde_json::from_str(&t)
            .with_context(|| format!("{} is not valid JSON; not changed", path.display())),
        _ => Ok(json!({})),
    }
}

fn mentions_command(v: &Value) -> bool {
    match v {
        Value::String(s) => s.starts_with(COMMAND),
        Value::Array(a) => a.iter().any(mentions_command),
        Value::Object(o) => o.values().any(mentions_command),
        _ => false,
    }
}

/// Add the Claude Code hook to `settings` (idempotent). Returns whether it changed.
pub fn add_claude(settings: &mut Value) -> Result<bool> {
    let hooks = settings
        .as_object_mut()
        .context("settings must be a JSON object")?
        .entry("hooks")
        .or_insert_with(|| json!({}));
    let list = hooks
        .as_object_mut()
        .context("`hooks` must be an object")?
        .entry("PostToolUse")
        .or_insert_with(|| json!([]));
    if mentions_command(list) {
        return Ok(false);
    }
    list.as_array_mut()
        .context("`hooks.PostToolUse` must be a list")?
        .push(json!({
            "matcher": "Edit|MultiEdit|Write",
            "hooks": [{ "type": "command", "command": COMMAND }]
        }));
    Ok(true)
}

/// Add the Cursor hook to `hooks.json` (idempotent). Returns whether it changed.
pub fn add_cursor(config: &mut Value) -> Result<bool> {
    let obj = config
        .as_object_mut()
        .context("hooks.json must be a JSON object")?;
    obj.entry("version").or_insert(json!(1));
    let list = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("`hooks` must be an object")?
        .entry("afterFileEdit")
        .or_insert_with(|| json!([]));
    if mentions_command(list) {
        return Ok(false);
    }
    list.as_array_mut()
        .context("`hooks.afterFileEdit` must be a list")?
        .push(json!({ "command": COMMAND }));
    Ok(true)
}

pub fn install_cmd(claude: bool, cursor: bool) -> Result<ExitCode> {
    if !claude && !cursor {
        bail!("choose --claude and/or --cursor");
    }
    let top = project_root();
    let targets: Vec<(PathBuf, AddHook)> = [
        (
            claude,
            top.join(".claude/settings.json"),
            add_claude as fn(&mut Value) -> Result<bool>,
        ),
        (cursor, top.join(".cursor/hooks.json"), add_cursor),
    ]
    .into_iter()
    .filter(|(on, _, _)| *on)
    .map(|(_, p, f)| (p, f))
    .collect();
    for (path, add) in targets {
        let mut v = read_json(&path)?;
        let shown = path.strip_prefix(&top).unwrap_or(&path).display().to_string();
        if add(&mut v)? {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, serde_json::to_string_pretty(&v)? + "\n")?;
            println!("added the after-edit hook to {shown}");
        } else {
            println!("{shown} already runs `{COMMAND}`");
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_keeps_other_settings_and_is_idempotent() {
        let mut s = json!({ "permissions": { "allow": ["Bash(ls)"] }, "hooks": { "PostToolUse": [
            { "matcher": "Bash", "hooks": [{ "type": "command", "command": "echo hi" }] }
        ] } });
        assert!(add_claude(&mut s).unwrap());
        assert!(!add_claude(&mut s).unwrap());
        assert_eq!(s["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        assert_eq!(s["permissions"]["allow"][0], "Bash(ls)");
        let mut c = json!({});
        assert!(add_cursor(&mut c).unwrap());
        assert!(!add_cursor(&mut c).unwrap());
        assert_eq!(
            c,
            json!({ "version": 1, "hooks": { "afterFileEdit": [{ "command": "curator hook" }] } })
        );
    }

    #[test]
    fn file_from_either_agent() {
        let claude = json!({ "hook_event_name": "PostToolUse", "tool_input": { "file_path": "/p/a.tsx" } });
        let cursor = json!({ "hook_event_name": "afterFileEdit", "file_path": "/p/b.tsx" });
        assert_eq!(file_of(&claude), Some(PathBuf::from("/p/a.tsx")));
        assert_eq!(file_of(&cursor), Some(PathBuf::from("/p/b.tsx")));
    }
}
