//! The fills and strokes of an `svg` element (SVG 2 §13).
use crate::{
    Fade, Manner, Page, Shape, Use,
    lower::INK,
    outline::{Matrix, Outline},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use exact_painted::VectorPart;
use exact_vector::{
    record::{Align, Dynamic, Paint, Record},
    shapes::{Drawing, Element, Now, ShapeValues},
};
use std::collections::HashMap;

/// The drawings of an app.
#[derive(Clone, Debug, Default)]
pub struct Vectors {
    /// What the app's build made of its `svg` elements, each by the element's place in the app.
    elements: HashMap<u32, Drawing>,
    /// The symbols that the renderer draws, by name. None is one without a drawing.
    symbols: HashMap<String, Option<Drawing>>,
}

impl Vectors {
    pub fn insert(&mut self, site: u32, drawing: Drawing) {
        self.elements.insert(site, drawing);
    }

    /// Takes the drawing of a symbol from `of`, unless it is known. A symbol that no host gives here is
    /// one that the host shows itself.
    pub fn symbol(&mut self, name: &str, of: impl FnOnce(&str) -> Option<Drawing>) {
        if !self.symbols.contains_key(name) {
            self.symbols.insert(name.into(), of(name));
        }
    }

    pub(crate) fn element(&self, site: u32) -> Result<&Drawing, &'static str> {
        let drawing = self.elements.get(&site);
        drawing.ok_or("a vector that its host gave no drawing of")
    }

    pub(crate) fn named(&self, symbol: &str) -> Option<&Drawing> {
        self.symbols.get(symbol)?.as_ref()
    }
}

/// First `inner` and then `outer`.
fn then(inner: Matrix, outer: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = outer;
    let turned = |x: f64, y: f64| [a * x + c * y, b * x + d * y];
    let [x, y, moved] = [0, 2, 4].map(|i| turned(inner[i], inner[i + 1]));
    [x[0], x[1], y[0], y[1], moved[0] + e, moved[1] + f]
}

/// The map from a drawing's units to a box of this size (SVG 2 §8.2), or `None` when its view
/// box is empty and it draws nothing.
fn placed(record: &Record, [width, height]: [f64; 2]) -> Option<Matrix> {
    let Some(view_box) = record.view_box else {
        return Some([1., 0., 0., 1., 0., 0.]);
    };
    let [x, y, w, h] = view_box.map(f64::from);
    if w <= 0. || h <= 0. {
        return None;
    }
    let (across, down) = (width / w, height / h);
    let (scale, spare) = match (record.align, record.slice) {
        (Align::None, _) => ([across, down], [0.; 2]),
        (Align::Fit(ax, ay), slice) => {
            let scale = if slice {
                across.max(down)
            } else {
                across.min(down)
            };
            let spare = [(width - w * scale, ax), (height - h * scale, ay)];
            let before = spare.map(|(spare, part)| spare * f64::from(part) / 2.);
            ([scale; 2], before)
        }
    };
    let moved = [spare[0] - x * scale[0], spare[1] - y * scale[1]];
    Some([scale[0], 0., 0., scale[1], moved[0], moved[1]])
}

/// The colour of a fill or a stroke, whose alpha is still exact.
struct Ink([u8; 3], f32);

