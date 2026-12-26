import { afterEach, expect, test } from 'bun:test';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { tool } from '../../tools/browser/paths.mjs';
import { Client } from './client.js';
import { activate, deactivate } from './extension.js';

const EXACT = tool(join(import.meta.dir, '../..'), 'exact', ['--locked', '-p', 'exact-cli', '--bin', 'exact']);
const GOOD = 'component App:\n  view:\n    text "Hello"\n';
const BAD = GOOD.replace('"Hello"', '`${missing}`');
const cleanups = [];
afterEach(async () => { for (const clean of cleanups.splice(0).reverse()) await clean(); });

function folder(files = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'exact-vscode-'));
  cleanups.push(() => rmSync(dir, { recursive: true }));
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  return dir;
}

/** A program that notes each of its runs in `runs` and dies. */
function dying(dir, name = 'exact') {
  const program = join(dir, name);
  writeFileSync(program, `#!/bin/sh\necho run >> "${join(dir, 'runs')}"\n`);
  chmodSync(program, 0o755);
  return program;
}
const runs = (dir) => existsSync(join(dir, 'runs')) ? readFileSync(join(dir, 'runs'), 'utf8').trim().split('\n').length : 0;

/** Values that `push` adds, each read once and in order. */
function channel() {
  const values = [], readers = [];
  return {
    push: (value) => readers.length ? readers.shift()(value) : values.push(value),
    next: () => values.length ? Promise.resolve(values.shift()) : new Promise((read) => readers.push(read)),
  };
}

/** The editor API the extension uses, over one open document. */
function editor(dir, text, { command = EXACT, trusted = true, hosts = [] } = {}) {
  const handlers = {}, providers = {}, shown = channel(), errors = channel();
  const uri = { toString: () => pathToFileURL(join(dir, 'app.contract')).href, scheme: 'file' };
  const document = { uri, languageId: 'contract', version: 1, getText: () => text };
  const settings = { command, hosts };
  const on = (name) => (handler) => { handlers[name] = handler; return { dispose() {} }; };
  const provider = (name) => (_, value) => { providers[name] = value; return { dispose() {} }; };
  const plain = (...names) => function (...values) { names.forEach((name, i) => { this[name] = values[i]; }); };
  const vscode = {
    window: {
      createOutputChannel: () => ({ append() {}, appendLine() {}, show() {}, dispose() {} }),
      showErrorMessage: async (message) => { errors.push(message); },
    },
    workspace: {
      isTrusted: trusted,
      workspaceFolders: [{ uri: { fsPath: dir } }],
      textDocuments: [document],
      getConfiguration: () => ({ get: (name) => settings[name] }),
      onDidOpenTextDocument: on('open'), onDidChangeTextDocument: on('change'), onDidCloseTextDocument: on('close'),
      onDidGrantWorkspaceTrust: on('trust'), onDidChangeConfiguration: on('settings'),
    },
    languages: {
      createDiagnosticCollection: () => ({ set: (_, list) => shown.push(list), clear() {}, dispose() {} }),
      registerHoverProvider: provider('hover'), registerDefinitionProvider: provider('definition'),
      registerReferenceProvider: provider('references'), registerRenameProvider: provider('rename'),
      registerDocumentFormattingEditProvider: provider('format'), registerDocumentSymbolProvider: provider('symbols'),
      registerCompletionItemProvider: provider('completion'), registerSignatureHelpProvider: provider('signature'),
      registerCodeActionsProvider: provider('fixes'),
    },
    Uri: { parse: (value) => value },
    Range: plain('startLine', 'startCharacter', 'endLine', 'endCharacter'),
    Diagnostic: plain('range', 'message', 'severity'),
    TextEdit: plain('range', 'newText'),
    CompletionItem: plain('label', 'kind'),
    CodeActionKind: { QuickFix: 'quickfix' },
  };
  activate({ subscriptions: [] }, vscode);
  cleanups.push(deactivate);
  return {
    handlers, providers, document, settings, shown, errors, vscode,
    type(next) {
      text = next;
      document.version += 1;
      handlers.change({ document });
    },
  };
}

test('a mistake is shown in the open file and goes away when it is fixed', async () => {
  const app = editor(folder({ 'app.contract': GOOD }), BAD);
  const [found] = await app.shown.next();
  expect(found.message).toContain('missing');
  expect([found.severity, found.range.startLine, found.source]).toEqual([0, 2, 'exact']);
  app.type(GOOD);
  expect(await app.shown.next()).toEqual([]);

  const items = await app.providers.completion.provideCompletionItems(app.document, { line: 2, character: 6 });
  expect(items.find((item) => item.label === 'text').insertText).toBe('text');
  app.type(GOOD.replace('text ', 'text    '));
  const [edit] = await app.providers.format.provideDocumentFormattingEdits(app.document);
  expect(edit.newText).toBe(GOOD);
});

test('the hosts setting adds the checks of a platform', async () => {
  const dir = folder({ 'app.contract': GOOD });
  const app = editor(dir, GOOD);
  expect(await app.shown.next()).toEqual([]);
  app.settings.hosts = ['web'];
  await app.handlers.settings({ affectsConfiguration: () => true });
  // The web check also needs the app.json that this folder does not have.
  expect(await app.shown.next()).toMatchObject([{ code: 'web.environment' }]);
});

test('an untrusted workspace starts no program', async () => {
  const dir = folder();
  const debug = join('target', 'debug');
  mkdirSync(join(dir, debug), { recursive: true });
  const app = editor(dir, GOOD, { command: dying(dir), trusted: false });
  app.type(BAD);
  await app.handlers.settings({ affectsConfiguration: () => true });
  expect(await app.providers.hover.provideHover(app.document, { line: 0, character: 0 })).toBeNull();
  expect(runs(dir)).toBe(0);
  // Trust starts the workspace's own program, so the count above can see one.
  app.settings.command = '';
  dying(dir, join(debug, 'exact'));
  app.vscode.workspace.isTrusted = true;
  app.handlers.trust();
  expect(await app.errors.next()).toContain('stopped too often');
  expect(runs(dir)).toBe(4);
});

test('one message says how to install exact when there is none', async () => {
  const app = editor(folder(), GOOD, { command: '/nowhere/exact' });
  expect(await app.errors.next()).toContain('Install exact');
});

test('a server that dies starts again with the open documents, at most three times', async () => {
  const dir = folder({ 'app.contract': GOOD });
  const uri = pathToFileURL(join(dir, 'app.contract')).href;
  const found = channel(), failed = channel();
  const events = { log() {}, diagnostics: found.push, missing: failed.push, failed: () => failed.push('failed') };
  const client = new Client(EXACT, { cwd: dir, hosts: [], events });
  client.start();
  client.open(uri, 1, BAD);
  const servers = new Set();
  for (let i = 0; i <= 3; i += 1) {
    expect((await found.next()).diagnostics).toHaveLength(1);
    servers.add(client.server.pid);
    client.server.kill('SIGKILL');
  }
  expect(await failed.next()).toBe('failed');
  expect(servers.size).toBe(4);
});

test('a keyword is not coloured inside an attribute or a field', () => {
  const { repository } = JSON.parse(readFileSync(join(import.meta.dir, 'contract.tmLanguage.json'), 'utf8'));
  const keyword = new RegExp(repository.keyword.match, 'g');
  expect('state first = item.state font-size=12px load-data'.match(keyword)).toEqual(['state']);
});
