//! Counts what a file would take before anything of that size is allocated or
//! read, from the numbers its JSON declares.
//!
//! A field that is missing or malformed counts as nothing here. The reader
//! refuses it by its path, before it allocates.

use crate::budget::over;
use crate::gltf::{self, model_fault, EmbeddedImage, PictureSource};
use crate::gltf_json::Json;
use crate::{picture, Budget, Fault, LargePictures, Seeds};
use exact_game_asset::model::{MATERIAL, NODE, PART, VERTEX};
use exact_game_asset::model_picture::{Encoding, CLASSES, LARGE};

/// Record bytes: a triangle's indices; a skinned vertex's weights; an animated
/// model's binding for each part, node, joint, track of a node, clip and key;
/// a material with the handles of its five pictures; and both headers.
const TRIANGLE: u64 = 12;
const WEIGHTS: u64 = 20;
const BINDING: u64 = 8;
const RIG_NODE: u64 = 56;
const JOINT: u64 = 56;
const TRACKS: u64 = 24;
const CLIP: u64 = 24;
const KEY: u64 = 56;
const MATERIAL_ROW: u64 = MATERIAL as u64 + 5 * 8;
const HEADERS: u64 = 80;

/// What one mesh takes each time a node draws it.
#[derive(Clone, Copy, Default)]
struct Cost {
    bytes: u64,
    vertices: u64,
    triangles: u64,
    /// Rows of sparse influences, which are read again for each node.
    influences: u64,
    targets: u64,
}

/// A sum held against one field of the budget.
struct Meter {
    field: &'static str,
    used: u64,
    allows: u64,
}

impl Meter {
    fn new(field: &'static str, allows: u64) -> Self {
        let used = 0;
        Self {
            field,
            used,
            allows,
        }
    }

    fn charge(&mut self, place: &dyn Fn() -> String, amount: u64) -> Result<(), Fault> {
        self.used = self.used.saturating_add(amount);
        if self.used > self.allows {
            return Err(over(&place(), self.field, self.used, self.allows));
        }
        Ok(())
    }
}

fn rows(list: &Json) -> &[Json] {
    list.list().unwrap_or_default()
}

fn number(value: &Json) -> u64 {
    value.index().unwrap_or(0) as u64
}

/// The rows an accessor declares, and those its sparse part replaces.
fn accessor(json: &Json, index: &Json) -> [u64; 2] {
    let row = index.index().and_then(|i| json.get("accessors").at(i));
    row.map_or([0; 2], |a| {
        [number(a.get("count")), number(a.get("sparse").get("count"))]
    })
}

/// Counts the model's record, and the rows the readers visit.
pub(crate) fn model(json: &Json, budget: &Budget) -> Result<bool, Fault> {
    let mut geometry = Meter::new("geometry_bytes", budget.geometry_bytes);
    let mut instances = Meter::new("instance_bytes", budget.instance_bytes);
    let mut triangles = Meter::new("triangles", budget.triangles);
    // A file can name the same rows many times, or in meshes nothing draws, and
    // they take time but no memory. No row a model needs is under four bytes of
    // its record.
    let whole = (budget.geometry_bytes)
        .saturating_add(budget.instance_bytes)
        .saturating_add(budget.animation_bytes);
    let mut read = Meter::new(
        "geometry_bytes`, `instance_bytes` and `animation_bytes",
        whole,
    );

    let declared = rows(json.get("nodes")).len();
    if declared > budget.nodes {
        return Err(over("nodes", "nodes", declared as u64, budget.nodes as u64));
    }
    let animated = gltf::animated(json)?;
    let materials = rows(json.get("materials")).len() as u64 + 1;
    geometry.charge(&|| "materials".into(), HEADERS + materials * MATERIAL_ROW)?;
    for (s, skin) in rows(json.get("skins")).iter().enumerate() {
        let place = || format!("skins[{s}]");
        let joints = rows(skin.get("joints")).len() as u64;
        geometry.charge(&place, joints * JOINT)?;
        let [_, sparse] = accessor(json, skin.get("inverseBindMatrices"));
        read.charge(&place, sparse * 4)?;
    }
    let mut costs = Vec::new();
    for (m, mesh) in rows(json.get("meshes")).iter().enumerate() {
        let mut cost = Cost::default();
        for (i, p) in rows(mesh.get("primitives")).iter().enumerate() {
            let visited = primitive(json, p, &mut cost);
            read.charge(&|| format!("meshes[{m}].primitives[{i}]"), visited * 4)?;
        }
        if cost.targets != 0 {
            let names = rows(mesh.get("extras").get("targetNames"));
            for t in 0..cost.targets as usize {
                let name = names.get(t).and_then(|n| n.text().ok());
                let len = name.map_or_else(|| t.max(1).ilog10() as u64 + 1, |n| n.len() as u64);
                cost.bytes = cost.bytes.saturating_add(16 + len);
            }
        }
        costs.push(cost);
    }
    // A hierarchy that is no tree is refused here, before its meshes are counted.
    let (nodes, _, sources) = gltf::nodes(json, animated).map_err(model_fault)?;
    let declared = rows(json.get("nodes"));
    // Version 3 indexes every vertex, including those on meshes without targets.
    let targets: u64 = nodes
        .iter()
        .filter_map(|n| costs.get(n.mesh as usize))
        .map(|c| c.targets)
        .sum();
    if targets != 0 {
        geometry.charge(&|| "morph targets".into(), 40 + 4)?;
    }
    let mut drawn = vec![false; costs.len()];
    for (node, source) in nodes.iter().zip(sources) {
        let row = &declared[source];
        let place = || format!("nodes[{source}]");
        let named = row.get("name").text().map_or(0, |n| n.len() as u64);
        let rig = if animated { RIG_NODE + named } else { 0 };
        geometry.charge(&place, NODE as u64 + rig)?;
        let mesh = node.mesh as usize;
        let Some(cost) = costs.get(mesh) else {
            continue;
        };
        let place = || format!("nodes[{source}].mesh[{mesh}]");
        let mut bytes = cost.bytes;
        if targets != 0 {
            bytes = bytes.saturating_add(cost.vertices.saturating_mul(4));
        }
        if !row.get("skin").absent() {
            bytes = bytes.saturating_add(cost.vertices.saturating_mul(WEIGHTS));
            read.charge(&place, cost.influences * 4)?;
        }
        triangles.charge(&place, cost.triangles)?;
        if std::mem::replace(&mut drawn[mesh], true) {
            instances.charge(&place, bytes)?;
        } else {
            geometry.charge(&place, bytes)?;
        }
    }
    animations(json, nodes.len() as u64, targets, budget, &mut read)?;
    Ok(animated)
}

