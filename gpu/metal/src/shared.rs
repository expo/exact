//! One fixed-size output, with a different backing while a reader holds a picture.
use super::*;
use objc2_io_surface::IOSurfaceRef;
use std::sync::Arc;

/// A completed BGRA8 picture in sRGB with premultiplied alpha. Keep a clone
/// until the last reader finishes, including any asynchronous GPU or encoder work.
#[derive(Clone)]
pub struct SharedFrame {
    pub submission: SubmissionId,
    memory: Arc<LayerMemory>,
}

impl SharedFrame {
    /// Plane zero is the render attachment itself. Treat it as read-only.
    pub fn surface(&self) -> &IOSurfaceRef {
        self.memory.surface()
    }
}

struct Slot {
    memory: Arc<LayerMemory>,
    texture: Option<Obj<dyn MTLTexture>>,
}

#[derive(Clone, Copy)]
struct Output {
    texture: Handle<Texture>,
    view: Handle<TextureView>,
}

/// A frame-thread Metal executor with a caller-sized pool of IOSurfaces.
/// Use a fresh target and resource namespace after a resize or device error.
pub struct SharedTarget {
    device: MetalDevice,
    submissions: Submissions,
    slots: Vec<Slot>,
    pending: VecDeque<SharedFrame>,
    output: Option<Output>,
}

impl SharedTarget {
    pub fn new(pixels: [u32; 2], slots: usize, caps: Capabilities) -> Result<Self, String> {
        if slots == 0 || !pixels.iter().all(|n| (1..=8192).contains(n)) {
            return Err(
                "give the shared target at least one slot and 1 to 8192 pixels per side".into(),
            );
        }
        let device = MetalDevice::new(caps)?;
        let mut pool = Vec::new();
        pool.try_reserve_exact(slots)
            .map_err(|_| "reduce the shared target slot count")?;
        let space = ffi::srgb_space().ok_or("sRGB unavailable; supply an sRGB device")?;
        for _ in 0..slots {
            let memory = LayerMemory::new(pixels)?;
            memory.label(&space)?;
            pool.push(Slot {
                memory: Arc::new(memory),
                texture: None,
            });
        }
        Ok(Self {
            device,
            slots: pool,
            output: None,
            pending: VecDeque::new(),
            submissions: Submissions::default(),
        })
    }

    pub fn generation(&self) -> u32 {
        self.device.generation()
    }

    pub fn register(&mut self, manifest: &[u8]) -> Result<(), String> {
        self.device
            .register_shaders(decode_metal_manifest(manifest)?)
    }

    fn free(&self) -> Option<usize> {
        if self.device.commands_in_flight() >= IN_FLIGHT_LIMIT {
            return None;
        }
        self.slots
            .iter()
            .position(|slot| Arc::strong_count(&slot.memory) == 1)
    }

    /// Poll before asking. A full pool or submission ring never waits for a reader.
    pub fn available(&self) -> bool {
        self.free().is_some()
    }

    /// Submit an offscreen frame. The first picture creates one BGRA8 texture and
    /// one full view, reused by subsequent pictures. The first pass clears it to
    /// premultiplied RGBA. Later passes may load it. Use no present or readback.
    pub fn submit(
        &mut self,
        frame: &mut Frame,
        picture: Option<Handle<Texture>>,
        clear: [f32; 4],
    ) -> Result<SubmissionId, String> {
        let index = self
            .free()
            .ok_or("shared target busy; poll and release a completed frame")?;
        let output = prepare(frame, self.output, picture, clear)?;
        let slot = &mut self.slots[index];
        if let Some(texture) = picture {
            if let Some(o) = self.output {
                slot.bind(&mut self.device, o)?;
            } else {
                self.device.draw_into(texture, &slot.memory);
            }
        }
        let submission = self.submissions.submit(&mut self.device, frame);
        if let Some(reason) = failure(&self.device.replies) {
            return Err(reason);
        }
        if let Some(o) = output {
            if self.output.is_none() {
                let Some(Object::Texture(t)) = self
                    .device
                    .resources
                    .get(&(Kind::Texture as u32, o.texture.index))
                else {
                    return Err("keep the shared texture alive until teardown".into());
                };
                slot.texture = Some(t.raw.clone());
                self.output = Some(o);
            }
            self.pending.push_back(SharedFrame {
                submission,
                memory: slot.memory.clone(),
            });
        }
        Ok(submission)
    }

    /// Reap without waiting. A commit alone never releases a picture. The
    /// executor retires a submission after its final GPU signal or reports loss.
    pub fn poll(&mut self) -> Result<(Vec<Reply>, Option<SharedFrame>), String> {
        let replies = self.device.poll();
        if let Some(reason) = failure(&replies) {
            self.pending.clear();
            self.device.lose_device();
            return Err(reason);
        }
        let ready = self.pending.pop_front_if(|frame| {
            !self
                .device
                .flight
                .iter()
                .any(|f| f.submission == frame.submission)
        });
        Ok((replies, ready))
    }
}

