<p align="center"><img src="brand/banner.svg" alt="curator" width="600"></p>

<h3 align="center">No more chaos.</h3>
<p align="center"><b>A codebase humans and AI can navigate.</b><br>Organise. Clean. Curate.</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT Licence" src="https://img.shields.io/badge/licence-MIT-8B5CF6?style=flat-square&labelColor=05070D"></a>
  <img alt="Built with Rust" src="https://img.shields.io/badge/built_with-Rust-22D3EE?style=flat-square&labelColor=05070D">
  <img alt="Free and Open Source" src="https://img.shields.io/badge/free_%26_open_source-F59E0B?style=flat-square&labelColor=05070D">
  <img alt="npm: codecurator" src="https://img.shields.io/badge/npm-codecurator-F8FAFC?style=flat-square&labelColor=05070D">
</p>

Curator is a fast, safe codebase organiser that brings consistency and clarity to your projects.

<p align="center"><img src="brand/demo.gif" alt="A messy React Native component: Curator removes the unused import and moves each line into its section: store, state, derived values, effects, handlers, render." width="720"></p>

- **Organise**: put source files into a predictable structure.
- **Clean**: remove unused code safely.
- **Notes**: keep TODOs and removed-code history connected to your project.
- **AI**: give developers and AI agents project maps, outlines, context packs and tools to understand your
  codebase.

Free and open source under the MIT licence. Status: 0.1.5 preview. Design: [docs/DESIGN.md](docs/DESIGN.md).

## Supported languages and frameworks

| Language / framework | Files | Organise | Clean |
|---|---|---|---|
| React, React Native, Expo, Next.js, Remix | `.js` `.jsx` `.ts` `.tsx` | Components, hooks, class components, imports, and every file kind: slices, sagas, tests, stories, routes, types | ✓ |
| Angular | `.ts` | Class members (inputs, signals, lifecycle hooks, methods), imports | ✓ |
| Vue | `.vue` | `<script setup>` layout, imports | |
| Svelte | `.svelte` | Component script layout, imports | |
| Flutter | `.dart` | Widget and `State` members | |
| SwiftUI | `.swift` | `View` members | |
| Jetpack Compose, Kotlin | `.kt` | Top-level composables and previews, class members | |
| Python | `.py` | Class members | |
| Java | `.java` | Class members | |
| Go | `.go` | Top-level declarations: constants, variables, types with their constructors and methods | |

Clean (unused imports, locals, state and styles, empty effects, colours, inline styles) runs on JavaScript and
TypeScript files today. Libraries Curator knows: Redux and Redux Toolkit, React Redux, Zustand, TanStack Query,
Jest, Vitest, Storybook; community packs for MobX, Valtio, XState and TanStack Router ([docs/packs.md](docs/packs.md)).

## Install

The website picks the exact steps for your stack and editor: **https://prasannakumarjl.github.io/codecurator/#install**

```sh
npm i -D codecurator                                                    # JS / TS projects (then: npx curator)
curl -fsSL https://prasannakumarjl.github.io/codecurator/install.sh | sh   # macOS, Linux: any language, no Node
irm https://prasannakumarjl.github.io/codecurator/install.ps1 | iex       # Windows (PowerShell)
cargo install --locked --git https://github.com/prasannakumarjl/codecurator --tag v0.1.5 curator_cli
```

