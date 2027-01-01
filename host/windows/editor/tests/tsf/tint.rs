use super::*;

#[test]
#[ignore = "requires a private Windows desktop"]
fn field_caret_follows_the_requested_colour_on_a_private_desktop() -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    let _desktop = isolated::enter()?;
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Field"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            80,
            40,
            None,
            None,
            None,
            None,
        )?;
        let _ = SetFocus(Some(hwnd));
        let rect = RECT {
            left: 3,
            top: 2,
            right: 5,
            bottom: 18,
        };
        let mut red = caret::Tint::new(0xff0000ff);
        red.paint(hwnd, Some(rect), 0xffffff, || Ok(()))?;
        assert_eq!(caret::owned(hwnd)?, Some(rect));
        let mut hidden = caret::Tint::new(0);
        hidden.paint(hwnd, Some(rect), 0xffffff, || Ok(()))?;
        assert_eq!(caret::owned(hwnd)?, None);
        drop(red);
        DestroyWindow(hwnd)?;
    }
    Ok(())
}
