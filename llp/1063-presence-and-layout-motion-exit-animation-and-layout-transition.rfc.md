# LLP 1063: Presence and layout motion: `exit-animation` and `layout-transition`

**Type:** RFC
**Status:** Stub; public text pending

It adds two style rows: `exit-animation`, which lets a removed node animate out before it is forgotten, and `layout-transition`, which animates boxes from their old layout position to their new one instead of jumping.

The section below is its public text so far. Cite the rest by number, and do not rely on content it does not yet have.

## D4. An element that returns during its exit

An element's state ends when it is removed, so one that returns is a new view with new state. A person still sees one element. When the same `if` or the same key brings it back during its exit, the update that mounts the new view also ends the leaving one, and the new view starts from what the leaving one showed:

- An entrance that plays once and forwards takes the opacity, the transforms and any other value that it animates from there, in place of its first keyframe.
- A value that no such entrance animates goes back to the element's own over the time that the exit had run, at most the duration of one iteration of the exit, with the exit's easing. CSS shortens a [reversed transition](https://www.w3.org/TR/css-transitions-1/#reversing) for the same reason: a change that has gone a short way comes back quickly.
- If the element leaves again on its way back, the next exit starts from what it shows, and the time still to go counts toward the next return.

An exit that nothing interrupts is unchanged. The web host does this. A native host sees only that one node left and another arrived, and node numbers are recycled, so it needs the engine to name the leaving node that a new one replaces.
