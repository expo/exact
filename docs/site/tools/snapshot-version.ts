import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import type { NavPage, NavSection, NavTab } from '../constants/navigation.ts';
import type { ArchivedVersion } from '../constants/versions.ts';
import { proseLines } from '../markdown-fences.ts';
import { routeName } from './headings.ts';

const EXCLUDED_TOP_LEVEL = new Set(['diary.md', 'issues.md']);
const EXCLUDED_SITE_SOURCES = new Set(['site/pages/agents.md']);
const MAIN_PREFIX = '@main/';
const SITE_PREFIX = 'site/';
const SITE_FIXTURES_PREFIX = 'site/fixtures/';
const VERSION_ID = /^[a-z][a-z0-9-]*$/;

function toPosixPath(filePath: string): string {
  return sep === '/' ? filePath : filePath.split(sep).join('/');
}

function isWithinDir(root: string, candidate: string): boolean {
  const rel = relative(root, candidate);
  return rel !== '' && !rel.startsWith('..') && !isAbsolute(rel);
}

function isRegularFile(filePath: string): boolean {
  try {
    return statSync(filePath).isFile();
  } catch {
    return false;
  }
}

function copyFileWithDirs(src: string, dst: string) {
  mkdirSync(dirname(dst), { recursive: true });
  copyFileSync(src, dst);
}

function isArchivedPage(page: NavPage): boolean {
  if (page.landing || page.hidden) return false;
  if (page.source.startsWith(SITE_FIXTURES_PREFIX)) return false;
  if (EXCLUDED_SITE_SOURCES.has(page.source)) return false;
  return true;
}

