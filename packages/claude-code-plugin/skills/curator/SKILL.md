---
name: curator
description: Use when reading, writing or reviewing React / React Native code in a project that uses Curator (a curator.config.json, .curator/ folder or "Code layout (Curator)" rules). Explains the file layout so code is written in place, and how to look up a file's sections, a symbol's history or a ticket before changing code.
---

# Working in a Curator project

Curator keeps every file in one layout. Write code in that order so the after-edit hook has nothing to move.

**Inside components and hooks:** props → routing & context → store → server data → state & refs → derived →
effects → handlers → `render*` functions → `return`. A statement always stays below what it uses.

**Files:** types → constants → helpers → exported functions → components / hooks (`Props` type directly above,
statics and `memo` wrappers directly below) → styles → exports. Imports: react → packages → aliases → relative →
styles → assets, a blank line between groups.

**Before reading a large file**, call the `outline` tool (or `curator outline <file>`) and read only the line
ranges you need. **Before changing a symbol**, call `why` (`curator why <file> <symbol>`): past fixes and
their tickets live in `.curator/notes/`, not in comments. **Starting a ticket**, call `context` with its id.
To find where something lives, use `map` before searching.

**Comments:** do not leave commented-out code or history comments ("ABC-123: changed X because …"); the hook
moves ticket comments to `.curator/notes/`. Keep warnings ("never call this before …") next to the code.

After editing, the hook curates the file; if it reports a change, re-read the file before the next edit.
`curator check <paths>` shows what would change without writing.
