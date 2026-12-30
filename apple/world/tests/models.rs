//! The upload worker reaches the mounted preview through its Apple session.
#[path = "../../../game/glb/tests/files/mod.rs"]
mod files;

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

#[test]
fn mounted_preview_answers_after_encoding_and_returns_the_place() {
    let row = WorldRow {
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
    };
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
    let bundle = |bytes: Vec<u8>| {
        convert(&bytes, "triangle.glb", 60, &Budget::default())
            .unwrap()
            .bundle()
            .unwrap()
    };
    let triangle = bundle(files::pictured(&[files::painted(2, 2)]));
    let large = bundle(files::instanced());
    let mut stream = triangle.as_slice();
    assert!(models.read_model("stage", &mut stream, 8).is_err());
    assert_eq!(stream.len(), triangle.len() - 9);
    let load = |place, bytes: &[u8]| {
        models
            .read_model(place, bytes, bytes.len())
            .unwrap()
            .recv_timeout(timeout)
            .unwrap()
    };
    assert_eq!(load("stage", &triangle), Ok(true));
    assert!(load("stage", &[0]).unwrap_err().starts_with("E0533:"));
    assert!(load("stage", &large).unwrap_err().starts_with("E0532:"));
    // The sole texture layer stays occupied through both refusals.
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
