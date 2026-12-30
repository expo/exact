//! DirectComposition calls (<https://learn.microsoft.com/windows/win32/directcomp/directcomposition-portal>).
#![allow(unsafe_code)]
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct2D::Common::D2D_RECT_F,
        DirectComposition::*,
        Dxgi::{IDXGIDevice, IDXGISwapChain1},
    },
};
use windows::core::{Interface, Result};

/// Waits at most `ms` until the compositor begins a frame.
pub(crate) fn wait_for_refresh(ms: u32) {
    // SAFETY: The call takes no object.
    unsafe { DCompositionWaitForCompositorClock(None, ms) };
}

/// How far, in device pixels, the ground goes.
const FAR: f32 = 16384.;

/// Shows a surface in a window while it lives.
pub(crate) struct Tree {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
    /// All of the surface, and what shows where it does not reach.
    all: IDCompositionVisual,
    ground: IDCompositionVisual,
    has_ground: bool,
}

impl Tree {
    pub fn new(gpu: &IDXGIDevice, window: HWND, surface: &IDXGISwapChain1) -> Result<Self> {
        // SAFETY: The GPU's device, the window and the surface are live, and each visual holds what is in it.
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice3(gpu)?;
            let target = device.CreateTargetForHwnd(window, false)?;
            let visual = || device.CreateVisual()?.cast::<IDCompositionVisual>();
            let (root, all) = (visual()?, visual()?);
            all.SetContent(surface)?;
            root.AddVisual(&all, true, None)?;
            // The first pixel of the surface, as large as can be.
            let (ground, pixel) = (visual()?, visual()?);
            pixel.SetContent(surface)?;
            pixel.SetClip2(&D2D_RECT_F {
                left: 0.,
                top: 0.,
                right: 1.,
                bottom: 1.,
            })?;
            let far = device.CreateScaleTransform()?;
            far.SetScaleX2(FAR)?;
            far.SetScaleY2(FAR)?;
            ground.SetTransform(&far)?;
            ground.AddVisual(&pixel, true, None)?;
            target.SetRoot(&root)?;
            let mut tree = Self {
                device,
                _target: target,
                root,
                all,
                ground,
                has_ground: false,
            };
            tree.ground(true)?;
            Ok(tree)
        }
    }

    /// Whether the window shows a ground where the surface does not reach. With one the system draws every
    /// frame of the surface over it. Without one the surface is all that the window has, and the system can
    /// show its memory as it is
    /// (<https://learn.microsoft.com/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model>).
    pub fn ground(&mut self, has: bool) -> Result<()> {
        if std::mem::replace(&mut self.has_ground, has) == has {
            return Ok(());
        }
        // SAFETY: Calls on live visuals, of which the root has the ground exactly when `has_ground` was set.
        unsafe {
            match has {
                true => self.root.AddVisual(&self.ground, false, &self.all)?,
                false => self.root.RemoveVisual(&self.ground)?,
            }
            self.device.Commit()
        }
    }
}
