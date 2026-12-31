import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

export function languageFileTests(build, publish, localized, texts, observeTable, context) {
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

test('a refused language runs one turn, whatever was pressed while its file loaded', async () => {
  const app = localized('refused-once', {}, `component App:
  state presses = 0
  state allowed = false
  derive value = 10 / ((t("hi") == "Hallo" && !allowed) ? 0 : 1)
  action german:
    setLocale("de")
  action press:
    presses = presses + 1
  action allow:
    allowed = true
  view:
    column:
      text t("hi") testId="hi"
      text \`\${presses} of \${value}\` testId="presses"
      button "German" press=german
      button "Press" press=press
      button "Allow" press=allow
`, { en: { hi: 'Hello' }, de: { hi: 'Hallo' } });
  const server = publish(app, 'refused-once-site');
  try {
    const reads = await Promise.all([0, 3].map(async presses => {
      const page = await context().browser.newPage({ locale: 'en-US' }), errors = [];
      page.on('pageerror', error => errors.push(error.message));
      try {
        const failure = Promise.withResolvers(), table = Promise.withResolvers();
        let requests = 0;
        await page.route('**/exact-texts/de.json', async route => {
          if (!requests++) {
            await failure.promise;
            return route.fulfill({ status: 503 });
          }
          await table.promise;
          return route.continue();
        });
        await page.goto(server.url.href);
        // Each run of a turn in German reads the message.
        await page.evaluate(() => {
          window.reads = 0;
          const parse = Response.prototype.json;
          Response.prototype.json = async function() {
            const { hi, ...rest } = await parse.call(this);
            setTimeout(() => { window.settled = true; });
            return { ...rest, get hi() { window.reads++; return hi; } };
          };
        });
        const press = async name => {
          for (let i = 0; i < presses; i++) await page.getByRole('button', { name }).click();
        };
        const failed = page.waitForEvent('console', message => message.text().includes('did not load'));
        await page.getByRole('button', { name: 'German' }).click();
        await press('Press');
        failure.resolve();
        await failed;
        await page.getByRole('button', { name: 'German' }).click();
        await press('Press');
        table.resolve();
        await page.waitForFunction(() => window.settled);
        expect(await texts(page)).toEqual(['Hello', `${2 * presses} of 10`]);
        const count = await page.evaluate(() => window.reads);
        await page.getByRole('button', { name: 'Allow' }).click();
        expect(await texts(page)).toEqual(['Hallo', `${2 * presses} of 10`]);
        expect(requests).toBe(2);
        expect(errors).toEqual([]);
        return count;
      } finally {
        await page.context().close();
      }
    }));
    expect(reads[0]).toBeGreaterThan(0);
    expect(reads[1]).toBe(reads[0]);
  } finally {
    server.stop(true);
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

for (const clock of [false, true]) {
test('a dev edit repaints a derived label and evicts a previously shown table, clock=' + clock, async () => {
  const server = publish(localized('cached' + clock, {}, `component App:
  ${clock ? 'state enabled = false\n  resource clock = exactTime() when enabled\n  action open:\n    enabled = true' : ''}
  derive label = t("add")
  action choose(tag: string):
    setLocale(tag)
  view:
    column:
      ${clock ? 'button "Enable" press=open\n      text clock.resolvedLocale testId="clock"' : ''}
      text label
      text formatNumber(1234, "decimal")
      for tag in ["en", "de"] key=tag:
        button tag press=choose(tag)
`, { en: { add: 'Add' }, de: { add: 'Mehr' } }), 'cached-site' + clock, ['--dev']);
  const page = await context().browser.newPage({ locale: clock ? 'en' : 'de' });
  page.setDefaultTimeout(3000);
  let word = 'Mehr', requests = 0;
  const pending = Promise.withResolvers();
  const edit = () => page.evaluate(() => dispatchEvent(new CustomEvent('exact-texts', { detail: 'de' })));
  try {
    await page.route('**/exact-texts/de.json', async route => {
      requests++;
      if (clock && requests === 2) await pending.promise;
      return route.fulfill({ json: { add: word } });
    });
    await page.goto(server.url.href);
    if (clock) {
      await observeTable(page);
      await page.getByRole('button', { name: 'de', exact: true }).click();
      await page.evaluate(() => window.settled);
      word = 'Neuer';
      await edit();
      await page.getByText('Enable').click();
      expect(await page.getByText('Mehr', { exact: true }).count()).toBe(1);
      pending.resolve();
      await page.locator('[data-testid=clock]', { hasText: 'de' }).waitFor();
    }
    await page.getByText(word).waitFor();
    await page.getByRole('button', { name: 'en', exact: true }).click();
    await page.getByText('Add').waitFor();
    word = 'Weiter';
    await edit();
    expect(requests).toBe(clock ? 2 : 1);
    await page.getByRole('button', { name: 'de', exact: true }).click();
    await page.getByText(word).waitFor();
    expect(requests).toBe(clock ? 3 : 2);
    word = 'Noch mehr';
    await edit();
    await page.getByText(word).waitFor();
  } finally {
    pending.resolve();
    await page.close();
    server.stop(true);
  }
}, 60000);
}
}
