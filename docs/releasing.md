# Releasing

Only the owner can publish. Others cannot push to this repository, tags `v*` are protected, and the publish
job runs in the `release` environment, which holds the tokens and waits for the owner's approval.

## One-time setup (owner)

Each token goes into **Settings → Environments → release → Environment secrets** (or
`gh secret set NAME --env release`). A missing token skips that channel with a warning.

| Channel | Account | Secret |
|---|---|---|
| npm: `codecurator`, `@codecurator/cli-*`, `prettier-plugin-curator`, `eslint-plugin-curator`, `curator-pack-*` | npmjs.com account with 2FA; create the organisation `codecurator` (free, public packages) | `NPM_TOKEN`: granular access token, read and write, packages and scopes: all (for the first release; narrow it to these packages afterwards) |
| VS Code Marketplace | marketplace.visualstudio.com/manage: publisher **codecurator**; Trusted Publishing → Create: owner `prasannakumarjl`, repository `codecurator`, workflow `release.yml`, environment `release` | none (GitHub OIDC) |
| Open VSX | open-vsx.org: sign in with GitHub, sign the publisher agreement | `OVSX_PAT`: access token from the profile page |
| JetBrains Marketplace | plugins.jetbrains.com: the first version is uploaded by hand (the zip from the GitHub release), then | `JETBRAINS_TOKEN`: token from the profile page |

The GitHub release, the GitHub Action (`prasannakumarjl/codecurator@vX.Y.Z`) and the Claude Code plugin
(`/plugin marketplace add prasannakumarjl/codecurator`) need no account. To list the Action on GitHub
Marketplace, tick "Publish this Action to the GitHub Marketplace" when editing the release.

## Each release

1. Set the version everywhere: `Cargo.toml` (`[workspace.package]`), `packages/*/package.json`,
   `packs/*/package.json`, `npm/codecurator/package.json` (and its `optionalDependencies`), the plugins'
   `codecurator` dependency, `packages/jetbrains/build.gradle.kts`, `.claude-plugin` and
   `packages/claude-code-plugin/.claude-plugin/plugin.json`, and the website's built-in version
   (`let VERSION` in `site/install.js`; a test checks it). The live site asks GitHub for the newest release,
   so its version badge and download links follow each release without a redeploy.
2. Write `docs/releases/vX.Y.Z.md`.
3. Commit, then `git tag vX.Y.Z && git push origin main vX.Y.Z`.
4. Actions → release: when the builds pass, approve the `release` environment. The job creates the GitHub
   release and publishes to npm, VS Code Marketplace, Open VSX and JetBrains. Re-running it skips what is
   already published.

Actions → release → **Run workflow** builds every platform, the VS Code extension and the JetBrains plugin
without publishing: use it to check a release before tagging.
