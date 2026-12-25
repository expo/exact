import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {exerciseSource} from './support/exercise-source.mjs';

const visits = readFileSync(new URL('../../contract/cli/tests/it/child_state_lifetime/visit-editor.contract', import.meta.url), 'utf8');

async function save(page, id, previous = '|') {
  const sent = Promise.withResolvers();
  await page.route('https://save.example/' + id, route => { sent.resolve(route); }, {times:1});
  await page.getByTestId(id).click();
  expect(await page.getByTestId('status-' + id).textContent()).toBe('true|false|' + previous);
  return sent.promise;
}

test('a visit receives only its own save', async () => {
  await exerciseSource(visits, [[], ['--dev']], async (page, {click, show}) => {
    await page.goto('https://app.test/');
    await click('First');
    const first = await save(page, 'one');
    await click('Second');
    await show('false|false||');
    const old = await save(page, 'two');
    await click('Close');
    await click('Second');
    await show('false|false||');
    await old.fulfill({json:'old'});
    await first.fulfill({json:'first'});
    expect(await page.getByTestId('status-two').textContent()).toBe('false|false||');
    const current = await save(page, 'two');
    await current.fulfill({status:500});
    await show('false|true||retry');
    await click('Close');
    await show('false|false|first|one');
  });
}, 30000);

const rows = readFileSync(new URL('../../contract/cli/tests/it/child_state_lifetime/row-editor.contract', import.meta.url), 'utf8');

test('concurrent row saves follow their keys', async () => {
  await exerciseSource(rows, [[], ['--dev']], async (page, {click, show}) => {
    await page.goto('https://app.test/');
    const first = await save(page, 'one');
    await show('false|false||');
    const second = await save(page, 'two');
    await second.fulfill({json:'B'});
    await show('false|false|B|two');
    await first.fulfill({json:'A'});
    await show('false|false|A|one');
    const old = await save(page, 'two', 'B|two');
    await click('Toggle');
    await click('Toggle');
    await show('false|false||');
    await old.fulfill({status:500});
    await (await save(page, 'two')).fulfill({json:'new'});
    await show('false|false|new|two');
    await show('false|false|A|one');
  });
}, 30000);

test('retired row writes count until delivery', async () => {
  await exerciseSource(rows, [['--dev']], async page => {
    await page.route('https://save.example/**', () => {});
    await page.goto('https://app.test/');
    expect(await page.evaluate(() => {
      const {exact} = document.body;
      const press = id => document.querySelector('[data-testid=' + id + ']').click();
      const toggle = () => document.querySelector('button').click();
      for (let i = 0; i < 64; i++) {
        press('two');
        toggle();
        toggle();
      }
      press('one');
      const limit = exact.verdict;
      const reply = exact.deliver(exact.capabilities[0], {status:200, body:'"old"'});
      press('one');
      return [limit, reply, exact.verdict, exact.work.length, exact.cancelled];
    })).toEqual(['CommitRefused', 'Accepted', 'Accepted', 65, []]);
  });
}, 30000);
