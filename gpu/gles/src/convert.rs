//! Interface values to OpenGL ES values.
use crate::ffi::{Texels, gl};
use exact_gpu_device::*;
use exact_gpu_manifest::gles::STORAGE_ROW;

/// How a texture holds a pixel, and how a write gives it.
#[derive(Clone, Copy)]
pub(crate) struct Pixel {
    pub stored: u32,
    pub format: u32,
    pub kind: u32,
    pub bytes: u32,
}

const fn pixel(stored: u32, format: u32, kind: u32, bytes: u32) -> Pixel {
    Pixel {
        stored,
        format,
        kind,
        bytes,
    }
}

/// A texel of a storage buffer.
pub(crate) const STORAGE: Pixel = pixel(gl::RGBA32UI, gl::RGBA_INTEGER, gl::UNSIGNED_INT, 16);

/// The formats of the pictures that a scene draws and reads.
pub(crate) fn format(format: Format) -> Option<Pixel> {
    Some(match format {
        Format::Rgba8Unorm => pixel(gl::RGBA8, gl::RGBA, gl::UNSIGNED_BYTE, 4),
        Format::Rgba8UnormSrgb => pixel(gl::SRGB8_ALPHA8, gl::RGBA, gl::UNSIGNED_BYTE, 4),
        Format::R8Unorm => pixel(gl::R8, gl::RED, gl::UNSIGNED_BYTE, 1),
        Format::Rgba16Float => pixel(gl::RGBA16F, gl::RGBA, gl::HALF_FLOAT, 8),
        Format::Depth32Float => pixel(gl::DEPTH_COMPONENT32F, gl::DEPTH_COMPONENT, gl::FLOAT, 4),
        _ => return None,
    })
}

/// The boxes of a storage buffer's texture that hold a range of its bytes, and where each
/// starts in the buffer: the end of a row, whole rows, and the start of a row.
pub(crate) fn storage_boxes(offset: u64, length: u64) -> Vec<(Texels, usize)> {
    let row = u64::from(STORAGE_ROW);
    let end = match length {
        0 => 0,
        _ => (offset + length).div_ceil(16),
    };
    let mut at = offset / 16;
    let mut boxes = Vec::new();
    while at < end {
        let x = at % row;
        let rows = if x == 0 { (end - at) / row } else { 0 };
        let width = if rows > 0 {
            row
        } else {
            (row - x).min(end - at)
        };
        let height = rows.max(1);
        let texels = Texels {
            origin: [x as u32, (at / row) as u32],
            size: [width as u32, height as u32],
            ..Texels::default()
        };
        boxes.push((texels, at as usize * 16));
        at += width * height;
    }
    boxes
}

/// An attribute's parts and their type.
pub(crate) fn vertex(format: VertexFormat) -> (i32, u32) {
    match format {
        VertexFormat::Float32 => (1, gl::FLOAT),
        VertexFormat::Float32x2 => (2, gl::FLOAT),
        VertexFormat::Float32x3 => (3, gl::FLOAT),
        VertexFormat::Float32x4 => (4, gl::FLOAT),
        VertexFormat::Uint32 => (1, gl::UNSIGNED_INT),
        VertexFormat::Unorm8x4 => (4, gl::UNSIGNED_BYTE),
    }
}

pub(crate) fn vertex_bytes(format: VertexFormat) -> u64 {
    match format {
        VertexFormat::Unorm8x4 => 4,
        other => vertex(other).0 as u64 * 4,
    }
}

/// `GL_POINTS` to `GL_TRIANGLE_STRIP`.
pub(crate) fn topology(topology: Topology) -> u32 {
    match topology {
        Topology::PointList => 0,
        Topology::LineList => 1,
        Topology::LineStrip => 3,
        Topology::TriangleList => 4,
        Topology::TriangleStrip => 5,
    }
}

/// The type of an index and its bytes.
pub(crate) fn index(format: IndexFormat) -> (u32, u64) {
    match format {
        IndexFormat::Uint16 => (gl::UNSIGNED_SHORT, 2),
        IndexFormat::Uint32 => (gl::UNSIGNED_INT, 4),
    }
}

/// `GL_NEVER` to `GL_ALWAYS`, in the interface's order.
pub(crate) fn compare(compare: Compare) -> u32 {
    gl::NEVER + compare as u32
}

/// A blend factor. In an alpha slot the colour factors read alpha.
pub(crate) fn factor(factor: BlendFactor) -> u32 {
    match factor {
        BlendFactor::Zero => 0,
        BlendFactor::One => 1,
        BlendFactor::Src => 0x0300,
        BlendFactor::OneMinusSrc => 0x0301,
        BlendFactor::SrcAlpha => 0x0302,
        BlendFactor::OneMinusSrcAlpha => 0x0303,
        BlendFactor::DstAlpha => 0x0304,
        BlendFactor::OneMinusDstAlpha => 0x0305,
        BlendFactor::Dst => 0x0306,
        BlendFactor::OneMinusDst => 0x0307,
        BlendFactor::Constant => 0x8001,
        BlendFactor::OneMinusConstant => 0x8002,
    }
}

pub(crate) fn operation(operation: BlendOp) -> u32 {
    match operation {
        BlendOp::Add => 0x8006,
        BlendOp::Min => 0x8007,
        BlendOp::Max => 0x8008,
        BlendOp::Subtract => 0x800A,
        BlendOp::ReverseSubtract => 0x800B,
    }
}

pub(crate) fn address(mode: AddressMode) -> u32 {
    match mode {
        AddressMode::ClampToEdge => gl::CLAMP_TO_EDGE,
        AddressMode::Repeat => gl::REPEAT,
        AddressMode::MirrorRepeat => gl::MIRRORED_REPEAT,
    }
}

pub(crate) fn magnify(filter: Filter) -> u32 {
    match filter {
        Filter::Nearest => gl::NEAREST,
        Filter::Linear => gl::LINEAR,
    }
}

pub(crate) fn minify(filter: Filter, mips: Filter) -> u32 {
    match (filter, mips) {
        (Filter::Nearest, Filter::Nearest) => gl::NEAREST_MIPMAP_NEAREST,
        (Filter::Linear, Filter::Nearest) => gl::LINEAR_MIPMAP_NEAREST,
        (Filter::Nearest, Filter::Linear) => gl::NEAREST_MIPMAP_LINEAR,
        (Filter::Linear, Filter::Linear) => gl::LINEAR_MIPMAP_LINEAR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storage_write_touches_only_its_own_texels() {
        const ROW: u64 = STORAGE_ROW as u64 * 16;
        let boxes = |offset, length| -> Vec<_> {
            let boxes = storage_boxes(offset, length).into_iter();
            boxes.map(|(t, at)| (t.origin, t.size, at)).collect()
        };
        assert_eq!(boxes(4, 0), []);
        // Four bytes inside a texel, and across two.
        assert_eq!(boxes(20, 4), [([1, 0], [1, 1], 16)]);
        assert_eq!(boxes(12, 8), [([0, 0], [2, 1], 0)]);
        assert_eq!(boxes(0, ROW * 2), [([0, 0], [1024, 2], 0)]);
        let end = ROW as usize - 16;
        assert_eq!(
            boxes(ROW - 16, ROW * 3 + 32),
            [
                ([1023, 0], [1, 1], end),
                ([0, 1], [1024, 3], ROW as usize),
                ([0, 4], [1, 1], ROW as usize * 4),
            ]
        );
    }
}
