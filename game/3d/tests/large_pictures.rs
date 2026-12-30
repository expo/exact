//! A map's detail at 2,048 pixels: drawn where the game asks for it, and drawn at
//! 1,024 on a device that cannot hold it.
use crate::converted_models::{baked_from, converted_at};
use crate::device;
use crate::model_scene::{encode, files, frame, setup_assets, Args, Baked};
use exact_game_3d::ModelAssets;
use exact_game_asset::Shelf;

const NAME: &str = "model-0.glb";

/// Three triangles side by side, each four texels of a 2,048 px picture wide. The
/// first has a picture of black and white columns one texel wide, the second a
/// small green picture, and the third the columns as its metal.
pub fn upload() -> Vec<u8> {
    let columns = encode::png(&encode::Png {
        width: 2048,
        height: 2048,
        colour: 0,
        depth: 1,
        samples: &[0, 1].repeat(2048 * 1024),
        palette: &[],
        trns: None,
        deflate: encode::Deflate::Fixed,
    });
    let pictures = [
        columns,
        encode::rgba_png(8, 8, &[0, 255, 0, 255].repeat(64)),
    ];
    let (json, mut bin) = files::split(&files::textured("", true));
    for uv in bin[92..116].as_chunks_mut::<4>().0 {
        *uv = (f32::from_le_bytes(*uv) / 512.0).to_le_bytes();
    }
    let mut views = String::from(r#""byteLength":24}"#);
    for png in &pictures {
        let (at, length) = (bin.len(), png.len());
        views += &format!(r#",{{"buffer":0,"byteOffset":{at},"byteLength":{length}}}"#);
        bin.extend(png);
    }
    let (_, mesh) = json.split_once(r#""meshes":["#).unwrap();
    let mesh = mesh[..mesh.find("]}").unwrap() + 2].to_owned();
    let meshes: Vec<_> = (0..3)
        .map(|i| mesh.replace(r#""material":0"#, &format!(r#""material":{i}"#)))
        .collect();
    let json = json
        .replace(&mesh, &meshes.join(","))
        .replace(r#""byteLength":24}"#, &views)
        .replace(
            r#""byteLength":116"#,
            &format!(r#""byteLength":{}"#, bin.len()),
        )
        .replace(
            r#"{"uri":""}"#,
            r#"{"bufferView":5,"mimeType":"image/png"},{"bufferView":6,"mimeType":"image/png"}"#,
        )
        .replace(r#"[{"source":0}]"#, r#"[{"source":0},{"source":1}]"#)
        .replace(
            r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}"#,
            r#"{"pbrMetallicRoughness":{"metallicFactor":0,"baseColorTexture":{"index":0}}},
               {"pbrMetallicRoughness":{"metallicFactor":0,"baseColorTexture":{"index":1}}},
               {"pbrMetallicRoughness":{"baseColorFactor":[0.1,0.1,0.1,1],"metallicRoughnessTexture":{"index":0}}}"#,
        )
        .replace(
            r#""nodes":[{"mesh":0}]"#,
            r#""nodes":[{"mesh":0},{"mesh":1,"translation":[1.2,0,0]},{"mesh":2,"translation":[2.4,0,0]}]"#,
        )
        .replace(r#""scenes":[{"nodes":[0]}]"#, r#""scenes":[{"nodes":[0,1,2]}]"#);
    files::glb(&json, bin)
}

/// The picture of `b` within `limit` bytes, and how many pictures were made smaller.
fn drawn(b: &Baked, limit: u64) -> (Vec<u8>, u32) {
    let args = Args {
        count: 1,
        models: 1,
        shadow: false,
    };
    let assets = ModelAssets::with_limit(Shelf::default(), &b.catalogue, Default::default(), limit);
    let (sim, view, mut r, assets) = setup_assets(args, true, |s| s, b, assets.unwrap());
    let mut gpu = device::device().expect("model pixel check needs an adapter");
    let uploads = std::iter::from_fn(|| Some(r.upload()));
    let mut frames: Vec<_> = uploads.take_while(|f| !f.commands.is_empty()).collect();
    frames.push(frame(&sim, &view, &mut r, true));
    (
        device::draw(&mut gpu, &frames).remove(0),
        assets.shrunk_pictures(),
    )
}

/// The changes between light and dark along a row through each triangle.
fn changes(pixels: &[u8]) -> [usize; 3] {
    // The left edges of the triangles, and a row near their feet, in pixels.
    [17, 38, 59].map(|left| {
        let row: Vec<_> = (left..left + 14)
            .map(|x| pixels[(38 * 96 + x) * 4 + 1])
            .collect();
        row.windows(2).filter(|w| w[0].abs_diff(w[1]) > 20).count()
    })
}

#[test]
fn a_fine_pattern_is_drawn_at_2048_pixels_and_lost_at_1024() {
    let bytes = upload();
    let large = converted_at(&bytes, 2048);
    let baked = baked_from(vec![
        (NAME.into(), bytes.clone()),
        (format!("{NAME}.import"), b"picture-side 2048".to_vec()),
    ]);
    assert!(large.catalogue == baked.catalogue);
    let (fine, shrunk) = drawn(&large, u64::MAX);
    assert_eq!(shrunk, 0);
    let (usual, _) = drawn(&converted_at(&bytes, 1024), u64::MAX);
    let (fallen, shrunk) = drawn(&large, 40 << 20);
    assert_eq!(shrunk, 2, "the columns, as colour and as metal");
    if let Ok(path) = std::env::var("LARGE_PICTURE") {
        std::fs::write(path, [&fine[..], &usual, &fallen].concat()).unwrap();
    }
    let [colour, small, metal] = changes(&fine);
    assert!(colour >= 3 && metal >= 3, "{colour} and {metal} edges");
    assert_eq!(small, 0);
    assert_eq!(changes(&usual), [0; 3]);
    assert!(
        fallen == usual,
        "the second level is not the 1,024 px picture"
    );
    // The small green picture is the same beside either.
    let middle = |p: &[u8]| p[(38 * 96 + 42) * 4..][..4].to_vec();
    assert_eq!(middle(&fine), middle(&usual));
    let [red, green, blue, _] = middle(&fine)[..] else {
        unreachable!()
    };
    assert!(green > 100 && red < 40 && blue < 40, "{red} {green} {blue}");
}
