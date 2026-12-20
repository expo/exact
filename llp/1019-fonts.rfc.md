# LLP 1019: Fonts: declared, not loaded

**Type:** RFC
**Status:** Stub; public text pending

A font is a declaration in the Contract, compiled to plan tables and registered by the host before first layout, never loaded while the app runs. A bundled family gets an id from the compiler, and installed or generic families are named as lists.

A face's source is a TrueType or OpenType file under `assets/`, on every host. Native hosts bundle the file as written. The web build encodes each face as WOFF2 (W3C WOFF 2.0, with the `glyf` and `loca` transform) and declares it with `format("woff2")`, so one source serves every host, Android included, and the web downloads less than half of the TrueType bytes.

The rest of its public text has not been written. Cite it by number, and do not rely on content it does not yet have.
