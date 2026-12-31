import { afterEach, beforeEach, expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { startStore } from './server.ts';

// Drives the built program in a pseudo-terminal of its own, against a store of its own.
const PROGRAM = process.env.SOFTWEAR_TUI ? resolve(process.env.SOFTWEAR_TUI) : '';
const COLS = 100;
const ROWS = 32;

let store: ReturnType<typeof startStore>;
let origin: string;
let home: string;
beforeEach(() => {
  store = startStore();
  origin = new URL(store.origin).origin;
  home = mkdtempSync(join(tmpdir(), 'softwear-'));
});
afterEach(async () => {
  await store.close();
  rmSync(home, { recursive: true });
});

function launch(address = origin) {
  const cells = Array.from({ length: ROWS }, () => Array(COLS).fill(' '));
  let row = 0;
  let col = 0;
  const decoder = new TextDecoder();
  let rest = '';
  // Exact moves the cursor by row and column, clears the whole screen, and otherwise prints.
  const draw = (more: string) => {
    let out = rest + more;
    // A read can end inside a sequence.
    rest = out.match(/\x1b(\[[\d;?<>]*)?$/)?.[0] ?? '';
    out = out.slice(0, out.length - rest.length);
    for (const [, params, command, plain] of out.matchAll(/\x1b\[([\d;?<>]*)[ ]?([@-~])|\x1b[^[]|([^\x00-\x1f])/gu)) {
      if (plain) {
        if (cells[row]) cells[row]![col] = plain;
        col++;
      } else if (command === 'H') {
        const [r, c] = params!.split(';').map(Number);
        row = (r || 1) - 1;
        col = (c || 1) - 1;
      } else if (command === 'J') for (const line of cells) line.fill(' ');
    }
  };
  const child = Bun.spawn([PROGRAM], {
    env: { ...process.env, API_BASE_URL: address, XDG_STATE_HOME: home, TERM: 'xterm-256color', COLORTERM: 'truecolor' },
    terminal: { cols: COLS, rows: ROWS, data: (_, bytes) => draw(decoder.decode(bytes, { stream: true })) },
  });
  const screen = () => cells.map((line) => line.join('').trimEnd()).join('\n');
  return {
    child,
    screen,
    async shows(text: string) {
      const until = Date.now() + 10_000;
      while (!screen().includes(text)) {
        if (Date.now() > until) throw new Error(`“${text}” never showed:\n${screen()}`);
        await Bun.sleep(20);
      }
    },
    press: (keys: string) => child.terminal!.write(keys),
  };
}

// After text in a field, Enter and single letters press nothing for half a second.
const paused = () => Bun.sleep(600);

test.skipIf(!PROGRAM)('an order placed with the keyboard reaches the store', async () => {
  const app = launch();
  await app.shows('46 styles');
  app.press('/');
  await app.shows('Search, such as');
  app.press('challenger');
  await app.shows('Challenger Eco-Fleece Hoodie');
  await app.shows('2 styles');
  app.press('\r');
  await app.shows('Our signature pullover');
  await paused();
  app.press('\r');
  await app.shows('Choose a size first');
  app.press('\x1b[B');
  await app.shows('in stock');
  app.press('\r');
  await app.shows('2 Bag (1)');
  app.press('2');
  await app.shows('from free shipping');
  app.press('p');
  await app.shows('WELCOME15');
  app.press('fleece10\r');
  await app.shows('10% off');
  await app.shows('$72.60');
  await paused();
  app.press('c');
  await app.shows('Checkout');
  app.press('\x06');
  await app.shows('100 Example Street');
  app.press('\x0f');
  await app.shows('Thank you');
  await app.shows('SW-10001');
  app.press('q');
  expect(await app.child.exited).toBe(0);

  const orders = await (await fetch(`${origin}/api/orders?email=shopper@example.com`)).json();
  expect(orders).toMatchObject([{ id: 'SW-10001', totalCents: 7260, lines: [{ slug: 'challenger-eco-fleece-hoodie', size: 'XS', qty: 1 }] }]);
  expect(JSON.parse(readFileSync(join(home, 'softwear/bag.json'), 'utf8'))).toEqual({ bag: [], email: 'shopper@example.com' });
});

test.skipIf(!PROGRAM)('the bag is still there after quitting, with the store offline', async () => {
  const first = launch('http://127.0.0.1:9');
  await first.shows('46 styles');
  first.press('\r');
  await first.shows('The store is offline');
  first.press('\x1b[B');
  first.press('\r');
  await first.shows('2 Bag (1)');
  first.press('q');
  await first.child.exited;

  const second = launch('http://127.0.0.1:9');
  await second.shows('2 Bag (1)');
  second.press('2');
  await second.shows('Subtotal');
  second.press('x');
  await second.shows('Nothing in here yet');
  second.press('u');
  await second.shows('Subtotal');
  second.press('q');
  await second.child.exited;
});
