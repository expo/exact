//! A device generation uploads small images and geometry with its
//! first draw. Larger sets share one cursor and a fixed staging budget per
//! submission.
use super::*;
use std::borrow::Cow;

pub(crate) const IMAGE_BYTES: usize = 2 << 20;

type Generate = dyn Fn(u32, usize, &mut Vec<u8>);
pub(crate) enum Pixels {
    Bytes(Cow<'static, [u8]>),
    Rows(Box<Generate>),
}

type WriteImage = fn(&mut Image, &mut Gpu, &mut Writer, &mut Cursor, usize) -> bool;

pub(crate) struct Image {
    pub binding: u32,
    pub size: [u32; 2],
    pub pixels: Pixels,
    pub levels: u32,
    pub dirty: bool,
    pub texture: Option<Handle<Texture>>,
    pub write: WriteImage,
}

#[derive(Default)]
pub(crate) struct Cursor {
    slot: usize,
    image: usize,
    geometry: usize,
    mesh_slot: usize,
    mip: u32,
    row: u32,
    offset: usize,
    stage_images: bool,
    stage_geometry: bool,
    started: bool,
}

impl Cursor {
    pub fn pending(&self, slots: usize) -> bool {
        (self.stage_images && self.slot < slots) || (self.stage_geometry && self.mesh_slot < slots)
    }
}

impl Image {
    /// The command uses a u32 range and the frame's Vec uses signed pointer offsets.
    pub fn fits(offset: usize, length: usize) -> bool {
        let limit = (u32::MAX as usize).min(isize::MAX as usize);
        offset.checked_add(length).is_some_and(|end| end <= limit)
    }

    pub(crate) fn len(&self) -> usize {
        match &self.pixels {
            Pixels::Bytes(bytes) => bytes.len(),
            Pixels::Rows(_) => (self.size[0] * 4 * self.size[1]) as usize,
        }
    }

    /// Registration selects the writer so single-level games omit mip commands.
    #[inline(always)]
    pub fn write<const MIPS: bool>(
        &mut self,
        gpu: &mut Gpu,
        w: &mut Writer,
        at: &mut Cursor,
        limit: usize,
        format: Format,
    ) -> bool {
        if !Self::fits(0, limit) {
            let [width, height] = self.size;
            if format == Format::R8Unorm {
                crate::refusal::r8_texture(self.binding, width, height, self.len());
            }
            if !MIPS {
                crate::refusal::texture(self.binding, width, height);
            }
            crate::refusal::mip_texture(self.binding, width, height, self.levels as usize);
        }
        while at.mip < self.levels {
            let [width, height] = if MIPS {
                self.size.map(|n| (n >> at.mip).max(1))
            } else {
                self.size
            };
            let pitch = width * format.bytes_per_pixel();
            let room = limit.saturating_sub(w.bytes.len()) / pitch as usize;
            let rows = (height - at.row).min(room as u32);
            if rows == 0 {
                return false;
            }
            if at.offset == 0 && self.texture.is_none() {
                self.dirty = false;
                let desc = TextureDesc {
                    size: extent(self.size),
                    format,
                    usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
                    samples: SampleCount::One,
                    layers: 0,
                };
                self.texture = Some(gpu.create_texture::<MIPS>(w, desc, self.levels));
            }
            let texture = self.texture.unwrap();
            let length = rows * pitch;
            let offset = w.bytes.len() as u32;
            let end = at.offset + length as usize;
            match &self.pixels {
                Pixels::Bytes(bytes) => w.bytes.extend_from_slice(&bytes[at.offset..end]),
                Pixels::Rows(generate) => generate(at.row, length as usize, &mut w.bytes),
            }
            let region = Rect {
                x: 0,
                y: at.row,
                width,
                height: rows,
            };
            let bytes = ByteRange { offset, length };
            w.push(if MIPS && at.mip != 0 {
                Command::WriteTextureMip(texture, region, bytes, pitch, 0, at.mip)
            } else {
                Command::WriteTexture(texture, region, bytes, pitch, 0)
            });
            w.written += length as u64;
            at.row += rows;
            at.offset = end;
            if at.row != height {
                return false;
            }
            at.row = 0;
            at.mip += 1;
        }
        true
    }
}

impl Gpu {
    pub(crate) fn queue_images(&mut self, slots: &mut [Slot]) {
        if self
            .images
            .as_ref()
            .is_some_and(|at| at.stage_images && at.stage_geometry)
        {
            return;
        }
        let (mut images, mut geometry) = (0usize, 0usize);
        for (n, slot) in slots.iter_mut().enumerate() {
            if n >= self.made.len() {
                for image in &slot.registered.textures {
                    images = images.saturating_add(image.len());
                }
            }
            for mesh in &mut slot.registered.geometry {
                geometry = geometry.saturating_add(mesh.vertices.pending_bytes());
                if let Some(indices) = &mut mesh.indices {
                    geometry = geometry.saturating_add(indices.pending_bytes());
                }
            }
        }
        // Leave a small atlas or mesh on the draw when the other needs uploads.
        // If only the combined set is too large, stage the geometry.
        let stage_images = images > IMAGE_BYTES;
        let stage_geometry = if stage_images {
            geometry > IMAGE_BYTES
        } else {
            images.saturating_add(geometry) > IMAGE_BYTES
        };
        if !stage_images && !stage_geometry {
            return;
        }
        let at = self.images.get_or_insert_with(|| {
            Box::new(Cursor {
                slot: self.made.len(),
                ..Default::default()
            })
        });
        at.stage_images |= stage_images;
        at.stage_geometry |= stage_geometry;
    }

