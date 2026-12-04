surfaces: web
agent: Antigravity, Gemini 4 Neon
task: fix sidebar and rail icon glitches when hiding and showing the docs sidebar

### Rough

- Hiding and showing the sidebar animated `width` between `0px` and the resting width with `-exact-layout-transition`
  on both the sidebar and the collapsed rail. Because layout transitions keep each element at its final layout size and
  animate an SVG clip path, collapsing the rail to `width: 0px` under `align-items="center"` immediately re-centered
  its two icons around `x = 0` (`-8px` and `-9.6px`), leaving severed half-icons on the left viewport edge for the
  entire open animation; closing grew the rail clip over the stationary sidebar at `left: 0`, piling the rail icons on
  top of the Exact mark and Search pill.
- Putting `-exact-layout-transition` on `scroll document` while changing the route column's `padding-left` shifted the
  centered article in the opposite direction by half the sidebar delta (`~105px`) on frame 1 of both close and open,
  because the scroller laid out immediately at its new width while translating from its old left edge. Moving
  `padding-left` onto the article's outer `row` (splitting `padding` into longhands because computed `padding`
  shorthands are refused with `lower-css-shorthand`) and placing `-exact-layout-transition` on `main` and `Rail`
  removes the jump.
- Animating the sidebar's horizontal slide with CSS `transition: translate` while the frame border used
  `-exact-layout-transition` let CSS's shortened reversal duration outrun the frame border on mid-flight reversal.
  Driving the sidebar's `left` offset with `-exact-layout-transition` keeps both on the same timing and reversal path
  without creating a stand-in surface (`dw = 0`, `dh = 0`).

### Lean in

- Reading `prefersReducedMotion` from `exactViewport()` gated layout transitions and horizontal travel across the
  sidebar, frame border, article, TOC rail, and sidebar groups in one derive.
- Constant wide-layout widths on the sidebar and rail simplified the pre-paint override in `tools/postbuild.ts`.

### Needed

none

### Checkpoints

- build: smooth
- browser tests: smooth
- Contract web tests (`exact.mjs test web`): smooth
