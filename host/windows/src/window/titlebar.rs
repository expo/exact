use exact_kernel::Rect;
use exact_painted::{paint::PaintedBox, Presenter};
use exact_runner::{viewport::DisplayMode, DataSource};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DwmDefWindowProc, DwmExtendFrameIntoClientArea, DwmGetWindowAttribute,
            DWMWA_CAPTION_BUTTON_BOUNDS,
        },
        Gdi::{
            ClientToScreen, GetMonitorInfoW, MonitorFromRect, ScreenToClient, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
    },
    UI::{
        Controls::{
            MARGINS, STATE_SYSTEM_INVISIBLE, STATE_SYSTEM_OFFSCREEN, STATE_SYSTEM_UNAVAILABLE,
        },
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, GetWindowRect, IsWindowVisible, IsZoomed, SendMessageW, SetWindowPos,
            HTCAPTION, HTCLIENT, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT,
            NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CXSIZE, SM_CXSIZEFRAME, SM_CYCAPTION,
            SM_CYSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            TITLEBARINFOEX, WM_ACTIVATE, WM_DPICHANGED, WM_DWMCOMPOSITIONCHANGED,
            WM_GETTITLEBARINFOEX, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_SETTINGCHANGE,
            WM_SHOWWINDOW, WM_SIZE, WM_THEMECHANGED,
        },
    },
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub(super) struct TitleBar {
    frame: Rc<Frame>,
    cutout: Rc<dyn Fn() -> Option<[i32; 4]>>,
}

#[derive(Default)]
struct Frame {
    geometry: Cell<Option<Geometry>>,
    hits: RefCell<HitRegions>,
    repaint: Cell<bool>,
}

impl Frame {
    fn unpainted(&self) -> Option<[i32; 4]> {
        self.geometry.get()?.buttons
    }

    unsafe fn refresh(&self, hwnd: HWND) {
        let next = unsafe { geometry(hwnd) };
        if self.geometry.replace(next).and_then(|g| g.buttons) != next.and_then(|g| g.buttons) {
            self.repaint.set(true);
        }
    }
}

#[derive(Default)]
struct HitRegions {
    area: Option<Rect>,
    boxes: Vec<(PaintedBox, bool)>,
}

impl HitRegions {
    fn draggable(&self, x: f32, y: f32) -> bool {
        self.area.is_some_and(|area| {
            x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height
        }) && self
            .boxes
            .iter()
            .find(|(b, _)| b.contains(x, y))
            .is_some_and(|(_, drag)| *drag)
    }
}

impl TitleBar {
    pub(super) fn install(
        window: &Window,
        compat: &str,
        presenter: &mut Presenter<impl DataSource>,
    ) -> Result<Option<Self>, String> {
        if window.fullscreen().is_some()
            || serde_json::from_str::<serde_json::Value>(compat)
                .ok()
                .and_then(|json| json["windowControlsOverlay"].as_bool())
                != Some(true)
            || !presenter.uses_window_drag_regions()
        {
            return Ok(None);
        }
        let Some(hwnd) = hwnd(window) else {
            return Ok(None);
        };
        let frame = Rc::new(Frame::default());
        let source = frame.clone();
        let bar = Self {
            frame,
            cutout: Rc::new(move || source.unpainted()),
        };
        unsafe {
            if !extend_frame(hwnd) {
                return Ok(None);
            }
            let data = Rc::into_raw(bar.frame.clone());
            if SetWindowSubclass(hwnd, Some(message), 0, data as usize) == 0 {
                drop(Rc::from_raw(data));
                DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
                return Ok(None);
            }
            if SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            ) == 0
            {
                RemoveWindowSubclass(hwnd, Some(message), 0);
                drop(Rc::from_raw(data));
                DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
                return Ok(None);
            }
        }
        unsafe { bar.frame.refresh(hwnd) };
        bar.fit(presenter)?;
        let mut preferences = presenter.host().runner().viewport().preferences;
        preferences.display_mode = DisplayMode::WindowControlsOverlay;
        if let Some(error) = presenter.set_preferences(preferences) {
            return Err(error);
        }
        Ok(Some(bar))
    }

    /// The client area and the caption can change independently across a resize or DPI change.
    pub(super) fn fit(&self, presenter: &mut Presenter<impl DataSource>) -> Result<bool, String> {
        if self.frame.repaint.replace(false) {
            presenter.repaint();
        }
        let geometry = self.frame.geometry.get();
        let area = geometry.as_ref().map(|g| {
            let scale = 96.0 / g.dpi as f32;
            Rect::new(
                0.,
                g.area.top as f32 * scale,
                g.area.right as f32 * scale,
                (g.area.bottom - g.area.top) as f32 * scale,
            )
        });
        let kernel = presenter.host_mut().runner_mut().kernel_mut();
        if kernel.env().titlebar_area == area {
            return Ok(false);
        }
        let env = kernel.env().with_titlebar_area(area);
        kernel
            .set_env(env)
            .map_err(|error| format!("title bar: {error:?}"))?;
        Ok(true)
    }

    pub(super) fn clear_gdi(&self, pixels: &mut [u32], width: usize) {
        let Some([left, top, right, bottom]) = self.frame.unpainted() else {
            return;
        };
        let left = (left as usize).min(width);
        let right = (right as usize).min(width);
        // A black GDI pixel in the extended glass leaves the caption visible.
        for row in pixels
            .chunks_exact_mut(width)
            .take(bottom as usize)
            .skip(top as usize)
        {
            row[left..right].fill(0);
        }
    }

    pub(super) fn presented(&self, presenter: &Presenter<impl DataSource>) {
        let boxes = presenter.title_bar_regions();
        let mut hits = self.frame.hits.borrow_mut();
        hits.area = presenter.host().kernel().env().titlebar_area;
        hits.boxes = boxes;
    }
}

