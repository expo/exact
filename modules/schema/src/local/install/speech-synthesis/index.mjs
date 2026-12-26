export function implementation(context, host = globalThis) {
  const voice = host.speechSynthesis;
  const readers = new Set();
  // How the last utterances end, for a caller that asks later. The names of the errors are those
  // of the Web Speech API.
  const ends = new Map();
  let active, began, settle, serial = 0;
  let state = {utterance: "", charIndex: 0, charLength: 0};

  function publish(utterance, charIndex = 0, charLength = 0) {
    if (state.utterance === utterance && state.charIndex === charIndex &&
        state.charLength === charLength) return;
    state = {utterance, charIndex, charLength};
    for (const reader of readers) reader.notify();
  }

  function finish(error = null) {
    active = null;
    settle({utterance: state.utterance, error});
    publish("");
  }

  function cancelSpeech() {
    if (!active) return;
    finish(began ? "interrupted" : "canceled");
    voice.cancel();
  }

  return {
    speak({text, lang, rate}) {
      if (!voice || !text || !lang) throw Error("Speech requires a voice, text and language");
      if (rate != null && !(rate >= 0.1 && rate <= 10)) throw Error("Choose a rate from 0.1 to 10");
      const u = new host.SpeechSynthesisUtterance(text);
      u.lang = lang;
      if (rate != null) u.rate = rate;
      const id = String(++serial);
      const splitsPair = i => i < text.length && (text.charCodeAt(i) & 0xfc00) === 0xdc00;
      u.onboundary = ({charIndex: start, charLength: length}) => {
        if (active !== u || !Number.isInteger(start) || !Number.isInteger(length) ||
            start < 0 || length <= 0 || start + length > text.length ||
            splitsPair(start) || splitsPair(start + length)) return;
        publish(id, start, length);
      };
      u.onstart = () => { if (active === u) began = true; };
      u.onend = () => { if (active === u) finish(); };
      u.onerror = event => { if (active === u) finish(event?.error || "synthesis-failed"); };
      cancelSpeech();
      active = u;
      began = false;
      ends.set(id, new Promise(resolve => { settle = resolve; }));
      if (ends.size > 33) ends.delete(ends.keys().next().value);
      publish(id);
      try {
        voice.speak(u);
      } catch (error) {
        u.onerror();
        throw error;
      }
      return {id};
    },
    speechSynthesisEnd({utterance}) {
      const end = ends.get(utterance);
      if (!end) throw Error("Pass the ID of one of the last utterances");
      return end;
    },
    cancelSpeech,
    speechSynthesisState() {
      let seen, wake;
      const reader = {
        [Symbol.asyncIterator]() { return this; },
        async next() {
          if (readers.has(reader) && state === seen)
            await new Promise(resolve => { wake = resolve; });
          seen = state;
          return {value: state, done: !readers.has(reader)};
        },
        notify() { wake?.(); wake = null; },
        return() {
          readers.delete(reader);
          reader.notify();
          return {done: true};
        },
      };
      readers.add(reader);
      return reader;
    },
    destroy() {
      for (const reader of readers) reader.return();
      cancelSpeech();
    },
  };
}
