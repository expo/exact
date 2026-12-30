//! Hostile files are refused before anything large is allocated, and a file that
//! converts holds what its budget says. This binary's allocator counts the bytes
//! each thread holds.

mod files;

use exact_game_glb::{convert, convert_with_ktx2, Budget, Fault, LargePictures};
use files::encode::{png, png_of_stream, zlib, Deflate, Png};
use files::{models, skin};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counted;

/// The largest block there is, as on a device with little memory.
const MOST: usize = 1 << 30;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
    /// The most bytes the thread may hold.
    static ROOM: Cell<isize> = const { Cell::new(isize::MAX) };
}

fn refuses(layout: Layout) -> bool {
    let after = HELD.try_with(|held| held.get() + layout.size() as isize);
    let room = ROOM.try_with(Cell::get);
    layout.size() > MOST || after.is_ok_and(|after| after > room.unwrap_or(isize::MAX))
}

fn count(bytes: isize) {
    // `try_with`: the thread's own storage may be gone as it ends.
    let _ = HELD.try_with(|held| {
        held.set(held.get() + bytes);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(held.get())));
    });
}

// `realloc` is left to the trait, which holds the old and the new block at once.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if refuses(layout) {
            return std::ptr::null_mut();
        }
        count(layout.size() as isize);
        // SAFETY: the layout is the caller's, passed through unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if refuses(layout) {
            return std::ptr::null_mut();
        }
        count(layout.size() as isize);
        // SAFETY: the layout is the caller's, passed through unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        // SAFETY: `ptr` came from `System` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

/// Runs `work` and gives the most bytes it held.
fn peak<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.with(Cell::get);
    PEAK.with(|p| p.set(before));
    let out = work();
    (out, (PEAK.with(Cell::get) - before) as usize)
}

fn refused(name: &str, bytes: &[u8], budget: &Budget) -> (Fault, usize) {
    let (result, held) = peak(|| convert(bytes, "m.glb", 60, budget));
    (
        result.err().unwrap_or_else(|| panic!("{name} converts")),
        held,
    )
}

fn json(edit: impl Fn(String) -> String) -> Vec<u8> {
    let (json, bin) = models::split(&models::triangle("", ""));
    models::glb(&edit(json), bin)
}

fn repeated(row: &str, count: usize) -> String {
    vec![row; count].join(",")
}

/// A JPEG that states its size and holds no pixel.
fn blank_jpeg(progressive: bool, width: u16, height: u16, factors: &[u8], scans: usize) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    out.extend([1; 64]);
    out.extend([0xff, if progressive { 0xc2 } else { 0xc0 }, 0]);
    out.extend([8 + 3 * factors.len() as u8, 8]);
    out.extend(height.to_be_bytes());
    out.extend(width.to_be_bytes());
    out.push(factors.len() as u8);
    for (i, factor) in factors.iter().enumerate() {
        out.extend([i as u8 + 1, *factor, 0]);
    }
    // One code of one bit in each table: a block with nothing in it.
    for table in [0x00, 0x10] {
        out.extend([0xff, 0xc4, 0, 20, table, 1]);
        out.extend([0; 16]);
    }
    for _ in 0..scans {
        out.extend([
            0xff,
            0xda,
            0,
            6 + 2 * factors.len() as u8,
            factors.len() as u8,
        ]);
        out.extend((0..factors.len()).flat_map(|i| [i as u8 + 1, 0]));
        out.extend([0, if progressive { 0 } else { 63 }, 0, 0]);
    }
    out.extend([0xff, 0xd9]);
    out
}

