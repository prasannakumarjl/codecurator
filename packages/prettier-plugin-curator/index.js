// prettier-plugin-curator: runs Curator (clean + organise) on JS / TS files before Prettier
// formats them. Prettier keeps formatting; Curator only moves and removes code.
//
// The plugin wraps Prettier's own parsers (`babel`, `babel-ts`, `typescript`) with a
// `preprocess` step that pipes the file through `curator --stdin-filepath <file>`. If the
// binary is missing or fails, the file is formatted unchanged and a warning is printed once.

import { spawnSync } from 'node:child_process';
import * as babel from 'prettier/plugins/babel';
import * as typescript from 'prettier/plugins/typescript';

const warned = new Set();

function warnOnce(key, message) {
  if (warned.has(key)) return;
  warned.add(key);
  console.warn(`[prettier-plugin-curator] ${message}`);
}

/** The installed `codecurator` package's binary, if any (it is a dependency of this plugin). */
function packagedBinary() {
  try {
    return require('codecurator').binPath();
  } catch {
    return undefined;
  }
}

/** The `curator` binary: the `curatorPath` option, `CURATOR_BIN`, the `codecurator` package, `curator` on PATH. */
function binary(options) {
  return options.curatorPath || process.env.CURATOR_BIN || packagedBinary() || 'curator';
}

/** A path for config lookup and the file kind; a stand-in when Prettier reads stdin. */
function filepathOf(options) {
  if (options.filepath) return options.filepath;
  return options.parser === 'babel' ? 'stdin.jsx' : 'stdin.tsx';
}

function curate(text, options) {
  if (options.curatorPasses === 'off') return text;
  const args = ['--stdin-filepath', filepathOf(options)];
  if (options.curatorPasses === 'organise' || options.curatorPasses === 'clean') {
    args.unshift(options.curatorPasses);
  }
  const bin = binary(options);
  const run = spawnSync(bin, args, { input: text, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (run.error) {
    warnOnce(`spawn:${bin}`, `could not run \`${bin}\` (${run.error.code ?? run.error.message}); files are formatted without curating. Set the \`curatorPath\` option or CURATOR_BIN.`);
    return text;
  }
  if (run.stderr) process.stderr.write(run.stderr);
  // 0: done; 1: an error finding, stdout holds the input unchanged. Anything else: leave it.
  if ((run.status === 0 || run.status === 1) && typeof run.stdout === 'string' && run.stdout.length > 0) {
    return run.stdout;
  }
  return text;
}

function wrap(parser) {
  return {
    ...parser,
    preprocess(text, options) {
      const curated = curate(text, options);
      return parser.preprocess ? parser.preprocess(curated, options) : curated;
    },
  };
}

export const options = {
  curatorPath: {
    category: 'Curator',
    type: 'string',
    description: 'Path to the `curator` binary (default: CURATOR_BIN, then `curator` on PATH).',
  },
  curatorPasses: {
    category: 'Curator',
    type: 'choice',
    default: 'all',
    description: 'What Curator does before formatting.',
    choices: [
      { value: 'all', description: 'Clean, then organise (same as `curator`).' },
      { value: 'organise', description: 'Only reorder.' },
      { value: 'clean', description: 'Only remove unused code.' },
      { value: 'off', description: 'Do nothing.' },
    ],
  },
};

export const parsers = {
  babel: wrap(babel.parsers.babel),
  'babel-ts': wrap(babel.parsers['babel-ts']),
  typescript: wrap(typescript.parsers.typescript),
};

export default { options, parsers };
