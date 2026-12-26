//! Copy a frame outside the window and engine threads: on the media callback while the video
//! plays, on the player's worker while it is paused.
//! The CPU painter applies the same fit, clipping and stacking as for a picture.
use super::{AudioEvent, State};
use display::Picture;
use std::sync::{Arc, Mutex};
use windows::{
    core::{Error, IInspectable, Interface, Result},
    Foundation::TypedEventHandler,
    Graphics::DirectX::Direct3D11::IDirect3DSurface,
    Media::Playback::MediaPlayer,
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGISurface},
        },
        System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface,
    },
};

/// The most pixels of a video, and of a copy.
const PIXELS: u32 = 8_388_608;
const SIDE: u32 = 8192;

/// Copies a frame for one caller at a time.
#[derive(Default)]
pub(super) struct Reader(Mutex<Option<Readback>>);

impl Reader {
    /// The current frame, as large as `room` shows it.
    pub fn still(&self, player: &MediaPlayer, room: (u32, u32)) -> Result<Picture> {
        let size = dimensions(player)?;
        let side = f64::from(SIDE) / f64::from(size.0.max(size.1));
        let most = (f64::from(PIXELS) / f64::from(size.0 * size.1)).sqrt();
        copy(
            &mut self.0.lock().unwrap(),
            player,
            fit(size, room, most.min(side)),
        )
    }
}

pub(super) fn attach(
    player: &MediaPlayer,
    load: u64,
    mailbox: Arc<Mutex<State>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    finish: Arc<dyn Fn(AudioEvent) + Send + Sync>,
) -> Result<Arc<Reader>> {
    player.SetIsVideoFrameServerEnabled(true)?;
    player.SetIsMuted(true)?;
    let reader = Arc::new(Reader::default());
    let shared = reader.clone();
    player.VideoFrameAvailable(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
        move |sender, _| {
            let Some(player) = sender.as_ref() else {
                return Ok(());
            };
            let paused = mailbox.lock().unwrap().arrived(load);
            if paused {
                wake();
                return Ok(());
            }
            let Ok(mut slot) = shared.0.try_lock() else {
                return Ok(());
            };
            let state = mailbox.lock().unwrap();
            if !state.wants_frame(load) {
                return Ok(());
            }
            let epoch = state.epoch();
            drop(state);
            let result = dimensions(player)
                .and_then(|size| copy(&mut slot, player, fit(size, (960, 540), 1.)));
            drop(slot);
            let mut state = mailbox.lock().unwrap();
            if epoch != state.epoch() || !state.wants_frame(load) {
                return Ok(());
            }
            match result {
                Ok(frame) => {
                    if state.frame(load, frame) {
                        drop(state);
                        wake();
                    }
                }
                Err(_) => {
                    drop(state);
                    finish(AudioEvent::Error)
                }
            }
            Ok(())
        },
    ))?;
    Ok(reader)
}

/// The size of the video's own frames.
pub(super) fn dimensions(player: &MediaPlayer) -> Result<(u32, u32)> {
    let session = player.PlaybackSession()?;
    let w = session.NaturalVideoWidth()?;
    let h = session.NaturalVideoHeight()?;
    if w == 0 || h == 0 || w > SIDE || h > SIDE || w * h > PIXELS {
        return Err(Error::empty());
    }
    Ok((w, h))
}

/// The largest size of the same shape that `room` holds, up to `most` times as large.
fn fit((w, h): (u32, u32), room: (u32, u32), most: f64) -> (u32, u32) {
    let scale = (f64::from(room.0) / f64::from(w))
        .min(f64::from(room.1) / f64::from(h))
        .min(most);
    let side = |n| ((f64::from(n) * scale).round() as u32).max(1);
    (side(w), side(h))
}

fn copy(slot: &mut Option<Readback>, player: &MediaPlayer, size: (u32, u32)) -> Result<Picture> {
    // The device stays when only the size changes, and goes with a copy that failed.
    let last = match slot.take() {
        Some(last) if (last.width, last.height) == size => last,
        Some(last) => Readback::open(last.context, size)?,
        None => Readback::open(context()?, size)?,
    };
    let picture = last.read(player)?;
    *slot = Some(last);
    Ok(picture)
}

fn context() -> Result<ID3D11DeviceContext> {
    let mut context = None;
    // SAFETY: use the default adapter and request one interface output.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            None,
            None,
            Some(&mut context),
        )?;
    }
    let context: ID3D11DeviceContext = context.ok_or_else(Error::empty)?;
    // SAFETY: MediaPlayer and the copies share this device.
    unsafe {
        let _ = context
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true);
    }
    Ok(context)
}

struct Readback {
    context: ID3D11DeviceContext,
    target: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    width: u32,
    height: u32,
}

impl Readback {
    fn open(context: ID3D11DeviceContext, (width, height): (u32, u32)) -> Result<Self> {
        // SAFETY: the context belongs to a live device.
        let device = unsafe { context.GetDevice()? };
        let texture = |desc: D3D11_TEXTURE2D_DESC| {
            let mut output = None;
            // SAFETY: the descriptor is complete and there is no initial data.
            unsafe {
                device.CreateTexture2D(&desc, None, Some(&mut output))?;
            }
            output.ok_or_else(Error::empty)
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            ..Default::default()
        };
        let target = texture(desc)?;
        let staging = texture(D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..desc
        })?;
        Ok(Self {
            context,
            target,
            staging,
            width,
            height,
        })
    }

    fn read(&self, player: &MediaPlayer) -> Result<Picture> {
        let surface: IDXGISurface = self.target.cast()?;
        // SAFETY: the texture and its DXGI surface live through the copy.
        let target: IDirect3DSurface =
            unsafe { CreateDirect3D11SurfaceFromDXGISurface(&surface)? }.cast()?;
        player.CopyFrameToVideoSurface(&target)?;
        let mut pixels = Vec::with_capacity((self.width * self.height) as usize);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: textures have the same dimensions and format. Map a single
        // readable subresource and consume each row before unmapping it.
        unsafe {
            self.context.CopyResource(&self.staging, &self.target);
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..self.height as usize {
                let ptr = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                let row = std::slice::from_raw_parts(ptr.cast::<[u8; 4]>(), self.width as usize);
                pixels.extend(
                    row.iter()
                        .map(|&[b, g, r, _]| u32::from_be_bytes([r, g, b, 255])),
                );
            }
            self.context.Unmap(&self.staging, 0);
        }
        Ok(Picture {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}
