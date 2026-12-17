# Exact Docs Major-Version Cutover Playbook

Follow this checklist whenever `expo/exact` `main` bumps the major package name in root `package.json` (for example `"exact3"` to `"exact4"`), or when `docs/site/tools/gen.ts` reports a mismatch between root `package.json` `"name"` and `CURRENT_DOCS_VERSION`.

Read [`docs/site/AGENTS.md`](AGENTS.md) and [`rules/RULES.md`](../../rules/RULES.md) before editing.

## 1. Branch and single-branch `main` rule

1. Read root `package.json` `"name"` as `<new>` and `CURRENT_DOCS_VERSION` in `docs/site/constants/versions.ts` as `<old>`. Confirm `<old> !== <new>` and `docs/versions/<old>/` does not exist yet.
2. Keep docs content, `docs/site/`, and `.github/workflows/docs.yml` deploying from `main`. Never keep a long-lived `docs/<new>` publishing branch once `<new>`'s compiler can build `docs/site/`. If a temporary bring-up branch is used while porting the site, delete it as soon as the first `main` deploy succeeds.

## 2. Archive the outgoing version (`snapshot-version`)

Run the snapshot tool from the repository root:

```bash
bun run --cwd docs/site snapshot-version <old> --from-git --next <new>
```

- `--from-git` finds the last commit whose root `package.json` `"name"` matched `<old>` (or pass `--from-ref <ref>` explicitly), copies top-level `docs/*.md` (excluding `diary.md` and `issues.md`), `docs/recipes/`, `docs/site/prompts/` (when present), and a stripped, frozen `navigation.ts` into `docs/versions/<old>/`, registers `<old>` in `docs/site/constants/versions.ts` with that commit SHA (so archived links to repository files outside the snapshot open on GitHub at that commit), and updates `CURRENT_DOCS_VERSION` to `<new>`.
- If running before overwriting top-level docs and root `package.json`, run `bun run --cwd docs/site snapshot-version <old> --label "<Label>"` and pass `--next <new>` in the cutover commit that bumps `package.json`.
- `tools/gen.ts` fails whenever root `package.json` `"name"` differs from `CURRENT_DOCS_VERSION`, even if `<old>` is already archived. Always pass `--next <new>` (or update `CURRENT_DOCS_VERSION` once top-level `docs/` holds `<new>`).
- Keep `docs/versions/<old>/recipes/` and `docs/versions/<old>/prompts/` intact because archived pages depend on them. Remove unreferenced top-level `docs/site/prompts/` only if `<new>` no longer ships those recipes.
- Version IDs must start with a lowercase letter and use only lowercase letters, digits, and hyphens (`/^[a-z][a-z0-9-]*$/`). Reserved prefixes (`latest`, `versions`, `site`, `assets`, and any top-level `/docs/<segment>` used by Latest) are rejected, and two IDs that normalize to the same route prefix (such as `exact3` and `exact-3`) are refused.
- There is no manual feature flag: the version switcher renders whenever `archivedVersions` in `docs/site/constants/versions.ts` is non-empty.

## 3. Brand naming

Call the framework **Exact** (never `"Exact 4"` or another versioned name) in `<title>`, Open Graph and Twitter share tags, JSON-LD, `<meta name="description">`, `/llms.txt`, and general docs copy. Use version numbers only in the version switcher, the archived page banner, and `/docs/migrate`.

## 4. Preserve SEO, AEO, GEO, and Core Web Vitals invariants

When updating or porting `docs/site/` to a new major compiler, keep every static delivery and discovery invariant intact:

