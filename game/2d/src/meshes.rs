//! Textured triangle meshes whose points change while the game runs: the parts of a
//! rigged 2D character, drawn among the producer's other blended looks.
//!
//! A part is one counted record: a repetition is a triangle, and its vertex stage
//! reads the part's payload run. The run is a sprite's payload, a unit that says
//! where the texture coordinates and the indices start, then the points, the
//! coordinates and the indices, each from a unit of its own. A deformation
//! writes the units of the points and the sprite's payload. A mask's run ends in its
//! grid (`masks`).

use super::masks::{Clipping, Masks};
use super::*;
#[cfg(not(exact_baked_shaders))]
use exact_game_core::data::{text, Replaced};
use exact_game_core::ViewId;
use exact_game_render_core::Record;
use std::rc::Rc;

mod listed {
    use super::Mesh2d;
    exact_game_core::components! { looks: [Mesh2d], }
}
pub use listed::list;

/// The most parts of one mesh.
const MOST_PARTS: u32 = 1_024;
/// The record part of a mesh's first part, past those of the other 2D looks.
const PART: u32 = 32_768;
/// The words and the bytes of a payload unit.
pub(super) const UNIT: usize = PAYLOAD / 4;
/// The units before a part's points.
const HEAD: u32 = 2;
/// Set in the second word of a clipped part's record, where a shape has its rim.
const CLIPPED: u32 = FLAG_RIM;
/// The kind and the layer byte of a part's record, which name its picture.
const PICTURE: u32 = 0xFF0F;

/// How a [`MeshPart`] joins what the target holds. Each takes straight-alpha colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MeshBlend {
    /// Covers what is behind it by its alpha.
    #[default]
    Alpha = 1,
    /// Adds its colour times its alpha.
    Add = 2,
    /// Multiplies what is behind it by its colour, as far as its alpha says.
    Multiply = 3,
}

/// Triangles that show one picture. The arrays are shared: a part cloned from the
/// tick before costs no copy, and only the arrays that differ are written again.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct MeshPart {
    /// What it shows: the regions a [`Sprite`] takes.
    pub region: Region,
    /// Positions in world units about the owner's pose, `y` up.
    pub points: Rc<[Vec2]>,
    /// For each point, its place in the region: `(0, 0)` is the top left and
    /// `(1, 1)` the bottom right. A place outside samples what is beside the region.
    pub uvs: Rc<[Vec2]>,
    /// Three points a triangle, in either winding.
    pub indices: Rc<[u16]>,
    /// Multiplies the picture. A part of alpha zero draws nothing.
    pub tint: [u8; 4],
    pub blend: MeshBlend,
    /// The parts of the same mesh, by index, that clip this one: it shows as far as the
    /// greatest alpha of their pictures. See [`Sprites::mesh_masks`].
    pub masks: Vec<u16>,
    /// Shows this part where its masks are not. A part without masks shows whole.
    pub inverted: bool,
}
setters!(MeshPart, region: Region, tint: [u8; 4], blend: MeshBlend, inverted: bool);

impl MeshPart {
    /// An untinted part that covers what is behind it by its picture's alpha.
    pub fn new(
        region: Region,
        points: impl Into<Rc<[Vec2]>>,
        uvs: impl Into<Rc<[Vec2]>>,
        indices: impl Into<Rc<[u16]>>,
    ) -> MeshPart {
        MeshPart {
            region,
            points: points.into(),
            uvs: uvs.into(),
            indices: indices.into(),
            tint: [255; 4],
            blend: MeshBlend::Alpha,
            masks: Vec::new(),
            inverted: false,
        }
    }

    /// Clips this part by the union of these parts of the same mesh, up to eight.
    pub fn masks(mut self, masks: impl Into<Vec<u16>>) -> MeshPart {
        self.masks = masks.into();
        self
    }

    /// The corners of the rectangle around its points.
    pub(super) fn bounds(&self) -> [Vec2; 2] {
        let first = self.points.first().copied().unwrap_or(Vec2::ZERO);
        self.points.iter().fold([first; 2], |[low, high], at| {
            [
                Vec2::new(low.x.min(at.x), low.y.min(at.y)),
                Vec2::new(high.x.max(at.x), high.y.max(at.y)),
            ]
        })
    }

