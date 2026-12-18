import * as vscode from 'vscode';
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from 'vscode-languageclient/node';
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
}

export async function deactivate(): Promise<void> {
  await client?.stop();
}
