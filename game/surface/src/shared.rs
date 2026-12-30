use super::*;
use exact_gpu_device::Capabilities;
pub use exact_gpu_metal::SharedFrame;
use exact_gpu_metal::SharedTarget;

/// One offscreen world. Drive it on its frame thread and retire it on error.
pub struct SharedWorld<E> {
    world: Box<dyn World<E>>,
    target: SharedTarget,
    commands: Frame,
}

impl<E> SharedWorld<E> {
    /// Use a fresh world with baked Metal shaders at the requested view size.
    pub fn new(
        mut world: Box<dyn World<E>>,
        view: ViewFacts,
        slots: usize,
        caps: Capabilities,
    ) -> Result<Self, Refusal> {
        let mut target = SharedTarget::new(view.pixels()?, slots, caps).map_err(Refusal)?;
        world.shaders(Format::Bgra8Unorm, target.generation(), &mut |manifest| {
            target.register(manifest)
        })?;
        world.view(view)?;
        Ok(Self {
            world,
            target,
            commands: Frame {
                commands: Vec::new(),
                bytes: Vec::new(),
            },
        })
    }

    /// Deliver input and lifecycle events or collect the world's record.
    pub fn world(&mut self) -> &mut dyn World<E> {
        &mut *self.world
    }

    /// Draw over premultiplied RGBA, or return None without advancing the
    /// world when all slots are busy. Use [0.; 4] for a transparent background.
    pub fn frame(
        &mut self,
        clock: FrameClock,
        clear: [f32; 4],
    ) -> Result<Option<FrameAnswer>, Failed> {
        if !self.target.available() {
            return Ok(None);
        }
        self.commands.commands.clear();
        self.commands.bytes.clear();
        let answer = self.world.frame(clock, &mut self.commands)?;
        if answer.picture.is_some() || !self.commands.commands.is_empty() {
            self.target
                .submit(&mut self.commands, answer.picture, clear)
                .map_err(|why| Failed {
                    inputs: answer.inputs,
                    why: Refusal(why),
                })?;
        }
        Ok(Some(answer))
    }

    /// Take the oldest completed picture, if any, and deliver device replies.
    pub fn poll(&mut self) -> Result<Option<SharedFrame>, Refusal> {
        let (replies, picture) = self.target.poll().map_err(Refusal)?;
        self.world.replies(&replies);
        Ok(picture)
    }
}
