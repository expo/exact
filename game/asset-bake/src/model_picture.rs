//! Colour pictures are resampled and filtered in linear light before storage.

use crate::{compress, Fault, Seeds};
use exact_game_asset::model_picture::{self, Encoding, USUAL};
use exact_game_asset::AssetBundle;
use exact_game_glb::picture::{build_rgba_chain, first_level, picture_fault, resample};

/// Decodes a PNG or JPEG once, refusing its dimensions before allocating its pixels,
/// and emits a version-1 uncompressed RGBA8 mip chain.
pub fn bake(bytes: &[u8], srgb: bool, seeds: Seeds) -> Result<Vec<u8>, Fault> {
    bake_encoded(bytes, srgb, Encoding::Rgba8, seeds)
}

/// Decodes a PNG or JPEG (or validates a bounded pre-encoded KTX2 matching `encoding`)
/// and emits a validated `EXAR` v1 (RGBA8) or v2 (ASTC 4×4, ASTC 8×8, BC7) mip chain.
pub fn bake_encoded(
    bytes: &[u8],
    srgb: bool,
    encoding: Encoding,
    seeds: Seeds,
) -> Result<Vec<u8>, Fault> {
    if bytes.starts_with(&compress::KTX2_MAGIC) {
        return bake_ktx2_as(bytes, srgb, encoding, USUAL);
    }
    let (size, all) = build_rgba_chain(bytes, srgb, USUAL, seeds)?;
    compress::encode_chain(&all, size, srgb, encoding)
}

/// The record of a KTX2 file, which must hold `encoding` at no more than
/// `largest` pixels a side.
pub(crate) fn bake_ktx2_as(
    bytes: &[u8],
    srgb: bool,
    encoding: Encoding,
    largest: u32,
) -> Result<Vec<u8>, Fault> {
    let (found, record) = compress::ingest_ktx2(bytes, srgb, largest)?;
    if found != encoding {
        return Err(Fault::new(
            "A-model-picture",
            format!("KTX2 encoding `{found:?}` does not match requested `{encoding:?}`"),
            "supply a KTX2 matching the requested encoding, or encode from PNG",
        ));
    }
    Ok(record)
}

/// Validates and converts an uncompressed, top-left, complete-mip KTX2 file
/// (`ASTC 4×4`, `ASTC 8×8`, or `BC7`) into an `EXAR` v2 model-picture record.
pub fn bake_ktx2(bytes: &[u8], srgb: bool) -> Result<Vec<u8>, Fault> {
    compress::ingest_ktx2(bytes, srgb, USUAL).map(|(_, record)| record)
}

/// Decodes a PNG or JPEG once, generates a linear-light mip chain, and encodes every mip
/// level as deterministic pure-integer ASTC 4x4 LDR (`Encoding::Astc4x4`, LLP 1226.001 D2).
pub fn bake_astc4x4(bytes: &[u8], srgb: bool, seeds: Seeds) -> Result<Vec<u8>, Fault> {
    let (size, mut level, linear) = first_level(bytes, srgb, USUAL, seeds)?;
    let mut all_blocks = Vec::with_capacity(model_picture::Encoding::Astc4x4.chain_bytes(size));
    let mut side = size;
    loop {
        all_blocks.extend(crate::astc::encode_image_4x4(&level, side, side));
        if side == 1 {
            break;
        }
        level = resample(&level, [side; 2], [side / 2; 2], &linear);
        side /= 2;
    }
    model_picture::write_encoded(size, srgb, model_picture::Encoding::Astc4x4, &all_blocks)
        .map_err(|_| picture_fault("invalid ASTC 4x4 mip chain".into()))
}

/// Transcodes a baked uncompressed RGBA8 `ModelPicture` record directly into a
/// deterministic pure-integer ASTC 4x4 LDR record (`Encoding::Astc4x4`, LLP 1226.001 D2).
pub fn transcode_record_to_astc4x4(rgba_record: &[u8]) -> Result<Vec<u8>, Fault> {
    let fault = |why: &str| {
        Fault::new(
            "A-model-picture",
            why.into(),
            "supply a valid uncompressed RGBA8 model picture record",
        )
    };
    let parsed = model_picture::Mips::read(rgba_record)
        .map_err(|_| fault("invalid model picture record"))?;
    if parsed.encoding != model_picture::Encoding::Rgba8 {
        return Err(fault("expected an uncompressed RGBA8 model picture record"));
    }
    let mut all_blocks =
        Vec::with_capacity(model_picture::Encoding::Astc4x4.chain_bytes(parsed.size));
    for mip in 0..parsed.levels() {
        let (side, level) = parsed
            .level(mip)
            .ok_or_else(|| fault("missing mip level in model picture record"))?;
        all_blocks.extend(crate::astc::encode_image_4x4(level, side, side));
    }
    model_picture::write_encoded(
        parsed.size,
        parsed.srgb,
        model_picture::Encoding::Astc4x4,
        &all_blocks,
    )
    .map_err(|_| fault("invalid ASTC 4x4 mip chain"))
}

