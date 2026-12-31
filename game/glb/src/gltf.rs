//! glTF model baking (LLP 1183.007 L6).

use crate::gltf_json::{Json, Located, Result, Within};
use crate::gltf_primitive::{Primitive, Vertex};
use crate::Fault;
use exact_game_asset::model::{self, Material, Node, Part, NONE};
use exact_game_core::data::fnv1a;
use std::borrow::Cow;
use std::collections::BTreeMap;

#[doc(hidden)]
pub use crate::gltf_motion::no;

/// A flattened model and the pictures its materials name.
pub struct BakedModel {
    pub record: Vec<u8>,
    pub pictures: Vec<PictureSource>,
    pub clips: Vec<exact_game_clips::Clip>,
}

/// The file supplying a picture, relative to the asset root. For an embedded
/// image this is the model itself. Colour and data uses have separate handles.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PictureSource {
    pub path: String,
    pub srgb: bool,
    pub embedded: Option<EmbeddedImage>,
}

/// A checked range in the model's binary buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EmbeddedImage {
    pub index: usize,
    pub offset: usize,
    pub length: usize,
}

impl PictureSource {
    pub fn name(&self) -> String {
        let usage = if self.srgb { "colour" } else { "data" };
        match self.embedded {
            Some(image) => format!("{}#images[{}]#{usage}", self.path, image.index),
            None => format!("{}#{usage}", self.path),
        }
    }
}

#[doc(hidden)]
pub fn references<'a>(bytes: &'a [u8], path: &str) -> Located<(Vec<PictureSource>, Cow<'a, [u8]>)> {
    let (json, bin) = crate::gltf_document::read(bytes)?;
    let file = File {
        json: &json,
        bin: &bin,
        path,
        whole: false,
    };
    Ok((materials(file)?.1, bin))
}

/// Reads binary glTF, refusing unsupported or malformed input before output
/// allocation. Picture paths are relative to the assets directory.
///
/// ```
/// use exact_game_asset::model::ModelRecord;
/// use exact_game_glb::gltf;
///
/// let export = r#"{"asset":{"version":"2.0"},
///   "buffers":[{"byteLength":36,
///     "uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA"}],
///   "bufferViews":[{"buffer":0,"byteLength":36}],
///   "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],
///   "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
///   "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]}"#;
/// let baked = gltf::bake(export.as_bytes(), "triangle.gltf").unwrap();
/// let model = ModelRecord::read(&baked.record).unwrap();
/// let [vertices, indices, ..] = model.counts();
/// assert_eq!([vertices, indices], [3, 3]);
///
/// let damaged = export.replace("POSITION", "PLACE");
/// let fault = gltf::bake(damaged.as_bytes(), "triangle.gltf").err().unwrap();
/// assert_eq!(
///     fault.message,
///     "meshes[0].primitives[0].attributes.POSITION: missing; expected an index"
/// );
/// ```
pub fn bake(bytes: &[u8], path: &str) -> std::result::Result<BakedModel, Fault> {
    bake_at(bytes, path, 60)
}

/// Bakes a model at the game's tick rate. Animation keys round to the nearest
/// tick (ties upward); collisions refuse. Length rounds up, to at least one tick.
pub fn bake_at(bytes: &[u8], path: &str, hz: u32) -> std::result::Result<BakedModel, Fault> {
    let (json, bin) = crate::gltf_document::read(bytes).map_err(model_fault)?;
    let animated = animated(&json)?;
    build(&json, &bin, path, hz, animated)
}

/// Refuses another version of glTF and required extensions, and says whether
/// the model has skins or animations.
pub(crate) fn animated(json: &Json) -> std::result::Result<bool, Fault> {
    if json
        .get("asset")
        .get("version")
        .text()
        .within("asset.version")
        .map_err(model_fault)?
        != "2.0"
    {
        return Err(model_fault("expected glTF 2.0"));
    }
    let required = json.get("extensionsRequired").optional_list();
    for extension in required.within("extensionsRequired").map_err(model_fault)? {
        if extension.text().ok() != Some(BASISU) {
            return Err(model_fault("required extensions are unsupported"));
        }
    }
    Ok(!json
        .get("skins")
        .optional_list()
        .within("skins")
        .map_err(model_fault)?
        .is_empty()
        || !json
            .get("animations")
            .optional_list()
            .within("animations")
            .map_err(model_fault)?
            .is_empty()
        || nodes(json, true).is_ok_and(|(_, _, sources)| crate::gltf_morph::any(json, sources)))
}