    fn units(&self) -> u32 {
        self.uvs_at() + units(self.uvs.len() * 2) + units(self.indices.len().div_ceil(2))
    }
    fn uvs_at(&self) -> u32 {
        HEAD + units(self.points.len() * 2)
    }

    /// The sprite's payload that places its picture, the kind and layer bits of its
    /// record, and whether its picture is still to arrive.
    fn head(&self, sprites: &SyncState<'_>, parallax: u32) -> ([u8; PAYLOAD], u32, bool) {
        // A named rectangle's pivot is for a sprite; a part's points say where it is.
        let placed = sprites.resolve_region(self.region, [false; 2], &mut Vec2::default());
        let pending = placed.is_none() && !sprites.shelf_ready();
        let (uv, sample, picture) = placed.unwrap_or_else(|| {
            let shown = if cfg!(debug_assertions) { 1.0 } else { 0.0 };
            let picture = sprites.layers.map_or(13, |l| l.picture_word(self.region));
            ([0.0, 0.0, 0.0, shown], [0; 4], picture)
        });
        // The rectangle around the points, as a sprite's: the look report reads it.
        let [low, high] = self.bounds();
        let head = encode_payload(
            [high.x - low.x, high.y - low.y, 0.0, 0.0],
            uv,
            [low.x, low.y],
            u32::from_le_bytes(sample),
            parallax,
        );
        (head, picture, pending)
    }

    /// Refuses a region the producer has not, and arrays that do not describe triangles.
    fn check(&self, sprites: &SyncState<'_>, part: usize, was: Option<&MeshPart>) {
        sprites.resolve_region(self.region, [false; 2], &mut Vec2::default());
        let (points, uvs, indices) = (self.points.len(), self.uvs.len(), self.indices.len());
        if points != uvs || points > 65_536 || !indices.is_multiple_of(3) {
            refusal::mesh_part(part, points, uvs, indices);
        }
        let kept = was.is_some_and(|was| {
            was.points.len() == points && Rc::ptr_eq(&was.indices, &self.indices)
        });
        if let Some(&index) = self
            .indices
            .iter()
            .find(|&&i| !kept && i as usize >= points)
        {
            refusal::mesh_index(part, index.into(), points);
        }
        let finite = |at: &Vec2| at.x.is_finite() && at.y.is_finite();
        for each in [&self.points, &self.uvs] {
            if let Some(point) = each.iter().position(|at| !finite(at)) {
                refusal::mesh_point(part, point);
            }
        }
    }
}

pub(super) fn units(words: usize) -> u32 {
    words.div_ceil(UNIT) as u32
}

fn same<T: PartialEq>(a: &Rc<[T]>, b: &Rc<[T]>) -> bool {
    Rc::ptr_eq(a, b) || a == b
}

impl PartialEq for MeshPart {
    fn eq(&self, other: &MeshPart) -> bool {
        self.region == other.region
            && self.tint == other.tint
            && self.blend == other.blend
            && self.masks == other.masks
            && self.inverted == other.inverted
            && same(&self.points, &other.points)
            && same(&self.uvs, &other.uvs)
            && same(&self.indices, &other.indices)
    }
}

/// A mesh of parts at its owner's pose, drawn from the first part to the last. The
/// whole mesh has one place among the producer's blended looks, by `layer` and
/// `order`: a sprite is behind all of its parts or in front of them all. It tests
/// depth and does not write it. Its points change at ticks; a frame between two
/// ticks interpolates its owner's pose alone.
///
/// Each part is a draw. A deformation uploads the arrays that changed, so clone the
/// texture coordinates and indices of the tick before.
///
/// ```
/// use exact_game_2d::*;
/// use exact_game_core::math::Vec2;
///
/// let v = Vec2::new;
/// let cloth = |sway: f32| {
///     let points = [v(-0.3, 0.4), v(0.3, 0.4), v(0.4 + sway, -0.4), v(-0.4 + sway, -0.4)];
///     let uvs = [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)];
///     MeshPart::new(Region::Cell(1), points, uvs, [0, 1, 2, 0, 2, 3])
/// };
/// let shade = cloth(0.1).tint([120, 100, 160, 128]).blend(MeshBlend::Multiply);
/// let cape = Mesh2d::new([cloth(0.1), shade]).layer(2);
/// // In a game: `Registration::list(mesh_list())`, `sprites.meshes()`, `out.look(cape)`.
/// # assert_eq!(cape.parts.len(), 2);
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Mesh2d {
    pub parts: Rc<[MeshPart]>,
    /// Multiplies every part's tint.
    pub tint: [u8; 4],
    pub layer: i16,
    pub order: Order,
}
setters!(Mesh2d, tint: [u8; 4], layer: i16, order: Order);

