// A virtualized strip that snaps, and a pager, hold the items near the screen (LLP 1070).
import {expect} from 'bun:test';
import {press, publishedPages, requested, text} from './support/published-pages.mjs';

const engine = process.env.EXACT_WINDOW_BROWSER ?? 'chromium';
const {published} = publishedPages(engine);

const COUNT = 2000;
const app = (list, item) => `component App:
  state more = 0
  state said = ""
  state wide = 390
  state size = 120
  action settled(e: SnapEvent):
    said = \`\${said}\${e.snapTargetInline?.id ?? "-"}/\${e.snapTargetInline?.key ?? "-"} \`
  action far:
    scrollIntoView("strip", 1500, inline="start")
  action glide:
    scrollIntoView("strip", 900, inline="start", behavior="smooth")
  action by:
    scrollBy("strip", 100000, 0)
  action before:
    more = 5
  action both:
    more = 5
    scrollBy("strip", 12800, 0)
  action widen:
    wide = 500
  action turn:
    wide = 1000
  action back:
    wide = 390
  action grow:
    size = 150
  action flat:
    size = 0
  view:
    column width=wide:
      list virtualized=true id="strip" testId="strip" display="flex" listStyle="none" height=96 ${list}:
        for i in range(${COUNT} + more).map(n => n - more) key=i:
          view id=\`card-\${i}\` height="100%" ${item} testId=\`item-\${i}\`:
            input aria-label=\`Field \${i}\` width=60
      row:
        button "Far" press=far
        button "Glide" press=glide
        button "By" press=by
        button "Before" press=before
        button "Both" press=both
        button "Widen" press=widen
        button "Turn" press=turn
        button "Back" press=back
        button "Grow" press=grow
        button "Flat" press=flat
      text said testId="said"
`;
const cards = ['gap=8 scroll-snap-type="x mandatory" scrollsnapchange=settled', 'width=120 scroll-snap-align="start"'];
const pages = ['gap=8 scroll-snap-type="x mandatory" scrollsnapchange=settled', 'width="100%" scroll-snap-align="center" scroll-snap-stop="always"'];
const strips = [['cards', cards, 128], ['pages', pages, 398]];

/** Waits until the strip has rested for several frames, and reads it. */
const rest = page => page.getByTestId('strip').evaluate(async node => {
  for (let last, still = 0; still < 12;) {
    await new Promise(requestAnimationFrame);
    const now = node.scrollLeft;
    still = now === last ? still + 1 : 0;
    last = now;
  }
  const port = node.getBoundingClientRect(), items = {};
  for (const item of node.querySelectorAll('[data-testid^=item-]')) {
    const box = item.getBoundingClientRect();
    items[item.dataset.testid.slice(5)] = [box.left - port.left, box.right - port.left];
  }
  return {at: node.scrollLeft, end: node.scrollWidth - node.clientWidth, elements: node.querySelectorAll('*').length, items};
});
const near = (a, b, why) => expect(Math.abs(a - b), `${why}: ${a}, not ${b}`).toBeLessThanOrEqual(1);
/** The strip rests with the item `key` at its start, has its neighbours, and few others. */
const rests = (seen, key, why) => {
  near(seen.items[key]?.[0], 0, why);
  expect(seen.items[key + 1], why).toBeDefined();
  expect(Object.keys(seen.items).length, why).toBeLessThan(20);
};
const scroll = (page, left, behavior = 'instant') =>
  page.getByTestId('strip').evaluate((node, to) => node.scrollTo(to), {left, behavior});

