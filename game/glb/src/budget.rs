//! What a caller lets one converted file take.

use crate::Fault;

/// The most that converting one file may take. Every count is compared with it
/// before the memory it stands for is allocated, and a refusal names the field.
///
/// The defaults suit a preview on a phone. A model's record is also at most
/// [128 MiB](exact_game_asset::model::MAX_BYTES), whatever the budget says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Bytes of the file's parsed JSON.
    pub document_bytes: usize,
    /// Bytes of the model's record with each mesh drawn once: vertices after
    /// expansion (36 bytes, 56 with a skin), triangles (12 bytes), materials
    /// nodes and morph targets (one possible delta per target per vertex).
    pub geometry_bytes: u64,
    /// Bytes that further nodes with a mesh already drawn add. The record holds
    /// each instance's vertices and triangles.
    pub instance_bytes: u64,
    /// Bytes of the animations' keys, tracks, names and markers.
    pub animation_bytes: u64,
    /// Bytes of all retained pictures in the chosen encoding with their mips. A picture used for both
    /// colour and data counts twice.
    pub picture_bytes: u64,
    /// Bytes that decoding one picture may hold for a moment. Pictures are
    /// decoded one after another.
    pub decode_bytes: u64,
    /// Nodes the file declares.
    pub nodes: usize,
    /// Triangles drawn, counting each instance.
    pub triangles: u64,
    /// The side a picture may be kept at: 1,024 pixels, or 2,048 to keep the detail
    /// of a larger map in four times the memory. Each is kept as a square of 256,
    /// 512, 1,024 or 2,048 pixels, the smallest that holds it, so a value between
    /// two of them counts as the smaller. Under 256 no picture is allowed.
    pub picture_side: u32,
    /// What happens to a picture past `picture_side` or `picture_bytes`.
    pub large_pictures: LargePictures,
}

/// What happens to pictures larger than the budget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LargePictures {
    /// The file is refused, naming the picture and its size.
    #[default]
    Refuse,
    /// Pictures are made smaller: first each to `picture_side`, then the largest
    /// first, until all of them fit `picture_bytes`.
    Shrink,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            document_bytes: 16 << 20,
            geometry_bytes: 32 << 20,
            instance_bytes: 32 << 20,
            animation_bytes: 16 << 20,
            picture_bytes: 64 << 20,
            decode_bytes: 256 << 20,
            nodes: 4096,
            triangles: 500_000,
            picture_side: exact_game_asset::model_picture::USUAL,
            large_pictures: LargePictures::Refuse,
        }
    }
}

/// The refusal of what `place` would bring `field` to.
pub(crate) fn over(place: &str, field: &str, needs: u64, allows: u64) -> Fault {
    Fault::new(
        "A-model-budget",
        format!("{place}: brings `{field}` to {needs}, and the budget allows {allows}"),
        &format!("export a smaller model, or raise `{field}` in the budget"),
    )
}
