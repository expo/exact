//! The menu of a button in the page of the packaged program.
use super::*;

/// The menu that the app's own thread shows. Windows names no other window here.
unsafe fn open(window: &Window) -> Option<HWND> {
    unsafe extern "system" fn keep(next: HWND, into: LPARAM) -> windows_core::BOOL {
        let mut class = [0; 16];
        let length = GetClassNameW(next, &mut class) as usize;
        let menu = String::from_utf16_lossy(&class[..length]) == "#32768";
        if menu && IsWindowVisible(next).as_bool() {
            *(into.0 as *mut Option<HWND>) = Some(next);
        }
        true.into()
    }
    let mut process = 0;
    let thread = GetWindowThreadProcessId(window.hwnd, Some(&mut process));
    // Zero would ask about every thread of the desktop.
    assert!(thread != 0 && process == GetProcessId(*window.process.0));
    let mut menu = None;
    let _ = EnumThreadWindows(thread, Some(keep), LPARAM((&raw mut menu) as isize));
    menu
}

#[test]
#[ignore = "requires a signed-in Windows session for UI Automation"]
fn seeded_a_button_opens_a_menu_that_acts_once_and_returns_the_focus() -> Result<()> {
    const PAGE: &str = r##"component App:
  state result = "ready"
  state saves = 0
  state presses = 0
  action save:
    saves = saves + 1
    result = "saved"
  action count:
    presses = presses + 1
  view:
    column gap=12 padding=20 align-items="start":
      row anchor-name="--field" gap=8 width=300 height=60:
        text "Report.pdf"
        button "Actions" press=count popovertarget="actions"
      column id="actions" popover="auto" role="menu" position-anchor="--field":
        button "Save" press=save popovertarget="actions" popovertargetaction="hide"
        hr
        button "Pin" disabled=true aria-checked=true
      text `${result} ${saves} ${presses}`
"##;
    const TAB: (usize, isize) = (0x09, 0x0f);
    const DOWN: (usize, isize) = (0x28, 0x50);
    const ENTER: (usize, isize) = (0x0d, 0x1c);
    const ESCAPE: (usize, isize) = (0x1b, 0x01);
    unsafe fn check(desktop: &HSTRING, program: &Path) -> Result<()> {
        let window = Window::open(desktop, program)?;
        let app = window.hwnd;
        let button = until("Actions", || window.find("Actions"));
        let fold: IUIAutomationExpandCollapsePattern =
            window.pattern("Actions", UIA_ExpandCollapsePatternId);
        let folded = |state| {
            until("the button's state", || {
                (fold.CurrentExpandCollapseState().ok()? == state).then_some(())
            })
        };
        let gone = || until("no menu", || open(&window).is_none().then_some(()));
        let focused = || {
            until("the focus on the button", || {
                (keyboard(&window).is_some() && button.CurrentHasKeyboardFocus().ok()?.as_bool())
                    .then_some(())
            })
        };
        folded(ExpandCollapseState_Collapsed);
        key(app, TAB)?;
        focused();

        // Escape runs nothing.
        key(app, ENTER)?;
        let menu = until("the menu", || open(&window));
        folded(ExpandCollapseState_Expanded);
        assert_eq!(taskbar::rows(menu), ["Save", "", "* Pin off"]);
        let mut place = RECT::default();
        GetWindowRect(menu, &mut place)?;
        let shown = area(&window, "Actions");
        // The named box is 60 high and holds the button at its top.
        assert!(place.top >= shown.bottom, "{place:?} {shown:?}");
        assert!(place.left < shown.left, "{place:?} {shown:?}");
        key(menu, ESCAPE)?;
        gone();
        folded(ExpandCollapseState_Collapsed);
        focused();
        window.shows("ready 0 1");

        // Save runs its action once.
        key(app, ENTER)?;
        let menu = until("the menu", || open(&window));
        key(menu, DOWN)?;
        key(menu, ENTER)?;
        gone();
        window.shows("saved 1 2");
        focused();

        // A reader opens and closes the menu.
        fold.Expand()?;
        until("the menu", || open(&window));
        folded(ExpandCollapseState_Expanded);
        fold.Collapse()?;
        gone();
        focused();
        // To collapse the menu is not a press of the button.
        window.shows("saved 1 3");
        window.close()
    }
    packaged(env!("CARGO_BIN_EXE_exact-windows-standard"), PAGE, check)
}