for (const [name, [list, item], pitch] of strips) {
  published(`${name}: a jump lands on its item, which stays there`, `snap-jump-${name}`, app(list, item), '/', async page => {
    let seen = await rest(page);
    rests(seen, 0, 'start');
    near(seen.end, COUNT * pitch - 8 - 390, 'extent');
    expect(seen.elements).toBeLessThan(400);
    await press(page, 'Far');
    rests(await rest(page), 1500, 'command');
    await press(page, 'Glide');
    rests(await rest(page), 900, 'smooth command');
    await scroll(page, 700 * pitch + 20);
    rests(await rest(page), 700, 'script');
    await scroll(page, 1e7);
    seen = await rest(page);
    near(seen.items[COUNT - 1][1], 390, 'end');
    await scroll(page, 0);
    rests(await rest(page), 0, 'back');
  }, [], {}, engine);

  published(`${name}: a resize and new items leave the resting item in its place`, `snap-rest-${name}`, app(list, item), '/', async page => {
    await rest(page);
    await press(page, 'Far');
    await rest(page);
    // Every frame of the resize shows the item at its place.
    const drift = await page.getByTestId('strip').evaluate(async node => {
      const item = node.querySelector('[data-testid=item-1500]');
      let most = 0;
      [...document.querySelectorAll('button')].find(button => button.textContent === 'Widen').click();
      for (let i = 0; i < 12; i++) {
        await new Promise(requestAnimationFrame);
        await new Promise(done => {
          const channel = new MessageChannel();
          channel.port1.onmessage = done;
          channel.port2.postMessage(0);
        });
        most = Math.max(most, Math.abs(item.getBoundingClientRect().left - node.getBoundingClientRect().left));
      }
      return most;
    });
    expect(drift).toBeLessThanOrEqual(1);
    let seen = await rest(page);
    rests(seen, 1500, 'resize');
    if (name === 'pages') near(seen.items[1500][1], 500, 'page');
    await press(page, 'Before');
    seen = await rest(page);
    rests(seen, 1500, 'insertion');
    near(seen.at, 1505 * (name === 'pages' ? 508 : pitch), 'offset');
  }, [], {}, engine);

  published(`${name}: a field keeps its focus out of view, and typing brings it back`, `snap-focus-${name}`, app(list, item), '/', async page => {
    await rest(page);
    await page.getByRole('textbox', {name: 'Field 1', exact: true}).focus();
    await rest(page);
    await scroll(page, 600 * pitch);
    const seen = await rest(page);
    rests(seen, 600, 'away');
    expect(Object.keys(seen.items)).toContain('1');
    await page.keyboard.type('a');
    const back = await rest(page);
    expect(back.items[1][0]).toBeGreaterThanOrEqual(-1);
    expect(back.items[1][1]).toBeLessThanOrEqual(391);
    expect(await page.evaluate(() => document.activeElement.value)).toBe('a');
  }, [], {}, engine);

  published(`${name}: each rest names its item once`, `snap-event-${name}`, app(list, item), '/', async page => {
    await rest(page);
    for (const i of [300, 301, 5]) {
      await scroll(page, i * pitch, 'smooth');
      await page.waitForFunction(id => document.querySelector('[data-testid=said]').textContent.includes(`card-${id}/${id} `), i);
      await rest(page);
    }
    expect(await text(page, 'said')).toBe('card-300/300 card-301/301 card-5/5 ');
  }, [], {}, engine);
}

published('a strip comes back at its item from another page', 'snap-back', `${requested}
component App:
  action follow(url: string):
    nav = go(nav, url)
  action far:
    scrollIntoView("strip", 1500, inline="start")
  view:
    column width=390 navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        list virtualized=true id="strip" testId="strip" display="flex" listStyle="none" height=96 ${pages[0].replace(' scrollsnapchange=settled', '')}:
          for i in range(${COUNT}) key=i:
            view height="100%" ${pages[1]} testId=\`item-\${i}\`:
              text \`\${i}\`
        button "Far" press=far
        link "Second" href="/second"
      if top(nav).name == "second":
        h1 "Second"
`, '/', async page => {
    await rest(page);
    await press(page, 'Far');
    rests(await rest(page), 1500, 'command');
    await page.getByRole('link', {name: 'Second'}).click();
    await page.getByRole('heading', {name: 'Second'}).waitFor();
    await page.goBack();
    await page.getByTestId('strip').waitFor();
    rests(await rest(page), 1500, 'back');
  }, [], {}, engine);

