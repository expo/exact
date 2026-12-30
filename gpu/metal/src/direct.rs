//! Writes that the processor makes in memory it shares with the GPU, without a blit encoder.
//!
//! On a Mac the first blit encoder has the driver keep about 60 MB until the process has drawn
//! nothing for a second or two. A write needs none when no work of the GPU can still read or change
//! what it writes: this frame made it, or no earlier frame is in flight, and no encoder of this frame
//! has used it.
use super::*;
use std::collections::HashSet;

/// The most bytes that are written so into a texture. The driver reorders its pixels on this thread,
/// and the GPU does that for larger ones. A display's table of colours has 281 KiB.
const TEXTURE: usize = 320 << 10;

pub(super) struct Direct {
    shares: bool,
    is_idle: bool,
    /// How many of the frame's commands come after its last write.
    after: usize,
    /// The addresses of the buffers and textures that an encoder of this frame uses.
    used: HashSet<usize>,
    uses_any: bool,
}

/// Whether the processor writes textures of this kind in place. The Simulator's stay with the GPU.
pub(super) fn is_shared(
    device: &ProtocolObject<dyn MTLDevice>,
    d: &TextureDesc,
    levels: u32,
) -> bool {
    device.hasUnifiedMemory()
        && !cfg!(target_env = "sim")
        && d.usage == TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST
        && d.shape() == TextureShape::D2
        && d.layers == 0
        && d.samples == SampleCount::One
        && levels == 1
        && matches!(
            d.format,
            Format::R8Unorm
                | Format::Rgba8Unorm
                | Format::Bgra8Unorm
                | Format::Rgba8UnormSrgb
                | Format::Rgba16Float
        )
}

fn address<T: ?Sized>(object: &T) -> usize {
    std::ptr::from_ref(object).cast::<()>() as usize
}

impl Direct {
    pub fn new(device: &MetalDevice, commands: &[Command]) -> Self {
        #[cfg(debug_assertions)]
        let is_held = device.hold.is_some();
        #[cfg(not(debug_assertions))]
        let is_held = false;
        let is_write = |command: &Command| {
            use Command::{WriteBuffer, WriteTexture, WriteTextureMip};
            matches!(
                command,
                WriteBuffer { .. } | WriteTexture(..) | WriteTextureMip(..)
            )
        };
        let shares = device.raw.hasUnifiedMemory();
        let after = commands.iter().rev().take_while(|c| !is_write(c)).count();
        Self {
            shares,
            is_idle: device.flight.is_empty() && !is_held,
            after,
            used: HashSet::new(),
            uses_any: false,
        }
    }

    /// Notes that an encoder uses a buffer or a texture.
    pub fn uses<T: ?Sized>(&mut self, object: &T) {
        self.used.insert(address(object));
    }

    /// Notes that an encoder may use all there is.
    pub fn uses_any(&mut self) {
        self.uses_any = true;
    }

    fn is_free<T: ?Sized>(&self, object: &T, is_new: bool) -> bool {
        self.shares
            && (is_new || self.is_idle)
            && !self.uses_any
            && !self.used.contains(&address(object))
    }

    /// Whether the processor may write a buffer now.
    pub fn writes_buffer(
        &self,
        r: &Resources<'_>,
        index: u32,
        buffer: &ProtocolObject<dyn MTLBuffer>,
    ) -> bool {
        let is_new = r.staged.contains_key(&(Kind::Buffer as u32, index));
        self.is_free(buffer, is_new)
    }

    /// Whether the processor may write so many bytes of a texture now.
    pub fn writes_texture(
        &self,
        r: &Resources<'_>,
        index: u32,
        t: &TextureData,
        bytes: usize,
    ) -> bool {
        let is_new = r.staged.contains_key(&(Kind::Texture as u32, index));
        bytes <= TEXTURE && t.is_shared() && self.is_free(&*t.raw, is_new)
    }

    /// Notes what a render pass uses, if one of the `rest` commands from its end on writes.
    pub fn renders(
        &mut self,
        pass: &PassDesc,
        commands: &[Command],
        rest: usize,
        r: &Resources<'_>,
    ) {
        if !self.shares || self.uses_any || rest <= self.after {
            return;
        }
        let targets = pass.colors.iter().flat_map(|a| [Some(a.view), a.resolve]);
        for view in targets.flatten().chain(pass.depth.iter().map(|d| d.view)) {
            self.uses(&*r.texture(r.view_data(view.index).texture).raw);
        }
        for h in &pass.reads {
            self.uses(&*r.texture(h.index).raw);
        }
        for command in commands {
            match command {
                Command::SetVertexBuffer(_, h, ..)
                | Command::SetIndexBuffer(h, ..)
                | Command::DrawIndirect(h, ..)
                | Command::DrawIndexedIndirect(h, ..) => self.uses(r.buffer(h.index)),
                Command::MultiDrawIndirectCount(h, _, count, ..)
                | Command::MultiDrawIndexedIndirectCount(h, _, count, ..) => {
                    self.uses(r.buffer(h.index));
                    self.uses(r.buffer(count.index));
                }
                Command::SetBindGroup(_, h) | Command::SetBindGroupOffsets(_, h, _) => {
                    for (_, bound) in r.group(h.index) {
                        match bound {
                            Bound::Buffer(buffer, ..) => self.uses(&**buffer),
                            Bound::Texture(t) => self.samples(t),
                            Bound::Heap(heap) => heap.textures.iter().for_each(|t| self.samples(t)),
                            Bound::Sampler(_) => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// A view of some mips is a texture of its own.
    fn samples(&mut self, t: &ProtocolObject<dyn MTLTexture>) {
        self.uses(t);
        if let Some(whole) = t.parentTexture() {
            self.uses(&*whole);
        }
    }
}

impl TextureData {
    /// Whether the processor writes its pixels in place, see [`is_shared`].
    pub fn is_shared(&self) -> bool {
        !self.layer_backed
            && self.sparse.is_none()
            && self.raw.storageMode() == MTLStorageMode::Shared
    }
}
