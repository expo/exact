use crate::Shape;
use std::collections::HashMap;

/// A decoded picture: rows of red, green, blue and alpha, not premultiplied.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// The pictures a host has loaded, by the source that a page names. A page is drawn without a
/// picture that is not here, until the host adds it and lowers the page again.
#[derive(Default)]
pub struct Pictures {
    indices: HashMap<String, u32>,
    pictures: HashMap<u32, Picture>,
    next: u32,
}

impl Pictures {
    /// # Panics
    /// When `picture` is empty, or does not have four bytes for each pixel.
    pub fn insert(&mut self, source: &str, picture: Picture) {
        let [width, height] = picture.size.map(|side| side as usize);
        assert!(width > 0 && height > 0, "{source}: an empty picture");
        assert_eq!(picture.pixels.len(), width * height * 4, "{source}");
        self.remove(source);
        self.indices.insert(source.into(), self.next);
        self.pictures.insert(self.next, picture);
        self.next += 1;
    }

    pub fn remove(&mut self, source: &str) {
        if let Some(index) = self.indices.remove(source) {
            self.pictures.remove(&index);
        }
    }

    pub(crate) fn find(&self, source: &str) -> Option<(u32, [u32; 2])> {
        let index = *self.indices.get(source)?;
        Some((index, self.pictures[&index].size))
    }
}

/// How a picture fits its box (CSS Images 3 §5.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

/// A picture as one box shows it, resampled once to the device pixels that the box touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RasterKey {
    picture: u32,
    pub size: [u32; 2],
    /// The box's and the whole picture's left, top, right and bottom edges from the raster's
    /// first pixel, in device pixels, as the bits of an `f32`.
    shape: [u32; 4],
    whole: [u32; 4],
}

impl RasterKey {
    /// A picture of `natural` size in points, in the middle of the box.
    pub(crate) fn new(
        picture: u32,
        natural: [u32; 2],
        fit: Fit,
        shape: &Shape,
        scale: f32,
    ) -> Self {
        let [left, top, right, bottom] = shape.edges;
        let start = [left.floor(), top.floor()];
        let edges = [
            left - start[0],
            top - start[1],
            right - start[0],
            bottom - start[1],
        ];
        let natural = natural.map(|side| side as f32);
        let ratio = [(right - left) / natural[0], (bottom - top) / natural[1]];
        let contain = ratio[0].min(ratio[1]);
        let by = match fit {
            Fit::Fill => ratio,
            Fit::Contain => [contain; 2],
            Fit::Cover => [ratio[0].max(ratio[1]); 2],
            Fit::None => [scale; 2],
            Fit::ScaleDown => [contain.min(scale); 2],
        };
        // A side that the picture fills has the box's own edges.
        let whole = std::array::from_fn(|i| {
            let (from, to) = (edges[i % 2], edges[i % 2 + 2]);
            let spare = to - from - natural[i % 2] * by[i % 2];
            match (by[i % 2] == ratio[i % 2], i < 2) {
                (true, _) => edges[i],
                (false, true) => from + spare / 2.,
                (false, false) => to - spare / 2.,
            }
        });
        Self {
            picture,
            size: [edges[2].ceil() as u32, edges[3].ceil() as u32],
            shape: edges.map(f32::to_bits),
            whole: whole.map(f32::to_bits),
        }
    }

    /// Rows of red, green, blue and alpha, premultiplied, clear where the picture does not
    /// reach. Each pixel is a mean of the picture, weighted by a triangle that reaches one
    /// pixel of the picture or of the raster to each side, whichever is wider. It is only
    /// sums, products and quotients in a fixed order, so every machine gives the same bytes.
    /// `None` when the host has removed the picture.
    pub fn resample(&self, pictures: &Pictures) -> Option<Vec<u8>> {
        let picture = pictures.pictures.get(&self.picture)?;
        let [across, down] = [0, 1].map(|axis| {
            let side = |edges: &[u32; 4]| [axis, axis + 2].map(|i| f32::from_bits(edges[i]));
            let sides = (side(&self.shape), side(&self.whole));
            weights(self.size[axis], sides, picture.size[axis])
        });
        let first = down.iter().map(|row| row.first).min().unwrap_or(0);
        let end = down.iter().map(|row| row.first + row.parts.len()).max();
        let stride = picture.size[0] as usize * 4;
        let wide = across.len() * 4;
        // Across each row of the picture that shows, then down.
        let mut rows = vec![0f32; wide * (end.unwrap_or(0) - first)];
        for (from, out) in picture.pixels[first * stride..]
            .chunks_exact(stride)
            .zip(rows.chunks_exact_mut(wide))
        {
            for (column, out) in across.iter().zip(out.as_chunks_mut::<4>().0) {
                let pixels = from[column.first * 4..].as_chunks::<4>().0;
                for (part, pixel) in column.parts.iter().zip(pixels) {
                    let alpha = u32::from(pixel[3]);
                    for channel in 0..3 {
                        out[channel] += part * (u32::from(pixel[channel]) * alpha) as f32;
                    }
                    out[3] += part * (255 * alpha) as f32;
                }
            }
        }
        let mut out = Vec::with_capacity(wide * down.len());
        let mut sums = vec![0f32; wide];
        for row in &down {
            sums.fill(0.);
            let from = rows[(row.first.max(first) - first) * wide..].chunks_exact(wide);
            for (part, from) in row.parts.iter().zip(from) {
                sums.iter_mut()
                    .zip(from)
                    .for_each(|(sum, value)| *sum += part * value);
            }
            out.extend(sums.iter().map(|sum| (sum / 255. + 0.5) as u8));
        }
        Some(out)
    }
}

/// What a pixel of a raster shows along one axis: a part of each picture pixel from `first`.
struct Weights {
    first: usize,
    parts: Vec<f32>,
}

/// The weights of `count` raster pixels, where a box and the whole picture, of `pixels`
/// pixels, have these start and end edges. They sum to how much of the box's part of the
/// raster pixel the picture reaches. The box's own coverage is the renderer's to apply.
fn weights(count: u32, (shape, whole): ([f32; 2], [f32; 2]), pixels: u32) -> Vec<Weights> {
    let step = pixels as f32 / (whole[1] - whole[0]);
    let reach = step.max(1.);
    let weight = |at: u32| {
        let from = (at as f32).max(shape[0]);
        let to = (at as f32 + 1.).min(shape[1]);
        let shown = (to.min(whole[1]) - from.max(whole[0])) / (to - from);
        if shown.is_nan() || shown <= 0. {
            return Weights {
                first: 0,
                parts: vec![],
            };
        }
        let centre = (at as f32 + 0.5 - whole[0]) * step;
        let first = ((centre - reach).floor().max(0.) as u32).min(pixels - 1);
        let end = ((centre + reach).ceil().max(0.) as u32).clamp(first + 1, pixels);
        let mut parts: Vec<f32> = (first..end)
            .map(|pixel| (reach - (pixel as f32 + 0.5 - centre).abs()).max(0.))
            .collect();
        let sum: f32 = parts.iter().sum();
        if sum > 0. {
            parts.iter_mut().for_each(|part| *part *= shown / sum);
        } else {
            // Past the picture's edge, its nearest pixel.
            let nearest = if centre < 0. { 0 } else { parts.len() - 1 };
            parts[nearest] = shown;
        }
        Weights {
            first: first as usize,
            parts,
        }
    };
    (0..count).map(weight).collect()
}
