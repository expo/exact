//! Game frames on the OpenGL ES executor against the Vulkan one. Each device loads the bundle that
//! a build bakes for it and gets the same commands.
#![cfg(target_os = "linux")]

#[path = "../../../3d/tests/animation_scene/mod.rs"]
mod arm;
#[path = "frames/scenes.rs"]
#[allow(dead_code)]
mod scenes;

use exact_game_core::{Settings, Sim, Size, View, ViewId};
use exact_game_greybox as greybox;
use exact_game_render_core::{Renderer, TARGET_FORMAT};
use exact_gpu_bake::{GameTarget, Gles, ShaderRequest, SpirvValidator, bake_game, shader_key};
use exact_gpu_device::{
    Capabilities, Command, Device, Frame, Handle, PresentTarget, ReplyBody, SampleCount,
    SubmissionId, TextureDesc, TextureUsage, VertexLayout, arena,
};
use exact_gpu_gles::GlesDevice;
use exact_gpu_manifest::{decode_vulkan_manifest, sha256};
use exact_gpu_vulkan::VulkanDevice;
use std::collections::{BTreeMap, BTreeSet};

/// Grey Box from the player's place, two seconds in.
fn grey_box() -> Vec<Frame> {
    let mut renderer = Renderer::for_post(Capabilities::BASE_INSTANCE, 1, 1);
    greybox::host::producers(&mut renderer);
    let args = greybox::Args::default();
    let mut sim = Sim::new::<greybox::Greybox>(args, greybox::SEED, greybox::IDENTITY).unwrap();
    let size = Size {
        width: 160.0,
        height: 120.0,
    };
    let mut view = View::new(ViewId(0), size, 1.0).lit();
    renderer.advance(&mut sim, &mut [&mut view], 120, &Settings::default());
    let texture = Handle::new(0, 1);
    let target = PresentTarget::SharedTexture(texture);
    let mut frame = renderer.frame(&sim, &view, 1.0, target);
    let desc = TextureDesc {
        size: exact_gpu_device::Size {
            width: 160,
            height: 120,
        },
        format: TARGET_FORMAT,
        usage: TextureUsage::RENDER_ATTACHMENT
            | TextureUsage::COPY_SRC
            | TextureUsage::TEXTURE_BINDING,
        samples: SampleCount::One,
        layers: 0,
    };
    let create = Command::CreateTexture(texture, desc);
    frame.commands.insert(0, create);
    let into = 1;
    frame.commands.push(Command::ReadTexture { texture, into });
    vec![frame]
}

/// An arm of two bones, with its shadow.
fn skinned(phase: f32) -> Vec<Frame> {
    let args = arm::Args {
        count: 1,
        playing: 1,
        shadows: true,
    };
    let (sim, view, mut renderer, _) = arm::setup(args, arm::record(), true);
    vec![arm::frame(&sim, &view, &mut renderer, phase, true)]
}

/// Sprites and a HUD, in two frames.
fn planar() -> Vec<Frame> {
    let (mut sim, mut view, mut renderer) = (scenes::planar().make)();
    (0..2)
        .map(|n| {
            scenes::advance(&mut sim, &mut view, &mut renderer);
            scenes::frame(&sim, &view, &mut renderer, n == 0)
        })
        .collect()
}

/// The frames with each module named by its key, as a shipped game has them, and the text and
/// vertex layouts of each module.
fn keyed(frames: &[Frame]) -> (Vec<Frame>, BTreeMap<String, Vec<Vec<VertexLayout>>>) {
    let (mut frames, mut texts) = (frames.to_vec(), BTreeMap::new());
    let (mut modules, mut requests) = (BTreeMap::new(), BTreeMap::<_, Vec<_>>::new());
    for frame in &mut frames {
        let mut commands = std::mem::take(&mut frame.commands);
        for c in &mut commands {
            match c {
                Command::CreateShaderModule(h, source, requires) => {
                    let text = str::from_utf8(arena(frame, *source).unwrap()).unwrap();
                    let key = *texts
                        .entry(text.to_owned())
                        .or_insert_with(|| shader_key(text).unwrap());
                    modules.insert(h.index, text.to_owned());
                    *c = Command::CreateBakedShaderModule(*h, key, *requires);
                }
                Command::CreateRenderPipeline(_, desc) => {
                    let text = modules[&desc.shader.index].clone();
                    requests
                        .entry(text)
                        .or_default()
                        .push(desc.vertices.clone());
                }
                _ => (),
            }
        }
        frame.commands = commands;
    }
    (frames, requests)
}