/// Each file, what its refusal says, and whether that is a budget's.
fn hostile() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let (textual, bin) = models::split(&models::triangle("", ""));
    let mut past = bin.clone();
    past[84..86].copy_from_slice(&3u16.to_le_bytes());
    let mut truncated = models::triangle("", "");
    truncated.pop();
    let zeros = |count: u32| {
        // No buffer view: glTF gives such an accessor zeros, which cost no bytes.
        json(|j| {
            j.replace(
                r#"{"bufferView":3,"componentType":5123,"count":3"#,
                &format!(r#"{{"componentType":5123,"count":{count}"#),
            )
        })
    };
    let bomb = png_of_stream(16_384, 16_384, &zlib(&[0; 64], Deflate::Fixed));
    let picture = |mime: &'static str, bytes: Vec<u8>| files::pictured(&[(mime, bytes)]);
    vec![
        (
            "a billion vertices",
            json(|j| {
                j.replace("\"count\":3", "\"count\":1000000000")
                    .replace(",\"indices\":3", "")
            }),
            "nodes[0].mesh[0]: brings `triangles` to 333333333",
        ),
        (
            "a billion vertices no index names",
            json(|j| j.replacen("\"count\":3", "\"count\":1000000000", 1)),
            "nodes[0].mesh[0]: brings `geometry_bytes` to 360000",
        ),
        (
            "thirty million indices without bytes",
            zeros(30_000_000),
            "meshes[0].primitives[0]: brings `geometry_bytes`, `instance_bytes` and `animation_bytes` to 120000000",
        ),
        (
            "indices read once for each of many undrawn meshes",
            models::glb(
                &textual
                    .replace(
                        r#"{"bufferView":3,"componentType":5123,"count":3"#,
                        r#"{"componentType":5123,"count":30000"#,
                    )
                    .replace(
                        "\"meshes\":[",
                        &format!(
                            "\"meshes\":[{},",
                            repeated(
                                r#"{"primitives":[{"attributes":{"POSITION":0},"indices":3}]}"#,
                                5000
                            )
                        ),
                    )
                    .replace("\"mesh\":0", "\"mesh\":5000"),
                bin.clone(),
            ),
            "].primitives[0]: brings `geometry_bytes`, `instance_bytes` and `animation_bytes` to ",
        ),
        (
            "one mesh drawn by many nodes",
            json(|j| {
                let roots: Vec<_> = (0..4000).map(|i| i.to_string()).collect();
                j.replace(
                    "\"count\":3,\"type\":\"SCALAR\"",
                    "\"count\":3000,\"type\":\"SCALAR\"",
                )
                .replace("{\"mesh\":0}", &repeated("{\"mesh\":0}", 4000))
                .replace(
                    "\"scenes\":[{\"nodes\":[0]",
                    &format!("\"scenes\":[{{\"nodes\":[{}]", roots.join(",")),
                )
            }),
            "brings `triangles` to 501000",
        ),
        (
            "a picture bomb",
            picture("image/png", bomb),
            "images[0]: brings `picture_side` to 16384",
        ),
        (
            "a JPEG bomb",
            picture(
                "image/jpeg",
                blank_jpeg(true, 65_000, 65_000, &[0x11; 3], 1),
            ),
            "images[0]: brings `picture_side` to 65000",
        ),
        (
            "a JPEG of many scans",
            picture("image/jpeg", blank_jpeg(true, 1024, 1024, &[0x11; 3], 300)),
            "images[0]: JPEG has more than 256 scans",
        ),
        (
            "a node that is its own child",
            models::triangle("", ",\"children\":[0]"),
            "nodes[0]: node has a cycle or more than one parent",
        ),
        (
            "a cycle of two nodes",
            json(|j| {
                j.replace(
                    "{\"mesh\":0}",
                    "{\"mesh\":0,\"children\":[1]},{\"children\":[0]}",
                )
            }),
            "nodes[0]: node has a cycle or more than one parent",
        ),
        (
            "a child named many times",
            models::triangle("", &format!(",\"children\":[{}]", repeated("0", 100_000))),
            "node edges exceed a tree",
        ),
        (
            "an index out of range",
            models::glb(&textual, past),
            "indices[0]: 3 is past the 3 vertices",
        ),
        (
            "a truncated chunk",
            truncated,
            "GLB declared length differs from its bytes",
        ),
        (
            "JSON of many small values",
            json(|j| {
                j.replace(
                    "\"materials\"",
                    &format!("\"extras\":[{}],\"materials\"", repeated("[0]", 300_000)),
                )
            }),
            "JSON: brings `document_bytes` to 16777217",
        ),
        (
            "many nodes",
            json(|j| j.replace("{\"mesh\":0}", &repeated("{}", 60_000))),
            "nodes: brings `nodes` to 60000",
        ),
    ]
}

