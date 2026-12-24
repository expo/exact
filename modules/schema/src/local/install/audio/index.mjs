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
  let audio, active, start, generation = 0, take = 0, duration = 0;
  function stopTransport() {
    generation++;
    active?.stop();
    active = null;
    audio?.close();
    audio = null;
    take = duration = 0;
  }
  return {
    async scheduleSounds(args, call) {
      const frames = mix(args);
      if (audio?.state !== "running" && host.navigator?.userActivation?.isActive === false)
        throw Error("Start playback from a button press");
      const ticket = ++generation;
      audio ??= new host.AudioContext();
      try {
        await audio.resume();
        if (ticket !== generation || call?.signal?.aborted) throw Error("Take cancelled");
      } catch (error) {
        if (!active && ticket === generation) stopTransport();
        throw error;
      }
      const source = audio.createBufferSource();
      source.buffer = audio.createBuffer(1, frames.length, 48000);
      source.buffer.getChannelData(0).set(frames);
      source.connect(audio.destination);
      source.onended = () => {
        if (source !== active) return;
        active = null;
        if (ticket === generation) {
          audio.close();
          audio = null;
        }
      };
      active?.stop();
      active = source;
      take = ticket;
      duration = args.durationMs;
      start = audio.currentTime + 0.02;
      source.start(start);
      return take;
    },
    transportTime() {
      const ms = active ? Math.max(0, (audio.currentTime - start) * 1000) : duration;
      return {take, timeMs: Math.min(ms, duration)};
    },
    stopTransport,
    destroy: stopTransport,
  };
}
