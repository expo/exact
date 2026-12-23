import {afterAll, beforeAll, expect, test} from 'bun:test';
import {observedBrowser} from './observed-browser.mjs';
import {publications, site} from './sites.mjs';

const pages = {
  branch: `type Page = { onLine: bool }
type VP = { width: number }
component App:
  state count = 0
  resource page = exactPage() as shape Page
  resource vp = exactViewport() as shape VP
  action increment:
    count = count + 1
  view:
    column:
      text \`\${count}\`
      if current(vp) && !page.onLine:
        text "Offline"
      else:
        button "Add" press=increment
      for i in [1, 2] key=i:
        input aria-label=\`Note \${i}\`
`,
  reverse: `type Page = { onLine: bool }
type VP = { width: number }
component App:
  state count = 0
  resource page = exactPage() as shape Page
  resource vp = exactViewport() as shape VP
  action increment:
    count = count + 1
  view:
    column:
      text \`\${count}\`
      for i in (page.onLine ? [2,1] : [1,2]) key=i:
        input aria-label=\`Note \${i}\`
      input aria-label="Tail"
`,
  badge: `type Page = { navigationType: string }
component App:
  resource page = exactPage() as shape Page
  view:
    column:
      for i in [1,2] key=i:
        Badge(ready=page.navigationType != "")
        input aria-label=\`Note \${i}\`

component Badge:
  props:
    ready: bool
  state initial = ready
  view:
    text (initial ? "Yes" : "No")
`,
  early: `type Page = { navigationType: string }
component App:
  resource page = exactPage() as shape Page
  state draft = ""
  state count = 0
  state log = ""
  action edit(v: string):
    draft = v
  action add:
    count = count + 1
    log = log + draft
  view:
    column:
      if page.navigationType == "":
        input value=draft input=edit aria-label="Draft"
        button "Add" press=add
      else:
        text "Ready"
      Badge(ready=page.navigationType != "")
      text \`\${draft}/\${count}/\${log}\`

component Badge:
  props:
    ready: bool
  state initial = ready
  view:
    text (initial ? "Yes" : "No")
`,
  choice: `type Page = { navigationType: string }
component App:
  resource page = exactPage() as shape Page
  state picked = ""
  action pick(v: string):
    picked = picked + v
  view:
    column:
      if page.navigationType == "":
        for name in ["blue"] key=name:
          Choice(name=name, pick=pick)
      text picked

component Choice:
  props:
    name: string
    pick: action(string)
  state initial = name
  view:
    button initial press=pick(initial)
`,
  retry: `type Page = { navigationType: string }
component App:
  resource page = exactPage() as shape Page
  state allowed = false
  derive value = 10 / ((page.navigationType != "" && !allowed) ? 0 : 1)
  action accept:
    allowed = true
  view:
    column:
      button "Accept" press=accept
      text \`\${value}\`
      Badge(ready=page.navigationType != "")

component Badge:
  props:
    ready: bool
  state initial = ready
  view:
    text (initial ? "Yes" : "No")
`,
  window: `type Page = { onLine: bool }
component App:
  resource page = exactPage() as shape Page
  view:
    list listStyle="none" virtualized=true height=200 estimated-item-height=100:
      for i in [1,2] key=i:
        column height=100:
          if page.onLine:
            text "Online"
          input aria-label=\`Note \${i}\`
`,
  persist: `component App:
  state ready = false persist
  state draft = ""
  view:
    column:
      for i in (ready ? [2,1] : [1,2]) key=i:
        input aria-label=\`Note \${i}\`
      input aria-label="Tail" value=draft
`,
};
let browser, published;
beforeAll(async () => {
  published = publications(pages);
  browser = await observedBrowser();
}, 120_000);
afterAll(async () => {
  await browser?.close();
  published?.close();
});

for (const mode of ['release', 'development']) {
  for (const kind of Object.keys(pages)) test(`${kind} at first activation in ${mode}`, async () => {
    const server = site(published.dirs.get(kind + '/' + mode), 'script');
    const page = await browser.newPage();
    try {
      const loaded = page.goto(server.url);
      await page.waitForSelector('input, button');
      if (kind === 'early') {
        for (const edit of ['A', 'B']) {
          await page.getByLabel('Draft').fill(edit);
          await page.getByRole('button').click();
        }
      } else if (kind === 'choice') {
        await page.getByRole('button').click();
      } else if (kind !== 'retry') {
        if (kind === 'branch') expect(await page.innerText('body')).toBe('0\nOffline');
        if (kind === 'persist') await page.evaluate(() => {
          const get = Storage.prototype.getItem;
          Storage.prototype.getItem = function(key) {
            return key.endsWith(':ready') ? 'true' : get.call(this, key);
          };
        });
        await page.getByLabel('Note 1').fill('first draft');
        await page.getByLabel('Note 2').fill('second draft');
        await page.evaluate(() => {
          window.notes = [...document.querySelectorAll('input')];
          notes[1].setSelectionRange(1, 4, 'backward');
        });
      }
      server.release();
      await loaded;
      const text = () => page.innerText('body');
      if (kind === 'early') return expect(await text()).toBe('Ready\nYes\nB/2/AB');
      if (kind === 'choice') {
        expect(await page.locator('button').count()).toBe(0);
        return expect(await text()).toBe('blue');
      }
      if (kind === 'retry') {
        expect(await text()).toBe('Accept\n10\nNo');
        await page.getByRole('button').click();
        return expect(await text()).toBe('Accept\n10\nYes');
      }
      if (kind === 'branch') {
        await page.getByRole('button', {name:'Add'}).evaluate(node => node.click());
        expect(await text()).toBe('1\nAdd');
      }
      if (kind === 'badge') expect(await text()).toBe('Yes\nYes');
      if (kind === 'window') expect(await text()).toBe('Online\nOnline');
      const reverse = kind === 'reverse' || kind === 'persist';
      expect(await page.evaluate(() => {
        const note = notes[1];
        return [
          [...document.querySelectorAll('input')].map(node => notes.indexOf(node)),
          ...notes.slice(0, 2).map(node => [node.ariaLabel, node.value]),
          note === document.activeElement, note.selectionStart, note.selectionEnd, note.selectionDirection,
        ];
      })).toEqual([reverse ? [1, 0, 2] : [0, 1], ['Note 1', 'first draft'], ['Note 2', 'second draft'],
        true, 1, 4, 'backward']);
    } finally {
      server.close();
      await page.close();
    }
  });
}
