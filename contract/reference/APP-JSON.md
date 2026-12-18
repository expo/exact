<!-- Published on exact.expo.dev. Keep contributor notes, LLPs, and checklists in README.md or issues/. -->

# App manifest and grants reference

`app.json` sits beside `app.contract` and describes the app to every host: its identity, the packages it uses, what it may reach and how each platform builds it. `exact check` validates it against `tools/browser/app.schema.json`. `app` is the only required key, and `exact check` refuses a key the schema does not list.

Grants are default-deny. An app reaches a module's capability, the network, files, secrets and devices only through what it grants:

- `grants` in `app.json` names the [module capabilities](#module-capabilities) the app uses, such as `clipboard.write`.
- The data module's [grant lines](#grant-lines) name everything else, such as `net.fetch https://api.example.com` and `device.camera cameraPurpose`.

```json
{
  "app": { "id": "com.yourcompany.sample", "name": "Sample" },
  "name": "Sample",
  "icons": [{ "src": "assets/icon-1024.png", "purpose": "any maskable" }],
  "grants": ["clipboard.write"]
}
```

A change to `app.json`, a grant, an asset or a string table needs a new build of the target (`exact build ios`, `exact build android`, `exact build macos` or `exact build web`). Other `.contract` and `app.ts` edits reload under `exact dev`.

## Identity and install

What the app is called, how it looks before its first frame and how an installed web app is framed.

| Key | Value | What it does |
|---|---|---|
| `$schema` | path | A path to `tools/browser/app.schema.json`, for an editor's completion and checks. An app in the Exact repository writes `../../tools/browser/app.schema.json`. |
| `app` | object, required | The app's identity on every platform. `id` (required) is the reverse-DNS identity: the Apple bundle identifier, the update stream's app id and `app.ts`'s `appId`. `name` (required) is the name a native host shows. `version` (default `"1.0.0"`) and `buildNumber` (default `"1"`) are the marketing and build versions. `origin` is the https origin a web build is served from when it signs people in, and `command` is an Exact 2 CLI shim name (unused in Exact 3). Use an identifier you own, such as `com.example.myapp`. |
| `name` | string | The app's full name, as the web manifest and an installed web app show it. |
| `short_name` | string | The name where space is short, such as a home screen or a dock tile. |
| `id` | string | The web manifest's `id`; usually the same as `app.id`. |
| `description` | string | What the app does, in a sentence, for an install prompt or a store listing. |
| `start_url` | string | The first path of an installed web app or a fresh routed iOS window. A path other than `/` on iOS needs a linked host. |
| `display` | `fullscreen`, `standalone`, `minimal-ui` or `browser` | How an installed web app is framed. `standalone` gives it its own window without browser chrome. |
| `display_override` | list of display modes | Display modes in order of preference, each used where the platform supports it. `window-controls-overlay` puts the page under the title bar beside the window controls: in an installed Chrome app, and on macOS for an app without routes. |
| `orientation` | Screen Orientation value, such as `portrait` | The default orientation. iPhone and Android lock to it; iPad keeps every orientation, as its multitasking requires. |
| `lang` | BCP 47 tag | The page's `<html lang>` and the web manifest's language. Default: `en`. |
| `icons` | list of `{ src, sizes, type, purpose }` | PNG, SVG, ICO or (on static web) WebP files under `assets/`. Each host picks a file by `purpose` (`any`, `maskable` or `monochrome`), then shape and size: iOS and macOS take a square `maskable` or `any` icon of at least 1024 px, and the web's favicon the smallest square raster of at least 32 px. An iOS distribution build needs the iOS icon. |
| `background_color` | `#RGB`, `#RRGGBB` or `#RRGGBBAA` | The first frame's background: the web page, the iOS launch screen and the Android launch window. Unset, each platform uses its own. |
| `theme_color` | color | The web manifest's theme color, which a browser uses for its toolbar and an installed app's title bar. |
| `color_scheme_dark` | object | Replacements in a dark scheme: `background_color`, `theme_color` and `icons`. |
| `userInterfaceStyle` | `automatic`, `light` or `dark` | The appearance from launch. `automatic` (default) follows the device; `light` or `dark` fixes it on iOS, tvOS, macOS and the web. Android, Linux and Windows follow the device. |
| `categories` | list of categories, such as `productivity` or `puzzle-games` | What the app is, for a store or catalog. The first one Apple has sets the Apple bundle's category, and a game category turns Game Mode on. |
| `privacy_policy` | https URL | The privacy policy the App Store and Google Play listings name. HealthKit requires one, and Health Connect's permission screen links to it. |

## System integration

How the app appears outside its own window: the system's menus, share sheets, links, widgets and purchases.

| Key | Value | What it does |
|---|---|---|
| `shortcuts` | list of `{ name, url, short_name, description, icons }` | The app icon's menu, fixed per binary: Home Screen quick actions on iOS, app shortcuts on Android, jump list tasks on Windows, desktop entry actions on Linux and the Dock menu on macOS. Each opens its `url` at the navigation root, which the app must have. |
| `protocol_handlers` | list of `{ protocol, url }` | URL schemes the app opens. A native host delivers the whole incoming URL at the `%s` of `url`, an absolute app path such as `/open?u=%s`. `distribution_only: true` registers a handler in Apple bundles only for an archive or `--distribution` build (and skips registering it on local module routes). |
| `file_handlers` | list of `{ action, accept, name }` | The file types the app opens. Apple builds derive their document types from it, and a browser reads the same key. |
| `share_target` | `{ action, params, method, enctype }` | The app in other apps' share sheets. A share arrives at `action`, a path one of the app's routes matches, with the shared fields under the names `params` gives them. Apple builds derive a share extension, and Android intent filters. |
| `launch_handler` | `{ client_mode }` | Where a launch or an opened document lands: `navigate-existing` (default) delivers it to the front window, `navigate-new` opens a window per document, and `focus-existing` brings the front window forward. |
| `open_url` | `{ schemes }` | URL schemes `openURL` may hand to the system beyond `http`, `https`, `mailto` and `tel`, such as an editor's `vscode`. An undeclared scheme stays refused. |
| `intents` | `{ entities, tools }` | The app's tools offered to the system: Shortcuts and Siri on Apple, Android and WebMCP on the web. A tool with no entry here is offered to none of them. |
| `widgets` | list of widget entries | Home Screen and Lock Screen widgets: each a `kind`, the `component` that draws it, its `props`, `refresh`, `families` and `preview`. |
| `live_activities` | list of Live Activity entries | Live Activities: each a `kind`, the `component` that draws it, its `state` and `preview`, with `push` for updates by push. |
| `watch` | `{ source, component }` | The app's Apple Watch screen: a Contract file beside `app.contract` and its root component, compiled to its own live plan. |
| `purchases` | `{ catalog }` | In-app purchases: `catalog` is a JSON file of products, relative to `app.json`, whose ids are the products set up in App Store Connect and Play Console. |
| `audio_session` | `ambient`, `playback` or `playback-mix` | The audio session the app's sounds share. `ambient` (default) mixes with other apps and obeys the silent switch, `playback` ignores the switch and interrupts other audio, and `playback-mix` ignores the switch and mixes with other audio. |

## Packages and modules

Which packages and native modules the app links, and how each is configured.

| Key | Value | What it does |
|---|---|---|
| `packages` | list of names, or an object | The packages the app's Contract imports, such as `@exact/maps`. A list gives each package empty settings; an object gives each package its settings by target (`ios`, `android`, `macos`, `web`, `linux`, `windows`, `tvos`), as its interface declares them. Name a secret by the environment variable that holds it, as `{ "env": "EXACT_GOOGLE_MAPS_API_KEY" }`, never by its value. |
| `modules` | list of tags | The custom element tags the app's native module serves. A hyphenated tag in the Contract that the list lacks is refused (`bake-unknown-module`). |
| `grants` | list of capability names | The module capabilities the app uses; see [Module capabilities](#module-capabilities). |
| `link` | list of runner capability names or `local/<slug>` | Runner capabilities (such as `markdown`, `motion`, `router`, `sqlite`, `auth_session` or `presence`) or `local/<slug>` packages that a production native build links ahead of use. Otherwise a build links what the app and its grants use. These are distinct from `app.json` `grants`. |
| `config` | object | Named configuration strings by first-party package id. |
| `moduleConfig` | object | Settings each module's launch part reads at launch, by module name. |
| `implementations` | object | The implementation each module interface binds on a target when the build cannot choose alone, as `{ "@exact/geolocation": { "web": "@fast/geolocation-web" } }`. Two candidates with no entry here are refused (`bake-implementation-ambiguous`). |
| `launch` | list of module names | Modules whose launch parts run at launch, in this order. |
| `hatches` | list of words, or an object | The app's hatch words: a node marked `hatch="word"` hands its platform view to the app module. An object names the platforms that handle each word, as `{ "avatar": ["ios", "macos", "web"] }`. A word the Contract uses that this key lacks is refused (`bake-undeclared-hatch`). |
| `data` | list of words | The app's `data-*` attribute words, without `data-`. A `data-*` attribute in the Contract that this key lacks is refused (`bake-undeclared-data`). |
| `permissions` | object | Permission names and usage text, shared by platforms. Standard packages with Android permissions require each permission here (for example, `"android.permission.CAMERA": "Take a photo."`). |
| `android` | `{ permissions }` | List of Android permissions the app approves for `AndroidManifest.xml` fragments from the local modules it selects. |
| `apple` | object | Apple build switches: `permissions` (usage text by permission name), `haptics` (a haptic cue to an AHAP file under `haptics/`), `twoFingerWorlds` and `launchLink`. |
| `worlds` | object | 3D game world surfaces on iOS, macOS, Android, Linux and the web: each Contract canvas surface name to its Rust world crate. Android supports a single `"world"` surface key. |

## Module capabilities

A module operation that needs permission runs only when `grants` in `app.json` names its capability. `exact check` refuses an app that calls one without it (`manifest-grant-missing`, which names the capability to add). Some packages also require Apple usage text in `apple.permissions` (`manifest-usage-description-missing`), Android permissions in top-level `permissions` (`manifest-android-permission-missing`), or package settings in `config` (`manifest-config-missing`). See [standard packages](../../modules/PACKAGES.md) for per-package requirements.

```json
{
  "grants": ["media.camera", "clipboard.write"]
}
```

| Capability | Package | Needed by |
|---|---|---|
| `auth.callback` | `@exact/auth-session` | `openAuthSession` |
| `background.sync` | `@exact/background` | `registerSync` and `unregisterSync` |
| `background.transfer` | `@exact/background` | `enqueueTransfer` and the `transferProgress` stream (`enqueueTransfer` also needs a URL-origin grant) |
| `clipboard.read` | `@exact/clipboard` | `readText` |
| `clipboard.write` | `@exact/clipboard` | `writeText`, `writeHtml`, `writePng`, and the built-in `copyText` |
| `ipc.listen` | `@exact/local-server` | `bindUnixSocket` |
| `local-auth` | `@exact/local-auth` | `authenticate` and `canAuthenticate` |
| `media.camera` | `@exact/media` | `takePhoto` and the `Viewfinder` view |
| `media.microphone` | `@exact/media` | `startAudioRecording`, `stopAudioRecording` and the `pcmTap` stream |
| `net.listen.loopback` | `@exact/local-server` | `bindLoopback`, `closeListener` and the `requests` stream |
| `notifications.deliver` | `@exact/notifications` | `scheduleLocal` and the `actions` stream |
| `notifications.push` | `@exact/notifications` | `subscribePush`, `unsubscribePush` and the `silentPush` stream |
| `photos.library` | `@exact/photos` | `queryLibrary`; picking photos (`pickMedia`) needs no grant |
| `signin.apple` | `@exact/sign-in` | `signInWithApple` and `getAppleCredentialState` (also needs `config["@exact/sign-in"]["apple.clientId"]`) |
| `signin.google` | `@exact/sign-in` | `signInWithGoogle` (also needs `config["@exact/sign-in"]["google.serverClientId"]`) |
| `webview.partition.admin` | `@exact/webview` | `listPartitions` and `deletePartition` (also requires `webview.partition.attach`) |
| `webview.partition.attach` | `@exact/webview` | A `WebView` in a storage partition, `listPartitions` and `deletePartition` |

An operation that needs a network origin or a path prefix (such as `@exact/oauth`'s issuer or `@exact/background`'s `enqueueTransfer`) has no `app.json` form yet and is refused (`manifest-grant-scope-owed`).

## Grant lines

The data module declares the rest of what the app may reach, one grant per line. In TypeScript, `app.ts` exports one constant:

```ts
export const grants = `
net.fetch https://api.example.com
fs.read doc:/
secret.keep session user-presence
device.geolocation-approximate locationPurpose
`;
```

A Rust data crate returns the same text from `fn grants(&self) -> &str`. Blank lines and lines that start with `#` are skipped, and one line that does not parse refuses the whole set. Write the value as one string, or a template without `${...}`: native builds that compile `app.ts` refuse anything else, such as a host name joined in at run time (`contract-ts-grants`).

| Line | Target | Allows |
|---|---|---|
| `net.fetch https://api.example.com` | An `http` or `https` origin: scheme, host and optional port, no path | `fetch` to that origin. |
| `net.fetch https://*.example.com` | `*` as the leftmost label of a domain with at least two labels | `fetch` to every host strictly under the domain. |
| `net.fetch https:` | A scheme alone | `fetch` to every origin of the scheme. |
| `net.fetch local-network` | The word `local-network` | `fetch` to devices on the local network. |
| `net.websocket wss://feed.example.com` | The same four forms, with `ws` and `wss` | A `WebSocket` to the target. |
| `net.dns-sd _wled._tcp` | A DNS-SD service type | Discovering that service on the local network. |
| `net.listen unix:/tmp/app` | `unix:` or `unix:<absolute path prefix>` | Listening on a Unix domain socket with `exactListen` on desktop hosts. |
| `fs.read app:/`, `fs.write doc:/` | An absolute path, `app:/`, `doc:/`, `home:/<folder>` or, for `fs.read` only, `bundle:/` (JSON-quote a path with spaces) | Reading or writing files under the path. `home:/` needs a folder under it. |
| `doc.keep` | None | Keeping chosen `doc:/` documents across launches (`recentDocuments` and `forgetDocument`). |
| `sqlite.open doc:/notes.db` | A path, as for `fs.write` | Opening the SQLite database. |
| `env.read HOME` | An environment variable's name, or `login:<NAME>` for a login shell variable | Reading the variable. |
| `secret.keep session` | A name of up to 64 characters from `a-z`, `0-9`, `.`, `_` and `-` | Keeping the secret in the platform's keychain. Optional words after the name, in order: one presence policy (`user-presence`, `biometry-any`, `biometry-current-set` or `device-credential`), `optional`, and platform words (`apple.accessible=whenPasscodeSetThisDeviceOnly`, `apple.accessible=whenUnlockedThisDeviceOnly`, `apple.orWatch`, `apple.orCompanion`, `android.strongBox`). |
| `secret.hold ssh.password` | A secret name, as for `secret.keep` | Holding a volatile secret for the current launch only. Cannot share a name with `secret.keep` (`secret-name-twice`). |
| `storage.kv drafts` | A scope name, as for `secret.keep` | A key-value store under the scope. |
| `process.spawn /usr/bin/tar` | An absolute path, a `bundle:/`, `home:/` or `app:/` path (never a bare namespace or `doc:/`), or `path:<name>` for a program on `PATH` | Starting the program. |
| `surface.read world`, `surface.write world` | A canvas surface name | Capturing or restoring the named surface. |
| `device.camera cameraPurpose` | A device name and the strings key of its purpose | The device; see [Device grants](#device-grants). |
| `auth.session https://accounts.example.com` | An origin, or `https://*.domain` | Signing in through the system browser at the origin. |
| `auth.callback com.example.app:/oauth` | The exact callback URI | Receiving the sign-in callback. |
| `auth.passkey example.com` | A relying-party ID | Passkey operations for a module interface that requests `auth.passkey`. |
| `browser.automation` | None | Driving a partitioned web view for a module interface that requests it. |
| `payment.apple-pay merchant.com.example.shop`, `payment.google-pay` | A merchant ID for Apple Pay; none for Google Pay | Platform payment sheets for a module interface that requests them. |
| `clock`, `timers`, `crypto.random` | None, in `app.ts` only | `Date` (`clock`), `setTimeout` (`timers`), and `crypto.getRandomValues`, `crypto.randomUUID` and `crypto.subtle.digest` (`crypto.random`) in TypeScript. |

`exact check` warns when the app reaches a runner-gated device (`device.midi` through `exactMIDI()`, `requestMIDIAccess` or `sendMIDI`) without its line or with a purpose key missing from the strings table (`grant-device-missing`). It also warns when the app starts a program through `@exact/child-process` without a `process.spawn` line, or calls a native module that asks permission without the line its interface names (`grant-missing`). Each warning gives the line to add. `exact check` does not check the form of each line, so a mistake in one shows when the app builds or runs.

## Device grants

One `device.<name>` line admits a device, and the build writes every platform's form of it: the iOS `Info.plist` usage key, given the purpose text, and the Android `<uses-permission>` entries. The purpose is a key in the strings table, never prose, so the line stays one line and the text is translated:

```ts
export const grants = 'device.geolocation-approximate locationPurpose';
```

`strings/en.json` holds `{ "locationPurpose": "Shows the weather where you are." }`. A device that no platform asks the person about is written without a key, as `device.push`.

- `device.microphone <key>`: iOS `NSMicrophoneUsageDescription`; Android `RECORD_AUDIO`.
- `device.microphone-background <key>`: Android `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MICROPHONE`; needs `device.microphone`.
- `device.calls <key>`: Android `MANAGE_OWN_CALLS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_PHONE_CALL`, `FOREGROUND_SERVICE_MICROPHONE`, `USE_FULL_SCREEN_INTENT`; needs `device.microphone`.
- `device.camera <key>`: iOS `NSCameraUsageDescription`.
- `device.geolocation <key>`: iOS `NSLocationWhenInUseUsageDescription`; Android `ACCESS_FINE_LOCATION`, `ACCESS_COARSE_LOCATION`.
- `device.geolocation-approximate <key>`: iOS `NSLocationWhenInUseUsageDescription`; Android `ACCESS_COARSE_LOCATION`; instead of `device.geolocation`.
- `device.geolocation-background <key>`: iOS `NSLocationAlwaysAndWhenInUseUsageDescription`; Android `ACCESS_BACKGROUND_LOCATION`, `RECEIVE_BOOT_COMPLETED`; needs `device.geolocation`; not with `device.geolocation-approximate`.
- `device.notifications <key>`: Android `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`.
- `device.push`: needs `device.notifications`.
- `device.speech-recognition <key>`: iOS `NSSpeechRecognitionUsageDescription`.
- `device.photos-add <key>`: iOS `NSPhotoLibraryAddUsageDescription`.
- `device.photos <key>`: iOS `NSPhotoLibraryUsageDescription`; Android `READ_EXTERNAL_STORAGE maxSdkVersion=32`, `READ_MEDIA_IMAGES`, `READ_MEDIA_VISUAL_USER_SELECTED`, `ACCESS_MEDIA_LOCATION`.
- `device.health-read <key>`: iOS `NSHealthShareUsageDescription`.
- `device.health-write <key>`: iOS `NSHealthUpdateUsageDescription`.
- `device.contacts <key>`: iOS `NSContactsUsageDescription`; Android `READ_CONTACTS`.
- `device.calendar <key>`: iOS `NSCalendarsFullAccessUsageDescription`; Android `READ_CALENDAR`.
- `device.calendar-write-only <key>`: iOS `NSCalendarsWriteOnlyAccessUsageDescription`; Android `READ_CALENDAR`, `WRITE_CALENDAR`.
- `device.local-network <key>`: iOS `NSLocalNetworkUsageDescription`.
- `device.local-auth <key>`: iOS `NSFaceIDUsageDescription`; Android `USE_BIOMETRIC`.
- `device.midi <key>`: no iOS key or Android permission.
- `device.motion <key>`: no iOS key or Android permission.
- `device.background-sync`: no iOS key or Android permission.
- `device.periodic-background-sync`: no iOS key or Android permission.
- `device.background-fetch`: no iOS key or Android permission.
- `device.login-item`: no iOS key or Android permission.
- `device.global-shortcuts`: no iOS key or Android permission.
- `device.attestation`: no iOS key or Android permission.
- `device.age-range`: no iOS key or Android permission.
- `device.shareplay`: no iOS key or Android permission.
- `device.tracking <key>`: iOS `NSUserTrackingUsageDescription`.
- `device.alarms <key>`: iOS `NSAlarmKitUsageDescription`; Android `SCHEDULE_EXACT_ALARM`, `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`, `WAKE_LOCK`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SYSTEM_EXEMPTED`.
- `device.nfc <key>`: iOS `NFCReaderUsageDescription`; Android `NFC`.
- `device.serial`: no iOS key or Android permission.
- `device.hid`: no iOS key or Android permission.
- `device.usb`: no iOS key or Android permission.

`<key>` is the strings key of the purpose. Each item names the iOS `Info.plist` usage key and the Android permissions the line writes. A module may add its own permissions beside these: `@exact/media` adds Android's `CAMERA` for the camera. A row with no iOS key or Android permission still changes the build elsewhere, such as an iOS background mode, a macOS entitlement or an Android foreground service.

A line that needs another grants both, as `device.microphone-background` beside `device.microphone`. A line that narrows another replaces it: grant `device.geolocation-approximate` or `device.geolocation`, never both.

## Data, build and run

How the app's TypeScript and Rust run, what the build reads and which commands the app adds.

| Key | Value | What it does |
|---|---|---|
| `env` | list of names or `{ name, launch }` entries | The settings `app.ts` reads as `import.meta.env.NAME`. Each value comes from the environment, then `.env.local`, then `.env` beside `app.json`, and is written into the module at build, so it is public on every host and never a secret. A name `app.ts` reads that this list lacks, or one it lists that `app.ts` never reads, is refused. `launch: true` marks one a launch may set. |
| `strings` | `{ base }` | The string tables in `strings/<locale>.json` beside `app.contract`, read by `t("key")`. `base` (default `en`) is the locale every `t` is checked against and the others fall back to. |
| `typescript` | `{ placement, sources, platforms }` | Where `app.ts` runs: `placement` is `main` (default) or `worker`, globally or per platform. `sources` names directories outside the app that its TypeScript imports, as `{ "core": "../../src/core" }`. |
| `rust` | `true`, `false`, a mode or an object | Rust live replacement, on by default in development and production. `false` removes replacement support from the build. `module.package` names the logic crate. |
| `server` | `{ database }` | The app's own server, started for tests, verification and agent drives. `database: false` declares a server that keeps no database. |
| `commands` | object | The app's own verbs for the `exact.mjs` app script that Exact 2 created, each a command as an argument list. Exact 3 does not ship `exact.mjs`, so nothing runs them. |
| `before_build` | argument list | A command that Exact 2's `exact.mjs` ran before each build to prepare files the repository does not hold, such as `["bun", "scripts/fetch.mjs"]`. Exact 3 does not ship `exact.mjs`, so nothing runs it. |
| `preload` | object | Named requests sent at process start, by hosts that support them: `url`, `method`, `headers`, `body`, `timeoutMs` and `when` (`start` or `foreground`). Strings may use `{secret:NAME}` for a `secret.keep` grant and `{env:NAME}` for a declared setting. |
| `event_streams` | object | Declared event streams, each with an `on_event` handler and optional `on_open`, `on_end` and `idle_ms`. A publication target must support them. |
| `auth` | object | System browser sign-in. `{ "scope": ... }` names the scope; `kind: "oauth2-pkce"` sets `issuer`, `authorizationEndpoint`, `tokenEndpoint`, `clientId`, `scopes`, `callback` and the kept `secret`, with `web` for a same-origin cookie session. |
| `forma` | path | The app's design: a `.forma` file relative to `app.json`. Default: `app.forma` beside `app.contract`, when there is one. |
| `frame_health` | `{ mode }` | Frame timing counters: `core` collects them from launch, `off` never does. Without a mode, a development build collects from launch and a production build only while the frame health card shows. |
| `regions` | object | Linked region requests and their transport and artifact limits. |
| `brand` | `{ logo, wordmark }` | The app's logo and wordmark (`image`, `text`, `font` and `weight`). |
| `verify` | `{ accept }` | Findings of `verify`'s check that are the app's design, such as a brand palette's contrast, so the check accepts them. |
| `dev` | `{ rebuild }` | What triggers a rebuild while `exact dev` watches: `rust` and `typescript`, each `"save"` (default) or `"manual"`. |

## Hosts and release

Per-platform host settings, how people install the app and where its updates come from.

| Key | Value | What it does |
|---|---|---|
| `host` | object | Each platform's host settings under `web`, `ios`, `macos`, `android`, `linux`, `windows`, `tvos` and `watchos`. `host.web` takes `head` (extra head tags), `csp` and `cspReportOnly`. `host.ios` takes, among others, `buildNumber`, `deviceFamily`, `minimumOS`, `icon` (an Icon Composer project), `launchImage`, `appClip`, `associatedDomains`, `backgroundModes` and `urlSchemes`; raw `host.ios.infoPlist` and `host.ios.entitlements` dictionaries are refused (use typed fields and grants). `host.macos` takes `minimumOS`, `activationPolicy`, `window`, `urlSchemes`, `store`, `storeSources`, `workspace`, `prewarmReader` and `workerEngine`. `host.windows` takes `window`, and `windows`, `linux` and `android` accept `painter`. |
| `install` | object | How people install the app, under `web`, `ios` and `macos`: `methods` (each a `kind`, such as `browser`, `testflight`, `app-store`, `download` or `terminal`, and a `url`), an optional `recommended` method and further `urls`. |
| `deploy` | object | Where the app's updates come from and how they apply: `channel`, `channels`, `signing` (`keys`, `key`), `activate` (`next-launch`, `app-decides` or `immediate`) and per-platform `store`. It is policy, never identity. |
| `toolchain` | content hash | Written by the toolchain: the web toolchain archive the app is pinned to. |
| `toolchainRelease` | object | Written by the updater with the pin: the accepted signed toolchain release. |
| `toolchainVerifiedRelease` | object | Written by `exact update --check`: a newer signed release it verified, removed when the update is applied. |
| `toolchainTrustMigrated` | boolean | Set by trust enrollment and by an update verified through the app's trust state. |

Do not edit the four `toolchain` keys by hand.

## Static web build

Switches for `exact --static-web build`. See the [web reference](../../web/README.md) for the build itself.

| Key | Value | What it does |
|---|---|---|
| `web` | `{ url_states, snapshots }` | The finite URL states a static build publishes and their snapshots; see [URL snapshots](../../web/README.md#url-snapshots). |
| `web_host` | `patterns` or `exact-path` | Whether the host that serves the build routes by pattern (`patterns`, default) or only by exact path (`exact-path`). A single client shell needs `patterns`. |
| `web_routes` | object | Route publication: `client_shell` publishes one shared document for client routes, `reserved_literals`, `preserve_query_order` and `numbered_queries`. |
| `web_entries` | list of paths | Paths to pre-render beyond `/`. |
| `web_closure_limit` | integer from 1 to 4096 | The most URLs the build pre-renders as cold documents. Default: 512. |
| `web_drawers` | object | Canvas 2D drawers by name, each `{ wasm, memory_pages }`: a WebAssembly file inside the app and its fixed memory, 1 to 65536 pages. |
| `web_live_markdown` | boolean | Render changing Markdown documents and keyed resource rows with the shared Rust reader. |
| `web_mounted_references` | boolean | Resolve dynamic ID references against unique targets in the mounted app. |
| `web_previews` | `{ origin }` or `{ origins }` | The fixed origins of sandboxed web previews. |
| `web_settings` | `{ namespace, version, slots }` | Root settings kept under stable same-origin storage keys. `namespace` defaults to `app.id`. |
| `web_shortcuts` | `{ in_editors, repeat, when_hidden }` | Run visible buttons' `aria-keyshortcuts` in the current document or modal: `in_editors` chords also act in text fields, `repeat` chords on a held key, and `when_hidden` names buttons whose shortcuts work while hidden. |
| `web_source_worker` | worker name | A worker in `modules/web` that a live Markdown reader with app sources runs in. |
| `web_styled_markdown` | boolean | Draw inserted Markdown fields as styled text with source offsets and local undo. |
| `web_tooltips` | object | How manual tooltips show: `placement` (`above` or `below`), delays, `viewport_inset` and dismissal. |
| `web_worlds` | object | Built game directories inside the app, by Contract canvas surface name. |
