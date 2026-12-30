//! One untrusted GLB to the records a game draws.

use crate::admit::{self, Planned};
use crate::budget::over;
use crate::gltf::{self, model_fault, PictureSource};
use crate::{gltf_accessor, gltf_json, picture, Budget, Fault};
use exact_game_asset::model_picture;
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
    let planned = admit::pictures(&json, bin, name, budget)?;
    let baked = gltf::build(&json, bin, name, hz, animated)?;
    drop(json);
    let pictures = planned.into_iter().map(|p| decoded(bin, p));
    Ok(Converted {
        name: name.to_owned(),
        model: baked.record,
        pictures: pictures.collect::<Result<_, _>>()?,
        clips: baked.clips,
    })
}

fn decoded(bin: &[u8], planned: Planned) -> Result<Picture, Fault> {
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
    let chain = picture::chain_at(bytes, source.srgb, side).map_err(place)?;
    let record = model_picture::write(side, source.srgb, &chain)
        .map_err(|_| place(picture::picture_fault("invalid mip chain".into())))?;
    Ok(Picture {
        source,
        size,
        record,
    })
}