/// The bundles of these frames, for Vulkan and for OpenGL ES.
fn bundles(requests: &BTreeMap<String, Vec<Vec<VertexLayout>>>) -> [Vec<u8>; 2] {
    let requests = requests.iter().flat_map(|(text, layouts)| {
        layouts.iter().map(|vertices| ShaderRequest {
            source_sha256: sha256(text.as_bytes()),
            wgsl: text,
            vertices,
        })
    });
    let ledger = [("scene", requests.collect())].into();
    let validator = std::env::var_os("EXACT_SPIRV_VAL").unwrap_or_else(|| "spirv-val".into());
    let vulkan = GameTarget::Vulkan(SpirvValidator::open(validator).unwrap());
    [vulkan, GameTarget::Platform(&Gles)]
        .map(|target| bake_game(&ledger, "scene", &target).unwrap())
}

/// The pictures that a device reads back from the frames.
fn pictures(device: &mut dyn Device, frames: &[Frame]) -> Vec<Vec<u8>> {
    let mut pictures = vec![];
    for (id, frame) in (1..).zip(frames) {
        let asked = |c: &&Command| matches!(c, Command::ReadTexture { .. });
        let wanted = pictures.len() + frame.commands.iter().filter(asked).count();
        device.submit(SubmissionId(id), frame);
        let start = std::time::Instant::now();
        loop {
            for reply in device.poll() {
                match reply.body {
                    ReplyBody::Readback { bytes, .. } => pictures.push(bytes),
                    ReplyBody::Refused(_)
                    | ReplyBody::Fault { .. }
                    | ReplyBody::DeviceLost { .. } => panic!("frame {id}: {:?}", reply.body),
                    _ => (),
                }
            }
            if pictures.len() == wanted {
                break;
            }
            assert!(
                start.elapsed().as_secs() < 30,
                "frame {id} is not read back"
            );
            std::thread::yield_now();
        }
    }
    pictures
}

/// How many pixels of the pictures differ by more than 2 in a channel, which is what rounding
/// may give, after `change` has altered what the OpenGL ES device draws.
fn apart(name: &str, frames: &[Frame], change: impl Fn(&mut Command)) -> usize {
    let (mut frames, requests) = keyed(frames);
    let [vulkan, gles] = bundles(&requests);
    let mut reference = VulkanDevice::new(Capabilities::BASE_INSTANCE).unwrap();
    // SAFETY: `bake_game` made each entry with the pinned validator, in this run.
    unsafe { reference.register_shaders(decode_vulkan_manifest(&vulkan).unwrap()) }.unwrap();
    let expected = pictures(&mut reference, &frames);
    let mut device = GlesDevice::open().unwrap();
    device.register_shaders(&gles).unwrap();
    let commands = frames.iter_mut().flat_map(|frame| &mut frame.commands);
    commands.for_each(change);
    let got = pictures(&mut device, &frames);
    assert_eq!(got.len(), expected.len());
    let (mut apart, mut most) = (0, 0);
    for (got, expected) in got.iter().zip(&expected) {
        assert_eq!(got.len(), expected.len());
        let [got, expected] = [got, expected].map(|bytes| bytes.as_chunks::<4>().0);
        let colors: BTreeSet<_> = expected.iter().collect();
        assert!(colors.len() > 8, "{name} is a picture of something");
        for (a, b) in got.iter().zip(expected) {
            let channels = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
            let far = channels.max().unwrap();
            most = far.max(most);
            apart += usize::from(far > 2);
        }
    }
    println!(
        "{name} on {}: {apart} pixels apart, by at most {most}",
        device.adapter()
    );
    apart
}

#[test]
#[ignore = "needs Mesa's EGL, OpenGL ES and Vulkan libraries, and spirv-val"]
fn the_picture_is_the_one_that_vulkan_draws() {
    let scenes = [
        ("Grey Box", grey_box()),
        ("a skinned pose", skinned(0.5)),
        ("sprites", planar()),
    ];
    for (name, frames) in scenes {
        assert_eq!(apart(name, &frames, |_| ()), 0, "{name}");
    }
}

#[test]
#[ignore = "needs Mesa's EGL, OpenGL ES and Vulkan libraries, and spirv-val"]
fn seeded_a_wrong_base_vertex_and_a_wrong_instance_are_seen() {
    let base = |c: &mut Command| {
        if let Command::DrawIndexed(_, base, _) = c {
            *base = 0;
        }
    };
    assert!(apart("Grey Box from vertex 0", &grey_box(), base) > 0);
    let first = |c: &mut Command| {
        if let Command::Draw(_, instances) = c {
            instances.end -= instances.start;
            instances.start = 0;
        }
    };
    assert!(apart("sprites from instance 0", &planar(), first) > 0);
}