#[test]
fn seeded_hostile_files_are_refused_before_a_large_allocation() {
    for (name, bytes, expected) in hostile() {
        let budget = Budget::default();
        // The parsed JSON is the one thing held that grows with the file.
        let (fault, held) = refused(name, &bytes, &budget);
        assert!(fault.message.contains(expected), "{name}: {fault:?}");
        let allowed = budget.document_bytes * 3 / 2 + (64 << 10);
        let small = (64 << 10) + 40 * bytes.len();
        println!("{name}: {held} bytes held for a file of {}", bytes.len());
        assert!(
            held < allowed.min(small),
            "{name}: held {held} for {}",
            bytes.len()
        );
    }
}

/// A tight field holds what it counts, however much the other fields allow.
#[test]
fn a_tight_field_holds_its_own_memory() {
    let text = json(|j| {
        let long = "a".repeat(8 << 20);
        j.replace(
            "\"materials\"",
            &format!("\"extras\":\"{long}\",\"materials\""),
        )
    });
    let tight = Budget {
        document_bytes: 64 << 10,
        ..Budget::default()
    };
    let (fault, held) = refused("a long string", &text, &tight);
    assert!(fault.message.contains("`document_bytes`"), "{fault:?}");
    assert!(held < 128 << 10, "a long string: {held}");

    // A sampler no channel names, whose times have no bytes in the file.
    let (text, bin) = skin::source();
    let times = r#""VEC4"},{"componentType":5126,"count":2000000,"type":"SCALAR"}]"#;
    let at = text.rfind("\"VEC4\"").unwrap();
    let end = at + text[at..].find(']').unwrap() + 1;
    let text = format!("{}{times}{}", &text[..at], &text[end..]);
    let sampler = r#""LINEAR"},{"input":8,"output":7}"#;
    let at = text.find("\"LINEAR\"").unwrap();
    let end = at + text[at..].find('}').unwrap() + 1;
    let text = format!("{}{sampler}{}", &text[..at], &text[end..]);
    let tight = Budget {
        animation_bytes: 4 << 10,
        ..Budget::default()
    };
    let (fault, held) = refused("an unused sampler", &models::glb(&text, bin), &tight);
    assert!(
        fault
            .message
            .contains("samplers[1]: brings `animation_bytes` to "),
        "{fault:?}"
    );
    assert!(held < 128 << 10, "an unused sampler: {held}");
}

