//! What a driver offers, against what the baked shaders and the executor rely on.
use exact_gpu_device::Stages;
use exact_gpu_manifest::gles::{TEXTURE_UNITS, UNIFORM_BLOCKS, first_units};
use std::ffi::CStr;

/// The most colour targets of a pass, which every driver has.
pub(crate) const TARGETS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    version: (i32, i32),
    vertex_units: i32,
    fragment_units: i32,
    all_units: i32,
    vertex_blocks: i32,
    fragment_blocks: i32,
    block_points: i32,
    /// Pixels of a texture's side.
    pub side: u32,
    pub layers: u32,
    /// Bytes of a uniform binding, and the step of its offset.
    pub block_bytes: u64,
    pub block_step: u64,
    /// Vertex attributes, vertex buffers, and the greatest stride and offset of each.
    pub attributes: u32,
    pub vertex_buffers: u32,
    pub stride: u64,
    pub attribute_offset: u64,
    /// `Rgba16Float` can be a target.
    pub half_targets: bool,
    pub anisotropy: bool,
    /// The driver's draw that adds a base vertex.
    pub base_vertex: Option<&'static CStr>,
}

impl Limits {
    pub fn read(number: impl Fn(u32) -> i32, extensions: &str) -> Self {
        let has = |name| extensions.split(' ').any(|it| it == name);
        let count = |name| number(name).max(0) as u32;
        let version = (number(0x821B), number(0x821C));
        let base_vertex = if version >= (3, 2) {
            Some(c"glDrawElementsInstancedBaseVertex")
        } else if has("GL_EXT_draw_elements_base_vertex") {
            Some(c"glDrawElementsInstancedBaseVertexEXT")
        } else if has("GL_OES_draw_elements_base_vertex") {
            Some(c"glDrawElementsInstancedBaseVertexOES")
        } else {
            None
        };
        Self {
            version,
            vertex_units: number(0x8B4C),
            fragment_units: number(0x8872),
            all_units: number(0x8B4D),
            vertex_blocks: number(0x8A2B),
            fragment_blocks: number(0x8A2D),
            block_points: number(0x8A2F),
            side: count(0x0D33),
            layers: count(0x88FF),
            block_bytes: count(0x8A30).into(),
            // A bound size is rounded up to whole vectors, which must stay inside the store.
            block_step: count(0x8A34).max(16).into(),
            attributes: count(0x8869),
            vertex_buffers: count(0x82DA),
            stride: count(0x82E5).into(),
            attribute_offset: count(0x82D9).into(),
            half_targets: version >= (3, 2)
                || has("GL_EXT_color_buffer_half_float")
                || has("GL_EXT_color_buffer_float"),
            anisotropy: has("GL_EXT_texture_filter_anisotropic"),
            base_vertex,
        }
    }

    /// Refuses a driver without what the bake relies on, by the limit's name.
    pub fn check(&self) -> Result<(), String> {
        let (major, minor) = self.version;
        if self.version < (3, 1) {
            return Err(format!(
                "OpenGL ES 3.1 is missing, the driver has {major}.{minor}; fix: use the Vulkan device"
            ));
        }
        let (first_unit, first_block) = first_units(Stages::Fragment);
        let (units, blocks) = (TEXTURE_UNITS as i32, UNIFORM_BLOCKS as i32);
        let (first_unit, first_block) = (first_unit as i32, first_block as i32);
        let needs = [
            (
                "GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS",
                self.vertex_units,
                units,
            ),
            ("GL_MAX_TEXTURE_IMAGE_UNITS", self.fragment_units, units),
            (
                "GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS",
                self.all_units,
                first_unit + units,
            ),
            ("GL_MAX_VERTEX_UNIFORM_BLOCKS", self.vertex_blocks, blocks),
            (
                "GL_MAX_FRAGMENT_UNIFORM_BLOCKS",
                self.fragment_blocks,
                blocks,
            ),
            (
                "GL_MAX_UNIFORM_BUFFER_BINDINGS",
                self.block_points,
                first_block + blocks,
            ),
            ("GL_MAX_TEXTURE_SIZE", self.side as i32, 2048),
        ];
        match needs.iter().find(|(_, has, needs)| has < needs) {
            Some((name, has, needs)) => Err(format!(
                "OpenGL ES {name} is {has}, and the shaders need {needs}; fix: use the Vulkan device"
            )),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The least that ES 3.1 promises (tables 20.40 to 20.46), with `name` at `value`.
    fn promised(name: u32, value: i32, extensions: &str) -> Limits {
        let least = |asked| match asked {
            _ if asked == name => value,
            0x821B => 3,
            0x821C => 1,
            0x8B4C | 0x8872 | 0x8869 | 0x82DA => 16,
            0x8B4D => 48,
            0x8A2B | 0x8A2D => 12,
            0x8A2F => 36,
            0x0D33 => 2048,
            0x88FF => 256,
            0x8A30 => 16_384,
            0x8A34 => 256,
            0x82E5 => 2048,
            0x82D9 => 2047,
            other => panic!("{other:#x} has no least value here"),
        };
        Limits::read(least, extensions)
    }

    #[test]
    fn the_least_that_es_3_1_promises_is_enough() {
        let limits = promised(0, 0, "");
        assert_eq!(limits.check(), Ok(()));
        assert!(!limits.half_targets && limits.base_vertex.is_none());
        let more = promised(
            0,
            0,
            "GL_A GL_EXT_color_buffer_half_float GL_OES_draw_elements_base_vertex",
        );
        assert!(more.half_targets);
        assert_eq!(
            more.base_vertex,
            Some(c"glDrawElementsInstancedBaseVertexOES")
        );
    }

    #[test]
    fn seeded_a_missing_limit_is_refused_by_name() {
        for (name, value, says) in [
            (0x821C, 0, "OpenGL ES 3.1 is missing, the driver has 3.0"),
            (
                0x8B4C,
                0,
                "GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS is 0, and the shaders need 16",
            ),
            (
                0x8B4D,
                31,
                "GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS is 31, and the shaders need 32",
            ),
            (
                0x8A2D,
                11,
                "GL_MAX_FRAGMENT_UNIFORM_BLOCKS is 11, and the shaders need 12",
            ),
            (
                0x0D33,
                1024,
                "GL_MAX_TEXTURE_SIZE is 1024, and the shaders need 2048",
            ),
        ] {
            let why = promised(name, value, "").check().unwrap_err();
            assert!(why.contains(says), "{why}");
        }
    }
}
