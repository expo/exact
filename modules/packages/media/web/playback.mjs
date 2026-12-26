// `playbackLevel(id)` of `@exact/media`: how loud a playing `audio` is at the moment that is heard.
// It decodes the sound's file beside the player and looks the peak up at the player's time. The
// player keeps its own output: through Web Audio it would fall silent without a running
// `AudioContext`, and WebKit plays an 8 kHz file in silence there.

export const PACKAGE_ID = "@exact/media";
export const SLICE_NAME = "playback";
export const MAX_SECONDS = 10 * 60;
const RATE = 16000;
const PEAKS_PER_SECOND = 100;
const PERIOD_MS = 60;

function unavailable(message) {
  return Object.assign(new Error(`playbackLevel ${message}`), {code: "Unavailable"});
}

async function peaksOf(source, seconds, signal) {
  // A browser cannot tell the length of its own recording before it has played it.
  if (seconds > MAX_SECONDS && !(seconds === Infinity && source.startsWith("blob:")))
    throw unavailable(`reads a sound of at most ${MAX_SECONDS / 60} minutes, and no live stream`);
  let decoded;
  try {
    const response = await fetch(source, {signal});
    if (!response.ok) throw Error(response.status);
    decoded = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(await response.arrayBuffer());
  } catch (cause) {
    throw unavailable(`could not read ${source}. Another site has to allow it with CORS (${cause.message})`);
  }
  const size = RATE / PEAKS_PER_SECOND;
  const peaks = new Float32Array(Math.ceil(decoded.length / size));
  for (let channel = 0; channel < decoded.numberOfChannels; channel++) {
    const samples = decoded.getChannelData(channel);
    for (let i = 0; i < samples.length; i++) {
      const at = (i / size) | 0, value = Math.abs(samples[i]);
      if (value > peaks[at]) peaks[at] = value;
    }
  }
  return peaks;
}

/** The peak of the last period before the player's time, at the element's own volume. */
function levelAt(sound, peaks) {
  const end = (sound.currentTime * PEAKS_PER_SECOND) | 0;
  let peak = 0;
  for (let i = end - Math.ceil((PERIOD_MS / 1000) * PEAKS_PER_SECOND * sound.playbackRate) + 1; i <= end; i++)
    peak = Math.max(peak, peaks[i] ?? 0);
  return Math.min(1, peak) * sound.volume;
}

export function createPlaybackSession(context = {}) {
  async function* playbackLevel({signal, options: {id}}) {
    let source, peaks, failure, last;
    while (!signal.aborted) {
      const sound = (context.root ?? document).querySelector(`audio#${CSS.escape(id)}`);
      let level = 0;
      if (sound && !sound.paused && !sound.ended && sound.readyState) {
        if (source !== sound.currentSrc) {
          source = sound.currentSrc;
          peaks = failure = undefined;
          const read = source;
          peaksOf(read, sound.duration, signal).then(
            value => { if (read === source) peaks = value; },
            error => { if (read === source) failure = error; });
        }
        if (failure) throw failure;
        if (peaks && !sound.muted) level = levelAt(sound, peaks);
      }
      if (level !== last) yield last = level;
      await new Promise(resolve => setTimeout(resolve, PERIOD_MS));
    }
  }
  return {packageId: PACKAGE_ID, sliceName: SLICE_NAME, playbackLevel};
}

/** Web host module-loader entrypoint. */
export function implementation(context = {}) {
  return createPlaybackSession(context);
}
