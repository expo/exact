//! DirectComposition calls (<https://learn.microsoft.com/windows/win32/directcomp/directcomposition-portal>).
//! A safety comment names what a block relies on: interface pointers are the `windows` crate's
//! reference-counted wrappers, so an object lives while a Rust value holds it.
#![allow(unsafe_code)]
use exact_uniform::Shape;
use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::{
            Direct2D::Common::D2D_RECT_F,
            Direct3D11::{ID3D11Fence, ID3D11Texture2D},
            DirectComposition::*,
            Dxgi::Common::*,
            Dxgi::IDXGIDevice,
        },
    },
    core::Interface,
};
use windows_numerics::Matrix3x2;

pub use windows::core::Error;
type Result<T> = windows::core::Result<T>;

/// Waits at most `ms` until the compositor begins a frame.
pub fn wait_for_refresh(ms: u32) {
    // SAFETY: The call takes no object.
    unsafe { DCompositionWaitForCompositorClock(None, ms) };
}

/// What a window shows.
pub(crate) struct Tree {
    device: IDCompositionDesktopDevice,
    /// Makes surfaces of textures, where the system can.
    textures: Option<IDCompositionDevice4>,
    // The window shows the tree while this lives.
    _target: IDCompositionTarget,
    root: Visual,
}

impl Tree {
    pub fn new(gpu: &IDXGIDevice, window: HWND) -> Result<Self> {
        // SAFETY: The GPU's device and the window are live, and what is made here is kept.
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice3(gpu)?;
            let target = device.CreateTargetForHwnd(window, false)?;
            let root = Visual(device.CreateVisual()?.cast()?);
            // What is in it does the same: pixels of a tile are pixels of the screen.
            root.0.SetBitmapInterpolationMode(
                DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            )?;
            root.0.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            target.SetRoot(&root.0)?;
            let textures = device.cast::<IDCompositionDevice4>().ok();
            let textures = textures.filter(|device| {
                let supports = device.CheckCompositionTextureSupport(gpu);
                supports.is_ok_and(|supports| supports.as_bool())
            });
            Ok(Self {
                device,
                textures,
                _target: target,
                root,
            })
        }
    }

    pub fn root(&self) -> &Visual {
        &self.root
    }

    pub fn visual(&self) -> Result<Visual> {
        // SAFETY: A call on the live device.
        Ok(Visual(unsafe { self.device.CreateVisual() }?.cast()?))
    }

    /// Memory for pixels. The compositor draws nothing behind an opaque one.
    pub fn surface(&self, size: [u32; 2], opaque: bool) -> Result<Surface> {
        let alpha = match opaque {
            true => DXGI_ALPHA_MODE_IGNORE,
            false => DXGI_ALPHA_MODE_PREMULTIPLIED,
        };
        let [width, height] = size;
        // SAFETY: A call on the live device.
        let raw = unsafe {
            self.device
                .CreateSurface(width, height, DXGI_FORMAT_R8G8B8A8_UNORM, alpha)
        }?;
        Ok(Surface {
            raw: Content::Surface(raw),
            size,
            opaque,
        })
    }

    pub fn shows_textures(&self) -> bool {
        self.textures.is_some()
    }

    /// Has the compositor show a texture itself.
    pub fn texture(&self, texture: &ID3D11Texture2D, size: [u32; 2]) -> Result<Surface> {
        let device = self
            .textures
            .as_ref()
            .expect("a system that shows textures");
        // SAFETY: A call on live objects.
        let raw = unsafe { device.CreateCompositionTexture(texture) }?;
        Ok(Surface {
            raw: Content::Texture(raw),
            size,
            opaque: false,
        })
    }

    /// Pixels that come from the processor, with memory only where there are some.
    pub fn paper(&self) -> Result<Paper> {
        let (format, alpha) = (DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED);
        // SAFETY: A call on the live device.
        let raw = unsafe { self.device.CreateVirtualSurface(1, 1, format, alpha) }?;
        Ok(Paper { raw, size: None })
    }

    /// Clips what a visual holds to a box, and to the corners of `round`.
    pub fn clip(&self, visual: &Visual, edges: [i32; 4], round: Option<&Shape>) -> Result<()> {
        let [left, top, right, bottom] = edges.map(|edge| edge as f32);
        // SAFETY: Calls on live objects, with a rectangle that outlives its call.
        unsafe {
            let Some(round) = round else {
                let rect = D2D_RECT_F {
                    left,
                    top,
                    right,
                    bottom,
                };
                return visual.0.SetClip2(&rect);
            };
            let clip = self.device.CreateRectangleClip()?;
            clip.SetLeft2(left.max(round.edges[0]))?;
            clip.SetTop2(top.max(round.edges[1]))?;
            clip.SetRight2(right.min(round.edges[2]))?;
            clip.SetBottom2(bottom.min(round.edges[3]))?;
            let [a, b, c, d] = round.corners.x;
            clip.SetTopLeftRadiusX2(a)?;
            clip.SetTopLeftRadiusY2(a)?;
            clip.SetTopRightRadiusX2(b)?;
            clip.SetTopRightRadiusY2(b)?;
            clip.SetBottomRightRadiusX2(c)?;
            clip.SetBottomRightRadiusY2(c)?;
            clip.SetBottomLeftRadiusX2(d)?;
            clip.SetBottomLeftRadiusY2(d)?;
            visual.0.SetClip(&clip)
        }
    }

    /// Shows everything that changed since the last call, at once.
    pub fn commit(&self) -> Result<()> {
        // SAFETY: A call on the live device.
        unsafe { self.device.Commit() }
    }
}

