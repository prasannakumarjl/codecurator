# Curator — project context

**Curator** (npm `codecurator`, command `curator`): an instant, zero-config tool that organises, cleans and
documents every file in a React / React Native project into one standard structure. "Prettier formats your
code. Curator curates it." Full design: [docs/DESIGN.md](docs/DESIGN.md) — read it before any work.

## Where this came from

The owner (a React Native developer) has always written components in one fixed order so that, on opening any
file, they know where to look: imports → constants → selectors/dispatch → `useState` → derived values →
`useEffect` → handlers → `render*` functions → `return` → export. The idea grew into a product because people
and AI tools now write code with no shared structure. No code from any other repository is copied here.

## Decisions already made (do not reopen)

- **Standalone.** Own folder and repo.
- **Scope**: generic React + React Native first (all file kinds in DESIGN §5.1), other frameworks in waves.
- **Four parts**: Organise, Clean, Notes/TODOs/graveyard (sidecars anchored to symbols, never line numbers;
  warnings stay inline), AI layer (outline, map, summaries, context packs, rules export, MCP, hooks).
- **Everything configurable**: presets, sections, levels, ignore comments, per-path overrides.
- **Instant**: Rust core on `oxc`, span edits, parallel, cached, LSP for editors. Budgets in DESIGN §9 are
  CI-gated. TypeScript only for thin layers (VS Code, MCP, Prettier/ESLint plugins).
- **Never breaks code**: safety model in DESIGN §7 (barriers, eager/lazy references, stable topo sort,
  `onUnsafeMove: hoist | skip | error`).
- **Release formats**: CLI via npm prebuilt binaries, Prettier plugin, ESLint plugin, VS Code + Open VSX,
  JetBrains, LSP, MCP, Claude Code plugin, rules export, Git/CI hooks, web playground.
- **Name**: Curator. Free (2026-12-18): npm `codecurator`, scope `@codecurator`, `prettier-plugin-curator`,
  `eslint-plugin-curator`, GitHub `codecurator-dev`, domain `codecurator.io`. Rejected: Cleaner/CodeCleaner
  (crowded), Sweeper, Neater, Seiton, Groomer (negative meaning).

## Next step

Wave v0.1 (DESIGN §11). Done: component/hook organiser with the safety
model, import grouping, config file (team hook lists, ignore, overrides, tsconfig aliases), clean rule
`unusedImports` (levels, tsconfig `verbatimModuleSyntax`), CLI (`curator` = clean + organise, `organise`,
`clean`, `check`, `--changed`, `--staged`, `--level`), 46 organise + 16 clean fixtures, corpus checks (DESIGN
§16). top-level layout for every file kind (slices, sagas, tests, stories, routes, types) and class component
members, clean rules (unused locals/state/styles, empty effects, console opt-in, report-only advice), notes
extract / list (TODOs, ticket notes, graveyard sidecars in `.curator/`), Prettier plugin
(`packages/prettier-plugin-curator`, via `curator --stdin-filepath`), rules export (managed block in
AGENTS.md / CLAUDE.md / Cursor / Copilot / Windsurf files), `outline` and MCP server (`curator mcp`: outline,
why, check, organise), benchmark gate (`curator_bench`, `bench/`, CI job `bench`). Wave v0.1 is complete
, incl. empty-handler / UI-string reports, `why` / `notes add` / `restore`, and a Next.js
app (dub) in the corpus and benchmark. v0.2 done locally: `curator map`, `curator context`, after-edit hooks
(`curator hook`, `hooks install`, `packages/claude-code-plugin`), `curator lsp`, `packages/vscode`, playground
(`crates/curator_wasm`, `packages/playground`). v0.3 done locally: theme-token colours (`hardcodedColors`), inline-style extraction (`inlineStyles`),
file-split suggestions (styles move at `aggressive`), `curator report` (score, history), ESLint plugin
(`packages/eslint-plugin-curator`, `--stdin-filepath --json`), GitHub Action (`action.yml`, `--format github`).
v0.4 done locally: `curator unused` (exports, files, dependencies), folder summaries (`curator summaries`, MCP
`summary`), Vue / Svelte packs (`crates/curator_core/src/sfc.rs`), Angular class members (`classes.rs`).
v0.5 done locally: Flutter / SwiftUI / Compose packs (`crates/curator_core/src/native.rs`, tree-sitter, feature
`native-packs`), JetBrains plugin (`packages/jetbrains`, builds with Gradle 8.13 / IC 2024.3.5, headless tests pass, Plugin Verifier
compatible with IC 2024.3.5, IDEA 2026.3.2, Android Studio 2026.2.3; tried by hand in `runIde`).
"later" wave done locally: Python / Java / Kotlin-class / Go packs (`native.rs`), shared presets and community
packs (`presets.rs`, `docs/packs.md`, `packs/`). All planned waves (DESIGN §11) are done.
DESIGN §14 settled 2026-12-18: MIT, Markdown sidecars (no JSON index), default scope `changed` (`--all`,
paths, config `scope` / `base`, `curator init`), `notes extract` never commits, ownership is the owner's.
Release 0.1.0 prepared (2026-12-18): npm launcher `npm/codecurator` + `@codecurator/cli-*` platform packages,
release workflow publishing to GitHub, npm, VS Code, Open VSX and JetBrains after the owner's approval
(`docs/releasing.md`). The owner publishes; never tag or publish without their explicit go.

## Repo and toolchain

- GitHub repo `prasannakumarjl/codecurator`. Local machine setup (git identity, `gh` account, toolchain
  paths) is in `CLAUDE.local.md`, which is not committed.
- Rust from Homebrew `rustup` (keg-only): `export PATH=/opt/homebrew/opt/rustup/bin:$PATH`. Version pinned in
  `rust-toolchain.toml`. Checks: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
- Fixtures: `fixtures/organise/{in-order,out-of-order,unsafe}/<case>/{input,output}.<ext>` (+ `options.json`,
  `report.json`), harness `crates/curator_core/tests/fixtures.rs`; `fixtures/clean/<case>/`, harness
  `tests/clean_fixtures.rs`. v0.1 decisions: DESIGN §16.

## Working rules for this repo

- Local commits are fine. Ask before any push, tag, release, npm publish, domain/org registration or anything
  outward-facing (owner, 2026-12-18).
- Be concise; lead with the answer; say what is covered and what is not.
