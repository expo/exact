//! The upload worker reaches the mounted preview through its Apple session.
use exact_apple_world::{AppleWindow, RenderedWorld, Sides, WorldRow, WorldSession};
use exact_game_3d::{LateModels, ModelAssets, Solids};
use exact_game_asset::{catalogue, Shelf};
use exact_game_core::{data, Identity, ViewId};
use exact_game_glb::{convert, Budget};
use exact_game_host::ViewFacts;
use exact_game_hosted::HostedWorld;
use exact_game_model_preview::{Args, Preview, STAGE};
use exact_game_post::Post;
use exact_game_session::{Origin, Session};
use std::sync::Arc;
use std::time::Duration;

fn preview_row() -> WorldRow {
    WorldRow {
        surface: "preview",
        saves: false,
        make: |_, kept, at, sides| {
            let mut session = Session::new(0, 1);
            session
                .make(|| {
                    Ok(Origin::of::<Preview>(
                        Identity::default(),
                        data::encode(&Args {}),
                        1,
                        |renderer| {
                            renderer.add(Post::builtins().lit());
                            renderer.light(ViewId(0));
                        },
                    ))
                })
                .unwrap();
            let uploads = session
                .reserve(|renderer| {
                    let assets =
                        ModelAssets::new(Shelf::default(), &catalogue::write(0, [0; 2], &[], &[]))?
                            .reserve(LateModels {
                                places: vec![STAGE, exact_game_asset::Model::named("other")],
                                colour_layers: [1, 0, 0, 0],
                                data_layers: [1, 0, 0, 0],
                                vertices: 3,
                                triangles: 1,
                                parts: 1,
                                ..LateModels::default()
                            })?;
                    let mut solids = Solids::new();
                    solids.models(assets.clone());
                    renderer.add(solids);
                    Ok(assets)
                })
                .unwrap();
            let mut world = HostedWorld::new(session, None)?;
            sides.install_models(&mut world, uploads)?;
            RenderedWorld::from_hosted(world, sides, kept, at)
        },
    }
}

#[test]
fn mounted_preview_answers_after_encoding_and_returns_the_place() {
    let row = preview_row();
    let (wake, events) = std::sync::mpsc::channel();
    let sides = Sides::new(Arc::new(move || {
        let _ = wake.send(());
    }));
    let preview = WorldSession::start_row_with(
        &row,
        AppleWindow::Headless,
        ViewFacts {
            points: [96., 64.],
            scale: 1.,
            safe: [0.; 4],
        },
        sides,
        None,
    )
    .unwrap();
    let timeout = Duration::from_secs(10);
    while !preview.ready() {
        assert!(!preview.ended(), "{:?}", preview.refusal());
        events.recv_timeout(timeout).unwrap();
    }
    let models = preview.models().unwrap();
    let triangle = bundle(false);
    let large = bundle(true);
    let load = |place, bytes: &[u8]| {
        models
            .read_model(place, bytes, bytes.len())
            .unwrap()
            .recv_timeout(timeout)
            .unwrap()
    };
    assert_eq!(load("stage", &triangle), Ok(true));
    let mut stream = triangle.as_slice();
    assert!(models.read_model("stage", &mut stream, 8).is_err());
    assert_eq!(stream.len(), triangle.len() - 9);
    struct Offline;
    impl std::io::Read for Offline {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("offline"))
        }
    }
    let broken = std::io::Read::chain(&triangle[..8], Offline);
    let why = models.read_model("stage", broken, 8).unwrap_err().0;
    assert!(why.contains("offline") && why.contains("retry"), "{why}");
    assert!(load("stage", &[0]).unwrap_err().starts_with("E0533:"));
    assert!(load("stage", &large).unwrap_err().starts_with("E0532:"));
    // The sole texture layer stays occupied through every refusal.
    let full = load("other", &triangle).unwrap_err();
    assert!(
        full.starts_with("E0532:") && full.contains("layers"),
        "{full}"
    );
    assert_eq!(
        models
            .unload_model("stage")
            .unwrap()
            .recv_timeout(timeout)
            .unwrap(),
        Ok(false)
    );
    assert_eq!(load("other", &triangle), Ok(true));
    assert!(preview.pictures() > 0);
    drop(preview);
    assert!(models.unload_model("stage").is_err());
}

