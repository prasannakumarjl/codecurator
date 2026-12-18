#!/usr/bin/env node
'use strict';
// Runs the curator CLI for the plugin's hook and MCP server, wherever it is installed:
// CURATOR_BIN, then the project's own `codecurator` (npm i -D codecurator), then `curator` on PATH.
const { spawnSync } = require('node:child_process');

const args = process.argv.slice(2);
const projectDir = process.env.CLAUDE_PROJECT_DIR || process.cwd();

function projectBinary() {
  try {
    const launcher = require.resolve('codecurator', { paths: [projectDir] });
    return require(launcher).binPath();
  } catch {
    return null;
  }
}

function run(bin, shell) {
  const result = spawnSync(bin, args, { stdio: 'inherit', shell });
  if (result.error) return result.error;
  if (result.signal) process.kill(process.pid, result.signal);
  process.exit(result.status ?? 1);
}

const local = process.env.CURATOR_BIN || projectBinary();
if (local) {
  const error = run(local, false);
  console.error(`curator: cannot run ${local}: ${error.message}`);
  process.exit(1);
}

// Global npm installs are `curator.cmd` on Windows, which needs a shell to run.
const error = run('curator', process.platform === 'win32');
console.error(
  error.code === 'ENOENT'
    ? 'curator: not found. Install it in the project (npm i -D codecurator) or globally (npm i -g codecurator).'
    : `curator: ${error.message}`,
);
process.exit(1);
