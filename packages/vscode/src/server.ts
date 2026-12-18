// Pure helpers (no `vscode` import), so they can be tested with plain Node.

/** The command that starts the language server. */
export function serverCommand(configuredPath: string | undefined, env: NodeJS.ProcessEnv): { command: string; args: string[] } {
  const command = (configuredPath && configuredPath.trim()) || env.CURATOR_BIN || 'curator';
  return { command, args: ['lsp'] };
}

/** Title of the notes view for a CodeLens target. */
export function whyTitle(file: string, symbol: string | undefined): string {
  const name = file.split(/[\\/]/).pop() ?? file;
  return symbol && symbol !== '(file)' ? `Curator notes: ${name} › ${symbol}` : `Curator notes: ${name}`;
}
