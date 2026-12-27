export function implementation() {
  const readers = new Set();
  function available() {
    // The browser may hide the API or withhold a controller until the person uses it.
    let devices;
    try { devices = navigator.getGamepads(); } catch { return []; }
    return pads.filter((_, i) => devices.some(pad =>
      pad?.connected && pad.mapping === 'standard' && pad.buttons[i]));
  }
  return {
    gamepadShortcuts() {
      let names = available(), seen, wake;
      function update() {
        const next = available();
        if (next.join() === names.join()) return;
        names = next;
        wake?.();
      }
      const reader = {
        [Symbol.asyncIterator]() { return this; },
        async next() {
          if (readers.has(reader) && names === seen)
            await new Promise(resolve => { wake = resolve; });
          seen = names;
          return {value: names, done: !readers.has(reader)};
        },
        return() {
          readers.delete(reader);
          removeEventListener('gamepadconnected', update);
          removeEventListener('gamepaddisconnected', update);
          wake?.();
          return {done: true};
        },
      };
      readers.add(reader);
      addEventListener('gamepadconnected', update);
      addEventListener('gamepaddisconnected', update);
      return reader;
    },
    destroy() {
      for (const reader of readers) reader.return();
    },
  };
}
