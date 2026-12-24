# Reading Room

Open a field guide and a tide table side by side on macOS. From this
directory, serve the included pages with
`python3 -m http.server 8080 --bind 127.0.0.1 --directory pages`.
Build the app with `exact build macos --unsigned`.

Choose **Read about the shore**. The link opens a second article tab.
Switch back to **Salt marsh** to see the first page in place. Each tab
keeps its own private store, history and zoom until you close it.
Only the selected article can open a new tab. The sample limits the
strip to four live articles.

Focus a docked article to use the keyboard.

| Shortcut | Action |
| --- | --- |
| Command–T, Command–W | Open an article or close the selected tab when another is open |
| Command–1 through Command–4 | Switch to an open tab |
| Command–[ and Command–] | Go back and forward |
| Command–R | Reload |
| Command–F | Focus Find, then press Return to search |
| Command–=, Command–minus, Command–0 | Zoom in, zoom out or reset |

Float the article in a separate window, then dock it to continue with
the same history. Compare snapshot toggles between a still image and
the live page. The image stays in memory. Toggle inspection makes the
article available to Web Inspector for this mount.

The article's native provider uses the browser package already selected
by the reference page. It declares four app capabilities in
`modules/reading-desk/module.contract`. Removing any approval from
`app.json` blocks that provider. The sample declines media capture and, on
macOS 27 and later, geolocation. It offers files only through a foreground
system picker for the main frame. Downloads need macOS 15.2 or later,
where WebKit can confirm user initiation. The app refuses redirects and
requires a new file selected in a save sheet.

The loopback test uses a temporary folder and an inactive window. It
checks that the app declines an unsolicited download and can receive a
small attachment. It also closes a floating tab halfway through a download
and checks that the server sees the connection close. The test supplies
a temporary destination without opening a picker or changing permissions.
