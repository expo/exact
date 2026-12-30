//! A model's morph targets: names, default weights and the vertices each moves.

use crate::gltf::{model_fault, Meshes};
use crate::gltf_accessor::Accessor;
use crate::gltf_json::{Json, Why};
use crate::gltf_motion::no;
use crate::gltf_primitive::Primitive;
use crate::Fault;
use exact_game_asset::animation::RigNode;
use exact_game_asset::model::{ModelRecord, MAX_BYTES};
use exact_game_asset::morph::{Delta, Weight, DELTA, WEIGHTS};

type Result<T> = std::result::Result<T, Fault>;

/// A target that moves a vertex by less than this share of its part's size
/// leaves the vertex alone.
const STILL: f32 = 1e-6;

/// One target of one node's mesh.
pub(crate) struct Row {
    pub node: u32,
    pub name: String,
    pub default: f32,
}

pub(crate) struct Morphs {
    pub rows: Vec<Row>,
    pub vertices: Vec<Vec<Delta>>,
    /// The record so far: the model without targets, and the deltas.
    pub bytes: usize,
}

impl Morphs {
    pub fn weights(&self) -> Vec<Weight<'_>> {
        self.rows
            .iter()
            .map(|r| Weight {
                node: r.node,
                name: &r.name,
                default: r.default,
            })
            .collect()
    }
}

fn morph(at: &str, why: impl Into<Why>) -> Fault {
    no("A-model-morph", at, why)
}

/// Whether a mesh that one of these nodes draws has targets. The geometry
/// refuses what is malformed.
pub(crate) fn any(json: &Json, nodes: impl IntoIterator<Item = usize>) -> bool {
    // A scene can draw one large mesh thousands of times before admission.
    let mut seen = std::collections::BTreeSet::new();
    let mesh = |node| json.get("nodes").at(node)?.get("mesh").index();
    nodes
        .into_iter()
        .filter_map(|node| mesh(node).ok())
        .filter(|&index| seen.insert(index))
        .filter_map(|index| json.get("meshes").at(index).ok())
        .filter_map(|mesh| mesh.get("primitives").list().ok())
        .flatten()
        .any(|p| !p.get("targets").absent())
}