impl Slot {
    fn bind(&mut self, device: &mut MetalDevice, output: Output) -> Result<(), String> {
        let Some(Object::Texture(t)) = device
            .resources
            .get_mut(&(Kind::Texture as u32, output.texture.index))
        else {
            return Err("keep the shared texture alive until teardown".into());
        };
        if self.texture.is_none() {
            self.texture = ffi::native("bind shared texture", || {
                self.memory.texture(&device.raw, &t.desc, 1)
            })?;
        }
        let raw = self
            .texture
            .as_ref()
            .ok_or("shared texture unavailable; reduce the pool size")?;
        t.raw = raw.clone();
        let Some(Object::View(v)) = device
            .resources
            .get_mut(&(Kind::TextureView as u32, output.view.index))
        else {
            return Err("keep the shared view alive until teardown".into());
        };
        v.raw = raw.clone();
        Ok(())
    }
}

fn failure(replies: &[Reply]) -> Option<String> {
    replies.iter().find_map(|r| match &r.body {
        ReplyBody::Refused(why) => Some(format!("command {}: {}", why.command_index, why.reason)),
        ReplyBody::Fault { reason, .. } => Some(reason.clone()),
        ReplyBody::DeviceLost { .. } => {
            Some("Metal device lost; recreate the shared target".into())
        }
        _ => None,
    })
}

// Only the render attachment rotates. Forbid aliases so a cached bind group,
// copy or second view cannot reach a slot that a reader still holds.
fn prepare(
    frame: &mut Frame,
    current: Option<Output>,
    picture: Option<Handle<Texture>>,
    clear: [f32; 4],
) -> Result<Option<Output>, String> {
    let texture = current.map(|o| o.texture).or(picture);
    let mut view = current.map(|o| o.view);
    let mut created = false;
    let mut cleared = false;
    if picture.is_some() {
        let [r, g, b, a] = clear;
        if !(0.0..=1.0).contains(&a) || [r, g, b].iter().any(|v| !(0.0..=a).contains(v)) {
            return Err("clear the shared target with premultiplied RGBA in 0 to 1".into());
        }
        if texture != picture {
            return Err("reuse the shared picture texture or create a new target".into());
        }
    }
    for command in &mut frame.commands {
        match command {
            Command::CreateTexture(h, desc) if Some(*h) == texture => {
                desc.usage = TextureUsage::RENDER_ATTACHMENT;
                created = true;
            }
            Command::CreateTextureView(h, t) if Some(*t) == texture => {
                if !created || view.is_some() {
                    return Err("create the shared texture and one full view together".into());
                }
                view = Some(*h);
            }
            Command::CreateTextureViewMip { texture: t, .. } if Some(*t) == texture => {
                return Err("use one full view of the shared target".into());
            }
            Command::Destroy(Kind::Texture, h) if texture.is_some_and(|t| h.index == t.index) => {
                return Err("keep the shared texture until teardown".into());
            }
            Command::Destroy(Kind::TextureView, h) if view.is_some_and(|v| h.index == v.index) => {
                return Err("keep the shared view until teardown".into());
            }
            Command::BeginRenderPass(pass) => {
                let Some(view) = view else { continue };
                for color in &mut pass.colors {
                    if color.resolve == Some(view) {
                        return Err("draw directly into the single-sample shared target".into());
                    }
                    if color.view != view {
                        continue;
                    }
                    if picture.is_none() || color.store != Store::Store {
                        return Err("store the shared attachment as this frame's picture".into());
                    }
                    if !cleared {
                        color.load = ColorLoad::Clear(clear.map(Scalar::new));
                        cleared = true;
                    }
                }
            }
            Command::Present { .. } | Command::ReadTexture { .. } => {
                return Err("omit presentation and texture readback on a shared target".into());
            }
            _ => {}
        }
    }
    match (picture, view, cleared) {
        (Some(texture), Some(view), true) => Ok(Some(Output { texture, view })),
        (None, _, _) => Ok(None),
        _ => Err("draw each shared picture into one full view at the pool size".into()),
    }
}

#[cfg(all(test, debug_assertions, any(target_os = "macos", target_env = "sim")))]
#[test]
fn a_commit_and_a_failed_buffer_never_publish_a_shared_frame() {
    let mut target = SharedTarget::new([4; 2], 1, Default::default()).unwrap();
    let texture = Handle::new(0, target.generation());
    let view = Handle::new(1, target.generation());
    let mut frame = Frame {
        bytes: Vec::new(),
        commands: vec![
            Command::CreateTexture(
                texture,
                TextureDesc {
                    size: Size {
                        width: 4,
                        height: 4,
                    },
                    samples: SampleCount::One,
                    usage: TextureUsage::RENDER_ATTACHMENT,
                    format: Format::Bgra8Unorm,
                    layers: 0,
                },
            ),
            Command::CreateTextureView(view, texture),
            Command::BeginRenderPass(PassDesc {
                colors: vec![ColorAttachment {
                    view,
                    resolve: None,
                    load: ColorLoad::Load,
                    store: Store::Store,
                }],
                depth: None,
                reads: vec![],
                pass: 1,
            }),
            Command::EndRenderPass,
        ],
    };
    assert!(
        target
            .submit(&mut frame, Some(texture), [1., 0., 0., 0.])
            .unwrap_err()
            .contains("premultiplied")
    );
    target.device.hold_completion_at(Some(0));
    target.submit(&mut frame, Some(texture), [0.; 4]).unwrap();
    let (replies, picture) = target.poll().unwrap();
    assert!(
        replies
            .iter()
            .any(|r| matches!(r.body, ReplyBody::Committed))
    );
    assert!(picture.is_none());
    assert!(!target.available());
    target.device.fail_next_command_buffer();
    assert!(target.poll().is_err());
    assert!(target.poll().unwrap().1.is_none());
}