The install scripts download the binary for your machine from
[Releases](https://github.com/prasannakumarjl/codecurator/releases), check it against `SHA256SUMS.txt` and put it on
your `PATH` (`~/.local/bin`, or `%LOCALAPPDATA%\curator\bin` on Windows); editors and AI agents find it there.
Then `curator init` writes `curator.config.json` for your stack. Editors and
tools: `prettier-plugin-curator`, `eslint-plugin-curator`, "Curator" in the VS Code Marketplace / Open VSX and
the JetBrains Marketplace, the GitHub Action ([docs/github-action.md](docs/github-action.md)), and the Claude
Code plugin: `/plugin marketplace add prasannakumarjl/codecurator`, then `/plugin install curator@codecurator`.

### Or let your coding agent set it up

Paste this into Claude Code, Cursor, Copilot, Windsurf or any coding agent (`curator ai prompt` prints it). It
installs Curator, writes the config, shares Curator's context with your AI agents and shows what would
change, without changing source files until you say so. Prompts for the VS Code extension, the JetBrains
plugin, Prettier, ESLint, the GitHub Action and the Claude Code plugin: [docs/setup-prompts.md](docs/setup-prompts.md).

```text
Set up Curator (https://github.com/prasannakumarjl/codecurator) in this project. Curator organises
every file into one standard layout, removes unused code only when it is safe, keeps TODOs and history
next to the code, and gives AI agents a map of the project.

1. Install it as a dev dependency with the package manager this project uses (`npm i -D codecurator`,
   `pnpm add -D codecurator`, `yarn add -D codecurator` or `bun add -d codecurator`). If the project has
   no package.json, install it once with `npm i -g codecurator` and run `curator` instead of `npx curator`.
2. Run `npx curator init --ai`. It writes `curator.config.json` for the detected stack and shares
   Curator's context with the AI agents set up here: rules in each agent's instructions file,
   `CODEMAP.md` and `.curator/map.json`, folder summaries, the `curator` MCP server and the after-edit
   hook. If it reports no agent, run `npx curator ai setup --yes --agent <you>` with `claude`, `cursor`,
   `copilot`, `windsurf` or `agents`.
3. Run `npx curator check --all` and show me what Curator would change, grouped by file. Do not change
   any source file until I say so.
4. Tell me which files you added or changed, and how I use Curator from now on (`npx curator` curates
   the files changed on this branch; `npx curator check` is for CI).
```

### Share context with AI agents

`curator ai setup` finds the agents set up in a project (Claude Code, Cursor, Copilot, Windsurf, `AGENTS.md`)
and gives them, in the project: rules in each agent's instructions file, `CODEMAP.md` and `.curator/map.json`,
folder summaries, the `curator` MCP server (`.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json`) and the
after-edit hook. `curator init` offers it; the VS Code extension and the JetBrains plugin offer it when they
open such a project. `curator ai status` shows what is shared; re-running only updates.

**Measured:** on 150 random tasks in Bluesky, Mattermost Mobile and Dub (change one section of a component or
hook), an agent using Curator's outline read **83% fewer tokens** than one that opens whole files, and **45%
fewer** than a careful agent that reads only the whole component. Finding where something is used took 85%
fewer tokens with the map than with grep. This counts reading cost, not agent runs; method, limits and raw data are in
[bench/reading](bench/reading/README.md).

It measures the tokens an agent reads to find and open code: not your total AI API cost, and not a saving on
every task (on small components a careful agent can read less). Rerun it yourself, free, with no model calls:

```sh
cargo build --release -p curator_cli
bench/fetch.sh /tmp/apps
CURATOR=target/release/curator python3 bench/reading/reading_bench.py bluesky /tmp/apps/bluesky src 50 > bluesky.json
python3 bench/reading/summary.py   # the published tables, from bench/reading/results.json
```

## Try it

```sh

curator init                                 # write curator.config.json (detected stack, scope, base)
curator check                                # files changed on this branch only (the default scope)
curator check --all                          # every file
curator check path/to/src                    # what would change; exit 1 if anything would
curator --fix-dry-run path/to/src            # show the diff, write nothing
curator path/to/src                          # clean, then organise (write)
curator organise path/to/src                 # only reorder
curator clean path/to/src                    # only remove unused imports
curator check -v path/to/src                 # also list info findings (hoists, Flow skips)
curator check --json path/to/src             # machine-readable, with diffs
curator check --changed [--base main]        # changed files even when the config says "all"
curator check --staged                       # only staged files (pre-commit)
```

Without paths, Curator covers the files changed against the base branch (committed, staged, unstaged and new),
and the summary line says so; `--all`, naming paths, or `"scope": "all"` in the config cover everything.
Outside git it covers every file. `--on-unsafe-move hoist|skip|error` (default `hoist`): what to do when a dependency keeps a statement above
its section. `--level off|report|safe|aggressive` (default `safe`): how far clean goes. `.gitignore` is respected and `node_modules` skipped. Run it on a clean git tree so `git diff`
shows exactly what changed.

## Configuration (optional)

`curator.config.json` (or `.curatorrc`, `.curatorrc.json`, `"curator"` in `package.json`; nearest folder wins;
comments and trailing commas allowed):

```jsonc
{
  "scope": "changed",                                 // changed | staged | all (runs without paths)
  "base": "main",                                     // the branch "changed" compares with
  "organise": {
    "onUnsafeMove": "hoist",                          // hoist | skip | error
    "sections": {
      "routing":  { "hooks": ["useAppTheme"] },       // your own hooks: section, and no effects
      "store":    { "match": "^use\\w+Store$" },
      "handlers": { "hooks": ["usePreventDoubleTap"] }
    },
    "lazyCallbacks": ["useStableHandler"],             // hooks whose function argument runs later
    "unknownHooks": "routing",
    "imports": { "aliasPatterns": ["^@/"], "mergeDuplicates": true }
  },
  "clean": {
    "level": "safe",                                   // off | report | safe | aggressive
    "rules": { "unusedImports": { "level": "safe", "keepReact": "jsx" } }   // jsx | always | never
  },
  "ignore": ["**/legacy/**"],
  "overrides": [{ "files": "src/app/**", "options": { "organise": { "onUnsafeMove": "error" } } }]
}
```

Listing your custom hooks matters: Curator keeps unknown custom hooks in their original order (they may run
effects), which often keeps other statements out of their section. `tsconfig.json` / `jsconfig.json` `paths`
are picked up as import aliases automatically. `--config <file>` forces one config for every file.

Shared presets and community packs: `"preset": ["@acme/curator-config", "./base.json"]` merges whole
configurations under yours; `"packs": ["curator-pack-mobx"]` adds a library's hooks to sections (added to your
lists, not replacing them). Format, lookup and examples: [docs/packs.md](docs/packs.md), [packs/](packs).

