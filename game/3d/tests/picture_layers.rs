//! A catalogue the model producer is made from: a layer of a pool names one
//! picture, and a model has no more parts than its owner's records leave it.
#![cfg(not(target_arch = "wasm32"))]

use exact_game_3d::{ModelAssets, MODEL_PARTS};
use exact_game_asset::record::ReadSeed;
use exact_game_asset::{Cells, Entry, Kind, Place, Refused, Sampling, Shelf};

/// A picture of 256 on a side, of the colour pool, on `layer`.
fn picture(handle: u64, digest: u64, layer: u32) -> Entry {
    Entry {
        handle,
        digest,
        group: 0,
        bytes: 349540,
        kind: Kind::ModelPicture,
        place: Place::Unplaced,
        sampling: Sampling::Linear,
        border: 1,
        layer,
        origin: [0; 2],
        size: [256; 2],
        cells: Cells::Grid([9, 1]),
        keepers: 0,
    }
}

/// The first picture of the colour pool of its `side`.
pub fn sided(side: u32) -> Entry {
    Entry {
        size: [side; 2],
        cells: Cells::Grid([side.trailing_zeros() + 1, 1]),
        bytes: 16 + (side * side * 4 - 1) / 3 * 4,
        ..picture(1, 10, 0)
    }
}

/// Makes the assets of `entries`, the shelf seeded as asked: the refusal's
/// message, if it panics.
fn made(entries: &[Entry], seed: Option<ReadSeed>) -> Result<Result<(), Refused>, String> {
    let catalogue = exact_game_asset::catalogue::write(256, [0; 2], entries, &[]);
    let shelf = Shelf::default();
    // A seed is a development build's; a release build reads the check alone.
    if let Some(_seed) = seed {
        #[cfg(debug_assertions)]
        shelf.seed(_seed);
    }
    let made = || ModelAssets::new(shelf, &catalogue).map(drop);
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(made));
    made.map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
}

/// Two pictures of other digests placed on one layer are refused, naming both;
/// one picture named by two rows on its layer is not.
fn layers(seed: Option<ReadSeed>) -> Result<(), String> {
    let shared = [picture(1, 10, 0), picture(2, 10, 0), picture(3, 11, 1)];
    made(&shared, seed)?.map_err(|e| format!("{e:?}"))?;
    let two = [picture(1, 10, 0), picture(2, 11, 0)];
    match made(&two, seed) {
        Err(m) if m.contains("pictures 0x1 and 0x2 are both on layer 0 of models.colour.256") => {
            Ok(())
        }
        other => Err(format!("two pictures on one layer: {other:?}")),
    }
}

#[test]
fn two_pictures_on_one_layer_are_refused_naming_both() {
    layers(None).unwrap();
}

#[test]
fn seeded_places_unchecked_are_refused() {
    let refused = layers(Some(ReadSeed::PlaceUnchecked));
    if cfg!(debug_assertions) {
        assert!(refused
            .unwrap_err()
            .starts_with("two pictures on one layer: Ok"));
    }
}

/// A catalogue of a model of `parts` parts, which its reader refuses past
/// the parts an owner leaves a model's records.
#[test]
fn a_model_of_more_parts_than_its_owner_leaves_is_refused() {
    let model = |parts| Entry {
        kind: Kind::Model,
        bytes: 16384,
        sampling: Sampling::Nearest,
        border: 0,
        size: [24, 36],
        cells: Cells::Grid([parts, 1]),
        ..picture(1, 10, 0)
    };
    assert!(made(&[model(MODEL_PARTS)], None).unwrap().is_ok());
    let past = [model(MODEL_PARTS + 1)];
    let write = || exact_game_asset::catalogue::write(256, [0; 2], &past, &[]);
    let refused = std::panic::catch_unwind(write).unwrap_err();
    let refused = refused.downcast_ref::<String>().unwrap();
    assert!(refused.ends_with("E0824"), "{refused}");
}

