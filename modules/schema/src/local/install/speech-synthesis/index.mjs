export function implementation(context, host = globalThis) {
  const voice = host.speechSynthesis;
  const readers = new Set();
  // How the last utterances end, for a caller that asks later. The names of the errors are those
  // of the Web Speech API.
  const ends = new Map();
  const pending = new Map();
  let serial = 0;
  let state = {utterance: "", charIndex: 0, charLength: 0, paused: false};

  function publish(utterance, charIndex = 0, charLength = 0, paused = false) {
    if (state.utterance === utterance && state.charIndex === charIndex &&
        state.charLength === charLength && state.paused === paused) return;
    state = {utterance, charIndex, charLength, paused};
    for (const reader of readers) reader.notify();
  }

  function finish(id, error = null) {
    const request = pending.get(id);
    if (!request) return;
    pending.delete(id);
    const end = {utterance: id, error};
    request.settle(end);
    ends.set(id, request.answer);
    if (ends.size > 32) ends.delete(ends.keys().next().value);
    if (!pending.size) publish("");
  }

  function cancelSpeech() {
    if (!pending.size) return;
    for (const [id, request] of pending) finish(id, request.began ? "interrupted" : "canceled");
    voice.cancel();
    if (voice.paused) voice.resume();
  }

  function control(id, action) {
    if (!pending.has(id) || state.utterance !== id) return false;
    voice[action]();
    return true;
  }

  function speak({text, lang, rate, queue}) {
    if (!voice || !text || !lang) throw Error("Speech requires a voice, text and language");
    if (rate != null && !(rate >= 0.1 && rate <= 10)) throw Error("Choose a rate from 0.1 to 10");
    const u = new host.SpeechSynthesisUtterance(text);
    u.lang = lang;
    if (rate != null) u.rate = rate;
    const id = String(++serial);
    const splitsPair = i => i < text.length && (text.charCodeAt(i) & 0xfc00) === 0xdc00;
    u.onboundary = ({charIndex: start, charLength: length}) => {
      if (state.paused || !pending.has(id) || state.utterance !== id || !Number.isInteger(start) || !Number.isInteger(length) ||
          start < 0 || length <= 0 || start + length > text.length ||
          splitsPair(start) || splitsPair(start + length)) return;
      publish(id, start, length);
    };
    u.onstart = () => {
      const request = pending.get(id);
      if (!request || request.began) return;
      request.began = true;
      publish(id);
    };
    const report = paused => {
      if (pending.has(id) && state.utterance === id)
        publish(id, state.charIndex, state.charLength, paused);
    };
    u.onpause = () => report(true);
    u.onresume = () => report(false);
    u.onend = () => finish(id);
    u.onerror = event => finish(id, event?.error || "synthesis-failed");
    if (!queue) cancelSpeech();
    const request = {began: false};
    request.answer = new Promise(resolve => { request.settle = resolve; });
    pending.set(id, request);
    try {
      voice.speak(u);
    } catch (error) {
      u.onerror();
      throw error;
    }
    return {id};
  }

  return {
    speak,
    enqueueSpeech: args => speak({...args, queue: true}),
    pauseSpeech: ({id}) => control(id, "pause"),
    resumeSpeech: ({id}) => control(id, "resume"),
    speechSynthesisEnd({utterance}) {
      const end = pending.get(utterance)?.answer ?? ends.get(utterance);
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
