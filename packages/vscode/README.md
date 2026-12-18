# Curator for VS Code

Runs `curator lsp`: hints when a file is not in the standard layout, Curator's warnings as diagnostics,
CodeLens above symbols with recorded notes (click to read them), and the commands
**Curator: Organise and Clean This File** and **Curator: Show Notes for This File**.

Organise on save (Prettier stays the formatter):

```json
"editor.codeActionsOnSave": { "source.fixAll.curator": "explicit" }
```

Needs the `curator` binary (`curator.path`, `CURATOR_BIN`, or `PATH`). Build: `npm install && npm test`;
`npm run package` builds a local `.vsix` (needs `@vscode/vsce`).
