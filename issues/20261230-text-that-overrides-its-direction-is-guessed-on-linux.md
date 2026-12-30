# On Linux, text that overrides its direction gets a guessed width and wrong glyphs

**Status** Open · 2026-12-30, found with Pango alone and by reading the code, not in an app

**Systems** Linux host with the uniform renderer (`host/linux/src/desktop/uniform/fonts.rs`)

**Related** LLP 1172.023.007

A text can override the direction of its letters, with U+202D or U+202E or with
`unicode-bidi: bidi-override` (CSS Writing Modes 4 §2.2). Where its letters come from the desktop's
fonts, `Fonts::shape` asks Pango to shape the run in the direction that layout gives it.
`pango_itemize_with_base_dir` takes that as the direction of the paragraph only, and finds the
direction of the letters itself. For Hebrew or Arabic forced from left to right, and for Chinese or
Japanese forced from right to left, it returns the glyphs in the opposite order.

`ShapeRequest::accepts` refuses such a run. Layout then takes a glyph as wide as the font size for
each character, whose number is the character's own and not one of the font. Boxes agree with each
other, also after edits, but the text is as wide as a guess and shows wrong glyphs.

With Pango 1.52.1, these were accepted: Hebrew and Arabic from right to left, Japanese and emoji from
left to right, and a character that no font has. The other shapers set the direction of a run or put
its glyphs in order (read, not run).

With the override character in front of the run, in the range that Pango itemizes, it returns these
texts in the direction asked for. The glyph of that character has to be left out.
