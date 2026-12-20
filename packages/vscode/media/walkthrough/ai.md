# Context for AI agents

**Curator: Share Context with AI Agents** (or `curator ai setup`) writes, for the agents set up in the project:

- **Rules**: the project's layout and conventions in `CLAUDE.md`, `AGENTS.md`, `.cursor/rules/`,
  `.github/copilot-instructions.md`, `.windsurfrules`
- **Codebase map**: `CODEMAP.md` and `.curator/map.json`, every file with its exports and who imports it
- **Folder summaries**: `.curator/summaries/`
- **MCP server**: `curator mcp` in `.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json`
- **After-edit hook**: each file the agent edits is curated again (Claude Code, Cursor)

`curator ai status` shows what is shared. Re-running only updates.
