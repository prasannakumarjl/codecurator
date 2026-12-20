//! `curator ai status | setup`: find the AI agents set up in a project and share Curator's context with
//! them in one step: rules (layout and conventions), the codebase map (`CODEMAP.md`,
//! `.curator/map.json`), folder summaries, the MCP server and the after-edit hook. Everything is written
//! into the project, so an agent has it from its first session. Re-running only updates.

use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use curator_core::rules::Target;
use curator_core::{ConfigResolver, Resolved};
use serde_json::{Value, json};

use crate::hook_cmd::{add_claude, add_cursor};
use crate::notes_cmd::project_root;

/// The setup prompt for coding agents (`curator ai prompt`; the same text is in the editors and the docs).
pub const SETUP_PROMPT: &str = include_str!("../../../docs/setup-prompt.md");

/// An agent Curator can share context with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Cursor,
    Copilot,
    Windsurf,
    /// `AGENTS.md`: Codex, Jules, Aider, Zed, … and the fallback for any agent.
    Agents,
}

impl Agent {
    pub const ALL: [Agent; 5] = [
        Agent::Claude,
        Agent::Cursor,
        Agent::Copilot,
        Agent::Windsurf,
        Agent::Agents,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Cursor => "cursor",
            Agent::Copilot => "copilot",
            Agent::Windsurf => "windsurf",
            Agent::Agents => "agents",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Cursor => "Cursor",
            Agent::Copilot => "GitHub Copilot",
            Agent::Windsurf => "Windsurf",
            Agent::Agents => "AGENTS.md agents",
        }
    }

    fn parse(s: &str) -> Option<Agent> {
        Agent::ALL.into_iter().find(|a| a.id() == s)
    }

    /// Files or folders that show the agent is set up in the project.
    fn markers(self) -> &'static [&'static str] {
        match self {
            Agent::Claude => &["CLAUDE.md", ".claude", ".mcp.json"],
            Agent::Cursor => &[".cursor", ".cursorrules"],
            Agent::Copilot => &[
                ".github/copilot-instructions.md",
                ".github/instructions",
                ".vscode/mcp.json",
            ],
            Agent::Windsurf => &[".windsurfrules", ".windsurf"],
            Agent::Agents => &["AGENTS.md"],
        }
    }

    fn rules(self) -> Target {
        match self {
            Agent::Claude => Target::Claude,
            Agent::Cursor => Target::Cursor,
            Agent::Copilot => Target::Copilot,
            Agent::Windsurf => Target::Windsurf,
            Agent::Agents => Target::Agents,
        }
    }

    /// Project-level MCP configuration: file and the key holding the servers. Windsurf and Codex only
    /// read a configuration in the user's home, which a project setup does not touch.
    fn mcp(self) -> Option<(&'static str, &'static str)> {
        match self {
            Agent::Claude => Some((".mcp.json", "mcpServers")),
            Agent::Cursor => Some((".cursor/mcp.json", "mcpServers")),
            Agent::Copilot => Some((".vscode/mcp.json", "servers")),
            Agent::Windsurf | Agent::Agents => None,
        }
    }
}

/// Agents set up in `root`, in a stable order (`AGENTS.md` agents only when the file exists).
pub fn detect(root: &Path) -> Vec<Agent> {
    Agent::ALL
        .into_iter()
        .filter(|a| a.markers().iter().any(|m| root.join(m).exists()))
        .collect()
}

/// What `setup` shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Rules,
    Map,
    Summaries,
    Mcp,
    Hooks,
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Rules, Part::Map, Part::Summaries, Part::Mcp, Part::Hooks];

    fn id(self) -> &'static str {
        match self {
            Part::Rules => "rules",
            Part::Map => "map",
            Part::Summaries => "summaries",
            Part::Mcp => "mcp",
            Part::Hooks => "hooks",
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Part::Rules => "rules: the project's layout and conventions in each agent's instructions file",
            Part::Map => {
                "map: CODEMAP.md and .curator/map.json (files, components, exports, who imports what)"
            }
            Part::Summaries => "summaries: one page per folder in .curator/summaries/",
            Part::Mcp => {
                "mcp: the `curator mcp` server (outline, map, summary, context, why, check, organise)"
            }
            Part::Hooks => "hooks: curate each file after the agent edits it (Claude Code, Cursor)",
        }
    }
}

/// The MCP server entry written into project configurations: `npx` finds the project's own
/// `codecurator`, else fetches it, so it works for everyone who clones the project.
fn mcp_entry(agent: Agent) -> Value {
    let mut e = json!({ "command": "npx", "args": ["-y", "codecurator", "mcp"] });
    if agent == Agent::Copilot {
        e["type"] = json!("stdio");
    }
    e
}