impl Mesh2d {
    pub fn new(parts: impl Into<Rc<[MeshPart]>>) -> Mesh2d {
        Mesh2d {
            parts: parts.into(),
            tint: [255; 4],
            layer: 0,
            order: Order::Key(0),
        }
    }

    /// Its points and its triangles, over every part.
    fn size(&self) -> [usize; 2] {
        self.parts.iter().fold([0; 2], |[points, triangles], part| {
            [
                points + part.points.len(),
                triangles + part.indices.len() / 3,
            ]
        })
    }
}

/// The most a producer's meshes hold at once, counted for the world and for each
/// view's overlay. A mesh that does not fit in what the owners before it leave is
/// left out whole, and the look report names it.
#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    pub points: usize,
    pub triangles: usize,
}
impl Default for MeshOptions {
    fn default() -> Self {
        Self {
            points: 65_536,
            triangles: 65_536,
        }
    }
}

impl Sprites {
    /// Adds [`Mesh2d`] looks to this ordered stream. Register them with
    /// [`mesh_list`](crate::mesh_list).
    pub fn meshes(self) -> Self {
        self.meshes_with(MeshOptions::default())
    }

    /// Adds [`Mesh2d`] looks with a budget of points and triangles.
    pub fn meshes_with(mut self, options: MeshOptions) -> Self {
        let wrap = self.meshes.map_or(plain as Wrap, |(_, wrap)| wrap);
        self.meshes = Some((options, wrap));
        self
    }

    /// Adds [`Mesh2d`] looks, as [`Self::meshes`] does, whose parts may name others as
    /// their masks ([`MeshPart::masks`]), before or after [`Self::meshes_with`].
    ///
    /// A clipped part shows as far as the greatest alpha of its masks' pictures, or as
    /// far as that alpha is short of one when it is [`inverted`](MeshPart::inverted).
    /// Neither a mask's tint nor its blend counts, so a mask of tint alpha zero clips
    /// without being drawn. A mask has no masks of its own.
    ///
    /// Masks take no pass and no texture. Each pixel of a clipped part samples every
    /// picture that its masks have there, so clip a part of its own size, not a sheet
    /// over the whole view. A picture's soft edge clips softly. The edge of a mask's
    /// triangles is tested once a pixel, multisampled or not: leave a transparent
    /// border in the picture for a smooth one.
    ///
    /// ```
    /// use exact_game_2d::*;
    /// use exact_game_core::math::Vec2;
    ///
    /// let quad = |cell, half: f32, x: f32| {
    ///     let v = Vec2::new;
    ///     let (left, right) = (x - half, x + half);
    ///     let points = [v(left, half), v(right, half), v(right, -half), v(left, -half)];
    ///     let uvs = [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)];
    ///     MeshPart::new(Region::Cell(cell), points, uvs, [0, 1, 2, 0, 2, 3])
    /// };
    /// let white = quad(0, 0.5, 0.0);
    /// let iris = quad(1, 0.4, 0.3).masks([0]);
    /// let lashes = quad(2, 0.7, 0.0).masks([0]).inverted(true);
    /// let eye = Mesh2d::new([white, iris, lashes]);
    /// let sprites = Sprites::new(Atlas::flat(1, 3, &[[255; 4]; 3])).mesh_masks();
    /// # assert_eq!(eye.parts[1].masks, [0]);
    /// ```
    pub fn mesh_masks(mut self) -> Self {
        let options = self.meshes.map(|(options, _)| options);
        self.meshes = Some((options.unwrap_or_default(), masked));
        self
    }
}

fn plain(extras: &mut Option<Box<dyn Extras>>, options: MeshOptions) {
    install(extras, options, None);
}
fn masked(extras: &mut Option<Box<dyn Extras>>, options: MeshOptions) {
    install(extras, options, Some(Box::new(Clipping::default())));
}
fn install(
    extras: &mut Option<Box<dyn Extras>>,
    options: MeshOptions,
    masks: Option<Box<dyn Masks>>,
) {
    let other = extras.take();
    *extras = Some(Box::new(Meshes {
        other: other.unwrap_or_else(|| Box::new(KindList::default())),
        options,
        pipelines: None,
        masks,
        scopes: Vec::new(),
    }));
}

