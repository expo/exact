//! A creator's GLB, converted while the test runs, draws as its bake does.
#![cfg(not(target_arch = "wasm32"))]
use crate::device;
use crate::model_scene::{encode, files, frame, setup_baked, Args, Baked};
use exact_game_asset::Kind;
use exact_game_asset_bake::{bake, Inputs, Memo, Named, Seeds};
use exact_game_glb::{catalogue, convert, digest, Budget, LargePictures};

const NAME: &str = "model-0.glb";

/// A triangle with its picture, `side` pixels square, inside the file.
fn upload(side: u32) -> Vec<u8> {
    let texels = (0..side * side).flat_map(|i| {
        let quadrant = usize::from(i % side >= side / 2) + 2 * usize::from(i / side >= side / 2);
        [
            [250, 40, 40, 255],
            [40, 250, 40, 255],
            [40, 40, 250, 255],
            [250; 4],
        ][quadrant]
    });
    let png = encode::rgba_png(side, side, &texels.collect::<Vec<u8>>());
    let (json, mut bin) = files::split(&files::textured("paint.png", true));
    let image = r#""bufferView":5,"mimeType":"image/png""#;
    let view = format!(
        r#""byteLength":24}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}]"#,
        bin.len(),
        png.len()
    );
    bin.extend(png);
    let json = json
        .replace(r#""uri":"paint.png""#, image)
        .replace(r#""byteLength":24}]"#, &view)
        .replace(
            r#""byteLength":116"#,
            &format!(r#""byteLength":{}"#, bin.len()),
        )
        .replace(
            r#""baseColorTexture""#,
            r#""metallicFactor":0,"baseColorTexture""#,
        );
    files::glb(&json, bin)
}

fn converted(bytes: &[u8]) -> Baked {
    converted_at(bytes, Budget::default().picture_side)
}

pub fn converted_at(bytes: &[u8], picture_side: u32) -> Baked {
    let budget = Budget {
        large_pictures: LargePictures::Shrink,
        picture_side,
        ..Budget::default()
    };
    let model = convert(bytes, NAME, 60, &budget).unwrap();
    let catalogue = catalogue(None, std::slice::from_ref(&model)).unwrap();
    let pictures = model.pictures.into_iter().map(|p| p.record);
    let records = std::iter::once(model.model).chain(pictures);
    Baked {
        catalogue,
        records: records.map(|r| (digest(&r), r)).collect(),
    }
}

fn baked(bytes: Vec<u8>) -> Baked {
    baked_from(vec![(NAME.into(), bytes)])
}

pub fn baked_from(files: Vec<(String, Vec<u8>)>) -> Baked {
    let input = Inputs {
        root: "models".into(),
        files,
        declared: Vec::new(),
        named: vec![Named {
            path: NAME.into(),
            kind: Kind::Model,
            file: "scene".into(),
            line: 1,
        }],
        hz: 60,
    };
    let b = bake(&input, &Memo::default(), Seeds::default()).unwrap_or_else(|e| panic!("{e:?}"));
    Baked {
        catalogue: b.catalogue,
        records: b
            .records
            .into_iter()
            .map(|(d, r)| (d, r.to_vec()))
            .collect(),
    }
}

#[test]
fn a_converted_upload_draws_as_its_bake_does() {
    let small = upload(256);
    let args = Args {
        count: 1,
        models: 1,
        shadow: false,
    };
    let [ours, theirs, shrunk] =
        [converted(&small), baked(small), converted(&upload(2048))].map(|b| {
            let (sim, view, mut r, _) = setup_baked(args, true, |solids| solids, &b);
            let mut gpu = device::device().expect("model pixel check needs an adapter");
            // A large picture reaches the device over several uploads.
            let uploads = std::iter::from_fn(|| Some(r.upload()));
            let mut frames: Vec<_> = uploads.take_while(|f| !f.commands.is_empty()).collect();
            frames.push(frame(&sim, &view, &mut r, true));
            device::draw(&mut gpu, &frames).remove(0)
        });
    if let Ok(path) = std::env::var("CONVERTED_PICTURE") {
        std::fs::write(path, [&ours[..], &shrunk].concat()).unwrap();
    }
    let lit = |p: &[u8]| {
        p.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] != [0; 3])
            .count()
    };
    assert!(lit(&ours) > 100, "{} lit pixels", lit(&ours));
    assert!(ours == theirs, "the converted model draws another picture");
    // The same four colours at 1,024 pixels, sampled at the same places.
    let far = |a: &u8, b: &u8| a.abs_diff(*b) > 24;
    let differ = shrunk.iter().zip(&ours).filter(|(a, b)| far(a, b)).count();
    assert!(differ < lit(&ours) / 10, "{differ} channels differ");
}
