//! Drawings of a desktop host, whose shapes can follow the state of an app.

use crate::{
    lower::{dashes, dashes::to_user_units, Lowered},
    record::*,
};
use std::sync::Arc;

/// What state gives one shape. The numbers are bits, so that equal rows compare equal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ShapeValues {
    /// Radius, stroke width, stroke opacity and dash offset.
    pub metrics: [u32; 4],
    /// The record of [`crate::lower::path_wire`], or empty for an outline that cannot be drawn.
    pub outline: Vec<u8>,
    /// Lengths, one space apart, or `None` for a solid stroke.
    pub dashes: Option<Arc<str>>,
}

/// A record and the `pathLength` of its shapes whose dashes or outlines come from state.
#[derive(Debug, Clone)]
pub struct Drawing {
    record: Arc<Record>,
    path_lengths: Vec<(u16, f32)>,
}

impl Lowered {
    /// The bytes that [`Drawing::read`] takes.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut bytes = try_encode(&self.record)?;
        append_path_lengths(&mut bytes, &self.path_lengths)?;
        Ok(bytes)
    }
}

impl Drawing {
    pub fn read(bytes: &[u8]) -> Result<Self, &'static str> {
        let (record, path_lengths) = decode_drawing(bytes)?;
        Ok(Self { record: Arc::new(record), path_lengths })
    }

    /// The values that follow state, colours among them.
    pub fn rows(&self) -> &[Row] {
        &self.record.rows
    }

    /// The record with the values that each shape has now. `values` finds them by the site of a row.
    pub fn now<'a>(&self, values: impl Fn(u32) -> Option<&'a ShapeValues>) -> Arc<Record> {
        let mut now = self.record.clone();
        let mut bound = std::collections::BTreeSet::new();
        for row in &self.record.rows {
            let Some(n) = row.what.shape() else { continue };
            let shape = Arc::make_mut(&mut now).nodes[usize::from(n)].shape.as_mut().expect("a row names a shape");
            let values = values(row.site);
            let metric =
                |i: usize| values.map(|v| f32::from_bits(v.metrics[i])).filter(|n| n.is_finite()).unwrap_or(0.0);
            bound.insert(n);
            match row.what {
                Dynamic::Radius(_) => {
                    let r = metric(0);
                    if let Geometry::Ellipse { cx, cy, rx, ry } = &mut shape.geometry {
                        (*rx, *ry) = (r, r);
                        if !(r > 0.0 && cx.abs().max(cy.abs()) + r <= RUNTIME_MAX_COORD) {
                            shape.geometry = Geometry::Path(Vec::new());
                        }
                    }
                }
                Dynamic::Path(_) => {
                    let outline = values.and_then(|v| decode_runtime(&v.outline).ok());
                    let drawn = outline.and_then(|mut r| r.nodes.pop()?.shape);
                    shape.geometry = drawn.map_or(Geometry::Path(Vec::new()), |s| s.geometry);
                }
                Dynamic::StrokeWidth(_) => {
                    let width = metric(1);
                    shape.width = if (0.0..=RUNTIME_MAX_STROKE_WIDTH).contains(&width) { width } else { 0.0 };
                }
                Dynamic::StrokeOpacity(_) => shape.stroke_opacity = metric(2).clamp(0.0, 1.0),
                Dynamic::DashOffset(_) => shape.dash_offset = metric(3),
                Dynamic::Dashes(_) => {
                    let list = values.and_then(|v| v.dashes.as_deref());
                    shape.dashes = list.and_then(dashes).unwrap_or_default();
                }
                Dynamic::Fill | Dynamic::Stroke | Dynamic::Color => {}
            }
        }
        for n in bound {
            let shape = Arc::make_mut(&mut now).nodes[usize::from(n)].shape.as_mut().expect("a row names a shape");
            if shape.dashes.is_empty() {
                continue;
            }
            let units = self.path_lengths.iter().find(|(node, _)| *node == n).map(|&(_, units)| units);
            let length = units.unwrap_or_else(|| estimate_path_length(&shape.geometry));
            if check_dash_count(length, &shape.dashes).is_err() {
                shape.width = 0.0;
            } else if let Some(units) = units {
                let outline = shape.geometry.clone();
                // Cairo ends a gap that has less than 1/512 of a unit left. A gap as long as the outline
                // would end inside it, and the cap of the next dash would show.
                to_user_units(shape, &outline, units, 1.0 / 256.0);
            }
        }
        now
    }
}
