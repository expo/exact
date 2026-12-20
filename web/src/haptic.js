function hapticCue(kind) {
  if (typeof kind !== 'string' || !navigator.vibrate) return;
  // Vibration has no strength; notification kinds differ by pulse count (LLP 1172.011).
  const pattern = kind === 'selection' ? 5 : kind.startsWith('impact') ? 12 :
    kind === 'success' || kind === 'warning' ? [12, 60, 12] : kind === 'error' ? [12, 60, 12, 60, 12] : 0;
  if (pattern) navigator.vibrate(pattern);
}