- **Zero render-blocking stylesheets:** inline `tokens.css` before `assets/site.css` inside `<head>` with no external `<link rel="stylesheet">` tags.
- **Fonts without layout shift:** emit content-hashed `.woff2` files with `font-display: optional`, `<link rel="preload" as="font" type="font/woff2" crossorigin>`, and `Cache-Control: public, max-age=31536000, immutable` in `_headers`.
- **Minimal client JavaScript:** static `render=build` routes ship zero framework runtime JavaScript beyond the deferred `site.js`, `analytics.js`, and content-hashed `webmcp-<hash>.js` scripts. Keep static `mc.registerTool` literals in `webmcp-<hash>.js` and the inline `<head>` prepaint script that wires `window.exact.webmcpReady` into `document.modelContext.waitForToolsUntil`.
- **Search and agent discovery:** preserve JSON-LD `@graph` (`TechArticle`, `BreadcrumbList`, `WebSite`, `Organization`), `robots.txt` `Content-Signal` directives, Latest-only `/llms.txt` (with a single footnote linking to archived `/docs/<old>/llms.txt`), Latest-only `/sitemap.xml` and `/sitemap.md`, archived `/docs/<old>/llms.txt` plus `<meta name="robots" content="noindex, follow">` and wildcard `X-Robots-Tag: noindex` for `/docs/<old>/*`, `/.well-known/ard.json`, `/.well-known/ai-catalog.json`, `/mcp` (and `/mcp/server-card`), `/ask`, `.md` mirrors (with `version` and `archived: true` frontmatter on archived pages), and `Accept: text/markdown` plus `AI_USER_AGENTS` content negotiation.
- **Mobile layout and accessibility:** verify inline code (`.ex-ic`) and tables do not cause horizontal overflow on 390 px mobile viewports, native `<select>` elements do not carry a redundant `role="combobox"` attribute, and the version switcher has an accessible label.

## 5. Reconcile redirects, version UI, navigation, and agent metadata

1. **Redirects (`docs/site/constants/redirects.ts`):**
   - Run `bun run --cwd docs/site gen`. `docs/site/tools/gen.ts` checks `movedWithoutRedirect` (routes removed from `app.contract` without a redirect), invalid redirect sources or targets, colliding paths, and broken internal doc links and anchors. Manually audit renamed paths inside `docs/versions/<old>/` and repository link targets outside published docs (along with any additional checks `tools/gen.ts` enforces).
   - Redirect renamed pages that have a `<new>` equivalent to the new `/docs/...` path (never to the archive), and redirect removed pages to `/docs/<old>/...`.
   - Confirm `/docs/<old>` and `/docs/<old>/` 301-redirect to `/docs/<old>/start` (emitted by `docs/site/tools/postbuild.ts`). If a `/docs/<old>.md` redirect rule is configured in `docs/site/tools/postbuild.ts`, confirm `/docs/<old>.md` 301-redirects to `/docs/<old>/start.md` as well.
   - Confirm generated `dist.pages/_redirects` stays under Cloudflare Pages' 2,000-rule limit and `dist.pages/_headers` stays under Cloudflare Pages' 100-rule limit (enforced by `docs/site/tools/pages.ts`).
2. **Version switcher UI, chunking, WebMCP version list, and archived feedback CLI:**
   - Update `docs/site/components/version.contract` to replace the hardcoded Latest version label (for example `"Exact 3"`) and archived banner link text (`"Switch to Exact 3"`) with the new version label.
   - Update archived chunk-splitting prefixes in `docs/site/tools/gen.ts` (which currently match `docsExact2Learn`, `docsExact2Recipes`/`exact2Recipe`, and `docsExact2Reference` when writing `pages-archived-*.json`) so archived chunks stay balanced for additional archived versions.
   - Update `ARCHIVED_VERSIONS` in `docs/site/assets/webmcp.source.js` (or read archived versions from `site-data.json`) so browser WebMCP tools recognize the newly archived version prefix and banner callout.
   - Check `agentInstructions()` in `docs/site/tools/postbuild.ts` and the CLI check in `docs/site/tools/markdown-check.ts`: both currently emit and require `bun exact.mjs feedback` for all archived versions, so update them if archived versions newer than Exact 2 use `exact feedback` instead.
