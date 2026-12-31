//! A border whose sides differ, as boxes and as masks that its colours are shown through.
//!
//! A side is what of the border is between two lines, each from a corner of the box through that corner
//! of the padding box. Between the corners it is a box, and only what is near a corner needs a mask.
use crate::{
    Shape,
    lower::{Corners, Quad},
    outline::arc,
};
use exact_uniform_text::{Line, Mask, Point, Rule, fill};
use std::sync::Arc;

/// The widest and tallest mask, in device pixels. A larger part has several.
const LONGEST: i32 = 256;
/// The sides of the box whose corner stands for that corner of every other.
const FAR: f32 = 65536.;
/// The colour of a side that is not there, or that is clear.
const NONE: u8 = 4;
/// Whether a corner is at the right and at the lower end of its box, in the order of [`Corners`].
const ENDS: [[usize; 2]; 4] = [[0, 0], [1, 0], [1, 1], [0, 1]];

/// The border between two boxes. Its sides are in the order top, right, bottom, left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub outer: Shape,
    pub inner: Shape,
    /// Red, green, blue and alpha of each side, not premultiplied.
    pub colours: [[u8; 4]; 4],
    /// The index of its group in the page.
    pub group: u32,
}

/// What draws a part of a border.
pub enum Part {
    Box(Quad),
    /// A colour through a mask from this device pixel.
    Mask([i32; 2], [u8; 4], Arc<Covering>),
}

impl Border {
    /// How wide each side is.
    fn widths(&self) -> [f32; 4] {
        [1, 2, 3, 0].map(|i| (self.inner.edges[i] - self.outer.edges[i]).abs())
    }

    /// How far a corner reaches into the box.
    fn reach(&self, corner: usize) -> [f32; 2] {
        let radii = [self.outer.corners.x, self.outer.corners.y];
        [0, 1].map(|axis| {
            let edge = axis + 2 * ENDS[corner][axis];
            let width = (self.inner.edges[edge] - self.outer.edges[edge]).abs();
            width.max(radii[axis][corner])
        })
    }

    /// The boxes that draw it, and then the masks. Only the masks of colours that meet share a pixel.
    pub fn parts(&self) -> Vec<Part> {
        let widths = self.widths();
        let mut wide = (0..4).filter(|side| widths[*side] > 0.);
        let first = wide.next().map_or([0; 4], |side| self.colours[side]);
        let quad = |outer, hole, colour: [u8; 4]| {
            let group = self.group;
            let quad = Quad {
                outer,
                hole,
                group,
                colour,
            };
            (colour[3] != 0).then_some(Part::Box(quad))
        };
        if wide.all(|side| self.colours[side] == first) {
            return quad(self.outer, self.inner, first).into_iter().collect();
        }
        let (outer, inner) = (self.outer.edges, self.inner.edges);
        // The whole pixels where the corners end, unless they meet.
        let cells = |axis: usize| {
            let far = |end: usize| {
                let corners = (0..4).filter(|corner| ENDS[*corner][axis] == end);
                corners
                    .map(|corner| self.reach(corner)[axis])
                    .fold(0., f32::max)
            };
            let [start, end] = [outer[axis], outer[axis + 2]];
            let (near, last) = ((start + far(0)).ceil(), (end - far(1)).floor());
            match near < last {
                true => vec![start.floor(), near, last, end.ceil()],
                false => vec![start.floor(), end.ceil()],
            }
        };
        let [columns, rows] = [cells(0), cells(1)];
        // A pixel that two sides are in needs a mask.
        let apart = |axis: usize| inner[axis].ceil() <= inner[axis + 2].floor();
        let across = columns.len() == 4 && apart(1);
        let down = rows.len() == 4 && apart(0);
        let mut out = vec![];
        let mut run = |side: usize, edges| {
            let run = Shape {
                edges,
                corners: Corners::default(),
            };
            let run = quad(run, Shape::default(), self.colours[side]);
            out.extend(run.filter(|_| widths[side] > 0.));
        };
        if across {
            run(0, [columns[1], outer[1], columns[2], inner[1]]);
            run(2, [columns[1], inner[3], columns[2], outer[3]]);
        }
        if down {
            run(1, [inner[2], rows[1], outer[2], rows[2]]);
            run(3, [outer[0], rows[1], inner[0], rows[2]]);
        }
        let corners = columns.len() + rows.len() == 8;
        for (i, x) in columns.windows(2).enumerate() {
            for (j, y) in rows.windows(2).enumerate() {
                let between = [columns.len() == 4 && i == 1, rows.len() == 4 && j == 1];
                if between == [true, true] || between[0] && across || between[1] && down {
                    continue;
                }
                let corner = ENDS.iter().position(|ends| *ends == [i / 2, j / 2]);
                let corner = corner.filter(|_| corners);
                self.masks([x[0], y[0], x[1], y[1]], corner, &mut out);
            }
        }
        out
    }

