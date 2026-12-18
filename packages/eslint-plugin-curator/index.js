// eslint-plugin-curator: one rule, `curator/curated`. It pipes the file through
// `curator --stdin-filepath <file> --json` and
//   - reports a file Curator would change ("not curated: …"), with a fix that applies Curator's output,
//   - reports Curator's warnings (unused props, lint suppressions, large files, …) at their line when
//     the message names one, else at the top of the file.
// If the binary is missing the rule warns once and reports nothing.

import { spawnSync } from 'node:child_process';

const warned = new Set();

/** The installed `codecurator` package's binary, if any (it is a dependency of this plugin). */
function packagedBinary() {
  try {
    return require('codecurator').binPath();
  } catch {
    return undefined;
  }
}

function warnOnce(key, message) {
  if (warned.has(key)) return;
  warned.add(key);
  console.warn(`[eslint-plugin-curator] ${message}`);
}

/** Line named in a finding message: `… (line 12)` or `line 12: …`. */
function lineOf(message, lines) {
  const m = /\bline (\d+)\b/.exec(message);
  const n = m ? Number(m[1]) : 1;
  return Math.min(Math.max(n, 1), Math.max(lines, 1));
}

function run(text, filename, opts) {
  const bin = opts.curatorPath || process.env.CURATOR_BIN || packagedBinary() || 'curator';
  const args = ['--stdin-filepath', filename, '--json'];
  if (opts.passes === 'organise' || opts.passes === 'clean') args.unshift(opts.passes);
  const r = spawnSync(bin, args, { input: text, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (r.error) {
    warnOnce(`spawn:${bin}`, `could not run \`${bin}\` (${r.error.code ?? r.error.message}); set the rule's \`curatorPath\` option or CURATOR_BIN.`);
    return null;
  }
  if (r.status !== 0) {
    warnOnce(`status:${bin}`, `\`${bin}\` failed: ${r.stderr.trim()}`);
    return null;
  }
  try {
    return JSON.parse(r.stdout);
  } catch {
    warnOnce(`json:${bin}`, `\`${bin}\` printed no JSON (needs a Curator version with \`--stdin-filepath --json\`).`);
    return null;
  }
}

const curated = {
  meta: {
    type: 'layout',
    fixable: 'code',
    docs: {
      description: 'Files follow the Curator layout and have no clutter Curator removes',
      url: 'https://github.com/codecurator-dev/curator#eslint-plugin',
    },
    schema: [
      {
        type: 'object',
        properties: {
          passes: { enum: ['all', 'organise', 'clean'] },
          findings: { type: 'boolean' },
          curatorPath: { type: 'string' },
        },
        additionalProperties: false,
      },
    ],
    messages: {
      notCurated: 'Not curated: {{what}}. Run `curator` or `eslint --fix`.',
      finding: '{{message}} (curator {{code}})',
    },
  },
  create(context) {
    const opts = { passes: 'all', findings: true, ...(context.options[0] ?? {}) };
    return {
      'Program:exit'(node) {
        const source = context.sourceCode;
        const filename = context.physicalFilename ?? context.filename;
        const result = run(source.text, filename, opts);
        if (!result) return;
        const lines = source.lines.length;
        if (typeof result.output === 'string' && result.output !== source.text) {
          const changes = result.findings.filter((f) => f.severity === 'info').map((f) => f.message);
          const what = changes.length ? changes.slice(0, 2).join('; ') + (changes.length > 2 ? `; +${changes.length - 2} more` : '') : 'layout differs';
          context.report({
            node,
            loc: { line: 1, column: 0 },
            messageId: 'notCurated',
            data: { what },
            fix: (fixer) => fixer.replaceTextRange([0, source.text.length], result.output),
          });
        }
        if (!opts.findings) return;
        for (const f of result.findings) {
          if (f.severity === 'info') continue;
          context.report({
            loc: { line: lineOf(f.message, lines), column: 0 },
            messageId: 'finding',
            data: { message: f.message, code: f.code },
          });
        }
      },
    };
  },
};

const plugin = {
  meta: { name: 'eslint-plugin-curator', version: '0.0.1' },
  rules: { curated },
  configs: {},
};

plugin.configs.recommended = {
  name: 'curator/recommended',
  plugins: { curator: plugin },
  rules: { 'curator/curated': 'warn' },
};

export default plugin;