pub(crate) type Wrap = fn(&mut Option<Box<dyn Extras>>, MeshOptions);

/// How the record of a mesh's part is blended; none for any other record.
pub(crate) fn blend_of(record: &Record) -> Option<MeshBlend> {
    let word = record.words[1];
    // A particle's record is counted too, and has a kind of its own.
    if record.count.is_none() || word & 0xF == 14 {
        return None;
    }
    Some(match (word >> 4) & 3 {
        2 => MeshBlend::Add,
        3 => MeshBlend::Multiply,
        _ => MeshBlend::Alpha,
    })
}

struct Meshes {
    other: Box<dyn Extras>,
    options: MeshOptions,
    /// By [`MeshBlend`], from `Alpha`.
    pipelines: Option<[PipelineId; 3]>,
    masks: Option<Box<dyn Masks>>,
    scopes: Vec<Scope>,
}

struct Scope {
    view: Option<ViewId>,
    /// In the order of their owners.
    rows: Vec<Row>,
}

struct Row {
    owner: Owner,
    look: Mesh2d,
    /// The look its payloads hold, when `look` is another.
    was: Option<Mesh2d>,
    /// Its parts as drawn, or none while the budget leaves it out.
    drawn: Option<Vec<Part>>,
}

struct Part {
    run: PayloadId,
    head: [u8; PAYLOAD],
    /// Its run's second unit: where its arrays start, then its grid as a mask, or its
    /// masks.
    links: [u32; UNIT],
    /// Its picture has not arrived.
    pending: bool,
}

/// A pipeline of the meshes' parts.
pub(super) fn pipeline(vertex: &'static str, fragment: &'static str, blend: CoreBlend) -> Pipeline {
    Pipeline::new(Role::Color, vertex, &[])
        .procedural()
        .fragment(fragment)
        .blend(blend)
        .depth_write(false)
        .lazy()
}

/// Writes `words` into a run from unit `at`, a whole unit at a time.
pub(super) fn write(
    out: &mut Records<'_>,
    run: PayloadId,
    at: u32,
    words: impl Iterator<Item = u32>,
) {
    let mut words = words.peekable();
    for at in at.. {
        if words.peek().is_none() {
            break;
        }
        let mut unit = [0; PAYLOAD];
        for bytes in unit.as_chunks_mut::<4>().0 {
            *bytes = words.next().unwrap_or(0).to_le_bytes();
        }
        out.payload_at(run, at, &unit);
    }
}

fn pairs(of: &[Vec2]) -> impl Iterator<Item = u32> + '_ {
    of.iter().flat_map(|at| [at.x.to_bits(), at.y.to_bits()])
}

impl Row {
    /// Removes the parts from `keep` on.
    fn truncate(&mut self, out: &mut Records<'_>, keep: usize) {
        let Some(parts) = &mut self.drawn else {
            return;
        };
        for (at, part) in parts.drain(keep.min(parts.len())..).enumerate() {
            out.remove(&self.owner, PART + (keep + at) as u32);
            out.free_payload(part.run);
        }
    }

