import * as vscode from 'vscode';
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from 'vscode-languageclient/node';
import { execFile } from 'node:child_process';
import { agentsIn, listNames, sharedAlready } from './ai';
import setupPrompt from '../../../docs/setup-prompt.md';
import { serverCommand, whyTitle } from './server';

let client: LanguageClient | undefined;

const SELECTOR = ['javascript', 'javascriptreact', 'typescript', 'typescriptreact'].map((language) => ({
  scheme: 'file',
  language,
}));

async function start(context: vscode.ExtensionContext): Promise<void> {
  const config = vscode.workspace.getConfiguration('curator');
  if (!config.get<boolean>('enable', true)) return;
  const folders = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.fsPath);
  // A binary inside node_modules is the project's code: only run it in a trusted workspace.
  const { command, args } = serverCommand(config.get<string>('path'), process.env, vscode.workspace.isTrusted ? folders : []);
  const cwd = folders[0];
  const serverOptions: ServerOptions = { command, args, options: { cwd } };
  const clientOptions: LanguageClientOptions = { documentSelector: SELECTOR };
  client = new LanguageClient('curator', 'Curator', serverOptions, clientOptions);
  try {
    await client.start();
  } catch (e) {
    client = undefined;
    vscode.window.showWarningMessage(
      `Curator: could not start \`${command} lsp\` (${e instanceof Error ? e.message : e}). Install it in the project ` +
        '(npm i -D codecurator) or on your machine (https://prasannakumarjl.github.io/codecurator/#install), or set "curator.path".',
    );
  }
  context.subscriptions.push({ dispose: () => void client?.stop() });
}

/** The `curator` binary for a workspace folder, as the language server uses it. */
function curatorFor(folder: string): string {
  const config = vscode.workspace.getConfiguration('curator');
  return serverCommand(config.get<string>('path'), process.env, vscode.workspace.isTrusted ? [folder] : []).command;
}

function runCurator(folder: string, args: string[]): Promise<string> {
  return new Promise((resolve, reject) =>
    execFile(curatorFor(folder), args, { cwd: folder, timeout: 120_000 }, (err, stdout, stderr) =>
      err ? reject(new Error(`${err.message}\n${stderr}`)) : resolve(stdout),
    ),
  );
}

let output: vscode.OutputChannel | undefined;

/** `curator ai setup --yes` in a workspace folder: rules, codebase map, summaries, MCP server, hooks. */
async function shareWithAgents(folder?: string): Promise<void> {
  folder ??= vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  if (!folder) return;
  output ??= vscode.window.createOutputChannel('Curator');
  try {
    const text = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: 'Curator: sharing context with AI agents…' },
      () => runCurator(folder!, ['ai', 'setup', '--yes']),
    );
    output.append(text);
    const pick = await vscode.window.showInformationMessage(
      'Curator: your AI agents now start with the project\'s rules, codebase map (CODEMAP.md), folder summaries and the curator MCP server.',
      'Show what changed',
    );
    if (pick) output.show();
  } catch (e) {
    vscode.window.showWarningMessage(
      `Curator: could not share context (${e instanceof Error ? e.message.split('\n')[0] : e}). Install the CLI (npm i -D codecurator) or set "curator.path".`,
    );
  }
}

/** When a folder has AI agents set up and they do not have Curator's context yet: offer it, once. */
async function offerAiShare(context: vscode.ExtensionContext): Promise<void> {
  for (const f of vscode.workspace.workspaceFolders ?? []) {
    const folder = f.uri.fsPath;
    const key = `curator.aiOffer:${folder}`;
    if (context.workspaceState.get(key) === 'never') continue;
    const agents = agentsIn(folder);
    if (agents.length === 0) continue;
    const status = await runCurator(folder, ['ai', 'status', '--json']).catch(() => '');
    if (status && sharedAlready(status)) continue;
    const pick = await vscode.window.showInformationMessage(
      `Curator found ${listNames(agents)} in ${f.name}. Share Curator's context with them (rules, codebase map, folder summaries, MCP server, after-edit hook) so they have it from the start?`,
      'Share',
      'Not now',
      "Don't ask for this project",
    );
    if (pick === 'Share') await shareWithAgents(folder);
    if (pick === "Don't ask for this project") await context.workspaceState.update(key, 'never');
    return;
  }
}

/** The prompt that has any coding agent install and set up Curator (docs/setup-prompt.md). */
async function copySetupPrompt(): Promise<void> {
  await vscode.env.clipboard.writeText(setupPrompt);
  vscode.window.showInformationMessage(
    'Curator: setup prompt copied. Paste it into Claude Code, Cursor, Copilot or any coding agent: it installs Curator, writes the config and shares its context with your agents.',
  );
}

/** First install: what Curator does and where to start. */
async function welcome(context: vscode.ExtensionContext): Promise<void> {
  if (context.globalState.get('curator.welcomed')) return;
  await context.globalState.update('curator.welcomed', true);
  const pick = await vscode.window.showInformationMessage(
    'Curator is installed. It organises every file into one standard layout, removes unused code safely, keeps TODOs and history next to the code, and gives AI agents a map of your project.',
    'Get started',
    'Share with AI agents',
    'Copy setup prompt',
  );
  if (pick === 'Copy setup prompt') {
    await copySetupPrompt();
  } else if (pick === 'Get started') {
    await vscode.commands.executeCommand('workbench.action.openWalkthrough', 'codecurator.curator#curator.start', false);
  } else if (pick === 'Share with AI agents') {
    await shareWithAgents();
  }
}

async function showWhy(uri: string, symbol?: string): Promise<void> {
  if (!client) return;
  const text = await client.sendRequest<string>('curator/why', { uri, symbol });
  const doc = await vscode.workspace.openTextDocument({ language: 'markdown', content: `# ${whyTitle(vscode.Uri.parse(uri).fsPath, symbol)}\n\n${text}\n` });
  await vscode.window.showTextDocument(doc, { preview: true, viewColumn: vscode.ViewColumn.Beside });
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  context.subscriptions.push(
    vscode.commands.registerCommand('curator.why', async (uri?: string, symbol?: string) => {
      const target = uri ?? vscode.window.activeTextEditor?.document.uri.toString();
      if (target) await showWhy(target, symbol);
    }),
    vscode.commands.registerCommand('curator.organise', async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;
      const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
        'vscode.executeCodeActionProvider',
        editor.document.uri,
        new vscode.Range(0, 0, 0, 0),
        'source.fixAll.curator',
      );
      const action = actions?.find((a) => a.kind?.value === 'source.fixAll.curator');
      if (action?.edit) {
        await vscode.workspace.applyEdit(action.edit);
      } else {
        vscode.window.setStatusBarMessage('Curator: already in order', 3000);
      }
    }),
    vscode.commands.registerCommand('curator.shareWithAgents', () => shareWithAgents()),
    vscode.commands.registerCommand('curator.copySetupPrompt', () => copySetupPrompt()),
    vscode.commands.registerCommand('curator.welcome', () =>
      vscode.commands.executeCommand('workbench.action.openWalkthrough', 'codecurator.curator#curator.start', false),
    ),
    vscode.commands.registerCommand('curator.restart', async () => {
      await client?.stop();
      client = undefined;
      await start(context);
    }),
    vscode.workspace.onDidChangeConfiguration(async (e) => {
      if (e.affectsConfiguration('curator')) {
        await client?.stop();
        client = undefined;
        await start(context);
      }
    }),
  );
  await start(context);
  // Not awaited: notifications must not hold up activation.
  void welcome(context).then(() => offerAiShare(context));
}

export async function deactivate(): Promise<void> {
  await client?.stop();
}