    /// Adds the masks of what is in a box of whole pixels: a corner alone, or anything.
    fn masks(&self, edges: [f32; 4], corner: Option<usize>, out: &mut Vec<Part>) {
        let widths = self.widths();
        let mut colours = vec![];
        let sides = std::array::from_fn(|side| {
            let colour = self.colours[side];
            let here = corner.is_none_or(|corner| side == corner || (side + 1) % 4 == corner);
            if !here || widths[side] == 0. || colour[3] == 0 {
                return NONE;
            }
            let known = colours.iter().position(|known| *known == colour);
            known.unwrap_or_else(|| {
                colours.push(colour);
                colours.len() - 1
            }) as u8
        });
        let [left, top, right, bottom] = edges.map(|edge| edge as i32);
        let from = |start: i32, end: i32| (start..end).step_by(LONGEST as usize);
        for (x, y) in from(top, bottom).flat_map(|y| from(left, right).map(move |x| (x, y))) {
            for (nth, colour) in colours.iter().enumerate() {
                let covering = Covering {
                    border: self.moved([x, y], corner),
                    size: [(right - x).min(LONGEST), (bottom - y).min(LONGEST)],
                    sides,
                    nth: nth as u8,
                    alphas: std::array::from_fn(|i| colours.get(i).map_or(0, |colour| colour[3])),
                };
                out.push(Part::Mask([x, y], *colour, Arc::new(covering)));
            }
        }
    }

    /// The bits of the edges and radii of both boxes from a device pixel. With a corner, they are those
    /// of a box that has only that one.
    fn moved(&self, from: [i32; 2], corner: Option<usize>) -> [[u32; 12]; 2] {
        [self.outer, self.inner].map(
            |Shape {
                 mut edges,
                 mut corners,
             }| {
                for (i, edge) in edges.iter_mut().enumerate() {
                    *edge -= from[i % 2] as f32;
                }
                if let Some(corner) = corner {
                    for axis in [0, 1] {
                        let end = ENDS[corner][axis];
                        let [near, far] = [axis + 2 * end, axis + 2 - 2 * end];
                        edges[far] = edges[near] + if end == 0 { FAR } else { -FAR };
                    }
                    for radii in [&mut corners.x, &mut corners.y] {
                        *radii = std::array::from_fn(|i| if i == corner { radii[i] } else { 0. });
                    }
                }
                let mut parts = edges.into_iter().chain(corners.x).chain(corners.y);
                std::array::from_fn(|_| parts.next().map_or(0, f32::to_bits))
            },
        )
    }
}

/// How much of each pixel one colour of a border is to be shown through. Where colours meet, each that
/// is over another hides some of it, and the mask of that one makes up for it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Covering {
    /// The outer and the inner box, from the mask's corner.
    border: [[u32; 12]; 2],
    size: [i32; 2],
    /// The colour of each side.
    sides: [u8; 4],
    /// Which colour this is for. Those after it are drawn over it.
    nth: u8,
    /// How opaque each is.
    alphas: [u8; 4],
}

