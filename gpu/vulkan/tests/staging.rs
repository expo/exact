//! Copies through staging memory, under the validation layer.
#![cfg(target_os = "linux")]
use exact_gpu_device::*;
use exact_gpu_vulkan::VulkanDevice;

#[test]
#[ignore = "requires a Vulkan adapter and the validation layer"]
fn new_staging_memory_waits_for_what_was_copied_there_before() {
    const SIDE: u32 = 512;
    let mut device = VulkanDevice::with_validation(Capabilities::default()).unwrap();
    let mut submissions = Submissions::default();
    let texture = Handle::new(1, 1);
    let desc = TextureDesc {
        size: Size {
            width: SIDE,
            height: SIDE,
        },
        format: Format::Rgba8Unorm,
        usage: TextureUsage::COPY_SRC,
        samples: SampleCount::One,
        layers: 0,
    };
    let mut create = Some(Command::CreateTexture(texture, desc));
    // The device lets go of buffers after the second, and the third takes their memory for a new one.
    for reads in [4, 1, 4] {
        let copies = (0..reads).map(|into| Command::ReadTexture { texture, into });
        let frame = Frame {
            commands: create.take().into_iter().chain(copies).collect(),
            bytes: vec![],
        };
        submissions.submit(&mut device, &frame);
        device.finish();
        let replies = device.poll();
        let read = replies.iter().filter(|reply| match &reply.body {
            ReplyBody::Readback { bytes, .. } => *bytes == vec![0; (SIDE * SIDE * 4) as usize],
            _ => false,
        });
        assert_eq!(read.count() as u64, reads);
    }
    let messages = device.close_with_validation_messages().unwrap();
    assert!(messages.is_empty(), "{messages:?}");
}
