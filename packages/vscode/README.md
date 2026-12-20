# Curator for VS Code

**Prettier formats your code. Curator curates it.** One standard layout for every file, unused code removed
only when it is safe, TODOs and history next to the code, and a map of your project for AI agents.

- **Curator: Organise and Clean This File**, or on save (Prettier stays the formatter):
  `"editor.codeActionsOnSave": { "source.fixAll.curator": "explicit" }`
- Hints when a file is not in the standard layout, and Curator's warnings, as diagnostics.
- A CodeLens above symbols with recorded notes and history: **Curator: Show Notes for This File**.
- **Curator: Share Context with AI Agents**: gives Claude Code, Cursor, Copilot, Windsurf and AGENTS.md agents
  the project's rules, a codebase map (`CODEMAP.md`), folder summaries, the `curator` MCP server and an
  after-edit hook, so they have it from their first session. Offered when you open a project that has an
  agent set up.
- **Curator: Get Started** opens a short walkthrough.

## Set it up with a prompt

**Curator: Copy Setup Prompt for AI Agents** copies a prompt for Claude Code, Cursor, Copilot or any coding
agent: it installs the CLI, writes `curator.config.json`, shares Curator's context with your agents and shows
what would change, without changing source files until you say so. Prompts for every install type:
https://github.com/prasannakumarjl/codecurator/blob/main/docs/setup-prompts.md

## The CLI

Uses the project's own Curator (`npm i -D codecurator`, with npm, pnpm, Yarn or Bun) in a trusted workspace,
else `curator` on `PATH` (one-line installers: https://prasannakumarjl.github.io/codecurator/#install).
`curator.path` or `CURATOR_BIN` override both. Build: `npm install && npm test`;
`npm run package` builds a local `.vsix` (needs `@vscode/vsce`).