/// Adds what the vector of a node draws in its box. The box is drawn from the whole device pixel nearest each
/// of its edges, as browsers do, so that equal vectors in equal boxes have one mask.
pub(crate) fn vector(
    (node, parts): (u32, &[VectorPart]),
    shape: Shape,
    drawing: &Drawing,
    Manner {
        scheme,
        scale,
        colours,
        ..
    }: Manner,
    group: u32,
    (out, fades): (&mut Page, &mut Vec<Fade>),
) -> Result<(), &'static str> {
    let shapes: Vec<_> = parts.iter().map(values).collect::<Result<_, _>>()?;
    let elements = parts.iter().zip(&shapes);
    let elements = elements.map(|(part, shape)| Element {
        node: part.node,
        parent: part.parent,
        site: part.site,
        shape,
    });
    let Now { record, from } = drawing.now(&elements.collect::<Vec<_>>());
    let whole = shape.edges.map(|edge| (edge + 0.5).floor() as i32);
    let size = [whole[2] - whole[0], whole[3] - whole[1]];
    let exact = [0, 1].map(|i| f64::from((shape.edges[i + 2] - shape.edges[i]) / scale));
    if size.iter().any(|side| *side <= 0) || exact.iter().any(|side| *side <= 0.) {
        return Ok(());
    }
    let Some(placed) = placed(&record, exact) else {
        return Ok(());
    };
    let fitted = [0, 1].map(|i| f64::from(size[i]) / exact[i]);
    let placed = then(placed, [fitted[0], 0., 0., fitted[1], 0., 0.]);
    let within = [0, 0, size[0], size[1]];
    let ink = |paint: Paint, opacity: f32| -> Result<Option<Ink>, &'static str> {
        let [set, light, dark] = match paint {
            Paint::None => return Ok(None),
            Paint::Current => parts.first().map_or([0; 3], |root| root.current),
            Paint::Color { light, dark } => [1, light, dark],
            Paint::System(role) => [2, role.into(), 0],
            Paint::Row(row) => {
                let row = usize::from(row);
                let part = from[row].ok_or("a vector whose part has no colour")?;
                let part = &parts[part];
                match record.rows[row].what {
                    Dynamic::Fill => part.fill,
                    Dynamic::Stroke => part.stroke,
                    _ => part.current,
                }
            }
        };
        let colour = match set {
            0 => colours.pair(node, Use::Ink, 0, INK)?,
            1 => colours.pair(node, Use::Own, 0, [light, dark])?,
            _ => colours.pair(node, Use::Own, light, [0; 2])?,
        };
        let [red, green, blue, alpha] = colour[scheme as usize].to_be_bytes();
        let alpha = f32::from(alpha) * opacity;
        Ok((alpha > 0.).then_some(Ink([red, green, blue], alpha)))
    };
    // The fill and the stroke of a shape, where it has them.
    let inks = |shape: &exact_vector::record::Shape| {
        let stroke = match shape.width > 0. {
            true => ink(shape.stroke, shape.stroke_opacity)?,
            false => None,
        };
        Ok::<_, &'static str>([ink(shape.fill, shape.fill_opacity)?, stroke])
    };
    // What each node draws in: its map, and the opacity that is left for each fill and stroke.
    let mut nodes: Vec<(Matrix, f32)> = Vec::with_capacity(record.nodes.len());
    // The fades around the next node, each with the first node after it.
    let mut open: Vec<(usize, usize)> = vec![];
    for (index, node) in record.nodes.iter().enumerate() {
        while let Some((_, fade)) = open.pop_if(|(end, _)| *end <= index) {
            fades[fade].items.end = out.items.len();
        }
        let (around, opacity) = node
            .parent
            .map_or((placed, 1.), |node| nodes[usize::from(node)]);
        let own = node.transform.map(|matrix| matrix.map(f64::from));
        let matrix = own.map_or(around, |own| then(own, around));
        let mut opacity = opacity * node.opacity;
        let faded = (opacity * 255. + 0.5) as u8;
        if node.opacity < 1. && (1..255).contains(&faded) {
            // The nodes are in document order, so what is in this one follows it.
            let after = record.nodes[index + 1..].iter();
            let inside = after.take_while(|node| node.parent >= Some(index as u16));
            let inside = 1 + inside.count();
            let mut parts = 0;
            for node in &record.nodes[index..index + inside] {
                if let Some(shape) = &node.shape {
                    parts += inks(shape)?.iter().flatten().count();
                }
            }
            // Several parts are put together before the opacity applies (SVG 2 §3.6.3).
            if parts > 1 {
                let start = out.items.len();
                open.push((index + inside, fades.len()));
                fades.push(Fade {
                    items: start..start,
                    opacity: faded,
                    group,
                });
                opacity = 1.;
            }
        }
        nodes.push((matrix, opacity));
        let Some(shape) = &node.shape else {
            continue;
        };
        let [fill, stroke] = inks(shape)?;
        let fill = fill.map(|ink| (ink, Outline::fill(shape, matrix, within)));
        let stroke = stroke.map(|ink| (ink, Outline::stroke(shape, matrix, within)));
        for (Ink([red, green, blue], alpha), outline) in [fill, stroke].into_iter().flatten() {
            let alpha = (alpha * opacity + 0.5) as u8;
            if alpha > 0 {
                let colour = [red, green, blue, alpha];
                out.push_pieces(outline, [whole[0], whole[1]], group, colour);
            }
        }
    }
    for (_, fade) in open {
        fades[fade].items.end = out.items.len();
    }
    Ok(())
}

/// What state gives a part's shape.
fn values(part: &VectorPart) -> Result<ShapeValues, &'static str> {
    let (outline, dashes) = match part.shape.split_once(';') {
        Some((outline, dashes)) => (outline, Some(dashes.into())),
        None => (part.shape.as_str(), None),
    };
    Ok(ShapeValues {
        metrics: part.metrics.map(f32::to_bits),
        outline: STANDARD
            .decode(outline)
            .map_err(|_| "a vector whose outline cannot be read")?,
        dashes,
    })
}

#[cfg(test)]
#[path = "vector_tests.rs"]
mod tests;
