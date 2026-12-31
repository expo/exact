// The page's part of conversion (LLP 1183.007 L6), fetched with a person's first GLB.
const BYTES = GLB_BYTES, SECONDS = GLB_SECONDS;

/** Converts GLBs until `session` aborts, the latest for each place. A converted model comes back as
 * it is, and a call with no file only ends the place's conversion. Each GLB has a worker of its own,
 * which ends with it: a module keeps the most memory it has held. */
export function converter(session) {
  const turns = new Map();
  const closed = () => Error('session closed; fix: open a new game');
  session.addEventListener('abort', () => { for (const stop of turns.values()) stop(closed()); });
  return async (place, glb) => {
    turns.get(place)?.(Error('another load or an unload took this place before the model was on the device'));
    if (session.aborted) throw closed();
    if (!glb || new TextDecoder().decode(glb.slice(0, 8)) === 'EXASBND1') return glb;
    if (glb.byteLength > BYTES) throw Error(`the file has ${glb.byteLength} bytes, and this page takes ${BYTES}; fix: choose a smaller file, or raise \`file_bytes\` under \`glb\` in page.mjs`);
    const worker = new Worker(new URL('./convert-worker.mjs', import.meta.url), { type: 'module' });
    const { promise, resolve, reject } = Promise.withResolvers();
    let timer;
    turns.set(place, reject);
    worker.onerror = event => {
      event.preventDefault();
      reject(Error('the model converter did not load; fix: serve convert-worker.mjs beside host.mjs'));
    };
    worker.onmessage = ({ data }) => {
      if (data.ready) timer = setTimeout(reject, SECONDS * 1000, Error(`the model took more than ${SECONDS} s to convert; fix: export a smaller model, or raise \`seconds\` under \`glb\` in page.mjs`));
      else if (data.error) reject(Error(data.error));
      else resolve(data.file);
    };
    worker.postMessage(glb, [glb]);
    try {
      return await promise;
    } finally {
      clearTimeout(timer);
      worker.terminate();
      if (turns.get(place) === reject) turns.delete(place);
    }
  };
}
