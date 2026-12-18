# Curator — Design Spec

> **Prettier formats your code. Curator curates it.**

Status: draft v0.1 · 2026-12-18

---

## 1. What it is

An instant, zero-config tool that **organises, cleans and documents** every file in a React or React Native
project into one standard structure. It never breaks code, every rule can be configured, and it ships as a CLI,
a Prettier plugin, editor extensions and AI tooling. Code reads the same whether a person or an AI wrote it.

A *curator* looks after a collection: arranges it, removes what does not belong, writes the labels beside
each piece (not on it), and guides visitors. Curator does the same for a codebase:

| A curator… | Curator… |
|---|---|
| arranges the collection | **Organise** — one standard order inside every file |
| removes what does not belong | **Clean** — unused imports, styles, variables, logs, commented-out code |
| writes labels beside the piece | **Notes** — ticket history kept in sidecar files, linked to each function |
| guides visitors | **AI layer** — outline, map, folder summaries, context packs, rules, MCP |

## 2. The problem

Measured on a real 2,280-file production React Native app (tests excluded):

| Symptom | Count |
|---|---|
| Comment lines that are ticket history (`// PROJ-123 fixed …`) | 3,216 in 439 files; 416 in one saga |
| Commented-out code lines | 605 |
| Hardcoded hex colours | 1,143 |
| Lint suppressions | 351 |
| Inline style objects | 168 |
| TODO / FIXME / HACK | 96 |
| `console.log` / `debugger` | 86 |
| Files over 500 lines / over 1,500 lines | 275 / 60 |

Plus: imports in no order (one screen has ~60 mixed imports), and components that lay out hooks, effects and
handlers differently in every file. AI assistants make this worse: each tool writes in its own order.

Cost: slower reading and review, style comments in PRs, slower onboarding, and more tokens + more misleading
context for AI agents.

## 3. Goals and non-goals

**Goals**
- One predictable layout per file kind, so a reader knows where to look before reading.
- Remove clutter safely; move history out of the code without losing it.
- Make codebases cheaper and less error-prone for AI to read and edit.
- Feel instant (see §9).
- Zero-config by default; **everything configurable**.

**Non-goals**
- Not a formatter of whitespace/quotes — that stays with Prettier / Biome.
- Not a bug finder or type checker.
- Never changes runtime behaviour. If a change cannot be proven safe, Curator reports instead of fixing.
- Does not reorder legacy files unless asked (default scope is new and changed files).

## 4. Principles

1. **Never break code.** Every move is checked against a dependency graph (§7).
2. **Instant.** Native core; single parse per file; parallel; cached.
3. **Zero-config, fully configurable.** Detect the stack from `package.json`; a config file only overrides.
4. **Small diffs.** Stable ordering inside sections; no reprinting of untouched code.
5. **Out of the code, not out of reach.** History, TODOs and removed code move beside the code, linked by symbol.
6. **No footprint unless invited.** Runs from the user's machine; nothing required inside a repo.

## 5. Features

### 5.1 Organise

Reorders top-level statements and component bodies into sections. Order inside a section is kept (stable
sort) unless `sortWithinSection` is set.

**Imports (every file)** — groups, separated by a blank line:

```
directives ('use client' / 'use server')      ← always first, never moved
side-effect imports (import 'x')               ← barriers: never moved, nothing crosses them
react / react-native
third-party packages
project aliases (configurable patterns)
relative (./ ../)
styles
assets
```

Duplicate imports from one module are merged.

**Function component / custom hook (default order)**

| # | Section | Default members |
|---|---|---|
| 1 | routing & context | `useNavigation` `useRoute` `useRouter` `useParams` `useSearchParams` `useLocalSearchParams` `useIsFocused` `useContext` `useTheme` `useTranslation` `useSafeAreaInsets` `useWindowDimensions` `useColorScheme` |
| 2 | store | `useSelector` `useDispatch` `useAppSelector` Zustand `use*Store` Jotai `useAtom*` Recoil MobX |
| 3 | server data | `useQuery` `useMutation` `useInfiniteQuery` RTK Query hooks `useSWR` Apollo `useForm` |
| 4 | state & refs | `useState` `useReducer` `useRef` `useTransition` `useActionState` `useOptimistic` `useSharedValue` |
| 5 | derived | plain `const` values, `useMemo`, `useAnimatedStyle`, `useDerivedValue`, `Platform.select`, gesture definitions |
| 6 | effects | `useEffect` `useLayoutEffect` `useInsertionEffect` `useFocusEffect` `useAnimatedReaction` `useImperativeHandle` |
| 7 | handlers | `on*` / `handle*` functions, `useCallback`, worklets, `keyExtractor`, gesture callbacks |
| 8 | render functions | `render*`, `ListHeaderComponent`-style inline components, `renderItem` |
| 9 | return | JSX (or the returned object, for hooks) |

Around the component: `Props` types directly above it; after it `displayName`, `propTypes`, `defaultProps`,
static `options`, compound members (`Card.Header = …`), then wrappers (`memo`, `forwardRef`, `connect`, HOCs),
then the export.

Unknown custom hooks go to a configurable section (default: routing & context).

**Other file kinds** (detected by content first, then filename, then config — §6.3):

| Kind | Layout |
|---|---|
| Class component | statics → constructor / `state` → lifecycle in React call order → handlers → `render*` methods → `render()` → `mapStateToProps` → `mapDispatchToProps` → export / `connect` |
| Redux action creators | one exported creator after another (A–Z optional) |
| Action types | single constants object, kept as is |
| Reducer | `INITIAL_STATE` → private helpers → reducer (`case` order never changed) |
| Redux Toolkit slice | initial state → slice → exported actions → selectors → default export |
| RTK Query API | base query → api definition → exported hooks |
| Saga | worker sagas → helper generators → watcher / root saga → export |
| Thunks | helpers → exported thunks |
| Selectors | base selectors → derived selectors (dependency-ordered) → exports |
| Zustand / Jotai / Recoil | types → atoms / store creation → selectors / actions → exports |
| TanStack Query | query-key factory → fetchers → hooks |
| Zod / Yup schemas | base schemas → composed schemas → inferred types |
| Context | `createContext` → Provider (component layout) → `use*Context` hook → exports |
| Styles (`StyleSheet`, styled-components, Emotion, `cva`) | imports → definitions → export; **keys never reordered** |
| Constants | primitives → objects / enums → derived constants |
| Helpers / utils | private constants → private helpers → exported functions → default export |
| Network / API client | endpoint constants → request builders → exported client |
| Types (`types.ts`) | enums → types → interfaces → exported unions |
| Barrel (`index.ts`) | export lists, sorted |
| Next.js App Router (`page` `layout` `route`) | config exports (`dynamic`, `revalidate`) → `metadata` / `generateMetadata` → `generateStaticParams` → component |
| Next.js Pages Router | component → `getStaticProps` / `getServerSideProps` / `getStaticPaths` |
| Remix / React Router route | `meta` → `loader` → `action` → component → `ErrorBoundary` |
| Expo Router (`_layout`, routes) | as Next.js route files |
| React Navigation navigators | `ParamList` types → navigator instances → shared `screenOptions` → navigator component |
| Native module wrapper | module lookup / emitter creation → wrappers → export |
| Tests (Jest / Vitest / RTL) | imports → `jest.mock` / `vi.mock` (top, hoisted) → fixtures → `describe` → `before*` → `after*` → `it` / `test` (test order never changed) |
| Storybook CSF | meta → default export → stories |
| MSW handlers | imports → handler arrays → exports |

