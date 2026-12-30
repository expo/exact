# Float a route on macOS

For a standalone macOS app, copy this directory to `modules/desktop-window`
and list `local/desktop-window` in `packages` in `app.json`. This example
uses the app's shared session. Origin and other hosts cannot show this
panel. The installable `desktop-window` module controls the main window
and does not include `route-panel`.

Import `use route-panel from "local/desktop-window"`. With a `hud` route
at `/hud/:phase`, show the meter while a key is held.

```contract
if held:
  route-panel panelName="meter" route=path("hud", phase) chrome="clear" level="statusBar" anchor="right" anchorInset=12 panelWidth=(phase == "two" ? 300 : 200) panelHeight=48
```

The panel grows from 200 to 300 points wide in phase `"two"`. The
optional `panelWidth` and `panelHeight` default to 200 and 48 points.
The outer frame stays 12 points inside the visible right edge, centered
vertically. AppKit supplies the work area left by the menu bar and Dock.
An anchored panel opens on the owning window’s display when available.
Otherwise it uses the screen AppKit chose when centering the panel.
The anchor follows changes to the panel’s size, chrome and work area.
If the display disconnects, the panel keeps its anchor on the primary
display and stays there when the original display reconnects.

Use `left`, `right`, `top` or `bottom` to center on an edge. For a corner,
use `top-left`, `top-right`, `bottom-left` or `bottom-right`. The same
nonnegative `anchorInset` applies to both edges and defaults to zero.

Omit `anchor` to start centered. Set it to `"none"` to release the panel
in place. Dragging the background also releases it. Changing the route
alone leaves it where you dropped it. Change the edge or inset to attach
to the current display, or set `"none"` and then restore the same edge
in a later update. Leaving the branch dismisses the panel.
