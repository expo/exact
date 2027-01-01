import {expect} from 'bun:test';
import {join} from 'node:path';
import {suiteBrowser} from '../../../tools/browser/launch.mjs';

const source = (height, item) => `routes nav:
  feed "/" Feed
  viewer "/viewer" Viewer
  second "/second" Second
  full "/full" Full

component App:
  state price = 0
  state size = 400
  state gone = -1
  derive items = range(size).filter(i => i != gone)
  action open(url: string):
    nav = push(nav, url)
  action close:
    nav = back(nav)
  action reprice:
    price = price + 1
  action sell:
    gone = 103
  action restock:
    gone = -1
  action shorten:
    size = 3
  action arrive:
    size = size + 1
  provide:
    price = price
    items = items
    open
    close
    reprice
    sell
    restock
    shorten
    arrive
  view:
    view navigationKey=\`\${top(nav).id}\` navigate=open position="relative" width="100%" min-height="100dvh":
      outlet

component Feed:
  inject:
    price: number
    items: number[]
    shorten: action
    open: action(string)
  view:
    view width="100%" min-height="100dvh" testId="feed":
      scroll document id="page" width="100%" height="100dvh":
        button "Open Viewer" press=open("/viewer") position="fixed" top=0
        button "Open Full" press=open("/full") position="fixed" top=40
        button "Shorten" press=shorten position="fixed" top=80
        list virtualized=true display="block" max-height="none"${height} testId="rows":
          for i in items key=i:
            ${item}

component Viewer:
  inject:
    open: action(string)
    close: action
    reprice: action
    sell: action
    arrive: action
  view:
    view navigationPresentation="modal" background-color="transparent" position="fixed" inset=0 testId="viewer":
      button "Reprice" press=reprice
      button "Sell" press=sell
      button "Arrive" press=arrive
      button "Open Second" press=open("/second")
      button "Close Viewer" press=close

component Second:
  inject:
    close: action
    reprice: action
    restock: action
  view:
    view navigationPresentation="modal" position="fixed" inset=0 testId="second":
      button "Reprice Below" press=reprice
      button "Restock Below" press=restock
      button "Close Second" press=close

component Full:
  inject:
    close: action
    reprice: action
  view:
    view navigationPresentation="fullscreen" position="fixed" inset=0 testId="full":
      button "Reprice Hidden" press=reprice
      button "Close Full" press=close
`;
const ROW = 50;
// The rows that a list makes whole, and the ones it patches in their places.
const lists = {
  fixed: source('', `text \`\${i}: \${price}\` height=${ROW} testId="row"`),
  measured: source(' estimated-item-height=40', `row height=${ROW} testId="row":
              text \`\${i}: \${price}\``),
};