// A second instance exceeds the reservation of one triangle.
fn bundle(twice: bool) -> Vec<u8> {
    const RED_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
        0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0,
        3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let nodes = if twice { "0,1" } else { "0" };
    let json = format!(
        r#"{{
        "asset":{{"version":"2.0"}},
        "buffers":[{{"byteLength":{}}}],
        "bufferViews":[{{"buffer":0,"byteLength":36}},
                       {{"buffer":0,"byteOffset":36,"byteLength":24}},
                       {{"buffer":0,"byteOffset":60,"byteLength":{}}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                     {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}],
        "images":[{{"bufferView":2,"mimeType":"image/png"}}],
        "textures":[{{"source":0}}],
        "materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":0}}]}}],
        "nodes":[{{"mesh":0}},{{"mesh":0}}],"scenes":[{{"nodes":[{nodes}]}}]
    }}"#,
        60 + RED_PNG.len(),
        RED_PNG.len()
    );
    let json = format!("{json:<width$}", width = json.len().next_multiple_of(4));
    let bin = (60 + RED_PNG.len()).next_multiple_of(4) as u32;
    let len = json.len() as u32;
    let header = [0x46546C67, 2, 28 + len + bin, len, 0x4E4F534A];
    let mut bytes: Vec<u8> = header.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.extend(json.bytes());
    bytes.extend([bin, 0x004E4942].into_iter().flat_map(u32::to_le_bytes));
    let corners = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let uv = [0., 0., 1., 0., 0., 1.];
    bytes.extend(corners.into_iter().chain(uv).flat_map(f32::to_le_bytes));
    bytes.extend(RED_PNG);
    bytes.resize(header[2] as usize, 0);
    convert(&bytes, "triangle.glb", 60, &Budget::default())
        .unwrap()
        .bundle()
        .unwrap()
}

#[test]
fn canvas_worker_owns_each_stream_and_answer() {
    use exact_apple_world::ffi::{models::*, *};
    use std::sync::mpsc::Sender;
    extern "C" fn wake(context: usize) {
        let events = unsafe { &*(context as *const Sender<()>) };
        let _ = events.send(());
    }
    extern "C" fn release(context: usize) {
        drop(unsafe { Box::from_raw(context as *mut Sender<()>) });
    }
    extern "C" fn answer(context: usize, shown: bool, error: *const u8, len: usize) {
        let results = unsafe { &mut *(context as *mut Vec<Result<bool, String>>) };
        results.push(if error.is_null() {
            Ok(shown)
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(error, len) };
            Err(String::from_utf8(bytes.to_vec()).unwrap())
        });
    }
    let (signal, events) = std::sync::mpsc::channel::<()>();
    let triangle = bundle(false);
    // The mount owns signal until release. Each finish borrows results synchronously.
    unsafe {
        let canvas = mount_in(
            &[preview_row()],
            Some("preview"),
            None,
            std::ptr::null_mut(),
            [96, 64],
            1.,
            Box::into_raw(Box::new(signal)) as usize,
            Some(wake),
            Some(release),
        );
        let begin = |limit| exact_world_model_begin(canvas, b"stage".as_ptr(), 5, limit);
        let first = loop {
            let request = begin(triangle.len());
            if !request.is_null() {
                break request;
            }
            assert!(!exact_world_ended(canvas));
            events.recv_timeout(Duration::from_secs(10)).unwrap();
        };
        let begin = |limit| {
            let request = begin(limit);
            assert!(!request.is_null());
            request
        };
        let mut results: Vec<Result<bool, String>> = vec![];
        let context = &mut results as *mut _ as usize;
        assert!(exact_world_model_append(first, triangle.as_ptr(), 8));
        let second = begin(triangle.len());
        exact_world_model_cancel(first);
        for chunk in triangle.chunks(4096) {
            assert!(exact_world_model_append(
                second,
                chunk.as_ptr(),
                chunk.len()
            ));
        }
        exact_world_model_finish(second, true, context, answer);
        let bad = begin(8);
        assert!(exact_world_model_append(bad, triangle.as_ptr(), 8));
        exact_world_model_finish(bad, true, context, answer);
        let over = begin(8);
        assert!(exact_world_model_append(over, triangle.as_ptr(), 8));
        assert!(!exact_world_model_append(over, triangle.as_ptr(), 1));
        exact_world_model_finish(over, true, context, answer);
        exact_world_model_finish(begin(0), false, context, answer);
        let stale = begin(0);
        exact_world_close(canvas);
        exact_world_model_finish(stale, false, context, answer);
        assert_eq!(results.len(), 5);
        assert_eq!(results[0], Ok(true));
        assert!(results[1].as_ref().unwrap_err().starts_with("E0533:"));
        assert!(results[2].as_ref().unwrap_err().contains("8 bytes"));
        assert_eq!(results[3], Ok(false));
        assert!(results[4].as_ref().unwrap_err().contains("closed"));
    }
}
