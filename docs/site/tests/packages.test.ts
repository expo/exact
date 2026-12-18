import { expect, test } from 'bun:test';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { marked } from 'marked';

const repoRoot = resolve(import.meta.dir, '../../..');
const declarationsDir = join(repoRoot, 'modules/registry/declarations');
const packagesGuide = join(repoRoot, 'modules/PACKAGES.md');

type Declaration = { name: string; operations: { name: string }[] };

function declaredOperations(): Record<string, string[]> {
  const declared: Record<string, string[]> = {};
  for (const file of readdirSync(declarationsDir).filter(name => name.endsWith('.json'))) {
    const { name, operations } = JSON.parse(readFileSync(join(declarationsDir, file), 'utf8')) as Declaration;
    declared[name] = operations.map(operation => operation.name).sort();
  }
  return declared;
}

function documentedOperations(markdown: string): Record<string, string[]> {
  const documented: Record<string, string[]> = {};
  const unquote = (text: string) => text.replaceAll('`', '');
  let inPackages = false;
  let operations: string[] | undefined;
  for (const token of marked.lexer(markdown)) {
    if (token.type === 'heading' && token.depth <= 2) {
      inPackages = token.depth === 2 && token.text === 'Packages';
      operations = undefined;
    } else if (inPackages && token.type === 'heading' && token.depth === 3) {
      operations = documented[unquote(token.text)] = [];
    } else if (operations && token.type === 'table' && unquote(token.header[0].text) === 'Operation') {
      operations.push(...token.rows.map(row => unquote(row[0].text)));
    }
  }
  for (const operations of Object.values(documented)) operations.sort();
  return documented;
}

test('modules/PACKAGES.md documents each declared @exact/* package and every operation it declares', () => {
  const declared = declaredOperations();
  expect(Object.keys(declared).length).toBeGreaterThan(0);
  expect(documentedOperations(readFileSync(packagesGuide, 'utf8'))).toEqual(declared);
});
