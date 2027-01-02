# Recipe: a tip that teaches a control

Use a popover to explain a control, or put a lesson with its own buttons in
the layout. TipKit decides when to offer each lesson and remembers dismissal
across launches. Keep essential instructions and actions on the screen.

**Targets** Web, iOS, Android, macOS, Linux, Windows

Tips appear on iOS and iPadOS 17 or later and macOS 14 or later.
Android, web, Linux and Windows accept the four popover attributes and show nothing.

```contract
component App:
  state filtered = false
  action filter:
    filtered = !filtered
  view:
    column:
      button "Filter" id="filter-stations"
        press=filter
        tip="Filter stations"
        tipMessage="Show nearby stations."
        tipImage="symbol:filter"
        tipDone=filtered
```

Keep the element's `id` stable across versions and languages. The title is
`tip`. Bind it to `""` to withhold the offer. Both `tipMessage` and `tipImage`
are optional. Use `symbol:<role>` or `symbol:sf/<name>` for the image.

Setting `tipDone` to true retires the lesson permanently. Turning the filter
off again leaves the tip retired.

For an inline lesson, add `"@exact/tips"` to `packages` in `app.json`.
Set `host.ios.minimumOS` to `"17.0"` or later and `host.macos.minimumOS` to
`"14.0"` or later. Keep the view inside the platform condition so other builds omit it.

```text
use inline-tip from "@exact/tips"

type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state opened = 0
  action browse:
    opened = opened + 1
  view:
    column:
      text "Collection" testId="collection"
      if page.platform == "ios" || page.platform == "macos":
        inline-tip lesson="browse-decks"
          heading="Start your collection"
          detail="Choose a deck to begin."
          symbol="rectangle.stack"
          primary="Browse decks"
          choosePrimary=browse
          done=(opened > 0)
          width="100%"
      button "Add" press=browse
      text `Opened ${opened}` testId="opened"
```

Give the lesson a stable `lesson` ID and a `heading`. The optional `symbol`
takes an SF Symbol name. Leave height automatic so the banner fits its text
at the available width and collapses when retired. Omit both buttons for
a read-only tip, or add `secondary` and `chooseSecondary` for a second action.
Choosing either button retires the lesson and runs its Contract action.
Use `done` when another control also completes the lesson, as Add does here.
