<!-- Published on exact.expo.dev. Keep contributor notes, LLPs, and checklists in README.md or issues/. -->

# Build an app and check a mobile update

Run these commands in the app directory. Setup checks host prerequisites.
It does not check signing identities or the availability of store exporters.

```sh
exact setup --check
exact fmt --check app.contract
exact check app.contract --json
exact verify
exact build web --release --profile direct
```

The web needs no platform SDK on any computer. For a website, the last
command is the release: it writes the site to `.exact/build/web/` in the
app directory.

## Inspect mobile releases

```sh
exact build ios --release --profile app-store --plan --json
exact build android --release --profile play --plan --json
```

Exit zero means the plan completed. Read `result.state` and `result.blockers`.
Without a prepared input these plans are `blocked`. Follow the
[store guide](store.md) to prepare a module or archive, export locally
and review optional service handoffs. Development stamping still uses
the matching iOS host pack.

A game runs the same commands: `exact check` and `exact verify` cover its
Contract HUD, and `exact build web` adds the world only when `web_worlds` in
`app.json` names a built game directory.
[Package the game](../../web/AUTHORING.md#package-a-game-and-its-contract-hud)
to build the HUD and the world together. The `app-store` and `play` plans report
`permits_native_code_ota: false`: a store release takes no compiled Rust
through an update, so a change to a game's simulation ships as a new store
build. The initial Android Play product has no world renderer.

## Opt a build into signed updates

Place the operator-supplied `delivery.json` in the app directory before
building a release binary. The file (at most 32 KiB) carries the signed
trust root (`root_text` and `root_version`), `domain`, `channel`, an
HTTPS `origin` URL (or literal loopback HTTP for local testing), and the
binary's `target`, `runtime_abi`, `plan_format` and `schema_version`.

- Native iOS builds (`exact build ios` without prebuilt stamping),
  ordinary macOS builds (without collections or bundled HTML pages) and
  non-fragment static web builds validate and bundle `delivery.json`
  when it is present.
- Linux reads `delivery.json` only when `host.linux.updates` is set in
  `app.json`; see [Linux signed updates](../../docs/site/pages/platforms/linux.md#signed-updates).
- The Android hybrid builder (`exact build android` and
  `toolchain/mobile_worker.py`) does not bundle `delivery.json` yet.

The CLI has no key or trust-root generator and issues no signatures; the
release operator creates `delivery.json` and signs each `update.json`.

## Check one pair of updates

Use this workflow when a release operator has supplied all of the following.

- `delivery.json` contains the exact bootstrap from the intended iOS or Android
  build. Verify its provenance separately.
- `prior/update.json` contains signed recovery metadata. For a first update
  use a signed snapshot of the embedded generation.
- `next/manifest.json` contains the proposed bundle manifest. Each generation
  has its own `blobs/<sha256>` files, including the bytes indexed as
  `evolution.json` in its manifest.

```sh
exact push --check --bootstrap delivery.json --recovery prior/update.json \
  --candidate next/manifest.json --json
```

Save `result.comparison` as `comparison`. Give the external release signer the
exact manifest identified by `result.manifest_sha256` and `result.manifest_bytes`.
The signer assigns a new sequence and returns signed update metadata in
`next/update.json`. The CLI does not issue signatures.

```sh
exact push --stage --bootstrap delivery.json --recovery prior/update.json \
  --candidate next/update.json --expect "$comparison" --out stage --json
```

Use a fresh directory under an existing parent. Check the release identities
and the file receipts. The local result contains `stage/candidate.json` and
verified blobs. Neither command changes a live origin, verifies that a device
runs the named predecessor or tests recovery on hardware.

## Show the release in the app

On iOS and macOS, a build that bundles `delivery.json` checks for
updates after first pixel and applies a staged release on the next
launch without an app command.

Contract also defines `exactDelivery()` (for `version`, `buildNumber`
and `staged`) and `deliveryActivate()` to read and activate updates in
the UI. Today, only Linux populates `exactDelivery()` and runs
`deliveryActivate()` (with `host.linux.updates` in `"live"` mode). iOS,
Android and macOS accept them in `exact check` but return default
values and do not act on `deliveryActivate()` yet. See
[Read the app's release](../../modules/BUILTINS.md#read-the-apps-release)
for the host table and an example.
