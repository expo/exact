//! A separate Metal texture reads Drift from the surface handed to the host.
#![cfg(any(target_os = "macos", all(target_os = "ios", target_env = "sim")))]

use exact_game_host::{FrameClock, HostTime, Level, ViewFacts};
use exact_game_surface::{SharedFrame, SharedWorld};
use objc2_metal::*;
use std::time::{Duration, Instant};

const SIDE: usize = 128;
const VIEW: ViewFacts = ViewFacts {
    points: [SIDE as f32; 2],
    scale: 1.,
    safe: [0.; 4],
};
const PERIOD: u64 = 16_666_667;

#[cfg(target_os = "macos")]
fn bundle() -> Vec<u8> {
    use exact_game_bake::{bake_spec, BakeSpec, RendererKind, TargetKind};
    let spec = BakeSpec {
        name: "drift",
        renderer: RendererKind::Standard,
        producers: exact_game_drift::interactive::producers,
        make_world: |caps, eager| {
            exact_game_drift::hosted_with_bundle_for(Default::default(), None, caps, eager)
        },
        view: VIEW,
        frames: 4,
        period_ns: PERIOD,
        probes: &[],
        compute_shaders: None,
        render_shaders: None,
    };
    if let Some(path) = std::env::var_os("DRIFT_SIM_BUNDLE") {
        let sim = bake_spec(&spec, TargetKind::MetalIosSimulator).unwrap();
        std::fs::write(path, sim.bundle).unwrap();
    }
    bake_spec(&spec, TargetKind::MetalMacOs).unwrap().bundle
}

#[cfg(target_env = "sim")]
fn bundle() -> Vec<u8> {
    let path = std::env::var_os("DRIFT_SIM_BUNDLE")
        .expect("run this test on macOS with DRIFT_SIM_BUNDLE set to a fresh file, then pass that file to the simulator");
    std::fs::read(path).unwrap()
}

fn caps() -> exact_gpu_device::Capabilities {
    #[cfg(target_os = "macos")]
    return exact_game_bake::TargetKind::MetalMacOs.capabilities();
    #[cfg(target_env = "sim")]
    Default::default()
}

fn clock(n: u64) -> FrameClock {
    FrameClock {
        began: HostTime(n * PERIOD),
        target: HostTime((n + 1) * PERIOD),
        period: PERIOD,
    }
}

fn read(frame: &SharedFrame) -> Vec<[u8; 4]> {
    let surface = frame.surface();
    assert_eq!([surface.width(), surface.height()], [SIDE; 2]);
    let device = MTLCreateSystemDefaultDevice().unwrap();
    // SAFETY: The descriptor describes the single BGRA plane just checked.
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::BGRA8Unorm,
            SIDE,
            SIDE,
            false,
        )
    };
    desc.setStorageMode(if cfg!(target_os = "macos") && !device.hasUnifiedMemory() {
        MTLStorageMode::Managed
    } else {
        MTLStorageMode::Shared
    });
    desc.setUsage(MTLTextureUsage::ShaderRead);
    let source = device
        .newTextureWithDescriptor_iosurface_plane(&desc, surface, 0)
        .unwrap();
    assert_eq!(source.iosurface().unwrap().id(), surface.id());
    // The GPU copies the pixels out, which needs no synchronization of a managed texture.
    let bytes = SIDE * SIDE * 4;
    let out = device
        .newBufferWithLength_options(bytes, MTLResourceOptions::StorageModeShared)
        .unwrap();
    let queue = device.newCommandQueue().unwrap();
    let commands = queue.commandBuffer().unwrap();
    let blit = commands.blitCommandEncoder().unwrap();
    // SAFETY: The buffer holds SIDE rows of SIDE pixels, the whole of the only level.
    unsafe {
        blit.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
            &source,
            0,
            0,
            MTLOrigin { x: 0, y: 0, z: 0 },
            MTLSize { width: SIDE, height: SIDE, depth: 1 },
            &out,
            0,
            SIDE * 4,
            bytes,
        );
    }
    blit.endEncoding();
    commands.commit();
    commands.waitUntilCompleted();
    // SAFETY: The copy is complete, and the buffer has `bytes` bytes that nothing writes.
    let pixels = unsafe { std::slice::from_raw_parts(out.contents().cast().as_ptr(), bytes) };
    pixels.as_chunks::<4>().0.to_vec()
}