    /// Makes the payloads and the records those of the look.
    fn write(
        &mut self,
        sprites: &mut SyncState<'_>,
        masks: Option<&dyn Masks>,
        out: &mut Records<'_>,
        y: f32,
        parallax: u32,
    ) {
        self.truncate(out, self.look.parts.len());
        let (owner, look) = (&self.owner, &self.look);
        let held = self.was.take();
        let held = held.as_ref().unwrap_or(look);
        let parts = self.drawn.get_or_insert_default();
        let by_pose = matches!(look.order, Order::Y);
        let sort = sprites.sort_key(Blend::Alpha, look.layer, look.order, y);
        let used = masks.map_or(Vec::new(), |masks| masks.used(look));
        for (at, part) in look.parts.iter().enumerate() {
            let mask = masks.filter(|_| used[at]);
            let grid = part.units();
            let length = grid + mask.map_or(0, |masks| masks.grid_units(part));
            // The arrays its run holds, where the run is kept.
            let was = held
                .parts
                .get(at)
                .filter(|_| parts.get(at).is_some_and(|p| p.run.len() == length))
                .filter(|was| was.points.len() == part.points.len());
            let kept = parts.get(at).filter(|_| was.is_some());
            let run = kept.map_or_else(|| out.payloads(length), |kept| kept.run);
            let uvs = part.uvs_at();
            let indices = uvs + units(part.uvs.len() * 2);
            if was.is_none_or(|was| !same(&was.points, &part.points)) {
                write(out, run, HEAD, pairs(&part.points));
            }
            if was.is_none_or(|was| !same(&was.uvs, &part.uvs)) {
                write(out, run, uvs, pairs(&part.uvs));
            }
            if was.is_none_or(|was| !same(&was.indices, &part.indices)) {
                let of = part.indices.chunks(2);
                let word = |of: &[u16]| of.iter().rev().fold(0, |w, &i| w << 16 | u32::from(i));
                write(out, run, indices, of.map(word));
            }
            if let Some(masks) = mask {
                let kept = |was: &MeshPart| {
                    same(&was.points, &part.points) && same(&was.indices, &part.indices)
                };
                if !was.is_some_and(kept) {
                    masks.write_grid(out, run, grid, part);
                }
            }

            let (head, picture, pending) = part.head(sprites, parallax);
            if kept.is_none_or(|kept| kept.head != head) {
                out.payload_at(run, 0, &head);
            }

            let tint: [u8; 4] = std::array::from_fn(|c| {
                ((part.tint[c] as u32 * look.tint[c] as u32 * 2 + 255) / 510) as u8
            });
            let words = [
                u32::from_le_bytes(tint),
                pack_word1(KIND_SPRITE, Blend::Opaque, look.order, 0, look.layer)
                    | (part.blend as u32) << 4
                    | if part.masks.is_empty() { 0 } else { CLIPPED }
                    | picture,
            ];
            let triangles = match tint[3] {
                0 => 0,
                _ => part.indices.len() as u32 / 3,
            };
            let id = PART + at as u32;
            let same = out.record(owner, id).is_some_and(|r| {
                r.payload == Some(run)
                    && r.words == words
                    && r.count == Some(triangles)
                    && (by_pose || r.sort == sort)
            });
            if !same {
                let draw = Draw::new(sort).payload(run).words(words).count(triangles);
                out.set(owner, id, draw.ordered_by_pose(by_pose));
            }
            let links = kept.map_or([0; UNIT], |kept| kept.links);
            let part = Part {
                run,
                head,
                links,
                pending,
            };
            match parts.get_mut(at) {
                Some(held) => {
                    let old = std::mem::replace(held, part).run;
                    if old != run {
                        out.free_payload(old);
                    }
                }
                None => parts.push(part),
            }
        }
        // A clipped part names its masks' runs, which every part has by now.
        for (at, part) in look.parts.iter().enumerate() {
            let uvs = part.uvs_at();
            let mut links = [0; UNIT];
            links[0] = uvs * UNIT as u32;
            links[1] = (uvs + units(part.uvs.len() * 2)) * UNIT as u32;
            if let Some(masks) = masks {
                if used[at] {
                    let record = out
                        .record(owner, PART + at as u32)
                        .expect("a part's record");
                    links[2] = part.units() * UNIT as u32;
                    links[3] = record.words[1] & PICTURE;
                } else if !part.masks.is_empty() {
                    masks.link(part, &|mask| parts[mask].run.index(), &mut links[2..]);
                }
            }
            if parts[at].links != links {
                write(out, parts[at].run, 1, links.into_iter());
                parts[at].links = links;
            }
        }
    }
}

