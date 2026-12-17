import { describe, expect, test } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { sections } from '../constants/navigation';

const repoRoot = resolve(import.meta.dir, '../../..');
const workflowPath = join(repoRoot, '.github/workflows/docs.yml');

const NON_GUIDE_WORKFLOW_PATHS = new Set([
  'docs/**',
  'package.json',
  '.github/workflows/docs.yml',
]);

function extractEventPaths(yamlText: string, eventName: 'push' | 'pull_request'): string[] {
  const lines = yamlText.split('\n');
  const results: string[] = [];
  let inOn = false;
  let inEvent = false;
  let inPaths = false;
  let pathsIndent = -1;

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const indent = rawLine.length - rawLine.trimStart().length;

    if (indent === 0) {
      inOn = trimmed === 'on:';
      inEvent = false;
      inPaths = false;
      continue;
    }
    if (!inOn) continue;

    if (indent === 2) {
      inEvent = trimmed === `${eventName}:`;
      inPaths = false;
      continue;
    }
    if (!inEvent) continue;

    if (indent === 4) {
      inPaths = trimmed === 'paths:';
      pathsIndent = indent;
      continue;
    }
    if (!inPaths) continue;

    if (indent <= pathsIndent) {
      inPaths = false;
      continue;
    }
    const item = trimmed.match(/^-\s+['"]?([^'"]+)['"]?$/);
    if (item) {
      results.push(item[1]);
    }
  }

  return results;
}

function mainSourcesFromNav(): string[] {
  const found = new Set<string>();
  for (const section of sections) {
    for (const page of section.pages) {
      if (page.hidden) continue;
      if (page.source.startsWith('@main/')) {
        found.add(page.source.slice('@main/'.length));
      }
    }
  }
  return [...found].sort();
}

describe('navigation.ts and docs.yml sync', () => {
  const workflowText = readFileSync(workflowPath, 'utf8');
  const navMainSources = mainSourcesFromNav();
  const pushPaths = extractEventPaths(workflowText, 'push');
  const pullRequestPaths = extractEventPaths(workflowText, 'pull_request');

  test('every @main/ source in navigation.ts exists on disk', () => {
    expect(navMainSources.length).toBeGreaterThan(0);
    const missing = navMainSources.filter(rel => !existsSync(join(repoRoot, rel)));
    expect(missing).toEqual([]);
  });

  test('every @main/ source in navigation.ts is listed in docs.yml push and pull_request paths', () => {
    expect(pushPaths.length).toBeGreaterThan(0);
    expect(pullRequestPaths.length).toBeGreaterThan(0);
    const pushSet = new Set(pushPaths);
    const prSet = new Set(pullRequestPaths);
    const missingFromPush = navMainSources.filter(rel => !pushSet.has(rel));
    const missingFromPr = navMainSources.filter(rel => !prSet.has(rel));
    expect({ missingFromPush, missingFromPr }).toEqual({
      missingFromPush: [],
      missingFromPr: [],
    });
  });

  test('docs.yml push and pull_request paths match each other and contain no stale guide entries', () => {
    expect([...pushPaths].sort()).toEqual([...pullRequestPaths].sort());
    const navSet = new Set(navMainSources);
    const stalePush = pushPaths.filter(p => !NON_GUIDE_WORKFLOW_PATHS.has(p) && !navSet.has(p));
    const stalePr = pullRequestPaths.filter(p => !NON_GUIDE_WORKFLOW_PATHS.has(p) && !navSet.has(p));
    expect({ stalePush, stalePr }).toEqual({ stalePush: [], stalePr: [] });
  });
});
