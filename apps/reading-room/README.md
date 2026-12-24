# Reading Room

A macOS app puts an ordinary reference page next to an article with its
own controls. The two pages have separate private stores. Start a local
server on `127.0.0.1:8080` with pages at `/article` and `/reference`,
then run `exact build macos --unsigned` from this directory.

Focus the article to use Command–[ and Command–] for history and Command–R
for reload. Float the article in a picture-in-picture window, then dock it
to continue with the same history. Compare snapshot toggles between a still
image and the live page. The image stays in memory. Toggle inspection makes
the article available to Web Inspector for this mount.

The article's native provider uses the browser package already selected
by the reference page. It declares four app capabilities in
`modules/reading-desk/module.contract`. Removing any approval from
`app.json` blocks that provider. The sample declines media capture and, on
macOS 27 and later, geolocation. It offers files only through a foreground
system picker for the main frame. Downloads need macOS 15.2 or later,
where WebKit can confirm user initiation. The app refuses redirects and
requires a new file selected in a save sheet.

The loopback test uses a temporary folder and an inactive window. It tests
declining an unsolicited download and receiving a small attachment without
opening a picker or changing any system permission.
