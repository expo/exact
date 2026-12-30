//! The models the bake's own checks read, as one GLB each.
#![allow(dead_code)]

#[path = "../../../asset-bake/tests/common/encode.rs"]
pub mod encode;
#[path = "../../../asset-bake/tests/models/mod.rs"]
pub mod models;
#[path = "../../../asset-bake/tests/models/skin.rs"]
pub mod skin;

pub const RED: &[u8] = include_bytes!("../../../asset-bake/tests/files/red.jpg");

/// A triangle whose material names each picture as its base colour, and the
/// first also as its normal map.
pub fn pictured(pictures: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (json, mut bin) = models::split(&models::textured("", true));
    let (mut views, mut images) = (String::new(), Vec::new());
    for (i, (mime, bytes)) in pictures.iter().enumerate() {
        views += &format!(
            r#",{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
            bin.len(),
            bytes.len()
        );
        images.push(format!(r#"{{"bufferView":{},"mimeType":"{mime}"}}"#, 5 + i));
        bin.extend(bytes);
    }
    let each = |row: fn(usize) -> String| {
        let rows: Vec<_> = (0..pictures.len()).map(row).collect();
        rows.join(",")
    };
    let json = json
        .replace(
            r#""byteLength":116"#,
            &format!(r#""byteLength":{}"#, bin.len()),
        )
        .replace(
            r#""byteLength":24}]"#,
            &format!(r#""byteLength":24}}{views}]"#),
        )
        .replace(r#"{"uri":""}"#, &images.join(","))
        .replace(
            r#""textures":[{"source":0}]"#,
            &format!(
                r#""textures":[{}]"#,
                each(|i| format!(r#"{{"source":{i}}}"#))
            ),
        )
        .replace(
            r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}"#,
            &each(|i| {
                let normal = if i == 0 {
                    r#","normalTexture":{"index":0}"#
                } else {
                    ""
                };
                format!(
                    r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{i}}}}}{normal}}}"#
                )
            }),
        );
    models::glb(&json, bin)
}

pub fn painted(width: u32, height: u32) -> (&'static str, Vec<u8>) {
    let texels = (0..width * height).flat_map(|i| [i as u8, (i >> 8) as u8, 90, 255]);
    let texels: Vec<u8> = texels.collect();
    ("image/png", encode::rgba_png(width, height, &texels))
}

/// A mesh drawn by three nodes, one of them mirrored.
pub fn instanced() -> Vec<u8> {
    let (json, bin) = models::split(&models::triangle("", ""));
    let json = json
        .replace(
            r#""nodes":[{"mesh":0}]"#,
            r#""nodes":[{"name":"hand","children":[1,2],"mesh":0},{"mesh":0,"scale":[-1,1,1]},{"mesh":0,"translation":[1,2,3]}]"#,
        );
    models::glb(&json, bin)
}

pub fn arm() -> Vec<u8> {
    let (json, bin) = skin::source();
    models::glb(&json, bin)
}

/// Every model converted, by name.
pub fn all() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("triangle.glb", models::triangle("", "")),
        ("float.glb", models::float_colours()),
        ("instanced.glb", instanced()),
        ("painted.glb", pictured(&[painted(2, 2), painted(300, 7)])),
        ("photo.glb", pictured(&[("image/jpeg", RED.to_vec())])),
        ("arm.glb", arm()),
        ("moving.glb", skin::translation(0, false)),
        ("rooted.glb", skin::translation(0, true)),
        ("linear.glb", skin::interpolation(false)),
        ("cubic.glb", skin::interpolation(true)),
    ]
}
