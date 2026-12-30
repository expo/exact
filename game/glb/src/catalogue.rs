//! Places for a model and its pictures, which the bake and the converter share.

use crate::Converted;
use exact_game_asset::animation::AnimatedModel;
use exact_game_asset::catalogue::{self, Cells, Entry, Place};
use exact_game_asset::model_picture::{Encoding, Mips, CLASSES};
use exact_game_asset::morph::{motion, MorphModel};
use exact_game_asset::{Catalogue, Kind, Refused, Sampling, START};
use exact_game_core::data::{fnv1a, Hasher};
use std::collections::BTreeMap;

/// The group a baked model's pictures are in. They arrive with their model.
const PICTURES: u64 = fnv1a(b"model-pictures");
/// A picture layer's side in a catalogue that places no other pictures.
const LAYER: u32 = 1024;

/// A record's digest, which the catalogue names it by.
pub fn digest(record: &[u8]) -> u64 {
    let mut h = Hasher::new();
    h.bytes(record);
    h.finish()
}

fn unplaced(handle: u64, group: u64, kind: Kind, digest: u64, record: &[u8]) -> Entry {
    Entry {
        handle,
        digest,
        group,
        bytes: record.len() as u32,
        kind,
        place: Place::Unplaced,
        sampling: Sampling::Nearest,
        border: 0,
        layer: 0,
        origin: [0, 0],
        size: [0, 0],
        cells: Cells::Grid([0, 0]),
        keepers: 0,
    }
}

/// The row of a model's record.
pub fn model_entry(handle: u64, group: u64, digest: u64, record: &[u8]) -> Result<Entry, Refused> {
    let [vertices, indices, parts, materials, ..] =
        AnimatedModel::read(motion(record)?)?.geometry.counts();
    Ok(Entry {
        origin: MorphModel::read(record).map_or([0; 2], |m| [m.weight_count(), m.words()]),
        size: [vertices, indices],
        cells: Cells::Grid([parts, materials]),
        ..unplaced(handle, group, Kind::Model, digest, record)
    })
}

/// The row of a model picture's record, on layer 0 of its [pool](layer_pool).
pub fn picture_entry(
    handle: u64,
    group: u64,
    digest: u64,
    record: &[u8],
) -> Result<Entry, Refused> {
    let mips = Mips::read(record)?;
    Ok(Entry {
        sampling: Sampling::Linear,
        border: u32::from(mips.srgb),
        size: [mips.size; 2],
        cells: Cells::Grid([mips.levels(), 1]),
        keepers: mips.encoding as u32,
        ..unplaced(handle, group, Kind::ModelPicture, digest, record)
    })
}

/// Which of the six arrays holds a model picture: a class of side, colour first.
pub fn layer_pool(entry: &Entry) -> usize {
    let class = CLASSES.iter().position(|side| *side == entry.size[0]);
    class.unwrap_or(0) + 3 * usize::from(entry.border == 0)
}

/// A catalogue of converted models in the `start` group, for `ModelAssets::new`.
///
/// With `base`, the game's own catalogue, it holds that one's rows too. `base`
/// has one encoding: a catalogue with several goes through
/// [`Catalogue::select_encoding`] first. Converted pictures are uncompressed, so
/// a `base` with compressed pictures of the same side is refused, as is a model
/// whose name `base` or another model has.
pub fn catalogue(base: Option<&[u8]>, models: &[Converted]) -> Result<Vec<u8>, Refused> {
    let (mut entries, mut rects) = (Vec::new(), Vec::new());
    let (mut layer, mut pools) = (LAYER, [0; 2]);
    // The layer of each picture of a pool, by its digest, and the next free one.
    let mut layers: [(BTreeMap<u64, u32>, u32); 6] = Default::default();
    if let Some(bytes) = base {
        let c = Catalogue::read(bytes)?;
        (layer, pools) = (c.layer, c.pools);
        for entry in (0..c.len()).filter_map(|i| c.entry(i)) {
            if let Cells::Rects { count, .. } = entry.cells {
                rects.extend((0..count).filter_map(|i| c.rect(&entry, i)));
            }
            if entry.kind == Kind::ModelPicture {
                let (held, next) = &mut layers[layer_pool(&entry)];
                held.insert(entry.digest, entry.layer);
                let after = entry.layer.checked_add(1).ok_or(Refused::Overflow)?;
                *next = (*next).max(after);
            }
            entries.push(entry);
        }
    }
    let compressed = entries
        .iter()
        .filter(|e| e.kind == Kind::ModelPicture && e.keepers != Encoding::Rgba8 as u32)
        .fold(0u8, |pools, e| pools | 1 << layer_pool(e));
    for m in models {
        let handle = fnv1a(m.name.as_bytes());
        entries.push(model_entry(handle, START, digest(&m.model), &m.model)?);
    }
    let mut pictures: Vec<_> = models.iter().flat_map(|m| &m.pictures).collect();
    pictures.sort_by(|a, b| a.source.cmp(&b.source));
    for p in pictures {
        let handle = fnv1a(p.source.name().as_bytes());
        let mut entry = picture_entry(handle, PICTURES, digest(&p.record), &p.record)?;
        let pool = layer_pool(&entry);
        if compressed & 1 << pool != 0 {
            return Err(Refused::UnsupportedEncoding);
        }
        let (held, next) = &mut layers[pool];
        entry.layer = match held.get(&entry.digest) {
            Some(layer) => *layer,
            None => {
                let layer = *next;
                *next = layer.checked_add(1).ok_or(Refused::Overflow)?;
                held.insert(entry.digest, layer);
                layer
            }
        };
        entries.push(entry);
    }
    entries.sort_unstable_by_key(|e| e.handle);
    if entries.windows(2).any(|e| e[0].handle == e[1].handle) {
        return Err(Refused::Order);
    }
    Ok(catalogue::write(layer, pools, &entries, &rects))
}