/// Adds a primitive to its mesh's cost, and gives the rows its reader visits.
fn primitive(json: &Json, p: &Json, cost: &mut Cost) -> u64 {
    let attributes = p.get("attributes");
    let row = |name| accessor(json, attributes.get(name));
    let [positions, sparse] = row("POSITION");
    let mut visited = sparse;
    for name in ["NORMAL", "COLOR_0", "TEXCOORD_0"] {
        visited += row(name)[1];
    }
    cost.influences += row("JOINTS_0")[1] + row("WEIGHTS_0")[1];
    let corners = if p.get("indices").absent() {
        positions
    } else {
        let [count, sparse] = accessor(json, p.get("indices"));
        visited += count + sparse;
        count
    };
    let triangles = match p.get("mode").index_or(4) {
        Ok(4) => corners / 3,
        _ => corners.saturating_sub(2),
    };
    let vertices = if attributes.get("NORMAL").absent() {
        triangles * 3
    } else {
        positions
    };
    cost.triangles += triangles;
    cost.vertices += vertices;
    let bytes = vertices * VERTEX as u64 + triangles * TRIANGLE + PART as u64 + BINDING;
    cost.bytes = cost.bytes.saturating_add(bytes);
    // The reader drops still vertices only after reading the target.
    let targets = rows(p.get("targets")).len() as u64;
    cost.targets = cost.targets.max(targets);
    let deltas = vertices.saturating_mul(targets);
    cost.bytes = cost
        .bytes
        .saturating_add(deltas.saturating_mul(exact_game_asset::morph::DELTA as u64));
    visited
}

fn animations(
    json: &Json,
    nodes: u64,
    targets: u64,
    budget: &Budget,
    read: &mut Meter,
) -> Result<(), Fault> {
    let mut bytes = Meter::new("animation_bytes", budget.animation_bytes);
    let named = |row: &Json| row.get("name").text().map_or(0, |n| n.len() as u64);
    for (a, animation) in rows(json.get("animations")).iter().enumerate() {
        let place = || format!("animations[{a}]");
        let markers = rows(animation.get("extras").get("exact").get("markers"));
        let markers: u64 = markers.iter().map(|m| CLIP + named(m)).sum();
        bytes.charge(
            &place,
            CLIP + nodes * TRACKS + targets * 8 + named(animation) + markers,
        )?;
        let samplers = rows(animation.get("samplers"));
        // The rows a sampler's input and output make their reader visit.
        let visited = |sampler: &Json| {
            let input = accessor(json, sampler.get("input"));
            let output = accessor(json, sampler.get("output"));
            [input[0], (input[0] + input[1] + output[0] + output[1])]
        };
        for (s, sampler) in samplers.iter().enumerate() {
            let place = || format!("animations[{a}].samplers[{s}]");
            let [keys, rows] = visited(sampler);
            // The reader holds a sampler's times, even if no channel names it.
            if keys * 4 > bytes.allows {
                return Err(over(&place(), bytes.field, keys * 4, bytes.allows));
            }
            read.charge(&place, rows * 4)?;
        }
        for (c, channel) in rows(animation.get("channels")).iter().enumerate() {
            let place = || format!("animations[{a}].channels[{c}]");
            let sampler = channel.get("sampler").index().ok();
            let Some(sampler) = sampler.and_then(|s| samplers.get(s)) else {
                continue;
            };
            let [keys, rows] = visited(sampler);
            bytes.charge(&place, keys * KEY)?;
            // Match the shared animation preflight for multi-weight samplers.
            if channel.get("target").get("path").text().ok() == Some("weights") {
                bytes.charge(&place, accessor(json, sampler.get("output"))[0] * KEY)?;
            }
            read.charge(&place, rows * 4)?;
        }
    }
    Ok(())
}

