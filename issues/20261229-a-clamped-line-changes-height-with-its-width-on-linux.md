# On Linux a clamped text with a forced break changes height with its width

**Status** Open · 2026-12-29

**Systems** Linux host (`host/linux/src/shaped.rs`, `layout`)

**Related** LLP 1186

Layout asks the host for the size of a text without a width and with one. A text with a line
separator (U+2028) and `line-clamp: 1` has two lines without a width, 30 px high at a line height of
15 px, and one line, 15 px high, at every width. Pango applies the clamp only to a layout that has a
width. A box as wide as its content can then have the height of two lines for one.

This comes from the host's own measuring code, run alone at five sizes. No app was driven. Apple and
Android are not checked.

Giving every such layout a very large width cures it, but only a clamped text may get one: with a
width, Pango takes about a third longer to measure a text.

A newline that `white-space: pre-line` keeps is another case, which that width does not cure. Pango
1.52.1, asked alone, counts the clamp for each paragraph: "a\nb" at `line-clamp: 1` shows two lines
at every width, where Chromium shows one.
