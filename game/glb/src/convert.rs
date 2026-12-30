//! One untrusted GLB to the records a game draws.

use crate::admit::{self, Planned};
use crate::budget::over;
use crate::gltf::{self, model_fault, PictureSource};
use crate::{gltf_accessor, gltf_json, picture, Budget, Fault};
use exact_game_asset::model_picture::{self, Encoding, Mips};
use exact_game_asset::{AssetBundle, AssetFamily, Refused};
use exact_game_clips::Clip;

/// A converted model: the records the bake makes of the same file.
#[derive(Clone, Debug)]
pub struct Converted {
    /// The name its handle is made from: `Model::named(&name)`.
    pub name: String,
    /// The model's record: `EXAR` version 1, 2 with a skin or animations, or 3 with morph targets.
    pub model: Vec<u8>,
    /// The pictures its materials name, each once.
    pub pictures: Vec<Picture>,
    /// The simulation's part of each animation: length, markers, root motion.
    pub clips: Vec<Clip>,
}

impl Converted {
    /// Every record by the digest that [`catalogue`](crate::catalogue()) names it
    /// by: what a server stores, and what a running renderer loads.
    pub fn records(self) -> Vec<(u64, Vec<u8>)> {
        let pictures = self.pictures.into_iter().map(|p| p.record);
        let records = std::iter::once(self.model).chain(pictures);
        records.map(|r| (crate::digest(&r), r)).collect()
    }

    /// The model as one file: its catalogue and records, which a server stores or
    /// sends whole and an app hands to a running world. [`clips`](Self::clips) is
    /// not in it. A running world takes only RGBA8 pictures this way, so a model
    /// that [`convert_encoded`] compressed is refused.
    pub fn bundle(self) -> Result<Vec<u8>, Refused> {
        let encoding = Encoding::Rgba8;
        for picture in &self.pictures {
            if Mips::read(&picture.record)?.encoding != encoding {
                return Err(Refused::UnsupportedEncoding);
            }
        }
        let catalogue = crate::catalogue(None, std::slice::from_ref(&self))?;
        AssetBundle {
            families: vec![AssetFamily {
                encoding,
                catalogue,
            }],
            records: self.records(),
        }
        .encode()
    }
}

/// A converted picture.
#[derive(Clone, Debug)]
pub struct Picture {
    pub source: PictureSource,
    /// The width and height in the file. The record states the side it is kept at.
    pub size: [u32; 2],
    pub record: Vec<u8>,
}

/// Converts one self-contained GLB, refusing it by the name of the field at
/// fault, or by the field of `budget` it would pass.
///
/// `name` is what looks name the model by, and `hz` is the game's tick rate,
/// which its animations are rounded to. A picture outside the file is refused.
///
/// ```
/// use exact_game_glb::{convert, Budget};
///
/// # let json = r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":36}],
/// #   "bufferViews":[{"buffer":0,"byteLength":36}],
/// #   "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],
/// #   "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
/// #   "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]}"#;
/// # let json = format!("{json:<width$}", width = json.len().next_multiple_of(4));
/// # let corners = [0f32, 0., 0., 1., 0., 0., 0., 1., 0.];
/// # let words = [0x46546C67, 2, 28 + json.len() as u32 + 36, json.len() as u32, 0x4E4F534A];
/// # let mut upload: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
/// # upload.extend(json.bytes());
/// # upload.extend([36, 0x004E4942u32].into_iter().flat_map(u32::to_le_bytes));
/// # upload.extend(corners.into_iter().flat_map(f32::to_le_bytes));
/// let budget = Budget { triangles: 1, ..Budget::default() };
/// let fox = convert(&upload, "uploads/fox.glb", 60, &budget).unwrap();
/// assert_eq!(fox.name, "uploads/fox.glb");
///
/// let none = Budget { triangles: 0, ..budget };
/// let refused = convert(&upload, "uploads/fox.glb", 60, &none).unwrap_err();
/// assert_eq!(
///     refused.message,
///     "nodes[0].mesh[0]: brings `triangles` to 1, and the budget allows 0"
/// );
/// ```
pub fn convert(bytes: &[u8], name: &str, hz: u32, budget: &Budget) -> Result<Converted, Fault> {
    converted::<false, false>(bytes, name, hz, budget, Encoding::Rgba8)
}

