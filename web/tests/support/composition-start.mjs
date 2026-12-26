import {expect, test} from 'bun:test';

/** `compositionstart` with an input method that Chromium runs itself. */
export function registerCompositionStart({compose, drive, engineBrowser, field, mode, publish, text}) {
  const source = (tag, attributes = '') => `component App:
  state draft = ""
  state heard = ""
  state busy = false
  action begin(value: string, e: CompositionEvent):
    busy = true
    heard = heard + "[start " + value + "|" + e.data + "]"
  action edit(value: string, e: InputEvent):
    draft = value
    heard = heard + "[" + value + (e.isComposing ? "*" : "") + "]"
  action finish(value: string, e: CompositionEvent):
    busy = false
    heard = heard + "[end " + value + "|" + e.data + "]"
  view:
    column:
      ${tag} value=draft input=edit compositionstart=begin compositionend=finish${attributes} aria-label="Draft" testId="field"
      button "Other" testId="other"
      text heard testId="heard"
      text (busy ? "busy" : "idle") testId="busy"
`;
  const heard = async (publication, run, ...options) => {
    let result;
    await drive(engineBrowser('chromium'), publication, async page => { result = await run(page); }, ...options);
    return result;
  };
  const read = async page => [await text(page, 'heard'), await text(page, 'busy'), await field(page).inputValue()];

  for (const tag of ['input', 'textarea']) test(`4 ${mode} ${tag} compositionstart runs once before the first composing input`, async () => {
    const run = async page => {
      const cdp = await page.context().newCDPSession(page);
      await field(page).focus();
      await compose(cdp, 'か');
      await compose(cdp, 'かな');
      expect(await text(page, 'busy')).toBe('busy');
      await cdp.send('Input.insertText', {text:'仮名'});
      await field(page).selectText();
      await compose(cdp, 'x');
      await compose(cdp, '');
      return read(page);
    };
    const publication = publish('start-' + tag, mode, source(tag));
    const expected = ['[start |][か*][かな*][仮名*][end 仮名|仮名][start 仮名|仮名][x*][*][end |]', 'idle', ''];
    expect(await heard(publication, run)).toEqual(expected);
    // A start with each edit of a composition fails the same check.
    const repeated = await heard(publication, run, html =>
      html.replaceAll("addEventListener('compositionstart',e=>begin", "addEventListener('beforeinput',e=>e.isComposing&&begin"));
    expect(repeated).not.toEqual(expected);
  });

  test(`4 ${mode} compositionstart is followed by an end when the field is left`, async () => {
    const run = (leave, attributes) => heard(publish('start-' + leave, mode, source('input', attributes)), async page => {
      const cdp = await page.context().newCDPSession(page);
      await field(page).focus();
      await compose(cdp, 'か');
      if (leave === 'focus') await page.getByTestId('other').focus();
      else await page.waitForTimeout(100);
      return read(page);
    });
    expect((await run('focus'))[1]).toBe('idle');
    expect(await run('disabled', ' disabled=busy')).toEqual(['[start |][end |]', 'idle', '']);
    expect(await run('readonly', ' readonly=busy')).toEqual(['[start |][*][end |]', 'idle', '']);
  });

  test(`4 ${mode} a composition that is open when the page gets ready has its start first`, async () => {
    await drive(engineBrowser('chromium'), publish('start-input', mode, source('input')), async page => {
      expect(await text(page, 'heard')).toBe('[start |][か*]');
      await page.evaluate(() => {
        const n = document.querySelector('[data-testid=field]');
        n.dispatchEvent(new CompositionEvent('compositionend', {bubbles:true, data:'か'}));
      });
      expect(await read(page)).toEqual(['[start |][か*][end か|か]', 'idle', 'か']);
    }, null, page => page.addInitScript(() => {
      // Compose as soon as the parser adds the field, before the page's module runs.
      new MutationObserver((_, observer) => {
        const n = document.querySelector('[data-testid=field]');
        if (!n) return;
        observer.disconnect();
        n.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true, data:''}));
        n.value = 'か';
        n.dispatchEvent(new InputEvent('input', {bubbles:true, data:'か', isComposing:true}));
      }).observe(document, {childList:true, subtree:true});
    }));
  });
}
