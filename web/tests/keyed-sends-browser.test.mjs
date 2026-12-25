import {expect, test} from 'bun:test';
import location from '../../modules/registry/declarations/location.json' with {type: 'json'};
import {exerciseSource} from './support/exercise-source.mjs';

const app = `type Reply = { ok: bool }

source archive(id: string) -> Reply:
  url "https://mail.example/archive"
  method "POST"
  body json

source named(id: string) -> Reply:
  url "https://mail.example/named"
  method "POST"
  header "X-Id" "{id}"

component App:
  state rows = ["a", "b"]
  state failures = ""
  mutation archived as shape Reply parallel on failed(e, id):
    failures = \`\${failures}[\${id}:\${e.code}]\`
  action remove(id: string):
    send archived = archive(id) key=id
  action swap:
    rows = ["b", "a"]
  action hide:
    rows = ["b"]
  action all:
    rows = ["a", "b"]
  action refused:
    send archived = named("a\\nb") key="refused"
  view:
    column:
      button "Swap" press=swap
      button "Hide" press=hide
      button "All" press=all
      button "Refused" press=refused
      text \`\${pending(archived)} \${failures}\` testId="status"
      for id in rows key=id:
        row:
          button \`Archive \${id}\` press=remove(id)
          text (pending(archived, id) ? "Saving" : "Idle") testId=\`row-\${id}\`
`;

/** Hold each request to the server. `next` returns the oldest one that no caller has taken. */
async function hold(page) {
  const waiting = [], takers = [];
  await page.route('https://mail.example/**', route => {
    const taker = takers.shift();
    if (taker) taker(route); else waiting.push(route);
  });
  return () => waiting.length ? Promise.resolve(waiting.shift()) : new Promise(done => takers.push(done));
}

const reads = page => async (id, text) =>
  page.getByTestId(id).and(page.getByText(text, {exact:true})).waitFor();
const reply = route => route.fulfill({json:{ok:true}});

test('each row follows its own sends while the rows move and leave', () =>
  exerciseSource(app, [[], ['--dev']], async (page, {click}) => {
    const next = await hold(page), shows = reads(page);
    await page.goto('https://app.test/');
    await click('Archive a');
    const a = await next();
    expect(a.request().postData()).toBe('{"id":"a"}');
    await click('Archive b');
    const b = await next();
    await shows('row-a', 'Saving');
    await shows('row-b', 'Saving');
    await reply(b);
    await shows('row-b', 'Idle');
    await shows('row-a', 'Saving');
    await click('Swap');
    await shows('row-a', 'Saving');
    await shows('row-b', 'Idle');
    await click('Hide');
    await a.abort();
    await shows('status', 'false [a:offline]');
    await click('All');
    await shows('row-a', 'Idle');
    await click('Archive a');
    const retry = await next();
    expect(retry.request().postData()).toBe('{"id":"a"}');
    await shows('row-a', 'Saving');
    await shows('row-b', 'Idle');
    await reply(retry);
    await shows('row-a', 'Idle');
    await shows('status', 'false [a:offline]');
  }), 60000);

test('two sends of one key wait for the last, and failures keep their order', () =>
  exerciseSource(app, [[], ['--dev']], async (page, {click}) => {
    const next = await hold(page), shows = reads(page);
    await page.goto('https://app.test/');
    await click('Archive a');
    const first = await next();
    await click('Archive a');
    const second = await next();
    await reply(second);
    await click('Refused');
    await shows('status', 'true [refused:error]');
    await shows('row-a', 'Saving');
    await first.fulfill({status:500});
    await shows('row-a', 'Idle');
    await shows('status', 'false [refused:error][a:error]');
  }), 60000);

test('each repeated component follows its own keyed sends', () =>
  exerciseSource(`type Reply = { ok: bool }
source archive(id: string) -> Reply:
  url "https://mail.example/archive"
  method "POST"
  body json
component App:
  view:
    column:
      for id in ["a", "b"] key=id:
        Row(id=id)
component Row(id: string):
  state error = ""
  mutation saved as shape Reply parallel on failed(e, part):
    error = \`\${part}:\${e.code}\`
  action save(part: number):
    send saved = archive(id) key=part
  view:
    row:
      button \`\${id} one\` press=save(1)
      button \`\${id} two\` press=save(2)
      text \`\${pending(saved)} \${pending(saved, 1)} \${pending(saved, 2)} \${error}\` testId=id
`, [[], ['--dev']], async (page, {click}) => {
    const next = await hold(page), shows = reads(page);
    await page.goto('https://app.test/');
    await click('a one');
    const one = await next();
    await click('a two');
    const two = await next();
    await shows('a', 'true true true');
    await shows('b', 'false false false');
    await reply(two);
    await shows('a', 'true true false');
    await one.abort();
    await shows('a', 'false false false 1:offline');
    await shows('b', 'false false false');
  }), 60000);

test('a package call follows its key beside a mutation without keys', () =>
  exerciseSource(`use getCurrentPosition, geolocationPermission, GeolocationResult, GeolocationPermission from "${location.name}"
component App:
  mutation located as shape GeolocationResult parallel
  mutation asked as shape GeolocationPermission
  action find(id: string):
    send located = getCurrentPosition() key=id
  action ask:
    send asked = geolocationPermission()
  view:
    column:
      button "Find a" press=find("a")
      button "Find b" press=find("b")
      button "Ask" press=ask
      text \`\${pending(located, "a")} \${pending(located, "b")}\` testId="waiting"
      text (match located { case some(r) => r.status, case none => "none" }) testId="place"
      text (match asked { case some(r) => r.state, case none => "none" }) testId="permission"
`, [[], ['--dev']], async (page, {click}) => {
    const shows = reads(page);
    await page.addInitScript(() => {
      globalThis.held = [];
      navigator.geolocation.getCurrentPosition = (_, failed) => { held.push(() => failed({code:1})); };
      navigator.permissions.query = async () => ({state:'denied'});
    });
    await page.goto('https://app.test/');
    await click('Find a');
    await click('Find b');
    await page.waitForFunction(() => held.length === 2);
    await shows('waiting', 'true true');
    await page.evaluate(() => held[1]());
    await shows('waiting', 'true false');
    await shows('place', 'denied');
    await page.evaluate(() => held[0]());
    await shows('waiting', 'false false');
    await click('Ask');
    await shows('permission', 'denied');
  }, {name:'Places', app:{id:'dev.exact.places', name:'Places'}, packages:[location.name], grants:['geolocation']}), 60000);
