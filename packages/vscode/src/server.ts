// Pure helpers (no `vscode` import), so they can be tested with plain Node.
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

/**
 * The `curator` binary a project installed with `npm i -D codecurator` (npm, pnpm, Yarn, Bun): the
 * `@codecurator/cli-<os>-<cpu>` package next to the project's `codecurator`. Only resolves paths; never
 * loads the project's code.
 */
export function projectBinary(
  dir: string,
  platform: string = process.platform,
  arch: string = process.arch,
): string | undefined {
  try {
    const launcher = createRequire(join(dir, 'package.json')).resolve('codecurator/package.json');
    const pkg = createRequire(launcher).resolve(`@codecurator/cli-${platform}-${arch}/package.json`);
    const bin = join(dirname(pkg), 'bin', platform === 'win32' ? 'curator.exe' : 'curator');
    return existsSync(bin) ? bin : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The command that starts the language server: the `curator.path` setting, then `CURATOR_BIN`, then the
 * project's own `codecurator` (in a trusted workspace only), then `curator` on PATH.
 */
export function serverCommand(
  configuredPath: string | undefined,
  env: NodeJS.ProcessEnv,
  workspaceDirs: readonly string[] = [],
): { command: string; args: string[] } {
  const configured = (configuredPath && configuredPath.trim()) || env.CURATOR_BIN;
  const project = configured ? undefined : workspaceDirs.map((d) => projectBinary(d)).find(Boolean);
  return { command: configured || project || 'curator', args: ['lsp'] };
}

/** Title of the notes view for a CodeLens target. */
export function whyTitle(file: string, symbol: string | undefined): string {
  const name = file.split(/[\\/]/).pop() ?? file;
  return symbol && symbol !== '(file)' ? `Curator notes: ${name} › ${symbol}` : `Curator notes: ${name}`;
}