impl Extras for Meshes {
    fn pixel_art(&self) -> bool {
        self.other.pixel_art()
    }
    fn draw(&self, pass: &mut Pass<'_>, batch: Batch, blend: Blend) {
        let particles = self.other.particles();
        let pipelines = self.pipelines.expect("registered meshes");
        pass.draw_counted_by(batch, |record| match blend_of(record) {
            Some(blend) => match &self.masks {
                Some(masks) if record.words[1] & CLIPPED != 0 => (masks.pipeline(blend), 3),
                _ => (pipelines[blend as usize - 1], 3),
            },
            None => {
                let particles = particles.expect("a particle's pipeline");
                (particles[usize::from(blend == Blend::Add)], 6)
            }
        });
    }
    fn until(&self, view: ViewId) -> Option<exact_game_core::Tick> {
        self.other.until(view)
    }
    fn forget(&mut self, view: ViewId) {
        self.other.forget(view);
    }
    fn register(&mut self, r: &mut Registrar<'_>, parts: &mut shader::Parts, faults: u32) {
        self.other.register(r, parts, faults);
        r.look::<Mesh2d>();
        r.report_rejections();
        r.shader_part(12, &[]);
        self.pipelines = Some(
            [
                (CoreBlend::Alpha, "sprite_fragment"),
                (CoreBlend::Add, "sprite_fragment"),
                (CoreBlend::Multiply, "mesh_multiply"),
            ]
            .map(|(blend, fragment)| r.pipeline(pipeline("mesh_vertex", fragment, blend))),
        );
        if let Some(masks) = &mut self.masks {
            masks.register(r);
        }
    }
    #[cfg(not(exact_baked_shaders))]
    fn patch_shader(&self, wgsl: String, faults: u32) -> String {
        let source = self.other.patch_shader(wgsl, faults);
        let clip = if source.contains("fn pixel_clip(") {
            "pixel_clip(pose, vec3f(local, 0.0), bitcast<f32>(p.extra))"
        } else {
            "exact_clip(exact_world(pose, vec3f(local, 0.0)))"
        };
        let masks = self.masks.as_ref().map(|masks| masks.shader(VERTEX));
        text(&[
            &source.replaced(
                "@fragment\nfn sprite_fragment(in: VertexOut) -> @location(0) vec4f {",
                "fn sprite_colour(in: VertexOut) -> vec4f {",
            ),
            READS,
            &VERTEX.replaced("MESH_CLIP", clip),
            FRAGMENTS,
            &masks.unwrap_or_default().replaced("MESH_CLIP", clip),
        ])
    }

    fn sync(&mut self, sprites: &mut SyncState<'_>, c: &Changes<'_>, out: &mut Records<'_>) {
        self.other.sync(sprites, c, out);
        let view = out.view();
        let held = self.scopes.iter().position(|s| s.view == view);
        let mut changes = c.of::<Mesh2d>().peekable();
        if held.is_none() && changes.peek().is_none() {
            return;
        }
        let at = held.unwrap_or_else(|| {
            let rows = Vec::new();
            self.scopes.push(Scope { view, rows });
            self.scopes.len() - 1
        });
        let rows = &mut self.scopes[at].rows;
        let changed = changes.peek().is_some();
        for (owner, look) in changes {
            let at = rows.binary_search_by(|row| row.owner.cmp(owner));
            let Some(look) = look else {
                if let Ok(at) = at {
                    rows.remove(at).truncate(out, 0);
                }
                continue;
            };
            if look.parts.len() > MOST_PARTS as usize {
                refusal::mesh_parts(look.parts.len(), MOST_PARTS);
            }
            let before = at.ok().map(|at| &rows[at].look.parts);
            for (n, part) in look.parts.iter().enumerate() {
                part.check(sprites, n, before.and_then(|parts| parts.get(n)));
                if !part.masks.is_empty() {
                    match &self.masks {
                        Some(masks) => masks.check(look, n),
                        None => refusal::mesh_masks(n),
                    }
                }
            }
            let look = look.clone();
            match at {
                Ok(at) => {
                    let was = std::mem::replace(&mut rows[at].look, look);
                    // A row can change twice in one sync; its payloads hold the first look.
                    rows[at].was.get_or_insert(was);
                }
                Err(at) => rows.insert(
                    at,
                    Row {
                        owner: owner.clone(),
                        look,
                        was: None,
                        drawn: None,
                    },
                ),
            }
        }
        if changed {
            let mut room = [self.options.points, self.options.triangles];
            for row in rows.iter_mut() {
                let [points, triangles] = row.look.size();
                if points > room[0] || triangles > room[1] {
                    row.truncate(out, 0);
                    row.drawn = None;
                    row.was = None;
                    continue;
                }
                room = [room[0] - points, room[1] - triangles];
                if row.was.is_some() || row.drawn.is_none() {
                    let y = c.translation(&row.owner).y;
                    let parallax = self.other.parallax(row.look.layer, sprites.faults());
                    row.write(sprites, self.masks.as_deref(), out, y, parallax.to_bits());
                }
            }
        }
        // The wait only asks for a sync; the first one with a ready shelf places them.
        for row in rows.iter_mut() {
            let parts = row.drawn.iter_mut().flatten().zip(row.look.parts.iter());
            for (held, part) in parts.filter(|(held, _)| held.pending) {
                if !sprites.shelf_ready() {
                    sprites.wait_for_shelf(out);
                    break;
                }
                let parallax = self.other.parallax(row.look.layer, sprites.faults());
                (held.head, _, held.pending) = part.head(sprites, parallax.to_bits());
                out.payload_at(held.run, 0, &held.head);
            }
        }
        if rows.is_empty() {
            self.scopes.remove(at);
        }
    }