export function localMarkdownImages(markdown: string): string[] {
  const lines = markdown.split(/\r?\n/);
  const prose = proseLines(lines).indices.map(i => lines[i]).join('\n');
  const images = new Set<string>();
  for (const block of prose.split(/\n{2,}/)) {
    const clean = block.replace(/(`+)[\s\S]*?\1/g, '');
    for (const match of clean.matchAll(/!\[[^\[\]]*\]\((?:<([^>]+)>|([^)\s]+))(?:\s+(?:"[^"]*"|'[^']*'))?\)/g)) {
      const rawHref = (match[1] ?? match[2] ?? '').trim();
      if (!rawHref || /^[a-z][a-z0-9+.-]*:/i.test(rawHref) || rawHref.startsWith('//') || rawHref.startsWith('/')) continue;
      const [hrefPath] = rawHref.split(/[?#]/);
      if (hrefPath) images.add(hrefPath);
    }
  }
  return [...images];
}

export type SnapshotOptions = {
  id: string;
  label?: string;
  force?: boolean;
  fromGit?: boolean;
  fromRef?: string;
  nextVersion?: string;
  repoDir?: string;
  docsDir?: string;
  siteDir?: string;
  sections?: NavSection[];
  headTitles?: Record<string, string>;
  tabs?: { id: NavTab; title: string; icon: string }[];
  existingVersions?: ArchivedVersion[];
};

export function versionIdProblems(ids: readonly string[]): string[] {
  const problems: string[] = [];
  const idOfPrefix = new Map<string, string>();
  for (const id of ids) {
    if (!VERSION_ID.test(id)) {
      problems.push(`Invalid version id "${id}": start with a lowercase letter, then use lowercase letters, digits, and hyphens.`);
      continue;
    }
    const prefix = routeName(id);
    const taken = idOfPrefix.get(prefix);
    if (taken === undefined) idOfPrefix.set(prefix, id);
    else problems.push(`Version ids "${taken}" and "${id}" both prefix their routes with "${prefix}", so their pages would collide.`);
  }
  return problems;
}

export function defaultVersionLabel(id: string): string {
  const match = /^([a-z]+)(\d+(?:\.\d+)*)$/i.exec(id);
  if (match) return `${match[1][0].toUpperCase()}${match[1].slice(1)} ${match[2]}`;
  return id;
}

export function reservedVersionIds(navSections: NavSection[]): Set<string> {
  const reserved = new Set<string>(['latest', 'versions', 'site', 'assets']);
  for (const section of navSections) {
    for (const page of section.pages) {
      if (!page.path.startsWith('/docs/')) continue;
      const segment = page.path.slice('/docs/'.length).split('/')[0];
      if (segment) reserved.add(segment);
    }
  }
  return reserved;
}

export function stripArchivedNavigation(
  navSections: NavSection[],
  navHeadTitles: Record<string, string>,
  navTabs: { id: NavTab; title: string; icon: string }[],
) {
  const archivedSections: NavSection[] = navSections
    .map(section => ({
      ...section,
      pages: section.pages.filter(isArchivedPage),
    }))
    .filter(section => section.pages.length > 0);
  const keptPages = archivedSections.flatMap(section => section.pages);
  const archivedHeadTitles: Record<string, string> = {};
  for (const [path, title] of Object.entries(navHeadTitles)) {
    if (keptPages.some(page => path === page.path || (page.split && path.startsWith(`${page.path}/`)))) {
      archivedHeadTitles[path] = title;
    }
  }
  const usedTabs = new Set(archivedSections.map(section => section.tab));
  const archivedTabs = navTabs.filter(tab => usedTabs.has(tab.id));
  return { sections: archivedSections, headTitles: archivedHeadTitles, tabs: archivedTabs };
}

export function formatArchivedNavigation(
  navSections: NavSection[],
  navHeadTitles: Record<string, string>,
  navTabs: { id: NavTab; title: string; icon: string }[],
): string {
  return [
    '// Generated by docs/site/tools/snapshot-version.ts. Do not edit.',
    "import type { NavSection, NavTab } from '../../site/constants/navigation.ts';",
    '',
    `export const tabs: { id: NavTab; title: string; icon: string }[] = ${JSON.stringify(navTabs, null, 2)};`,
    '',
    `export const headTitles: Record<string, string> = ${JSON.stringify(navHeadTitles, null, 2)};`,
    '',
    `export const sections: NavSection[] = ${JSON.stringify(navSections, null, 2)};`,
    '',
  ].join('\n');
}

export function updateVersionsRegistrySource(
  source: string,
  versions: ArchivedVersion[],
  nextCurrentVersion?: string,
): string {
  const rendered = versions.length
    ? `[\n${versions.map(v => `  { id: ${JSON.stringify(v.id)}, label: ${JSON.stringify(v.label)}, archived: true, commit: ${JSON.stringify(v.commit)} },`).join('\n')}\n]`
    : '[]';
  const pattern = /export const archivedVersions: ArchivedVersion\[\] = \[[\s\S]*?\];/;
  if (!pattern.test(source)) {
    throw new Error('constants/versions.ts does not contain `export const archivedVersions: ArchivedVersion[] = [...];`');
  }
  let updated = source.replace(pattern, `export const archivedVersions: ArchivedVersion[] = ${rendered};`);
  if (nextCurrentVersion !== undefined) {
    const currentPattern = /export const CURRENT_DOCS_VERSION = ['"][^'"]+['"];/;
    if (!currentPattern.test(updated)) {
      throw new Error('constants/versions.ts does not contain `export const CURRENT_DOCS_VERSION = ...;`');
    }
    updated = updated.replace(currentPattern, `export const CURRENT_DOCS_VERSION = ${JSON.stringify(nextCurrentVersion)};`);
  }
  return updated;
}

function packageNameAtRef(repoDir: string, ref: string): string | null {
  const res = spawnSync('git', ['show', `${ref}:package.json`], { cwd: repoDir, encoding: 'utf8' });
  if (res.status !== 0) return null;
  try {
    const parsed = JSON.parse(res.stdout) as { name?: unknown };
    return typeof parsed.name === 'string' ? parsed.name : null;
  } catch {
    return null;
  }
}

export function findLastCommitForVersion(repoDir: string, id: string): string {
  if (packageNameAtRef(repoDir, 'HEAD') === id) {
    return execFileSync('git', ['rev-parse', 'HEAD'], { cwd: repoDir, encoding: 'utf8' }).trim();
  }
  const commits = execFileSync('git', ['log', '--format=%H', '--', 'package.json'], { cwd: repoDir, encoding: 'utf8' })
    .split('\n')
    .map(line => line.trim())
    .filter(Boolean);
  for (const commit of commits) {
    const name = packageNameAtRef(repoDir, commit);
    if (name === id) return commit;
    const parents = execFileSync('git', ['rev-list', '--parents', '-n', '1', commit], { cwd: repoDir, encoding: 'utf8' })
      .trim()
      .split(/\s+/)
      .slice(1);
    for (const parent of parents) {
      if (packageNameAtRef(repoDir, parent) === id) return parent;
    }
  }
  throw new Error(`Could not find a git commit whose root package.json "name" was "${id}". Pass --from-ref <ref> explicitly.`);
}

function gitObjectTypeAtRef(repoDir: string, ref: string, relPath: string): string | null {
  const res = spawnSync('git', ['cat-file', '-t', `${ref}:${relPath}`], { cwd: repoDir, encoding: 'utf8' });
  if (res.status !== 0) return null;
  return res.stdout.trim();
}

function extractPathsFromRef(repoDir: string, ref: string, stageDir: string, paths: string[]) {
  if (paths.length === 0) return;
  const archive = spawnSync('git', ['archive', '--format=tar', ref, '--', ...paths], { cwd: repoDir, maxBuffer: 128 * 1024 * 1024 });
  if (archive.status !== 0) {
    throw new Error(`git archive failed for ${ref}: ${archive.stderr.toString()}`);
  }
  const untar = spawnSync('tar', ['-xf', '-', '-C', stageDir], { input: archive.stdout });
  if (untar.status !== 0) {
    throw new Error(`tar extract failed for ${ref}: ${untar.stderr.toString()}`);
  }
}

function extractDocsFromRef(repoDir: string, ref: string, stageDir: string, requireNavigation: boolean) {
  const topEntries = execFileSync('git', ['ls-tree', '--name-only', ref, 'docs/'], { cwd: repoDir, encoding: 'utf8' })
    .split('\n')
    .map(line => line.trim())
    .filter(Boolean);
  const paths: string[] = [];
  for (const entry of topEntries) {
    const base = entry.slice('docs/'.length);
    if (entry.endsWith('.md') && !EXCLUDED_TOP_LEVEL.has(base)) paths.push(entry);
  }
  const optional = ['docs/recipes', 'docs/site/prompts', 'docs/site/constants/navigation.ts'];
  for (const rel of optional) {
    if (gitObjectTypeAtRef(repoDir, ref, rel) !== null) paths.push(rel);
  }
  if (requireNavigation && !paths.includes('docs/site/constants/navigation.ts')) {
    throw new Error(`Commit ${ref} has no docs/site/constants/navigation.ts.`);
  }
  extractPathsFromRef(repoDir, ref, stageDir, paths);
}

export async function snapshotVersion(options: SnapshotOptions) {
  const id = options.id.trim();
  const label = options.label?.trim() || defaultVersionLabel(id);
  const siteDir = options.siteDir ?? resolve(import.meta.dir, '..');
  const docsDir = options.docsDir ?? resolve(siteDir, '..');
  const repoDir = options.repoDir ?? resolve(docsDir, '..');

  const nextCurrent = options.nextVersion?.trim();
  if (!VERSION_ID.test(id)) {
    throw new Error(`Invalid version id "${id}": start with a lowercase letter, then use lowercase letters, digits, and hyphens.`);
  }
  if (nextCurrent !== undefined && !VERSION_ID.test(nextCurrent)) {
    throw new Error(`Invalid --next version "${options.nextVersion}": start with a lowercase letter, then use lowercase letters, digits, and hyphens.`);
  }
  if (nextCurrent === id) {
    throw new Error(`--next "${nextCurrent}" is the version being archived: pass the version that replaces it.`);
  }
  if (options.fromGit && options.fromRef) {
    throw new Error('Pass either --from-git or --from-ref <ref>, not both.');
  }

  let resolvedRef: string | undefined;
  let stageDir: string | undefined;
  try {
    let sourceRepoDir = repoDir;
    let sourceDocsDir = docsDir;
    let sourceSiteDir = siteDir;
    const needsNavFromDisk = !options.sections || !options.headTitles || !options.tabs;
    if (options.fromGit || options.fromRef) {
      resolvedRef = options.fromRef
        ? execFileSync('git', ['rev-parse', '--verify', `${options.fromRef}^{commit}`], { cwd: repoDir, encoding: 'utf8' }).trim()
        : findLastCommitForVersion(repoDir, id);
      stageDir = mkdtempSync(join(tmpdir(), 'exact-snapshot-ref-'));
      extractDocsFromRef(repoDir, resolvedRef, stageDir, needsNavFromDisk);
      sourceRepoDir = stageDir;
      sourceDocsDir = join(stageDir, 'docs');
      sourceSiteDir = join(stageDir, 'docs/site');
    }
    const commit = resolvedRef ?? execFileSync('git', ['rev-parse', 'HEAD'], { cwd: repoDir, encoding: 'utf8' }).trim();

    const versionsFile = join(siteDir, 'constants/versions.ts');
    const currentVersions = options.existingVersions ?? (
      (await import(`${versionsFile}?versions=${Date.now()}-${Math.random()}`)) as { archivedVersions: ArchivedVersion[] }
    ).archivedVersions;
    const keptVersions = currentVersions.filter(v => v.id !== id);
    const idProblems = versionIdProblems([...keptVersions.map(v => v.id), id]);
    if (idProblems.length) throw new Error(idProblems.join('\n'));
    if (nextCurrent !== undefined && keptVersions.some(v => v.id === nextCurrent)) {
      throw new Error(`--next "${nextCurrent}" is already archived: pass the version that replaces "${id}".`);
    }

    let navSections = options.sections;
    let navHeadTitles = options.headTitles;
    let navTabs = options.tabs;
    if (!navSections || !navHeadTitles || !navTabs) {
      const navFile = join(sourceSiteDir, 'constants/navigation.ts');
      const loaded = await import(`${navFile}?snapshot=${Date.now()}-${Math.random()}`) as {
        sections: NavSection[];
        headTitles: Record<string, string>;
        tabs: { id: NavTab; title: string; icon: string }[];
      };
      navSections = navSections ?? loaded.sections;
      navHeadTitles = navHeadTitles ?? loaded.headTitles;
      navTabs = navTabs ?? loaded.tabs;
    }

    const reserved = reservedVersionIds(navSections);
    if (reserved.has(id)) {
      throw new Error(`Version id "${id}" collides with a reserved /docs/ segment.`);
    }

    const targetDir = join(docsDir, 'versions', id);
    if (existsSync(targetDir) && !options.force) {
      throw new Error(`${targetDir} already exists. Pass --force to overwrite it.`);
    }

    const stripped = stripArchivedNavigation(navSections, navHeadTitles, navTabs);
    const repoDocSet = new Set<string>();
    const sitePageSet = new Set<string>();
    for (const section of stripped.sections) {
      for (const page of section.pages) {
        if (page.source.startsWith(MAIN_PREFIX)) {
          const rawRepoPath = page.source.slice(MAIN_PREFIX.length);
          const resolvedSrc = resolve(sourceRepoDir, rawRepoPath);
          if (!rawRepoPath || !isWithinDir(sourceRepoDir, resolvedSrc)) {
            throw new Error(`Invalid referenced source "${page.source}": path escapes repository root.`);
          }
          repoDocSet.add(toPosixPath(relative(sourceRepoDir, resolvedSrc)));
        } else if (page.source.startsWith(SITE_PREFIX)) {
          const rawSiteRel = page.source.slice(SITE_PREFIX.length);
          const resolvedSrc = resolve(sourceSiteDir, rawSiteRel);
          if (!rawSiteRel || !isWithinDir(sourceSiteDir, resolvedSrc)) {
            throw new Error(`Invalid referenced source "${page.source}": path escapes docs/site.`);
          }
          sitePageSet.add(toPosixPath(relative(sourceSiteDir, resolvedSrc)));
        }
      }
    }
    const repoDocsToCopy = [...repoDocSet].sort((a, b) => a.localeCompare(b));
    const sitePagesToCopy = [...sitePageSet].sort((a, b) => a.localeCompare(b));

    if (resolvedRef) {
      const refDocPaths: string[] = [];
      for (const repoPath of repoDocsToCopy) {
        if (gitObjectTypeAtRef(repoDir, resolvedRef, repoPath) !== 'blob') {
          throw new Error(`Missing referenced source "${MAIN_PREFIX}${repoPath}" (${repoPath}) at commit ${resolvedRef}.`);
        }
        refDocPaths.push(repoPath);
      }
      for (const siteRel of sitePagesToCopy) {
        const gitPath = `docs/site/${siteRel}`;
        if (gitObjectTypeAtRef(repoDir, resolvedRef, gitPath) !== 'blob') {
          throw new Error(`Missing referenced source "${SITE_PREFIX}${siteRel}" (${gitPath}) at commit ${resolvedRef}.`);
        }
        refDocPaths.push(gitPath);
      }
      extractPathsFromRef(repoDir, resolvedRef, stageDir!, refDocPaths);

      const refImagePaths = new Set<string>();
      for (const repoPath of repoDocsToCopy) {
        const markdown = readFileSync(join(sourceRepoDir, repoPath), 'utf8');
        for (const imgHref of localMarkdownImages(markdown)) {
          const imgAbs = resolve(sourceRepoDir, dirname(repoPath), imgHref);
          if (!isWithinDir(sourceRepoDir, imgAbs)) continue;
          const gitImgPath = toPosixPath(relative(sourceRepoDir, imgAbs));
          if (gitObjectTypeAtRef(repoDir, resolvedRef, gitImgPath) === 'blob') {
            refImagePaths.add(gitImgPath);
          }
        }
      }
      for (const siteRel of sitePagesToCopy) {
        const markdown = readFileSync(join(sourceSiteDir, siteRel), 'utf8');
        for (const imgHref of localMarkdownImages(markdown)) {
          const imgAbs = resolve(sourceSiteDir, dirname(siteRel), imgHref);
          if (!isWithinDir(sourceDocsDir, imgAbs) || !isWithinDir(sourceRepoDir, imgAbs)) continue;
          const gitImgPath = toPosixPath(relative(sourceRepoDir, imgAbs));
          if (gitObjectTypeAtRef(repoDir, resolvedRef, gitImgPath) === 'blob') {
            refImagePaths.add(gitImgPath);
          }
        }
      }
      extractPathsFromRef(repoDir, resolvedRef, stageDir!, [...refImagePaths]);
    } else {
      for (const repoPath of repoDocsToCopy) {
        const srcFile = resolve(sourceRepoDir, repoPath);
        if (!isRegularFile(srcFile)) {
          throw new Error(`Missing referenced source "${MAIN_PREFIX}${repoPath}" at ${srcFile}.`);
        }
      }
      for (const siteRel of sitePagesToCopy) {
        const srcFile = resolve(sourceSiteDir, siteRel);
        if (!isRegularFile(srcFile)) {
          throw new Error(`Missing referenced source "${SITE_PREFIX}${siteRel}" at ${srcFile}.`);
        }
      }
    }

    if (existsSync(targetDir)) {
      rmSync(targetDir, { recursive: true, force: true });
    }
    mkdirSync(targetDir, { recursive: true });

    const copiedTopLevel: string[] = [];
    if (existsSync(sourceDocsDir)) {
      for (const entry of readdirSync(sourceDocsDir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
        if (!entry.isFile() || !entry.name.endsWith('.md') || EXCLUDED_TOP_LEVEL.has(entry.name)) continue;
        copyFileSync(join(sourceDocsDir, entry.name), join(targetDir, entry.name));
        copiedTopLevel.push(entry.name);
      }
    }

    const recipesSrc = join(sourceDocsDir, 'recipes');
    const recipesDst = join(targetDir, 'recipes');
    const copiedRecipes: string[] = [];
    if (existsSync(recipesSrc)) {
      mkdirSync(recipesDst, { recursive: true });
      for (const entry of readdirSync(recipesSrc, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
        if (!entry.isFile() || !entry.name.endsWith('.md')) continue;
        copyFileSync(join(recipesSrc, entry.name), join(recipesDst, entry.name));
        copiedRecipes.push(entry.name);
      }
    }

    const promptsSrc = join(sourceSiteDir, 'prompts');
    const promptsDst = join(targetDir, 'prompts');
    let copiedPrompts = false;
    if (existsSync(promptsSrc)) {
      cpSync(promptsSrc, promptsDst, { recursive: true });
      copiedPrompts = true;
    }

    const copiedRepoDocs: string[] = [];
    for (const repoPath of repoDocsToCopy) {
      const srcFile = resolve(sourceRepoDir, repoPath);
      copyFileWithDirs(srcFile, join(targetDir, '@main', repoPath));
      copiedRepoDocs.push(repoPath);
      const markdown = readFileSync(srcFile, 'utf8');
      for (const imgHref of localMarkdownImages(markdown)) {
        const imgSrc = resolve(sourceRepoDir, dirname(repoPath), imgHref);
        if (!isWithinDir(sourceRepoDir, imgSrc) || !isRegularFile(imgSrc)) continue;
        const imgRel = toPosixPath(relative(sourceRepoDir, imgSrc));
        copyFileWithDirs(imgSrc, join(targetDir, '@main', imgRel));
      }
    }

    const copiedSitePages: string[] = [];
    for (const siteRel of sitePagesToCopy) {
      const srcFile = resolve(sourceSiteDir, siteRel);
      copyFileWithDirs(srcFile, join(targetDir, 'site', siteRel));
      copiedSitePages.push(siteRel);
      const markdown = readFileSync(srcFile, 'utf8');
      for (const imgHref of localMarkdownImages(markdown)) {
        const imgSrc = resolve(sourceSiteDir, dirname(siteRel), imgHref);
        if (!isWithinDir(sourceDocsDir, imgSrc) || !isWithinDir(sourceRepoDir, imgSrc) || !isRegularFile(imgSrc)) continue;
        const imgRelToDocs = toPosixPath(relative(sourceDocsDir, imgSrc));
        copyFileWithDirs(imgSrc, join(targetDir, imgRelToDocs));
      }
    }

    writeFileSync(
      join(targetDir, 'navigation.ts'),
      formatArchivedNavigation(stripped.sections, stripped.headTitles, stripped.tabs),
    );

    const nextVersions: ArchivedVersion[] = [...keptVersions, { id, label, archived: true, commit }];
    const updatedRegistry = updateVersionsRegistrySource(readFileSync(versionsFile, 'utf8'), nextVersions, nextCurrent);
    writeFileSync(versionsFile, updatedRegistry);

    return {
      id,
      label,
      ref: resolvedRef,
      commit,
      nextVersion: nextCurrent,
      targetDir,
      copiedTopLevel,
      copiedRecipes,
      copiedPrompts,
      copiedRepoDocs,
      copiedSitePages,
      versionsFile,
    };
  } finally {
    if (stageDir) rmSync(stageDir, { recursive: true, force: true });
  }
}

function parseArgs(argv: string[]) {
  let id = '';
  let label: string | undefined;
  let force = false;
  let fromGit = false;
  let fromRef: string | undefined;
  let nextVersion: string | undefined;
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--force') {
      force = true;
    } else if (arg === '--from-git') {
      fromGit = true;
    } else if (arg === '--from-ref') {
      fromRef = argv[++i];
      if (!fromRef) throw new Error('--from-ref requires a git ref');
    } else if (arg.startsWith('--from-ref=')) {
      fromRef = arg.slice('--from-ref='.length);
    } else if (arg === '--next') {
      nextVersion = argv[++i];
      if (!nextVersion) throw new Error('--next requires a version id');
    } else if (arg.startsWith('--next=')) {
      nextVersion = arg.slice('--next='.length);
    } else if (arg === '--label') {
      label = argv[++i];
      if (!label) throw new Error('--label requires a value');
    } else if (arg.startsWith('--label=')) {
      label = arg.slice('--label='.length);
    } else if (arg.startsWith('-')) {
      throw new Error(`Unknown flag: ${arg}`);
    } else if (!id) {
      id = arg;
    } else {
      throw new Error(`Unexpected argument: ${arg}`);
    }
  }
  if (!id) {
    throw new Error('Usage: bun run snapshot-version <id> [--label "Exact 2"] [--from-git | --from-ref <ref>] [--next <newVersion>] [--force]');
  }
  return { id, label, force, fromGit, fromRef, nextVersion };
}

if (import.meta.main) {
  try {
    const args = parseArgs(process.argv.slice(2));
    const result = await snapshotVersion(args);
    console.log(`Snapshotted ${result.copiedRepoDocs.length} repo guides, ${result.copiedSitePages.length} site pages, ${result.copiedTopLevel.length} top-level docs, and ${result.copiedRecipes.length} recipes${result.ref ? ` from ${result.ref.slice(0, 10)}` : ''} into ${result.targetDir}; its links to other repository files open at ${result.commit.slice(0, 10)}`);
    console.log(`Registered ${result.id} (${result.label}) in ${result.versionsFile}${result.nextVersion ? ` and set CURRENT_DOCS_VERSION = "${result.nextVersion}"` : ''}`);
    console.log('');
    console.log('Cutover reminders:');
    console.log('1. Run `bun run build` in docs/site and commit the updated routes block in app.contract.');
    console.log(`2. Add "!https://exact.expo.dev/docs/${result.id}/**" to Algolia Crawler exclusions.`);
    console.log('3. Pause or reset exact-docs-watcher before updating the Latest docs and constants/navigation.ts.');
    console.log('4. Follow the full checklist in docs/site/CUTOVER.md.');
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  }
}
