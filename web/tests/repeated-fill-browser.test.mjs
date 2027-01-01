// Wrappers that draw stateful children in both arms of an `if`, against the same page written out.
import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {press, publishedPages} from './support/published-pages.mjs';

const {publish, newPage} = publishedPages('chromium');

const DEPTH = 4;
const indent = (text, by) => text.split('\n').map(line => ' '.repeat(by) + line).join('\n');
const leaf = name => `Tally(name="${name}"):
  text \`root \${count}\``;
const rows = `for x in names key=x:
  Tally(name=x)`;
// Every other wrapper draws its children twice in one arm.
const arms = (i, children) => `if mode${i % 2} == 0:
  column padding=4 --gap="2px" font-size=14:
${indent(children, 4)}
else:
  column padding=${5 + i} --gap="${3 + i}px" font-size=18:
${i % 2 ? indent(`row:\n${indent(children, 2)}`, 4) + '\n' : ''}${indent(children, 4)}`;
const wrapped = (i, shared) => {
  if (i === DEPTH) return `${leaf('deep')}\n${rows}`;
  const inner = wrapped(i + 1, shared) + (i === 2 ? `\n${leaf('middle')}` : '');
  return shared ? `Wrap${i}(mode${i % 2}=mode${i % 2}):\n${indent(inner, 2)}` : arms(i, inner);
};
const source = shared => `component App:
  state mode0 = 0
  state mode1 = 0
  state count = 0
  state names = ["x", "y"]
  action first:
    mode0 = 1 - mode0
  action second:
    mode1 = 1 - mode1
  action add:
    count = count + 1
  action turn:
    names = names.length == 2 ? ["y", "z", "x"] : ["x", "y"]
  view:
    column:
      button "First" press=first
      button "Second" press=second
      button "Add" press=add
      button "Turn" press=turn
${indent(wrapped(0, shared), 6)}
${shared ? Array.from({length: DEPTH}, (_, i) => `component Wrap${i}(mode${i % 2}: number):
  slot
  view:
${indent(arms(i, 'children'), 4)}
`).join('') : ''}component Tally(name: string):
  slot
  state n = 1
  action up:
    n = n * 2
  view:
    column:
      button \`\${name} \${n}\` press=up
      Pick(n=n)
      children
component Pick(n: number):
  view:
    if n == 1:
      Leaf(n=n)
    else:
      Leaf(n=n + 1)
component Leaf(n: number):
  view:
    text \`leaf \${n}\` width="6em"
`;

// What a reader can tell about the page, and which elements are new since the last reading.
const reading = page => page.evaluate(async () => {
  for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
  const nodes = [...document.querySelectorAll('button, p')].map(node => {
    const {x, y, width, height} = node.getBoundingClientRect(), old = node.seen;
    node.seen = true;
    return [node.textContent, x, y, width, height, old === true];
  });
  return [document.activeElement?.textContent, nodes];
});
const nth = (name, at) => page => page.getByRole('button', {name}).nth(at).click();
const steps = [
  ['opening', () => {}],
  ['a deep tally', nth(/^deep/, 0)],
  ['the same again', nth(/^deep/, 0)],
  ['a row', nth(/^y/, 0)],
  ['the middle', nth(/^middle/, 0)],
  ['the root state', page => press(page, 'Add')],
  ['rows in another order', page => press(page, 'Turn')],
  ['a focused tally', page => page.getByRole('button', {name: /^deep/}).first().focus()],
  ['the other arm under focus', page => page.getByRole('button', {name: 'First'}).evaluate(node => node.click())],
  ['a tally there', nth(/^deep/, 0)],
  ['two places', page => press(page, 'Second')],
  ['the first place', nth(/^deep/, 0)],
  ['the last place', nth(/^deep/, -1)],
  ['the last row', nth(/^x/, -1)],
  ['the first rows', page => press(page, 'Turn')],
  ['one place', page => press(page, 'Second')],
  ['the first arm', page => press(page, 'First')],
  ['the root state again', page => press(page, 'Add')],
];

for (const mode of ['release', 'development']) test(`${mode}: stateful children in both arms act as their copies`, async () => {
  const sites = [true, false].map(shared =>
    publish(shared ? 'shared' : 'copied', source(shared), ...(mode === 'development' ? ['--dev'] : [])).site);
  const bytes = sites.map(site => readFileSync(join(site, 'index.html')).length);
  if (mode === 'release') expect(bytes[0]).toBeLessThan(bytes[1] / 2);
  const seen = [];
  for (const site of sites) {
    const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const {pathname} = new URL(request.url);
      return new Response(Bun.file(join(site, pathname === '/' ? 'index.html' : pathname)));
    }});
    const page = await newPage({viewport: {width: 900, height: 1200}}), errors = [];
    page.setDefaultTimeout(5000);
    page.on('pageerror', error => errors.push(error.message));
    try {
      await page.goto(server.url.href);
      const readings = [];
      for (const [name, step] of steps) {
        await step(page);
        readings.push([name, await reading(page)]);
      }
      expect(errors).toEqual([]);
      seen.push(readings);
    } finally {
      await page.close();
      server.stop(true);
    }
  }
  for (const [i, [name, shown]] of seen[0].entries()) expect(shown, name).toEqual(seen[1][i][1]);
  // The arm that comes back starts again.
  expect(seen[0].at(-1)[1][1].filter(([text]) => /^deep/.test(text))[0][0]).toBe('deep 1');
}, 120000);