#[derive(Clone)]
enum Content {
    Surface(IDCompositionSurface),
    Texture(IDCompositionTexture),
}

#[derive(Clone)]
pub(crate) struct Surface {
    raw: Content,
    pub size: [u32; 2],
    pub opaque: bool,
}

impl Surface {
    /// Has `into` write every pixel, from a place in a texture on. The compositor shows them after the next
    /// commit, once the GPU has written them.
    pub fn draw(&self, into: impl FnOnce(&ID3D11Texture2D, [u32; 2])) -> Result<()> {
        let Content::Surface(raw) = &self.raw else {
            unreachable!("a texture is drawn into by the renderer")
        };
        let mut at = POINT::default();
        // SAFETY: The place goes to a local, and the texture is let go of before the draw ends.
        unsafe {
            let texture: ID3D11Texture2D = raw.BeginDraw(None, &mut at)?;
            into(&texture, [at.x as u32, at.y as u32]);
            drop(texture);
            raw.EndDraw()
        }
    }

    /// Whether the compositor no longer reads the texture.
    pub fn is_free(&self) -> bool {
        let Content::Texture(raw) = &self.raw else {
            return true;
        };
        let mut value = 0;
        // SAFETY: The value goes to a local.
        unsafe {
            let fence = raw.GetAvailableFence::<ID3D11Fence>(&mut value);
            fence.is_ok_and(|fence| fence.GetCompletedValue() >= value)
        }
    }

    /// Whether the compositor is to draw what is behind the texture too.
    pub fn set_opaque(&mut self, opaque: bool) -> Result<()> {
        let Content::Texture(raw) = &self.raw else {
            return Ok(());
        };
        self.opaque = opaque;
        let alpha = match opaque {
            true => DXGI_ALPHA_MODE_IGNORE,
            false => DXGI_ALPHA_MODE_PREMULTIPLIED,
        };
        // SAFETY: A call on a live object.
        unsafe { raw.SetAlphaMode(alpha) }
    }
}

pub(crate) struct Paper {
    raw: IDCompositionVirtualSurface,
    size: Option<[u32; 2]>,
}

impl Paper {
    /// Has it show nothing in a new size. Whether it had another.
    pub fn fit(&mut self, size: [u32; 2]) -> Result<bool> {
        if self.size.replace(size) == Some(size) {
            return Ok(false);
        }
        // SAFETY: Calls on a live object.
        unsafe {
            self.raw.Trim(None)?;
            self.raw.Resize(size[0], size[1])?;
        }
        Ok(true)
    }

    /// Has `into` write every pixel of a box, from a place in a texture on.
    pub fn draw(
        &self,
        [left, top, right, bottom]: [i32; 4],
        into: impl FnOnce(&ID3D11Texture2D, [u32; 2]),
    ) -> Result<()> {
        let part = RECT {
            left,
            top,
            right,
            bottom,
        };
        let mut at = POINT::default();
        // SAFETY: The box outlives its call, the place goes to a local, and the texture is let go of before the
        // draw ends.
        unsafe {
            let texture: ID3D11Texture2D = self.raw.BeginDraw(Some(&part), &mut at)?;
            into(&texture, [at.x as u32, at.y as u32]);
            drop(texture);
            self.raw.EndDraw()
        }
    }
}

#[derive(Clone)]
pub(crate) struct Visual(IDCompositionVisual);

// SAFETY, for each block below: a call on live visuals and surfaces, with values that outlive it.
impl Visual {
    /// Holds these alone, the lowest first.
    pub fn hold(&self, visuals: &[&Visual]) -> Result<()> {
        // SAFETY: As above.
        unsafe { self.0.RemoveAllVisuals()? };
        let mut under: Option<&IDCompositionVisual> = None;
        for visual in visuals {
            // SAFETY: As above.
            unsafe { self.0.AddVisual(&visual.0, true, under)? };
            under = Some(&visual.0);
        }
        Ok(())
    }

    /// Adds one whose place among the others does not matter.
    pub fn add(&self, visual: &Visual) -> Result<()> {
        // SAFETY: As above.
        unsafe { self.0.AddVisual(&visual.0, true, None) }
    }

    pub fn drop(&self, visual: &Visual) -> Result<()> {
        // SAFETY: As above.
        unsafe { self.0.RemoveVisual(&visual.0) }
    }

    pub fn show(&self, surface: &Surface) -> Result<()> {
        // SAFETY: As above.
        unsafe {
            match &surface.raw {
                Content::Surface(raw) => self.0.SetContent(raw),
                Content::Texture(raw) => self.0.SetContent(raw),
            }
        }
    }

    pub fn show_paper(&self, paper: &Paper) -> Result<()> {
        // SAFETY: As above.
        unsafe { self.0.SetContent(&paper.raw) }
    }

    pub fn offset(&self, [x, y]: [i32; 2]) -> Result<()> {
        // SAFETY: As above.
        unsafe {
            self.0.SetOffsetX2(x as f32)?;
            self.0.SetOffsetY2(y as f32)
        }
    }

    /// Fills a box with content of `size` pixels.
    pub fn place(&self, [left, top, right, bottom]: [i32; 4], size: [u32; 2]) -> Result<()> {
        self.offset([left, top])?;
        // The compositor copies what is not scaled.
        if size.map(|side| side as i32) == [right - left, bottom - top] {
            // SAFETY: As above.
            return unsafe { self.0.SetTransform(None) };
        }
        let scale = Matrix3x2 {
            M11: (right - left) as f32 / size[0] as f32,
            M22: (bottom - top) as f32 / size[1] as f32,
            ..Default::default()
        };
        // SAFETY: As above.
        unsafe { self.0.SetTransform2(&scale) }
    }
}
