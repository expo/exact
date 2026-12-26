import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {exerciseSource} from './support/exercise-source.mjs';

const both = [[], ['--dev']];
const manifest = tools => ({name:'Shopping', app:{id:'dev.exact.shopping', name:'Shopping'}, intents:{tools}});

const shopping = `component App:
  state items: string[] = []
  state lastFailed = false
  derive count = items.length
  tool listItems reads "The shopping list, one item per line." = listItems
    returns items.join("\\n")
  tool addItem writes additive closed "Add an item. Fails for an empty name." = addItem
    returns \`\${items.length} on the list\`
    fails when lastFailed
    available when items.length < 2
  tool rename writes "Rename the first item." = rename
    returns count
  tool clearList destroys "Remove every item." = clearList
  action listItems
  action addItem(name: string, aisle: enum<"produce", "dairy">, quantity: number):
    let refused = name.trim() == ""
    lastFailed = refused
    if !refused:
      items = items.concat([\`\${quantity} \${name.trim()} (\${aisle})\`])
  action rename(name: string):
    items = [name].concat(items.slice(1))
    focus("name")
  action clearList:
    items = []
  view:
    column:
      input id="name" aria-label="Name"
      text \`Items: \${count}\`
      for i in items key=i:
        text i
`;
const shoppingFaces = {
  listItems: {title:'List Items'},
  addItem: {title:'Add Item', parameters: {
    name: {title:'Name', description:'The item to buy.'},
    aisle: {title:'Aisle'},
    quantity: {title:'Quantity', type:'integer'},
  }},
  rename: {title:'Rename Item'},
  clearList: {title:'Clear List'},
};

const saving = `type Reply = { ok: bool }

source keep(id: string) -> Reply:
  url "https://notes.example/keep"
  method "POST"
  body json

component App:
  state log = ""
  mutation saved as shape Reply then landed
  tool save writes "Save a note." = save
    returns log
    fails when failed(saved)
  tool note writes additive closed "Add a note." = note
    returns log
  action save(id: string):
    log = \`\${log}save;\`
    send saved = keep(id)
  action landed:
    log = \`\${log}landed;\`
  action note(text: string):
    log = \`\${log}\${text};\`
  view:
    column:
      text \`Log: \${log}\`
      button "Save" press=save("pressed")
`;
const savingFaces = {save:{title:'Save'}, note:{title:'Note'}};

/** Stand in for the browser's tools, whose calls a test starts, cancels and reads by number. */
const standIn = page => page.addInitScript(() => {
  const tools = new Map(), calls = [];
  document.modelContext = {
    async registerTool({execute, ...tool}, options) {
      if (tools.has(tool.name)) throw Error('Duplicate tool name');
      tools.set(tool.name, {tool, execute, options: Object.keys(options)});
      options.signal.addEventListener('abort', () => tools.delete(tool.name));
    },
  };
  globalThis.agent = {
    list: () => [...tools.values()].map(({tool, options}) => ({...tool, options})),
    start(name, input) {
      const control = new AbortController();
      const answer = tools.get(name).execute(input, {signal: control.signal});
      return calls.push({control, answer}) - 1;
    },
    cancel: call => calls[call].control.abort(),
    answer: call => calls[call].answer,
  };
});
const start = (page, name, input) => page.evaluate(([name, input]) => agent.start(name, input), [name, input]);
const answer = (page, call) => page.evaluate(call => agent.answer(call), call);
const call = async (page, name, input) => answer(page, await start(page, name, input));
const cancel = (page, call) => page.evaluate(call => agent.cancel(call), call);

const ended = {certainty:'applied', reason:'', stale:false, skipped:[], value:null, message:''};
const ok = (value, more) => ({...ended, outcome:'ok', value, ...more});
const refused = (reason, message) => ({...ended, outcome:'refused', certainty:'none', reason, message});
const uncertain = 'It may have taken effect. Read before calling again.';

/** Hold each save. `next` resolves with the oldest one that no caller has taken. */
async function hold(page) {
  const waiting = [], takers = [];
  await page.route('https://notes.example/**', route => {
    const taker = takers.shift();
    if (taker) taker(route); else waiting.push(route);
  });
  return () => waiting.length ? Promise.resolve(waiting.shift()) : new Promise(done => takers.push(done));
}
const reply = route => route.fulfill({json:{ok:true}, headers:{'Access-Control-Allow-Origin':'*'}});