fn read_json(path: &Path) -> Result<Value> {
    match std::fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => serde_json::from_str(&t)
            .with_context(|| format!("{} is not valid JSON; not changed", path.display())),
        _ => Ok(json!({})),
    }
}

/// Add the `curator` server under `key` (idempotent: an existing `curator` entry is kept as it is).
pub fn add_mcp(config: &mut Value, key: &str, entry: Value) -> Result<bool> {
    let servers = config
        .as_object_mut()
        .context("the MCP configuration must be a JSON object")?
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("`{key}` must be an object"))?;
    if servers.contains_key("curator") {
        return Ok(false);
    }
    servers.insert("curator".into(), entry);
    Ok(true)
}

fn mcp_configured(root: &Path, agent: Agent) -> bool {
    agent.mcp().is_some_and(|(file, key)| {
        read_json(&root.join(file))
            .ok()
            .and_then(|v| v.get(key).and_then(|s| s.get("curator")).cloned())
            .is_some()
    })
}

fn notes_root(root: &Path, configs: &ConfigResolver) -> String {
    match configs.resolve(&root.join("index.tsx")) {
        Ok(Resolved::Options(o)) => o.notes.root.clone(),
        _ => ".curator".into(),
    }
}

/// The "Project context" section of the rules, naming only what exists in the project, so an agent is
/// pointed at the map, the summaries and the MCP tools before it starts reading files.
pub fn context_section(root: &Path, notes: &str) -> Option<String> {
    let map = root.join("CODEMAP.md").is_file();
    let summaries = root.join(notes).join("summaries").is_dir();
    let mcp = Agent::ALL.into_iter().any(|a| mcp_configured(root, a));
    if !map && !summaries && !mcp {
        return None;
    }
    let mut s = String::from("### Project context (Curator)\n\nBefore reading files to find your way:\n\n");
    if map {
        s.push_str(
            "- `CODEMAP.md`: every file with its kind, components, hooks, exports and who imports it \
             (`.curator/map.json` has the same as JSON). A snapshot: `curator map --markdown` refreshes it.\n",
        );
    }
    if summaries {
        s.push_str(&format!(
            "- `{notes}/summaries/<folder>.md`: what a folder holds, who uses it and what it needs.\n"
        ));
    }
    s.push_str(
        "- `curator outline <file>`: a file's sections with line ranges; open only the range you need.\n\
         - `curator why <file> <Symbol>`: notes, TODOs and history for a symbol; read before changing it.\n\
         - `curator context <TICKET>`: everything about a ticket in one read.\n",
    );
    if mcp {
        s.push_str(
            "- The same answers, always current, from the `curator` MCP server: tools `outline`, `map`, \
             `summary`, `context`, `why`, `check`, `organise`.\n",
        );
    }
    Some(s)
}

/// What is shared already, per part.
fn shared(root: &Path, notes: &str, agents: &[Agent]) -> Vec<(Part, bool)> {
    let rules = agents.iter().all(|a| {
        std::fs::read_to_string(root.join(a.rules().path())).is_ok_and(|t| {
            t.contains("<!-- curator:start")
                || (a.rules() == Target::Claude && curator_core::rules::imports_agents(&t))
        })
    }) && !agents.is_empty();
    let mcp_agents: Vec<_> = agents.iter().filter(|a| a.mcp().is_some()).collect();
    let hook_agents: Vec<_> = agents
        .iter()
        .filter(|a| matches!(a, Agent::Claude | Agent::Cursor))
        .collect();
    let hooked = |a: &Agent| {
        let file = if *a == Agent::Claude {
            ".claude/settings.json"
        } else {
            ".cursor/hooks.json"
        };
        std::fs::read_to_string(root.join(file)).is_ok_and(|t| t.contains("curator hook"))
    };
    vec![
        (Part::Rules, rules),
        (
            Part::Map,
            root.join("CODEMAP.md").is_file() && root.join(notes).join("map.json").is_file(),
        ),
        (Part::Summaries, root.join(notes).join("summaries").is_dir()),
        (
            Part::Mcp,
            !mcp_agents.is_empty() && mcp_agents.iter().all(|a| mcp_configured(root, **a)),
        ),
        (
            Part::Hooks,
            !hook_agents.is_empty() && hook_agents.iter().all(|a| hooked(a)),
        ),
    ]
}

fn applicable(part: Part, agents: &[Agent]) -> bool {
    match part {
        Part::Mcp => agents.iter().any(|a| a.mcp().is_some()),
        Part::Hooks => agents.iter().any(|a| matches!(a, Agent::Claude | Agent::Cursor)),
        _ => true,
    }
}

