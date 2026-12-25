import {expect} from 'bun:test';

const fixtures = ['leaving', 'leaving-large', 'leaving-viewport'];
const lost = ['draftNode', 'focus', 'pane', 'paneNode', 'popover', 'scroll', 'selection'];

/// A pane with a draft leaves in a turn whose last write throws. The refusal keeps the pane, and
/// later turns still remove it and bring it back.
export function leaving(add, {draft, recover, settled, developmentVerdict, modes}) {
  const run = async (page, url, mode) => {
    await page.goto(url);
    // The large page starts its script at the first press. This one changes nothing.
    await page.getByTestId('enter').click();
    await page.waitForFunction(() => !!probe.by('advance')?.onclick);
    await page.evaluate(() => probe.by('tip').showPopover());
    const before = await draft(page);
    const refuse = async () => {
      const verdict = await page.evaluate(() => {
        globalThis.pane ??= probe.by('pane');
        probe.onCountWrite(() => {
          probe.faults.push('count');
          throw Error('the last write failed');
        });
        return probe.press('leave');
      });
      developmentVerdict(mode, verdict, 'CommitRefused');
    };
    const kept = () => page.evaluate(() => ({
      pane: probe.by('pane') === pane,
      popover: !!probe.by('tip')?.matches(':popover-open'),
    }));
    await refuse();
    const after = await page.evaluate(() => probe.snapshot()), extra = await kept();
    const recovery = await recover(page, before);
    await refuse();
    expect(await page.evaluate(() => probe.faults)).toEqual(['count', 'count']);
    const shown = () => page.evaluate(() => ({
      panes: document.querySelectorAll('[data-testid=pane]').length,
      rows: [...document.querySelectorAll('[data-testid=stays]')].map(row => row.textContent),
      options: [...probe.by('choice').options].map(option => option.value).filter(Boolean),
      choice: probe.by('choice').value,
      draft: probe.by('draft')?.value,
    }));
    // The refused rows and the accepted ones have the same keys here.
    const moved = await page.evaluate(() => {
      const observer = new MutationObserver(() => {});
      observer.observe(document.body, {childList: true, subtree: true});
      probe.press('leave');
      const records = observer.takeRecords();
      observer.disconnect();
      const taken = new Set(records.flatMap(record => [...record.removedNodes]));
      return records.flatMap(record => [...record.addedNodes]).filter(node => taken.has(node)).length;
    });
    await settled(page);
    const left = await shown();
    await page.evaluate(() => probe.press('enter'));
    await settled(page);
    const entered = await shown();
    const agrees = (actual, expected) => JSON.stringify(actual) === JSON.stringify(expected);
    return {before, after, extra: {
      ...extra,
      recovery: recovery.fromSavedCount,
      moved: moved === 0,
      left: agrees(left, {panes: 0, rows: ['two'], options: ['b', 'c'], choice: 'c'}),
      entered: agrees(entered,
        {panes: 1, rows: ['one', 'two'], options: ['a', 'b'], choice: '', draft: 'typed draft'}),
    }, detail: {moved, left, entered}};
  };
  for (const fixture of fixtures) {
    const name = `a refused patch keeps the pane that leaves: ${fixture}`;
    add(name, fixture, run);
    add(name + ' rejects a removal by the refused patch', fixture, run, modes, {
      from: 'catch(error){for(let [node,parent]of gone)', to: 'catch(error){dropGone();for(let [node,parent]of gone)',
      // The others paint the pane again at once: for the blur of the draft or for the window's size.
      failures: fixture === 'leaving-large' ? [...lost, 'value'] : lost,
    });
  }
  add('a refused patch returns the pane to its list region', 'leaving-viewport', run, modes, {
    from: 'owner._slots?.set(key,node);', to: '',
    failures: ['draftNode', 'entered', 'left', 'pane', 'paneNode', 'popover', 'scroll', 'selection'],
  });
}