/// Shrinking lets a large side through, so the decoder's own memory is counted.
#[test]
fn a_decoder_is_refused_or_holds_what_was_counted() {
    let shrink = Budget {
        large_pictures: LargePictures::Shrink,
        ..Budget::default()
    };
    let bomb = png_of_stream(16_384, 16_384, &zlib(&[0; 64], Deflate::Fixed));
    let bomb = files::pictured(&[("image/png", bomb)]);
    let (fault, held) = refused("png", &bomb, &shrink);
    assert!(
        fault
            .message
            .contains("images[0]: brings `decode_bytes` to "),
        "{fault:?}"
    );
    assert!(held < 1 << 20, "{held}");

    let deep = |width: u32, height: u32| {
        let samples: Vec<_> = (0..width * height * 4).map(|i| i as u16).collect();
        let deep = png(&Png {
            width,
            height,
            colour: 6,
            depth: 16,
            samples: &samples,
            palette: &[],
            trns: None,
            deflate: Deflate::Dynamic,
        });
        ("image/png", deep)
    };
    let mut pictures = vec![
        // In one long row, the filter's and the resampler's rows count too.
        files::painted(1 << 18, 1),
        deep(1 << 18, 1),
        deep(1024, 1024),
        files::painted(2048, 1024),
        files::painted(1, 1),
        files::painted(1024, 1024),
        ("image/jpeg", files::RED.to_vec()),
    ];
    // Every sampling a frame may state, for one, three and four channels.
    for progressive in [false, true] {
        for first in [0x11, 0x12, 0x14, 0x21, 0x22, 0x24, 0x41, 0x42, 0x44] {
            for factors in [
                &[first][..],
                &[first, 0x11, 0x11],
                &[first; 3],
                &[first, 0x11, 0x11, first],
                &[0x11, first, 0x11],
            ] {
                pictures.push(("image/jpeg", blank_jpeg(progressive, 500, 400, factors, 1)));
            }
        }
    }
    let mut files: Vec<_> = (pictures.iter())
        .map(|picture| files::pictured(std::slice::from_ref(picture)))
        .collect();
    let wide = files::uastc(1024, 1024, &vec![[0; 16]; 256 * 256]);
    let runs = files::uastc_runs(1024, 1024);
    // Its texels and their first halving hold more than the file's blocks do.
    let large = files::uastc(2048, 2048, &vec![[0; 16]; 512 * 512]);
    files.extend(
        [files::ETC1S, files::UASTC, &wide, &runs, &large].map(|ktx2| files::basisu(&[ktx2])),
    );
    // Whether a file was decoded.
    let within = |bytes: &[u8], encoding| {
        let decode = |budget: &Budget| match encoding {
            Some(format) => exact_game_glb::convert_encoded(bytes, "m.glb", 60, budget, format),
            None => convert_with_ktx2(bytes, "m.glb", 60, budget),
        };
        // Kept small, so that a frame's decoding holds more than its mips.
        let shrink = Budget {
            picture_side: 256,
            ..shrink
        };
        let none = Budget {
            decode_bytes: 0,
            ..shrink
        };
        let Err(fault) = decode(&none) else {
            panic!("decoded with no memory");
        };
        let Some(counted) = fault.message.split("`decode_bytes` to ").nth(1) else {
            // The header itself is refused.
            assert_eq!(fault.id, "A-model-picture");
            return false;
        };
        let counted: usize = counted.split(',').next().unwrap().parse().unwrap();
        let enough = Budget {
            decode_bytes: counted as u64,
            ..shrink
        };
        let (result, held) = peak(|| decode(&enough));
        // Two records, for colour and data, are beside what decoding holds.
        let records = result
            .iter()
            .flat_map(|m| &m.pictures)
            .map(|p| p.record.len());
        let records: usize = records.sum();
        assert!(
            held <= counted + records + (64 << 10),
            "{held} for {counted} and {records}"
        );
        result.is_ok()
    };
    let decoded: usize = std::thread::scope(|threads| {
        let parts = files.chunks(files.len().div_ceil(8));
        let parts: Vec<_> = parts
            .map(|part| threads.spawn(|| part.iter().filter(|f| within(f, None)).count()))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!(decoded >= 8, "{decoded}");
    use exact_game_asset::model_picture::Encoding;
    let bytes = files::basisu(&[files::UASTC]);
    for encoding in [Encoding::Astc4x4, Encoding::Bc7] {
        assert!(within(&bytes, Some(encoding)));
    }
}

/// A caller may allow more than the memory there is.
#[test]
fn a_ktx2_past_the_memory_there_is_is_refused() {
    let budget = Budget {
        large_pictures: LargePictures::Shrink,
        decode_bytes: u64::MAX,
        ..Budget::default()
    };
    let bytes = files::basisu(&[&files::uastc_runs(32_768, 16_384)]);
    let fault = convert_with_ktx2(&bytes, "m.glb", 60, &budget).unwrap_err();
    assert_eq!(
        fault.message,
        "images[0]: KTX2: it has more pixels than memory has room for"
    );
}

/// The texels fit, and the blocks that a Zstandard frame unpacks to do not.
#[test]
fn a_ktx2_whose_blocks_do_not_fit_beside_its_texels_is_refused() {
    let bytes = files::uastc_runs(2048, 2048);
    let texture = exact_game_glb::ktx2::Texture::read(&bytes).unwrap();
    let texels = 2048 * 2048 * 4;
    ROOM.with(|room| room.set(HELD.with(Cell::get) + texels + (1 << 20)));
    let refused = texture.decode(0).err();
    ROOM.with(|room| room.set(isize::MAX));
    assert_eq!(refused, Some("it has more pixels than memory has room for"));
}

/// A KTX2 states its sizes and lengths itself. Whatever it says, and wherever it
/// is cut, converting holds no more than the budget and the picture's records.
#[test]
fn seeded_damaged_ktx2s_hold_no_more_than_the_budget() {
    let budget = Budget {
        picture_side: 256,
        large_pictures: LargePictures::Shrink,
        decode_bytes: 1 << 20,
        ..Budget::default()
    };
    let converted = move |ktx2: &[u8]| {
        let bytes = files::basisu(&[ktx2]);
        let (result, held) = peak(|| convert_with_ktx2(&bytes, "m.glb", 60, &budget));
        let records = result.iter().flat_map(|m| &m.pictures);
        let records: usize = records.map(|p| p.record.len()).sum();
        let most = budget.decode_bytes as usize + records + (64 << 10);
        assert!(held <= most, "{held} for {most}");
        result
    };
    std::thread::scope(|threads| {
        for whole in [files::ETC1S, files::UASTC] {
            threads.spawn(move || {
                for end in (12..whole.len()).step_by(100) {
                    let fault = converted(&whole[..end]).expect_err("a refusal");
                    assert_eq!(fault.id, "A-model-picture", "cut at {end}: {fault:?}");
                }
            });
            // Every byte of the headers, then a sample of the data.
            let places: Vec<_> = (12..320).chain((320..whole.len()).step_by(97)).collect();
            for places in places.chunks(64) {
                let places = places.to_vec();
                threads.spawn(move || {
                    for at in places {
                        let mut bytes = whole.to_vec();
                        bytes[at] ^= [0x01, 0x80, 0xff][at % 3];
                        let _ = converted(&bytes);
                    }
                });
            }
        }
    });
}

/// A square of `side` by `side` quads, drawn `nodes` times.
fn grid(side: u32, nodes: usize) -> Vec<u8> {
    let mut bin = Vec::new();
    for i in 0..(side + 1) * (side + 1) {
        for f in [
            (i % (side + 1)) as f32,
            (i / (side + 1)) as f32,
            0.0,
            0.0,
            0.0,
            1.0,
        ] {
            bin.extend(f.to_le_bytes());
        }
    }
    let vertices = bin.len();
    for i in 0..side * side {
        let at = i / side * (side + 1) + i % side;
        for corner in [
            at,
            at + 1,
            at + side + 1,
            at + 1,
            at + side + 2,
            at + side + 1,
        ] {
            bin.extend(corner.to_le_bytes());
        }
    }
    let (count, corners) = ((side + 1) * (side + 1), side * side * 6);
    let roots: Vec<_> = (0..nodes).map(|i| i.to_string()).collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteLength":{vertices},"byteStride":24}},{{"buffer":0,"byteOffset":{vertices},"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{count},"type":"VEC3"}},{{"bufferView":0,"byteOffset":12,"componentType":5126,"count":{count},"type":"VEC3"}},{{"bufferView":1,"componentType":5125,"count":{corners},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2}}]}}],"nodes":[{}],"scenes":[{{"nodes":[{}]}}]}}"#,
        bin.len(),
        bin.len() - vertices,
        repeated("{\"mesh\":0}", nodes),
        roots.join(","),
    );
    models::glb(&json, bin)
}

#[test]
fn converting_holds_a_stated_multiple_of_the_record() {
    let (json, bin) = skin::source();
    let arm = models::glb(&json, bin);
    for (name, bytes) in [("grid", grid(200, 4)), ("one", grid(400, 1)), ("arm", arm)] {
        let (model, held) = peak(|| convert(&bytes, "m.glb", 60, &Budget::default()));
        let record = model.unwrap().model.len();
        println!("{name}: {held} bytes held for a record of {record}");
        assert!(
            held <= 3 * record + (64 << 10),
            "{name}: {held} for {record}"
        );
    }
}