3. **Navigation and sitemap metadata:**
   - Organize `Learn` and `Reference` into scannable sections instead of flat lists.
   - Register every Latest section title in `TYPES` in `docs/site/tools/postbuild.ts` (or `SITEMAP_SECTION_TYPES` in `docs/site/tools/page-lists.ts` if extracted there) so `sitemap.md` classifies every section accurately.
   - Refresh `homeCards`, `searchSuggestions`, and `headTitles` in `docs/site/constants/navigation.ts` to point at `<new>`'s primary pages.
4. **Agent metadata and examples:**
   - Update `prerequisites()` (and any website guide path list it checks) plus the `/.well-known/ard.json` and `/.well-known/ai-catalog.json` representative queries in `docs/site/tools/postbuild.ts`.
   - Update `get_page_markdown` example paths, `INSTRUCTIONS`, and error messages in `docs/site/worker/mcp.ts` so agents never see retired `<old>` paths or titles.
5. **Docs guide, browser tests, and routes:**
   - Update `docs/site/AGENTS.md`, `docs/site/tests/browser.test.mjs`, `docs/site/tests/article-layout.mjs` (in particular, the lone Previous/Next card check if the last page of the `Home` tab changes), and `docs/site/tests/versioning.mjs` (which asserts the switcher label and `"Switch to ..."` banner link).
   - Commit the regenerated routes block in `docs/site/app.contract`.

## 6. Enforce public-doc hygiene and path sync

- Never wire internal crate `README.md` files (such as `web/README.md` or internal host and app crate READMEs that hold contributor workflows, `EXACT_BLESS=1`, ratchets, LLPs, or `- [ ]` checklists) into `docs/site/constants/navigation.ts` outside explicitly approved clean example READMEs. Keep public documentation in dedicated user guides or `docs/site/pages/`.
- Keep contributor notes, LLPs, and `- [ ]` checklists out of published guides (keep them in `README.md` or `issues/`). Only place a top `<!-- Published on exact.expo.dev. Keep contributor notes, LLPs, and checklists in README.md or issues/. -->` HTML notice comment on line 1 of a `@main/` guide when `docs/site/tools/markdown-headings.ts` strips it; otherwise a leading HTML comment breaks `<AgentInstructions>` injection after the H1 in `docs/site/tools/postbuild.ts` and fails `docs/site/tools/markdown-check.ts`.
- Keep every `@main/` guide path synchronized across:
  1. `docs/site/constants/navigation.ts`
  2. Both `on.push.paths` and `on.pull_request.paths` in `.github/workflows/docs.yml`
  3. Any docs gate unit files under `loop/tables/units/` when present so `scripts/gate` runs on edits.

## 7. Verify CI workflows, CLI caching, and repo gate registration

