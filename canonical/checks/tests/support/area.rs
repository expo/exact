//! Items drawn on the CPU by the exact area each covers of a pixel, in f64: what the
//! shader approximates. Nothing here is shared with the shader or the atlas.
use exact_canonical::{Item, Shape};
use exact_canonical_text::rasterize;

/// Rows a pixel is cut into. Across a row the area is exact.
const ROWS: u32 = 256;

/// How far the box's side stands in at height `y`, given the corners above and below it.
fn inset(y: f64, [top, bottom]: [f64; 2], above: [f32; 2], below: [f32; 2]) -> f64 {
    let curve = |reach: f64, [rx, ry]: [f32; 2]| {
        let (rx, ry) = (f64::from(rx), f64::from(ry));
        let part = if reach > 0. && ry > 0. {
            (reach / ry).min(1.)
        } else {
            0.
        };
        rx * (1. - (1. - part * part).sqrt())
    };
    curve(top + f64::from(above[1]) - y, above).max(curve(y - bottom + f64::from(below[1]), below))
}

pub fn covered(shape: &Shape, x: u32, y: u32) -> f64 {
    let [left, top, right, bottom] = shape.edges.map(f64::from);
    let (rx, ry) = (shape.corners.x, shape.corners.y);
    let corner = |i: usize| [rx[i], ry[i]];
    let (start, end) = (f64::from(y).max(top), f64::from(y + 1).min(bottom));
    let (from, to) = (f64::from(x), f64::from(x + 1));
    if end <= start || to <= left || from >= right {
        return 0.;
    }
    let most = |radii: [f32; 4]| f64::from(radii.into_iter().fold(0., f32::max));
    let (wide, tall) = (most(rx), most(ry));
    if (from >= left + wide && to <= right - wide) || (start >= top + tall && end <= bottom - tall)
    {
        return (to.min(right) - from.max(left)) * (end - start);
    }
    let row = |i: u32| {
        let at = start + (end - start) * (f64::from(i) + 0.5) / f64::from(ROWS);
        let left = left + inset(at, [top, bottom], corner(0), corner(3));
        let right = right - inset(at, [top, bottom], corner(1), corner(2));
        (to.min(right) - from.max(left)).max(0.)
    };
    (0..ROWS).map(row).sum::<f64>() / f64::from(ROWS) * (end - start)
}

/// What an item covers of each pixel it reaches, inside its clip.
fn covers(item: &Item, width: u32, height: u32) -> Vec<((u32, u32), f64)> {
    let part =
        |clip: [f32; 4], [left, top, right, bottom]: [f64; 4], ink: &dyn Fn(u32, u32) -> f64| {
            let clip = Shape {
                edges: clip,
                ..Shape::default()
            };
            let across = left.max(0.) as u32..(right.ceil().max(0.) as u32).min(width);
            let down = top.max(0.) as u32..(bottom.ceil().max(0.) as u32).min(height);
            down.flat_map(|y| across.clone().map(move |x| (x, y)))
                .map(|(x, y)| ((x, y), ink(x, y) * covered(&clip, x, y)))
                .collect()
        };
    match item {
        Item::Quad(quad) => part(quad.clip, quad.outer.edges.map(f64::from), &|x, y| {
            covered(&quad.outer, x, y) - covered(&quad.hole, x, y)
        }),
        Item::Glyph(glyph) => {
            let mask = rasterize(&glyph.key).unwrap_or_default();
            let [left, top] = [glyph.origin[0] + mask.left, glyph.origin[1] + mask.top];
            let (right, bottom) = (left + mask.width as i32, top + mask.height as i32);
            part(
                glyph.clip,
                [left, top, right, bottom].map(f64::from),
                &|x, y| {
                    let (x, y) = ((x as i32 - left) as u32, (y as i32 - top) as u32);
                    f64::from(mask.coverage[(y * mask.width + x) as usize]) / 255.
                },
            )
        }
    }
}

/// The page, blended an item at a time into 8-bit channels, as a GPU's target holds it.
pub fn draw(width: u32, height: u32, page: [u8; 3], items: &[Item]) -> Vec<u8> {
    let mut out = [page[0], page[1], page[2], 255].repeat((width * height) as usize);
    for item in items {
        let colour = match item {
            Item::Quad(quad) => quad.colour,
            Item::Glyph(glyph) => glyph.colour,
        };
        for ((x, y), part) in covers(item, width, height) {
            let alpha = f64::from(colour[3]) / 255. * part;
            let pixel = &mut out[((y * width + x) * 4) as usize..][..4];
            for (channel, colour) in pixel.iter_mut().zip([colour[0], colour[1], colour[2], 255]) {
                let mixed = f64::from(*channel) * (1. - alpha) + f64::from(colour) * alpha;
                *channel = mixed.round() as u8;
            }
        }
    }
    out
}

/// The pixels, row by row, through which an edge of an item or of its clip passes.
pub fn edges(width: u32, height: u32, items: &[Item]) -> Vec<bool> {
    let mut out = vec![false; (width * height) as usize];
    for ((x, y), part) in items.iter().flat_map(|item| covers(item, width, height)) {
        out[(y * width + x) as usize] |= (1e-6..1. - 1e-6).contains(&part);
    }
    out
}
