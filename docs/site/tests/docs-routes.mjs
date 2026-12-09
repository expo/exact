import { expect, test } from 'bun:test';
import { site } from '../constants/site.ts';

export function registerDocsRouteTests({ visit, withPage, visitWithTools, headingInView, getOrigin }) {
  test('known moved paths and /docs redirect to /docs/... with their redirect banner', () => withPage({}, async page => {
    for (const [from, to] of [
      ['/start-here', '/docs/start'],
      ['/start', '/docs/start'],
      ['/docs', '/docs/start'],
      ['/recipes/website', '/docs/recipes/website'],
    ]) {
      await visit(page, from);
      await page.getByTestId('redirected').waitFor();
      expect([from, new URL(page.url()).pathname]).toEqual([from, to]);
      expect(await page.getByTestId('redirected').innerText()).toContain(from);
    }
  }));

  test('WebMCP pageAt resolves old root paths and /docs via redirects', () => withPage({}, async page => {
    const call = await visitWithTools(page);
    const origin = getOrigin();
    expect((await call('get_page_markdown', { path: '/recipes/website', section: 'a deep link' })).value).toStartWith('# Recipe: a website\n## A deep link');
    expect((await call('get_page_markdown', { path: `${site.origin || origin}/recipes/website.md`, section: 'a deep link' })).value).toStartWith('# Recipe: a website\n## A deep link');
    expect(JSON.parse((await call('get_page_info', { path: '/recipes/website' })).value)).toMatchObject({
      path: '/docs/recipes/website',
      title: 'Recipe: a website',
    });
    expect(JSON.parse((await call('get_page_info', { path: '/docs/' })).value)).toMatchObject({
      path: '/docs/start',
      title: 'Start here: building an app with Exact',
    });
    for (const [given, value, location] of [
      ['/recipes/website#a-deep-link', 'Opened /docs/recipes/website.', '/docs/recipes/website#a-deep-link'],
      ['/docs', 'Opened /docs/start.', '/docs/start'],
      ['/start', 'Opened /docs/start.', '/docs/start'],
      [`${site.origin || origin}/recipes/website.md#a-deep-link`, 'Opened /docs/recipes/website.', '/docs/recipes/website#a-deep-link'],
    ]) {
      expect([given, await call('navigate_page', { path: given })]).toMatchObject([given, { outcome: 'ok', value }]);
      await page.waitForURL(origin + location);
    }
    await headingInView(page);
  }));

  test('client-side navigation syncs canonical, Markdown alternate, and JSON-LD between / and /docs/...', () => withPage({}, async page => {
    const readHead = () => page.evaluate(() => {
      const canonical = document.querySelector('link[rel="canonical"]')?.getAttribute('href') ?? null;
      const markdown = document.querySelector('link[rel="alternate"][type="text/markdown"]')?.getAttribute('href') ?? null;
      const raw = document.querySelector('script[type="application/ld+json"]')?.textContent ?? '';
      const graph = raw ? JSON.parse(raw)['@graph'] ?? [] : [];
      const types = graph.map(node => node['@type']);
      const article = graph.find(node => node['@type'] === 'TechArticle');
      const breadcrumbs = graph.find(node => node['@type'] === 'BreadcrumbList')?.itemListElement?.map(item => item.item) ?? [];
      return { canonical, markdown, types, articleUrl: article?.url ?? null, breadcrumbs };
    });

    await visit(page, '/');
    expect(await readHead()).toEqual({
      canonical: `${site.origin}/`,
      markdown: `${site.origin}/index.md`,
      types: ['WebSite', 'Organization'],
      articleUrl: null,
      breadcrumbs: [],
    });

    await page.getByTestId('card-startHere').click();
    await page.waitForURL('**/docs/start');
    await page.waitForFunction(expected => document.querySelector('link[rel="alternate"][type="text/markdown"]')?.getAttribute('href') === expected, `${site.origin}/docs/start.md`);
    expect(await readHead()).toEqual({
      canonical: `${site.origin}/docs/start`,
      markdown: `${site.origin}/docs/start.md`,
      types: ['TechArticle', 'BreadcrumbList', 'WebSite', 'Organization'],
      articleUrl: `${site.origin}/docs/start`,
      breadcrumbs: [`${site.origin}/`, `${site.origin}/docs/start`],
    });

    await page.goBack();
    await page.waitForURL(url => new URL(url).pathname === '/');
    await page.waitForFunction(expected => document.querySelector('link[rel="alternate"][type="text/markdown"]')?.getAttribute('href') === expected, `${site.origin}/index.md`);
    expect(await readHead()).toEqual({
      canonical: `${site.origin}/`,
      markdown: `${site.origin}/index.md`,
      types: ['WebSite', 'Organization'],
      articleUrl: null,
      breadcrumbs: [],
    });
  }));
}
