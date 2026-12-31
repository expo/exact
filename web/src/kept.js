// Decides what becomes of a kept write. The rules are in engine/kept/README.md, and its tests
// compare this machine with the one there.
export const LIMIT = 256 * 1024;
const fields = 'id mutation owner place since send_until close_until request closing phase may_have attempts refusal code message reason answer seen'.split(' ');
const bytes = s => new TextEncoder().encode(s);
const copy = r => ({ ...r, refusal: r.refusal && { ...r.refusal } });
const open = phase => phase === 'Send' || phase === 'Closing';
const key = (a, b) => a.record.mutation === b.record.mutation && a.record.owner === b.record.owner;
const sure = (o, property = () => true) => o.disk.every(r => r !== null && property(r));
const could = (o, property) => o.disk.some(r => r && property(r)) || o.work && property(o.work);
const absent = o => o.disk.every(r => r === null);
const clean = o => o.work === undefined && absent(o);
const same = (a, b) => !!a && !!b && Object.keys(a).every(k => k === 'refusal'
  ? a[k] === b[k] || a[k] && b[k] && ['code', 'message', 'reason'].every(f => a[k][f] === b[k][f])
  : a[k] === b[k]);
const delay = (n, random) => {
  const half = Math.min(30000, 1000 * 2 ** Math.min(n - 1, 5)) / 2;
  return half + Math.floor(half * random);
};
function hash(s) {
  let h = 2166136261;
  for (const b of bytes(s)) h = Math.imul(h ^ b, 16777619);
  return (h >>> 0).toString(16).padStart(8, '0');
}
export function encode(r) {
  const opt = s => s === null ? '-' : `+${s}`;
  const values = { ...r, closing: opt(r.closing), answer: opt(r.answer),
    may_have: +r.may_have, seen: +r.seen, refusal: +(r.refusal !== null),
    code: r.refusal?.code ?? '', message: r.refusal?.message ?? '', reason: r.refusal?.reason ?? '' };
  const body = fields.map(k => `${k}=${Array.from(bytes(String(values[k])), b => b.toString(16).padStart(2, '0')).join('')}\n`).join('');
  return `kept:1:${hash(body)}\n${body}`;
}
export function decode(text) {
  try {
    const newline = text.indexOf('\n'), body = text.slice(newline + 1), f = new Map();
    if (newline < 0 || text.slice(0, newline) !== `kept:1:${hash(body)}` || !body.endsWith('\n')) return null;
    for (const line of body.slice(0, -1).split('\n')) {
      const at = line.indexOf('='), key = line.slice(0, at), value = line.slice(at + 1);
      if (at < 1 || f.has(key) || !/^(?:[0-9a-fA-F]{2})*$/.test(value)) return null;
      f.set(key, new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(Uint8Array.from(value.match(/../g) ?? [], h => parseInt(h, 16))));
    }
    if (fields.some(k => !f.has(k))) return null;
    const num = (key, unsigned = false) => {
      const n = Number(f.get(key));
      if (!Number.isSafeInteger(n) || String(n) !== f.get(key) || unsigned && (n < 0 || n > 4294967295)) throw 0;
      return n;
    };
    const bit = key => {
      if (f.get(key) !== '0' && f.get(key) !== '1') throw 0;
      return f.get(key) === '1';
    };
    const opt = key => {
      const s = f.get(key);
      if (s === '-') return null;
      if (!s.startsWith('+')) throw 0;
      return s.slice(1);
    };
    const r = { id: f.get('id'), mutation: f.get('mutation'), owner: f.get('owner'),
      place: num('place', true), since: num('since'), send_until: num('send_until'), close_until: num('close_until'),
      request: f.get('request'), closing: opt('closing'), phase: f.get('phase'),
      may_have: bit('may_have'), attempts: num('attempts', true),
      refusal: bit('refusal') ? { code: f.get('code'), message: f.get('message'), reason: f.get('reason') } : null,
      answer: opt('answer'), seen: bit('seen') };
    return r.id && r.mutation && ['Send', 'Closing', 'Lost', 'Done', 'Failed'].includes(r.phase)
      && (r.phase !== 'Closing' || r.closing !== null) && (r.phase !== 'Failed' || r.refusal !== null)
      && (r.phase === 'Done') === (r.answer !== null) ? r : null;
  } catch {
    return null;
  }
}

