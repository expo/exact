# LLP 1171: A scroll frame that changes nothing costs nothing, and an image is drawn once

**Type:** RFC
**Status:** Rounded overflow clips on iOS
**Governs:** `apple/clip/RoundedClip.swift`, `apple/swift/ApplierApply.swift`, `apple/swift/Style.swift`, `apple/swift/RowPreview.swift`, `apple/development/Visibility.swift`

## Rounded overflow clips

A card with `border-radius=18 overflow="clip" padding=16` keeps its rounded
background and border. When all the paint it holds fits inside the curves,
Core Animation can draw the children without a layer mask. The box still
reports the clip to hit tests, lifted row previews, visibility checks and
dialog anchors through `clipsToBounds`.

Only a whole box with four equal circular corners qualifies. Each painted
descendant must fit within one of three rectangles. The middle bands
between opposite corner squares admit full-width rows and full-height
columns. The third rectangle is inset on every side by half the radius
plus one device pixel. It admits padded content near the corners.

Keep the mask for motion, including idle transitions, keyframes, gestures
and press feedback. Also keep it for scroll ports, native views, canvases,
symbols, images that may overflow, tight line heights, shadows, outlines,
outside borders and any paint the scene cannot account for.

Styling a box, including one reused for a new row, starts with its mask
in place. After placement, check the affected boxes and ancestors before
the revision commits. A transform-only revision also checks its changed
subtrees. An appearance change checks the restyled boxes together.
Scrolling the enclosing list needs no callback. A fixed plan needs both
a radius and overflow to link the check.

## Measure

On an iPhone 18 Pro simulator running iOS 27.0, Color Off-screen Rendered
highlighted 11 of 11 padded cards with the mask and zero with the check.
A separate masked control stayed highlighted. This measures highlighted
cards. GPU pass counts and frame times were not measured.

The `rounded_clips_follow_scene_revisions` test checks mask changes and
compares twelve cards with a clipped reference in light and dark. On the
same simulator, the presented images differed at six device pixels in
each appearance, all on the curves and by one level in 255.
