//! Attaching and renewing an owned desktop window.

use super::*;
use exact_gpu_device::SurfaceId;
#[cfg(all(windows, target_pointer_width = "64"))]
use windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW as get_window_long;
#[cfg(all(windows, target_pointer_width = "32"))]
use windows::Win32::UI::WindowsAndMessaging::GetWindowLongW as get_window_long;
#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        System::{
            LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleHandleExW},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{GWLP_HINSTANCE, GetWindowThreadProcessId},
    },
    core::{Owned, PCWSTR},
};

impl<M: crate::Mode> crate::GraphicsQueue<M> {
    /// Attaches an owned desktop window. The game's target is RGBA8. On a
    /// BGRA8-only window the presentation copy converts the channels.
    ///
    /// On Windows, enable `win32-window` and open for `SurfacePlatform::Win32`
    /// on the thread that created the window. Pump its messages. Vulkan may
    /// send it a message during present, resize or teardown. Skip frames with
    /// no drawable area and detach before you close the window.
    pub fn attach_window<W>(
        &mut self,
        id: SurfaceId,
        size: Size,
        window: Arc<W>,
    ) -> std::result::Result<(), String>
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + 'static,
    {
        self.desktop_window(id, size, window, crate::present::Attachment::Window)
            .map(drop)
    }

    /// Reattaches from the retained window. A surface lost again before attachment
    /// returns false. A raced extent defers the first image until a matching resize.
    pub fn reattach_window<W>(
        &mut self,
        id: SurfaceId,
        size: Size,
        window: Arc<W>,
    ) -> std::result::Result<bool, String>
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + 'static,
    {
        self.desktop_window(id, size, window, crate::present::Attachment::Renewal)
    }

    fn desktop_window<W>(
        &mut self,
        id: SurfaceId,
        size: Size,
        window: Arc<W>,
        attachment: crate::present::Attachment,
    ) -> std::result::Result<bool, String>
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + 'static,
    {
        use raw_window_handle::{RawDisplayHandle as Display, RawWindowHandle as Window};
        let format = Format::Rgba8Unorm;
        self.check_attach(id, size, format)?;
        let display = window
            .display_handle()
            .map_err(|e| format!("window display: {e}; fix: attach a live window"))?;
        let handle = window
            .window_handle()
            .map_err(|e| format!("window handle: {e}; fix: attach a live window"))?;
        let instance = &self.cx.instance;
        #[cfg(windows)]
        let module;
        // SAFETY: The borrowed handles are live for creation. The native surface keeps
        // their window owner through its destruction, after the last swapchain. Each
        // call uses this instance's enabled extension and the default allocator.
        let raw = unsafe {
            match (self.cx.platform(), display.as_raw(), handle.as_raw()) {
                #[cfg(target_os = "linux")]
                (Some(SurfacePlatform::Xlib), Display::Xlib(d), Window::Xlib(w)) => {
                    let display = d
                        .display
                        .ok_or("no Xlib display; fix: attach a window with a display connection")?;
                    let info = vk::XlibSurfaceCreateInfoKHR::default()
                        .dpy(display.as_ptr().cast())
                        .window(w.window);
                    khr::xlib_surface::Instance::new(&instance._entry, &instance.raw)
                        .create_xlib_surface(&info, None)
                }
                #[cfg(target_os = "linux")]
                (Some(SurfacePlatform::Wayland), Display::Wayland(d), Window::Wayland(w)) => {
                    let info = vk::WaylandSurfaceCreateInfoKHR::default()
                        .display(d.display.as_ptr().cast())
                        .surface(w.surface.as_ptr().cast());
                    khr::wayland_surface::Instance::new(&instance._entry, &instance.raw)
                        .create_wayland_surface(&info, None)
                }
                #[cfg(windows)]
                (Some(SurfacePlatform::Win32), Display::Windows(_), Window::Win32(w)) => {
                    let hwnd = HWND(w.hwnd.get() as _);
                    if GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() {
                        return Err("Win32 window is gone or on another thread; fix: open the queue and attach on the window's thread".into());
                    }
                    const INVALID: &str =
                        "window has no loaded module; fix: attach an HWND with a valid HINSTANCE";
                    let base = get_window_long(hwnd, GWLP_HINSTANCE);
                    if base == 0 {
                        return Err(INVALID.into());
                    }
                    let mut loaded = HMODULE::default();
                    // FROM_ADDRESS looks up the address in the module list.
                    // The call fills `loaded` and gives us one more reference.
                    GetModuleHandleExW(
                        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                        PCWSTR(base as _),
                        &mut loaded,
                    )
                    .map_err(|_| INVALID)?;
                    module = Owned::new(loaded);
                    if loaded.0 != base as *mut _ {
                        return Err(INVALID.into());
                    }
                    let info = vk::Win32SurfaceCreateInfoKHR::default()
                        .hinstance(loaded.0 as _)
                        .hwnd(w.hwnd.get());
                    khr::win32_surface::Instance::new(&instance._entry, &instance.raw)
                        .create_win32_surface(&info, None)
                }
                _ => {
                    return Err(
                        "Vulkan window system differs from the device's; fix: open the device for this window's display"
                            .into(),
                    );
                }
            }
        };
        #[cfg(windows)]
        // Release the window before its module.
        let window = (window, module);
        let native = raw
            .map(|raw| self.owned_window(raw, window))
            .map_err(Error::from);
        self.attach_created(id, size, format, native, attachment)
    }
}