## What it does today

**Imports** (every file): directives stay first; side-effect imports (`import 'x'`) and any other statement
are barriers; groups react → third-party → aliases → relative → styles → assets, one blank line between
groups, stable inside a group; imports of one module merged when unambiguous. An import Curator rewrites (merged,
or with names removed) is laid out the way the project's Prettier or Biome config would print it (line width,
indentation, trailing comma, bracket spacing; `.editorconfig` too), so a formatter check right after passes.

**Components and hooks**:

every function component (PascalCase, returns JSX; also `memo` / `forwardRef` / HOC-wrapped and
`export default function`) and custom hook (`use*`) gets this body order:

props destructuring → routing & context → store → server data → state & refs → derived → effects →
handlers → render functions → `return`

Safety (DESIGN §7): statements only move between barriers (`if`, loops, early `return`, plain calls, `let`,
`// curator-ignore`); a statement never moves above anything it uses while rendering (references are resolved
with `oxc_semantic`); effect registrations and render-time side effects keep their order; comments travel with
their statement; untouched code is byte-identical; output is re-parsed and checked before it is written, and a
second run changes nothing. Flow files are skipped.

**File layout** (top-level statements, every file): types → constants → helpers → exported functions →
components and hooks (each with its `Props` type directly above, `displayName` / statics and `memo(…)` wrappers
directly below) → styles → exports. Other kinds follow DESIGN §5.1: Redux Toolkit slices (initial state →
slice → actions → selectors → default export), sagas (workers → helpers → watchers), tests (see **Tests** below), Storybook (meta → default export → stories),
Next.js / Remix / Expo Router routes (config → metadata → static params → loader → action → component →
`ErrorBoundary`), types-only files (enums → types → interfaces). Class components: statics → constructor / state → lifecycle in React call order → handlers → `render*` →
`render()` (fields that run code keep their order). App entry files and codegen specs are not
reordered. A statement never moves above something it needs while the module loads, and module-level side
effects keep their order. Configure with `organise.module`: `{ "styles": "after" | "before", "helpers":
"before" | "after", "testBlocks": true, "kind": "saga" }` (`kind` in `overrides` maps paths to a kind).

