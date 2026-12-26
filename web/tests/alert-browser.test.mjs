import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
const alert = (id, attrs, rows, label = '"Remove this person?"') => `
      button "${id}" testId="open-${id}" commandfor="${id}" command="show-modal"
      dialog id="${id}" testId="${id}" role="alertdialog"${label ? ` aria-label=${label}` : ''}${attrs}:
${rows.map(row => `        ${row}\n`).join('')}        text "They can no longer open it."
        button "Remove" press=rename commandfor="${id}" command="close" testId="remove-${id}"
        button "Cancel" commandfor="${id}" command="close"`;
const source = `type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state who = "Robin"
  action rename:
    who = "Sam"
  view:
    column color="light-dark(#111111, #eeeeee)":${alert('plain', '', [])}${alert('live', '', [], '`Remove ${who}?`')}${
  alert('styled', ' background-color="#102030" color="#ffffff" border-width=0 border-style="solid" padding=7', [])}${
  alert('repeated', '', ['if page.platform == "web":', '  text "Remove this person?" font-weight=700'])}${
  alert('elsewhere', '', ['if page.platform == "ios":', '  text "Remove this person?"'])}${
  alert('same', '', ['text `Remove ${who}?`'], '`Remove ${who}?`')}${
  alert('titled', '', ['h2 "Remove?"'])}${
  alert('named', '', ['text "Remove?" id="name"'], '').replace('id="named"', 'id="named" aria-labelledby="name"')}
      button "sheet" testId="open-sheet" commandfor="sheet" command="show-modal"
      dialog id="sheet" testId="sheet" aria-label="Details":
        text "Details"
        button "Close" commandfor="sheet" command="close"
`;

const dir = mkdtempSync(join(tmpdir(), 'exact-alert-'));
let server;
beforeAll(() => {
  writeFileSync(join(dir, 'app.json'), '{"app":{"id":"dev.exact.test.alert","name":"Alert"},"host":{"web":{}}}');
  writeFileSync(join(dir, 'app.contract'), source);
  for (const mode of ['', '--dev']) {
    const args = ['--static-web', 'build', dir, '--out', join(dir, 'site' + mode), ...mode ? [mode] : []];
    const built = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), ...args], {cwd: root});
    expect(built.exitCode, built.stdout.toString()).toBe(0);
  }
  server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch: async request => {
    const {pathname} = new URL(request.url);
    const file = Bun.file(join(dir, pathname.endsWith('/') ? pathname + 'index.html' : pathname));
    return new Response(...await file.exists() ? [file] : [null, {status: 404}]);
  }});
}, 60000);
afterAll(() => {
  server?.stop(true);
  rmSync(dir, {recursive: true, force: true});
});

const look = (page, id) => page.getByTestId(id).evaluate(node => {
  const style = getComputedStyle(node), button = node.querySelector('button');
  return {
    question: getComputedStyle(node, '::before').content, shown: node.innerText,
    border: style.borderTopWidth, padding: style.paddingTop, width: node.offsetWidth,
    ground: style.backgroundColor, ink: style.color,
    button: button.offsetHeight, overflows: node.scrollWidth > node.clientWidth || node.scrollHeight > node.clientHeight,
  };
});

const engines = (process.env.EXACT_DIALOG_ENGINES ?? 'chromium,firefox').split(',');
for (const engine of engines) for (const mode of ['', '--dev']) {
  test(`${engine}${mode}: an alert shows its aria-label once and has a look of its own`, async () => {
    const browser = await suiteBrowser(engine);
    for (const colorScheme of ['light', 'dark']) {
      const page = await browser.newPage({colorScheme, viewport: {width: 390, height: 700}});
      await page.goto(`http://127.0.0.1:${server.port}/site${mode}/`);
      const seen = {};
      for (const id of ['plain', 'live', 'styled', 'repeated', 'elsewhere', 'same', 'titled', 'named', 'sheet']) {
        await page.getByTestId('open-' + id).click();
        seen[id] = await look(page, id);
        if (id === 'live') {
          await page.getByTestId('remove-live').click();
          await page.getByTestId('open-live').click();
          expect((await look(page, id)).question).toBe('"Remove Sam?" / ""');
        }
        await page.getByTestId(id).evaluate(node => node.close());
      }
      const question = '"Remove this person?" / ""';
      expect(Object.fromEntries(Object.entries(seen).map(([id, {question}]) => [id, question]))).toEqual({
        plain: question, live: '"Remove Robin?" / ""', styled: question, repeated: 'none', elsewhere: question,
        same: 'none', titled: 'none', named: 'none', sheet: 'none',
      });
      for (const id of ['plain', 'live', 'repeated', 'elsewhere', 'same', 'titled', 'named']) {
        expect(seen[id], id).toMatchObject({border: '1px', padding: '20px', width: 320, overflows: false});
        expect(seen[id].button, id).toBeGreaterThanOrEqual(40);
      }
      expect(seen.styled).toMatchObject({padding: '7px', ground: 'rgb(16, 32, 48)', ink: 'rgb(255, 255, 255)'});
      expect(seen.styled.button).toBeLessThan(30);
      expect(seen.sheet.border).toBe('3px');
      const [r, g, b] = seen.plain.ground.match(/[\d.]+/g).map(Number);
      expect(r + g + b > 382).toBe(colorScheme === 'light');
      await page.close();
    }
  }, 60000);
}

test('a screen reader hears the question as the name of the alert and not again in it', async () => {
  const browser = await suiteBrowser('chromium');
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.port}/site/`);
  await page.getByTestId('open-plain').click();
  const cdp = await page.context().newCDPSession(page);
  const {nodes} = await cdp.send('Accessibility.getFullAXTree');
  const heard = nodes.filter(node => !node.ignored && node.name?.value.includes('Remove this person?'));
  expect(heard.map(node => node.role.value)).toEqual(['alertdialog']);
  await page.close();
}, 30000);
