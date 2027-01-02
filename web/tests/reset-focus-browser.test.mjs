import {expect, test} from 'bun:test';
import {resolve} from 'node:path';
import {publishedPage, withBrowserApp} from './support/browser.mjs';

// The signed-in part has tabs, and the page for signing in is a root beside them.
const source = `routes nav:
  tab today "/"
  tab saved "/saved"
  welcome "/welcome":
    code "/code"
component App:
  action enter:
    nav = reset(nav, path("today"))
  action ask:
    nav = push(nav, path("code"))
  action leave:
    nav = reset(nav, path("welcome"))
  action choose(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=\`\${top(nav).id}\`:
      for e in stack(nav) key=e.id:
        column navigationKey=\`\${e.id}\`:
          header:
            h1 e.name
          if e.name == "welcome":
            button "Enter" press=enter
            button "Ask" press=ask
          if e.name == "code":
            button "Enter here" press=enter
          if e.name == "today":
            button "Leave" press=leave
      if nav.tab != "welcome":
        row role="tablist":
          button "Today" role="tab" aria-selected=(nav.tab == "today") press=choose("today")
          button "Saved" role="tab" aria-selected=(nav.tab == "saved") press=choose("saved")
`;

test('a reset moves the focus to the heading of its page, and a tab keeps it', async () => {
  await withBrowserApp('reset-focus', async (app, browser) => {
    await Bun.write(resolve(app, 'app.json'), JSON.stringify({app: {id: 'org.exact.desk', name: 'Desk'}}));
    await Bun.write(resolve(app, 'app.contract'), source);
    const page = await publishedPage(app, resolve(app, 'site'), browser);
    const press = async (name, expected) => {
      await page.getByText(name, {exact: true}).click();
      // The focus moves in the frame after the change.
      expect(await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => {
        const {localName, textContent} = document.activeElement;
        done(`${localName} ${localName === 'body' ? '' : textContent}`);
      })))), name).toBe(expected);
    };
    await press('Saved', 'button Saved');
    await press('Today', 'button Today');
    await press('Leave', 'h1 welcome');
    await press('Enter', 'h1 today');
    await press('Leave', 'h1 welcome');
    await press('Ask', 'h1 code');
    await press('Enter here', 'h1 today');
  });
}, 60000);
