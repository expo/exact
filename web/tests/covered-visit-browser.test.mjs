// LLP 1212 D1: `replaceCovered` changes a page under the current one, whose history entry keeps
// the old address until the person arrives at it.
import {expect} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {publishedPages} from './support/published-pages.mjs';

const {published} = publishedPages();
const guide = readFileSync(join(import.meta.dir, '../../docs/site/pages/navigation.md'), 'utf8');
const [, app] = guide.split('### Replace a screen under the current one\n')[1].match(/```contract\n(.*?\n)```/s);
const replace = (source, from, to) => {
  expect(source).toContain(from);
  return source.replace(from, to);
};
// The contact is long enough to scroll, and it can go back by the app's own action.
const source = replace(replace(app, '  action follow(url', '  action leave:\n    nav = back(nav)\n  action follow(url'),
  '      input bind=note aria-label="Note"\n',
  '      input bind=note aria-label="Note"\n      button "Leave" press=leave\n      text "End" margin-top=3000\n')
  .replace('    save = save\n', '    save = save\n    leave = leave\n')
  .replace('component Contact:\n', 'component Contact:\n  inject:\n    leave: action()\n');

const path = page => new URL(page.url()).pathname;
const shows = (page, name) => page.getByRole('heading', {name, exact: true}).waitFor();
const entries = page => page.evaluate(() => [navigation.currentEntry.index, navigation.entries().length]);
// Holds the reply to a save until the test asks for it.
async function drafted(page) {
  let answer;
  const asked = new Promise(resolve => answer = resolve);
  const headers = {'access-control-allow-origin': '*', 'access-control-allow-headers': '*'};
  await page.route('https://mail.example/documents', async route => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({status: 204, headers});
    await asked;
    await route.fulfill({status: 200, headers, contentType: 'application/json', body: '{"id":"7"}'});
  });
  await page.getByRole('link', {name: 'New draft'}).click();
  await page.getByLabel('Message').fill('Lunch on Friday');
  const answered = page.waitForResponse(reply => reply.url().endsWith('/documents') && reply.request().method() === 'POST');
  await page.getByRole('button', {name: 'Save'}).click();
  return async () => {
    answer();
    await (await answered).finished();
    // The current entry records the stack, and the covered address shows nowhere else.
    await page.waitForFunction(() => navigation.currentEntry.getState().router.stack.at(-2)[2] === '/documents/7');
  };
}
const contact = async page => {
  await page.getByRole('link', {name: 'Contact'}).click();
  await shows(page, 'Contact');
};

published('Back shows the document that a covered draft became, and Forward the contact', 'covered', source, '/', async page => {
  const answer = await drafted(page);
  await contact(page);
  await page.getByLabel('Note').fill('Call at six');
  await page.evaluate(() => scrollTo(0, 400));
  const before = await entries(page);
  await answer();
  expect(path(page)).toBe('/contact');
  expect(await page.getByLabel('Note').inputValue()).toBe('Call at six');
  expect(await page.evaluate(() => scrollY)).toBe(400);
  expect(await entries(page)).toEqual(before);

  await page.goBack();
  await shows(page, 'Document 7');
  expect(path(page)).toBe('/documents/7');
  expect(await page.getByRole('heading', {name: 'Draft'}).count()).toBe(0);
  await page.goForward();
  await shows(page, 'Contact');
  expect(path(page)).toBe('/contact');
  await page.goBack();
  await shows(page, 'Document 7');
  await page.reload();
  await shows(page, 'Document 7');
  await page.goBack();
  await shows(page, 'Inbox');
  expect(path(page)).toBe('/');
});

published('the app goes back to the document and leaves no entry of the draft', 'covered-action', source, '/', async page => {
  const answer = await drafted(page);
  await contact(page);
  const [at, length] = await entries(page);
  await answer();
  await page.getByRole('button', {name: 'Leave'}).click();
  await shows(page, 'Document 7');
  await page.waitForFunction(() => location.pathname === '/documents/7');
  expect(await entries(page)).toEqual([at - 1, length]);
  await page.goBack();
  await shows(page, 'Inbox');
});

published('a reload of the contact still goes back to the document', 'covered-reload', source, '/', async page => {
  const answer = await drafted(page);
  await contact(page);
  await answer();
  await page.reload();
  await shows(page, 'Contact');
  await page.goBack();
  await shows(page, 'Document 7');
  expect(path(page)).toBe('/documents/7');
});

published('a late save leaves a later draft alone', 'covered-late', source, '/', async page => {
  let answer = await drafted(page);
  await page.goBack();
  await shows(page, 'Inbox');
  await page.getByRole('link', {name: 'New draft'}).click();
  await page.getByLabel('Message').fill('Another');
  await contact(page);
  const reply = page.waitForResponse(reply => reply.request().method() === 'POST');
  answer().catch(() => {});
  await (await reply).finished();
  await page.goBack();
  await shows(page, 'Draft');
  expect(path(page)).toBe('/draft');
  expect(await page.getByLabel('Message').inputValue()).toBe('Another');
});
