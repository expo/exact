//! Zeroing of new textures that no pass and no upload fills.
use super::*;
use transfer::mip_size;

pub(super) fn clear_texture_mip(
    blit: &ProtocolObject<dyn MTLBlitCommandEncoder>,
    zeros: &ProtocolObject<dyn MTLBuffer>,
    t: &TextureData,
    level: u32,
) {
    let (_, bh) = t.desc.format.block_size();
    let Size { width, height } = mip_size(t, level);
    let pitch = (t.desc.format.row_bytes(width) as usize).next_multiple_of(256);
    let block_rows = t.desc.format.block_rows(height) as usize;
    let rows = (zeros.length() / pitch).max(1);
    for layer in 0..t.desc.slices(level) {
        for first in (0..block_rows).step_by(rows) {
            let count = rows.min(block_rows - first);
            let y = (first * bh as usize) as u32;
            let rect = Rect {
                x: 0,
                y,
                width,
                height: (height - y).min((count * bh as usize) as u32),
            };
            ffi::TextureCopy {
                buffer: zeros,
                offset: 0,
                pitch,
                texture: &t.raw,
                rect,
                layer,
                level,
            }
            .encode(blit, false);
        }
    }
}

pub(super) fn clear_multisample(
    scope: &ffi::EncoderScope<'_>,
    t: &TextureData,
    count: &mut MetalCounters,
) -> Result<(), String> {
    let pass = ffi::pass_descriptor()?;
    if t.desc.format.is_depth() {
        let a = ffi::pass_depth(&pass)?;
        a.setTexture(Some(&t.raw));
        a.setLoadAction(MTLLoadAction::Clear);
        a.setClearDepth(0.);
        a.setStoreAction(MTLStoreAction::Store);
    } else {
        let a = ffi::pass_color(&pass, 0)?;
        a.setTexture(Some(&t.raw));
        a.setLoadAction(MTLLoadAction::Clear);
        a.setClearColor(MTLClearColor {
            red: 0.,
            green: 0.,
            blue: 0.,
            alpha: 0.,
        });
        a.setStoreAction(MTLStoreAction::Store);
    }
    scope
        .open(
            scope
                .cmd
                .renderCommandEncoderWithDescriptor(&pass)
                .ok_or("Metal clear encoder allocation failed")?,
        )
        .end();
    count.encoders_opened(1);
    Ok(())
}
