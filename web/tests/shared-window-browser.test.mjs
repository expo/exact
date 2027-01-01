// A component that draws its `children` in a virtualized list, against a copy of it for each call.
import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {documentFor} from './routes-publication.mjs';
import {press, prose, publishedPages, text} from './support/published-pages.mjs';

const {newPage, publish, published} = publishedPages(process.env.EXACT_WINDOW_BROWSER ?? 'chromium');

const indent = (text, by) => text.replaceAll('\n', '\n' + ' '.repeat(by));
const labels = `for i in range(count) key=i:
  button \`Label \${i}\` press=pick(i) height=30 appearance="none"`;
const sections = `for group in groups key=group.id:
  column:
    text group.id position="sticky" top=0 height=24
    for line in range(group.lines) key=line:
      button \`\${group.id} line \${line}\` press=pick(line) height=20 appearance="none"`;
const notes = `for i in range(count) key=\`n\${i}\`:
  column min-height=40 padding-bottom=(i % 3 * 10):
    Note(name=\`Note \${i}\`)`;
const page = size => `type Group = { id: string, lines: number }
routes nav:
  home "/"
  other "/other"
component App:
  state count = 200
  state picked = -1
  state groups = range(40).map(i => Group(id=\`Group \${i}\`, lines=3 + i % 4))
  action pick(i: number):
    picked = i
  action add:
    count = count + 5
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      for e in stack(nav) key=e.id:
        if e.name == "home":
          column navigationKey=\`\${e.id}\`:
            link "Other" href="/other"
            button "Add" press=add
            text \`Picked \${picked}\` testId="picked"
            Feed(id="labels"):
              ${indent(labels, 14)}
            Feed(id="sections"):
              ${indent(sections, 14)}
            Feed(id="notes"):
              ${indent(notes, 14)}
            Feed(id="more"):
              for i in range(count) key=i:
                Counter(name=\`Count \${i}\`)
        if e.name == "other":
          column navigationKey=\`\${e.id}\`:
            text "Other page"
component Note(name: string):
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    button \`\${name} \${taps}\` press=tap height=30 appearance="none"
component Counter(name: string):
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    button \`\${name} \${taps}\` press=tap height=30 appearance="none"
component Feed(id: string):
  slot
  state opened = 0
  action open:
    opened = opened + 1
  view:
    column height=180:
      button \`Open \${id} \${opened}\` press=open
      list testId=id ${size} listStyle="none" virtualized=true estimated-item-height=40:
        children
`;
const apart = source => {
  const [page, feed] = source.split('component Feed(');
  let calls = 0;
  return page.replace(/Feed\(/g, () => `Feed${calls++}(`)
    + Array.from({length: calls}, (_, i) => `component Feed${i}(${feed}`).join('');
};

// Everything that a reader can tell about the lists, with positions from the top of each list.
const reading = page => page.evaluate(() => [
  [...document.querySelectorAll('button, p, [data-testid=picked]')]
    .filter(node => !node.closest('[data-testid]') || node.dataset.testid === 'picked').map(node => node.textContent),
  document.activeElement === document.body ? null : document.activeElement?.textContent,
  ...['labels', 'sections', 'notes', 'more'].map(id => {
    const list = document.querySelector(`[data-testid=${id}]`), {top} = list.getBoundingClientRect();
    const place = node => Math.round((node.getBoundingClientRect().top - top) * 10) / 10;
    const box = node => {
      const {left, width, height} = node.getBoundingClientRect(), style = getComputedStyle(node);
      return [left, place(node), width, height, style.color, style.backgroundColor];
    };
    return {
      // Separate intersection observers can report in either order in the same frame.
      events: document.querySelector('[data-testid=seen]')?.textContent.split(' ').filter(event => event === id).length,
      marks: [...list.querySelectorAll('[data-testid=mark]')].map(box),
      id, scroll: [list.scrollTop, list.scrollHeight, list.clientHeight], role: list.getAttribute('role'),
      rows: [...list.querySelectorAll('[aria-posinset]')].map(row => [
        row.getAttribute('aria-posinset'), row.getAttribute('aria-setsize'), box(row),
        [...row.querySelectorAll('*')].filter(node => !node.children.length).map(node => [node.textContent, box(node)])]),
    };
  }),
]);
const settle = page => page.evaluate(async () => {
  for (let i = 0; i < 6; i++) await new Promise(requestAnimationFrame);
});
const scroll = (id, top) => page => page.evaluate(([id, top]) => {
  document.querySelector(`[data-testid=${id}]`).scrollTo({top, behavior: 'instant'});
}, [id, top]);
const focus = name => page => page.getByRole('button', {name, exact: true}).evaluate(node => node.focus({preventScroll: true}));
const steps = [
  ['the first rows', () => {}],
  ['a label', page => press(page, 'Label 1')],
  ['labels in the middle', scroll('labels', 3000)],
  ['a focused label', focus('Label 101')],
  ['Enter', page => page.keyboard.press('Enter')],
  ['the focused label out of view', scroll('labels', 5500)],
  ['a sticky head', scroll('sections', 130)],
  ['another sticky head', scroll('sections', 1700)],
  ['a note', page => page.getByTestId('notes').getByText('Note 1 0', {exact: true}).click()],
  ['notes in the middle', scroll('notes', 2500)],
  ['the first notes again', scroll('notes', 0)],
  ['a body\'s own state', page => press(page, 'Open notes 0')],
  ['more rows', page => press(page, 'Add')],
  ['a stateful row', page => press(page, 'Count 1 0')],
  ['the last rows', scroll('more', 1e6)],
  ['the counter again', scroll('more', 0)],
  ['a second press', page => press(page, 'Count 1 1')],
  ['another page', async page => {
    await page.getByRole('link', {name: 'Other'}).click();
    await page.getByText('Other page').waitFor();
    await page.goBack();
    await page.waitForFunction(() => document.querySelector('[data-testid=more] [aria-posinset]') && !document.querySelector('[inert]'));
  }],
];

async function compare(shared, mode, suffix, actions) {
  const marked = shared.includes('intersect=enter');
  const sites = [['shared', shared], ['copied', apart(shared)]].map(([name, source]) =>
    publish(`window-${name}-${suffix}`, source, ...(mode === 'development' ? ['--dev'] : [])).site);
  const [one, own] = sites.map(site => readFileSync(join(site, 'index.html'), 'utf8'));
  if (mode === 'release') expect(one.length).toBeLessThan(own.length);
  const seen = [];
  for (const site of sites) {
    const table = JSON.parse(readFileSync(join(site, 'routes.json'), 'utf8'));
    const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const {pathname, search} = new URL(request.url);
      return new Response(Bun.file(join(site, /\.\w+$/.test(pathname) ? pathname : documentFor(table, pathname + search).document)));
    }});
    const page = await newPage({viewport: {width: 500, height: 900}}), errors = [];
    page.setDefaultTimeout(5000);
    page.on('pageerror', error => errors.push(error.message));
    try {
      await page.goto(server.url.href);
      const readings = [];
      for (const [name, step] of actions) {
        await step(page);
        await settle(page);
        readings.push([name, await reading(page)]);
      }
      expect(errors).toEqual([]);
      seen.push(readings);
    } finally {
      await page.close();
      server.stop(true);
    }
  }
  for (const [i, [name, shown]] of seen[0].entries()) {
    expect(shown, name).toEqual(seen[1][i][1]);
    if (marked && name === 'the first rows') {
      expect(shown[2].marks.length).toBe(actions === steps ? 2 : 1);
      expect(shown[2].events).toBe(1);
    }
    if (marked && name === 'one end')
      expect(shown[5].events).toBe(1);
    if (name === 'a label') expect(shown[0]).toContain('Picked 1');
    if (name === 'row state') expect(shown[1]).toBe('Count 30 1');
    if (name === 'append' || name === 'append again') {
      const atEnd = ({scroll: [top, height, port]}) => top + port === height;
      expect(atEnd(shown[5])).toBe(name === 'append again');
      if (name === 'append') expect(atEnd(shown[2])).toBe(true);
    }
    // Every list holds the rows near its port only.
    for (const list of shown.slice(2)) {
      expect(list.rows.length, `${name} ${list.id}`).toBeGreaterThan(2);
      expect(list.rows.length, `${name} ${list.id}`).toBeLessThan(40);
    }
  }
}