// What stands in the window, whichever page covers it.
const reading = page => page.evaluate(() => {
  const root = document.querySelector('#host')?.shadowRoot ?? document;
  const list = root.querySelector('[data-testid=rows]');
  const made = [...list.querySelectorAll('[data-testid=row]')];
  const rows = made.map(row => [row.textContent, row.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > 1 && box.top < innerHeight - 1);
  return {
    scroll: scrollY, prices: [...new Set(rows.map(([text]) => text.split(': ')[1]))],
    first: parseInt(rows[0]?.[0]), count: rows.length, whole: rows.every(([, box], i) => !i || Math.abs(box.top - rows[i - 1][1].bottom) < 1),
    sold: !rows.some(([text]) => text.startsWith('103:')), top: rows[0]?.[1].top, bottom: rows.at(-1)?.[1].bottom, height: innerHeight,
    inert: !!list.closest('[inert]'), mounted: made.map(row => parseInt(row.textContent)),
  };
});
const settle = page => page.evaluate(() => new Promise(done => {
  let left = 4;
  const next = () => left-- ? requestAnimationFrame(next) : done();
  next();
}));
const press = async (page, name) => {
  await page.getByRole('button', {name, exact: true}).evaluate(node => node.click());
  await settle(page);
};
const filled = ({top, bottom, height}) => {
  expect(top).toBeLessThanOrEqual(1);
  expect(bottom).toBeGreaterThanOrEqual(height - 1);
};

/** A windowed list stays up to date while a modal stands over its page, and rests while its page is hidden. */
export function modalLiveRows({publish, published, test}) {
  for (const engine of ['chromium', 'firefox', 'webkit']) for (const [kind, app] of Object.entries(lists)) {
    published(`${kind} rows under a modal stay up to date in ${engine}`, `modal-rows-${kind}-${engine}`, app, '/', async page => {
      await page.evaluate(() => scrollTo(0, 5020));
      await settle(page);
      const before = await reading(page);
      filled(before);
      const shows = async (price, sold, inert) => {
        const {prices, mounted, ...now} = await reading(page);
        expect(now).toEqual({...start, sold, inert});
        expect(prices).toEqual([`${price}`]);
      };
      const {prices, mounted, ...start} = before;
      expect(start).toMatchObject({first: 100, whole: true, sold: false, inert: false});
      await press(page, 'Open Viewer');
      // A wheel over the modal does not move the page below it.
      await page.mouse.move(300, 300);
      await page.mouse.wheel(0, 300);
      await settle(page);
      await shows(0, false, true);
      await press(page, 'Reprice');
      await shows(1, false, true);
      // The rows below a row that leaves move up, and the last one is new in the window.
      await press(page, 'Sell');
      await shows(1, true, true);
      // A second modal hides the list, which catches up when it shows again under the first.
      const {mounted: held} = await reading(page);
      await press(page, 'Open Second');
      await press(page, 'Reprice Below');
      await press(page, 'Restock Below');
      expect((await reading(page)).mounted).toEqual(held);
      await press(page, 'Close Second');
      await shows(2, false, true);
      await press(page, 'Close Viewer');
      await shows(2, false, false);
      await press(page, 'Open Full');
      await press(page, 'Reprice Hidden');
      await press(page, 'Close Full');
      await shows(3, false, false);
      // A row that arrives in a short list stands in the window at once.
      await press(page, 'Shorten');
      await press(page, 'Open Viewer');
      expect((await reading(page)).count).toBe(3);
      await press(page, 'Arrive');
      expect(await reading(page)).toMatchObject({first: 0, count: 4, whole: true, inert: true});
    }, [], {}, engine);

    test(`${kind} rows of an embedded app under a modal follow the window in ${engine}`, async () => {
      const {site} = publish(`modal-embed-${kind}-${engine}`, app, '--embed', '--history', 'document');
      const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch: request =>
        new URL(request.url).pathname === '/index.js' ? new Response(Bun.file(join(site, 'index.js')))
          : new Response('<!doctype html><body style="margin:0"><h1 style="margin:0;height:500px">Around</h1><div id="host"></div>',
            {headers: {'content-type': 'text/html'}})});
      const browser = await suiteBrowser(engine);
      try {
        for (const shadow of [true, false]) {
          const page = await browser.newPage();
          await page.goto(server.url.href);
          await page.evaluate(async shadow => {
            const {mount} = await import('/index.js');
            mount(document.getElementById('host'), {shadow});
          }, shadow);
          await page.evaluate(() => scrollTo(0, 5020));
          await settle(page);
          await press(page, 'Open Viewer');
          const opened = await reading(page);
          expect([opened.scroll, opened.inert]).toEqual([5020, true]);
          filled(opened);
          await press(page, 'Reprice');
          const {prices, mounted, ...repriced} = await reading(page);
          expect(prices).toEqual(['1']);
          expect(opened).toMatchObject(repriced);
          await page.evaluate(() => scrollTo(0, 12020));
          await settle(page);
          const scrolled = await reading(page);
          expect(scrolled.first).toBe(opened.first + 7000 / ROW);
          expect(scrolled.inert).toBe(true);
          filled(scrolled);
          await press(page, 'Close Viewer');
          filled(await reading(page));
          await page.close();
        }
      } finally {
        server.stop(true);
        await browser.close();
      }
    }, 60000);
  }
}