/** The page's tools, as the browser takes them. */
async function describes(page) {
  await standIn(page);
  await page.goto('https://app.test/');
  const tools = await page.evaluate(() => agent.list());
  // `destroys` has no web face, and no option offers a tool to another origin.
  expect(tools.map(tool => [tool.name, tool.title, tool.options])).toEqual([
    ['listItems', 'List Items', ['signal']],
    ['addItem', 'Add Item', ['signal']],
    ['rename', 'Rename Item', ['signal']],
  ]);
  const [list, add, rename] = tools;
  expect(add.description).toBe('Add an item. Fails for an empty name.');
  expect(add.inputSchema).toEqual({
    type:'object',
    properties: {
      name: {title:'Name', description:'The item to buy.', type:'string'},
      aisle: {title:'Aisle', type:'string', enum:['produce', 'dairy']},
      quantity: {title:'Quantity', type:'integer'},
    },
    required:['name', 'aisle', 'quantity'], additionalProperties:false,
  });
  expect(add.outputSchema.required).toEqual(['outcome', 'certainty', 'reason', 'stale', 'skipped', 'value', 'message']);
  expect(rename.outputSchema.properties.value.anyOf).toEqual([{type:'number'}, {type:'null'}]);
  const hints = {readOnlyHint:false, destructiveHint:false, consequentialHint:false, untrustedContentHint:true};
  expect(add.annotations).toEqual(hints);
  expect(list.annotations).toEqual({...hints, readOnlyHint:true});
  expect(rename.annotations).toEqual({...hints, consequentialHint:true, untrustedContentHint:false});
}

/** A call that is cancelled while it waits never runs, and one that has begun runs to its end. */
async function cancels(page) {
  await standIn(page);
  const next = await hold(page), log = text => page.getByText(text, {exact:true}).waitFor();
  await page.goto('https://app.test/');
  const first = await start(page, 'save', {id:'a'}), saved = await next();
  expect(saved.request().postData()).toBe('{"id":"a"}');
  const second = await start(page, 'note', {text:'never'});
  const third = await start(page, 'note', {text:'third'});
  await log('Log: save;');
  await cancel(page, second);
  await cancel(page, first);
  await reply(saved);
  expect(await answer(page, second)).toEqual(refused('cancelled', 'The caller cancelled it before it ran'));
  expect(await answer(page, first)).toEqual(ok('save;landed;'));
  expect(await answer(page, third)).toEqual(ok('save;landed;third;'));
  await log('Log: save;landed;third;');
  return next;
}

test('the assistant lists the tools of the page and uses its actions', () =>
  exerciseSource(shopping, both, async (page, {show}) => {
    await describes(page);
    const milk = {name:'Milk', aisle:'dairy', quantity:2};
    for (const [input, message] of [
      [{...milk, quantity:'2'}, '`quantity` must be of type integer'],
      [{...milk, quantity:1.5}, '`quantity` must be of type integer'],
      [{...milk, aisle:'garden'}, '`aisle` must be one of produce, dairy'],
      [{name:'Milk', aisle:'dairy'}, '`quantity` is missing'],
      [{...milk, note:''}, 'There is no parameter `note`'],
      ['Milk', 'The arguments must be an object'],
    ]) expect(await call(page, 'addItem', input)).toEqual(refused('arguments', message));
    await show('Items: 0');

    expect(await call(page, 'addItem', milk)).toEqual(ok('1 on the list'));
    await show('2 Milk (dairy)');
    expect(await call(page, 'addItem', {...milk, name:' '})).toEqual(
      {...ok('1 on the list'), outcome:'failed', certainty:'uncertain', message:uncertain});
    // A call leaves the person's focus alone and says so.
    expect(await call(page, 'rename', {name:'Bread'})).toEqual(ok(1, {skipped:['focus']}));
    expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
    expect(await call(page, 'addItem', {...milk, name:'Eggs'})).toEqual(ok('2 on the list'));
    expect(await call(page, 'addItem', milk)).toEqual(refused('unavailable', 'The tool is not available now'));
    expect(await call(page, 'listItems')).toEqual(ok('Bread\n2 Eggs (dairy)'));
    expect(await page.evaluate(() => agent.list().length)).toBe(3);
  }, manifest(shoppingFaces)), 60000);

test('calls run one after another and end when their work has settled', () =>
  exerciseSource(saving, both, async (page, {click}) => {
    const next = await cancels(page);
    const records = await page.evaluate(() => document.body.toolCalls);
    if (records) expect(records.map(row => [row.tool, row.outcome, row.cancelled])).toEqual([
      ['note', 'refused', true], ['save', 'ok', true], ['note', 'ok', false],
    ]);

    const failing = await start(page, 'save', {id:'b'});
    await (await next()).abort();
    expect(await answer(page, failing)).toMatchObject({outcome:'failed', certainty:'uncertain'});

    // The person's press replaces the send that the call waits for.
    const replaced = await start(page, 'save', {id:'c'});
    await next();
    await click('Save');
    expect(await answer(page, replaced)).toMatchObject({outcome:'superseded', certainty:'uncertain'});
    await reply(await next());

    const open = await start(page, 'save', {id:'d'});
    await next();
    const held = await start(page, 'note', {text:'held'});
    await page.evaluate(() => document.body.dispatchEvent(new Event('exact-retire')));
    expect(await answer(page, open)).toMatchObject({outcome:'interrupted', certainty:'uncertain'});
    expect(await answer(page, held)).toEqual(refused('unavailable', 'The page has closed'));
    expect(await page.evaluate(() => agent.list())).toEqual([]);
  }, manifest(savingFaces)), 60000);