export class Machine {
  constructor() {
    this.ops = [];
    this.owner = '';
    this.now = 0;
    this.wake = null;
  }
  add(record, disk, now) {
    this.ops.push({ record: copy(record), disk: [disk], work: undefined, call: null, mark: false,
      removing: false, bare: false, told: false, hidden: false, saved: false,
      due: now, retry: now, entered: now, latest: record.since, ends: 0, failures: 0,
      state: disk ? 'Checking' : 'Sending' });
    this.ops.sort((a, b) => a.record.place - b.record.place);
  }
  phase(o, phase, now) {
    o.record.phase = phase;
    o.saved = false;
    o.due = o.retry = o.entered = now;
    o.ends = 0;
  }
  fail(o, code, now) {
    const messages = { offline: 'The request was not sent.', storage: 'This device could not save the request.', closed: 'The server did not do this and will not.' };
    o.record.refusal ??= { code, message: messages[code], reason: '' };
    this.phase(o, 'Failed', now);
  }
  stop(o, now) {
    this.phase(o, o.record.closing === null ? 'Lost' : 'Closing', now);
  }
  unmark(o) {
    o.record.attempts = o.mark.attempts;
    o.mark = false;
    o.record.may_have = false;
  }
  blocked(o) {
    return this.ops.some(p => p !== o && key(p, o)
      && (p.mark || p.call?.type === 'Request' || p.record.place < o.record.place && p.record.phase !== 'Done'
        && (open(p.record.phase) && !p.removing || could(p, r => open(r.phase)))));
  }
  start(o, type, earlier, effects) {
    o.call = { type, earlier };
    effects.push({ type: 'Start', id: o.record.id, call: type, request: type === 'Request' ? o.record.request : o.record.closing });
  }
  wants(o) {
    return !o.removing && !(o.bare && o.record.owner === this.owner);
  }
  canStore(o) {
    return o.work === undefined && !(this.wants(o) ? sure(o, r => same(r, o.record)) : absent(o))
      && (!absent(o) || !this.wants(o) || !this.ops.some(p => p.record.place < o.record.place && key(p, o) && p.removing && !clean(p)));
  }
  operations() {
    return this.ops.filter(o => !o.removing && !o.hidden && o.record.owner === this.owner).map(o => ({ record: copy(o.record), state: o.state }));
  }
  step(input, random) {
    const { now, type } = input, effects = [];
    if (type === 'Launch') {
      this.ops = [];
      this.owner = input.owner;
      this.wake = null;
      for (const [key, text] of input.records) {
        const r = decode(text);
        if (r && r.id === key) this.add(r, copy(r), now);
        else effects.push({ type: 'Unreadable', key });
      }
    }
    if (type === 'Owner' && this.owner !== input.owner) {
      this.owner = input.owner;
      for (const o of this.ops) {
        if (!o.record.seen) o.told = o.hidden = false;
        o.entered = now;
      }
    }
    if (type === 'Send') {
      const r = input.record;
      if (r.owner === this.owner && !this.ops.some(o => o.record.id === r.id || !input.queue && !o.removing
        && !o.told && !o.record.seen && o.record.mutation === r.mutation && o.record.owner === r.owner)) {
        if (bytes(r.request).length + bytes(r.closing ?? '').length > LIMIT || /[\uD800-\uDFFF]/u.test(r.owner)) {
          const o = { record: { ...r, refusal: null } };
          this.fail(o, 'storage', now);
          effects.push({ type: 'Tell', id: r.id, outcome: { type: 'Failed', failure: { ...o.record.refusal } } });
        } else this.add({ ...r, place: Math.min(4294967295, Math.max(0, ...this.ops.map(o => o.record.place)) + 1) }, null, now);
      }
    }
    const o = this.ops.find(o => o.record.id === input.id);
    if (type === 'Stored' && o && o.work !== undefined) {
      const work = o.work, first = absent(o);
      o.work = undefined;
      if (work?.phase === o.record.phase) o.saved = true;
      if (input.succeeded) {
        o.disk = [work];
        if (work !== null) o.bare = false;
        o.failures = 0;
        o.retry = now;
      } else {
        if (!o.disk.some(r => r === work || same(r, work))) o.disk.push(work);
        o.retry = now + delay(++o.failures, random);
        if (first && work && o.record.phase === 'Send') {
          this.fail(o, 'storage', now);
          o.bare = true;
        } else if (work?.phase === 'Failed' && o.record.owner === this.owner) {
          o.bare = true;
          o.retry = now;
        } else if (work === null) o.bare = false;
      }
    }
    if (type === 'Ended' && o?.call) {
      const call = o.call, end = input.end;
      o.call = null;
      if (end.type === 'Answer') {
        o.record.answer = end.answer;
        this.phase(o, 'Done', now);
      } else if (call.type === 'Closing' && end.type === 'None') this.fail(o, 'closed', now);
      else if (call.type === 'Request') {
        if (end.type === 'Refused') {
          o.record.refusal = { ...end.failure };
          if (!call.earlier) {
            o.record.may_have = false;
            this.fail(o, 'closed', now);
          } else if (o.record.phase === 'Send') this.stop(o, now);
        } else if (end.type === 'Unsent' && !call.earlier) {
          o.record.may_have = false;
          if (o.record.phase !== 'Send') this.fail(o, 'closed', now);
        }
      }
      if (o.record.phase === (call.type === 'Request' ? 'Send' : 'Closing')) o.due = now + delay(++o.ends, random);
    }
    if (type === 'Told' && o?.told) {
      o.record.seen = true;
      if (o.hidden) o.removing = true;
    }
    if (type === 'Forget') for (const o of this.ops) {
      if (o.record.mutation !== input.mutation || o.record.owner !== this.owner) continue;
      if (o.record.phase === 'Send') {
        if (o.mark) this.unmark(o);
        if (o.record.may_have) this.stop(o, now);
        else o.removing = true;
      } else if (o.record.phase === 'Closing') {
        if (now - o.entered >= 10000) o.removing = true;
      } else if (o.record.seen) o.removing = true;
      else if (o.told) o.hidden = true;
    }
    for (const o of this.ops) {
      const r = o.record;
      o.latest = Math.max(o.latest, now);
      if (now < r.since - 60000) o.latest = Math.max(o.latest, r.send_until);
      if (now < this.now) {
        o.due = Math.min(o.due, now + 30000);
        o.retry = Math.min(o.retry, now + 30000);
        o.entered = Math.min(o.entered, now);
      }
      const expired = o.latest >= r.send_until;
      if (o.mark && o.work === undefined) {
        if (sure(o, r => r.may_have) && !this.blocked(o) && !o.removing && !expired && r.owner === this.owner) {
          o.mark = false;
          this.start(o, 'Request', false, effects);
        } else this.unmark(o);
      }
      if (!o.call && !o.mark) {
        if (r.phase === 'Send' && expired && !(absent(o) && o.work !== undefined)) {
          if (r.may_have) this.stop(o, now);
          else this.fail(o, 'offline', now);
        }
        if (r.phase === 'Closing' && o.latest >= r.close_until) this.phase(o, 'Lost', now);
      }
      if (r.seen && (r.phase === 'Failed' || ['Done', 'Lost'].includes(r.phase) && this.ops.some(p =>
        p.record.place > r.place && key(p, o) && !p.removing && sure(p)))) o.removing = true;
      if (o.removing && o.call) {
        effects.push({ type: 'Cancel', id: r.id });
        o.call = null;
      }
      if (o.removing && clean(o)) continue;
      if (r.owner === this.owner && !o.removing && !o.told && !r.seen && !open(r.phase)
        && (r.phase !== 'Lost' || !o.call)
        && (r.phase === 'Failed' ? !could(o, r => r.phase !== 'Failed') : o.saved || sure(o, p => p.phase === r.phase))) {
        o.told = true;
        const outcome = r.phase === 'Done' ? { type: 'Done', answer: r.answer }
          : r.phase === 'Failed' ? { type: 'Failed', failure: { ...r.refusal } } : { type: 'Lost' };
        effects.push({ type: 'Tell', id: r.id, outcome });
      }
      if (r.owner === this.owner && !o.removing && !o.call && now >= o.due) {
        if (r.phase === 'Closing') this.start(o, 'Closing', false, effects);
        else if (r.phase === 'Send' && sure(o) && !this.blocked(o) && !o.mark) {
          if (r.may_have || o.work === undefined && now >= o.retry) {
            const earlier = r.may_have, attempts = r.attempts;
            r.attempts = Math.min(4294967295, r.attempts + 1);
            r.may_have = true;
            if (earlier || sure(o, r => r.may_have)) this.start(o, 'Request', earlier, effects);
            else o.mark = { attempts };
          }
        }
      }
      if (now >= o.retry && this.canStore(o)) {
        o.work = this.wants(o) ? copy(r) : null;
        effects.push(o.work ? { type: 'Save', record: copy(o.work) } : { type: 'Remove', id: r.id });
      }
      if (r.phase === 'Send') o.state = !sure(o) || o.mark || o.call?.type === 'Request' && !o.call.earlier ? 'Sending' : r.may_have ? 'Checking' : 'Waiting';
      else if (r.phase === 'Closing' || o.told || r.seen) o.state = r.phase;
    }
    this.ops = this.ops.filter(o => !o.removing || !clean(o));
    let wake = Infinity;
    for (const o of this.ops) {
      const r = o.record;
      if (this.canStore(o)) wake = Math.min(wake, o.retry);
      if (o.removing || !open(r.phase) || o.call || o.mark || absent(o) && o.work !== undefined) continue;
      wake = Math.min(wake, r.phase === 'Send' ? r.send_until : r.close_until);
      if (r.owner === this.owner && (r.phase === 'Closing' || sure(o) && !this.blocked(o)
        && (r.may_have || o.work === undefined))) wake = Math.min(wake, r.phase === 'Send' && !r.may_have ? Math.max(o.due, o.retry) : o.due);
    }
    if (wake !== Infinity && (wake !== this.wake || type === 'Time')) effects.push({ type: 'Wake', at: wake });
    this.wake = wake;
    this.now = now;
    return effects;
  }
}
