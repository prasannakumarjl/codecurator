// Pure helpers (no `vscode` import), so they can be tested with plain Node.
import { existsSync } from 'node:fs';
import { join } from 'node:path';

/** Files that show an AI agent is set up in a project (the same list as `curator ai status`). */
const MARKERS: Record<string, readonly string[]> = {
  'Claude Code': ['CLAUDE.md', '.claude', '.mcp.json'],
  Cursor: ['.cursor', '.cursorrules'],
  'GitHub Copilot': ['.github/copilot-instructions.md', '.github/instructions', '.vscode/mcp.json'],
  Windsurf: ['.windsurfrules', '.windsurf'],
  'AGENTS.md agents': ['AGENTS.md'],
};

/** Names of the AI agents set up in `dir`. */
export function agentsIn(dir: string): string[] {
  return Object.entries(MARKERS)
    .filter(([, files]) => files.some((f) => existsSync(join(dir, f))))
    .map(([name]) => name);
}

/** `curator ai status --json` output: whether everything Curator can share is shared already. */
export function sharedAlready(statusJson: string): boolean {
  try {
    return JSON.parse(statusJson).complete === true;
  } catch {
    return false;
  }
}

/** "Claude Code and Cursor", "Claude Code, Cursor and Windsurf". */
export function listNames(names: readonly string[]): string {
  return names.length <= 1 ? names.join('') : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}