impl Covering {
    pub fn mask(&self) -> Option<Mask> {
        let [outer, inner] = self.border.map(|bits| {
            let part =
                |from: usize| std::array::from_fn(|i| f64::from(f32::from_bits(bits[from + i])));
            Rounded {
                edges: part(0),
                radii: [part(4), part(8)],
            }
        });
        let mut ring = closed(&outer.outline());
        ring.extend(closed(
            &inner.outline().into_iter().rev().collect::<Vec<_>>(),
        ));
        let within = [0., 0., f64::from(self.size[0]), f64::from(self.size[1])];
        // What is covered by the sides that have this colour or a later one. Together they have no gap.
        let from = |nth: u8| {
            let sides = (0..4).filter(|side| self.sides[*side] != NONE && self.sides[*side] >= nth);
            let wedges = sides.flat_map(|side| closed(&wedge(&outer, &inner, side)));
            let lines: Vec<Line> = ring.iter().copied().chain(wedges).collect();
            fill(&lines, Rule::AtLeast(2), within)
        };
        let mut mask = from(self.nth)?;
        // How much is seen through the later ones, in steps of 1 / 255².
        let mut through = vec![255 * 255; mask.coverage.len()];
        let last = self.sides.into_iter().filter(|side| *side != NONE).max()?;
        let mut next: Vec<u8> = vec![0; mask.coverage.len()];
        for nth in (self.nth + 1..=last).rev() {
            let these = from(nth)?.coverage;
            for ((through, these), next) in through.iter_mut().zip(&these).zip(&next) {
                *through -=
                    u32::from(these - next.min(these)) * u32::from(self.alphas[usize::from(nth)]);
            }
            next = these;
        }
        for ((part, next), through) in mask.coverage.iter_mut().zip(next).zip(through) {
            let own = u32::from(part.saturating_sub(next));
            *part = ((own * 255 * 255 + through / 2) / through.max(1)).min(255) as u8;
        }
        mask.coverage.iter().any(|part| *part != 0).then_some(mask)
    }
}

/// A box with rounded corners: its left, top, right and bottom edges, and the radii across and down.
struct Rounded {
    edges: [f64; 4],
    radii: [[f64; 4]; 2],
}

impl Rounded {
    fn corner(&self, corner: usize) -> Point {
        [0, 1].map(|axis| self.edges[axis + 2 * ENDS[corner][axis]])
    }

    /// The radii of a corner. One that a wide side opposite has cut off is no wider than the box.
    fn radii(&self, corner: usize) -> Point {
        [0, 1].map(|axis| self.radii[axis][corner].min(self.edges[axis + 2] - self.edges[axis]))
    }

    /// Clockwise from the lower end of its top left corner.
    fn outline(&self) -> Vec<Point> {
        let corner = |corner: usize| {
            let (at, radii) = (self.corner(corner), self.radii(corner));
            if radii[0] <= 0. || radii[1] <= 0. {
                return vec![at];
            }
            let out = ENDS[corner].map(|end| end as f64 * 2. - 1.);
            // Every other corner begins on an upright side.
            let [from, to] = [[out[0], 0.], [0., out[1]]];
            let ends = if corner % 2 == 0 {
                [from, to]
            } else {
                [to, from]
            };
            let arc = arc(&ends, 1., radii[0].max(radii[1]));
            let place =
                |by: Point| [0, 1].map(|axis| at[axis] + (by[axis] - out[axis]) * radii[axis]);
            arc.into_iter().map(place).collect()
        };
        (0..4).flat_map(corner).collect()
    }
}

/// What of the box belongs to a side, clockwise.
fn wedge(outer: &Rounded, inner: &Rounded, side: usize) -> [Point; 5] {
    // From the box's corner through the padding box's, and into what is inside it.
    let end = |corner: usize| {
        let (from, at, radii) = (
            outer.corner(corner),
            inner.corner(corner),
            inner.radii(corner),
        );
        let by = [0, 1].map(|axis| at[axis] - from[axis]);
        let steps = by[0].abs() * radii[1] + by[1].abs() * radii[0];
        let more = if steps > 0. {
            radii[0] * radii[1] / steps
        } else {
            0.
        };
        [0, 1].map(|axis| at[axis] + by[axis] * more)
    };
    let next = (side + 1) % 4;
    let middle = [0, 1].map(|axis| (inner.edges[axis] + inner.edges[axis + 2]) / 2.);
    [
        outer.corner(side),
        outer.corner(next),
        end(next),
        middle,
        end(side),
    ]
}

fn closed(points: &[Point]) -> Vec<Line> {
    let next = points.iter().cycle().skip(1);
    let lines = points.iter().zip(next);
    lines
        .filter_map(|(from, to)| Line::between(*from, *to))
        .collect()
}

#[cfg(test)]
#[path = "border_tests.rs"]
mod tests;
