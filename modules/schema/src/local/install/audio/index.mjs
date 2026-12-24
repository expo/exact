function mix({durationMs, samples, cues}) {
  if (!Number.isInteger(durationMs) || durationMs < 1 || durationMs > 10000 ||
      !samples.length || samples.length > 16 || !cues.length || cues.length > 128 ||
      samples.reduce((n, sample) => n + sample.length, 0) > 128000)
    throw RangeError("Check the take duration, sample bank and cue count");
  const bank = samples.map(sample => {
    const bytes = atob(sample);
    if (!bytes.length || bytes.length % 2 || btoa(bytes) !== sample)
      throw TypeError("Use base64 mono PCM16 at 48 kHz");
    const pcm = new DataView(Uint8Array.from(bytes, c => c.charCodeAt(0)).buffer);
    return Float32Array.from({length: bytes.length / 2}, (_, i) => pcm.getInt16(i * 2, true) / 32768);
  });
  const frames = new Float32Array(durationMs * 48);
  for (const {sample, atMs, gain} of cues) {
    const sound = bank[sample];
    const start = Math.round(atMs * 48);
    if (!Number.isInteger(sample) || !sound || !(atMs >= 0 && start + sound.length <= frames.length) ||
        !(gain >= 0 && gain <= 1)) throw RangeError("Check the cue index, time and gain");
    for (let i = 0; i < sound.length; i++) frames[start + i] += sound[i] * Math.fround(gain);
  }
  return frames.map(value => Math.max(-1, Math.min(1, value)));
}

export function implementation(context, host = globalThis) {
  let audio, active, start, issued = 0, pending = 0, take = 0, duration = 0;
  function closeIfIdle() {
    if (active || pending) return;
    audio?.close();
    audio = null;
  }
  function stopTransport() {
    pending = 0;
    active?.stop();
    active = null;
    closeIfIdle();
    take = duration = 0;
  }
  return {
    async scheduleSounds(args, call) {
      const frames = mix(args);
      if (audio?.state !== "running" && host.navigator?.userActivation?.isActive === false)
        throw Error("Start playback from a button press");
      audio ??= new host.AudioContext();
      const ticket = ++issued;
      pending = ticket;
      try {
        await audio.resume();
        if (ticket !== pending || call?.signal?.aborted) throw Error("Take cancelled");
        const source = audio.createBufferSource();
        source.buffer = audio.createBuffer(1, frames.length, 48000);
        source.buffer.getChannelData(0).set(frames);
        source.connect(audio.destination);
        source.onended = () => {
          if (source !== active) return;
          active = null;
          closeIfIdle();
        };
        const when = audio.currentTime + 0.02;
        source.start(when);
        active?.stop();
        active = source;
        start = when;
        take = ticket;
        duration = args.durationMs;
        return take;
      } finally {
        if (pending === ticket) pending = 0;
        closeIfIdle();
      }
    },
    transportTime() {
      const ms = active ? Math.max(0, (audio.currentTime - start) * 1000) : duration;
      return {take, timeMs: Math.min(ms, duration)};
    },
    stopTransport,
    destroy: stopTransport,
  };
}
