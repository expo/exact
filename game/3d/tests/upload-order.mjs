// A WriteBuffer on the wire: its tag, the buffer's handle, the offset and the payload's range.
const WRITE = 28;
const TAG = 10;

/** Compares a page's frame with the native one, without their checksums. A page writes the pass
 * uniforms before an adjacent upload of poses, so that the upload shares the draw's submission.
 * Such a pair of writes may be exchanged. Every other byte must be equal. */
export function sameFrame(page, native) {
  if (page.length !== native.length) return false;
  const a = page.slice(0, -8), b = native.subarray(0, -8), words = new DataView(a.buffer);
  const write = at => at >= 0 && at + WRITE <= a.length && words.getUint32(at, true) === TAG;
  for (let at = 0; at < a.length; at++) {
    if (a[at] === b[at]) continue;
    // Two writes to different buffers first differ in the index of the handle, after the tag.
    const start = [4, 5, 6, 7].map(skip => at - skip).find(from => write(from) && write(from + WRITE)
      && a.subarray(from, from + WRITE).every((byte, n) => byte === b[from + WRITE + n])
      && a.subarray(from + WRITE, from + 2 * WRITE).every((byte, n) => byte === b[from + n]));
    if (start === undefined) return false;
    a.set(b.subarray(start, start + 2 * WRITE), start);
  }
  return true;
}
