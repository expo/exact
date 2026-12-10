// `perf render` (agent-render.mjs, LLP 1144 D10): the CLI's table, `expect render`'s counts over a reply of known rows,
// the step's words, and the session's request on iOS and its refusal elsewhere.
import { test, expect } from 'bun:test';
import { open } from './agent-session.mjs';
import { render } from './agent-inspect.mjs';
import { expectRender, renderExpectation, renderRefusal, renderStep } from './agent-render.mjs';

const columns = ['kind', 'place', 'node', 'top', 'height', 'count', 'shown', 'pixels'];
// A bar's filter fixed over a scroller whose content has two rounded clips shown and one below the port, a mask, and
// a mask no node holds below the port
const reply = {
  mounted: 40,
  layers: 30,
  bounds: 9_000_000,
  features: { mask: [1, 300_000], group: [0, 0], shadow: [0, 0], corner: [2, 500_000], filter: [1, 60_000], rasterize: [0, 0], material: [0, 0] },
  private: { backdrop: [0, 0], portal: [0, 0] },
  columns,
  rows: [
    ['filter', 'fixed', 'bar', 0, 60, 1, 1, 60_000],
    ['corner', 'content', 'card', 16, 148, 1, 1, 400_000],
    ['mask', 'content', 'faded', 180, 100, 1, 1, 300_000],
    ['corner', 'content', 'avatar', 200, 40, 1, 1, 100_000],
    ['corner', 'content', 'card-below', 2000, 148, 1, 0, 0],
    ['mask', 'content', '', 2400, 20.5, 2, 0, 0],
  ],
  scroller: 'feed',
  offset: 0,
  ms: 1.23,
};

test('the text names the counts, each kind, and the rows with the most pixels first', () => {
  expect(render('perf', reply)).toBe(
    [
      '40 layers mounted, 30 shown over 9,000,000 px · content of feed at 0 pt · read in 1.23 ms',
      'kind       layers   pixels',
      'mask            1  300,000',
      'group           0        0',
      'shadow          0        0',
      'corner          2  500,000',
      'filter          1   60,000',
      'rasterize       0        0',
      'material        0        0',
      'backdrop        0        0',
      'portal          0        0',
      '',
      'rows with the most pixels (6 of 6; --json lists them all):',
      'kind    place    node         shown   pixels  y (pt)',
      'corner  content  card        1 of 1  400,000  16 to 164',
      'mask    content  faded       1 of 1  300,000  180 to 280',
      'corner  content  avatar      1 of 1  100,000  200 to 240',
      'filter  fixed    bar         1 of 1   60,000  0 to 60',
      'mask    content  (no node)   0 of 2        0  2400 to 2420.5',
      'corner  content  card-below  0 of 1        0  2000 to 2148',
    ].join('\n'),
  );
  const unfollowed = render('perf', { ...reply, scroller: undefined, rows: [], private: { backdrop: 'unavailable', portal: 'unavailable' }, loading: 2, moving: true, rastering: 3 });
  expect(unfollowed.split('\n')[0]).toBe(
    '40 layers mounted, 30 shown over 9,000,000 px · no scroller followed: every row is fixed · read in 1.23 ms · 2 pictures still loading · still moving · 3 paragraphs still rastering',
  );
  expect(unfollowed).toContain('backdrop   unavailable');
  expect(unfollowed).not.toContain('rows with the most pixels');
});

