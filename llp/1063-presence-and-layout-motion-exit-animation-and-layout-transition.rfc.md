# LLP 1063: Presence and layout motion: `exit-animation` and `layout-transition`

**Type:** RFC
**Status:** Stub; public text pending

It adds two style rows: `exit-animation`, which lets a removed node animate out before it is forgotten, and `layout-transition`, which animates boxes from their old layout position to their new one instead of jumping.

The section below is its public text so far. Cite the rest by number, and do not rely on content it does not yet have.

## D4. An element that returns during its exit

Removing an element ends its state. When the same `if` or key brings it back during its exit, the update that mounts the new view also ends the leaving one. This keeps one copy on screen. The new view takes the departing view's current opacity, transforms and any other properties the exit animates.

- An entrance that plays once in the normal direction starts those properties at the values the departing view showed. Other properties keep their authored keyframes.
- Each remaining property returns to the new view's value with the easing of its own exit animation. It takes the time that animation has played, up to one iteration. A delay counts when a backwards fill holds an explicit first frame. As with a [reversed CSS transition](https://www.w3.org/TR/css-transitions-1/#reversing), a change that has gone a short way comes back quickly.
- If the element leaves again on its way back, an exit without an explicit first frame starts from the displayed value. Time still to go counts toward the next return.

An exit that nothing interrupts is unchanged. The web host implements the full return.

A native exit has an address made from its declaration and the enclosing occurrence path, including typed keys and their duplicate numbers. A presenter compares the bytes only within one session and under the same surviving parent. A node number can be reused for a different element. The engine writes the address after the exit tracks in EXKA. A host that reads the engine directly can ask for the address while the mount is live. An app without exits keeps no address table.

On Android the canvas matches a new mount that still declares an exit under the surviving parent. When a list removes the item around a row, its parent identifies the list and the row owns the picture and its transforms. The canvas removes the picture and applies its sampled opacity, translation, scale and rotation to the live box in the same update. A forward entrance takes each shared property from there to its next stop in the time left. Fields and media follow the returning box on each frame. A drag keeps control of its timeline, so the return approaches the live sample as the drag moves. The exit player owns these tracks until they end or the mount leaves.

On iOS a returning element that still declares an exit takes over the picture in the same update. Labels, boxes and paint layers can draw on the departing layer itself. UIKit samples the presentation layer for opacity, background color, translation, scale and rotation. The last forward entrance in effect at the turn starts from the sampled values. If every entrance of a property waits without a fill, the first to start holds them until then. Properties that the exit did not animate keep the fill of the entrance. `transform` lists and entrances driven by a timeline start from their first keyframe. If another exit combines properties that were returning separately, each keeps its own remaining time. When Core Animation has yet to present a frame, the host samples the exit tracks at the elapsed time on the session clock. The interrupted exit reports cancellation.

On macOS the returning view replaces the picture when it still declares an exit under the same surviving parent. A fade without an entrance opacity track resumes from the picture's displayed opacity. Entrance tracks and transforms still start at their authored values.
