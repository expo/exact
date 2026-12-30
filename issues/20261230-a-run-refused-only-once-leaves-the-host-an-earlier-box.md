# A text run that is refused only once leaves the host an earlier box

**Status** Open · 2026-12-30, found with a made shaper. No shaper of ours does this

**Systems** Layout (`layout/api/src/job/shaping.rs`, `layout/api/src/incremental/deferred.rs`)

**Related** LLP 1186.006 D3

Where a shaper returns a run that `ShapeRequest::accepts` refuses, layout guesses the widths of its
glyphs. If the same run is accepted when the first layout is made again (`LayoutJob::settle`), the
second layout has other sizes. A debug build stops there. A release build keeps the second layout and
sends no receipt, so the host shows the first. A block 200px wide with 20 words was 160px high on the
host and 320px in the engine.

As far as the code tells, no app reaches this. A shaper of ours answers from the text, its style,
font and direction alone, so a refused run is refused again. A change of fonts comes with a new
environment, after which a first layout does not settle. In 3,000 random pages where a third of the
words were refused each time, no box was out of date after edits.

If a shaper could answer otherwise the second time, `settle` would have to leave a root whose layout
is marked `provisional` to the next turn, as it does in a new environment.