/// `curator ai status [--json]`: agents found and what is shared with them.
pub fn status_cmd(configs: &ConfigResolver, as_json: bool) -> Result<ExitCode> {
    let root = project_root();
    let notes = notes_root(&root, configs);
    let agents = detect(&root);
    let parts: Vec<(Part, bool)> = shared(&root, &notes, &agents)
        .into_iter()
        .filter(|(p, _)| applicable(*p, &agents))
        .collect();
    let complete = !agents.is_empty() && parts.iter().all(|(_, s)| *s);
    if as_json {
        let doc = json!({
            "agents": agents.iter().map(|a| json!({ "id": a.id(), "label": a.label() })).collect::<Vec<_>>(),
            "shared": parts.iter().filter(|(_, s)| *s).map(|(p, _)| p.id()).collect::<Vec<_>>(),
            "missing": parts.iter().filter(|(_, s)| !*s).map(|(p, _)| p.id()).collect::<Vec<_>>(),
            "complete": complete,
        });
        println!("{}", serde_json::to_string_pretty(&doc)?);
        return Ok(ExitCode::SUCCESS);
    }
    if agents.is_empty() {
        println!(
            "no AI agent set up in {} (CLAUDE.md, .cursor, .github/copilot-instructions.md, .windsurfrules, AGENTS.md)",
            root.display()
        );
        println!("`curator ai setup --agent claude` (or cursor, copilot, windsurf, agents) sets one up");
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "agents: {}",
        agents.iter().map(|a| a.label()).collect::<Vec<_>>().join(", ")
    );
    for (p, s) in &parts {
        println!("  {} {}", if *s { "✓" } else { "·" }, p.describe());
    }
    if !complete {
        println!("`curator ai setup` shares the rest");
    }
    Ok(ExitCode::SUCCESS)
}

pub struct SetupArgs<'a> {
    pub agents: &'a [String],
    pub only: &'a [String],
    pub skip: &'a [String],
    pub yes: bool,
    pub dry_run: bool,
}

