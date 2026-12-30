//! A toolbar's keys in the window of the packaged program, and what a client reads of it
//! (LLP 1271.002 D9).
use super::*;

const PAGE: &str = r#"component App:
  state gone = false
  state upright = false
  state said = ""
  action say(name: string):
    said = `${said}${name} `
  action drop:
    gone = true
  action turn:
    upright = !upright
  view:
    column align-items="start":
      row role="toolbar" aria-label="Tools" aria-orientation=(upright ? "vertical" : "horizontal"):
        button "Turn" press=turn
        if !gone:
          button "Drop" press=drop
        button "Last" press=say("last")
      button "After" press=say("after")
      text `Said ${said}.`
"#;

#[test]
#[ignore = "requires a signed-in Windows session for UI Automation"]
fn seeded_a_toolbar_is_one_tab_stop_and_reports_how_it_stands() -> Result<()> {
    unsafe fn check(desktop: &HSTRING, program: &Path) -> Result<()> {
        const TAB: (usize, isize) = (0x09, 0x0f);
        const ENTER: (usize, isize) = (0x0d, 0x1c);
        const END: (usize, isize) = (0x23, 0x4f);
        const HOME: (usize, isize) = (0x24, 0x47);
        const LEFT: (usize, isize) = (0x25, 0x4b);
        const DOWN: (usize, isize) = (0x28, 0x50);
        let window = Window::open_dev(desktop, program)?;
        let press = |strokes: &[(usize, isize)]| {
            strokes
                .iter()
                .try_for_each(|&stroke| key(window.hwnd, stroke))
        };
        window.shows("Said .");
        press(&[TAB, END, ENTER])?;
        window.shows("Said last .");
        // One step leaves the toolbar, and one returns to its last control.
        press(&[TAB, ENTER])?;
        window.shows("Said last after .");
        press(&[TAB, LEFT, ENTER])?;
        until("the button to go", || {
            window.find("Drop").is_none().then_some(())
        });
        press(&[ENTER])?;
        window.shows("Said last after last .");

        let tools = until("the toolbar", || window.find("Tools"));
        assert_ne!(tools.CurrentOrientation()?, OrientationType_Vertical);
        let (tx, rx) = std::sync::mpsc::channel();
        let changes: IUIAutomationPropertyChangedEventHandler = range::Changes(tx).into();
        window.client.AddPropertyChangedEventHandlerNativeArray(
            &tools,
            TreeScope_Element,
            None,
            &changes,
            &[UIA_OrientationPropertyId],
        )?;
        press(&[HOME, ENTER])?;
        let event = rx.recv_timeout(Duration::from_secs(8));
        window
            .client
            .RemovePropertyChangedEventHandler(&tools, &changes)?;
        assert_eq!(event.unwrap(), f64::from(OrientationType_Vertical.0));
        assert_eq!(tools.CurrentOrientation()?, OrientationType_Vertical);
        press(&[DOWN, ENTER])?;
        window.shows("Said last after last last .");
        window.close()
    }
    packaged(env!("CARGO_BIN_EXE_exact-windows-standard"), PAGE, check)
}
