// Audio slice for Notes voice capture (LLP 1172.008.000 §3.5).
export const PACKAGE_ID = "@exact/media";
export const SLICE_NAME = "audio";
export const MAX_RECORDING_DURATION_MS = 10 * 60 * 1000;
export const MAX_CAPTURE_BYTES = 64 * 1024 * 1024;

function makeError(code, message) {
  const err = new Error(message);
  err.code = code;
  return err;
}

function releaseInput(capture) {
  for (const track of capture.tracks.splice(0)) track.stop();
}

function stopCapture(capture) {
  try {
    const rec = capture.recorder;
    if (rec && rec.state !== "inactive") rec.stop();
    return true;
  } catch {
    return false;
  } finally {
    releaseInput(capture);
  }
}

/**
 * Whether `blob`, read as an ISO base media file, has a top-level `moof` (movie fragment)
 * box. Reads one box header at a time and stops at the first `moof` or at bytes that are not
 * box framing (WebM, Ogg, a truncated box).
 */
export async function hasMovieFragment(blob) {
  const size = blob.size;
  let offset = 0;
  while (offset + 8 <= size) {
    const head = new DataView(await blob.slice(offset, offset + 16).arrayBuffer());
    let boxSize = head.getUint32(0);
    const type = String.fromCharCode(
      head.getUint8(4),
      head.getUint8(5),
      head.getUint8(6),
      head.getUint8(7)
    );
    if (boxSize === 1 && head.byteLength >= 16) {
      boxSize = Number(head.getBigUint64(8));
    } else if (boxSize === 0) {
      boxSize = size - offset;
    }
    if (boxSize < 8 || boxSize > size - offset) return false;
    if (type === "moof") return true;
    offset += boxSize;
  }
  return false;
}

/**
 * Creates a session-scoped `@exact/media` audio-only web host adapter.
 */