fn is_transparent(pixels: &[[u8; 4]]) -> bool {
    pixels.contains(&[0; 4])
}

fn next<E>(world: &mut SharedWorld<E>) -> SharedFrame {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(frame) = world.poll().unwrap() {
            return frame;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn drift_holds_two_completed_pictures_until_the_reader_releases_one() {
    let game = exact_game_drift::hosted_from_args("{}", Some(&bundle())).unwrap();
    let mut world = SharedWorld::new(Box::new(game), VIEW, 2, caps()).unwrap();
    let tint = [0.5, 0.25, 0., 0.5];
    let answer = world.frame(clock(0), [0.; 4]).unwrap().unwrap();
    assert!(answer.picture.is_some());
    let answer = world.frame(clock(1), tint).unwrap().unwrap();
    assert!(answer.picture.is_some());
    assert!(world.frame(clock(2), tint).unwrap().is_none());
    let first = next(&mut world);
    let second = next(&mut world);
    assert!(first.submission.0 < second.submission.0);
    let id = first.surface().id();
    assert_ne!(id, second.surface().id());
    let clear = read(&first);
    assert!(is_transparent(&clear));
    assert!(clear.contains(&[255, 255, 0, 255])); // The cyan camera badge in BGRA.
    let held = read(&second);
    assert!(held.contains(&[0, 64, 128, 128]));
    assert!(world.frame(clock(2), tint).unwrap().is_none());
    let reader = first.clone();
    drop(first);
    assert!(world.frame(clock(2), tint).unwrap().is_none());
    drop(reader);
    let opaque = [0., 0., 0., 1.];
    let answer = world.frame(clock(2), opaque).unwrap().unwrap();
    assert!(answer.picture.is_some());
    let third = next(&mut world);
    assert_eq!(third.surface().id(), id);
    // The same check refuses an opaque background, also where the slot was clear before.
    assert!(!is_transparent(&read(&third)));
    drop(world);
    assert_eq!(read(&second), held);
}

#[test]
fn thermal_pressure_slows_a_shared_world_and_keeps_its_size() {
    let game = exact_game_drift::hosted_from_args("{}", Some(&bundle())).unwrap();
    let mut world = SharedWorld::new(Box::new(game), VIEW, 2, caps()).unwrap();
    for (n, thermal) in [Level::Nominal, Level::Fair, Level::Critical, Level::Nominal]
        .into_iter()
        .enumerate()
    {
        world.pressure(Level::Nominal, thermal);
        let answer = world.frame(clock(n as u64), [0.; 4]).unwrap().unwrap();
        assert!(answer.picture.is_some());
        let slowed = thermal == Level::Critical;
        assert_eq!(answer.max_hz.get(), if slowed { 15 } else { 120 });
        assert!(read(&next(&mut world)).contains(&[255, 255, 0, 255]));
    }
}

#[test]
fn a_refused_clear_leaves_the_world_where_it_was() {
    let game = exact_game_drift::hosted_from_args("{}", Some(&bundle())).unwrap();
    let mut world = SharedWorld::new(Box::new(game), VIEW, 1, caps()).unwrap();
    let refused = world.frame(clock(0), [1., 0., 0., 0.]).unwrap_err();
    assert!(refused.why.0.contains("premultiplied"), "{refused:?}");
    let answer = world.frame(clock(0), [0.; 4]).unwrap().unwrap();
    assert!(answer.picture.is_some());
    assert!(is_transparent(&read(&next(&mut world))));
}
