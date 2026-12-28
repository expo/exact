# LLP 1066: Gradients: CSS `background-image`, one layer, every host

**Type:** RFC
**Status:** Stub; public text pending

It admits CSS `background-image`, carried as CSS text in one kernel row and painted natively, with Chrome as the oracle. The web paints up to four layers of any gradient. UIKit and AppKit paint the same layers. The Android canvas paints linear and radial ones with percentage stops. Every host aims and sizes a gradient in the padding box. Native apps link the rows and the reader for anything beyond one linear gradient with percentage stops only when they need them.

Its public text has not been written. Cite it by number, and do not rely on content it does not yet have.
