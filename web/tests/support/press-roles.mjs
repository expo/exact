import {expect, test} from 'bun:test';
import {once} from './differential.mjs';

const widgets = `component App:
  state log = ""
  state second = false
  state kind = "row"
  action choose(value: string):
    log = log + value
  action count(event: MouseEvent):
    log = log + event.detail.toString()
  action move(key: string):
    if key == "ArrowDown":
      second = true
      kind = "button"
      focus("two")
    if key == "Enter":
      log = log + "K"
      if !second:
        preventDefault()
  action plain(key: string):
    log = log + "H"
  view:
    column:
      box role="button" id="add" press=count:
        text "Add"
      text "More" role="link" press=choose("L") id="more"
      column role="listbox" aria-label="Fruits" keydown=move:
        row role="option" id="one" tabindex=(second ? -1 : 0) press=choose("A"):
          text "Apple"
        text "Banana" role="option" id="two" tabindex=(second ? 0 : -1) press=choose("B")
      row role="option" id="parent" press=choose("R"):
        button "Edit" id="edit" press=choose("E")
      text "Open" role="treeitem" id="branch" tabindex=-1 keydown=plain press=choose("T")
      text "Toggle" role="switch" id="toggle" tabindex=-1 press=choose("S")
      text "Check" role="checkbox" id="check" press=choose("C")
      text "Unavailable" role="button" aria-disabled=true id="off" press=choose("D")
      text "Live" role=kind id="live" press=choose("V")
      text log testId="log"
`;

export function registerPressRoles(publish, visit) {
  for (const dev of [false, true]) {
    test(`widget presses follow focused keys and respect authored handlers (dev=${dev})`, async () => {
      const html = publish('widget-keys-' + dev, widgets, dev);
      await visit(html, async (page, url) => {
        await page.goto(url.href);
        const log = () => page.getByTestId('log').textContent();
        const key = name => page.keyboard.press(name);
        const tab = async id => {
          await key('Tab');
          expect(await page.evaluate(() => document.activeElement.id)).toBe(id);
        };
        const liveIndex = () => page.locator('#live').getAttribute('tabindex');
        expect(await liveIndex()).toBeNull();
        await tab('add');
        await page.keyboard.down('Enter');
        await page.keyboard.down('Enter');
        await page.keyboard.up('Enter');
        expect(await log()).toBe('0');
        await page.evaluate(() => {
          window.addEventListener('keydown', event => window.canceled = event.defaultPrevented, {once:true});
        });
        await key('Space');
        expect(await page.evaluate(() => window.canceled)).toBe(true);
        expect(await log()).toBe('00');
        for (const chord of ['Control+Enter', 'Meta+Enter', 'Alt+Enter']) await key(chord);
        for (const flags of [{isComposing:true}, {keyCode:229}]) {
          await page.locator('#add').dispatchEvent('keydown', {key:'Enter', ...flags});
        }
        await tab('more');
        await key('Space');
        expect(await log()).toBe('00');
        await key('Enter');
        await tab('one');
        await key('Enter');
        expect(await log()).toBe('00LK');
        await key('ArrowDown');
        expect(await page.evaluate(() => document.activeElement.id)).toBe('two');
        await key('Enter');
        expect(await log()).toBe('00LKKB');
        expect(await liveIndex()).toBe('0');
        expect(await page.locator('#parent').getAttribute('tabindex')).toBeNull();
        await tab('edit');
        await key('Enter');
        await page.locator('#edit').click();
        expect(await log()).toBe('00LKKBEE');
        await tab('check');
        await page.locator('#branch').press('Enter');
        expect(await log()).toBe('00LKKBEEHT');
        await page.locator('#off').click({force:true});
        await page.locator('#off').press('Enter');
        expect(await log()).toBe('00LKKBEEHTDD');
      });
      const seeded = once(html, 'root.addEventListener("keydown",press)', '');
      await visit(seeded, async (page, url) => {
        await page.goto(url.href);
        await page.locator('#add').press('Enter');
        expect(await page.getByTestId('log').textContent()).toBe('');
      });
    });
  }
}