export function createAudioMediaSession(context = {}) {
  const mediaDevices =
    context?.navigator?.mediaDevices ??
    context?.mediaDevices ??
    globalThis.navigator?.mediaDevices ??
    null;
  const MediaRecorderCtor = context?.MediaRecorder ?? globalThis.MediaRecorder ?? null;
  const BlobCtor = context?.Blob ?? globalThis.Blob;
  const clock = context?.now ?? context?.nowMs;
  const nowFn = typeof clock === "function" ? clock : () => performance.now();
  const maxDurationMs =
    typeof context?.maxRecordingDurationMs === "number"
      ? context.maxRecordingDurationMs
      : typeof context?.config?.maxRecordingDurationMs === "number"
        ? context.config.maxRecordingDurationMs
        : MAX_RECORDING_DURATION_MS;
  const maxBytes =
    typeof context?.maxCaptureBytes === "number"
      ? context.maxCaptureBytes
      : typeof context?.config?.maxCaptureBytes === "number"
        ? context.config.maxCaptureBytes
        : MAX_CAPTURE_BYTES;

  let destroyed = false;
  // A take holds this slot from the permission request until the app collects its result.
  let active = null;
  // A new recording can start before earlier recorders deliver their stop events.
  const pendingStops = new Set();

  /*levels{*/
  const listeners = new Set();
  let detach;
  function publish(value) {
    for (const offer of listeners) offer(value);
  }

  function reset(value = 0) {
    const close = detach;
    detach = null;
    close?.();
    publish(value);
  }

  function observe() {
    const recorder = active?.recorder;
    if (!recorder || recorder.state === "inactive" || detach || !listeners.size) return;
    let audio, source, timer;
    const clear = context.clearInterval ?? clearInterval;
    const close = () => {
      clear(timer);
      source?.disconnect();
      if (audio) {
        audio.onstatechange = null;
        void audio.close().catch(() => {});
      }
    };
    const unavailable = () => {
      if (detach === close) reset(makeError("Unavailable", "Web Audio could not meter this recording"));
    };
    detach = close;
    try {
      audio = new (context.AudioContext ?? globalThis.AudioContext ?? globalThis.webkitAudioContext)();
      source = audio.createMediaStreamSource(recorder.stream);
      const analyser = audio.createAnalyser();
      analyser.fftSize = 4096;
      const samples = new Float32Array(analyser.fftSize);
      source.connect(analyser);
      function sample() {
        if (detach !== close) return;
        if (recorder.state === "inactive") return reset();
        if (audio.state === "closed") return unavailable();
        // A suspended analyser repeats its last buffer.
        if (audio.state !== "running") {
          if (timer == null) return;
          clear(timer);
          timer = null;
          return publish(0);
        }
        analyser.getFloatTimeDomainData(samples);
        let peak = 0;
        for (const value of samples) peak = Math.max(peak, Math.abs(value));
        publish(Number.isFinite(peak) ? Math.min(1, peak) : 0);
        timer ??= (context.setInterval ?? setInterval)(sample, 60);
      }
      audio.onstatechange = sample;
      if (audio.state === "suspended") void audio.resume().catch(unavailable);
      else sample();
    } catch {
      unavailable();
    }
  }

  function audioLevel({signal}) {
    ensureAlive();
    let latest = 0, wake;
    const cancel = () => offer(null);
    function offer(value) {
      latest = value;
      wake?.();
      if (typeof value !== "number" && listeners.delete(offer)) {
        signal.removeEventListener("abort", cancel);
        if (!listeners.size) reset();
      }
    }
    listeners.add(offer);
    signal.addEventListener("abort", cancel, {once: true});
    if (signal.aborted) cancel();
    else observe();
    async function* values() {
      for (;;) {
        if (latest === undefined) await new Promise(resolve => { wake = resolve; });
        if (latest === null) return;
        if (latest instanceof Error) throw latest;
        const peak = latest;
        latest = undefined;
        yield peak;
      }
    }
    const reader = values();
    return {
      [Symbol.asyncIterator]() { return this; },
      next() { return reader.next(); },
      return() { cancel(); return reader.return(); },
    };
  }

  /*}else{*//*}levels*/function ensureAlive() {
    if (destroyed) {
      throw makeError("SESSION_DESTROYED", `${PACKAGE_ID} audio session is destroyed`);
    }
  }

  return {
    packageId: PACKAGE_ID,
    sliceName: SLICE_NAME,
/*levels{*/    audioLevel,/*}else{*//*}levels*/
    async startAudioRecording() {
      ensureAlive();
      if (active) {
        throw makeError("AlreadyRecording", "audio recording already active in session");
      }
      if (!mediaDevices || typeof mediaDevices.getUserMedia !== "function") {
        throw makeError("Unavailable", "navigator.mediaDevices.getUserMedia is unavailable");
      }
      if (typeof MediaRecorderCtor !== "function") {
        throw makeError("Unavailable", "MediaRecorder is unavailable");
      }
      const capture = { tracks: [], bytes: 0, chunks: [] };
      active = capture;
      try {
        const stream = await mediaDevices.getUserMedia({ audio: true, video: false });
        // A track removed from the stream may still have the microphone open.
        capture.tracks = stream.getTracks();
        ensureAlive();
        if (active !== capture) {
          throw makeError("Cancelled", "audio recording was stopped before the microphone opened");
        }
        const recorder = new MediaRecorderCtor(stream);
        capture.recorder = recorder;
        capture.startedAtMs = nowFn();
        capture.promise = new Promise((resolve) => {
          capture.finish = resolve;
        });
        function finish() {
          releaseInput(capture);
          if (active === capture) {
            capture.endedAtMs ??= nowFn();/*levels{*/
            reset();/*}else{*//*}levels*/
          }
          capture.finish();
        }
        recorder.onstop = finish;
        recorder.onerror = () => {
          capture.failed = true;
          capture.chunks.length = 0;
          finish();
        };
        recorder.ondataavailable = ({ data }) => {
          if (capture.failed || capture.bytes > maxBytes) return;
          capture.bytes += data.size;
          if (capture.bytes > maxBytes) {
            capture.chunks.length = 0;
            stopCapture(capture);
            finish();
          } else {
            capture.chunks.push(data);
          }
        };
        recorder.start();/*levels{*/
        observe();/*}else{*//*}levels*/
      } catch (err) {
        if (active === capture) active = null;
        releaseInput(capture);
        throw err;
      }
    },

    async stopAudioRecording() {
      ensureAlive();
      const stopped = active;
      if (!stopped) throw makeError("NotRecording", "no active recording in session");
      active = null;/*levels{*/
      reset();/*}else{*//*}levels*/
      const rec = stopped.recorder;
      if (!rec) {
        return { durationMs: 0, fragmentedMp4: false, cancelled: true };
      }
      if (stopped.endedAtMs == null && !stopCapture(stopped)) {
        throw makeError("RecordingFailed", "recorder could not finalize audio");
      }
      const elapsed = Math.max(0, (stopped.endedAtMs ?? nowFn()) - stopped.startedAtMs);
      if (elapsed > maxDurationMs) {
        throw makeError(
          "DurationExceeded",
          `recording duration ${elapsed} ms exceeded ${maxDurationMs} ms cap`
        );
      }
      // Wait for the final chunk before handing a clip to the app.
      ensureAlive();
      pendingStops.add(stopped.finish);
      await stopped.promise;
      pendingStops.delete(stopped.finish);
      ensureAlive();
      const recordedBytes = stopped.bytes;
      if (recordedBytes > maxBytes) {
        throw makeError(
          "PayloadTooLarge",
          `recording reached ${recordedBytes} bytes, above the ${maxBytes} byte cap`
        );
      }
      const blob = new BlobCtor(stopped.chunks);
      if (stopped.failed || !blob.size) {
        throw makeError("RecordingFailed", "recorder produced no complete audio");
      }
      const fragmentedMp4 = await hasMovieFragment(blob);
      ensureAlive();
      const output = { durationMs: Math.trunc(elapsed), fragmentedMp4 };
      if (context.temporaryFile) output.path = context.temporaryFile(blob);
      return output;
    },

    destroy() {
      if (destroyed) return;
      destroyed = true;/*levels{*/
      reset(null);/*}else{*//*}levels*/
      const stopped = active;
      active = null;
      if (stopped) stopCapture(stopped);
      for (const finish of pendingStops) finish();
      pendingStops.clear();
    },

    dispose() {
      this.destroy();
    },

    isDestroyed() {
      return destroyed;
    },
  };
}

/** Web host module-loader entrypoint (`host/web-js/modules.js`). */
export function implementation(context = {}) {
  return createAudioMediaSession(context);
}