published('cards of a computed width follow it', 'snap-computed',
  app(cards[0] + ' estimated-item-width=size', 'width=size scroll-snap-align="start"'), '/', async page => {
    await rest(page);
    await press(page, 'Far');
    rests(await rest(page), 1500, 'command');
    await press(page, 'Grow');
    const seen = await rest(page);
    rests(seen, 1500, 'new width');
    near(seen.at, 1500 * 158, 'offset');
    await press(page, 'Flat');
    const {items} = await rest(page), [first, next] = Object.values(items);
    expect(next[0] - first[0]).toBeLessThan(10);
  }, [], {}, engine);

published('cards that rest at the end stay there with a new width', 'snap-end',
  app(cards[0] + ' estimated-item-width=size', 'width=size scroll-snap-align="end"'), '/', async page => {
    await rest(page);
    await scroll(page, 1500 * 128 + 120 - 390);
    near((await rest(page)).items[1500][1], 390, 'before');
    await press(page, 'Grow');
    near((await rest(page)).items[1500][1], 390, 'after');
  }, [], {}, engine);

for (const align of ['start', 'center', 'end'])
  published(`a page that rests at its ${align} stays in view at every width, and so does the last`, `snap-turn-${align}`,
    app(cards[0] + ' padding-left=20 padding-right=20', `width="100%" scroll-snap-align="${align}" scroll-margin-left=20 scroll-margin-right=20`), '/', async page => {
      await rest(page);
      for (const key of [1500, COUNT - 1]) {
        await scroll(page, key * 358);
        for (const [name, wide] of [['Turn', 1000], ['Back', 390], ['Widen', 500], ['Back', 390]]) {
          await press(page, name);
          const {items} = await rest(page);
          near(items[key]?.[0], 20, `${key} at ${wide}`);
          near(items[key][1], wide - 20, `${key} at ${wide}`);
        }
      }
    }, [], {}, engine);

for (const [name, [list, item]] of strips)
  published(`${name}: a step in the turn that adds items starts at the item in view`, `snap-both-${name}`, app(list, item), '/', async page => {
    await rest(page);
    await press(page, 'Far');
    await rest(page);
    await press(page, 'Both');
    // `scroll-snap-stop` ends the step at the next page.
    rests(await rest(page), name === 'pages' ? 1501 : 1600, 'step');
  }, [], {}, engine);

published('elements without a key or an id are targets of their own beside a strip', 'snap-unkeyed',
  app(...cards).replace('      row:\n', `      scroll testId="plain" display="flex" flex-direction="row" overflow-x="auto" scroll-snap-type="x mandatory" scrollsnapchange=settled height=50:
${'        view min-width=390 height=40 scroll-snap-align="start"\n'.repeat(3)}      row:
`), '/', async page => {
    await rest(page);
    for (const [i, heard] of [[1, '/- '], [2, '/- /- ']]) {
      await page.getByTestId('plain').evaluate((node, left) => node.scrollTo({left, behavior: 'smooth'}), i * 390);
      await page.waitForFunction(said => document.querySelector('[data-testid=said]').textContent === said, heard);
    }
  }, [], {}, engine);

published('a step far along lands on the item there', 'snap-step', app(...cards), '/', async page => {
  await rest(page);
  await press(page, 'By');
  // 100,000 pixels end a quarter of the way into this item.
  rests(await rest(page), 781, 'step');
}, [], {}, engine);

published('padding and borders of a border box are part of the width', 'snap-boxed',
  app(cards[0], cards[1] + ' padding=16 border-width=3 border-style="solid" box-sizing="border-box"'), '/', async page => {
    await rest(page);
    await press(page, 'Far');
    const seen = await rest(page);
    rests(seen, 1500, 'command');
    near(seen.items[1500][1], 120, 'card');
    near(seen.items[1501][0], 128, 'next card');
  }, [], {}, engine);

