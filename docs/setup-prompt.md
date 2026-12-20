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
