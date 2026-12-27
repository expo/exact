# canonical

Draws the scene's display list with `gpu/device`, giving the same pixels on every device. An app
chooses it; the platform's own drawing is the default (LLP 1172.023.007).

`lower` turns the list into a page of quads and glyphs in device pixels. `Renderer` keeps the page
and draws it at any scroll position, and keeps each glyph it has drawn in an atlas. The host owns
the device and submits the frames. The renderer draws boxes, solid borders, rectangular clips and
upright text, and refuses a page with anything else.

`text/` holds the font (Inter 4.1 with its `ss01` and `ss03` letters, SIL Open Font License), the
shaper that layout measures with and the rasterizer. The engine publishes glyph lines only when it
is built with `--cfg exact_tier2_text`, so every build that uses this renderer sets it.

## Checks

`cargo test -p exact-canonical --lib` and `cargo test -p exact-canonical-text` need no GPU. The pixel
tests draw on one, and need `export RUSTFLAGS='--cfg exact_tier2_text'`.

On a Mac with Xcode:

```sh
cargo test --manifest-path canonical/checks/Cargo.toml --test pixels -- --ignored
```

On Linux, with the pinned software driver and shader validator:

```sh
eval "$(bun gpu/scripts/vulkan-environment.mjs)"
export EXACT_VULKAN_MANIFEST_SHA256=$(cat canonical/checks/tests/vulkan.sha256)
cargo test --manifest-path canonical/checks/Cargo.toml --test pixels -- --ignored
```

To use a machine's own GPU, set `VK_DRIVER_FILES` to its driver's file after the first line.

After a change to `canonical.wgsl`, the Linux tests name the new digest for
`checks/tests/vulkan.sha256`. If the picture was meant to change, draw the stored ones again with the
software driver: run `EXACT_CANONICAL_WRITE=1` with the filter `every_device`, and look at the
difference before you commit it.

`text/tests/widths.tsv` holds a browser's widths. To measure them again, open `text/tests/widths.html`
in Chrome with `--allow-file-access-from-files --font-render-hinting=none
--force-device-scale-factor=4`, and copy the rows it writes.