**Unused imports** (clean, runs before organise): a name nothing refers to (as a value, type, JSX tag or
re-export) is removed from its import. Removing some names of an import is always safe, because the module
still loads. A whole unused import goes only when that cannot change what runs:

- `import type …`: always removed.
- TypeScript files: removed, because TypeScript, Babel and esbuild already drop it. When tsconfig sets
  `verbatimModuleSyntax` (or `preserveValueImports` / `importsNotUsedAsValues: "preserve"`) it is kept and
  reported, since the module still loads.
- JavaScript files: kept and reported at `safe`, because the module may run code when it loads. `aggressive`
  removes it.

Kept on purpose: `React` from `react` in files with JSX (`keepReact`), `@jsx` / `@jsxFrag` pragma names, names
mentioned in comments (JSDoc types, `{@link}`), imports with comments inside, and the last import of a file
(removing it would turn the module into a script). Files that call `eval` are skipped. Original style is kept
(`{a}` or `{ a }`, multi-line lists, trailing commas). A next-line directive (`// eslint-disable-next-line`,
`// @ts-expect-error`) directly above a removed import goes with it. `report` level only warns.

**Other clean rules** (`safe` unless noted): unused locals and functions (a call stays: `const x = doX()`
becomes `doX();`), unused `useState` / `useRef` / `useCallback`, empty `useEffect`, unused `StyleSheet.create`
keys (only when every use is `styles.key`). Reported, not changed (shown with `-v`): unused `useSelector` /
`useQuery` / `useMemo` results, unused destructured props, `eslint-disable` / `@ts-ignore` without a reason,
files over 500 lines, bare timer delays, empty handlers (`onPress={() => {}}`), hardcoded UI strings (JSX text
and `title` / `placeholder` / `accessibilityLabel` …; text inside `<Trans>` / `<FormattedMessage>` and test or
story files are skipped). Opt-in: `"console": "safe"` removes `debugger` and `console.log`.
Rules repeat until nothing changes, so a local and the import only it used both go.

**Inline styles** (`inlineStyles`, React Native files): `style={{ … }}`, an object inside `style={[ … ]}`, and
`*Style` props (`contentContainerStyle`) on components, when every value is a literal, move to the file's
`StyleSheet.create` (created at the end, `StyleSheet` added to the `react-native` import, if missing) under a key
named after the element (`view`, `text2`, `flatListContentContainer`); identical objects share a key. Dynamic
objects, DOM elements (`<div>` in `.web.tsx`), module-level JSX and files where `styles` is also a local name
are left alone.

**Large files** (`maxFileLines`, report, default 500 lines): the report names what to split, measured:
`styles (140 lines) → Card.styles.ts; renderHeader, renderRow (210 lines) → subcomponents; 9 handlers (160 lines)
→ useCardHandlers` (parts under 10 lines are not named). At `aggressive` the CLI also moves the styles: a new
`Card.styles.ts` gets `export const styles = …` with the comments above it and only the imports it uses, and
`Card.tsx` imports `{styles}` from it (never over an existing file; not for platform files, `index` files, or
styles that use a top-level name other than an import). Editors, Prettier and MCP only report.

**Theme colours** (`hardcodedColors`, on once you name a tokens file):
`"hardcodedColors": { "tokens": "src/theme/colors.ts", "importFrom": "@/theme/colors" }`. Every exported
object in that file is read (nested keys too: `colors.gray[500]`). A colour literal under a colour key
(`color`, `backgroundColor`, `fill`, `stroke`, `tint` …, in styles or JSX props) that equals a token, after
normalising (`#FFF` = `#ffffff`, `white`, `rgba(0, 0, 0, .5)` spacing), becomes the token, and the import is
added in the file's quote and semicolon style (or an existing one, relative or alias, is reused). Colours with
no token are reported; `"level": "report"` only reports. `curator-ignore` on the line or the line above keeps
one. The tokens file, tests and stories are skipped.