pub(crate) fn build(
    json: &Json,
    bin: &[u8],
    path: &str,
    hz: u32,
    animated: bool,
) -> std::result::Result<BakedModel, Fault> {
    if animated {
        crate::gltf_motion::build(json, bin, path, hz)
    } else {
        geometry(json, bin, path, false)
            .map(|v| v.0)
            .map_err(model_fault)
    }
}

#[doc(hidden)]
pub fn model_fault(why: impl std::fmt::Display) -> Fault {
    Fault::new(
        "A-model",
        why.to_string(),
        "export glTF triangles with embedded geometry, then embed PNG, JPEG or KTX2 images or use relative PNG files",
    )
}

/// Each mesh's primitives, in the file's order.
pub(crate) type Meshes<'a> = Vec<Vec<Primitive<'a>>>;

pub(crate) fn geometry<'a>(
    json: &Json,
    bin: &'a [u8],
    path: &str,
    animated: bool,
) -> Located<(BakedModel, Vec<u32>, Meshes<'a>)> {
    let (materials, pictures) = materials(File {
        json,
        bin,
        path,
        whole: false,
    })?;
    let mut meshes = Vec::new();
    for (m, mesh) in json
        .get("meshes")
        .list()
        .within("meshes")?
        .iter()
        .enumerate()
    {
        let mut primitives = Vec::new();
        let rows = mesh.get("primitives").list();
        for (i, p) in rows
            .within(format_args!("meshes[{m}].primitives"))?
            .iter()
            .enumerate()
        {
            let primitive = Primitive::read(json, bin, p, &materials, animated)
                .within(format_args!("meshes[{m}].primitives[{i}]"))?;
            primitives.push(primitive);
        }
        meshes.push(primitives);
    }
    let (nodes, worlds, sources) = nodes(json, animated)?;
    let limit = "flattened model exceeds 128 MiB or has no geometry";
    let fixed = materials.len() * 144 + nodes.len() * 80 + pictures.len() * 8 + 40;
    let mut bound = fixed as u64;
    for (n, source) in nodes.iter().zip(&sources) {
        if n.mesh == NONE {
            continue;
        }
        let mesh = (meshes.get(n.mesh as usize)).ok_or("node names a missing mesh");
        for p in mesh.within(format_args!("nodes[{source}].mesh"))? {
            bound += p.vertices() as u64 * 36 + p.triangles() as u64 * 12;
            // Refusing here keeps the sum and the loop short however often a mesh is named.
            if bound > model::MAX_BYTES as u64 {
                return Err(limit.into());
            }
        }
    }
    if bound == fixed as u64 {
        return Err(limit.into());
    }
    let mut geometry: Vec<(Vec<u8>, Vec<u32>)> = (0..materials.len())
        .map(|_| (Vec::new(), Vec::new()))
        .collect();
    let mut group_material: Vec<usize> = (0..materials.len()).collect();
    let mut group_node = vec![NONE; materials.len()];
    for (node_index, (node, world)) in nodes.iter().zip(worlds).enumerate() {
        if node.mesh == NONE {
            continue;
        }
        let world = if animated { IDENTITY } else { world };
        let source = sources[node_index];
        let (inverse, determinant) = inverse(world).within(format_args!("nodes[{source}]"))?;
        for (primitive, p) in meshes[node.mesh as usize].iter().enumerate() {
            let group = if animated {
                geometry.push((Vec::new(), Vec::new()));
                group_material.push(p.material);
                group_node.push(node_index as u32);
                geometry.len() - 1
            } else {
                p.material
            };
            let (vertices, indices) = &mut geometry[group];
            let base = (vertices.len() / 36) as u32;
            let place = format_args!("meshes[{}].primitives[{primitive}]", node.mesh);
            for i in 0..p.vertices() {
                let Vertex {
                    position,
                    normal: n,
                    colour,
                    uv,
                } = p.vertex(i).within(place)?;
                let at = transform(world, position, 1.0);
                if !at.iter().all(|v| v.is_finite()) {
                    return Err("vertex past a finite position").within(format_args!(
                        "{place}.attributes.POSITION in nodes[{source}]"
                    ));
                }
                let normal = [0, 1, 2].map(|j| {
                    inverse[j * 4] * n[0] + inverse[j * 4 + 1] * n[1] + inverse[j * 4 + 2] * n[2]
                });
                let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
                if !length.is_finite() || length == 0.0 {
                    return Err("normal without a direction")
                        .within(format_args!("{place}.attributes.NORMAL in nodes[{source}]"));
                }
                for v in at.into_iter().chain(normal.map(|v| v / length)) {
                    vertices.extend(v.to_le_bytes());
                }
                for c in colour {
                    vertices.push((c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
                for v in &uv[..2] {
                    vertices.extend(v.to_le_bytes());
                }
            }
            let order = if determinant < 0.0 {
                [0, 2, 1]
            } else {
                [0, 1, 2]
            };
            for t in 0..p.triangles() {
                indices.extend(order.map(|corner| base + p.index(t, corner)));
            }
        }
    }
    let (mut vertices, mut indices, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    let mut binding_nodes = Vec::new();
    for (group, (v, ix)) in geometry.into_iter().enumerate() {
        if v.is_empty() {
            continue;
        }
        let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
        for row in v.as_chunks::<36>().0 {
            for j in 0..3 {
                let f = f32::from_le_bytes(row[j * 4..j * 4 + 4].try_into().expect("vertex"));
                bounds[0][j] = bounds[0][j].min(f);
                bounds[1][j] = bounds[1][j].max(f);
            }
        }
        parts.push(Part {
            vertices: [(vertices.len() / 36) as u32, (v.len() / 36) as u32],
            indices: [indices.len() as u32, ix.len() as u32],
            material: group_material[group] as u32,
            bounds,
        });
        binding_nodes.push(group_node[group]);
        vertices.extend(v);
        indices.extend(ix);
    }
    let handles: Vec<u64> = pictures
        .iter()
        .map(|p| fnv1a(p.name().as_bytes()))
        .collect();
    let record = model::write(&vertices, &indices, &parts, &materials, &nodes, &handles)
        .map_err(|_| "flattened record violates its limits")?;
    Ok((
        BakedModel {
            record,
            pictures,
            clips: Vec::new(),
        },
        binding_nodes,
        meshes,
    ))
}

/// The pictures materials name, each once, in the order they are first named.
#[derive(Default)]
struct Pictures {
    rows: Vec<PictureSource>,
    at: BTreeMap<PictureSource, u32>,
}

impl Pictures {
    fn index(&mut self, source: PictureSource) -> u32 {
        let next = self.rows.len() as u32;
        *self.at.entry(source).or_insert_with_key(|source| {
            self.rows.push(source.clone());
            next
        })
    }
}

/// A file whose materials are read.
#[derive(Clone, Copy)]
pub(crate) struct File<'a> {
    pub json: &'a Json,
    pub bin: &'a [u8],
    pub path: &'a str,
    /// Refuse a picture outside the file, with [`OUTSIDE`].
    pub whole: bool,
}

pub(crate) const OUTSIDE: &str = "the picture is outside the file";

/// The extension that names a texture's KTX2 picture.
const BASISU: &str = "KHR_texture_basisu";

pub(crate) fn materials(file: File) -> Located<(Vec<Material>, Vec<PictureSource>)> {
    let json = file.json;
    let (mut out, mut pictures) = (Vec::new(), Pictures::default());
    let rows = json.get("materials").optional_list().within("materials")?;
    if rows.len() >= 65535 {
        return Err("too many materials".into());
    }
    // An omitted primitive material uses the glTF default, after named ones.
    let meshes = json.get("meshes").list().within("meshes")?;
    let default_needed = meshes.iter().any(|m| {
        m.get("primitives")
            .optional_list()
            .is_ok_and(|ps| ps.iter().any(|p| p.get("material").absent()))
    });
    for (i, m) in rows
        .iter()
        .chain(default_needed.then_some(&Json::Null))
        .enumerate()
    {
        let material = material(file, m, &mut pictures);
        out.push(material.within(format_args!("materials[{i}]"))?);
    }
    Ok((out, pictures.rows))
}

fn material(file: File, m: &Json, pictures: &mut Pictures) -> Located<Material> {
    const PBR: &str = "pbrMetallicRoughness";
    let pbr = m.get(PBR);
    let mode = match m.get("alphaMode") {
        Json::Null => Ok(0),
        a => a.text().and_then(|a| match a {
            "OPAQUE" => Ok(0),
            "MASK" => Ok(1),
            "BLEND" => Ok(2),
            _ => Err("invalid alpha mode"),
        }),
    };
    let sided = m.get("doubleSided").flag().within("doubleSided")?;
    let factor = |name| {
        let value = pbr.get(name).float_or(1.0);
        value.within(format_args!("{PBR}.{name}"))
    };
    let of = |texture, name| {
        let value = m.get(texture).get(name).float_or(1.0);
        value.within(format_args!("{texture}.{name}"))
    };
    let base = pbr.get("baseColorFactor").floats([1.0; 4]);
    let emissive = m.get("emissiveFactor").floats([0.0; 3]);
    let mut material = Material {
        base: base.within(format_args!("{PBR}.baseColorFactor"))?,
        emissive: emissive.within("emissiveFactor")?,
        metallic: factor("metallicFactor")?,
        roughness: factor("roughnessFactor")?,
        cutoff: m.get("alphaCutoff").float_or(0.5).within("alphaCutoff")?,
        flags: mode.within("alphaMode")? | (u32::from(sided) << 2),
        normal_scale: of("normalTexture", "scale")?,
        occlusion_strength: of("occlusionTexture", "strength")?,
        pictures: [[NONE, 0]; 5],
    };
    for (slot, (owner, name)) in [
        (pbr, "pbrMetallicRoughness.baseColorTexture"),
        (m, "normalTexture"),
        (pbr, "pbrMetallicRoughness.metallicRoughnessTexture"),
        (m, "emissiveTexture"),
        (m, "occlusionTexture"),
    ]
    .into_iter()
    .enumerate()
    {
        let info = owner.get(name.rsplit('.').next().unwrap_or(name));
        if !info.absent() {
            let srgb = slot == 0 || slot == 3;
            material.pictures[slot] = texture(file, info, srgb, pictures).within(name)?;
        }
    }
    Ok(material)
}

/// The picture a texture names, as its place in `pictures` and its addressing.
fn texture(file: File, info: &Json, srgb: bool, pictures: &mut Pictures) -> Located<[u32; 2]> {
    let json = file.json;
    if info.get("texCoord").index_or(0).within("texCoord")? != 0 {
        return Err("only TEXCOORD_0 is supported; export that coordinate set").within("texCoord");
    }
    let index = info.get("index").index().within("index")?;
    let place = format!("textures[{index}]");
    let texture = json.get("textures").at(index).within(&place)?;
    // A texture may name a PNG or JPEG beside its KTX2. That one has lost less.
    let (mut source, mut field) = (texture.get("source"), "source");
    if source.absent() {
        let basisu = texture.get("extensions").get(BASISU);
        if !basisu.absent() {
            (source, field) = (basisu.get("source"), "extensions.KHR_texture_basisu.source");
        }
    }
    let source = source.index().within(format_args!("{place}.{field}"))?;
    let name = picture_source(file, source, srgb).within(format_args!("images[{source}]"))?;
    let index = pictures.index(name);
    let (sampler, place) = match texture.get("sampler") {
        Json::Null => (&Json::Null, place),
        sampler => {
            let i = sampler.index().within(format_args!("{place}.sampler"))?;
            let place = format!("samplers[{i}]");
            (json.get("samplers").at(i).within(&place)?, place)
        }
    };
    let wrap = |name| -> Located<u32> {
        let mode = sampler.get(name).index_or(10497);
        mode.and_then(|mode| match mode {
            33071 => Ok(0),
            10497 => Ok(1),
            33648 => Ok(2),
            _ => Err("invalid sampler addressing"),
        })
        .within(format_args!("{place}.{name}"))
    };
    let filter = |name, default| {
        let filter = sampler.get(name).index_or(default);
        filter.within(format_args!("{place}.{name}"))
    };
    if filter("magFilter", 9729)? != 9729 || filter("minFilter", 9987)? != 9987 {
        return Err(
            "export sampler magFilter LINEAR (9729) and minFilter LINEAR_MIPMAP_LINEAR (9987)",
        )
        .within(place);
    }
    Ok([index, wrap("wrapS")? | (wrap("wrapT")? << 2)])
}

fn picture_source(file: File, index: usize, srgb: bool) -> Located<PictureSource> {
    let File {
        json, bin, path, ..
    } = file;
    let image = json.get("images").at(index)?;
    let uri = image.get("uri");
    let view = image.get("bufferView");
    if file.whole && !uri.absent() {
        return Err(OUTSIDE).within("uri");
    }
    if !uri.absent() || view.absent() {
        let uri = uri.text().within("uri")?;
        if !view.absent() {
            return Err("an image cannot have both uri and bufferView".into());
        }
        return Ok(PictureSource {
            path: picture_path(path, uri).within("uri")?,
            srgb,
            embedded: None,
        });
    }
    let at = view.index().within("bufferView")?;
    let place = format_args!("bufferViews[{at}]");
    let view = json.get("bufferViews").at(at).within(place)?;
    if !view.get("byteStride").absent() || !view.get("target").absent() {
        return Err("export the image in a buffer view without byteStride or target").within(place);
    }
    let (range, _) = crate::gltf_accessor::view(view, bin).within(place)?;
    let signature: &[u8] = match image.get("mimeType").text() {
        Ok("image/png") => &crate::png::SIGNATURE,
        Ok("image/jpeg") => &crate::picture::JPEG_SIGNATURE,
        Ok("image/ktx2") => &crate::ktx2::SIGNATURE,
        _ => {
            return Err(
                "set the embedded image mimeType to image/png, image/jpeg or image/ktx2".into(),
            )
        }
    };
    if !bin[range.clone()].starts_with(signature) {
        return Err("embedded image bytes do not match mimeType".into());
    }
    Ok(PictureSource {
        path: path.to_owned(),
        srgb,
        embedded: Some(EmbeddedImage {
            index,
            offset: range.start,
            length: range.len(),
        }),
    })
}

fn picture_path(path: &str, uri: &str) -> Result<String> {
    let mut decoded = Vec::new();
    let mut bytes = uri.as_bytes().iter().copied();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut digit = || {
                let digit = bytes.next().ok_or("truncated URI escape")?;
                char::from(digit).to_digit(16).ok_or("invalid URI escape")
            };
            decoded.push((digit()? << 4 | digit()?) as u8);
        } else {
            decoded.push(b);
        }
    }
    let uri = std::str::from_utf8(&decoded).map_err(|_| "invalid picture URI")?;
    if uri.starts_with('/') || uri.contains([':', '\\', '?', '#', '\0']) {
        return Err("picture URI must be a relative PNG path");
    }
    let mut parts: Vec<&str> = path
        .rsplit_once('/')
        .map_or("", |p| p.0)
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for p in uri.split('/') {
        match p {
            "" | "." => (),
            ".." => {
                parts.pop().ok_or("picture URI escapes assets")?;
            }
            p => parts.push(p),
        }
    }
    let path = parts.join("/");
    if !path.to_ascii_lowercase().ends_with(".png") {
        return Err("picture is not a PNG; export a PNG beside the model");
    }
    Ok(path)
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub(crate) type Hierarchy = (Vec<Node>, Vec<[f32; 16]>, Vec<usize>);

pub(crate) fn nodes(json: &Json, animated: bool) -> Located<Hierarchy> {
    let source = json.get("nodes").list().within("nodes")?;
    if source.len() > 65535 {
        return Err("too many nodes".into());
    }
    let scene = json.get("scene").index_or(0).within("scene")?;
    let place = format!("scenes[{scene}]");
    let roots = json.get("scenes").at(scene).within(&place)?.get("nodes");
    let roots = roots.list().within(format_args!("{place}.nodes"))?;
    let edges = "node edges exceed a tree";
    if roots.len() > source.len() {
        return Err(edges.into());
    }
    let mut stack = Vec::new();
    for n in roots.iter().rev() {
        let n = n.index().within(format_args!("{place}.nodes"))?;
        stack.push((n, NONE, IDENTITY));
    }
    let (mut out, mut worlds, mut seen) = (Vec::new(), Vec::new(), vec![false; source.len()]);
    let mut sources = Vec::new();
    while let Some((i, parent, world)) = stack.pop() {
        let place = format_args!("nodes[{i}]");
        let n = (source.get(i))
            .ok_or("node index past nodes")
            .within(place)?;
        if seen[i] {
            return Err("node has a cycle or more than one parent").within(place);
        }
        seen[i] = true;
        if !animated && !(n.get("skin").absent() && n.get("weights").absent()) {
            return Err("rigid nodes cannot name a skin or morph weights").within(place);
        }
        let matrix = matrix(n).within(place)?;
        let world = multiply(world, matrix);
        let name = if n.get("name").absent() {
            0
        } else {
            fnv1a(
                n.get("name")
                    .text()
                    .within(format_args!("{place}.name"))?
                    .as_bytes(),
            )
        };
        let mesh = n.get("mesh").index_or(NONE as usize);
        let mesh = mesh.within(format_args!("{place}.mesh"))? as u32;
        let index = out.len() as u32;
        out.push(Node {
            name,
            parent,
            mesh,
            matrix,
        });
        worlds.push(world);
        sources.push(i);
        let children = n.get("children").optional_list();
        let children = children.within(format_args!("{place}.children"))?;
        // A tree's waiting nodes are distinct, so a list that repeats one is
        // refused before it is held.
        if stack.len() + children.len() > source.len() {
            return Err(edges.into());
        }
        for child in children.iter().rev() {
            let child = child.index().within(format_args!("{place}.children"))?;
            stack.push((child, index, world));
        }
    }
    Ok((out, worlds, sources))
}

fn matrix(n: &Json) -> Located<[f32; 16]> {
    if !n.get("matrix").absent() {
        if ["translation", "rotation", "scale"]
            .iter()
            .any(|k| !n.get(k).absent())
        {
            return Err("node mixes matrix and TRS".into());
        }
        let m = n.get("matrix").floats(IDENTITY).within("matrix")?;
        if [m[3], m[7], m[11], m[15]] != [0.0, 0.0, 0.0, 1.0] {
            return Err("node matrix is not affine".into());
        }
        return Ok(m.map(canonical));
    }
    let t = (n.get("translation").floats([0.0; 3])).within("translation")?;
    let s = n.get("scale").floats([1.0; 3]).within("scale")?;
    let rotation = n.get("rotation").floats([0.0, 0.0, 0.0, 1.0]);
    let [x, y, z, w] = rotation.within("rotation")?;
    let length = x * x + y * y + z * z + w * w;
    if !(0.998..=1.0021).contains(&length) {
        return Err("node quaternion is not unit length").within("rotation");
    }
    let mut m = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        0.0,
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        0.0,
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ];
    for j in 0..3 {
        for i in 0..3 {
            m[j * 4 + i] *= s[j];
        }
    }
    Ok(m.map(canonical))
}

fn canonical(v: f32) -> f32 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

fn multiply(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

fn transform(m: [f32; 16], v: [f32; 4], w: f32) -> [f32; 3] {
    std::array::from_fn(|i| m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i] * w)
}

fn inverse(m: [f32; 16]) -> Result<([f32; 16], f32)> {
    let [a, b, c, d, e, f, g, h, i] = [m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]];
    let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if !determinant.is_finite() || determinant == 0.0 {
        return Err("singular node transform");
    }
    let mut out = IDENTITY;
    for (at, v) in [0, 4, 8, 1, 5, 9, 2, 6, 10].into_iter().zip([
        e * i - f * h,
        c * h - b * i,
        b * f - c * e,
        f * g - d * i,
        a * i - c * g,
        c * d - a * f,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ]) {
        out[at] = v / determinant;
    }
    Ok((out, determinant))
}