#[test]
fn different_picture_pools_register_one_model_shader_and_layout() {
    use exact_game_3d::{Shadows, Solids};
    use exact_game_render_core::{text_key, Renderer};
    use exact_gpu_device::{BindingKind, Command, Format, Stages};

    let pictures: Vec<_> = [1, 0]
        .into_iter()
        .flat_map(|border| {
            exact_game_asset::model_picture::CLASSES[..3]
                .iter()
                .copied()
                .map(move |side| (border, side))
        })
        .enumerate()
        .map(|(i, (border, side))| Entry {
            border,
            handle: i as u64 + 1,
            digest: i as u64,
            ..sided(side)
        })
        .collect();

    let register_within = |entries: &[Entry], pictures: &[Entry], limit: u64| {
        let catalogue = exact_game_asset::catalogue::write(256, [0; 2], entries, &[]);
        let assets =
            ModelAssets::with_limit(Shelf::default(), &catalogue, Default::default(), limit);
        let assets = assets.unwrap();
        let shrunk = assets.shrunk_pictures();
        let mut r = Renderer::new(Default::default(), 1, 1);
        r.record_selections().unwrap();
        let mut solids = Solids::new();
        solids.models(assets);
        solids.shadows(Shadows::new().cascades(3).size(16));
        solids.lamps();
        r.add(solids);
        let text = r.shaders().pop().unwrap().text;
        let selection = r.selections().pop().unwrap().unwrap();
        r.write_layer("models.colour.256", 0, [0, 0, 1, 1], &[0; 4]);
        let frame = r.upload();
        let arrays: Vec<_> = frame
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                Command::CreateTexture(_, d) if d.layers != 0 => Some((d, 1)),
                Command::CreateMipTexture(_, d, levels) => Some((d, *levels)),
                _ => None,
            })
            .collect();
        assert_eq!(arrays.len(), pictures.len());
        for ((desc, levels), pool) in arrays.into_iter().zip(pictures) {
            let side = if entries.contains(pool) {
                match pool.size[0] {
                    2048 if shrunk > 0 => 1024,
                    side => side,
                }
            } else {
                1
            };
            assert_eq!([desc.size.width, desc.size.height], [side; 2]);
            assert_eq!(desc.layers, 1);
            assert_eq!(levels, side.trailing_zeros() + 1);
            assert_eq!(
                desc.format,
                if pool.border == 1 {
                    Format::Rgba8UnormSrgb
                } else {
                    Format::Rgba8Unorm
                }
            );
        }
        let groups: Vec<_> = frame
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                Command::CreateBindGroupLayout(handle, entries) => Some((*handle, entries.clone())),
                _ => None,
            })
            .collect();
        let mut widest = 0;
        for cmd in &frame.commands {
            if let Command::CreatePipelineLayout(_, layout) = cmd {
                let count = layout
                    .iter()
                    .flat_map(|h| &groups.iter().find(|(g, _)| g == h).unwrap().1)
                    .filter(|b| {
                        b.visibility != Stages::Vertex
                            && matches!(
                                b.kind,
                                BindingKind::Texture
                                    | BindingKind::TextureArray
                                    | BindingKind::DepthTexture
                            )
                    })
                    .count();
                widest = widest.max(count);
            }
        }
        let layouts: Vec<_> = groups.into_iter().map(|(_, entries)| entries).collect();
        (text, selection, layouts, widest)
    };
    let register = |entries: &[Entry]| register_within(entries, &pictures, u64::MAX);
    let (base, all) = (register(&pictures[..1]), register(&pictures));
    assert_eq!(
        text_key(&base.0),
        text_key(&all.0),
        "catalogues register different keys"
    );
    assert_eq!(base.0, all.0);
    assert_eq!(base.1, all.1);
    assert_eq!(base.2, all.2);
    assert_eq!(base.3, 9);
    assert_eq!(base, register(&[]));

    // A 2,048 px picture adds its two arrays, whatever side a device gives them.
    let large = [1, 0].map(|border| Entry {
        border,
        handle: 8 - u64::from(border),
        digest: 8 - u64::from(border),
        ..sided(2048)
    });
    let every: Vec<_> = pictures.iter().chain(&large).cloned().collect();
    let kept = register_within(&every[..7], &every, u64::MAX);
    assert_ne!(kept.0, base.0);
    assert_ne!(kept.1, base.1);
    assert_eq!(kept.3, base.3 + 2);
    assert_eq!(kept, register_within(&every, &every, u64::MAX));
    assert_eq!(kept, register_within(&every, &every, 40 << 20));
}

/// Pictures of 2,048 px and the most they may take: how many are drawn at 1,024 px.
fn shrunk(count: u32, limit: Option<u64>) -> Result<u32, Refused> {
    let rows: Vec<_> = (0..count)
        .map(|i| Entry {
            handle: u64::from(i) + 1,
            digest: i.into(),
            layer: i,
            ..sided(2048)
        })
        .collect();
    let catalogue = exact_game_asset::catalogue::write(256, [0; 2], &rows, &[]);
    let assets = match limit {
        None => ModelAssets::new(Shelf::default(), &catalogue),
        Some(n) => ModelAssets::with_limit(Shelf::default(), &catalogue, Default::default(), n),
    };
    assets.map(|a| a.shrunk_pictures())
}

#[test]
fn large_pictures_past_the_limit_are_drawn_at_half_their_side() {
    // The seven other arrays hold a texel each.
    let whole = 22_369_620 + 7 * 4;
    assert_eq!(shrunk(1, Some(whole)), Ok(0));
    assert_eq!(shrunk(1, Some(whole - 1)), Ok(1));
    let half = 5_592_404 + 7 * 4;
    assert_eq!(shrunk(1, Some(half)), Ok(1));
    assert_eq!(shrunk(1, Some(half - 1)), Err(Refused::Bound));
    // 512 MiB is the most on any device.
    assert_eq!(shrunk(24, None), Ok(0));
    assert_eq!(shrunk(25, None), Ok(25));
    assert_eq!(shrunk(25, Some(u64::MAX)), Ok(25));
    assert_eq!(shrunk(97, None), Err(Refused::Bound));
}