**Notes, TODOs and the graveyard** (`curator notes extract [paths]`, separate from `curator`): comments that
are records rather than code docs move to Markdown sidecars in `.curator/`, anchored to symbols
(`OrderList.onPress`), never line numbers, with the date and commit from `git blame`:

- `TODO` / `FIXME` / `HACK` / `XXX` with text → `.curator/todos/<path>.todos.md`;
- history notes that start with a ticket (`ABC-123: …`, `[ABC-123] …`) → `.curator/notes/<path>.notes.md`;
- commented-out code (parses, reads as code) → `.curator/graveyard/<path>.graveyard.md`.

Stay in the code: warnings ("never", "must", "otherwise", …), JSDoc, directives (`eslint-…`, `@ts-…`),
file headers, comments that only cite a ticket, comments that ask to be kept ("keep", "temporarily",
"uncomment"). Code is otherwise untouched: the output is checked to be the input minus those comments.
Running it again adds nothing. `curator why <file> [symbol]` prints what is recorded for a symbol (its
parents and children included); `curator notes add <file> <symbol> "<text>" [--todo]` records one by hand;
`curator restore <file> <symbol>` lists removed code and `--take N` prints block N and deletes it from the
graveyard (paste it back yourself: sidecars record symbols, not lines). `curator notes list [--stale]` prints the TODOs, marking those older than
`notes.todoStaleDays` (90). Config: `"notes": { "root": ".curator", "ticketPattern": "[A-Z][A-Z0-9]+-\\d+",
"todoStaleDays": 90 }`.

**Vue and Svelte** (`.vue`, `.svelte`): each `<script>` block is organised as a module of its own kind, with
imports grouped (`vue` / `svelte` in the framework group, SvelteKit `$lib` / `$app` as aliases). `<script setup>`
and Svelte instance scripts follow the component order in their terms: types → `defineProps` / `defineEmits` /
`$props()` → constants → composables (`useRoute()`, `storeToRefs`, `inject`) → state (`ref`, `reactive`,
`$state`) → `computed` / `$derived` → `watch` / `$effect` → lifecycle (`onMounted`, `onMount`) → functions →
`defineExpose`. Watchers, lifecycle hooks and composables keep their own relative order; Svelte 4 `export let`
and `$:` stay where they are. Blocks are put in the order script → template / markup → style → custom blocks
(comments above a block travel with it). Clean does not run on these files yet (template-only uses of imports).

**Angular** (classes decorated `@Component`, `@Directive`, `@Injectable` or `@Pipe`): members are ordered
statics → `inject()` → inputs (`@Input`, `input()`, `model()`, `@Input` setters) → outputs (`@Output`, `output()`,
`EventEmitter`) → queries (`@ViewChild`, `viewChild()` …) → state (`signal`, `computed`, plain fields,
`@HostBinding`) → getters / setters → constructor → lifecycle hooks in Angular's order (`ngOnChanges` …
`ngOnDestroy`) → `@HostListener` methods → public methods → private / protected methods. A field whose
initialiser reads another member (`this.x`) stays below it; callbacks of `computed`, `effect`, `linkedSignal`
and `resource` run later, so what they read does not pin them. A class with any other decorator on a member is
left as written.

**Flutter, SwiftUI, Jetpack Compose** (`.dart`, `.swift`, `.kt`, parsed with tree-sitter):
- Flutter widget and `State` classes (also Riverpod / flutter_hooks bases): constructors → static members →
  fields → getters / setters → `createState` → lifecycle (`initState` … `dispose`) → other methods →
  `_build…` helpers and methods returning a widget → `build`. Fields keep their relative order.
