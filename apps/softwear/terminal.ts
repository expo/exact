import { readFileSync, writeFileSync } from 'node:fs';
import { eighth, type Picture } from './jpeg';

// The program in `terminal/` grants these two, and gives them as arguments.
const [, , STORE = '', FOLDER = ''] = process.argv;

// --- Photos ---

const surface = tui.surface('photo');
const pictures = new Map<string, Picture>();
let shown: { picture: Picture; whole: boolean } | null = null;

function picture(file: string): Picture {
  let found = pictures.get(file);
  if (!found) {
    // The photos are inside the program.
    found = eighth(readFileSync(`/$ibex/${file}`));
    pictures.set(file, found);
  }
  return found;
}

function present() {
  if (!shown || !surface.geometry().visible) return;
  const { width, height, rgb } = shown.picture;
  surface.presentPixels(width, height, rgb, { mode: 'sextant', fit: shown.whole ? 'contain' : 'cover' });
}
surface.onResize(present);

export function drawPhoto(file: string, whole: boolean): { ok: boolean } {
  shown = file ? { picture: picture(file), whole } : null;
  if (shown) present();
  else surface.clear();
  return { ok: true };
}

// --- The bag, kept between visits ---

const FILE = `${FOLDER}/bag.json`;

type Kept = { bag: string[]; email: string };

export function getKept(): Kept {
  try {
    const { bag, email } = JSON.parse(readFileSync(FILE, 'utf8'));
    return {
      bag: Array.isArray(bag) ? bag.filter((l) => typeof l === 'string').slice(0, 50) : [],
      email: typeof email === 'string' ? email : '',
    };
  } catch {
    return { bag: [], email: '' };
  }
}

export function keepBag(bag: string[], email: string): { ok: boolean } {
  writeFileSync(FILE, JSON.stringify({ bag, email }));
  return { ok: true };
}

// --- The store ---

async function ask(path: string, body?: unknown): Promise<any> {
  const reply = await fetch(
    STORE + path,
    body === undefined
      ? undefined
      : { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) },
  );
  return reply.json();
}

export const getStock = (slug: string) => ask(`/api/stock/${encodeURIComponent(slug)}`);
export const checkStock = (keys: string[]) => ask('/api/stock/check', { keys });
export const getPromo = (code: string) => ask(`/api/promo/${encodeURIComponent(code)}`);
export const getOrders = (email: string) => ask(`/api/orders?email=${encodeURIComponent(email)}`);

export async function placeOrder(
  email: string,
  name: string,
  address: string,
  city: string,
  zip: string,
  shipping: string,
  promo: string,
  lines: string[],
) {
  try {
    const placed = await ask('/api/orders', { email, name, address, city, zip, shipping, promo, lines });
    // An order takes from the stock.
    tui.invalidate('getStock');
    tui.invalidate('checkStock');
    tui.invalidate('getOrders');
    return placed;
  } catch {
    return { ok: false, error: 'The store didn’t answer. Your bag is safe.', id: '' };
  }
}
