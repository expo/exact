//! The geometry of a background's layers in a box of a known size (LLP 1066).

/// The start, the end and the light and dark stops of a layer, as fractions of its box.
/// CSS aims and sizes a gradient in the padding box, inside the `border` widths of the top,
/// right, bottom and left. A radial layer starts at its centre and ends at the corner of the
/// box its shape fills.
#[inline]
pub(super) fn layer(
    fill: &exact_core_plan::paint::LinearFill,
    [w, h]: [f32; 2],
    [top, right, bottom, left]: [f32; 4],
) -> ([f32; 4], [exact_scene::GradientRamp; 2]) {
    let inner = [(w - left - right).max(0.), (h - top - bottom).max(0.)];
    #[allow(unused_mut)]
    let mut line = exact_schema::gradient::line(inner, fill.axis.map(f32::from_bits), fill.corner);
    #[cfg(exact_background_layers)]
    if let Some(shape) = fill.shape() {
        let [(x, y), radii] = shape.place(inner, f32::hypot);
        // A shape without an area paints its last colour (CSS Images 3 §3.2.3).
        let (rx, ry) = match radii {
            (rx, ry) if rx > 0. && ry > 0. => (rx, ry),
            _ => (1e-3, 1e-3),
        };
        line = [(x, y), (x + rx, y + ry)];
    }
    let [(x, y), (u, v)] = line.map(|(x, y)| (x + left, y + top));
    let ramps = fill.ramps.each_ref().map(|stops| {
        let mut ramp = exact_scene::GradientRamp {
            count: stops.len() as u32,
            ..Default::default()
        };
        for (dest, [pos, c]) in ramp.stops.iter_mut().zip(stops.iter().copied()) {
            *dest = exact_scene::GradientStop::new(f32::from_bits(pos), c);
        }
        ramp
    });
    ([x / w, y / h, u / w, v / h], ramps)
}
