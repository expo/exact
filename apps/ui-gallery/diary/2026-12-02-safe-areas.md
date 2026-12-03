surfaces: iOS (iPhone 18 Pro simulator, iOS 27.0; iPhone Duo simulator, iOS 27.1), web (Chromium)
agent: Claude (Opus 5.5)
task: A Safe areas section that shows how each container sets the safe area of the screen it holds, as UIKit gives each view controller its own.

### Rough

A screen's safe area is its container's on iOS: the navigation bar, a toolbar, a search field UIKit moves to the bottom, a sheet, a popover and a full-screen cover each change it. Nothing in the gallery showed the numbers, so a reader could not see where they come from. The agent driver's default `--chrome agent` draws the authored header in place of UIKit's bars, so a screen under a navigation bar read only the status bar until the drive asked for `--chrome platform`. Each drive relaunches the app into the screen it saved, so a scenario is opened and read within one drive.

### Lean in

Each scenario reads its own insets from boxes sized by `var(--exact-safe-area-inset-*)`, with a `resize` handler, and draws them as strips where the screen clears nothing itself (`-exact-safe-area="none"`). On the iPhone 18 Pro a pushed screen reads 116 at the top and 34 at the bottom; a toolbar, or a search field UIKit carries to the bottom, makes the bottom 86; a sheet reads its own bar and large title, 122, and a popover its own bar with nothing at the bottom; a full-screen cover reads the window's 62 and 34. On the iPhone Duo, closed, a pushed screen reads 82 at the top and the bar strip's 84 on the right; a full-screen cover reads no top inset, as the status bar is in the strip, and a sheet reads 74 at its top and 76 on its right. On the web each reads the page's.

### Needed

- the container's safe area as a box reads it: provided by `var(--exact-safe-area-inset-*)` (LLP 1123 D9)
- a box's size in logic: provided by `resize` (the element resize event)
- the window's `env()` beside it inside a route: the compiler warns for it (`lower-env-in-owner`), so the section explains the difference rather than measuring both

### Checkpoints

- reading each container's insets on iOS: smooth once the drive used UIKit's bars
- a large title on a pushed screen: rough (UI Gallery's pushed screens show inline titles, so the navigation bar scenario says "where UIKit shows one")
- the forms that wait for LLP 1123's owner layout (a box's own partial overlap, authored reservations and bars, a scroller's own insets, the keyboard's insets as a box reads them): listed on the section's page, not shown
