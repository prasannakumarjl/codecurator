# Set up Curator with a prompt

Paste one of these into Claude Code, Cursor, Copilot, Windsurf or any coding agent. Each prompt installs
Curator the way you choose, writes its configuration, shares its context with your AI agents and shows you
what it would change. It changes no source file until you say so. `curator ai prompt` prints the first one.

## CLI (any project)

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

## VS Code (and Cursor, Windsurf, VSCodium)

```text
Set up Curator (https://github.com/prasannakumarjl/codecurator) for this project in my editor.

1. Install the editor extension "codecurator.curator": `code --install-extension codecurator.curator`
   (in Cursor `cursor --install-extension codecurator.curator`, in Windsurf `windsurf --install-extension
   codecurator.curator`, in VSCodium `codium --install-extension codecurator.curator`). If that command is
   not available, tell me to install "Curator" from the Extensions view.
2. Install the CLI the extension runs, as a dev dependency with this project's package manager
   (`npm i -D codecurator`, `pnpm add -D codecurator`, `yarn add -D codecurator`, `bun add -d codecurator`),
   or with `npm i -g codecurator` if there is no package.json.
3. Run `npx curator init --ai`: it writes `curator.config.json` and shares Curator's context (rules, CODEMAP.md,
   folder summaries, MCP server, after-edit hook) with the AI agents set up here. If it reports no agent, run
   `npx curator ai setup --yes --agent <you>` (claude, cursor, copilot, windsurf or agents).
4. Run `npx curator check --all` and show me what would change, grouped by file. Change no source file until
   I say so. Then tell me how to use it in the editor: "Curator: Organise and Clean This File", Fix All on
   save, and the notes CodeLens.
```

## JetBrains (IntelliJ IDEA, WebStorm, Android Studio, PyCharm, GoLand …)

```text
Set up Curator (https://github.com/prasannakumarjl/codecurator) for this project in my JetBrains IDE.

1. Install the IDE plugin "dev.codecurator.curator". If an IDE command-line launcher is available (`idea`,
   `webstorm`, `studio`, `pycharm`, `goland` …), run `<launcher> installPlugins dev.codecurator.curator`;
   otherwise tell me to install "Curator" from Settings | Plugins | Marketplace and restart the IDE.
2. Install the CLI the plugin runs: as a dev dependency with this project's package manager
   (`npm i -D codecurator` …) or, for a project without package.json, `npm i -g codecurator`. Print the path
   of the installed binary (`which curator`, or `node_modules/.bin/curator`) so I can set it in
   Settings | Tools | Curator if the IDE does not find it.
3. Run `npx curator init --ai` (or `curator init --ai`): it writes `curator.config.json` and shares Curator's
   context (rules, CODEMAP.md, folder summaries, MCP server, after-edit hook) with the AI agents set up here.
4. Run `npx curator check --all` and show me what would change, grouped by file. Change no source file until
   I say so. Then tell me how to use it in the IDE: Code | Curate File, curate on save in Settings | Tools |
   Curator, and Tools | Curator for AI agents.
```

## Prettier plugin

```text
Make Prettier also curate files with Curator (https://github.com/prasannakumarjl/codecurator) in this project.

1. Add `codecurator` and `prettier-plugin-curator` as dev dependencies with this project's package manager.
2. Add "prettier-plugin-curator" to the `plugins` list of the existing Prettier configuration (keep every
   other option and plugin; create `.prettierrc` with `{ "plugins": ["prettier-plugin-curator"] }` only if
   there is no configuration).
3. Run `npx curator init --ai` to write `curator.config.json` and share Curator's context with the AI agents
   set up here.
4. Run `npx prettier --check .` and show me which files would change. Do not write any file until I say so.
```

## ESLint plugin

```text
Make ESLint report and fix what Curator (https://github.com/prasannakumarjl/codecurator) would change in
this project.

1. Add `codecurator` and `eslint-plugin-curator` as dev dependencies with this project's package manager.
2. In the flat config (`eslint.config.js` / `.mjs` / `.ts`), `import curator from 'eslint-plugin-curator'` and
   add `curator.configs.recommended` to the exported list, keeping everything else.
3. Run `npx curator init --ai` to write `curator.config.json` and share Curator's context with the AI agents
   set up here.
4. Run `npx eslint .` and show me the `curator/curated` reports, grouped by file. Do not run `--fix` until I
   say so.
```

## GitHub Action (CI)

```text
Add a Curator (https://github.com/prasannakumarjl/codecurator) check to this project's pull requests.

1. Create `.github/workflows/curator.yml`: on `pull_request`, check out with `fetch-depth: 0`, then
   `uses: prasannakumarjl/codecurator@v0.1.4` with `command: check`. Follow the repository's existing workflow
   style (runner, naming).
2. If there is no `curator.config.json`, run `npx -y codecurator init` to write one.
3. Run `npx -y codecurator check` locally and show me what the check would flag on this branch, so I can fix
   it before the first pull request. Do not change source files.
```

## Claude Code plugin

The plugin is installed with two commands you type in Claude Code (an agent cannot run them for you):

```text
/plugin marketplace add prasannakumarjl/codecurator
/plugin install curator@codecurator
```

It adds the MCP server, the after-edit hook and a skill. Then paste the CLI prompt above, so the project
also gets the config, the rules and the codebase map that other agents and teammates use.