**Fixed (never reordered, imports grouped only)**: app entry files (`AppRegistry`, headless tasks, background
message handlers), TurboModule / codegen specs (`Native*.ts`), linking config, `App.tsx` provider nesting.

Platform files (`.ios` / `.android` / `.native` / `.web`) each follow their kind; Curator can report when
siblings export different symbols.

### 5.2 Clean

| Rule | Default level | Guards |
|---|---|---|
| unused imports | safe | keep side-effect imports, legacy `React` for classic JSX runtime, type-only use |
| duplicate imports | safe | merged |
| unused `StyleSheet` keys | safe | skip file on dynamic access (`styles[x]`), export, or passing `styles` out |
| unused locals / functions | safe | keep side-effecting initialisers (`doX()` stays, the binding goes) |
| unused `useState` / `useRef` | safe | — |
| empty effects / handlers | safe | — |
| unused `useSelector` / `useQuery` / `useMemo` | report | removal changes re-render / fetching |
| unused destructured props | report | public component API |
| `console.*` / `debugger` | off (opt-in) | optional replacement with a project logger |
| commented-out code | safe → graveyard (§5.3) | blocks containing "keep", "temporarily", "do not delete" → report |
| inline static style objects | safe | moved to the file's `StyleSheet`; dynamic styles stay |
| hardcoded colours | safe on exact theme-token match, report otherwise | token map configurable |
| magic numbers in timers | report | suggested constant name |
| hardcoded UI strings | report | i18n hint |
| lint suppressions | report | unused ones, ones without a reason |
| file too large | report | split suggestions: render fns → subcomponents, handlers → `use*Handlers`, styles → own file (styles split is auto-fixable) |
| unused exports / files / deps (project-wide) | report | later wave |

Levels: `"safe"` (default) · `"report"` (no changes) · `"aggressive"` (also fixes report items where possible).

### 5.3 Notes, TODOs and graveyard (sidecars)

History leaves the code; a link keeps it one click away.

- **Anchored to symbols, never line numbers.** Anchor = file + symbol path (`CategoryList.tsx#CategoryList.onCategoryClick`).
  Curator updates anchors on move / reorder / rename; orphaned notes (symbol deleted) are reported and archived.
- **Storage** (configurable root, default `.curator/`), mirroring source paths:

  ```
  .curator/notes/src/menu/CategoryList.notes.md
  .curator/todos/src/menu/CategoryList.todos.md
  .curator/graveyard/src/menu/CategoryList.graveyard.md
  ```

  ```md
  ## onCategoryClick
  - PROJ-32636 · 2025-03-10 · a1b2c3d — alert when the category has no subcategories
  - PROJ-61274 · 2026-11-02 · d4e5f6a — crumb resets on category change
  ```