- SwiftUI `struct … : View`: nested types → static members → `@Environment` → inputs (`let` without a value,
  `@Binding`, `@ObservedObject`) → `@State` / `@StateObject` / `@FocusState` … → other stored properties →
  `init` → `body` → other `some View` properties and functions → computed properties → functions. Without an
  `init`, stored properties stay in their order (the memberwise initialiser takes them in that order).
- Compose files (with `@Composable`): top-level properties (in their order) → types → public composables →
  private / internal composables → other functions → previews (any annotation with `Preview` in its name).
  Plain Kotlin files are left alone for now.

- Kotlin classes (any `.kt`): properties and `init` blocks (in their order) → secondary constructors →
  methods → companion object → nested types (the Kotlin coding conventions' class layout). Not enum or
  annotation classes.

**Python, Java, Go** (`.py`, `.java`, `.go`):
- Python classes: docstring → statements that run with the class body (attributes, nested classes such as
  Django `Meta` / choices, `if` blocks; in their order) → `__new__` / `__init__` / `__post_init__` → other
  dunders → properties (setters stay with their getter) → class / static methods → public → `_private`
  methods (test classes: see **Tests** below). A decorator outside `property`, `classmethod`, `staticmethod`, `cached_property`, `abstractmethod`,
  `override`, `overload`, `x.setter` (validators, routes, fixtures, …), or a class-level statement that names
  a method, leaves the class as written.
- Java classes: static fields and `static {}` blocks → instance fields and `{}` blocks (each in their order)
  → constructors → methods (in their order) → nested types. Enums, records and interfaces are left alone.
  Test classes (JUnit 3/4/5, TestNG): lifecycle methods in the order they run (`@BeforeSuite` → `@BeforeTest` →
  `@BeforeAll` / `@BeforeClass` → `@BeforeEach` / `@BeforeMethod` → the `@After…` ones in reverse) → tests, in
  their order (`priority`, `dependsOnMethods` untouched) → helpers and `@DataProvider`s.
- Go files: constants → variables → `init` functions (each in their order) → each type followed by its
  `New<Type>` constructors and its methods → other functions.

A file the grammar cannot fully read is left unchanged. Clean rules are JS / TS only.

**Tests: one rule in every language.** Shared fields, fakes and mocks first → lifecycle hooks in the order the
runner calls them → tests, in their original order (never sorted) → helpers.
- Jest, Vitest, Mocha (BDD and TDD), Jasmine, Cypress, Playwright: `jest.mock` / `vi.mock` / `test.use` →
  shared values (`let cart;`) → `beforeAll` → `beforeEach` → `afterEach` → `afterAll` → tests and nested
  `describe` / `context` / `test.describe` → helpers, at the top level and in every `describe`. Mocha's
  `before` / `after` / `setup` / `teardown` count as hooks only when given a function.
- JUnit 3/4/5, TestNG (Java), JUnit and kotlin.test (Kotlin): fields → constructors → `@BeforeSuite` …
  `@AfterSuite` in run order → `@Test` methods → helpers (→ companion object in Kotlin).
- unittest and pytest: class attributes → fixtures → `setUpClass` → `setUp` → `asyncSetUp` → `asyncTearDown` →
  `tearDown` → `tearDownClass` (and `setup_method` / `teardown_method` …) → `test_*` → helpers. In a pytest
  module: imports and statements → fixtures → `setup_module` … `teardown_module` → tests and `Test…` classes →
  helpers. A decorator, default value or module-level statement that needs a moving function leaves the file
  as written.
- Go `_test.go`: constants, variables, types → `TestMain` → `Test…`, `Benchmark…`, `Fuzz…`, `Example…` →
  helpers; testify suites: `SetupSuite` → `SetupTest` → `BeforeTest` → `AfterTest` → `TearDownTest` →
  `TearDownSuite` → `Test…` methods → helpers.
- XCTest and Swift Testing: nested types → static members → properties → `init` → class `setUp` → `setUp`
  (async, `WithError`, plain) → `tearDown` (the reverse) → class `tearDown` → tests (`test…`, `@Test`) →
  helpers.
- Dart `flutter_test` / `package:test`, in `main()` and every `group`: shared variables and local functions
  (Dart reads a local name only after its declaration) → `setUpAll` → `setUp` → `tearDown` → `tearDownAll` →
  `test` / `testWidgets` / `group`.

**JetBrains plugin** ([packages/jetbrains](packages/jetbrains)): Code | Curate File and optional curate on
save in IntelliJ IDEA, WebStorm, Android Studio … (2024.3+), through `curator --stdin-filepath --json`. Built
and tested headless (2024.3); see its README.

**Prettier plugin** ([packages/prettier-plugin-curator](packages/prettier-plugin-curator)): add
`"plugins": ["prettier-plugin-curator"]` and format-on-save also curates. It pipes each file through
`curator --stdin-filepath <file>` (also usable from editors: source on stdin, result on stdout).

**CI** ([action.yml](action.yml), [docs/github-action.md](docs/github-action.md)): a GitHub Action that runs
`curator check --format github` on the pull request's changed files and annotates them; `--format github` works
in any workflow.

**ESLint plugin** ([packages/eslint-plugin-curator](packages/eslint-plugin-curator)): in a flat config,
`import curator from 'eslint-plugin-curator'` and add `curator.configs.recommended`. Rule `curator/curated`
reports a file Curator would change ("Not curated: removed unused import `x`") with a whole-file fix for
`eslint --fix`, and Curator's warnings at their line. Options: `passes` (`all` | `organise` | `clean`),
`findings` (default `true`), `curatorPath`. It runs `curator --stdin-filepath <file> --json`, which prints
`{"output": <text or null>, "findings": […]}`.

**Rules for AI agents** (`curator rules export`): writes the layout and conventions above, generated from
your config (section order, team hooks, import groups and aliases, clean rules that are on), into
`AGENTS.md`, `CLAUDE.md`, `.cursor/rules/curator.mdc`, `.github/copilot-instructions.md` or `.windsurfrules`.
Only the block between `<!-- curator:start -->` and `<!-- curator:end -->` is Curator's; the rest of each file
is kept, and a second run changes nothing. Targets: `--target cursor` (repeatable), else `"ai": { "rules":
["agents", "cursor"] }`, else `AGENTS.md` plus every agent already set up in the project. A `CLAUDE.md` that
only imports `@AGENTS.md` is left alone. `curator rules print` shows the text; `--fix-dry-run` shows the diff.

**Outline and MCP for agents.** `curator outline <file> [--json]` prints a file's sections with line ranges
(imports, each symbol, and inside components and hooks: routing & context, store, state & refs, effects,
handlers, return …), so an agent reads 20 lines instead of 1,200. `curator mcp` is a Model Context Protocol
server on stdio with seven tools: `outline`, `map`, `summary` (a folder's summary), `context`, `why` (notes, TODOs and removed code recorded for a symbol),
`check` (what would change, no writes) and `organise` (returns the diff; writes only with `write: true`).
Paths are relative to the project root; paths outside it are refused.

`curator summaries` writes one Markdown page per folder to `.curator/summaries/<folder>.md`: what it holds (file
kinds, components, hooks), which folders use it and what it depends on (folders, packages; aliases count as
folders), its largest files and subfolders. `--stdout [folders]` prints instead; `"ai": { "folderSummaries": true }`
makes `curator map` write them too; MCP tool `summary`. Pages of folders that are gone are removed (only pages
Curator wrote).

`curator unused [paths] [--json] [--entry <glob>]` lists, across the project, exports no file imports, files
nothing imports, and `dependencies` no file imports or root config names (report only). It follows barrels
(`export * from`, `export {a} from`), counts `import * as`, `import()` and `require` as using everything, and
resolves relative, ESM `.js`, tsconfig `paths` / `baseUrl` (nearest tsconfig) and workspace package imports
(`@acme/ui`, `@acme/ui/icons`). Entry points are never unused: `App`, `main`, `bin`, configs, tests, stories,
mocks, scripts, top-level files, `package.json` `main` / `exports` / `bin` targets, a package's `index`, Next.js
and Expo Router route folders (when the package uses them), and `"unused": { "entries": ["src/workers/*.ts"] }`.

`curator report [paths] [--json] [--no-history]` shows how curated the project is, without changing it: organised %
(files organise would leave alone), clean %, files without advice, a 0–100 score (50 % organised, 30 % clean,
20 % no advice), what is left by rule, the largest and noisiest files, and the change since the last run of the
same scope (`.curator/report-history.jsonl`, one JSON line per run). `--json` is for dashboards and CI.

`curator map [paths] [--markdown]` writes `.curator/map.json` (and `CODEMAP.md`): per file its kind,
components, hooks defined and used, exports, imports, and which project files import it (relative imports,
tsconfig `paths` aliases and React Native platform files `.ios` / `.android` / `.native` / `.web`). MCP tool `map`.
`curator context ABC-123` gathers a ticket in one read: notes and TODOs that mention it, the symbols they
belong to and where those are now, and the commits that mention it with the files they touched (MCP `context`).

**Editors.** `curator lsp` is a language server on stdio: diagnostics (Curator's warnings, and a hint when a
file is not in the standard layout), code actions `source.fixAll.curator` (clean + organise) and
`source.organizeImports.curator` (organise only) for `editor.codeActionsOnSave`, and CodeLens above symbols with
notes (`📝 Card: 2 notes · 1 TODO`). It is not a formatter, so Prettier keeps that job. The VS Code extension
([packages/vscode](packages/vscode), also for Open VSX editors) runs it and adds **Curator: Organise and Clean
This File** and **Curator: Show Notes for This File**; organise on save with
`"editor.codeActionsOnSave": { "source.fixAll.curator": "explicit" }`.

**After-edit hook.** `curator hooks install --claude` (adds a `PostToolUse` hook to `.claude/settings.json`) or
`--cursor` (`afterFileEdit` in `.cursor/hooks.json`); other settings are kept. Every file the agent edits is then
curated and ticket notes it wrote move to `.curator/notes/`; the hook never blocks the agent and tells Claude to
re-read a file it changed. [packages/claude-code-plugin](packages/claude-code-plugin) bundles the hook, the MCP
server and a skill.

```sh
claude mcp add curator -- curator mcp          # Claude Code
# other clients: { "mcpServers": { "curator": { "command": "curator", "args": ["mcp"] } } }
```

Ignore controls: `/* curator-ignore-file */`, `// curator-ignore` above a component, a statement or an import,
`// curator-disable clean/<rule>` (kebab-case, e.g. `clean/unused-styles`) for a file.

**Playground** ([packages/playground](packages/playground)): Curator compiled to WebAssembly, in one static
page. Paste a file and see the curated result, the diff, the outline and the findings; nothing leaves the browser.
`npm run build && npm run serve` in that folder, then open http://localhost:8080.

## Development

```sh
cargo build --release   # target/release/curator
cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Fixtures: `fixtures/organise/{in-order,out-of-order,unsafe}/<case>/` with `input.*`, `output.*`, optional
`options.json` and `report.json`. Harness: `crates/curator_core/tests/fixtures.rs` (output, idempotence,
parse, same statements before/after, findings). Clean: `fixtures/clean/<case>/` (no `output.*` = unchanged),
harness `crates/curator_core/tests/clean_fixtures.rs`. `CURATOR_BLESS=1 cargo test` writes missing outputs for new
cases — review them before keeping.

Performance gate (DESIGN §9): `bench/fetch.sh` checks out the public corpus pinned in `bench/budgets.json`
(Bluesky, Mattermost) into `bench/corpus/`; `cargo build --release && target/release/curator_bench --curator
target/release/curator --corpus-dir bench/corpus` measures the whole repo, `check --changed` and the per-file
p99, and exits 1 when a budget is exceeded. CI runs it as the `bench` job.

Releasing: [docs/releasing.md](docs/releasing.md).

## Licence

MIT. See [LICENSE](LICENSE).
