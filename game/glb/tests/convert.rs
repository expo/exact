//! A converted model is the baked one, and what a budget refuses.

mod files;

use exact_game_asset::catalogue::{self, Cells, Entry, Place};
use exact_game_asset::model_picture::{Encoding, Mips};
use exact_game_asset::{AssetBundle, Catalogue, Kind, Model, Rect, Refused, Sampling};
use exact_game_asset_bake::{bake, gltf, Inputs, Memo, Named, Seeds};
use exact_game_core::data;
use exact_game_glb::{
    catalogue, convert, convert_with_ktx2, digest, Budget, Converted, LargePictures,
};
use files::encode::{self, png_of_stream, zlib, Deflate};
use files::models;

fn converted(name: &str, bytes: &[u8]) -> Converted {
    convert(bytes, name, 60, &Budget::default()).unwrap_or_else(|f| panic!("{name}: {f:?}"))
}

fn refusal(bytes: &[u8], budget: &Budget) -> String {
    let fault = convert(bytes, "m.glb", 60, budget).expect_err("a refusal");
    format!("{}: {}", fault.id, fault.message)
}

fn inputs(files: &[(&str, Vec<u8>)]) -> Inputs {
    Inputs {
        root: "assets".into(),
        files: (files.iter())
            .map(|(name, bytes)| (name.to_string(), bytes.clone()))
            .collect(),
        declared: Vec::new(),
        named: (files.iter())
            .map(|(name, _)| Named {
                path: name.to_string(),
                kind: Kind::Model,
                file: "test.scene".into(),
                line: 1,
            })
            .collect(),
        hz: 60,
    }
}

fn baked(files: &[(&str, Vec<u8>)]) -> exact_game_asset_bake::Baked {
    let input = inputs(files);
    bake(&input, &Memo::default(), Seeds::default()).unwrap_or_else(|r| panic!("{}", r[0]))
}

fn records(models: &[Converted]) -> Vec<(u64, Vec<u8>)> {
    let mut records: Vec<_> = models
        .iter()
        .flat_map(|m| {
            [&m.model]
                .into_iter()
                .chain(m.pictures.iter().map(|p| &p.record))
        })
        .map(|record| (digest(record), record.clone()))
        .collect();
    records.sort();
    records.dedup();
    records
}

/// Compares records, catalogue and clips with those of a bake of `files`.
fn compare(files: &[(&str, Vec<u8>)]) {
    let names: Vec<_> = files.iter().map(|f| f.0).collect();
    let b = baked(files);
    let models: Vec<_> = files
        .iter()
        .map(|(name, bytes)| converted(name, bytes))
        .collect();
    let expected: Vec<_> = b.records.iter().map(|(d, r)| (*d, r.to_vec())).collect();
    assert!(records(&models) == expected, "records of {names:?}");
    assert_eq!(catalogue(None, &models).unwrap(), b.catalogue, "{names:?}");
    if let [model] = &models[..] {
        assert_eq!(
            data::encode(&model.clips),
            data::encode(&b.clips),
            "{names:?}"
        );
    }
}

#[test]
fn every_test_model_converts_to_the_bakes_bytes() {
    let files = files::all();
    for file in &files {
        compare(std::slice::from_ref(file));
    }
    compare(&files[..5]);
}

/// The least value of one field that lets the file through. A refusal states
/// what it needs, so only the last conversion decodes a picture.
fn least(bytes: &[u8], set: impl Fn(&mut Budget, u64)) -> u64 {
    let refused = |allowed| {
        let mut budget = Budget::default();
        set(&mut budget, allowed);
        let fault = convert(bytes, "m.glb", 60, &budget).err()?;
        assert_eq!(fault.id, "A-model-budget", "{fault:?}");
        let needs = fault.message.split("` to ").nth(1).unwrap();
        Some(needs.split(',').next().unwrap().parse::<u64>().unwrap())
    };
    let mut allowed = 0;
    while let Some(needs) = refused(allowed) {
        assert!(needs > allowed);
        assert!(
            refused(needs - 1).is_some(),
            "{needs} is more than it needs"
        );
        allowed = needs;
    }
    allowed
}