published('padding outside the width does not make the cards overlap', 'snap-padded',
  app(cards[0], cards[1] + ' padding=16').replace(`range(${COUNT} `, 'range(200 '), '/', async page => {
  const {items} = await rest(page);
  near(items[0][1], 152, 'card');
  near(items[1][0], 160, 'next card');
}, [], {}, engine);

published('a pager scrolls beside a strip that snaps', 'pager-beside', app('gap=8', 'width="100%"').replace('      row:\n', `      list virtualized=true display="flex" listStyle="none" height=96 ${cards[0]}:
        for i in range(${COUNT}) key=i:
          view height="100%" ${cards[1]}:
            text \`\${i}\`
      row:
`), '/', async page => {
  await rest(page);
  await press(page, 'Far');
  rests(await rest(page), 1500, 'command');
  await scroll(page, 700 * 398);
  rests(await rest(page), 700, 'script');
}, [], {}, engine);

published('a pager without snap positions holds the pages near the screen', 'pager',
  app('gap=8 padding-left=10 padding-right=20', 'width="100%"'), '/', async page => {
    rests({items: Object.fromEntries(Object.entries((await rest(page)).items).map(([key, [from, to]]) => [key, [from - 10, to]]))}, 0, 'start');
    await press(page, 'Far');
    const seen = await rest(page);
    rests(seen, 1500, 'command');
    near(seen.items[1500][1], 360, 'page');
  }, [], {}, engine);

for (const [name, [list, item], pitch] of strips)
  published(`${name}: a wheel comes to rest on an item far along`, `snap-wheel-${name}`, app(list, item), '/', async page => {
    await rest(page);
    await page.getByTestId('strip').hover({position: {x: 200, y: 80}});
    for (let i = 0; i < 12; i++) {
      await page.mouse.wheel(pitch * 1.5, 0);
      await rest(page);
    }
    const {at, items} = await rest(page), key = Math.round(at / pitch);
    expect(key).toBeGreaterThan(10);
    rests({items}, key, 'wheel');
  }, [], {}, engine);

// Only Chromium lets a test move a finger.
if (engine === 'chromium')
  for (const [name, [list, item]] of strips)
    published(`${name}: a drag moves to the next item, and a fling stops on one`, `snap-touch-${name}`, app(list, item), '/', async page => {
      await rest(page);
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Emulation.setTouchEmulationEnabled', {enabled: true});
      /** Moves a finger to the left in `steps` of `ms`, and lifts it after `hold`. */
      const swipe = async (distance, steps, ms, hold) => {
        let at = Date.now() / 1000;
        const send = (type, x) => cdp.send('Input.dispatchTouchEvent',
          {type, timestamp: at, touchPoints: x === undefined ? [] : [{x, y: 80}]});
        await send('touchStart', 350);
        for (let i = 1; i <= steps; i++) {
          at += ms / 1000;
          await send('touchMove', 350 - distance * i / steps);
        }
        at += hold / 1000;
        await send('touchEnd');
      };
      await swipe(name === 'pages' ? 300 : 100, 20, 30, 300);
      rests(await rest(page), 1, 'slow drag');
      const built = Math.max(...Object.keys((await rest(page)).items).map(Number));
      await (name === 'pages' ? swipe(200, 5, 8, 0) : swipe(330, 8, 2, 0));
      const seen = await rest(page), key = Number(Object.entries(seen.items).find(([, [left]]) => Math.abs(left) <= 1)?.[0]);
      rests(seen, key, 'fling');
      // `scroll-snap-stop` ends the fling at the next page. Chromium sometimes lets a simulated finger
      // pass it, also when every page is built.
      if (name === 'pages') expect([2, 3]).toContain(key);
      else expect(key).toBeGreaterThan(built);
    }, [], {}, engine);
