#!/usr/bin/env node
'use strict';
const { spawnSync } = require('node:child_process');
const { binPath } = require('../index.js');

let bin;
try {
  bin = binPath();
} catch (e) {
  console.error(e.message);
  process.exit(1);
}
const run = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit' });
if (run.error) {
  console.error(`curator: ${run.error.message}`);
  process.exit(1);
}
if (run.signal) process.kill(process.pid, run.signal);
process.exit(run.status ?? 1);
