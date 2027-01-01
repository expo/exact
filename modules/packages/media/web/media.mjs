// Combined Web entrypoint for `@exact/media` composing the standalone P9 `audio.mjs`,
// `camera.mjs` and `video.mjs` slices (LLP 1209.003 D1 row 9, LLP 1172.008 E2/E3/E7/E12).
// Single-slice apps import their slice directly, and the build leaves out the imports of the
// slices that the app does not reach, so unused capture code is never loaded (P9).

/*audio{*/import {
  createAudioMediaSession,
  MAX_CAPTURE_BYTES,
  MAX_RECORDING_DURATION_MS,
} from "./audio.mjs";
/*}else{*//*}audio*//*camera{*/import { createCameraMediaSession } from "./camera.mjs";
/*}else{*//*}camera*//*movie{*/import { createVideoMediaSession } from "./video.mjs";
/*}else{*//*}movie*//*playback{*/import { createPlaybackSession } from "./playback.mjs";
/*}else{*//*}playback*//*finder{*/export { roster } from "./viewfinder.mjs";
/*}else{*//*}finder*/
export const PACKAGE_ID = "@exact/media";
/*audio{*/export { MAX_RECORDING_DURATION_MS, MAX_CAPTURE_BYTES, createAudioMediaSession };
/*}else{*//*}audio*//*camera{*/export { createCameraMediaSession };
/*}else{*//*}camera*/
/**
 * Creates a combined session-scoped `@exact/media` web host adapter delegating to
 * the slices that the app reaches.
 */
export function createMediaSession(context = {}) {
/*movie{*/  const others = {};
/*}else{*//*}movie*//*audio{*/  const audio = createAudioMediaSession(context);
/*movie{*/  others.busy = audio.recording;
/*}else{*//*}movie*//*}else{*//*}audio*//*camera{*/  const camera = createCameraMediaSession(context);
/*movie{*/  others.finders = camera.finders;
/*}else{*//*}movie*//*}else{*//*}camera*//*movie{*/  const movie = createVideoMediaSession(context, others);
/*}else{*//*}movie*/  let destroyed = false;

  return {
    packageId: PACKAGE_ID,/*finder{*/
    finders: camera.finders,/*}else{*//*}finder*/
/*levels{*/    audioLevel: audio.audioLevel,/*}else{*//*}levels*//*playback{*/
    playbackLevel: createPlaybackSession(context).playbackLevel,/*}else{*//*}playback*/
/*audio{*/    async startAudioRecording() {/*movie{*/
      if (movie.recording()) {
        throw Object.assign(new Error("Stop the current recording first."), { code: "AlreadyRecording" });
      }/*}else{*//*}movie*/
      return audio.startAudioRecording();
    },

    async stopAudioRecording() {
      return audio.stopAudioRecording();
    },

/*}else{*//*}audio*//*camera{*/    async takePhoto(opts, signal) {
      return camera.takePhoto(opts, signal);
    },

/*}else{*//*}camera*//*movie{*/    startVideoRecording: movie.startVideoRecording,
    setVideoRecordingMuted: movie.setVideoRecordingMuted,
    stopVideoRecording: movie.stopVideoRecording,

/*}else{*//*}movie*/    destroy() {
      if (destroyed) return;
      destroyed = true;
/*audio{*/      audio.destroy();
/*}else{*//*}audio*//*camera{*/      camera.destroy();
/*}else{*//*}camera*//*movie{*/      movie.destroy();
/*}else{*//*}movie*/    },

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
  return createMediaSession(context);
}
