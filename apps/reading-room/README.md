# Reading Room

A macOS app puts an ordinary reference page next to an article with its
own controls. The two pages have separate private stores. Start a local
server on `127.0.0.1:8080` with pages at `/article` and `/reference`,
then run `exact build macos --unsigned` from this directory.

Select **Float or dock** to move the article into a floating panel.
Closing the panel returns the same page and history to the main window.
In either window, focus the article to use Command–[ and Command–] for
history and Command–R to reload. **Compare snapshot** toggles between
an image held in memory and the live page. **Toggle inspection** makes
the article available to Web Inspector for this mount.

The article's native provider uses the browser package already selected
by the reference page. It declares four app capabilities in
`modules/reading-desk/module.contract`. Removing any approval from
`app.json` blocks that provider. The sample declines media capture and, on
macOS 27 and later, geolocation. It offers files only through a foreground
system picker for the main frame. Downloads need macOS 15.2 or later,
where WebKit can confirm user initiation. The app refuses download
redirects and requires a new filename in the save sheet.

The loopback test declines a download in an inactive window and cancels
a redirect. A separate delegate saves a seven-byte attachment in a
temporary folder. Neither case opens a file picker.