fn ask(question: &str) -> bool {
    print!("{question} [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    !matches!(line.trim().to_lowercase().as_str(), "n" | "no")
}

/// `curator ai setup`: share Curator's context with the project's agents.
pub fn setup_cmd(configs: &ConfigResolver, args: &SetupArgs) -> Result<ExitCode> {
    let root = project_root();
    let mut agents: Vec<Agent> = Vec::new();
    for name in args.agents {
        let Some(a) = Agent::parse(name) else {
            bail!("unknown agent `{name}` (use claude, cursor, copilot, windsurf, agents)");
        };
        if !agents.contains(&a) {
            agents.push(a);
        }
    }
    if agents.is_empty() {
        agents = detect(&root);
    }
    if agents.is_empty() {
        println!(
            "no AI agent set up here; name one: `curator ai setup --agent claude` (or cursor, copilot, windsurf, agents)"
        );
        return Ok(ExitCode::SUCCESS);
    }
    // `AGENTS.md` is read by most agents: always written along with the others.
    if !agents.contains(&Agent::Agents) {
        agents.push(Agent::Agents);
    }
    let pick = |list: &[String]| -> Result<Vec<Part>> {
        list.iter()
            .flat_map(|s| s.split(','))
            .map(|s| {
                Part::ALL
                    .into_iter()
                    .find(|p| p.id() == s.trim())
                    .with_context(|| format!("unknown part `{s}` (use rules, map, summaries, mcp, hooks)"))
            })
            .collect()
    };
    let only = pick(args.only)?;
    let skip = pick(args.skip)?;
    let parts: Vec<Part> = Part::ALL
        .into_iter()
        .filter(|p| (only.is_empty() || only.contains(p)) && !skip.contains(p) && applicable(*p, &agents))
        .collect();

    let named: Vec<&str> = agents
        .iter()
        .filter(|a| **a != Agent::Agents)
        .map(|a| a.label())
        .collect();
    println!(
        "Share Curator's context with {} so they have it from the start:",
        if named.is_empty() {
            "AGENTS.md agents".to_owned()
        } else {
            named.join(", ")
        }
    );
    for p in &parts {
        println!("  · {}", p.describe());
    }
    if agents.contains(&Agent::Windsurf) && parts.contains(&Part::Mcp) {
        println!(
            "  (Windsurf reads MCP servers only from ~/.codeium/windsurf/mcp_config.json: add `npx -y codecurator mcp` there)"
        );
    }
    if args.dry_run {
        return Ok(ExitCode::SUCCESS);
    }
    if !args.yes {
        if !std::io::stdin().is_terminal() {
            println!("run `curator ai setup --yes` to write these files");
            return Ok(ExitCode::SUCCESS);
        }
        if !ask("Share?") {
            println!("nothing written");
            return Ok(ExitCode::SUCCESS);
        }
    }

    // The map and summaries first: the rules then point at them.
    if parts.contains(&Part::Map) {
        let _ = crate::map_cmd::map_cmd(&[], configs, true, false)?;
    }
    // `curator map` writes the summaries itself when `ai.folderSummaries` is on.
    let map_wrote_summaries = parts.contains(&Part::Map)
        && matches!(configs.resolve(&root.join("index.tsx")), Ok(Resolved::Options(o)) if o.ai.folder_summaries);
    if parts.contains(&Part::Summaries) && !map_wrote_summaries {
        let _ = crate::map_cmd::summaries_cmd(&[], configs, false)?;
    }
    if parts.contains(&Part::Summaries) {
        // A project with no source folders yet still counts as shared (and is filled on the next run).
        let dir = root.join(notes_root(&root, configs)).join("summaries");
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    if parts.contains(&Part::Mcp) {
        for a in &agents {
            let Some((file, key)) = a.mcp() else { continue };
            let path = root.join(file);
            let mut v = read_json(&path)?;
            if add_mcp(&mut v, key, mcp_entry(*a))? {
                write_json(&path, &v)?;
                println!("added the curator MCP server to {file}");
            } else {
                println!("{file} already has the curator MCP server");
            }
        }
    }
    if parts.contains(&Part::Hooks) {
        for a in &agents {
            let (file, add): (&str, fn(&mut Value) -> Result<bool>) = match a {
                Agent::Claude => (".claude/settings.json", add_claude),
                Agent::Cursor => (".cursor/hooks.json", add_cursor),
                _ => continue,
            };
            let path = root.join(file);
            let mut v = read_json(&path)?;
            if add(&mut v)? {
                write_json(&path, &v)?;
                println!("added the after-edit hook to {file}");
            } else {
                println!("{file} already runs `curator hook`");
            }
        }
    }
    if parts.contains(&Part::Rules) {
        let targets: Vec<String> = agents.iter().map(|a| a.id().to_owned()).collect();
        let _ = crate::rules_cmd::export_cmd(configs, &targets, false)?;
    }
    println!("done: agents now start with Curator's map, rules and tools (`curator ai status` shows it)");
    Ok(ExitCode::SUCCESS)
}

fn write_json(path: &PathBuf, v: &Value) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, serde_json::to_string_pretty(v)? + "\n")
        .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_is_the_same_everywhere() {
        let all = include_str!("../../../docs/setup-prompts.md");
        let readme = include_str!("../../../README.md");
        let body: String = SETUP_PROMPT.trim_end().to_owned();
        assert!(
            all.contains(&body),
            "docs/setup-prompts.md must contain docs/setup-prompt.md"
        );
        assert!(
            readme.contains(&body),
            "README.md must contain docs/setup-prompt.md"
        );
    }

    #[test]
    fn mcp_entry_is_added_once_and_keeps_other_servers() {
        let mut v = json!({ "mcpServers": { "other": { "command": "x" } } });
        assert!(add_mcp(&mut v, "mcpServers", mcp_entry(Agent::Claude)).unwrap());
        assert!(!add_mcp(&mut v, "mcpServers", mcp_entry(Agent::Claude)).unwrap());
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["curator"]["args"][2], "mcp");
        let mut c = json!({});
        add_mcp(&mut c, "servers", mcp_entry(Agent::Copilot)).unwrap();
        assert_eq!(c["servers"]["curator"]["type"], "stdio");
    }

    #[test]
    fn detects_agents_from_their_files() {
        let dir = std::env::temp_dir().join(format!("curator-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".cursor")).unwrap();
        std::fs::write(dir.join("CLAUDE.md"), "# x\n").unwrap();
        assert_eq!(detect(&dir), vec![Agent::Claude, Agent::Cursor]);
        assert!(context_section(&dir, ".curator").is_none());
        std::fs::write(dir.join("CODEMAP.md"), "# Code map\n").unwrap();
        let s = context_section(&dir, ".curator").unwrap();
        assert!(s.contains("CODEMAP.md") && !s.contains("MCP server"));
        std::fs::write(
            dir.join(".mcp.json"),
            r#"{"mcpServers":{"curator":{"command":"npx"}}}"#,
        )
        .unwrap();
        assert!(context_section(&dir, ".curator").unwrap().contains("MCP server"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