const trips = `routes nav:
  home "/" render=build
  about "/about" render=build

type Reply = { ok: bool }

source keep(id: string) -> Reply:
  url "https://notes.example/keep"
  method "POST"
  body json

component App:
  state trips = 0
  mutation saved as shape Reply then landed
  tool addTrip writes additive closed "Add a trip." = addTrip
    returns \`\${trips} trips\`
  action addTrip(id: string):
    send saved = keep(id)
  action landed:
    trips = trips + 1
  action follow(url: string):
    nav = push(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigationBack="back" navigate=follow:
      text \`Trips: \${trips}\`
      a href=path("home") "Home"
      a href=path("about") "About"
      match top(nav).name:
        case "about":
          text "About this app"
        _:
          text "Welcome"
`;

test('the tools of an app with routes stay while the reader moves between them', () =>
  exerciseSource(trips, both, async (page, {show, file}) => {
    await standIn(page);
    const next = await hold(page);
    await page.route('https://app.test/about', route => route.fulfill({path:fileURLToPath(new URL('about/index.html', file))}));
    const add = async () => {
      const started = await start(page, 'addTrip', {id:'a'});
      await reply(await next());
      return answer(page, started);
    };
    await page.goto('https://app.test/');
    expect(await add()).toEqual(ok('1 trips'));
    await page.getByRole('link', {name:'About'}).click();
    await show('About this app');
    expect(await page.evaluate(() => agent.list().map(tool => tool.name))).toEqual(['addTrip']);
    expect(await add()).toEqual(ok('2 trips'));
    await show('Trips: 2');
    await page.goBack();
    await show('Welcome');
    expect(await add()).toEqual(ok('3 trips'));
  }, manifest({addTrip:{title:'Add Trip'}})), 60000);

test('a call that waits ten seconds for its work times out', () =>
  exerciseSource(saving, [[]], async page => {
    await standIn(page);
    await page.clock.install();
    const next = await hold(page);
    await page.goto('https://app.test/');
    const slow = await start(page, 'save', {id:'a'});
    await next();
    await page.clock.runFor(10000);
    expect(await answer(page, slow)).toMatchObject({outcome:'timeout', certainty:'uncertain'});
    expect(await call(page, 'note', {text:'after'})).toEqual(ok('save;after;'));
  }, manifest(savingFaces)), 60000);

test('a browser without WebMCP and an app without a web face stay silent', async () => {
  const quiet = async page => {
    const logged = [];
    page.on('console', message => logged.push(message.text()));
    await page.goto('https://app.test/');
    await page.getByText('Items: 0', {exact:true}).waitFor();
    expect(logged).toEqual([]);
  };
  const published = file => readFileSync(new URL(file), 'utf8');
  await exerciseSource(shopping, [[]], async (page, {file}) => {
    await quiet(page);
    expect(published(file)).toContain('registerTool');
  }, manifest(shoppingFaces));
  const apple = Object.entries(shoppingFaces).map(([name, face]) => [name, {...face, doors:['apple']}]);
  await exerciseSource(shopping, [[]], async (page, {file}) => {
    await quiet(page);
    expect(published(file)).not.toContain('<script');
  }, manifest(Object.fromEntries(apple)));
}, 60000);

/** Serve the published page with `from` replaced, and expect the check to refuse it. */
const seeded = (name, source, faces, from, to, check) => test('seeded: ' + name, () =>
  exerciseSource(source, [[]], async (page, {file}) => {
    const html = readFileSync(new URL(file), 'utf8');
    expect(html.split(from)).toHaveLength(2);
    await page.route('https://app.test/', route =>
      route.fulfill({contentType:'text/html', body:html.replace(from, () => to)}));
    await expect(check(page)).rejects.toThrow('expect(received)');
  }, manifest(faces)), 60000);

seeded('a tool registered without its schema', shopping, shoppingFaces,
  '...described, execute', '...described, inputSchema: undefined, execute', describes);
seeded('a cancelled call that runs all the same', saving, savingFaces,
  "waiting.splice(at, 1);answer(call, 'refused', 'none', 'cancelled', null, 'The caller cancelled it before it ran');",
  '', cancels);