for (const [height, size] of [['its own height', 'height=150'], ['the height its parent leaves', 'flex=1 min-height=0']])
for (const mode of ['release', 'development']) test(`${mode}: calls of one windowed list with ${height} act as their copies`,
  () => compare(page(size), mode, size.length, steps), 120000);

const arms = page('height=150')
  .replace('  state count', '  state tail = false\n  action turn:\n    tail = !tail\n  state count')
  .replace('button "Add"', 'button "Turn" press=turn\n            button "Add"')
  .replaceAll(/Feed\(id="(\w+)"\)/g, (_, id) => `Feed(id="${id}", end=${id === 'more' ? 'tail' : '!tail'})`)
  .replace('Feed(id: string)', 'Feed(id: string, end: bool)')
  .replace(/      (list testId=id .*):\n        children/, `      if end:
        $1 scrollFollowEnd=true:
          children
      else:
        $1:
          children`);

// Switch without taking focus from the half-visible row.
const turn = page => page.getByRole('button', {name: 'Turn'}).evaluate(node => node.click());
const switchSteps = [
  ['the first rows', () => {}],
  ['a measured row', page => press(page, 'Note 1 0')],
  ['one end', scroll('more', 1e6)],
  ['the other end', scroll('labels', 1e6)],
  ['append', page => press(page, 'Add')],
  ['half a row', scroll('more', 915)],
  ['focus', focus('Count 30 0')],
  ['row state', page => page.keyboard.press('Enter')],
  ['change ends', turn],
  ['the new end', scroll('more', 1e6)],
  ['append again', page => press(page, 'Add')],
  ['the same row', scroll('more', 915)],
  ['focus again', focus('Count 30 0')],
  ['change back', turn],
  ['first arm again', scroll('more', 915)],
];
for (const mode of ['release', 'development']) test(`${mode}: switching the list around a supplied loop matches copies`,
  () => compare(arms, mode, 'arms', switchSteps), 120000);

