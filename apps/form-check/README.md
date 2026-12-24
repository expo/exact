# Form Check

Compare two private views of a local form in a macOS app. From this
directory serve the sample on loopback with
`python3 -m http.server 8080 --bind 127.0.0.1 --directory pages`.
Build the app with `exact build macos --unsigned`.

Choose **Type Maple**, wait for **Typed**, then choose **Preview**.
The checked page shows **Plant · Maple** and posts **Label updated**.
Choose **Read result** to see the same label above the pages. The reference
page on the left keeps its empty input.

Only the right pane uses the app-owned `local/webview-automation` module.
It requires `browser.automation` and accepts the loopback form at the root
of one origin. The app's reference page selects the browser provider.
The check imports its native factory and owns the page it creates.

The example accepts IDs, plain button clicks, ordinary text fields with
autocomplete off and bounded text reads. A click invokes the DOM method.
It grants no system permission or browser user activation. The page can
send short strings with `window.postMessage` after the first action.
