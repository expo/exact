# A box that becomes `display: contents` keeps its old record

**Status** Open · 2026-12-30, run

**Systems** Layout after edits (`layout/api/src/incremental`)

An absolute or fixed box becomes `display: contents`, and a later turn edits its child. The layout does
not follow: a page that should grow from 10 px to 18 px stays at 10 px, with a grid, a flex container
or a block as the parent. In a grid, a debug build can also stop at an assertion in `deferred.rs`.

A guess at the cause: `record_observation_inner` skips such a box, so its record from the time it was
absolute stays, and names another parent than the one that now holds the child.

No app reaches this: the core gives layout only `block`, `flex`, `grid` and `none`.
