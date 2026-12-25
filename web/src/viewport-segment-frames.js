function watchSegmentFrames(changed) {
    // Each axis reports a fold that leaves the window's size alone.
    const flat = ['horizontal', 'vertical'].map(axis => matchMedia('(' + axis + '-viewport-segments: 1)'));
    const listeners = new AbortController(), options = {signal: listeners.signal};
    addEventListener('resize', changed, options);
    for (const query of flat) query.addEventListener('change', changed, options);
    return {
        // An undivided viewport lists no segments, as on every host.
        read: () => {
            const segments = window.viewport?.segments ?? [];
            return segments.length > 1 ? Array.from(segments, s => [s.x, s.y, s.width, s.height]) : [];
        },
        close: () => listeners.abort(),
    };
}
