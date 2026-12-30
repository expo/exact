//! KTX2 pictures: what each block decodes to, and what is refused.

mod files;

use exact_game_glb::ktx2::Texture;
use exact_game_glb::{digest, png};

fn decoded(bytes: &[u8], level: u32) -> Result<png::Image, &'static str> {
    let texture = Texture::read(bytes)?;
    // A damaged header may state a size that a budget would refuse.
    if texture.decoding(level) > 1 << 20 {
        return Err("over the budget");
    }
    texture.decode(level)
}

/// The mean difference of each channel, of 255.
fn error(a: &[u8], b: &[u8]) -> [f64; 4] {
    assert_eq!(a.len(), b.len());
    let mut sums = [0; 4];
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        sums[i % 4] += u32::from(a.abs_diff(*b));
    }
    sums.map(|sum| f64::from(sum) * 4.0 / a.len() as f64)
}

#[test]
fn pictures_decode_near_the_painting_they_were_made_of() {
    let painting = files::painting(64);
    for (name, bytes, digests, most) in [
        (
            "ETC1S",
            files::ETC1S,
            [14138081622809721471, 16520099110780513088],
            12.0,
        ),
        (
            "UASTC",
            files::UASTC,
            [13879424228556841857, 17471105186304244071],
            1.2,
        ),
    ] {
        let image = decoded(bytes, 0).unwrap();
        assert_eq!((image.width, image.height), (64, 64));
        let error = error(&image.rgba, &painting);
        println!("{name}: {error:?}");
        assert!(error.iter().all(|e| *e <= most), "{name}: {error:?}");
        // The reference decoder gives the same bytes. The last level is one texel.
        let found = [0, 6].map(|level| digest(&decoded(bytes, level).unwrap().rgba));
        assert_eq!(found, digests, "{name}");
        // The level decoded is the smallest that fills the side to be kept.
        let texture = Texture::read(bytes).unwrap();
        assert_eq!(
            [256, 64, 63, 32, 1].map(|n| texture.level_for(n)),
            [0, 0, 0, 1, 6]
        );
    }
}

/// The colour's slice stands in for the alpha's. Its red and green differ, as an
/// encoder's alpha slice can too.
#[test]
fn etc1s_alpha_is_the_green_of_its_slice() {
    let mut bytes = files::ETC1S.to_vec();
    let global = u32::from_le_bytes(bytes[64..68].try_into().unwrap()) as usize;
    // The first picture's row: its flags, then the offset and length of each slice.
    let row = global + 20;
    bytes.copy_within(row + 4..row + 12, row + 12);
    let image = decoded(&bytes, 0).unwrap();
    let texels = image.rgba.as_chunks::<4>().0;
    assert!(texels.iter().any(|[red, green, ..]| red != green));
    assert!(texels.iter().all(|[_, green, _, alpha]| alpha == green));
}

/// The highest distance a sequence can state is one below what 32 bits hold.
#[test]
fn a_distance_past_every_picture_is_refused() {
    // One sequence without literals: each table has one code, and the offset's is
    // 31, whose 31 more bits are all set under the end mark.
    let block = [0, 1, 0b01_01_01_00, 0, 31, 0, 0xff, 0xff, 0xff, 0xff];
    let mut frame = 0xfd2f_b528u32.to_le_bytes().to_vec();
    // The frame holds 16 bytes: 13 of a plain block, and the shortest match.
    frame.extend([0x20, 16, 13 << 3, 0, 0]);
    frame.extend([0; 13]);
    frame.extend([(block.len() as u8) << 3 | 2 << 1 | 1, 0, 0]);
    frame.extend(block);
    let bytes = files::uastc_zstandard(4, 4, &frame);
    assert_eq!(
        decoded(&bytes, 0).err(),
        Some("its Zstandard data is damaged")
    );
}