    fn parallax(&self, layer: i16, faults: u32) -> f32 {
        self.other.parallax(layer, faults)
    }
    fn report(
        &self,
        view: &ViewMath,
        out: &mut Reported<'_>,
        layers: Option<&dyn layers::Pictures>,
    ) -> bool {
        let scope = self.scopes.iter().find(|s| s.view == out.view());
        for row in scope.iter().flat_map(|s| &s.rows) {
            if row.drawn.is_none() {
                out.reject(
                    &row.owner,
                    "mesh budget: raise the points or triangles of `MeshOptions`",
                );
            }
        }
        self.other.report(view, out, layers)
    }
    fn ensure(&mut self, tag: KindTag, make: fn() -> Box<dyn Kind2d>) -> &mut dyn Kind2d {
        self.other.ensure(tag, make)
    }
    fn set_pixel(&mut self, kind: Box<dyn Kind2d>) -> bool {
        self.other.set_pixel(kind)
    }
    #[cfg(debug_assertions)]
    fn text_parts(&self, id: PayloadId) -> Option<Vec<u32>> {
        self.other.text_parts(id)
    }
}

#[cfg(not(exact_baked_shaders))]
const READS: &str = r#"
fn mesh_word(base: u32, offset: u32) -> u32 {
    let p = payloads_2d[base + offset / 12u];
    let i = offset % 12u;
    if (i < 4u) { return bitcast<vec4u>(p.a)[i]; }
    if (i < 8u) { return bitcast<vec4u>(p.b)[i - 4u]; }
    if (i < 10u) { return bitcast<vec2u>(p.c)[i - 8u]; }
    return select(p.aux, p.extra, i == 11u);
}
fn mesh_pair(base: u32, offset: u32) -> vec2f {
    return vec2f(bitcast<f32>(mesh_word(base, offset)), bitcast<f32>(mesh_word(base, offset + 1u)));
}
"#;
#[cfg(not(exact_baked_shaders))]
const VERTEX: &str = r#"
@vertex
fn mesh_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> VertexOut {
    let record = exact_record(instance);
    let p = payloads_2d[record.payload];
    let pose = exact_pose(record.pose);
    let kind = record.word1 & 0xfu;
    let uvs = mesh_word(record.payload, 12u);
    let indices = mesh_word(record.payload, 13u);
    let index = (mesh_word(record.payload, indices + vertex / 2u) >> ((vertex & 1u) * 16u)) & 0xffffu;
    let local = mesh_pair(record.payload, 24u + index * 2u);
    var out: VertexOut;
    out.position = depth_2d(MESH_CLIP, record.word1);
    out.uv_or_local = mix(p.b.xy, p.b.zw, mesh_pair(record.payload, uvs + index * 2u));
    out.colour = unpack4x8unorm(record.word0);
    out.payload_index = record.payload;
    out.meta_word = record.word1;
    return out;
}
"#;
/// The sprite's fragment stage samples a part, so a part shows every picture a
/// sprite shows. The multiplying pipeline alone takes colour times alpha.
#[cfg(not(exact_baked_shaders))]
const FRAGMENTS: &str = r#"
@fragment
fn sprite_fragment(in: VertexOut) -> @location(0) vec4f {
    return sprite_colour(in);
}

@fragment
fn mesh_multiply(in: VertexOut) -> @location(0) vec4f {
    let s = sprite_colour(in);
    return vec4f(s.rgb * s.a, s.a);
}
"#;