fn hwnd(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

unsafe fn extend_frame(hwnd: HWND) -> bool {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let height = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, dpi) + top_frame(dpi) };
    unsafe {
        DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cyTopHeight: height,
                ..Default::default()
            },
        ) >= 0
    }
}

unsafe fn top_frame(dpi: u32) -> i32 {
    unsafe {
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    area: RECT,
    buttons: Option<[i32; 4]>,
    maximized_buttons: [Option<(RECT, LRESULT)>; 3],
    dpi: u32,
}

/// Title-bar area in client pixels. DWM reports its buttons in window coordinates.
unsafe fn geometry(hwnd: HWND) -> Option<Geometry> {
    let mut client = RECT::default();
    let mut window = RECT::default();
    let mut origin = POINT::default();
    if unsafe {
        GetClientRect(hwnd, &mut client) == 0
            || GetWindowRect(hwnd, &mut window) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
    } {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return None;
    }
    let x = window.left - origin.x;
    let y = window.top - origin.y;
    let maximized = unsafe { IsZoomed(hwnd) } != 0;
    let resize_top = if !maximized {
        (y + unsafe { top_frame(dpi) }).clamp(0, client.bottom)
    } else {
        0
    };
    let maximized_buttons = if maximized {
        unsafe { maximized_caption_buttons(hwnd, origin, client) }
    } else {
        [None; 3]
    };
    let mut grouped = RECT::default();
    let grouped = (unsafe {
        IsWindowVisible(hwnd) != 0
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_BUTTON_BOUNDS as u32,
                (&mut grouped as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) >= 0
    } && grouped.left >= 0)
        .then(|| client_rect(grouped, x, y, client))
        .flatten();
    let buttons = caption_bounds(grouped, &maximized_buttons).map_or_else(
        || {
            // DWM does not report caption bounds for a hidden window.
            let width = unsafe { GetSystemMetricsForDpi(SM_CXSIZE, dpi) } * 3;
            let height = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, dpi) };
            [
                (client.right - width).max(0),
                resize_top,
                client.right,
                (resize_top + height).min(client.bottom),
            ]
        },
        |r| [r.left, r.top, r.right, r.bottom],
    );
    let [left, top, right, bottom] = buttons;
    let top = top.max(resize_top);
    Some(Geometry {
        area: RECT {
            right: left,
            top,
            bottom: bottom.max(top),
            ..Default::default()
        },
        buttons: (left < right && buttons[1] < bottom).then_some(buttons),
        dpi,
        maximized_buttons,
    })
}

fn client_rect(rect: RECT, x: i32, y: i32, client: RECT) -> Option<RECT> {
    let rect = RECT {
        left: (rect.left + x).clamp(0, client.right),
        top: (rect.top + y).clamp(0, client.bottom),
        right: (rect.right + x).clamp(0, client.right),
        bottom: (rect.bottom + y).clamp(0, client.bottom),
    };
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

fn caption_bounds(group: Option<RECT>, buttons: &[Option<(RECT, LRESULT)>; 3]) -> Option<RECT> {
    // Grouped bounds still reserve all controls if Windows can only describe
    // some of the individual buttons.
    group
        .into_iter()
        .chain(buttons.iter().flatten().map(|&(rect, _)| rect))
        .reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
}

unsafe fn maximized_caption_buttons(
    hwnd: HWND,
    origin: POINT,
    client: RECT,
) -> [Option<(RECT, LRESULT)>; 3] {
    let mut info = TITLEBARINFOEX {
        cbSize: size_of::<TITLEBARINFOEX>() as u32,
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            hwnd,
            WM_GETTITLEBARINFOEX,
            0,
            (&mut info as *mut TITLEBARINFOEX) as LPARAM,
        )
    };
    [(2, HTMINBUTTON), (3, HTMAXBUTTON), (5, HTCLOSE)].map(|(index, hit)| {
        let rect = info.rgrect[index];
        let state = info.rgstate[index];
        let hidden = state & (STATE_SYSTEM_INVISIBLE | STATE_SYSTEM_OFFSCREEN) != 0;
        let hit = if state & STATE_SYSTEM_UNAVAILABLE == 0 {
            hit as LRESULT
        } else {
            0
        };
        if hidden {
            return None;
        }
        client_rect(rect, -origin.x, -origin.y, client).map(|rect| (rect, hit))
    })
}

