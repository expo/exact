//! Parts of a [`Mesh2d`] that clip other parts of it (`Sprites::mesh_masks`).
//!
//! The parts of a mesh share one pose, so a mask and what it clips lie in one plane
//! with one set of coordinates. The clipped part's fragment stage finds the mask's
//! triangle at its own point in the mask's payload run and samples the mask's picture
//! there. So a mask takes no pass and no texture, and follows the picture's alpha
//! where a stencil would keep one bit.
//!
//! A mask's run ends in a grid over its points: the triangles that meet each cell. A
//! fragment tests those of one cell, however many triangles the mask has.

use super::meshes::{same, units, write, MeshBlend, MeshPart, Part, PART, UNIT};
use super::*;
#[cfg(not(exact_baked_shaders))]
use exact_game_core::data::{text, Replaced};

/// The most masks of one part: their runs share a payload unit with three other words.
const MOST_MASKS: usize = 8;
/// The most columns, and the most rows, of a grid.
const MOST_CELLS: usize = 64;
/// The most entries of a grid for each triangle. A grid past it has fewer cells.
const ENTRIES: usize = 8;

/// The kind and the layer byte of a part's record, which name its picture.
const PICTURE: u32 = 0xFF0F;

/// What the masks know of a drawn part.
#[derive(Clone, Default)]
pub(super) struct Link {
    /// The units of its grid: none for a part that is not a mask.
    pub(super) room: u32,
    /// Its run, and what the run's second unit holds.
    held: Option<(PayloadId, [u32; UNIT])>,
}

/// What the meshes call once a producer has masks.
pub(super) trait Masks {
    fn register(&mut self, r: &mut Registrar<'_>);
    fn pipeline(&self, blend: MeshBlend) -> PipelineId;
    /// Adds the stages of a clipped part, whose points `clip` places.
    #[cfg(not(exact_baked_shaders))]
    fn shader(&self, meshes: String, clip: &str) -> String;
    fn check(&self, look: &Mesh2d, part: usize);
    /// Gives each part a link, with the room of its grid.
    fn room(&self, look: &Mesh2d, links: &mut Vec<Link>);
    /// Writes the grid of a part whose run has room for one, if it is another than that
    /// of `was`, whose arrays the run holds.
    fn write_grid(
        &self,
        out: &mut Records<'_>,
        run: PayloadId,
        was: Option<&MeshPart>,
        part: &MeshPart,
    );
    /// Tells each mask's run where its grid and its picture are, and each clipped part's
    /// run the runs of its masks. Every part has its run and its record by now.
    fn link(
        &self,
        out: &mut Records<'_>,
        owner: &Owner,
        look: &Mesh2d,
        parts: &[Part],
        links: &mut [Link],
    );
}

#[derive(Default)]
pub(super) struct Clipping(Option<[PipelineId; 3]>);

/// The corners of the rectangle around a part's points. The part's payload has it too.
fn bounds(part: &MeshPart) -> (Vec2, Vec2) {
    let mut around = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for at in part.points.iter() {
        around.0 = Vec2::new(around.0.x.min(at.x), around.0.y.min(at.y));
        around.1 = Vec2::new(around.1.x.max(at.x), around.1.y.max(at.y));
    }
    around
}

/// The columns and the rows of the finest grid a mask may have.
fn cells(triangles: usize) -> usize {
    triangles.isqrt().clamp(1, MOST_CELLS)
}

/// The units of a mask's grid at its largest.
fn grid_units(part: &MeshPart) -> u32 {
    let triangles = part.indices.len() / 3;
    units(3 + cells(triangles).pow(2) + ENTRIES * triangles)
}

/// A grid's words: its columns and rows, where each cell's triangles start and where
/// the last one's end, then the triangles. A place is a word of the run, where the
/// grid starts at `at`.
fn grid(part: &MeshPart, at: usize) -> Vec<u32> {
    let (low, high) = bounds(part);
    let triangles = part.indices.as_chunks::<3>().0;
    // The columns and the rows, first and last, that a triangle's rectangle meets. The
    // rectangle is widened by more than the shader's rounding of a point.
    let meets = |sides: [usize; 2], corners: &[u16; 3]| {
        let axis = |side: usize, of: fn(Vec2) -> f32| {
            let scale = side as f32 / (of(high) - of(low)).max(f32::MIN_POSITIVE);
            let along = corners.map(|i| (of(part.points[usize::from(i)]) - of(low)) * scale);
            let first = along.into_iter().fold(f32::MAX, f32::min);
            let last = along.into_iter().fold(0.0, f32::max);
            [first - 1e-3, last + 1e-3].map(|c| (c as usize).min(side - 1))
        };
        [axis(sides[0], |p| p.x), axis(sides[1], |p| p.y)]
    };
    let mut sides = [cells(triangles.len()); 2];
    loop {
        // The entries, and how many columns and rows the triangles span in all.
        let mut spans = [0u64; 3];
        for corners in triangles {
            let [x, y] = meets(sides, corners).map(|[first, last]| (last - first + 1) as u64);
            spans = [spans[0] + x * y, spans[1] + x, spans[2] + y];
        }
        if spans[0] <= (ENTRIES * triangles.len()) as u64 {
            break;
        }
        sides[usize::from(spans[2] > spans[1])] /= 2;
    }
    let [columns, rows] = sides;
    let mut held = vec![Vec::new(); columns * rows];
    for (n, corners) in triangles.iter().enumerate() {
        let [x, y] = meets(sides, corners);
        for row in y[0]..=y[1] {
            for column in x[0]..=x[1] {
                held[row * columns + column].push(n as u32);
            }
        }
    }
    let mut words = vec![columns as u32, rows as u32];
    let mut start = at + 3 + held.len();
    for cell in &held {
        words.push(start as u32);
        start += cell.len();
    }
    words.push(start as u32);
    words.extend(held.iter().flatten());
    words
}

impl Masks for Clipping {
    fn register(&mut self, r: &mut Registrar<'_>) {
        r.shader_part(13, &[]);
        self.0 = Some(
            [
                (CoreBlend::Alpha, "masked_fragment"),
                (CoreBlend::Add, "masked_fragment"),
                (CoreBlend::Multiply, "masked_multiply"),
            ]
            .map(|(blend, fragment)| {
                r.pipeline(
                    Pipeline::new(Role::Color, "masked_vertex", &[])
                        .procedural()
                        .fragment(fragment)
                        .blend(blend)
                        .depth_write(false)
                        .lazy(),
                )
            }),
        );
    }
    fn pipeline(&self, blend: MeshBlend) -> PipelineId {
        self.0.expect("registered masks")[blend as usize - 1]
    }
    #[cfg(not(exact_baked_shaders))]
    fn shader(&self, meshes: String, clip: &str) -> String {
        text(&[&meshes, &SHADER.replaced("MESH_CLIP", clip)])
    }

