//! A `translate` that reads the viewport or the box.
use super::{PaintField, PaintOp, PaintValue};

type Read = fn([u32; 2], [f32; 2], [f32; 2]) -> Option<[f32; 2]>;

/// The math table of a product, or of the process that loads a plan.
pub trait OffsetReader {
    /// x and y in px, for a viewport and a box of these sizes.
    fn read(ids: [u32; 2], viewport: [f32; 2], size: [f32; 2]) -> Option<[f32; 2]>;
}

/// A calculated `translate`.
#[derive(Clone, Copy, Debug)]
pub struct Offset {
    ids: [u32; 2],
    read: Read,
}

impl PartialEq for Offset {
    fn eq(&self, other: &Self) -> bool {
        self.ids == other.ids
    }
}

impl Offset {
    pub fn at(&self, viewport: [f32; 2], size: [f32; 2]) -> Option<[f32; 2]> {
        (self.read)(self.ids, viewport, size)
    }
}

impl super::PaintInputs<'_> {
    /// The calculation that gives `translate`, if any.
    pub fn offset(&self) -> Option<Offset> {
        #[cfg(exact_translate_math)]
        return self.offset;
        #[cfg(not(exact_translate_math))]
        None
    }
}

impl PaintOp {
    pub fn translate_math<R: OffsetReader>(ids: [u32; 2]) -> Self {
        Self::new(
            PaintField::Translate,
            PaintValue::Math(ids),
            |out, ids, _, basis| {
                let viewport = basis.core.viewport().unwrap_or_default();
                let offset = Offset { ids, read: R::read };
                out.translate = offset.at(viewport, basis.size);
                #[cfg(exact_translate_math)]
                {
                    out.offset = Some(offset);
                }
            },
        )
    }
}
