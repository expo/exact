import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {exerciseSource} from './support/exercise-source.mjs';

const visits = readFileSync(new URL('./routes/visit-editor.contract', import.meta.url), 'utf8');

test('a visit receives only its own save', async () => {
  await exerciseSource(visits, [[], ['--dev']], async (page, {click, show}) => {
    const saves = [];
    await page.route('https://save.example/**', route => { saves.push(route); });
    await page.goto('https://app.test/');
    const save = async id => {
      const sent = page.waitForRequest('https://save.example/' + id);
      await page.getByTestId(id).click();
      await sent;
      expect(await page.getByTestId('status-' + id).textContent()).toBe('true|false||');
    };
    await click('First');
    await save('one');
    await click('Second');
    await show('false|false||');
    await save('two');
    await click('Close');
    await click('Second');
    await show('false|false||');
    await saves[1].fulfill({json:'old'});
    await saves[0].fulfill({json:'first'});
    expect(await page.getByTestId('status-two').textContent()).toBe('false|false||');
    await save('two');
    await saves[2].fulfill({status:500});
    await show('false|true||retry');
    await click('Close');
    await show('false|false|first|one');
    expect(saves).toHaveLength(3);
  });
}, 30000);