#[test]
fn the_budget_covers_the_record_and_little_more() {
    for (name, bytes) in files::all() {
        let model = converted(name, &bytes);
        let geometry = least(&bytes, |b, n| b.geometry_bytes = n);
        let instances = least(&bytes, |b, n| b.instance_bytes = n);
        let animation = least(&bytes, |b, n| b.animation_bytes = n);
        let (counted, held) = (geometry + instances + animation, model.model.len() as u64);
        assert!(
            (held..held + 700).contains(&counted),
            "{name}: {counted} for {held}"
        );
        let triangles = least(&bytes, |b, n| b.triangles = n);
        let record = exact_game_asset::animation::AnimatedModel::read(&model.model).unwrap();
        assert_eq!(
            triangles * 3,
            u64::from(record.geometry.counts()[1]),
            "{name}"
        );
        let pictures = least(&bytes, |b, n| b.picture_bytes = n);
        let held: usize = model.pictures.iter().map(|p| p.record.len() - 16).sum();
        assert_eq!(pictures, held as u64, "{name}");
    }
    let bytes = files::instanced();
    assert_eq!(
        least(&bytes, |b, n| b.instance_bytes = n),
        2 * (3 * 36 + 12 + 56)
    );
    assert_eq!(least(&bytes, |b, n| b.nodes = n as usize), 3);
}

#[test]
fn each_field_of_the_budget_is_named_where_it_is_passed() {
    let budget = Budget::default();
    let instanced = files::instanced();
    let painted = files::pictured(&[files::painted(300, 7)]);
    let cases = [
        (
            &instanced,
            Budget { nodes: 2, ..budget },
            "nodes: brings `nodes` to 3, and the budget allows 2",
        ),
        (
            &instanced,
            Budget {
                triangles: 2,
                ..budget
            },
            "nodes[2].mesh[0]: brings `triangles` to 3, and the budget allows 2",
        ),
        (
            &instanced,
            Budget {
                instance_bytes: 200,
                ..budget
            },
            "nodes[2].mesh[0]: brings `instance_bytes` to 352, and the budget allows 200",
        ),
        (
            &instanced,
            Budget {
                geometry_bytes: 600,
                ..budget
            },
            "nodes[0].mesh[0]: brings `geometry_bytes` to 608, and the budget allows 600",
        ),
        (
            &instanced,
            Budget {
                document_bytes: 900,
                ..budget
            },
            "JSON: brings `document_bytes` to 901, and the budget allows 900",
        ),
        (
            &painted,
            Budget {
                picture_side: 256,
                ..budget
            },
            "images[0]: brings `picture_side` to 512, and the budget allows 256",
        ),
        (
            &painted,
            Budget {
                picture_bytes: 1 << 20,
                ..budget
            },
            "images: brings `picture_bytes` to 2796200, and the budget allows 1048576",
        ),
    ];
    for (bytes, budget, expected) in cases {
        assert_eq!(
            refusal(bytes, &budget),
            format!("A-model-budget: {expected}")
        );
    }
    let small = Budget {
        decode_bytes: 1000,
        ..budget
    };
    assert!(refusal(&painted, &small).contains("images[0]: brings `decode_bytes` to "));
    let still = Budget {
        animation_bytes: 100,
        ..budget
    };
    assert!(refusal(&files::arm(), &still).starts_with("A-model-budget: animations[0]"));
}