/// A picture whose header was read, and the side it will be kept at.
pub(crate) struct Planned {
    pub source: PictureSource,
    pub image: EmbeddedImage,
    pub size: [u32; 2],
    pub side: u32,
}

/// Reads the header of each picture a material names, and chooses the sides
/// they are kept at.
pub(crate) fn pictures<const KTX2: bool>(
    json: &Json,
    bin: &[u8],
    name: &str,
    budget: &Budget,
    encoding: Encoding,
) -> Result<Vec<Planned>, Fault> {
    let chain = |side| encoding.chain_bytes(side) as u64;
    let (path, whole) = (name, true);
    let file = gltf::File {
        json,
        bin,
        path,
        whole,
    };
    let (_, sources) = gltf::materials(file).map_err(|why| match why.is(gltf::OUTSIDE) {
        true => Fault::new(
            "A-model-picture",
            why.to_string(),
            "export one self-contained GLB with its images embedded",
        ),
        false => model_fault(why),
    })?;
    let smallest = sources.len() as u64 * chain(CLASSES[0]);
    if smallest > budget.picture_bytes {
        let allows = budget.picture_bytes;
        return Err(over("images", "picture_bytes", smallest, allows));
    }
    let shrink = budget.large_pictures == LargePictures::Shrink;
    let most = CLASSES
        .into_iter()
        .rev()
        .find(|n| *n <= budget.picture_side);
    let mut planned = Vec::with_capacity(sources.len());
    for source in sources {
        let image = source.embedded.expect("an image without a URI is embedded");
        let place = format!("images[{}]", image.index);
        let bytes = &bin[image.offset..image.offset + image.length];
        let located = |mut fault: Fault| {
            fault.message = format!("{place}: {}", fault.message);
            fault
        };
        let header = picture::header::<KTX2>(bytes, Seeds::default()).map_err(located)?;
        let class = picture::class(header.size);
        let side = match (class, most) {
            (Some(side), Some(most)) if side <= most => side,
            (_, Some(most)) if shrink => most,
            _ => {
                let longest = header.size[0].max(header.size[1]);
                let needs = if shrink {
                    CLASSES[0]
                } else {
                    class.unwrap_or(longest)
                };
                let allows = budget.picture_side.min(LARGE);
                let mut fault = over(&place, "picture_side", needs.into(), allows.into());
                if let Some(most) = most {
                    fault.fix = format!(
                        "export a picture of at most {most} pixels a side, or set `large_pictures` to `Shrink`"
                    );
                    if most < LARGE {
                        fault.fix += ", or raise `picture_side`, to 2048 at most";
                    }
                }
                return Err(fault);
            }
        };
        // The levels are made in one buffer and copied into the record.
        let decoding = picture::decoding::<KTX2>(bytes, &header, side).map_err(located)?;
        let decoding = decoding + 2 * Encoding::Rgba8.chain_bytes(side) as u64;
        if decoding > budget.decode_bytes {
            let allows = budget.decode_bytes;
            return Err(over(&place, "decode_bytes", decoding, allows));
        }
        planned.push(Planned {
            source,
            image,
            size: header.size,
            side,
        });
    }
    let mut total: u64 = planned.iter().map(|p| chain(p.side)).sum();
    for class in CLASSES[1..].iter().rev().filter(|_| shrink) {
        for p in planned.iter_mut().filter(|p| p.side == *class) {
            if total <= budget.picture_bytes {
                break;
            }
            total -= chain(p.side) - chain(p.side / 2);
            p.side /= 2;
        }
    }
    if total > budget.picture_bytes {
        let mut fault = over("images", "picture_bytes", total, budget.picture_bytes);
        fault.fix =
            "export smaller pictures, raise `picture_bytes`, or set `large_pictures` to `Shrink`"
                .into();
        return Err(fault);
    }
    Ok(planned)
}
