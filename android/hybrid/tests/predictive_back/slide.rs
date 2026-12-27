//! Pages that open and close without a finger on them slide.
use super::zoom::{play, write};

/// Two tabs. An item opens over the first one, and a second item, a page with a field or a page with
/// a Back button of its own over that.
const TABS: &str = r##"
routes nav:
  tab inbox "/":
    item "/item/:id"
    note "/note"
    own "/own"
  tab settings "/settings":
    sub "/settings/sub"

component App:
  action item(id: number):
    nav = push(nav, path("item", `${id}`))
  action swap:
    nav = replace(nav, "/item/9")
  action write:
    nav = push(nav, "/note")
  action own:
    nav = push(nav, "/own")
  action sub:
    nav = push(nav, "/settings/sub")
  action home:
    nav = back(back(nav))
  action close:
    nav = back(nav)
  action settings:
    nav = select(nav, "settings")
  action inbox:
    nav = select(nav, "inbox")
  view:
    column width="100%" height="100%":
      main navigationBack="back" flex=1 min-height=0 width="100%" position="relative":
        for t in nav.tabs key=t.name:
          column position="absolute" inset=0:
            for e in t.stack key=e.id:
              column navigationKey=`${e.id}` navigationBar="none" position="absolute" inset=0:
                if e.name == "inbox":
                  button press=item(1) testId="item":
                    text "Item"
                elif e.name == "item":
                  text `Item ${e.params.id}`
                  button press=item(2) testId="next":
                    text "Next"
                  button press=swap testId="swap":
                    text "Swap"
                  button press=write testId="write":
                    text "Write"
                  button press=own testId="own":
                    text "Own"
                  button press=home testId="home":
                    text "Home"
                elif e.name == "note":
                  input aria-label="Note"
                elif e.name == "own":
                  button id="back" press=close:
                    text "Back"
                elif e.name == "settings":
                  button press=sub testId="sub":
                    text "Sub"
                else:
                  text "Sub"
      row height=48 width="100%":
        button press=inbox testId="inbox":
          text "Inbox"
        button press=settings testId="settings":
          text "Settings"
"##;

/// The changes as `PageSlideTest` reads them, and how the pages move.
pub(super) fn fixture() -> Vec<u8> {
    let steps = [
        ("open", "cut"),
        ("item", "open"),
        ("next", "open"),
        ("back", "close"),
        ("swap", "cut"),
        ("write", "cut"),
        ("back", "cut"),
        ("own", "open"),
        ("back", "close"),
        ("next", "open"),
        ("home", "cut"),
        ("settings", "cut"),
        ("sub", "open"),
        ("inbox", "cut"),
        ("settings", "cut"),
        ("back", "close"),
    ];
    write(&play(TABS, &steps), |moves| moves.as_bytes())
}
