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

    /// See [`World::admit`].
    pub fn admit(&mut self, input: Input<'_, E>) -> Result<(), Refusal> {
        self.world.admit(input)
    }

    /// See [`World::state`].
    pub fn state(&mut self, event: Event, at: WallTime) -> Result<(), Refusal> {
        self.world.state(event, at)
    }

    /// Lowers the rate that the next answer allows. The world hears the worse level
    /// as memory pressure, because heat makes a game shrink its picture and the pool
    /// has one size.
    pub fn pressure(&mut self, memory: Level, thermal: Level) {
        self.world.pressure(memory.max(thermal), Level::Nominal);
    }

    /// See [`World::record`].
    pub fn record(&mut self, out: &mut String) -> Result<RecordAnswer, Refusal> {
        self.world.record(out)
    }

    /// See [`World::save`].
    pub fn save(&mut self, at: WallTime) -> Result<Vec<u8>, Refusal> {
        self.world.save(at)
    }

    /// Draw over premultiplied RGBA, or return None without advancing the
    /// world when all slots are busy. Use [0.; 4] for a transparent background. A
    /// clear that is not premultiplied is refused without advancing the world.
    pub fn frame(
        &mut self,
        clock: FrameClock,
        clear: [f32; 4],
    ) -> Result<Option<FrameAnswer>, Failed> {
        self.target.check(clear).map_err(Refusal)?;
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