- Confirm `.github/workflows/docs.yml` builds `exact-cli` with `--profile host-dev` and caches `.cache/exact-cli` via `docs/site/tools/cli-cache-key.ts` with `allow_fallback=true` on docs-only pull requests.
- Confirm `.github/workflows/docs-preview-publish.yml` and `.github/workflows/docs-preview-cleanup.yml` both reference `CLOUDFLARE_PAGES_API_TOKEN` (and `CLOUDFLARE_ACCOUNT_ID`).
- Confirm repository gate metadata (`owners.toml`, `pieces.toml`, `copied/contract.toml`, `loop/tables/units/`, and `loop/tables/recorded.jsonl`) is up to date and `scripts/gate` passes, including the privacy check (`rules/RULES.md` §Privacy: use `$HOME/` instead of literal home-directory paths, omit people's names, other frameworks, raw non-reserved emails, private URLs, and internal issue references).

## 8. Run a content and command parity audit

Do not treat a green build as a complete cutover. Audit for silent gaps:

1. **Topic parity:** diff `docs/versions/<old>/navigation.ts` against Latest `docs/site/constants/navigation.ts`, and cross-check `modules/registry/declarations/*.json`, `cli/tables/operations.toml`, and user-facing guides linked from published docs so shipped modules, commands, language features, testing, and delivery workflows are documented or tracked.
2. **Migration commands:** execute every command in `/docs/migrate` (`docs/site/pages/migrate.md`) against a real `<old>` checkout or release tag.
3. **Generated references:** verify generated references (`cli/REFERENCE.md`, `diag/REFERENCE.md`, and Contract reference outputs) contain zero retired `<old>` commands.

## 9. Local verification

Run these checks from the repository root (set `EXACT_BIN=/path/to/exact` when reusing a prebuilt binary such as `target/host-dev/exact`; `docs/site/tools/build-web.ts` checks `EXACT_BIN`, `target/release/exact`, and `target/debug/exact` before falling back to `cargo run`):

```bash
bun run --cwd docs/site gen && git diff --exit-code -- docs/site/app.contract
SITE_PUBLISH=1 bun run --cwd docs/site build:pages
bun test --timeout 30000 docs/site/tests/*.test.ts
bun run --cwd docs/site test:browser
scripts/gate
```

`SITE_PUBLISH=1` omits the hidden `/dev-components` route from `docs/site/app.contract`, so re-run `bun run --cwd docs/site gen` before committing if you run `build:pages` locally.

Inspect the built site in Chrome across desktop and mobile viewports in both light and dark themes:

- Version switcher (new Latest label and `<old> (archived)`), slug preservation when switching versions, and fallback to `/docs/start` or `/docs/<old>/start` when a slug does not exist in the target version.
- Archived top banner, `<meta name="robots" content="noindex, follow">`, and `/docs/<old>/llms.txt`, while `/sitemap.xml` and `/llms.txt` remain Latest-only.
- Mobile menu drawer and `Cmd+K` / `Ctrl+K` search dialog.

## 10. Post-deploy production checks (`https://exact.expo.dev`)

After the cutover merges to `main`:

1. **Deployment and live endpoints:** confirm the `docs` workflow `Publish` step succeeded on `main`, then verify:
   - `/robots.txt` (`Content-Signal` directives and `Sitemap: https://exact.expo.dev/sitemap.xml`)
   - `/llms.txt` (Latest-only, all listed URLs return `200`, single archived footnote)
   - `/docs/<old>/llms.txt` (`200` and `X-Robots-Tag: noindex`)
   - `/docs/<old>/start` (`200`, archived banner, `<meta name="robots" content="noindex, follow">`, and `X-Robots-Tag: noindex`)
   - `/docs/<old>` and `/docs/<old>/` (`301` to `/docs/<old>/start`; also verify `/docs/<old>.md` redirects to `/docs/<old>/start.md` if that redirect rule is configured in `docs/site/tools/postbuild.ts`)
   - `/sitemap.xml` (zero `/docs/<old>/` URLs)
   - `Accept: text/markdown` content negotiation on Latest and archived routes
   - `POST /mcp` (`tools/list`, `search_docs`, `get_page_markdown`, `get_site_overview`) and `POST /ask`
2. **Algolia Crawler (`exact_docs`):** add `"!https://exact.expo.dev/docs/<old>/**"` to `pathsToMatch` in the Algolia dashboard, save, start a fresh crawl, and confirm `POST https://exact.expo.dev/mcp` `search_docs` returns zero `/docs/<old>/...` hits.
3. **GA4 (`G-L6GVXZ5W6J`):** add a deploy annotation for the cutover date (at most 150 characters) in the GA4 property.
4. **Docs watcher:** pause `exact-docs-watcher` during the cutover, then reset its cursor once `<new>` Latest docs are live on `main` and confirm it targets `main`.
5. **Cleanup:** delete any temporary migration or bring-up branch once `main` has deployed cleanly.