/// Builds a deduplicated dual-family [`exact_game_asset::AssetBundle`] (`Rgba8`
/// fallback plus pure-integer `Astc4x4` LDR) from a [`crate::Baked`] output
/// (LLP 1226.001 D2/D3). Shared non-picture records (such as `Kind::Model`) are
/// stored once in the bundle's record store.
pub fn build_dual_family_bundle(baked: &crate::Baked) -> Result<AssetBundle, Fault> {
    bake_dual_family(baked).map(|(bundle, _)| bundle)
}

/// Returns the verified bundle and the exact bytes to deliver.
pub fn bake_dual_family(baked: &crate::Baked) -> Result<(AssetBundle, Vec<u8>), Fault> {
    use exact_game_asset::catalogue::{self, Catalogue, Cells};
    use exact_game_asset::{AssetFamily, Kind};
    use exact_game_core::data::Hasher;
    use std::collections::BTreeMap;

    let fault = |why: String| {
        Fault::new(
            "A-bundle",
            why,
            "supply a valid baked catalogue and its records",
        )
    };
    let cat = Catalogue::read(&baked.catalogue)
        .map_err(|e| fault(format!("invalid baked catalogue: {}", e.code())))?;

    let mut by_digest = BTreeMap::<u64, Vec<u8>>::new();
    for (digest, bytes) in &baked.records {
        by_digest.insert(*digest, bytes.to_vec());
    }

    let mut astc_entries = Vec::with_capacity(cat.len());
    let mut astc_rects = Vec::new();
    let mut transcoded = BTreeMap::<u64, (u64, Vec<u8>)>::new();

    for i in 0..cat.len() {
        let mut entry = cat
            .entry(i)
            .ok_or_else(|| fault("missing catalogue entry".into()))?;
        if let Cells::Rects { count, .. } = entry.cells {
            let first = astc_rects.len() as u32;
            for r in 0..count {
                let rect = cat
                    .rect(&entry, r)
                    .ok_or_else(|| fault("missing named rectangle".into()))?;
                astc_rects.push(rect);
            }
            entry.cells = Cells::Rects { first, count };
        }
        if entry.kind == Kind::ModelPicture {
            let (new_digest, new_len) = if let Some((d, b)) = transcoded.get(&entry.digest) {
                (*d, b.len())
            } else {
                let rgba_rec = by_digest
                    .get(&entry.digest)
                    .ok_or_else(|| fault(format!("missing record {:016x}", entry.digest)))?;
                let astc_rec = transcode_record_to_astc4x4(rgba_rec)?;
                let mut h = Hasher::new();
                h.bytes(&astc_rec);
                let new_digest = h.finish();
                let len = astc_rec.len();
                transcoded.insert(entry.digest, (new_digest, astc_rec));
                (new_digest, len)
            };
            entry.digest = new_digest;
            entry.bytes =
                u32::try_from(new_len).map_err(|_| fault("ASTC record length overflow".into()))?;
            entry.keepers = model_picture::Encoding::Astc4x4 as u32;
        }
        astc_entries.push(entry);
    }

    for (_, (new_digest, astc_rec)) in transcoded {
        by_digest.insert(new_digest, astc_rec);
    }

    let astc_catalogue = catalogue::write(cat.layer, cat.pools, &astc_entries, &astc_rects);
    let family = |encoding, catalogue| AssetFamily {
        encoding,
        catalogue,
    };
    let wire = AssetBundle {
        families: vec![
            family(Encoding::Rgba8, baked.catalogue.clone()),
            family(Encoding::Astc4x4, astc_catalogue),
        ],
        records: by_digest.into_iter().collect(),
    }
    .encode()
    .map_err(|e| fault(format!("asset bundle encode refused: {}", e.code())))?;
    let decoded = AssetBundle::decode(&wire)
        .map_err(|e| fault(format!("asset bundle decode refused: {}", e.code())))?;
    Ok((decoded, wire))
}
