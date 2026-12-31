import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

export function languageFileTests(build, publish, localized, texts, context) {
test('a page asks once for a language that arrives after a link', async () => {
  for (const [kind, first, tables] of [
    ['texts', 't("hi")', { en: { hi: 'Hello' }, de: { hi: 'Hallo' } }],
    ['formats', 'formatDate("2026-12-24", 0, "weekday")', { en: {}, de: {} }],
  ]) {
    const app = localized('late-' + kind, {}, `routes nav:
  home "/" render=build
  detail "/detail" render=request

component App:
  state expanded = false
  action toggle:
    expanded = !expanded
  action follow(url: string):
    nav = go(nav, url)
  view:
    main navigationKey=top(nav).id.toString() navigate=follow:
      if top(nav).name == "home":
        text ${first}
        link "Detail" href=path("detail")
        button press=toggle:
          text "Expand"
        if expanded:
          text "More"
      else:
        text ${first}
        text formatDate("2026-12-24", 0, "month") testId="month"
`, tables);
    const server = publish(app, `late-${kind}-site`), errors = [];
    const page = await context().browser.newPage({ locale: 'de-DE' });
    page.on('pageerror', error => errors.push(error.message));
    try {
      const table = Promise.withResolvers();
      let requests = 0;
      await page.route('**/exact-texts/de.json', async route => {
        requests++;
        await table.promise;
        await route.continue();
      });
      await page.goto(server.url.href);
      await page.evaluate('import(regionPress).then(() => {})');
      await page.getByText('Detail').click();
      await page.getByText('December').waitFor();
      table.resolve();
      await page.getByText('Dezember').waitFor();
      expect(requests, kind).toBe(1);
      expect(errors, kind).toEqual([]);
    } finally {
      await page.context().close();
      server.stop(true);
    }
  }
}, 60000);

test('an open page keeps its formats when a later publication has others', async () => {
  const source = month => `component App:
  action choose(tag: string):
    setLocale(tag)
  view:
    column:
      text t("hi")
      text formatDate("2026-12-24", 0, "weekday") testId="weekday"
${month ? '      text formatDate("2026-12-24", 0, "month") testId="month"\n      text formatNumber(1234.5, "decimal") testId="number"\n' : ''}      button "German" press=choose("de")
`;
  const tables = { en: { hi: 'Hello' }, de: { hi: 'Hallo' } };
  const server = publish(localized('formats-old', {}, source(true), tables), 'formats-old-site');
  const later = build(localized('formats-new', {}, source(false), tables), 'formats-new-site');
  const page = await context().browser.newPage({ locale: 'en-US' }), errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(server.url.href);
    await page.route('**/exact-texts/de.json', route => route.fulfill({
      contentType: 'application/json', body: readFileSync(join(later, 'exact-texts/de.json')),
    }));
    await page.getByRole('button', { name: 'German' }).click();
    await page.getByText('Hallo').waitFor();
    expect(await texts(page)).toEqual(['Thursday', 'December', '1,234.5']);
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    server.stop(true);
  }
}, 60000);

test('a page of its own file reads the language that the first page did not need', async () => {
  const fill = page => Array.from({ length: 45 }, (_, i) =>
    `        text "${page} paragraph ${i}, long enough for a file."\n`).join('');
  const app = localized('own-file', {}, `routes nav:
  home "/"
  second "/second"
component App:
  derive page = top(nav).name
  state day = "2026-12-24"
  action next:
    day = "2027-01-01"
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      if page == "home":
        link "Second" href="/second"
${fill('Home')}      if page == "second":
        link "Home" href="/"
        text formatDate(day, 0, "month")
        button "Next" press=next
${fill('Second')}`, { en: {}, de: {} });
  const server = publish(app, 'own-file-site');
  const page = await context().browser.newPage({ locale: 'de-DE' }), errors = [];
  page.setDefaultTimeout(5000);
  page.on('pageerror', error => errors.push(error.message));
  try {
    const { result } = JSON.parse(readFileSync(join(context().work, 'own-file-site.json')));
    expect(result.regions.templates.second).toMatch(/^\/regions\//);
    await page.goto(server.url.href);
    await page.getByText('Second', { exact: true }).click();
    await page.getByText('Dezember').waitFor();
    await page.getByText('Next').click();
    await page.getByText('Januar').waitFor();
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    server.stop(true);
  }
}, 60000);
}
