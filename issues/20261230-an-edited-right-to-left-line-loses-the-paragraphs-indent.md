# An edited right-to-left line moves by the paragraph's indent

**Status** Open · 2026-12-30

**Systems** The text engine's edits (`text/engine/src/edit.rs`, `text/engine/src/lines/paint.rs`)

**Related** LLP 1186.004

`ParagraphState::apply` lays out a few lines around an edit and keeps the others. In a right-to-left
paragraph with an indent, the first of those lines stands too far left by the indent, unless it is the
paragraph's first line. No app reaches this yet: only tests make a `ParagraphState`.

The smallest text, with `DeterministicShaper { em: 10. }`, a width of 30, an indent of 5 and
`Direction::Rtl`, is `aa bb cc dd`. Replace the byte at 7, the second `c`, with `x`:

| Line | Starts at after the edit | In a new paragraph |
|---|---|---|
| `aa` | 5 | 5 |
| `bb` | 5 | 10 |
| `cx` | 10 | 10 |
| `dd` | 10 | 10 |

The width of a right-to-left line already leaves room for the indent on its right.
`PaintJob::aligned_origin` therefore takes the indent off the left again for the paragraph's first line,
which it knows by `self.start == 0`. An edit prepares only the text around it, so its first line
starts at 0 too. `LineJob::continuation` knows the difference, and the painter would have to be told.
`lines/balance.rs` asks the same question of a balanced paragraph.

A search over 12,000 random Latin texts with six edits each finds it on 75. In the 22 of them whose
fields were read, the line was off by the indent.