/// Reads the targets of every mesh a node of the rig draws. The geometry's
/// parts are the nodes' primitives, in node order. `bytes` is the size of the
/// model without targets.
pub(crate) fn read(
    json: &Json,
    bin: &[u8],
    rig: &[RigNode<'_>],
    (model, shapes): (ModelRecord<'_>, &Meshes<'_>),
    bytes: usize,
) -> Result<Morphs> {
    let nodes = json.get("nodes").list().map_err(model_fault)?;
    let meshes = json.get("meshes").list().map_err(model_fault)?;
    let any = any(json, rig.iter().map(|n| n.source as usize));
    let mut out = Morphs {
        rows: Vec::new(),
        vertices: Vec::new(),
        bytes,
    };
    let mut part = 0;
    for (index, node) in rig.iter().enumerate() {
        let source = &nodes[node.source as usize];
        if source.get("mesh").absent() {
            continue;
        }
        let mesh_index = source.get("mesh").index().map_err(model_fault)?;
        let mesh = &meshes[mesh_index];
        let at = format!("meshes[{mesh_index}]");
        let first = out.rows.len();
        let mut targets = None;
        for (p, primitive) in mesh
            .get("primitives")
            .list()
            .map_err(model_fault)?
            .iter()
            .enumerate()
        {
            let at = format!("{at}.primitives[{p}]");
            let list = primitive
                .get("targets")
                .optional_list()
                .map_err(|why| morph(&at, why))?;
            if list.is_empty() && !primitive.get("targets").absent() {
                return Err(morph(&format!("{at}.targets"), "names no target"));
            }
            if *targets.get_or_insert(list.len()) != list.len() {
                return Err(morph(&at, "a mesh's primitives need the same targets"));
            }
            if first + list.len() > WEIGHTS {
                return Err(no(
                    "A-model-morph-limit",
                    &at,
                    "the model exceeds 1,024 morph targets over its nodes; remove targets the game does not name",
                ));
            }
            let record = model
                .part(part)
                .ok_or_else(|| model_fault("missing part"))?;
            part += 1;
            let base = out.vertices.len();
            if any {
                out.vertices
                    .resize_with(base + record.vertices[1] as usize, Vec::new);
            }
            let size = (0..3)
                .map(|i| record.bounds[1][i] - record.bounds[0][i])
                .fold(0.0, f32::max);
            for (t, target) in list.iter().enumerate() {
                deltas(
                    json,
                    bin,
                    target,
                    (&format!("{at}.targets[{t}]"), (first + t) as u16),
                    (&shapes[mesh_index][p], size * STILL),
                    (&mut out.vertices[base..], &mut out.bytes),
                )?;
            }
        }
        let count = targets.unwrap_or(0);
        out.rows.extend(rows(mesh, source, index, count, &at)?);
    }
    Ok(out)
}

/// A node's weights: the node's own defaults, else its mesh's, else zero.
fn rows(mesh: &Json, node: &Json, index: usize, count: usize, at: &str) -> Result<Vec<Row>> {
    let names = mesh.get("extras").get("targetNames");
    let names = if count == 0 || names.absent() {
        None
    } else {
        let list = names.list().map_err(|why| morph(at, why))?;
        if list.len() != count {
            return Err(morph(
                at,
                "extras.targetNames needs one name for each of the mesh's targets",
            ));
        }
        Some(list)
    };
    let defaults = [node, mesh]
        .into_iter()
        .map(|v| v.get("weights"))
        .find(|w| !w.absent());
    let defaults = match defaults {
        Some(w) => w.list().map_err(|why| morph(at, why))?,
        None => &[],
    };
    if !defaults.is_empty() && defaults.len() != count {
        return Err(morph(
            at,
            "default weights need one value for each of the mesh's targets",
        ));
    }
    let mut out = Vec::<Row>::with_capacity(count);
    for t in 0..count {
        let name = match names {
            Some(names) => names[t].text().map_err(|why| morph(at, why))?.to_string(),
            None => t.to_string(),
        };
        if out.iter().any(|r| r.name == name) {
            return Err(morph(
                at,
                format!("two targets are named \"{name}\"; give each its own name"),
            ));
        }
        let default = match defaults.get(t) {
            Some(w) => w.float().map_err(|why| morph(at, why))?,
            None => 0.0,
        };
        out.push(Row {
            node: index as u32,
            name,
            default,
        });
    }
    Ok(out)
}

/// Adds one target to the vertices it moves, and its size to `bytes`.
fn deltas(
    json: &Json,
    bin: &[u8],
    target: &Json,
    (at, weight): (&str, u16),
    (shape, still): (&Primitive<'_>, f32),
    (vertices, bytes): (&mut [Vec<Delta>], &mut usize),
) -> Result<()> {
    let Json::Object(attributes) = target else {
        return Err(morph(at, "expected an object"));
    };
    let read = |name: &str| -> Result<Option<Accessor<'_>>> {
        if target.get(name).absent() {
            return Ok(None);
        }
        let a = (target.get(name).index().map_err(Into::into))
            .and_then(|i| Accessor::read(json, bin, i))
            .map_err(|why| morph(at, format!("{name}: {why}")))?;
        if a.kind != 5126 || a.components != 3 || a.count != shape.rows() {
            return Err(morph(
                at,
                format!("{name} must be a float VEC3 for each vertex of its primitive"),
            ));
        }
        Ok(Some(a))
    };
    let (positions, normals) = (read("POSITION")?, read("NORMAL")?);
    let unread = attributes
        .iter()
        .find(|(name, _)| !["POSITION", "NORMAL", "TANGENT"].contains(&name.as_str()));
    if let Some((name, _)) = unread {
        return Err(morph(
            at,
            format!("a target moves POSITION and NORMAL, not {name}"),
        ));
    }
    for (v, deltas) in vertices.iter_mut().enumerate() {
        let row = shape.source(v);
        let place = |why: Why| morph(at, format!("vertices[{row}]: {why}"));
        let [x, y, z, _] = positions
            .map_or(Ok([0.0; 4]), |a| a.vector(row))
            .map_err(|why| place(why.into()))?;
        let position = [x, y, z];
        let halved = (shape.turn(v, positions, normals).map_err(place)?).map(|n| n / 2.0);
        if halved.iter().any(|n| n.abs() > 1.0) {
            return Err(place(
                "NORMAL is not the change between two unit normals".into(),
            ));
        }
        let normal = halved.map(|n| (n * 32767.0).round() as i16);
        if normal == [0; 3] && position.iter().all(|p| p.abs() <= still) {
            continue;
        }
        // Targets may share an accessor, so the file's size does not bound them.
        *bytes += DELTA;
        if *bytes > MAX_BYTES {
            return Err(no(
                "A-model-morph-limit",
                at,
                "the model's morph targets exceed the 128 MiB model limit; split the model or remove targets",
            ));
        }
        deltas.push(Delta {
            position,
            normal,
            weight,
        });
    }
    Ok(())
}
