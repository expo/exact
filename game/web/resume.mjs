export const RESUME = `if (options.resume !== undefined) {
  const slot = options.resume, bytes = away ? slot?.bytes : slot;
  if (away && (!Number.isSafeInteger(slot?.wall) || slot.wall < 0)) throw Error('invalid resume; fix: pass the { bytes, wall } pair from save()');
  if (Array.isArray(bytes)) {
    for (const n of bytes) if (!Number.isInteger(n) || n < 0 || n > 255) throw Error('invalid resume byte; fix: pass integers from 0 to 255 from save()');
  } else if (!(bytes instanceof Uint8Array)) throw Error('invalid resume; fix: pass the bytes from save()');
  put(bytes);
  invoke('load');
  invoke('resume_live');
  if (away) options.stored = { resume: slot };
}`;
