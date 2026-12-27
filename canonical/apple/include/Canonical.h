#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
// The canonical renderer in a view (LLP 1172.023.007). Call these on one thread.

// Opens a view that draws in the sublayers of a CALayer, which nothing else changes. Returns null,
// and says why in the log, where no GPU can draw it. Close it once.
void *exact_canonical_open(void *layer);
void exact_canonical_close(void *view);

// Applies a revision of the scene. `rows` returns the array of a number, as exact_revision_rows
// does, and `header` is what exact_revision_header returns. A revision that does not follow the
// scene that the view holds changes nothing and returns false. The view then takes a whole one.
bool exact_canonical_apply(void *view, const void *header, const void *revision,
                           const void *(*rows)(const void *, uint32_t, size_t *));

// Gives the app's vector drawings, as the build encodes them for this host.
void exact_canonical_drawings(void *view, const uint8_t *catalogue, size_t count);

// Gives the picture that the scene names by `source`, decoded: rows of red, green, blue and alpha in
// sRGB, not premultiplied. Replaces the last one.
void exact_canonical_picture(void *view, const uint8_t *source, size_t count, const uint8_t *pixels,
                             uint32_t width, uint32_t height);

// Says how far a scroller has scrolled, in points.
void exact_canonical_scroll(void *view, uint32_t node, float x, float y);

// Shows the page as it is now, in a view of this many pixels, `scale` of them to a point. `ground`
// is the opaque colour behind it, as 0xRRGGBBAA. Returns whether to call it again for the next
// refresh, though nothing else changes.
bool exact_canonical_refresh(void *view, uint32_t width, uint32_t height, float scale, bool dark,
                             uint32_t ground);
