//! The models the bake's own checks read, as one GLB each.
#![allow(dead_code)]

#[path = "../../../asset-bake/tests/common/encode.rs"]
pub mod encode;
#[path = "../../../asset-bake/tests/models/mod.rs"]
pub mod models;
#[path = "../../../asset-bake/tests/models/skin.rs"]
pub mod skin;

pub const RED: &[u8] = include_bytes!("../../../asset-bake/tests/files/red.jpg");

/// `painting(64)` in ETC1S under BasisLZ, and in UASTC under Zstandard, each
/// with alpha and all its mips. The Basis Universal encoder, version 3.0, wrote them.
pub const ETC1S: &[u8] = &unhex::<2439>(include_bytes!("etc1s.ktx2.hex"));
pub const UASTC: &[u8] = &unhex::<3719>(include_bytes!("uastc-zstd.ktx2.hex"));

/// The `N` bytes that lines of hexadecimal text hold.
const fn unhex<const N: usize>(text: &[u8]) -> [u8; N] {
    let (mut bytes, mut at, mut digits) = ([0; N], 0, 0);
    while at < text.len() {
        if let Some(digit) = (text[at] as char).to_digit(16) {
            bytes[digits / 2] = bytes[digits / 2] << 4 | digit as u8;
            digits += 1;
        }
        at += 1;
    }
    assert!(digits == 2 * N);
    bytes
}

/// A disc on two ramps, opaque inside the disc and on a third ramp outside it.
pub fn painting(side: u32) -> Vec<u8> {
    let texel = |i: u32| {
        let (x, y) = (i % side, i / side);
        let from_middle = [x, y].map(|n| (2 * n).abs_diff(side).pow(2));
        let disc = from_middle[0] + from_middle[1] < side * side / 2;
        let ramp = |n: u32, last: u32| (n * 255 / last) as u8;
        let alpha = ramp(x + y, 2 * (side - 1));
        [
            ramp(x, side - 1),
            ramp(y, side - 1),
            if disc { 220 } else { 40 },
            if disc { 255 } else { alpha },
        ]
    };
    (0..side * side).flat_map(texel).collect()
}

/// A KTX2 of one level in UASTC with alpha, not supercompressed.
pub fn uastc(width: u32, height: u32, blocks: &[[u8; 16]]) -> Vec<u8> {
    let (descriptor, data, length) = (104u32, 160u64, 16 * blocks.len() as u64);
    let mut out = exact_game_glb::ktx2::SIGNATURE.to_vec();
    let words = |out: &mut Vec<u8>, words: &[u32]| {
        out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    };
    words(&mut out, &[0, 1, width, height, 0, 0, 1, 1, 0]);
    words(&mut out, &[descriptor, 44, 0, 0, 0, 0, 0, 0]);
    out.extend([data, length, length].iter().flat_map(|n| n.to_le_bytes()));
    // One sample of 128 bits, whose channel is RGBA, in linear UASTC of 4 x 4 texels.
    words(
        &mut out,
        &[44, 0, 40 << 16 | 2, 166 | 1 << 8 | 1 << 16, 3 | 3 << 8],
    );
    words(&mut out, &[16, 0, 127 << 16 | 3 << 24, 0, 0, u32::MAX]);
    out.resize(data as usize, 0);
    out.extend(blocks.as_flattened());
    out
}

/// [`uastc`] with every byte zero, under Zstandard: a frame of 128 KiB runs.
pub fn uastc_runs(width: u32, height: u32) -> Vec<u8> {
    let length = width.div_ceil(4) * height.div_ceil(4) * 16;
    let mut frame = 0xfd2f_b528u32.to_le_bytes().to_vec();
    frame.push(0xa0);
    frame.extend(length.to_le_bytes());
    let mut left = length;
    while left > 0 {
        let run = left.min(128 << 10);
        left -= run;
        let header = run << 3 | 1 << 1 | u32::from(left == 0);
        frame.extend(&header.to_le_bytes()[..3]);
        frame.push(0);
    }
    uastc_zstandard(width, height, &frame)
}

/// [`uastc`] with its blocks in a Zstandard frame.
pub fn uastc_zstandard(width: u32, height: u32, frame: &[u8]) -> Vec<u8> {
    let length = u64::from(width.div_ceil(4) * height.div_ceil(4) * 16);
    let mut out = uastc(width, height, &[]);
    out[44] = 2;
    out[88..96].copy_from_slice(&(frame.len() as u64).to_le_bytes());
    out[96..104].copy_from_slice(&length.to_le_bytes());
    out.extend(frame);
    out
}

/// [`pictured`] for KTX2s, which its textures name as `KHR_texture_basisu` does.
pub fn basisu(pictures: &[&[u8]]) -> Vec<u8> {
    let pictures: Vec<_> = (pictures.iter())
        .map(|bytes| ("image/ktx2", bytes.to_vec()))
        .collect();
    let (mut json, bin) = models::split(&pictured(&pictures));
    for i in 0..pictures.len() {
        json = json.replace(
            &format!(r#"{{"source":{i}}}"#),
            &format!(r#"{{"extensions":{{"KHR_texture_basisu":{{"source":{i}}}}}}}"#),
        );
    }
    let required = r#"{"extensionsRequired":["KHR_texture_basisu"],"#;
    models::glb(&json.replacen('{', required, 1), bin)
}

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
