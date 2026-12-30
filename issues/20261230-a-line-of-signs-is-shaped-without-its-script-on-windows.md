# On Windows, a line of signs is shaped without the script of its text

**Status** Open · 2026-12-30, found by reading the code; not run on Windows

**Systems** Windows host with the uniform renderer (`uniform/windows/src/fonts.rs`)

**Related** LLP 1172.023.007

Layout gives a run one script (`ShapeRequest::script`), and signs take that of the letters beside them.
`Fonts::shape`, which shapes what Exact's own fonts do not have, leaves it out and calls
`guess_segment_properties` on the characters it was asked for. It reports no place as safe to break, so
each line is shaped by itself. A line that has only signs or marks of its run is then shaped with no
script, and the font's rules for the script do not apply.

The smallest text is `ب ـَ` (U+0628, a space, U+0640, U+064E), in a box so narrow that it breaks at the
space. Shaped with HarfRust on Linux:

| Font | U+0640 U+064E in the whole text | The same alone, script guessed |
|---|---|---|
| DejaVu Sans | one glyph, 5233 | two glyphs, 1399 and 1385 |

In Noto Naskh Arabic and Noto Nastaliq Urdu this text has the same glyphs both ways. Which fonts of
Windows differ is not known.

`BundledShaper::shape` sets the script from the request. The same is needed here, with a table from
`Script` to the script tags of OpenType, since these fonts can have any script.
