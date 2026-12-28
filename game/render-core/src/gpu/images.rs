//! A device generation uploads small immutable images with its first draw.
//! Larger sets share one cursor and a fixed amount of staging per submission.
use super::*;
use std::borrow::Cow;

pub(crate) const IMAGE_BYTES: usize = 2 << 20;

type Generate = dyn Fn(u32, &mut [u8]);
pub(crate) enum Pixels {
    Bytes(Cow<'static, [u8]>),
    Rows(Box<Generate>),
}

type MakeImage = fn(&mut Gpu, &mut Writer, &Image) -> (Handle<Texture>, Handle<TextureView>);
type WriteImage = fn(&Image, &mut Writer, Handle<Texture>, &mut Cursor, usize) -> bool;

pub(crate) struct Image {
    pub binding: u32,
    pub size: [u32; 2],
    pub rgba: Pixels,
    pub levels: u32,
    pub make: MakeImage,
    pub write: WriteImage,
}

#[derive(Default)]
pub(crate) struct Cursor {
    slot: usize,
    image: usize,
    mip: u32,
    row: u32,
    offset: usize,
}

impl Image {
    /// The command uses a u32 range and the frame's Vec uses signed pointer offsets.
    pub fn fits(offset: usize, length: usize) -> bool {
        let limit = (u32::MAX as usize).min(isize::MAX as usize);
        offset.checked_add(length).is_some_and(|end| end <= limit)
    }

    fn len(&self) -> usize {
        match &self.rgba {
            Pixels::Bytes(bytes) => bytes.len(),
            Pixels::Rows(_) => (self.size[0] * 4 * self.size[1]) as usize,
        }
    }

    /// Registration selects the writer so single-level games omit mip commands.
    pub fn write<const MIPS: bool>(
        &self,
        w: &mut Writer,
        texture: Handle<Texture>,
        at: &mut Cursor,
        limit: usize,
    ) -> bool {
        while at.mip < self.levels {
            let [width, height] = self.size.map(|n| (n >> at.mip).max(1));
            let pitch = width * 4;
            let room = limit.saturating_sub(w.bytes.len()) / pitch as usize;
            let rows = (height - at.row).min(room as u32);
            if rows == 0 {
                return false;
            }
            let length = rows * pitch;
            let offset = w.bytes.len() as u32;
            let end = at.offset + length as usize;
            match &self.rgba {
                Pixels::Bytes(bytes) => w.bytes.extend_from_slice(&bytes[at.offset..end]),
                Pixels::Rows(generate) => {
                    let start = w.bytes.len();
                    w.bytes.resize(start + length as usize, 0);
                    for (y, row) in
                        (at.row..).zip(w.bytes[start..].chunks_exact_mut(pitch as usize))
                    {
                        generate(y, row);
                    }
                }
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
    pub(crate) fn queue_images(&mut self, slots: &[Slot]) {
        if self.images.is_some() {
            return;
        }
        let mut room = IMAGE_BYTES;
        for slot in &slots[self.made.len()..] {
            for image in &slot.registered.textures {
                let Some(left) = room.checked_sub(image.len()) else {
                    self.images = Some(Box::new(Cursor {
                        slot: self.made.len(),
                        ..Default::default()
                    }));
                    return;
                };
                room = left;
            }
        }
    }

    pub(crate) fn write_images(&mut self, slots: &[Slot], w: &mut Writer) {
        let at = self.images.as_deref_mut().unwrap();
        while let Some(slot) = slots.get(at.slot) {
            while let Some(image) = slot.registered.textures.get(at.image) {
                let texture = self.made[at.slot].textures[at.image].1;
                if !(image.write)(image, w, texture, at, IMAGE_BYTES) {
                    return;
                }
                at.image += 1;
                at.mip = 0;
                at.offset = 0;
            }
            at.slot += 1;
            at.image = 0;
        }
        self.images = None;
    }

    pub(crate) fn immutable<const MIPS: bool>(
        &mut self,
        w: &mut Writer,
        image: &Image,
    ) -> (Handle<Texture>, Handle<TextureView>) {
        let (texture, view) = self.make_texture_sampled::<MIPS>(
            w,
            image.size,
            Format::Rgba8Unorm,
            TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
            SampleCount::One,
            image.levels,
        );
        if self.images.is_none() {
            if !Image::fits(w.bytes.len(), image.len()) {
                crate::refusal::mip_texture(
                    image.binding,
                    image.size[0],
                    image.size[1],
                    image.levels as usize,
                );
            }
            let limit = w.bytes.len() + image.len();
            image.write::<MIPS>(w, texture, &mut Cursor::default(), limit);
        }
        (texture, view)
    }
}
