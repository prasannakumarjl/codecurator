# Curator for VS Code

Runs `curator lsp`: hints when a file is not in the standard layout, Curator's warnings as diagnostics,
CodeLens above symbols with recorded notes (click to read them), and the commands
**Curator: Organise and Clean This File** and **Curator: Show Notes for This File**.

Organise on save (Prettier stays the formatter):

```json
"editor.codeActionsOnSave": { "source.fixAll.curator": "explicit" }
```

Uses the project's own Curator (`npm i -D codecurator`, with npm, pnpm, Yarn or Bun) in a trusted workspace,
else `curator` on `PATH` (one-line installers: https://prasannakumarjl.github.io/codecurator/#install).
`curator.path` or `CURATOR_BIN` override both. Build: `npm install && npm test`;
`npm run package` builds a local `.vsix` (needs `@vscode/vsce`).