pub(super) fn surface(
    window: Rc<Window>,
    bar: Option<&TitleBar>,
) -> exact_ink::device::Result<exact_ink::device::d3d11::Window> {
    let owned = exact_ink::device::d3d11::Window::from_owner(window)?;
    Ok(match bar {
        Some(bar) => owned.with_unpainted(bar.cutout.clone()),
        None => owned,
    })
}

unsafe extern "system" fn message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(message), id);
            drop(Rc::from_raw(data as *const Frame));
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        if msg == WM_NCCALCSIZE && wparam != 0 {
            let params = lparam as *mut NCCALCSIZE_PARAMS;
            let window = (*params).rgrc[0];
            // Keep the ordinary frame on the other three sides. When maximized,
            // the top frame is outside the monitor's work area as well.
            DefSubclassProc(hwnd, msg, wparam, lparam);
            let client = &mut (*params).rgrc[0];
            client.top = window.top;
            if IsZoomed(hwnd) != 0 {
                let monitor = MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info) != 0 {
                    client.top = client.top.max(info.rcWork.top);
                }
            }
            return 0;
        }
        let frame = &*(data as *const Frame);
        match msg {
            WM_ACTIVATE
            | WM_DPICHANGED
            | WM_DWMCOMPOSITIONCHANGED
            | WM_SHOWWINDOW
            | WM_SETTINGCHANGE
            | WM_THEMECHANGED => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                extend_frame(hwnd);
                frame.refresh(hwnd);
                return result;
            }
            WM_SIZE => frame.refresh(hwnd),
            _ => {}
        }
        let mut result = 0;
        let handled = DwmDefWindowProc(hwnd, msg, wparam, lparam, &mut result) != 0;
        if msg == WM_NCHITTEST && handled && result != 0 && result != HTCLIENT as LRESULT {
            return result;
        }
        if msg == WM_NCHITTEST {
            let native = if handled && result != 0 {
                result
            } else {
                DefSubclassProc(hwnd, msg, wparam, lparam)
            };
            return hit(hwnd, lparam, native, frame);
        }
        if handled {
            result
        } else {
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn hit(hwnd: HWND, point: LPARAM, native: LRESULT, frame: &Frame) -> LRESULT {
    unsafe {
        let mut point = POINT {
            x: point as i16 as i32,
            y: (point >> 16) as i16 as i32,
        };
        let Some(geometry) = frame.geometry.get() else {
            return native;
        };
        let dpi = geometry.dpi;
        let mut window = RECT::default();
        let maximized = IsZoomed(hwnd) != 0;
        if !maximized
            && GetWindowRect(hwnd, &mut window) != 0
            && point.y >= window.top
            && point.y < window.top + top_frame(dpi)
            && point.x >= window.left
            && point.x < window.right
        {
            let side = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            return if point.x < window.left + side {
                HTTOPLEFT
            } else if point.x >= window.right - side {
                HTTOPRIGHT
            } else {
                HTTOP
            } as LRESULT;
        }
        if native != HTCLIENT as LRESULT || ScreenToClient(hwnd, &mut point) == 0 {
            return native;
        }
        if maximized {
            for (rect, hit) in geometry.maximized_buttons.iter().flatten() {
                if *hit != 0
                    && point.x >= rect.left
                    && point.x < rect.right
                    && point.y >= rect.top
                    && point.y < rect.bottom
                {
                    return *hit;
                }
            }
        }
        let scale = 96.0 / dpi as f32;
        if frame
            .hits
            .borrow()
            .draggable(point.x as f32 * scale, point.y as f32 * scale)
        {
            HTCAPTION as LRESULT
        } else {
            native
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let union =
            caption_bounds(group, &[None, None, Some((close, HTCLOSE as LRESULT))]).unwrap();
        assert_eq!(
            [union.left, union.top, union.right, union.bottom],
            [854, 0, 1000, 56]
        );
    }
}
