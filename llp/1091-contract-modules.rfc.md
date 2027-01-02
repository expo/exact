# LLP 1091: Contract modules

**Type:** RFC
**Status:** Stub; public text pending

It gives each Contract file its own scope: `use X from "./f.contract"` brings in only the names imported, so two files may declare the same name without colliding.

The app root can import its single router by name with `use nav from "./routes.contract"`. The local file contains only `routes nav:` and its rows. The compiler resolves the table in the root's scope, preserving row order and source locations. An edit to that file invalidates the table through the same dependency as any other local import.

`use * as f from "./f.contract"` imports each name that the file calls as `f.name(…)`, and no other, so an unused package operation adds nothing. The parser writes these names into the `use` line, and every rule of a named import then applies to them. The alias must be unique in its file, because the parser reads each `f.name(…)` as a call through it.

`use X from "./f.contract" by platform` selects the first of these files that exists beside `f.contract`:

1. `f.<target>.contract`, the target's own: `ios`, `macos`, `tvos`, `android`, `web`, `linux` or `windows`.
2. `f.apple.contract`, on iOS and macOS. These are the targets that `modules/<name>/apple/` serves, so one word means the same targets for Contract and for Swift.
3. `f.native.contract`, on each of these targets except the web.
4. `f.contract`.

A target is in at most one group at each step, so two files never compete. A watch entry and a check without a target read `f.contract`. A line without `by platform` reads the file it names, whatever stands beside it.

Only the selected file and its imports join the program. `f.contract` is always required, because it is the interface that every selected file is checked against: each name of the line, with a component's props, callbacks and slots, a style's or `fn`'s parameters, a `fn`'s result, a type's fields and an enum's values. A group's file is compared with `f.contract` too, never with another override. An error in a selected file never falls back, so a broken override cannot ship the shared component unnoticed.

`packages` in `app.json` is one list for every target. A package is unused (`manifest-package-unused`) only if the files of no target use it. When the checked target does not use a listed package, the check loads the sources that each other target selects, without lowering them. If those sources do not load, the check does not call the package unused, and the check of that target reports the error. A target refuses, links and asks permission for only the packages that its own files use.

A session reads the file its host selects: inspection names that file and line, and a live style edit changes it. The portable preview has no target and reads `f.contract`.

Its public text has not been written. Cite it by number, and do not rely on content it does not yet have.