#[test]
fn a_file_that_is_not_whole_is_refused() {
    let budget = Budget::default();
    let outside = "A-model-picture: materials[0].pbrMetallicRoughness.baseColorTexture\
        .images[0].uri: the picture is outside the file";
    for uri in [
        "paint.png",
        "https://example.com/a.png",
        "data:image/png;base64,AA==",
    ] {
        let textured = models::textured(uri, true);
        assert_eq!(refusal(&textured, &budget), outside);
        // No material names the image.
        let (json, bin) = models::split(&textured);
        let unused = json.replace(r#""baseColorTexture":{"index":0}"#, "");
        assert_eq!(
            converted("m.glb", &models::glb(&unused, bin))
                .pictures
                .len(),
            0
        );
    }
    let buffer = models::changed_json("\"byteLength\":90", "\"byteLength\":90,\"uri\":\"b.bin\"");
    assert_eq!(
        refusal(&buffer, &budget),
        "A-model: export one embedded binary buffer"
    );
    let text = files::skin::ARM;
    assert_eq!(
        refusal(text, &budget),
        "A-model: expected binary glTF version 2"
    );
    for (name, bytes) in models::hostile() {
        assert!(convert(&bytes, "m.glb", 60, &budget).is_err(), "{name}");
    }
}

/// Changed bytes give the bake's record or its refusal, and never a panic. The
/// budget is ample, so its counts must not refuse what the reader takes.
#[test]
fn seeded_damaged_files_convert_exactly_when_they_bake() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let digits = b"0123456789-[]{},:\"";
    let mut taken = 0;
    for (name, bytes) in files::all().into_iter().filter(|f| f.0 != "photo.glb") {
        let json = 20..20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        for round in 0..300 {
            let mut bytes = bytes.clone();
            for _ in 0..1 + round % 3 {
                if round % 4 == 0 {
                    let at = next(bytes.len());
                    bytes[at] = next(256) as u8;
                } else {
                    let at = json.start + next(json.len());
                    bytes[at] = digits[next(digits.len())];
                }
            }
            let ours = convert(&bytes, name, 60, &Budget::default());
            match (ours, gltf::bake_at(&bytes, name, 60)) {
                (Ok(ours), Ok(baked)) => {
                    taken += 1;
                    assert!(ours.model == baked.record, "{name} {round}");
                }
                // The bake reads pictures apart from their model, and may name
                // one that is outside it.
                (Err(fault), Ok(_)) => assert_eq!(fault.id, "A-model-picture", "{fault:?}"),
                (Ok(_), Err(fault)) => panic!("{name} {round}: the bake refuses {fault:?}"),
                (Err(_), Err(_)) => (),
            }
        }
    }
    assert!(taken > 100, "{taken} were still models");
}