- **History vs warning.** History ("PROJ-123 – check result is valid") moves out. Warnings ("must run before
  X", "don't remove, device Y needs it") **stay inline**, shortened to `// WARN: … (PROJ-123)`. Classification by
  keywords (must, don't, required, otherwise, never, before, after); anything ambiguous is reported, never moved.
- **TODOs** move to the todos sidecar; report stale (older than N days) and ticket-less TODOs.
- **Graveyard** receives deleted commented-out code with commit hash; `curator restore <symbol>` brings it back.
- **Surfacing**: editor CodeLens above the symbol (`📝 2 notes · 1 TODO`), hover shows reasons; MCP `why`.
- **Migration**: `curator notes extract` converts existing inline ticket comments in one run.
- **Change reminder**: editing a symbol with notes shows its past fixes (regression guard).

### 5.4 AI layer

| Feature | What it gives an agent |
|---|---|
| `outline <file>` | sections with line ranges (`effects: 58–74`) so the agent reads only what it needs |
| codebase map (`.curator/map.json`, optional `CODEMAP.md`) | per file: kind, exports, hooks, imports — open 2 files instead of searching 20 |
| folder summaries | short generated summary per module: purpose, key files, entry points, state |
| context pack `context <ticket>` | every symbol with notes for a ticket + commits, in one read |
| rules export | layout and conventions written to `AGENTS.md`, `CLAUDE.md`, `.cursor/rules`, `.github/copilot-instructions.md`, `.windsurfrules` |
| MCP server | tools: `outline`, `map`, `why`, `context`, `check`, `organise`, `clean`, `note_add` |
| after-edit hook | Claude Code / Cursor: organise + clean every file the agent edits; inline ticket comments it writes go to notes |
| optional section markers | `// #region Effects` … `// #endregion` (off by default); editor folding for people, one grep for AI |
| naming checks | report handlers not named `on*`/`handle*`, render fns not named `render*` |

### 5.5 Report

`curator report`: organised %, clutter remaining by rule, largest and noisiest files, trend over time. JSON
output for dashboards and CI.

## 6. Configuration

### 6.1 File

`curator.config.json` (also `.curatorrc`, `.curatorrc.json`, `curator` key in `package.json`). JSON with comments.

```jsonc
{
  "$schema": "https://codecurator.io/schema.json",
  "preset": "react-native",            // auto-detected when omitted

  "scope": "changed",                  // "changed" | "staged" | "all"
  "base": "main",                      // for scope=changed

  "organise": {
    "enabled": true,
    "order": ["routing", "store", "data", "state", "derived", "effects", "handlers", "render", "return"],
    "sections": {
      "store": { "hooks": ["useSelector", "useDispatch", "useAppSelector"], "match": "^use\\w+Store$" },
      "effects": { "hooks": ["useEffect", "useLayoutEffect", "useFocusEffect"] }
    },
    "unknownHooks": "routing",
    "sortWithinSection": false,
    "imports": { "groups": ["react", "external", "alias", "relative", "styles", "assets"],
                 "aliasPatterns": ["^@/", "^packages/", "^apps/"] },
    "onUnsafeMove": "hoist",           // "hoist" | "skip" | "error"
    "sectionMarkers": false
  },

  "clean": {
    "level": "safe",                   // "safe" | "report" | "aggressive"
    "rules": {
      "console": "off",
      "hardcodedColors": { "level": "safe", "tokens": "src/theme/colors.ts" },
      "maxFileLines": { "level": "report", "max": 500 }
    }
  },

  "notes": {
    "enabled": true,
    "root": ".curator",
    "ticketPattern": "[A-Z][A-Z0-9]+-\\d+",
    "keepWarningsInline": true,
    "todoStaleDays": 90
  },

  "ai": {
    "map": true,
    "folderSummaries": false,
    "rules": ["agents", "claude", "cursor"]
  },

  "fileKinds": { "**/redux/*Action.js": "actions", "**/utils/*Network.js": "network" },

  "ignore": ["**/legacy/**", "**/*.generated.*"],

  "overrides": [
    { "files": "src/app/**", "options": { "organise": { "onUnsafeMove": "error" } } }
  ]
}
```

### 6.2 Presets

`react`, `react-native`, `expo`, `next`, `remix`, `react-redux`, `redux-toolkit`, `zustand`, `react-query`,
`jest`, `vitest`, `storybook`. Detected from `package.json` and combined. Shareable presets on npm
(`"preset": "@acme/curator-config"`), like ESLint shareable configs. Community packs (`"packs"`) add a library's hooks per section, lazy callbacks and
alias patterns; see [packs.md](packs.md).

### 6.3 File-kind detection

1. Config `fileKinds` globs (highest).
2. Content: `function*` + `takeLatest` → saga; `StyleSheet.create` → styles; `switch (action.type)` → reducer;
   `createSlice` → slice; JSX return → component; `use*` name → hook; `extends Component` → class.
3. Filename conventions (`*Saga`, `*Reducer`, `*Styles`, `*.test.*`, `*.stories.*`).
4. Unknown → imports grouped, body untouched.

### 6.4 Inline control

```js
// curator-ignore                (next statement / component)
// curator-ignore-next-line
/* curator-ignore-file */
// curator-disable clean/unused-imports
```

## 7. Safety model

1. **Segments and barriers.** Top-level and body statements are split into segments by barriers: directives,
   side-effect imports, module-level calls with side effects, statements of unknown kind. Reordering happens
   only inside a segment; nothing crosses a barrier.
2. **Eager vs lazy references.** A reference evaluated when the statement runs (initialisers, hook arguments,
   dependency arrays, JSX in `return`) is *eager* and creates an ordering edge. A reference inside a nested
   function body is *lazy* and does not — unless that function is itself called eagerly, which makes its lazy
   references eager (transitively).
3. **Ordering.** Stable topological sort over eager edges, with priority `(section rank, original index)`.
4. **Conflict** (an edge forces a statement above its section): `onUnsafeMove`
   - `hoist` — accept the dependency-correct order (closest to the standard that still runs),
   - `skip` — leave that component unchanged, report it,
   - `error` — fail (CI / pre-commit).
5. **Effect order preserved.** Statements that may run effects (`useEffect` family, custom hooks of unknown
   content) keep their relative order.
6. **Never reordered:** reducer `case`s, style keys, object keys, `jest.mock` hoisting, test order, provider
   nesting, linking config, codegen specs, `'worklet'` directive position.
7. **Comments travel with their statement** (leading comments, trailing same-line comments).
8. **Span edits, not reprints.** Untouched text is byte-identical; output is idempotent (running twice changes nothing).
9. **Verification in tests**: every fixture is parsed before and after; ASTs must match modulo statement order
   and removed nodes; a corpus of real repos must produce zero parse errors and zero new type errors.

## 8. Architecture

```
            ┌────────────── curator.config.json / presets ───────────────┐
 file ──▶ parse (oxc) ──▶ semantic (scopes, references)
        ──▶ classify (file kind, sections)        ← language/framework adapter packs
        ──▶ plan (organise + clean + notes in one pass, safety model §7)
        ──▶ apply span edits ──▶ optional formatter hand-off (Biome / Prettier)
        ──▶ sidecars (.curator/…), map, outline
```

- **Core in Rust** on `oxc` (parser + semantic analysis): fastest JS/TS parser, gives references needed for
  dependency safety and unused-code detection. One parse feeds every feature.
- **Adapter packs** define file kinds, sections and default orders per framework. New frameworks and languages
  are new packs (tree-sitter-based packs for non-JS languages in later waves). Community can contribute packs.
- **Bindings**: native binary (CLI, LSP), N-API (Node / Prettier plugin), WASM (playground, VS Code web).
- **Thin layers in TypeScript**: VS Code extension, MCP server, Prettier and ESLint plugins.
- **Formatting** is delegated: fast path keeps formatting as is (span edits) and can call a native formatter;
  the Prettier plugin path runs inside Prettier.

## 9. Performance

| Case | Budget |
|---|---|
| one file on save (LSP, warm) | < 10 ms |
| `--changed` on a branch | < 100 ms |
| whole repo, ~2,300 files, cold | < 1 s |
| whole repo, warm cache | < 200 ms |
| map / summaries / project-wide unused | background, incremental, never on the save path |

How: native code; single parse per file; parallel across cores; content-hash cache; `--changed` via git;
long-running LSP with files in memory; span edits instead of reprinting.

CI benchmark on a fixed public corpus; the build fails if a budget is exceeded.

## 10. Interfaces

### 10.1 CLI

```
curator [paths]                 organise + clean (default scope from config)
curator organise | clean [paths]
curator check [paths]           no writes; exit 1 on findings (CI, pre-commit)
  --changed [--base main] | --staged | --all
  --level safe|report|aggressive   --json   --fix-dry-run (show diff)
curator notes extract | add | list
curator why <file> <symbol>
curator restore <file> <symbol>
curator outline <file>
curator map | summaries
curator context <ticket>
curator report
curator rules export --target agents|claude|cursor|copilot|windsurf
curator init                     writes a config with the detected preset
curator lsp | mcp                servers
```

### 10.2 Distribution

| Channel | Package / listing |
|---|---|
| npm CLI (prebuilt binaries per platform) | `codecurator` (bin: `curator`), `@codecurator/cli` |
| Core (N-API / WASM) | `@codecurator/core`, `@codecurator/wasm` |
| Prettier plugin | `prettier-plugin-curator` |
| ESLint plugin | `eslint-plugin-curator` |
| Editors | VS Code Marketplace + Open VSX (Cursor, Windsurf) — "Curator – organise, clean & document code"; JetBrains Marketplace; LSP for Neovim / Zed / Helix |
| AI | `@codecurator/mcp`; Claude Code plugin (hook + skill); rules export |
| Git / CI | pre-commit.com hook, lint-staged recipe, GitHub Action, GitLab CI template |
| Other installs | Homebrew; pip wrapper (later) |
| Web | playground at codecurator.io |

## 11. Release waves

| Wave | Scope |
|---|---|
| **v0.1** | Rust core + safety model; React + React Native (components, hooks, imports, all JS file kinds in §5.1); clean level `safe`; notes / TODOs / graveyard + `notes extract`; CLI; Prettier plugin; rules export; MCP (`outline`, `why`, `check`, `organise`); benchmark gate |
| v0.2 | VS Code extension (LSP, CodeLens notes); codebase map; context packs; Claude Code / Cursor hooks; playground |
| v0.3 | theme-token colours, inline-style extraction, file-split suggestions, report + score; ESLint plugin; GitHub Action |
| v0.4 | Vue, Angular, Svelte packs; folder summaries; project-wide unused exports |
| v0.5 | Flutter, SwiftUI, Jetpack Compose packs; JetBrains plugin |
| later | Python / Java / Kotlin / Go class-member packs; community packs; shared presets |

## 12. Validation

- **Corpus**: one large private RN app (dogfood), one public Expo app (Reanimated, Expo Router), one Next.js app.
- **Correctness**: AST-equivalence check (§7.9); type-check and test suites of the corpus pass before and after.
- **AI benchmark**: 10 fixed tasks run by an agent before and after Curator; compare tokens, reads, time and
  correctness. Publish the numbers.
- **Demand check after v0.1**: before/after demo on r/reactnative, r/reactjs, X, Show HN; decide wave
  priorities from the response.

## 13. Risks

| Risk | Mitigation |
|---|---|
| A move breaks code | safety model, AST-equivalence tests, corpus gate, `skip`/`error` modes |
| Noisy diffs on legacy files | default scope `changed`; stable order; span edits |
| Teams disagree with the default order | everything configurable; presets; shareable configs |
| Notes drift from code | symbol anchors updated on every run; orphan report |
| Warnings moved out of sight | keyword classifier; ambiguous → report only |
| Rust slows development | thin TS layers; adapters are data-heavy, core stays small |
| "Nice to have" demand | cheap v0.1, measured AI benchmark, before/after demo |

## 14. Open questions — settled 2026-12-18

1. **Licence: MIT.** `LICENSE` at the root; every crate (`license.workspace`) and package says MIT.
2. **Sidecars stay Markdown, no JSON index.** People read and review them; tools get structured data from
   `curator why`, `notes list --json`, MCP `why` and `.curator/map.json`, which are built from the sidecars, so
   nothing can drift.
3. **Default scope: `changed`.** `curator` / `check` / `organise` / `clean` without paths cover files changed
   against the base branch (committed, staged, unstaged, untracked). Wider: `--all`, naming paths, or
   `"scope": "all"` (also `"staged"`) in the config; `"base"` / `--base` pick the branch (default `main`, then
   `master`, then origin's default). Outside git or with no base the run covers every file and says so.
   `curator init` writes `"scope": "changed"` and the detected base. The GitHub Action passes `--all` when it
   is not limited to changed files.
4. **`notes extract` never commits.** It writes the sidecars and edits the code; the user reviews and commits.
   A migration PR per folder is already possible by running it on one folder at a time
   (`curator notes extract src/menu`).
5. **Ownership** (2026-12-18): Curator is the owner's own project, released under MIT.

## 15. Name and availability (checked 2026-12-18)

| Item | Status |
|---|---|
| npm `codecurator`, `curatorjs`, `prettier-plugin-curator`, `eslint-plugin-curator` | free |
| npm scope `@codecurator` | free |
| GitHub `codecurator-dev` | free (`curator`, `codecurator` taken) |
| Domain `codecurator.io` | free (`codecurator.dev`, `curator.dev` taken) |
| VS Code Marketplace | no extension named "codecurator" |
| Trademark search | not done |

## 16. v0.1 decisions (2026-12-18)

First slice of v0.1: Rust workspace (`curator_core`, `curator_cli`) on `oxc` 0.163 (pinned), the
function-component / custom-hook organiser and the safety model, tested against fixtures. Import grouping is
the next slice; clean, notes, config file, Prettier plugin and MCP follow.

| # | Question | Decision | Why |
|---|---|---|---|
| 1 | Flow files | skipped and reported (`skipped (Flow)`), never touched | `oxc` does not parse Flow; stripping types would break byte-identical span edits |
| 2 | Spacing after a reorder | exactly one blank line between sections; spacing inside a section kept; untouched bodies byte-identical | predictable layout without diff noise on in-order files |
| 3 | `hoist` reporting | silent on `organise`; `info` in `check` (exit 0) and `--json` | the result is safe and as close to standard as possible |
| 4 | dependency-free `const` in a component | `derived` section | §5.1; "move to module scope" is a later Clean rule |
| 5 | nested components / hooks | top level only, plus `memo` / `forwardRef` / HOC-wrapped and `export default function` | nested components are an anti-pattern; less risk |
| 6 | fixtures | written from scratch in the house order; nothing from private code | IP |
| 7 | eager/lazy default | arguments to unknown calls are eager; function bodies passed to the `useEffect` family / `useCallback` and named functions are lazy; `useMemo` and lazy `useState`/`useReducer` initialisers are eager | conservative: worst case is an extra hoist, never a broken file |
| 8 | toolchain | Rust pinned in `rust-toolchain.toml`; installed with Homebrew `rustup` | reproducible builds |
| 9 | repo | `github.com/prasannakumarjl/codecurator`; commits as `prasannakumarjl` (noreply email) | standalone project |
| 10 | reference resolution | `oxc_semantic` symbols, not names | name matching made shadowed callback params / inner `const`s look like dependencies (9 false cycles on the corpus) |
| 11 | props destructuring | `const {…} = props` (identifier param or `...rest` of a destructured param) is its own first section | it is how most components start; moving it down adds churn |
| 12 | `let` / `var` | barrier | later statements may reassign them |
| 13 | sort | walk in standard order, pull each statement's dependencies up just above it (not greedy Kahn) | moves only what is needed; idempotent |
| 14 | handler-wrapping hooks | unknown hook whose first argument is a function or `useCallback(…)` → handlers; `use…Callback` hooks → handlers with lazy callbacks | `usePreventDoubleTap(useCallback(…))`, `useDebouncedCallback` are handlers, not routing |
| 15 | unknown custom hooks | keep their relative order (they may register effects) | §7.5; teams will be able to declare effect-free hooks in config (next slice) |
| 16 | spacing inside a section | a statement keeps the blank line it had above it | dense hook runs stay dense, commented blocks keep their space |

| 17 | config | `curator.config.json` / `.curatorrc(.json)` / `package.json#curator`, nearest wins, JSONC, no cascading; unknown `organise` keys are errors; other blocks accepted for later | one obvious place, typos caught |
| 18 | team hooks | a hook listed under `organise.sections.<s>.hooks` / `match` is known: its section, and no effects unless `effects`; `lazyCallbacks` for deferred callbacks | removes most hoists caused by custom hooks |
| 19 | import runs | first import's leading comments stay at the top; comments of other imports travel; `// curator-ignore` import is a barrier | pragmas (`@ts-nocheck`, `eslint-disable`) must stay first |
| 20 | merging imports | only same module + same kind, no namespace, no attributes, no comments, never `import type D, {X}` | never produce invalid or comment-losing code |
| 21 | aliases | defaults `^@/ ^~/ ^packages/ ^apps/` + `tsconfig`/`jsconfig` `paths` (not entries pointing into `node_modules`; `extends` not followed) | zero-config for Bluesky `#/`, Mattermost `@components/*` |
| 22 | git scopes | `--changed` = merge-base with `--base` (default `main`) vs working tree + untracked; `--staged` = index | review only what a branch touched |
| 23 | pipeline | `curator [paths]` = clean, then organise the cleaned text; `organise` / `clean` run one part; `check` runs both | both edit imports; organising last lays out what clean left |
| 24 | unused import | a binding with no resolved reference (`oxc_semantic`: value, type, JSX, re-export); names mentioned in comments, `@jsx` pragma names and `React` in JSX files (`keepReact: jsx`) count as used | JSDoc types and the classic JSX runtime use names the parser cannot see |
| 25 | whole unused import | `import type`: removed. TS: removed unless tsconfig `verbatimModuleSyntax` / `preserveValueImports` / `importsNotUsedAsValues: "preserve"`. JS: kept + info at `safe`, removed at `aggressive` | removing names never stops a module loading; removing a whole import can, unless the compiler already drops it |
| 26 | clean guards | skip files that call `eval`; report (do not touch) imports with comments inside; keep the last import/export of a file; `.d.ts` skipped | `eval` can see any name; a module must stay a module |
| 27 | clean output | original brace spacing, multi-line layout and trailing comma kept; a whole-line removal takes its trailing comment and a next-line directive above it, and never leaves a double blank line; verified by re-parse, no new unresolved names, and import bindings = before − removed | no style churn; a stray `@ts-expect-error` would apply to the wrong line |
| 28 | top-level layout | one engine for every file kind: each statement gets a role (types, constants, helpers, exported, main, statics, styles, exports, mocks, tests, …); kinds order roles; same safety model as bodies (segments, eager edges, promotion, chains) | one well-tested sorter instead of one per kind |
| 29 | module-level eagerness | a function literal is lazy unless something calls it while the module loads (argument to a call or `new`, IIFE); arguments of `memo` / `forwardRef` / `lazy` / `observer` / `createSelector` / `createAsyncThunk` are lazy; any other call or `new` is a side effect unless known pure (`StyleSheet.create`, `createSlice`, `z.*`, …); side effects keep their order | `debounce(f)` and `.map(f)` need `f` first (caught by the corpus check) |
| 30 | attachment | a `*Props` type used by one component sits directly above it; `X.displayName = …` and `memo(X)` directly below; other statements that read `X` keep their order with its statics | "Props directly above", "statics after it" (§5.1) without grouping all types or statics |
| 31 | styles and helpers | styles below the components, helpers above, both configurable (`organise.module.styles` / `helpers`) | Bluesky puts `StyleSheet.create` below, Mattermost above; RN docs below |
| 32 | file kinds | detected: test / story by name, route by path (`app/page`, `_layout`, `routes/` with loader, `pages/` with data functions), slice (`createSlice` / `createApi`), saga (`function*` + effects), types-only, fixed (`AppRegistry`, codegen); forced with `organise.module.kind` in `overrides` | content first, name second, config wins |
| 33 | tests | `jest.mock` / `vi.mock` first; inside `describe`: fixtures → `before*` → `after*` → tests, test order never changed; one nesting level per pass | Jest applies hooks regardless of position; passes never overlap |
| 34 | verification of layout | same lines (trimmed, sorted), same component bodies, same imports, output parses | a reorder can only move whole lines |
| 35 | class components | statics → constructor / state fields → lifecycle (React call order) → handlers → `render*` → `render()`; methods move freely; instance fields with non-function values keep their order, static fields / blocks too; a field reading another member (`this.x`) keeps its order with it; classes with computed keys, decorators, overloads or duplicate names left alone | methods exist before any field runs; fields run in order |
| 36 | clean rounds | rules run on a fresh parse, round after round (max 4) until nothing changes; each round verified (parses, no new unresolved names, import bindings = before − removed) | removing a local can leave its import unused |
| 37 | unused locals | `const` / `let` (not `var`, not exported, not `_`-prefixed) with no references: removed if the value is pure; `const x = doX()` → `doX();` (calls, `await`, `new`), else reported; unused non-exported function declarations removed | design: "doX() stays, the binding goes" |
| 38 | hooks | unused `useState` / `useReducer` / `useRef` / `useCallback` / `useTransition` / `useId`: removed (`unusedState`); unused `useSelector` / `useQuery` / `useMemo` / `useContext` / …: reported (`unusedHookResults`); unused custom hooks keep their call | removing a subscription changes re-renders or fetching |
| 39 | empty effects | `useEffect(() => {}, deps)` with no comments and pure deps: removed | |
| 40 | unused styles | keys of a top-level `StyleSheet.create({…})` nothing reads; only when every use is `styles.key` and each key sits on its own lines | `styles[x]`, passing `styles` on: anything could be read |
| 41 | report-only defaults | `unusedHookResults`, `unusedProps`, `lintSuppressions`, `maxFileLines` (500), `magicTimers` default to `report` and print as info (`-v`); as warnings only when configured | `check` must not fail on advice nobody asked for |
| 42 | console | opt-in (`console: "safe"`): `debugger` and `console.log/debug/info/trace/table/dir` with pure arguments removed; `methods` configurable | logging is often deliberate |
| 43 | notes: what moves | TODO-family tags with text; comments that *start* with a ticket followed by `:` `]` `)` `-` or a link; commented-out code that parses and has code-like line endings. Everything else stays | a ticket cited inside an explanation (`… (APP-3190)`) is documentation; `PG-13 equivalent`, `SHA-256` are not tickets (both found on the corpus) |
| 44 | notes: kept inline | warnings (`never`, `must`, `otherwise`, `before`/`after`, …), JSDoc, directives, file headers, bare `TODO`, comments asking to be kept (`keep`, `temporarily`, `uncomment`) | moving a warning away from the code it guards defeats it; `throw new Error('UNCOMMENT TO TEST …')` toggles are tools |
| 45 | notes: anchors and origin | symbol path = named functions, classes, methods, fields and declarators containing the comment, plus the declaration directly below it; `(file)` otherwise. Date and short hash from one `git blame --porcelain`, run only for files that move something; `—` outside git | line numbers rot; blaming every file with a comment took 28 s on Bluesky, lazily 1.8 s |
| 46 | notes: safety | consecutive `//` lines at one indentation form one group; an own-line comment takes its line, a trailing one the spaces before it; output must parse and equal the input minus the comments (whitespace collapsed). Sidecars merge: an entry already in the section is not added again | comments cannot change runtime, but a bad span edit could |
| 47 | Prettier plugin | wraps Prettier's `babel`, `babel-ts`, `typescript` parsers with a `preprocess` that pipes the file through `curator --stdin-filepath`; options `curatorPath`, `curatorPasses` (`all` / `organise` / `clean` / `off`); missing binary → format only, one warning. N-API binding (§8) replaces the process later | no napi build pipeline yet; the process call costs ~13 ms a file and keeps one code path |
| 48 | rules export | text generated from the effective settings at the project root (section order with team hooks, import groups with detected aliases, file layout incl. `styles`/`helpers` placement, clean rules that are on, notes root); written between `<!-- curator:start -->` / `<!-- curator:end -->` markers, rest of the file kept; Cursor gets its own `.mdc` (globs JS/TS, not always-applied). Targets: `--target`, else `ai.rules`, else `agents` + agents already set up (`CLAUDE.md`, `.cursor/`, copilot file, `.windsurfrules`); a `CLAUDE.md` that is only `@AGENTS.md` is skipped | rules that drift from the config mislead agents; team files must survive regeneration; Bluesky's `CLAUDE.md` imports `AGENTS.md` and would get the block twice |
| 49 | MCP server | built into the CLI (`curator mcp`, Rust, newline-delimited JSON-RPC on stdio, protocol 2025-06-18) instead of a TypeScript package; tools `outline`, `why`, `check`, `organise` with read-only / idempotent annotations and `structuredContent`; paths resolved against the project root (git top level) and refused outside it; `organise` writes only with `write: true`; `check` lists at most 200 files | one binary to install, no Node runtime; an agent must not be able to read or write outside the project |
| 50 | outline | top-level symbols with kind (component, hook, function, constant, styles, type, …) and line ranges; imports as one range; component / hook bodies as runs of consecutive statements in the same section (same classifier as organise; `other` = barriers, `return`) | one classifier, so the outline shows exactly what organise sees |
| 51 | benchmark gate | `curator_bench` on Bluesky `src` and Mattermost `app` at pinned commits: median of 5 cold `curator check` runs (≤ 1,000 ms), median of 5 `check --changed --base HEAD` with 10 edited files (≤ 100 ms), p99 of in-process `curate` per file (≤ 10 ms); CI job `bench`, exit 1 when over. Warm-cache budget not gated until a cache exists | the gate found `--changed` at ~140 ms: four serial git processes of ~35 ms. Now the top level is found by walking up to `.git`, `git diff --merge-base` replaces `merge-base` + `diff`, and the untracked listing runs in parallel: ~55–65 ms |
| 52 | empty handlers | report only (§5.2 said `safe`): an unused empty handler already goes with `unusedLocals`; a used one is wired to JSX, and dropping `onPress` changes behaviour (`Pressable` / `Touchable` feedback, accessibility role). An empty body with a comment is deliberate and not reported; tests and stories skipped | Bluesky: 29 reports, all real no-ops |
| 53 | hardcoded UI strings | report, one finding per file (count + first string + line): JSX text and string values of text attributes (`title`, `label`, `placeholder`, `accessibilityLabel`, `alt`, …) with ≥ 2 letters; skipped inside `Trans` / `FormattedMessage` / `T` / `Plural`, in tests, stories, mocks and e2e files; HTML entities are not words | Bluesky (Lingui) first gave 480 files, nearly all inside `<Trans>`; now 70 (debug screens, dev storybook); Mattermost 5 |
| 54 | `why` / `notes add` / `restore` | `why` shared by the CLI and MCP (sections of the symbol, its parents, its children, and `(file)`); `notes add` dates the entry today, no commit; `restore` prints graveyard blocks, `--take N` prints one and removes it (an emptied sidecar is deleted) instead of re-inserting it | sidecars anchor to symbols, not lines: re-inserting automatically could land code in the wrong place |
| 55 | codebase map | `.curator/map.json` `{version: 1, files: {path: {kind, lines, exports, components, hooks, usesHooks, imports, usedBy}}}`; `usedBy` from relative imports, tsconfig/jsconfig `paths` (first target, `baseUrl` applied) and every React Native platform variant; `CODEMAP.md` one line per file grouped by folder; MCP `map` lists a folder but links against the whole project. Full rebuild each run (0.6 s for 2,256 files), no incremental update yet | Bluesky imports through `#/…`: relative-only linking found importers for 0 of its alias-imported files; with aliases 1,825 / 2,256, with platform variants 1,940 |
| 56 | context packs | `curator context <ticket>` / MCP `context`: entries of notes and TODO sidecars that mention the ticket as a whole word (`ABC-12` ≠ `ABC-123`), grouped by file and symbol with the symbol's current top-level line range from `outline` (or "no longer found"); up to 30 commits from `git log --all -i --grep`, with touched files minus sidecars | an agent starting on a ticket needs the history and the current location together |
| 57 | after-edit hooks | `curator hook` reads Claude Code `PostToolUse` (`tool_input.file_path`, `cwd`) or Cursor `afterFileEdit` (`file_path`) JSON; curates the file, then moves only *ticket notes* (not TODOs or commented code: those may be the agent's work in progress); always exit 0; for Claude Code prints `hookSpecificOutput.additionalContext` asking for a re-read when the file changed. `hooks install` merges into existing JSON (key order kept, idempotent, refuses invalid JSON). Comments not yet committed are dated today. Claude Code plugin (`packages/claude-code-plugin`: hook, `.mcp.json`, skill) not validated with `claude plugin validate` (CLI not available here) | an agent's next edit fails or clobbers if it does not know the file changed |
| 58 | LSP | hand-written (no LSP crate): Content-Length JSON-RPC, full sync, documents in memory; no formatting provider (Prettier keeps it); code actions `source.fixAll.curator` / `source.organizeImports.curator` return one whole-document edit; diagnostics on open / change (warnings, errors, a hint "not in the standard layout"; info findings left out); CodeLens from sidecars at the symbol's top-level line; custom request `curator/why`; UTF-16 positions | one dependency-free binary; whole-document edits are what organise produces and keep the client simple |
| 59 | VS Code extension | `packages/vscode` (private, not published): `vscode-languageclient` over `curator lsp`, bundled with esbuild (`vscode` external) into one 360 KB file; commands organise / show notes / restart; settings `curator.enable`, `curator.path` (then `CURATOR_BIN`, then `PATH`); notes open as a Markdown preview beside the editor. Verified: TypeScript compile, unit tests of the pure helpers, a local `.vsix` build, and the bundle loading with a stubbed `vscode`; not yet run inside an editor (no extension-host test) | a `.vsix` built with `--no-dependencies` and no bundle would not find the language client at runtime (caught on the first package) |
| 60 | playground | `curator_wasm` (cdylib, `wasm32-unknown-unknown`, 3.4 MB release) with a plain C ABI (`curator_alloc` / `curator_run` / `curator_free`, JSON in, length-prefixed JSON out) instead of wasm-bindgen; `packages/playground` is one static HTML page + a 60-line loader (result, LCS line diff, outline, findings, passes, styles placement). Tested: the real wasm under Node (200 calls, errors, bad settings) and the page in headless Chrome (curated the example in 21 ms) | no extra toolchain (wasm-pack, bindgen) to install or keep in sync |
| 61 | removing the last statement | the blank lines above it go too | the playground showed a blank line left at the end of the file (also in the CLI); fixture `clean/last-statement-removed` |
| 62 | hardcodedColors | exact matches only, after normalising (`#FFF`/`#ffffffff`/`white` → `#ffffff`, rgb/hsl spacing); several tokens with one value: the shortest expression; inert without `tokens`; only colour keys/props (`*color*`, `fill`, `stroke`, `tint`, `background`); new import follows the file's quotes and semicolons, `importFrom` for an alias; a name already bound that is not the token import → report, not change | nearest-colour matching would change how screens look; Bluesky (`src/lib/styles.ts`): 54 files, tsc 0 new errors; clean rounds now also verify that added imports equal the ones a rule asked for; fixtures `clean/theme-colors`, `clean/theme-colors-report` |
| 63 | inlineStyles | only on components (capitalised or member tags), only inside functions, only values that are literals (nested objects/arrays of literals allowed); key = element name (+ prop name for `*Style`), numbered on collision, shared by identical objects; runs only in a round where no other rule made an edit (rounds raised 4 → 6); skipped when `styles` is anything but a top-level `StyleSheet.create` or is a local name anywhere; `curator-ignore` on the line or the line above | DOM elements in `.web.tsx` take plain objects (react-native-web `StyleSheet.create` output is not a DOM style); a `styles` local in a component would shadow the module object; Bluesky 340 files, Mattermost 17, both idempotent, tsc 0 new errors; bench within budget; fixtures `clean/inline-styles-*` |
| 64 | file-split suggestions | `maxFileLines` names measured parts (styles object, `render*` functions and `on*`/`handle*` handlers of top-level components; parts ≥ 10 lines) with targets; the styles move is the only fix: `aggressive` (rule level, or block level when the rule sets none), only where the caller can create files (`ConfigResolver::allowing_new_files`, the CLI), only in a round with no other edit; the styles statement must be a top-level non-exported `const styles = StyleSheet.create(…)` that uses only imports; comments directly above travel; the created file is organised and written with `create_new`; `check` shows it as a `/dev/null` diff | a file other tools cannot write must not appear half-done (LSP, Prettier, wasm, MCP report only); Bluesky 8 files, Mattermost 4, idempotent, tsc 0 net new errors (one `@ts-expect-error` moved with its style); fixtures `clean/split-styles` (with `created/`), `clean/split-report` |
| 65 | report + score | two read-only passes per file (organise, clean); organised = organise leaves it unchanged and it parses; clean = clean leaves it unchanged; "no advice" = no clean finding and no organise warning; score = 50 % organised + 30 % clean + 20 % no advice; organise info (hoists) is not clutter; history appends one JSON line per run to `<notes root>/report-history.jsonl`, the trend compares runs of the same scope | hoists explain layout, they are not work to do (Bluesky showed 1,133); Bluesky 61 → 98 after one `curator src`; 0.7 s for 2,256 files |
| 66 | ESLint plugin | one rule `curator/curated` over `curator --stdin-filepath --json` (output or null, all findings): a changed file is one report at line 1 with a whole-file fix (first two change messages as the reason); warnings and errors as separate reports at the line their message names (`(line N)` / `line N:`), else line 1; info findings only in the "not curated" reason; missing binary → one console warning, no reports | ESLint fixes are ranges; Curator's output is already verified and idempotent, so one replacement is simplest and safe; findings carry no positions yet, the message line is enough for the editor |
| 67 | GitHub Action | composite `action.yml` at the repo root; inputs reach the script only through `env` (never `${{ }}` inside `run`), word-split with globbing off; binary: `curator-path`, else `curator` on `PATH`, else `cargo install --path` from the action's own checkout; `check --format github`: an uncurated file is an `::error` at line 1 with the first 30 diff lines, findings at the line their message names (of the curated text), info only with `-v` (as `::notice`) | nothing is published, so building from the action's source is the only install that works today; `env` avoids script injection through inputs |
| 68 | unused exports / files / deps | `curator unused`, report only; per-file facts (exports, named imports, re-exports, stars, dynamic `import()` / `require`), demand propagated through barrels; an entry point uses everything only when no project file imports it (a workspace package's index passes on only what siblings import); route folders only for packages depending on `next` / `expo-router`; resolution: relative, ESM `.js` → `.ts`, nearest tsconfig `paths` then `baseUrl`, workspace packages by `name` (`exports` subpaths, then `src/`, root, `lib/`); deps: root `dependencies` minus imported packages, `@types/*`, names quoted in root config files or scripts | Mattermost's source root is `app/` (not routes); Bluesky's sub-packages import `./x.js`; dub imports `tests/utils/x` via `baseUrl`. Results: Bluesky 388 exports / 72 files / 10 deps, Mattermost 29 / 2 / 6, dub 402 / 25 / 0; every sampled finding (24) checked by grep was right. `curator map` now uses the same resolver (dub: 1,788 of 2,206 files linked) |
| 69 | folder summaries | deterministic, from the map (no model calls): kinds, components, hooks, used by / depends on (folders, counted by importing files), packages (imports that resolve to no project file, so aliases are folders), 10 largest files, subfolders; `.curator/summaries/<folder>.md`, `_root.md` for the root; stale pages removed only when they carry `<!-- curator:summary -->`, then empty folders; MCP `summary` | summaries must be cheap and always current, so they are rebuilt, not written by an LLM; a misconfigured `notes.root` must never delete user files. Mattermost: 753 pages in 1.0 s |
| 70 | Vue / Svelte packs | single-file components split into top-level blocks (Vue: any tag, nested `<template>` counted; Svelte: `<script>` / `<style>` at line starts, the rest is markup, HTML comments skipped); each script organised as `vue-setup`, `svelte` (instance) or `generic` (`<script>`, `context="module"`), through the same sort, barriers and verification as React; roles by framework call (`framework_role`), `let x = $state()` moves like a `const`; composables / watchers / lifecycle each chained to keep registration order; framework primitives are not chained as side effects; block order script → template/markup → style → custom, verified by line multiset; clean skipped for SFCs | template-only uses make script-only unused-import analysis unsafe; vue-vben-admin (1,525 files, 701 `.vue`): 876 organised, idempotent, 3 cycles left unchanged (a function passed to a composable promotes its lazy uses, §7.2); svelte.dev (867 files, 557 `.svelte`): 217 organised, idempotent, a commented-out `<script>` in markup handled |
| 71 | Angular pack | classes whose decorators are all `@Component` / `@Directive` / `@Injectable` / `@Pipe`; groups statics, inject, inputs, outputs, queries, state, accessors, constructor, lifecycle (Angular's order), `@HostListener`, public, private / protected; member decorators allowed: `@Input` / `@Output` / queries / `@HostBinding` on fields, `@Input` / `@HostBinding` on accessors, `@HostListener` on methods, anything else leaves the class unchanged; fields with side effects chained (literals and `inject` / `input` / `signal` / `computed` … not); `this.x` mentions pin order except inside callbacks of `computed` / `effect` / `linkedSignal` / `resource` / `afterRender`; two multi-line members made adjacent get a blank line (classes only, so React output is unchanged) | a member decorator may depend on order, so unknown ones are a barrier for the whole class; realworld (48 files) 35 changed, ngx-admin (242 files) 129, idempotent, line multisets equal |
| 72 | Flutter / SwiftUI / Compose packs | tree-sitter (`tree-sitter-dart`, `-swift`, `-kotlin-ng`) behind the default `native-packs` feature (the wasm playground builds without it); only declarations whose order the language ignores move: Dart instance fields, Swift stored properties of a struct without `init`, Kotlin top-level properties keep their relative order; an unknown member kind leaves its class unchanged; a file with a parse error is left unchanged (info); Kotlin top-level declarations classified from their text (annotations, modifiers, keyword) because the grammar can read `@A @B private fun` as an expression with the right span; output must re-parse without errors and keep the same lines; cheap text pre-filter before parsing | flutter/samples (641 files): 64 changed; IceCubesApp (432 Swift): 41; nowinandroid (310 Kotlin): 21; idempotent, line multisets equal, 1 Swift file skipped for a parse error; a 2.6 MB generated Dart file no longer parsed (pre-filter), flutter/samples check 88 ms warm |
| 73 | JetBrains plugin | `packages/jetbrains` (Kotlin, IntelliJ Platform Gradle Plugin 2.x, platform 243+, `com.intellij.modules.platform` only so Android Studio works): Code / editor-menu action, curate on save via `FileDocumentManagerListener.beforeDocumentSaving` (undo-transparent, 3 s timeout, one notification per session when the binary is missing), settings (binary path, passes, on save); binary from settings, then `node_modules/.bin/curator`, then PATH; only the changed range of the document is replaced | stdin pipe instead of the platform LSP API, which Android Studio may not ship. Built with Gradle 8.13 against IC 2024.3.5 (Kotlin stdlib not bundled: 27 KB zip), `verifyPluginStructure` passes; headless platform tests (`BasePlatformTestCase`, files on disk) against the release binary: action, on save, unsupported file. A walkthrough test runs the action on a fixture of every language, undo, on save, settings page, missing binary. The tests caught three bugs: the project base path used as working directory may not exist (now the file's folder), an action context without `VIRTUAL_FILE` (now the editor's file), and `.py` / `.java` / `.go` missing from the plugin's file list. Plugin Verifier (IntelliJ Platform Gradle Plugin 2.11.0, the last on Gradle 8): Compatible, no deprecated / experimental / internal API, on IC 2024.3.5, IntelliJ IDEA 2026.3.2 and Android Studio 2026.2.3 (verified from the unpacked Linux archive: this plugin version picks the macOS `.dmg` and cannot fetch it). Tried by hand in a `runIde` sandbox; not yet run inside Android Studio |
| 74 | Python / Java / Kotlin / Go packs | same tree-sitter layer (`tree-sitter-python`, `-java`, `-go`); runs in two passes (class members, then the file's top level) so edits never overlap; sort key (group, position, anchor, index): a Go method or `New<T>` follows its type, a Python def follows an earlier def of the same name (overloads, setters); what runs in order keeps its order: Python class-body statements (incl. nested classes, which fields may reference), Java static / instance initialisers, Kotlin properties + `init`, Go `var`s and `init`s; Python: unknown decorators and class statements naming a method are barriers; newly adjacent top-level declarations always get a blank line | TheAlgorithms/Java: 176 of 1,665 files changed, the 832 main files without external deps compile (javac 17) before and after, 146 of them changed; CPython 3.14 stdlib copy: 154 of 560 modules changed, every one imports with the same outcome as before (142 ok, 12 frozen / platform-only both times); cobra 10 / 36, gin 46 / 99; all idempotent, line multisets equal |
| 75 | shared presets, community packs | `preset` (name, path or npm package: `curator.config.json`, `.curatorrc(.json)`, `curator-preset.json`, `package.json#curator`, `.json` main) merged first in order, the file's own settings last; `ignore` / `overrides` joined; nested presets resolved from their own folder, cycles and > 10 levels are errors; built-in stack names accepted as no-ops (detected from code). `packs` (path or package: `curator-pack.json`, `package.json#curatorPack`) add `sections` hooks, `lazyCallbacks`, `aliasPatterns` as unions applied after overrides (alias defaults kept); unknown keys / sections are errors. Example packs in `packs/` (MobX, Valtio, XState, TanStack Router), checked by a test | a pack must not be wiped by a project listing its own hooks, so packs add rather than merge; `preset` was accepted but ignored before |
| 76 | settle §14: licence, default scope, `curator init` | MIT; no-path runs default to changed files (`--all`, paths, `"scope"`, `"base"` / `--base`), with a note on the summary line; outside git, every file; `curator init` writes `curator.config.json` (detected built-in presets from `package.json`, `pubspec.yaml`, Gradle, `Package.swift` / Xcode; scope; base) and refuses to overwrite a config; tests in `crates/curator_cli/tests/scope.rs` | changed-only keeps a first run on a big repo small and reviewable; an explicit `--changed` outside git is still an error |

**Corpus results (2026-12-18)**, public apps, release build, cold: Bluesky social-app 2,515 files in 62 ms,
502 organised; Mattermost mobile 3,688 files in 72 ms, 407 organised. Second run: 0 changes, 0 warnings.
TypeScript errors before/after identical by file, code and message (no new "used before declaration").
With import grouping (later the same day): Bluesky 1,191 files changed in 123 ms, Mattermost 2,420 in 247 ms;
second run 0 changes; same TypeScript errors per file — only fewer duplicate "cannot find module" reports
where imports were merged.

**Clean (2026-12-18).** Both apps already lint unused imports: Bluesky had one real one (`import type * as bsky`,
where the code only uses `app.bsky`) and Mattermost none. A stress test therefore injected one unused name
into the first import of every TS file (Bluesky 2,094, Mattermost 2,606) and an unused whole import at the top
(Bluesky 2,107). After `curator clean`, every file was byte-identical to the original apart from the real
`bsky` import. On Mattermost (`verbatimModuleSyntax`) 2,664 injected whole imports were kept and reported. Full
pipeline (`curator src`): Bluesky 1,153 files in 142 ms, Mattermost 1,817 in 217 ms; second run 0 changes; no
new TypeScript errors.

**Top-level layout (2026-12-18).** `curator organise`: Bluesky 1,341 files in 189 ms (188 more than without the
layout), Mattermost 2,006 in 283 ms (189 more). Second run: 0 changes; no cycles or failed checks. TypeScript: no
new errors. A first version did add two "used before its declaration" errors (`debounce(fetchEmojisByName)`,
`[...].map(recommendation)` were taken for `memo(X)`-style wrappers); fixed and kept as a fixture.
Class members: both apps have only three class components, already in order; covered by fixtures.

**Clean rules (2026-12-18).** Both apps lint locals, so few fixes: Bluesky 9 files (7 unused style blocks,
one `const urlp = new URL(url)` → `new URL(url)`, imports), Mattermost 11 (unused style keys; each checked
by hand: no remaining mention). Advice (info): Bluesky 121 files over 500 lines, 65 bare timer delays, 45
suppressions without a reason; Mattermost 151 / 100 / 331. Second run: 0 changes.

**Notes extract (2026-12-18).** Bluesky `src`: 2,256 files in 1.8 s (blame included), 72 changed: 76 TODOs,
10 graveyard blocks, 0 history notes (no comment there starts with a ticket). Mattermost `app`: 2,814 files
in 0.5 s, 23 changed: 12 TODOs, 12 graveyard blocks, 1 history note (`MM-49896`). Second run: 0 changes;
`notes list` shows every extracted TODO. Removed by the first versions and fixed: `PG-13` and `SHA-256` taken
as tickets, an explanation citing `(APP-3190)`, `UNCOMMENT TO TEST` toggles, block-comment code losing its
indentation.

**Prettier plugin (2026-12-18).** Bluesky `src/view` (220 files, the app's Prettier options): Prettier with
the plugin gives byte-identical output to `curator` followed by Prettier on all 154 changed files;
`prettier --check` with the plugin passes afterwards. Time 1.85 s → 4.76 s (one `curator` process per file).

**Rules export (2026-12-18).** Bluesky: block appended to its 608-line `AGENTS.md`, `CLAUDE.md` (`@AGENTS.md`)
skipped, aliases `#/` and `crypto` from tsconfig listed. Mattermost: `AGENTS.md`, `CLAUDE.md` and (existing
`.cursor/`) `.cursor/rules/curator.mdc`. Second run: unchanged.

**Outline / MCP (2026-12-18).** `outline` of Bluesky's 1,225-line `PostFeed.tsx`: 30 ms (debug build); shows
the component's 40 interleaved section runs before curating. MCP covered by an end-to-end stdio session test
(initialize, list, all four tools, write, refusal outside the root).

**Benchmark gate (2026-12-18)**, release build, Apple silicon, fresh clones: Bluesky 2,259 files — whole repo
163 ms, `--changed` 56 ms, per-file p99 1.8 ms (median 0.11, max 11 ms: a 1,000-line test file); Mattermost
2,821 files — 247 / 67 / 2.2 ms (max 7 ms). Right after a checkout git's index is "racily clean" and each
`git diff` re-hashes every file (240 ms instead of 30 ms) until something rewrites the index (`git status`,
which editors run constantly); `bench/fetch.sh` does that, so the gate measures a normal working copy.

**Next.js corpus (2026-12-18).** dub (`dubinc/dub` at `d491d09`, App Router), `apps/web`: 1,546 files,
1,184 curated in 123 ms; second run 0 changes. TypeScript (`strictNullChecks`, without dependencies): 3,802
errors before, 3,800 after, 0 new (2 fewer duplicate "cannot find module" where imports merged). 77 `page.tsx`
and the `route.ts` handlers are detected as routes; route config (`dynamic`, `runtime`, `maxDuration`) moves
above the handlers. One warning: a real cycle (`columns` ↔ `table` in `CustomersTable`), left unchanged.
Advice (`-v`): 437 hoists, 326 files with hardcoded UI strings (dub has no i18n), 37 files over 500 lines.
Added to the benchmark corpus: whole repo 103 ms, `--changed` 53 ms, per-file p99 1.0 ms.
