// A press changes a text that reads 600 states, in each form of the script that prints such a text.
import {expect} from 'bun:test';
import {press, prose, publishedPages, text} from './support/published-pages.mjs';

const engines = ['chromium', 'firefox', ...(process.platform === 'darwin' ? ['webkit'] : [])];
const {published} = publishedPages(engines[0]);

const ids = Array.from({length: 600}, (_, i) => i);
const shown = first => ids.map(i => i ? 0 : first).join(' ');
const all = `\`${ids.map(i => `\${s${i}}`).join(' ')}\``;
const states = ids.map(i => `  state s${i} = 0`).join('\n');
const body = `${states}
  state saved = ""
  derive joined = ${all}
  action add(before: string):
    s0 = s0 + 1
    saved = before
  action save:
    saved = ${all}
  view:
    column:
      button "Add" press=add(${all})
      button "Save" press=save
      text ${all} aria-label=${all} testId="text"
      text joined testId="derive"
      text saved testId="saved"
`;
const apps = {
  page: `component App:\n${body}`,
  routes: `routes nav:
  tab home "/"
  tab second "/second"
  notfound render=build

component App:
${body.replace('  view:\n    column:', `  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=top(nav).id navigate=follow:`)}      link "Second" href="/second"
      if top(nav).name == "home":
${prose}
      if top(nav).name == "second":
        h1 "Second"
${prose}
`,
  component: `component App:
  view:
    column:
      for name in ["row"] key=name:
        Part()
component Part:
${body}`,
};

for (const engine of engines) for (const [form, source] of Object.entries(apps)) {
  published(`${engine} ${form}`, form, source, '/', async page => {
    const settled = async (id, first) => {
      await page.waitForFunction(([id, value]) =>
        document.querySelector(`[data-testid="${id}"]`).textContent === value, [id, shown(first)]);
    };
    await press(page, 'Add');
    await settled('text', 1);
    expect(await page.getByTestId('text').getAttribute('aria-label')).toBe(shown(1));
    expect(await text(page, 'derive')).toBe(shown(1));
    expect(await text(page, 'saved')).toBe(shown(0));
    await press(page, 'Save');
    await settled('saved', 1);
  }, [], {}, engine === engines[0] ? undefined : engine);
}