/// A grey picture whose every fourth column is white.
fn stripes(width: u32, height: u32) -> (&'static str, Vec<u8>) {
    let mut row = vec![0];
    row.resize(1 + width as usize / 8, 0x88);
    let mut png = png_of_stream(
        width,
        height,
        &zlib(&row.repeat(height as usize), Deflate::Fixed),
    );
    // `png_of_stream` writes an eight-bit RGBA header.
    png[24..26].copy_from_slice(&[1, 0]);
    let crc = exact_game_glb::png::crc32(&[&png[12..29]]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    ("image/png", png)
}

#[test]
fn large_pictures_are_refused_or_made_smaller_as_the_caller_asks() {
    let bytes = files::pictured(&[stripes(2048, 2048), stripes(1024, 64)]);
    let refuse = Budget::default();
    let shrink = Budget {
        large_pictures: LargePictures::Shrink,
        ..refuse
    };
    assert_eq!(
        refusal(&bytes, &refuse),
        "A-model-budget: images[0]: brings `picture_side` to 2048, and the budget allows 1024"
    );
    let sides = |budget: &Budget| -> Vec<_> {
        let model = convert(&bytes, "m.glb", 60, budget).unwrap();
        let held: usize = model.pictures.iter().map(|p| p.record.len() - 16).sum();
        assert!(held as u64 <= budget.picture_bytes);
        let kept = model.pictures.iter();
        kept.map(|p| (p.size[0], Mips::read(&p.record).unwrap().size))
            .collect()
    };
    // The first picture is kept for colour and for data.
    assert_eq!(sides(&shrink), [(2048, 1024), (2048, 1024), (1024, 1024)]);
    let [large, middle, small] = [1024, 512, 256].map(|n| Encoding::Rgba8.chain_bytes(n) as u64);
    let fit = |picture_bytes| Budget {
        picture_bytes,
        ..shrink
    };
    assert_eq!(
        sides(&fit(3 * large - 1)),
        [(2048, 512), (2048, 1024), (1024, 1024)]
    );
    assert_eq!(
        sides(&fit(2 * middle + small)),
        [(2048, 256), (2048, 512), (1024, 512)]
    );
    assert_eq!(
        sides(&fit(3 * small)),
        [(2048, 256), (2048, 256), (1024, 256)]
    );
    assert!(refusal(&bytes, &fit(3 * small - 1)).contains("`picture_bytes`"));
    // No picture is kept smaller than 256 pixels.
    let tiny = Budget {
        picture_side: 128,
        ..shrink
    };
    assert!(refusal(&bytes, &tiny)
        .ends_with("images[0]: brings `picture_side` to 256, and the budget allows 128"));
    // Between two sides, the smaller counts, and a picture is made no larger.
    let side = Budget {
        picture_side: 600,
        ..shrink
    };
    let two = files::pictured(&[files::painted(550, 1), files::painted(601, 1)]);
    let between = convert(&two, "m.glb", 60, &side).unwrap();
    for picture in &between.pictures {
        assert_eq!(Mips::read(&picture.record).unwrap().size, 512);
    }
    let kept = Budget {
        picture_side: 600,
        ..refuse
    };
    assert!(refusal(&two, &kept)
        .ends_with("images[0]: brings `picture_side` to 1024, and the budget allows 600"));

    // A quarter of the light, in linear light for colour and as stored for data.
    let model = convert(&bytes, "m.glb", 60, &side).unwrap();
    for (picture, expected) in model.pictures.iter().zip([137, 64]) {
        let mips = Mips::read(&picture.record).unwrap();
        assert_eq!((picture.size[0], mips.size), (2048, 512));
        for level in [0, 1, 9] {
            let texels = mips.level(level).unwrap().1.as_chunks::<4>().0;
            let near = |v: u8| v.abs_diff(expected) <= 1;
            assert!(
                texels.iter().all(|t| near(t[0])),
                "{level}: {:?}",
                texels[0]
            );
        }
    }
}

#[test]
fn ktx2_pictures_convert_where_the_caller_links_their_reader() {
    let budget = Budget::default();
    let bytes = files::basisu(&[files::ETC1S, files::UASTC]);
    let fault = convert(&bytes, "m.glb", 60, &budget).unwrap_err();
    assert_eq!(
        (fault.id, &fault.message[..]),
        (
            "A-model-picture",
            "images[0]: the picture is KTX2, which `convert` does not read"
        )
    );
    assert!(fault.fix.contains("`convert_with_ktx2`"), "{fault:?}");

    let model = convert_with_ktx2(&bytes, "m.glb", 60, &budget).unwrap();
    let sizes = model.pictures.iter().map(|p| p.size);
    assert_eq!(sizes.collect::<Vec<_>>(), [[64, 64]; 3]);
    let b = baked(&[("m.glb", bytes)]);
    let expected: Vec<_> = b.records.iter().map(|(d, r)| (*d, r.to_vec())).collect();
    assert!(records(std::slice::from_ref(&model)) == expected);
    assert_eq!(
        catalogue(None, std::slice::from_ref(&model)).unwrap(),
        b.catalogue
    );

    // Each is kept as the PNG it was made of is, but for what its format lost.
    let painting = encode::rgba_png(64, 64, &files::painting(64));
    let painted = converted("m.glb", &files::pictured(&[("image/png", painting)]));
    let kept = |m: &Converted, i: usize| {
        let mips = Mips::read(&m.pictures[i].record).unwrap();
        mips.level(0).unwrap().1.to_vec()
    };
    let sums = [0, 2].map(|i| {
        let (ours, theirs) = (kept(&model, i), kept(&painted, 0));
        let far = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| a.abs_diff(*b) as usize);
        far.sum::<usize>() as f64 / ours.len() as f64
    });
    assert!(sums[0] < 6.0 && sums[1] < 1.2, "{sums:?}");

    // The PNG a texture names beside its KTX2 is read instead of it.
    let png = files::painted(8, 8);
    let both = files::pictured(&[png.clone(), ("image/ktx2", files::ETC1S.to_vec())]);
    let (json, bin) = models::split(&both);
    let both = json.replace(
        r#"{"source":0}"#,
        r#"{"source":0,"extensions":{"KHR_texture_basisu":{"source":1}}}"#,
    );
    let both = both.replace(r#",{"source":1}"#, "");
    let both = both.replace(
        r#",{"pbrMetallicRoughness":{"baseColorTexture":{"index":1}}}"#,
        "",
    );
    let both = converted("m.glb", &models::glb(&both, bin));
    let alone = converted("m.glb", &files::pictured(&[png]));
    assert!(records(&[both]) == records(&[alone]));
}

#[test]
fn converted_models_join_the_games_own_catalogue() {
    let own = [("own.glb", files::pictured(&[files::painted(8, 8)]))];
    let base = baked(&own).catalogue;
    let same = converted("same.glb", &own[0].1);
    let other = converted("other.glb", &files::pictured(&[files::painted(9, 9)]));
    let joined = catalogue(Some(&base), &[same.clone(), other.clone()]).unwrap();
    let c = Catalogue::read(&joined).unwrap();
    for i in 0..Catalogue::read(&base).unwrap().len() {
        let row = Catalogue::read(&base).unwrap().entry(i).unwrap();
        assert_eq!(c.find(row.handle), Some(row));
    }
    assert!(c.find(Model::named("same.glb").0).is_some());
    let layer = |m: &Converted, i: usize| {
        let name = m.pictures[i].source.name();
        c.find(exact_game_core::data::fnv1a(name.as_bytes()))
            .unwrap()
            .layer
    };
    // Equal pixels share the layer the game's own picture has.
    assert_eq!([0, 1].map(|i| layer(&same, i)), [0, 0]);
    assert_eq!([0, 1].map(|i| layer(&other, i)), [1, 1]);

    let twice = [same.clone(), same.clone()];
    assert_eq!(catalogue(None, &twice), Err(Refused::Order));
    let c = Catalogue::read(&base).unwrap();
    let mut rows: Vec<_> = (0..c.len()).filter_map(|i| c.entry(i)).collect();
    for row in rows.iter_mut().filter(|e| e.kind == Kind::ModelPicture) {
        assert_eq!(row.cells, Cells::Grid([9, 1]));
        row.keepers = Encoding::Astc4x4 as u32;
        row.bytes = 16 + Encoding::Astc4x4.chain_bytes(row.size[0]) as u32;
    }
    let packed = catalogue::write(c.layer, c.pools, &rows, &[]);
    assert_eq!(
        catalogue(Some(&packed), std::slice::from_ref(&same)),
        Err(Refused::UnsupportedEncoding)
    );
    // A damaged catalogue that names the last layer, or the one before it.
    let mut rows: Vec<_> = (0..c.len()).filter_map(|i| c.entry(i)).collect();
    for (layer, model) in [(u32::MAX, &same), (u32::MAX - 1, &other)] {
        for row in rows.iter_mut().filter(|e| e.kind == Kind::ModelPicture) {
            row.layer = layer;
        }
        let damaged = catalogue::write(c.layer, c.pools, &rows, &[]);
        let joined = catalogue(Some(&damaged), std::slice::from_ref(model));
        assert_eq!(joined, Err(Refused::Overflow));
    }
}

#[test]
fn a_bundle_holds_the_catalogue_and_every_record() {
    let model = converted("m.glb", &files::pictured(&[files::painted(8, 8)]));
    let names = catalogue(None, std::slice::from_ref(&model)).unwrap();
    let packed = model.clone().bundle().unwrap();
    let read = AssetBundle::decode(&packed).unwrap();
    assert_eq!(read.families.len(), 1);
    assert_eq!(read.families[0].catalogue, names);
    let mut records = model.records();
    records.sort();
    assert_eq!(read.records, records);
    let mut damaged = packed;
    *damaged.last_mut().unwrap() ^= 1;
    assert!(AssetBundle::decode(&damaged).is_err());
}

#[test]
fn named_rectangles_of_the_games_catalogue_keep_their_places() {
    let model = converted("m.glb", &files::pictured(&[files::painted(8, 8)]));
    let alone = catalogue(None, std::slice::from_ref(&model)).unwrap();
    let c = Catalogue::read(&alone).unwrap();
    let added = (0..c.len()).filter_map(|i| c.entry(i));
    // Sheets on each side of every converted row.
    let mut around: Vec<_> = added.flat_map(|e| [e.handle - 1, e.handle + 1]).collect();
    around.sort();
    let sheets: Vec<_> = (around.iter().zip(0..))
        .map(|(handle, i)| Entry {
            handle: *handle,
            digest: i,
            group: exact_game_asset::START,
            bytes: 1,
            kind: Kind::Picture,
            place: Place::Nearest,
            sampling: Sampling::Nearest,
            border: 0,
            layer: 0,
            origin: [0, 0],
            size: [64, 64],
            cells: Cells::Rects {
                first: 2 * i as u32,
                count: 2,
            },
            keepers: 0,
        })
        .collect();
    let rects: Vec<_> = (0..2 * sheets.len() as u32)
        .map(|i| Rect {
            name: i.into(),
            x: i,
            y: 0,
            w: 1,
            h: 1,
            pivot: [0, 0],
        })
        .collect();
    let base = catalogue::write(1024, [1, 0], &sheets, &rects);
    let joined = catalogue(Some(&base), &[model]).unwrap();
    let c = Catalogue::read(&joined).unwrap();
    assert_eq!(c.len(), sheets.len() * 3 / 2);
    for (sheet, own) in sheets.iter().zip(rects.chunks(2)) {
        let row = c.find(sheet.handle).unwrap();
        assert_eq!(
            [0, 1].map(|i| c.rect(&row, i)),
            [Some(own[0]), Some(own[1])]
        );
    }
}

#[test]
fn a_caller_keeps_2048_pixels_and_pays_for_them() {
    let bytes = files::pictured(&[stripes(2048, 2048), stripes(64, 64)]);
    let ask = Budget {
        picture_side: 2048,
        ..Budget::default()
    };
    let model = convert(&bytes, "m.glb", 60, &ask).unwrap();
    let sides = |m: &Converted| -> Vec<_> {
        let records = m.pictures.iter().map(|p| Mips::read(&p.record).unwrap());
        records.map(|mips| mips.size).collect()
    };
    assert_eq!(sides(&model), [2048, 2048, 256]);
    let mut input = inputs(&[("m.glb", bytes.clone())]);
    let settings = ("m.glb.import".into(), b"picture-side 2048".to_vec());
    input.files.push(settings);
    let b = bake(&input, &Memo::default(), Seeds::default()).unwrap_or_else(|r| panic!("{}", r[0]));
    let expected: Vec<_> = b.records.iter().map(|(d, r)| (*d, r.to_vec())).collect();
    assert!(records(std::slice::from_ref(&model)) == expected);
    assert_eq!(catalogue(None, &[model]).unwrap(), b.catalogue);

    let [large, usual, small] = [2048, 1024, 256].map(|n| Encoding::Rgba8.chain_bytes(n) as u64);
    assert_eq!(large, 4 * usual + 4);
    let fit = |picture_bytes, large_pictures| Budget {
        picture_bytes,
        large_pictures,
        ..ask
    };
    let whole = 2 * large + small;
    let refused = refusal(&bytes, &fit(whole - 1, LargePictures::Refuse));
    assert!(
        refused.contains(&format!("brings `picture_bytes` to {whole}")),
        "{refused}"
    );
    let less = convert(&bytes, "m.glb", 60, &fit(whole - 1, LargePictures::Shrink)).unwrap();
    assert_eq!(sides(&less), [1024, 2048, 256]);

    // A 4K map is halved once.
    let bytes = files::pictured(&[stripes(4096, 4096)]);
    let refused = refusal(&bytes, &ask);
    assert!(
        refused.contains("to 4096, and the budget allows 2048"),
        "{refused}"
    );
    let halved = convert(&bytes, "m.glb", 60, &fit(64 << 20, LargePictures::Shrink)).unwrap();
    assert_eq!(sides(&halved), [2048, 2048]);
}

#[test]
fn compressed_layers_shrink_to_the_budget_and_join_only_matching_pools() {
    let bytes = files::pictured(&[stripes(512, 64), ("image/jpeg", files::RED.to_vec())]);
    let encode = |name, encoding: Encoding| {
        let budget = Budget {
            large_pictures: LargePictures::Shrink,
            picture_bytes: 3 * encoding.chain_bytes(256) as u64,
            ..Budget::default()
        };
        let model = exact_game_glb::convert_encoded(&bytes, name, 60, &budget, encoding).unwrap();
        assert_eq!(model.pictures.len(), 3);
        for picture in &model.pictures {
            let mips = Mips::read(&picture.record).unwrap();
            assert_eq!((mips.size, mips.encoding), (256, encoding));
        }
        model
    };
    let refused = encode("a.glb", Encoding::Bc7).bundle();
    assert_eq!(refused, Err(Refused::UnsupportedEncoding));
    let base = catalogue(None, &[encode("a.glb", Encoding::Astc8x8)]).unwrap();
    let join = |encoding| catalogue(Some(&base), &[encode("b.glb", encoding)]);
    join(Encoding::Astc8x8).unwrap();
    assert_eq!(join(Encoding::Bc7), Err(Refused::UnsupportedEncoding));
}
