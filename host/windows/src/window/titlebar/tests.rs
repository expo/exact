use super::*;

// Use the suggested outer size as winit would, without actually moving
// the test window to a different monitor or changing system DPI.
unsafe extern "system" fn apply_suggested_size(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_DPICHANGED {
            let rect = &*(lp as *const RECT);
            return SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            ) as LRESULT;
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(apply_suggested_size), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

#[test]
#[ignore = "requires a native Windows desktop"]
#[allow(deprecated)]
fn native_overlay_hit_test_follows_authored_drag_and_slop() {
    use exact_painted::presenter::PainterChoice;
    use windows_sys::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW;
    use winit::{
        dpi::LogicalSize, event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows,
    };

    let events = EventLoop::builder().with_any_thread(true).build().unwrap();
    let window = events
        .create_window(
            Window::default_attributes()
                .with_visible(false)
                .with_inner_size(LogicalSize::new(440., 200.)),
        )
        .unwrap();
    let hwnd = super::hwnd(&window).unwrap();
    unsafe {
        assert_ne!(SetWindowSubclass(hwnd, Some(apply_suggested_size), 0, 0), 0);
    }
    let plan = contract::compile(r#"component App
  view
    row width="env(titlebar-area-width, 100%)" height=100 margin-left="env(titlebar-area-x, 0px)" app-region="drag"
      box width=48 height=90 app-region="no-drag" -exact-hit-slop-right=8
"#).unwrap().encode();
    let (presenter, error) = Presenter::boot_with(
        &plan,
        (),
        (440., 200.),
        window.scale_factor() as f32,
        Default::default(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none());
    let presenter = Rc::new(std::cell::RefCell::new(presenter));
    let weak = Rc::downgrade(&presenter);
    let bar = TitleBar::install(
        &window,
        r#"{"windowControlsOverlay":true}"#,
        &mut *presenter.borrow_mut(),
        move |x, y| {
            weak.upgrade()
                .is_some_and(|p| p.try_borrow().is_ok_and(|p| p.window_drag_hit(x, y)))
        },
    )
    .unwrap()
    .expect("overlay installed");
    assert!(bar.frame.enabled.get());
    let inner_height = window.inner_size().height as i32;
    let outer = window.outer_size();
    // A synthetic message doesn't change this HWND's monitor DPI. Windows
    // still measures the bottom frame at its real DPI after we remove the
    // stock top calculated for the simulated DPI.
    let bottom_frame = outer.height as i32 - inner_height;
    let (style, ex_style) = unsafe {
        (
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    for (scale, dpi) in [(0.5, 96), (1., 192)] {
        let expected = (inner_height as f32 * scale).round() as i32;
        let mut stock = RECT::default();
        unsafe {
            assert_ne!(
                AdjustWindowRectExForDpi(&mut stock, style, 0, ex_style, dpi),
                0
            );
        }
        assert!(stock.top < 0);
        let mut suggested = RECT {
            right: outer.width as i32,
            bottom: expected - stock.top + bottom_frame,
            ..Default::default()
        };
        unsafe {
            assert_ne!(
                SendMessageW(
                    hwnd,
                    WM_DPICHANGED,
                    (dpi as usize) | ((dpi as usize) << 16),
                    (&mut suggested as *mut RECT) as LPARAM,
                ),
                0
            );
        }
        assert_eq!(window.inner_size().height as i32, expected);
        assert_eq!(bar.frame.dpi_caption.get(), 0);
    }
    unsafe {
        assert_ne!(
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE | SWP_NOMOVE
            ),
            0
        );
    }
    bar.fit(&window, &mut *presenter.borrow_mut()).unwrap();
    let geometry = bar.frame.geometry.get().unwrap();
    let size = window.inner_size();
    let scale = geometry.dpi as f32 / 96.;
    assert_eq!(
        presenter.borrow_mut().resize_scaled(
            size.width as f32 / scale,
            size.height as f32 / scale,
            scale
        ),
        None
    );
    presenter.borrow_mut().frame();
    let mut client = RECT::default();
    unsafe {
        assert_ne!(GetClientRect(hwnd, &mut client), 0);
    }
    let origin = unsafe { client_origin(hwnd, client) };
    let classify = |x: f32, y: f32| {
        let x = origin.x + (x * scale).round() as i32;
        let y = origin.y + (y * scale).round() as i32;
        let coordinates = (x as u16 as u32) | ((y as u16 as u32) << 16);
        unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, coordinates as LPARAM) }
    };
    let area = presenter
        .borrow()
        .host()
        .kernel()
        .env()
        .titlebar_area
        .unwrap();
    assert!(area.height < 80.);
    assert_eq!(classify(area.x + 52., 80.), HTCLIENT as LRESULT);
    assert_eq!(classify(area.x + 120., 80.), HTCAPTION as LRESULT);
    let held = presenter.borrow_mut();
    assert_eq!(classify(area.x + 120., 80.), HTCLIENT as LRESULT);
    drop(held);

    let plain = contract::compile("component App\n  view\n    view\n")
        .unwrap()
        .encode();
    presenter.borrow_mut().reload(&plain, ()).unwrap();
    assert_eq!(
        presenter.borrow().host().kernel().env().titlebar_area,
        Some(area)
    );
    bar.fit(&window, &mut *presenter.borrow_mut()).unwrap();
    assert!(!bar.frame.enabled.get());
    assert_eq!(presenter.borrow().host().kernel().env().titlebar_area, None);
}

#[test]
fn a_left_caption_leaves_the_area_to_its_right() {
    let area = available_area(1000, [0, 0, 138, 32], 6);
    assert_eq!(
        [area.left, area.top, area.right, area.bottom],
        [138, 6, 1000, 32]
    );
}

#[test]
fn a_partial_maximized_caption_measurement_keeps_the_whole_strip() {
    let client = RECT {
        right: 1_000,
        bottom: 600,
        ..Default::default()
    };
    let group = client_rect(
        RECT {
            left: 867,
            top: 0,
            right: 1_012,
            bottom: 54,
        },
        -13,
        -13,
        client,
    );
    let close = client_rect(
        RECT {
            left: 1932,
            top: 25,
            right: 1980,
            bottom: 81,
        },
        -980,
        -25,
        client,
    )
    .unwrap();
    assert_eq!(
        [close.left, close.top, close.right, close.bottom],
        [952, 0, 1000, 56]
    );
    let union = caption_bounds(group, &[None, None, Some((close, HTCLOSE as LRESULT))]).unwrap();
    assert_eq!(
        [union.left, union.top, union.right, union.bottom],
        [854, 0, 1000, 56]
    );
}

#[test]
fn a_close_only_measurement_reserves_room_for_three_buttons() {
    let client = RECT {
        right: 1_000,
        bottom: 600,
        ..Default::default()
    };
    for (close, expected) in [([952, 1000], [856, 1000]), ([0, 48], [0, 144])] {
        let [left, right] = close;
        let close = RECT {
            left,
            right,
            top: 0,
            bottom: 56,
        };
        let buttons = [None, None, Some((close, HTCLOSE as LRESULT))];
        let group = caption_fallback(client, &buttons, 0, 40, 45, false);
        let bounds = caption_bounds(group, &buttons).unwrap();
        assert_eq!([bounds.left, bounds.right], expected);
        assert_eq!([bounds.top, bounds.bottom], [0, 56]);
    }
}