    fn check(&self, look: &Mesh2d, part: usize) {
        let masks = &look.parts[part].masks;
        if masks.len() > MOST_MASKS {
            refusal::mesh_mask_count(part, masks.len(), MOST_MASKS);
        }
        for &mask in masks {
            let mask = usize::from(mask);
            if mask == part {
                refusal::mesh_mask_self(part);
            }
            let Some(of) = look.parts.get(mask) else {
                refusal::mesh_mask_index(part, mask, look.parts.len());
            };
            if !of.masks.is_empty() {
                refusal::mesh_mask_chain(part, mask);
            }
        }
    }
    fn room(&self, look: &Mesh2d, links: &mut Vec<Link>) {
        links.resize(look.parts.len(), Link::default());
        links.iter_mut().for_each(|link| link.room = 0);
        for &mask in look.parts.iter().flat_map(|part| &part.masks) {
            let mask = usize::from(mask);
            links[mask].room = grid_units(&look.parts[mask]);
        }
    }
    fn write_grid(
        &self,
        out: &mut Records<'_>,
        run: PayloadId,
        was: Option<&MeshPart>,
        part: &MeshPart,
    ) {
        let kept = was.is_some_and(|was| {
            same(&was.points, &part.points) && same(&was.indices, &part.indices)
        });
        let at = part.units();
        if run.len() > at && !kept {
            let words = grid(part, at as usize * UNIT);
            write(out, run, at, words.into_iter());
        }
    }
    fn link(
        &self,
        out: &mut Records<'_>,
        owner: &Owner,
        look: &Mesh2d,
        parts: &[Part],
        links: &mut [Link],
    ) {
        let word_of = |unit: u32| unit * UNIT as u32;
        for (at, (part, link)) in look.parts.iter().zip(links).enumerate() {
            let run = parts[at].run;
            let uvs = part.uvs_at();
            let mut words = [0; UNIT];
            words[..2].copy_from_slice(&[uvs, uvs + units(part.uvs.len() * 2)].map(word_of));
            if link.room > 0 {
                let record = out.record(owner, PART + at as u32);
                words[2] = word_of(part.units());
                words[3] = record.expect("a part's record").words[1] & PICTURE;
            } else if !part.masks.is_empty() {
                words[2] = part.masks.len() as u32 | u32::from(part.inverted) << 31;
                for (word, &mask) in words[3..].iter_mut().zip(&part.masks) {
                    *word = parts[usize::from(mask)].run.index();
                }
            }
            // A new run holds the first two words, which are all of a part alone.
            let mut held = [0; UNIT];
            held[..2].copy_from_slice(&words[..2]);
            if let Some((_, last)) = link.held.filter(|(of, _)| *of == run) {
                held = last;
            }
            if held != words {
                write(out, run, 1, words.into_iter());
            }
            link.held = Some((run, words));
        }
    }
}

/// `mask_texel` is a sprite's fragment stage as far as a picture's texel: the layers'
/// text patches it as it patches the sprite's, and it takes no derivative, which a
/// loop may not. That text patches `masked_vertex` too, by its `kind`. `MaskedOut` keeps its `meta_word` off location 3, by which the glyph
/// pictures' text finds `VertexOut`'s to add a field at location 4. A triangle's edges
/// are kept by a hundred-thousandth of its area, so that no pixel falls between two
/// triangles that share one.
#[cfg(not(exact_baked_shaders))]
const SHADER: &str = r#"
struct MaskedOut {
    @builtin(position) position: vec4f,
    @location(0) uv_or_local: vec2f,
    @location(1) colour: vec4f,
    @location(2) @interpolate(flat) payload_index: u32,
    @location(3) plane: vec2f,
    @location(4) @interpolate(flat) meta_word: u32,
}

fn mask_texel(in: VertexOut) -> vec4f {
    let kind = in.meta_word & 0xfu;
    let blend = 1u;
    if (kind == 0u) {
        return textureSampleLevel(sprite_atlas, sprite_sampler, in.uv_or_local, 0.0);
    }
    return vec4f(0.0);
}

fn mask_index(run: u32, indices: u32, vertex: u32) -> u32 {
    return (mesh_word(run, indices + vertex / 2u) >> ((vertex & 1u) * 16u)) & 0xffffu;
}

@vertex
fn masked_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> MaskedOut {
    let record = exact_record(instance);
    let p = payloads_2d[record.payload];
    let pose = exact_pose(record.pose);
    let kind = record.word1 & 0xfu;
    let index = mask_index(record.payload, mesh_word(record.payload, 13u), vertex);
    let local = mesh_pair(record.payload, 24u + index * 2u);
    let uv = mesh_pair(record.payload, mesh_word(record.payload, 12u) + index * 2u);
    var out: MaskedOut;
    out.position = depth_2d(MESH_CLIP, record.word1);
    out.uv_or_local = mix(p.b.xy, p.b.zw, uv);
    out.colour = unpack4x8unorm(record.word0);
    out.payload_index = record.payload;
    out.plane = local;
    out.meta_word = record.word1;
    return out;
}

fn mask_cross(a: vec2f, b: vec2f) -> f32 { return a.x * b.y - a.y * b.x; }

fn mask_alpha(run: u32, at: vec2f) -> f32 {
    let p = payloads_2d[run];
    let from_low = at - p.c;
    if (any(from_low < vec2f(0.0)) || any(from_low > p.a.xy)) { return 0.0; }
    let uvs = mesh_word(run, 12u);
    let indices = mesh_word(run, 13u);
    let grid = mesh_word(run, 14u);
    let sides = vec2u(mesh_word(run, grid), mesh_word(run, grid + 1u));
    let cell = min(vec2u(from_low / p.a.xy * vec2f(sides)), sides - 1u);
    let first = grid + 2u + cell.y * sides.x + cell.x;
    let end = mesh_word(run, first + 1u);
    var texel: VertexOut;
    texel.colour = vec4f(1.0);
    texel.payload_index = run;
    texel.meta_word = mesh_word(run, 15u);
    var alpha = 0.0;
    for (var n = mesh_word(run, first); n < end && alpha < 1.0; n++) {
        let corner = mesh_word(run, n) * 3u;
        let i = vec3u(mask_index(run, indices, corner), mask_index(run, indices, corner + 1u), mask_index(run, indices, corner + 2u));
        let a = mesh_pair(run, 24u + i.x * 2u) - at;
        let b = mesh_pair(run, 24u + i.y * 2u) - at;
        let c = mesh_pair(run, 24u + i.z * 2u) - at;
        let area = mask_cross(b - a, c - a);
        if (area == 0.0) { continue; }
        let w = vec3f(mask_cross(b, c), mask_cross(c, a), mask_cross(a, b)) / area;
        if (any(w < vec3f(-1e-5))) { continue; }
        // A picture still to arrive has an empty rectangle, and shows its last word.
        var found = p.b.w;
        if (p.b.x != p.b.z) {
            let uv = w.x * mesh_pair(run, uvs + i.x * 2u) + w.y * mesh_pair(run, uvs + i.y * 2u) + w.z * mesh_pair(run, uvs + i.z * 2u);
            texel.uv_or_local = mix(p.b.xy, p.b.zw, uv);
            found = mask_texel(texel).a;
        }
        alpha = max(alpha, found);
    }
    return alpha;
}

fn masked_colour(in: MaskedOut) -> vec4f {
    var part: VertexOut;
    part.position = in.position;
    part.uv_or_local = in.uv_or_local;
    part.colour = in.colour;
    part.payload_index = in.payload_index;
    part.meta_word = in.meta_word;
    let colour = sprite_colour(part);
    let masks = mesh_word(in.payload_index, 14u);
    var cover = 0.0;
    for (var n = 0u; n < (masks & 0xfu); n++) {
        cover = max(cover, mask_alpha(mesh_word(in.payload_index, 15u + n), in.plane));
    }
    if ((masks >> 31u) == 1u) { cover = 1.0 - cover; }
    return vec4f(colour.rgb, colour.a * cover);
}

@fragment
fn masked_fragment(in: MaskedOut) -> @location(0) vec4f {
    return masked_colour(in);
}

@fragment
fn masked_multiply(in: MaskedOut) -> @location(0) vec4f {
    let s = masked_colour(in);
    return vec4f(s.rgb * s.a, s.a);
}
"#;

#[cfg(test)]
#[path = "../tests/unit/masks.rs"]
mod tests;