    /// A write may widen a list even after its last chunk was submitted.
    pub(crate) fn geometry_changed(&mut self, slots: &mut [Slot], slot: usize) {
        if self.targets.is_some() {
            return;
        }
        if let Some(at) = self.images.as_mut().filter(|at| at.stage_geometry) {
            if slot <= at.mesh_slot {
                at.mesh_slot = slot;
                at.geometry = 0;
            }
        } else {
            self.queue_images(slots);
        }
    }

    pub(crate) fn must_finish_upload(&self) -> bool {
        self.images
            .as_ref()
            .is_some_and(|at| at.stage_images || at.started)
    }

    pub(crate) fn write_images(&mut self, slots: &mut [Slot], w: &mut Writer) {
        let mut at = self.images.take().unwrap();
        at.started = true;
        if at.stage_images {
            while let Some(slot) = slots.get_mut(at.slot) {
                while let Some(image) = slot.registered.textures.get_mut(at.image) {
                    if !(image.write)(image, self, w, &mut at, IMAGE_BYTES) {
                        self.images = Some(at);
                        return;
                    }
                    at.image += 1;
                    at.mip = 0;
                    at.offset = 0;
                }
                at.slot += 1;
                at.image = 0;
            }
        }
        if at.stage_geometry {
            'meshes: while let Some(slot) = slots.get_mut(at.mesh_slot) {
                while let Some(mesh) = slot.registered.geometry.get_mut(at.geometry) {
                    if w.bytes.len() == IMAGE_BYTES {
                        break 'meshes;
                    }
                    mesh.allocate(self, w);
                    if !mesh.upload(self, w, IMAGE_BYTES) {
                        break 'meshes;
                    }
                    at.geometry += 1;
                }
                at.mesh_slot += 1;
                at.geometry = 0;
            }
        }
        self.images = Some(at);
    }

    pub(super) fn refresh_image(
        &mut self,
        w: &mut Writer,
        image: &mut Image,
        texture: Handle<Texture>,
    ) {
        image.texture = Some(texture);
        let limit = w.bytes.len().saturating_add(image.len());
        (image.write)(image, self, w, &mut Cursor::default(), limit);
        image.texture = None;
        image.dirty = false;
    }

    /// A view exposes every mip, so it must follow the last write on Metal.
    pub(super) fn immutable(
        &mut self,
        w: &mut Writer,
        image: &mut Image,
    ) -> (Handle<Texture>, Handle<TextureView>) {
        if image.texture.is_none() {
            let limit = w.bytes.len().saturating_add(image.len());
            (image.write)(image, self, w, &mut Cursor::default(), limit);
        }
        let texture = image.texture.take().unwrap();
        (texture, self.full_view(w, texture))
    }
}