/// Eight rows of random blocks of each mode.
#[test]
fn every_uastc_mode_decodes_as_the_reference_does() {
    // Each mode's code and its length in bits, from mode 0.
    let codes = [
        (0x01, 4),
        (0x35, 6),
        (0x1d, 5),
        (0x03, 5),
        (0x13, 5),
        (0x0b, 5),
        (0x1b, 5),
        (0x07, 5),
        (0x17, 5),
        (0x0f, 5),
        (0x02, 3),
        (0x00, 2),
        (0x06, 3),
        (0x1f, 5),
        (0x0d, 5),
        (0x05, 7),
        (0x15, 6),
        (0x25, 6),
        (0x09, 4),
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut block = |(code, length): (u128, u32)| loop {
        let bits = u128::from(random()) << 64 | u128::from(random());
        let block = (bits >> length << length | code).to_le_bytes();
        // A block may name a pattern that does not exist.
        if decoded(&files::uastc(4, 4, &[block]), 0).is_ok() {
            return block;
        }
    };
    let blocks: Vec<_> = (0..8).flat_map(|_| codes).map(&mut block).collect();
    let bytes = files::uastc(76, 32, &blocks);
    assert_eq!(
        digest(&decoded(&bytes, 0).unwrap().rgba),
        7228883657478870094
    );
    // A code of no mode.
    assert!(decoded(&files::uastc(4, 4, &[[0x45; 16]]), 0).is_err());
}

#[test]
fn seeded_damaged_pictures_are_refused_or_read() {
    let plain = files::uastc(16, 16, &[[0x5a; 16]; 16]);
    let check = |name: &str, bytes: &[u8]| {
        for end in (0..bytes.len()).step_by(100) {
            assert!(decoded(&bytes[..end], 0).is_err(), "{name} cut at {end}");
        }
        let mut damaged = bytes.to_vec();
        for at in 0..bytes.len() {
            for change in [0x01, 0x80, 0xff] {
                damaged[at] = bytes[at] ^ change;
                let _ = decoded(&damaged, 0);
            }
            damaged[at] = bytes[at];
        }
    };
    std::thread::scope(|threads| {
        threads.spawn(|| check("ETC1S", files::ETC1S));
        threads.spawn(|| check("UASTC", files::UASTC));
        threads.spawn(|| check("plain", &plain));
    });
}

#[test]
fn a_picture_gltf_does_not_allow_is_refused_by_name() {
    let refused = |bytes: &[u8]| Texture::read(bytes).err().unwrap();
    let whole = files::uastc(8, 8, &[[0; 16]; 4]);
    let changed = |at: usize, to: u8| {
        let mut bytes = whole.clone();
        bytes[at] = to;
        refused(&bytes)
    };
    assert!(Texture::read(&whole).is_ok());
    for (at, to, expected) in [
        (0, 0, "its first twelve bytes are not KTX2's signature"),
        (
            12,
            157,
            "it holds a format for one kind of device, not ETC1S or UASTC",
        ),
        (22, 2, "it is wider or higher than 65536 pixels"),
        (20, 0, "it is not one 2D picture"),
        (28, 1, "it is not one 2D picture"),
        (32, 2, "it is not one 2D picture"),
        (36, 6, "it is not one 2D picture"),
        (40, 5, "it states more levels than its size has"),
        (44, 1, "its supercompression is not one its format has"),
        (88, 48, "a level's length is not its size's"),
        (96, 48, "a level's length is not its size's"),
        (104 + 12, 167, "its colour model is not ETC1S or UASTC"),
        (104 + 15, 1, "its colour is multiplied by its alpha"),
        (104 + 31, 5, "its channels are not red, RGB or RGBA"),
    ] {
        assert_eq!(changed(at, to), expected, "byte {at}");
    }
    for (pair, expected) in [
        (
            &b"KTXorientation\0ru\0"[..],
            "its rows do not run from the top left",
        ),
        (b"KTXswizzle\0rrr1\0", "its channels are not in RGBA order"),
    ] {
        let mut bytes = whole.clone();
        let entry = bytes.len() as u32;
        bytes.extend((pair.len() as u32).to_le_bytes());
        bytes.extend(pair);
        bytes[56..60].copy_from_slice(&entry.to_le_bytes());
        bytes[60..64].copy_from_slice(&(4 + pair.len() as u32).to_le_bytes());
        assert_eq!(refused(&bytes), expected);
    }
}