/// [`convert`], which also reads KTX2 pictures (`KHR_texture_basisu`): ETC1S, and
/// UASTC with or without Zstandard. They are decoded and kept as other pictures
/// are. A game that calls only [`convert`] does not link their reader.
///
/// ```
/// use exact_game_glb::{convert, convert_with_ktx2, Budget};
///
/// # let digits = std::fs::read_to_string("tests/files/etc1s.ktx2.hex").unwrap().replace('\n', "");
/// # let picture: Vec<u8> = (0..digits.len()).step_by(2)
/// #     .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap()).collect();
/// # let mut bin: Vec<u8> = [0f32, 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 1.]
/// #     .into_iter().flat_map(f32::to_le_bytes).collect();
/// # bin.extend(&picture);
/// # bin.resize(bin.len().next_multiple_of(4), 0);
/// # let json = format!(r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],
/// #   "extensionsUsed":["KHR_texture_basisu"],"extensionsRequired":["KHR_texture_basisu"],
/// #   "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":24}},
/// #     {{"buffer":0,"byteOffset":60,"byteLength":{}}}],
/// #   "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
/// #     {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}],
/// #   "images":[{{"bufferView":2,"mimeType":"image/ktx2"}}],
/// #   "textures":[{{"extensions":{{"KHR_texture_basisu":{{"source":0}}}}}}],
/// #   "materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
/// #   "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":0}}]}}],
/// #   "nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}]}}"#, bin.len(), picture.len());
/// # let json = format!("{json:<width$}", width = json.len().next_multiple_of(4));
/// # let whole = 28 + json.len() + bin.len();
/// # let words = [0x46546C67, 2, whole as u32, json.len() as u32, 0x4E4F534A];
/// # let mut upload: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
/// # upload.extend(json.bytes());
/// # upload.extend([bin.len() as u32, 0x004E4942].into_iter().flat_map(u32::to_le_bytes));
/// # upload.extend(&bin);
/// let budget = Budget::default();
/// let lamp = convert_with_ktx2(&upload, "uploads/lamp.glb", 60, &budget).unwrap();
/// assert_eq!(lamp.pictures[0].size, [64, 64]);
///
/// let refused = convert(&upload, "uploads/lamp.glb", 60, &budget).unwrap_err();
/// assert_eq!(
///     refused.message,
///     "images[0]: the picture is KTX2, which `convert` does not read"
/// );
/// ```
pub fn convert_with_ktx2(
    bytes: &[u8],
    name: &str,
    hz: u32,
    budget: &Budget,
) -> Result<Converted, Fault> {
    converted::<true, false>(bytes, name, hz, budget, Encoding::Rgba8)
}

/// Reads the same files as [`convert_with_ktx2`] and encodes every material
/// picture for the destination texture arrays. The retained mip chains count
/// against `picture_bytes`. Decoding still needs RGBA scratch space.
pub fn convert_encoded(
    bytes: &[u8],
    name: &str,
    hz: u32,
    budget: &Budget,
    encoding: Encoding,
) -> Result<Converted, Fault> {
    converted::<true, true>(bytes, name, hz, budget, encoding)
}

fn converted<const KTX2: bool, const ENCODE: bool>(
    bytes: &[u8],
    name: &str,
    hz: u32,
    budget: &Budget,
    encoding: Encoding,
) -> Result<Converted, Fault> {
    let (json, bin) =
        gltf_accessor::chunks(bytes, budget.document_bytes).map_err(|why| {
            match why.is(gltf_json::OVER) {
                true => {
                    let allows = budget.document_bytes as u64;
                    over("JSON", "document_bytes", allows + 1, allows)
                }
                false => model_fault(why),
            }
        })?;
    let animated = admit::model(&json, budget)?;
    let planned = admit::pictures::<KTX2>(&json, bin, name, budget, encoding)?;
    let baked = gltf::build(&json, bin, name, hz, animated)?;
    drop(json);
    let pictures = planned
        .into_iter()
        .map(|p| decoded::<KTX2, ENCODE>(bin, p, encoding));
    Ok(Converted {
        name: name.to_owned(),
        model: baked.record,
        pictures: pictures.collect::<Result<_, _>>()?,
        clips: baked.clips,
    })
}

fn decoded<const KTX2: bool, const ENCODE: bool>(
    bin: &[u8],
    planned: Planned,
    encoding: Encoding,
) -> Result<Picture, Fault> {
    let Planned {
        source,
        image,
        size,
        side,
    } = planned;
    let place = |mut fault: Fault| {
        fault.message = format!("images[{}]: {}", image.index, fault.message);
        fault
    };
    let bytes = &bin[image.offset..image.offset + image.length];
    let chain = picture::chain_at::<KTX2>(bytes, source.srgb, side).map_err(place)?;
    let record = if ENCODE {
        crate::compress::encode_chain(&chain, side, source.srgb, encoding).map_err(place)?
    } else {
        model_picture::write(side, source.srgb, &chain)
            .map_err(|_| place(picture::picture_fault("invalid mip chain".into())))?
    };
    Ok(Picture {
        source,
        size,
        record,
    })
}
