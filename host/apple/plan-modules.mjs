// The same selection feeds the full build's arm compilation and the production repack check.
export function planArms(carries, { ios, tv, metal }) {
  return { hasWeb: !tv && carries('web'), hasVideo: carries('video'), hasSound: carries('sound'),
    hasMidi: !tv && carries('midi'), hasSvg: carries('svg'), canvasGpu: metal && carries('canvas'), hasListen: !ios && carries('listen') };
}

export function missingLoadedFrameworks(loads, baseFrameworks, metal, level) {
  const arms = planArms(module => level !== '0' || !Array.isArray(loads) || loads.includes(module), { ios: true, tv: false, metal });
  const frameworks = { hasWeb: 'ExactWeb', hasVideo: 'ExactVideo', hasSound: 'ExactSound', hasMidi: 'ExactMIDI', hasSvg: 'ExactSvg', canvasGpu: 'ExactCanvasGpu' };
  return Object.entries(frameworks).filter(([arm]) => arms[arm]).map(([, name]) => name + '.framework')
    .filter(framework => !baseFrameworks.includes(framework));
}

export function checkPlaybackModes(manifest, graph) {
  const iosModes = manifest.host?.ios?.backgroundModes ?? [];
  if (graph.backgroundVideo && !(['playback', 'playback-mix'].includes(manifest.audio_session) && iosModes.includes('audio'))) throw new Error('host/apple: audiovisualBackgroundPlaybackPolicy="continuesIfPossible" needs `audio_session` set to "playback" or "playback-mix" and "audio" in `host.ios.backgroundModes` in app.json on iOS');
  if (graph.mediaSession && !(manifest.audio_session === 'playback' && iosModes.includes('audio'))) throw new Error('host/apple: a media session needs `audio_session: "playback"` and `"audio"` in `host.ios.backgroundModes` in app.json on iOS: the lock screen shows only a playback session\'s media');
}