const withMarks = source => source
  .replace('  state picked', `  state seen = ""
  action load(id: string):
    seen = \`\${seen} \${id}\`
  state picked`)
  .replace('            text `Picked', '            text seen testId="seen"\n            text `Picked')
  .replace(/Feed\(id="(\w+)"/g, 'Feed(id="$1", loadMore=load("$1")')
  .replace('Feed(id: string', 'Feed(loadMore: action, id: string')
  .replace('  state opened', `  action enter(e: IntersectionObserverEntry):
    if e.isIntersecting:
      loadMore()
  state opened`)
  .replace(/^( +)children$/gm, (line, pad, index, body) => {
    const mark = pad + 'view height=1 testId="mark" background-color="#446688" intersect=enter';
    if (!source.includes('if end:')) return [mark, line, mark].join('\n');
    return index === body.indexOf(line) ? [mark, line].join('\n') : [line, mark].join('\n');
  });

for (const [name, source, actions] of [['one arm', page('height=150'), steps], ['two arms', arms, switchSteps]])
  test(`fixed views in ${name} match copies`, () =>
    compare(withMarks(source), 'release', 'marks-' + actions.length, actions), 120000);

// The second route supplies fixed and measured rows with state of their own. Each call says
// whether rows load at the start or at the end, as a literal or by a state that can change.
const feeds = ['Counter', 'Tall'].flatMap((row, j) => ['true', 'false', 'tail', '!tail'].map((end, i) =>
  `          Feed(id="f${4 * j + i}", end=${end}, more=load("${4 * j + i}")):
            for n in range(100) key=n:
              ${row}(name=\`f${4 * j + i} row \${n}\`)`)).join('\n');
const counter = (name, size) => `component ${name}(name: string):
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    button \`\${name} \${taps}\` press=tap ${size} appearance="none"
`;
const edges = `routes nav:
  home "/" render=build
  other "/other" render=build
  notfound render=build
component App:
  state tail = false
  state loads = ""
  action flip:
    tail = !tail
  action load(id: string):
    loads = \`\${loads}\${id}\`
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      link "Other" href="/other"
      if top(nav).name == "home":
        button "Flip" press=flip
${prose}
      if top(nav).name == "other":
        column:
          text loads testId="loads"
          button "Flip" press=flip
${feeds}
${prose}
      if top(nav).name == "notfound":
        text "404"
${counter('Counter', 'height=30')}${counter('Tall', 'min-height=36')}component Feed(id: string, end: bool, more: action):
  slot
  view:
    if end:
      list testId=id height=90 listStyle="none" virtualized=true estimated-item-height=30 reachstart=more scrollFollowEnd=true:
        children
    else:
      list testId=id height=90 listStyle="none" virtualized=true estimated-item-height=30 reachend=more:
        children
`;
published('only the mounted list reports its edge', 'window-edges', edges, '/', async page => {
  await page.getByRole('link', {name: 'Other'}).click();
  await page.getByTestId('f0').waitFor();
  let seen = '';
  const reports = async expected => {
    await settle(page);
    const loaded = await text(page, 'loads');
    expect([...loaded.slice(seen.length)].sort().join('')).toBe(expected);
    seen = loaded;
  };
  for (const [starts, ends] of [['0347', '1256'], ['26', '37']]) {
    if (seen) await press(page, 'Flip');
    await reports(starts);
    await press(page, `f${ends[0]} row 0 0`);
    await page.evaluate(() => {
      for (const list of document.querySelectorAll('[data-testid^=f]')) list.scrollTop = 1e6;
    });
    await reports(ends);
    // The edge actions of the other lists do not interrupt the jump to a measured last row.
    expect(await page.evaluate(() => [...document.querySelectorAll('[data-testid^=f]')]
      .filter(list => list.scrollHeight - list.clientHeight - list.scrollTop > 1).map(list => list.dataset.testid))).toEqual([]);
  }
  // The literal call kept its list and the state of its row.
  await page.getByTestId('f1').evaluate(list => { list.scrollTop = 0; });
  await page.getByRole('button', {name: 'f1 row 0 1', exact: true}).waitFor();
});

const marked = size => `component App:
  state count = 100
  state starts = 0
  state ends = 0
  action start:
    starts = starts + 1
  action end:
    ends = ends + 1
  action clear:
    count = 0
  action jump:
    scrollIntoView("rows", 50, block="start", behavior="instant")
  action add:
    count = count + 1
  view:
    column:
      button "Jump" press=jump
      button "Clear" press=clear
      button "Add" press=add
      text \`\${starts} / \${ends}\` testId="events"
      list id="rows" testId="rows" virtualized=true listStyle="none" height=90 estimated-item-height=30 reach-margin="0px" reachstart=start reachend=end scroll-start="end" scrollFollowEnd=true:
        view height=120 testId="head"
        for i in range(count) key=i:
          text \`Row \${i}\` ${size}=30
        view height=110 testId="foot"
`;
const checkEnds = async page => {
  const list = page.getByTestId('rows');
  const at = async (top, events) => {
    await settle(page);
    expect(await list.evaluate(n => n.scrollTop)).toBe(top);
    expect(await text(page, 'events')).toBe(events);
  };
  await at(3140, '0 / 1');
  await press(page, 'Add');
  await at(3170, '0 / 2');
  await press(page, 'Jump');
  await at(1620, '0 / 2');
  expect(await page.getByText('Row 50', {exact: true}).evaluate(n =>
    n.getBoundingClientRect().top - document.getElementById('rows').getBoundingClientRect().top)).toBe(0);
  await scroll('rows', 120)(page);
  await at(120, '0 / 2');
  await scroll('rows', 0)(page);
  await at(0, '1 / 2');
  expect(await list.evaluate(n => [...n.querySelectorAll('[data-testid]')].map(v =>
    [v.dataset.testid, v.closest('[role=listitem]') === null, v.getBoundingClientRect().top - n.getBoundingClientRect().top])))
    .toEqual([['head', true, 0], ['foot', true, 3150]]);
  expect(await list.locator('[role=listitem]').first().getAttribute('aria-setsize')).toBe('101');
  await press(page, 'Clear');
  await settle(page);
  expect(await list.locator('[role=listitem]').count()).toBe(0);
  expect(await list.evaluate(n => n.scrollHeight)).toBe(230);
};
for (const size of ['height', 'min-height'])
  published(`fixed views at both ends scroll outside rows with ${size}`, 'fixed-ends-' + size, marked(size), '/', checkEnds);
