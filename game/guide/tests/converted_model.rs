//! The guide's `preview` of a creator's GLB, given a model that takes many steps.

use exact_game_3d::{ModelAssets, Solids};
use exact_game_asset::{Shelf, animation::AnimatedModel};
use exact_game_glb::{Budget, Fault, LargePictures, catalogue, convert, digest};
use exact_game_post::Post;
use exact_game_render_core::Renderer;
use exact_gpu_device::Frame;

/// A renderer whose looks can name the upload by `Model::named(name)`. `submit`
/// sends a frame's commands to the GPU, as the host does with the frames it draws.
fn preview(upload: &[u8], name: &str, mut submit: impl FnMut(Frame)) -> Result<Renderer, Fault> {
    let budget = Budget {
        triangles: 100_000,
        picture_bytes: 24 << 20,
        large_pictures: LargePictures::Shrink,
        ..Budget::default()
    };
    let model = convert(upload, name, 60, &budget)?;

    // The catalogue reserves the model's place, so it comes before the renderer.
    let catalogue = catalogue(None, std::slice::from_ref(&model)).unwrap();
    let assets = ModelAssets::new(Shelf::default(), &catalogue).unwrap();
    let record = AnimatedModel::read(&model.model).unwrap();
    // A model with no skin or animation has no rows, and the least capacity is one.
    let rows = (record.node_count() + record.joint_count()).max(1);
    let (solids, animation) = Solids::new().animated_models(assets, 1, rows).unwrap();
    let mut renderer = Renderer::new(Default::default(), 1, 1);
    renderer.add(solids);
    renderer.add(Post::builtins().lit());

    // The model asks for its record first, then for its pictures.
    let pictures = model.pictures.into_iter().map(|picture| picture.record);
    let records: Vec<_> = std::iter::once(model.model).chain(pictures).collect();
    let mut arrival = animation.assets().group("start", 1 << 20).unwrap();
    loop {
        let wanted: Vec<u64> = arrival.wanted().collect();
        if wanted.is_empty() {
            break;
        }
        for id in wanted {
            let record = records.iter().find(|r| digest(r) == id).unwrap();
            arrival.record(id, record.clone()).unwrap();
        }
    }
    // Each step writes at most the bytes given to `group`. Submit what it wrote
    // before the next step, and after the last one too.
    loop {
        let arrived = arrival.step(&mut renderer).unwrap();
        submit(renderer.upload());
        if arrived {
            break;
        }
    }
    Ok(renderer)
}

/// A GLB of `count` corners. No bytes hold them, so glTF puts each at zero.
fn upload(count: u32) -> Vec<u8> {
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":4}}],
        "accessors":[{{"componentType":5126,"count":{count},"type":"VEC3"}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
        "nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}]}}"#
    );
    let json = format!("{json:<width$}", width = json.len().next_multiple_of(4));
    let length = json.len() as u32;
    let words = [0x46546C67, 2, 32 + length, length, 0x4E4F534A];
    let mut glb: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    glb.extend(json.bytes());
    glb.extend([4, 0x004E4942, 0].into_iter().flat_map(u32::to_le_bytes));
    glb
}

/// Each step's writes are submitted before the next step, and the last step's too.
#[test]
fn every_step_of_a_preview_is_submitted() {
    let mut frames = Vec::new();
    let submit = |frame| frames.push(frame);
    let mut renderer = preview(&upload(120_000), "uploads/fox.glb", submit).unwrap();
    let bytes: Vec<_> = frames.iter().map(|frame| frame.bytes.len()).collect();
    println!("{bytes:?}");
    assert!(bytes.len() > 2, "{bytes:?}");
    assert!(frames.iter().all(|frame| !frame.commands.is_empty()));
    assert!(renderer.upload().commands.is_empty(), "a write is left");
}

#[test]
fn the_guide_shows_the_code_tested_here() {
    let guide = include_str!("../SPATIAL.md");
    let (_, section) = guide
        .split_once("\n## Convert a creator's GLB while the game runs\n")
        .unwrap();
    let (_, code) = section.split_once("```rust\n").unwrap();
    let (code, _) = code.split_once("\nlet refused").unwrap();
    assert!(include_str!("converted_model.rs").contains(code));
}
