# Curator plugin for Claude Code

Bundles three things (needs the `curator` binary on `PATH`):

- `hooks/hooks.json`: after every `Edit` / `MultiEdit` / `Write`, `curator hook` curates the file and moves ticket
  notes Claude wrote to `.curator/notes/` (never blocks; tells Claude to re-read a file it changed);
- `.mcp.json`: the `curator mcp` server (`outline`, `map`, `context`, `why`, `check`, `organise`);
- `skills/curator`: the layout and when to use the tools.

Local install for testing: `claude --plugin-dir packages/claude-code-plugin`. Without the plugin:
`curator hooks install --claude` and `claude mcp add curator -- curator mcp`.