test('expect render counts the layers a kind shows, in a scroller and outside named nodes, or their pixels', () => {
  const holds = st => renderExpectation(reply, { compare: '==', ...st });
  // The clip below the port is mounted, not shown
  expect(holds({ kind: 'corner', value: 2 })).toBeNull();
  expect(holds({ kind: 'corner', compare: '<=', value: 1 })).toBe('expected corner layers shown <= 1; found 2 layers over 500,000 px: card (1 shown, 400,000 px), avatar (1 shown, 100,000 px)');
  expect(holds({ kind: 'corner', scroller: 'feed', except: ['avatar'], value: 1 })).toBeNull();
  expect(holds({ kind: 'corner', scroller: 'feed', except: ['avatar', 'card'], value: 0 })).toBeNull();
  expect(holds({ kind: 'corner', scroller: 'feed', except: ['avatar'], value: 0 })).toBe('expected corner layers shown in "feed"\'s content except "avatar" == 0; found 1 layer over 400,000 px: card (1 shown, 400,000 px)');
  expect(holds({ kind: 'corner', compare: '<=', value: 3 })).toBeNull();
  expect(holds({ kind: 'corner', pixels: true, compare: '<=', value: 500_000 })).toBeNull();
  expect(holds({ kind: 'corner', pixels: true, compare: '<=', value: 499_999 })).toMatch(/^expected corner pixels <= 499,999; found 2 layers over 500,000 px/);
  // The bar is fixed: a scroller's content leaves it out
  expect(holds({ kind: 'filter', value: 1 })).toBeNull();
  expect(holds({ kind: 'filter', scroller: 'feed', value: 0 })).toBeNull();
  expect(holds({ kind: 'group', value: 0 })).toBeNull();
  // A budget read before the screen settled holds nothing, however it compares
  expect(renderExpectation({ ...reply, loading: 1, rastering: 2 }, { kind: 'group', compare: '==', value: 0 })).toBe(
    'the screen did not settle, so its inventory holds no budget: 1 picture still loading, 2 paragraphs still rastering',
  );
  expect(renderExpectation({ ...reply, moving: true }, { kind: 'group', compare: '==', value: 0 })).toMatch(/: still moving$/);
  expect(renderExpectation({ ...reply, private: { backdrop: 'unavailable' } }, { kind: 'backdrop', compare: '==', value: 0 })).toBe(
    'this build cannot tell backdrop layers, which only a development build names',
  );
  const many = { ...reply, rows: Array.from({ length: 7 }, (_, i) => ['mask', 'content', `p${i}`, i * 20, 20, 1, 1, 100 * (i + 1)]) };
  expect(renderExpectation(many, { kind: 'mask', compare: '==', value: 0 })).toBe(
    'expected mask layers shown == 0; found 7 layers over 2,800 px: p6 (1 shown, 700 px), p5 (1 shown, 600 px), p4 (1 shown, 500 px), p3 (1 shown, 400 px), p2 (1 shown, 300 px), and 2 more nodes',
  );
});

test('the step takes a scroller, quoted as tree takes a target, and refuses other words', async () => {
  const asked = [];
  const s = { host: 'ios', render: async options => (asked.push(options), reply) };
  await renderStep(s, 'perf render');
  await renderStep(s, 'perf render --scroller feed');
  await renderStep(s, 'perf render --scroller "Status --json cards"');
  await renderStep(s, 'perf render --scroller "the \\"best\\" cards"');
  expect(asked).toEqual([{}, { scroller: 'feed' }, { scroller: 'Status --json cards' }, { scroller: 'the "best" cards' }]);
  for (const line of ['perf render feed', 'perf render --scroller', 'perf render --scroller "Status cards', 'perf render --scroller "feed'])
    await expect(renderStep(s, line)).rejects.toThrow('perf render [--scroller <target>]');
  await expect(renderStep(s, 'perf render --json')).rejects.toThrow('--json is a flag of the drive');
  // A test's step asks for its scroller's content
  expect(await expectRender(s, { kind: 'filter', scroller: 'feed', compare: '==', value: 0 })).toBeNull();
  expect(asked.at(-1)).toEqual({ scroller: 'feed' });
});

test('the session asks iOS for the inventory, a scroller by its view id or page, and refuses other hosts by name', async () => {
  const asked = [];
  const ask = async req => {
    asked.push(req);
    if (req.op === 'tree') return { nodes: [{ id: 7, props: { testId: 'feed' } }] };
    return req.op === 'perf' ? reply : {};
  };
  const phone = await open({ host: 'ios', device: true }, { openDevice: async () => ({ host: 'ios', ask, close: async () => {} }) });
  expect(await phone.render()).toBe(reply);
  await phone.render({ scroller: 'feed' });
  await phone.render({ scroller: 'page' });
  expect(asked.filter(r => r.op === 'perf')).toEqual([{ op: 'perf', render: true }, { op: 'perf', render: true, scroller: 7 }, { op: 'perf', render: true, scroller: 'page' }]);
  const web = await open({ host: 'ios', device: true }, { openDevice: async () => ({ host: 'web', ask, close: async () => {} }) });
  const before = asked.length;
  await expect(web.render()).rejects.toThrow("perf render: the render inventory counts UIKit's layers, on iOS (`agent ios \"perf render\"`); a browser composites its own layers, which Chrome DevTools' Layers panel lists");
  expect(asked.length).toBe(before);
  for (const host of ['android', 'macos', 'host', 'linux', 'windows']) expect(renderRefusal(host)).toContain('`agent ios "perf render"`');
  expect(renderRefusal('macos')).toContain('Instruments times its frames');
  expect(renderRefusal('linux')).toContain('no Core Animation layers to count');
  expect([renderRefusal('ios'), renderRefusal('host-ios')]).toEqual([null, null]);
});
