//! AImageReader owns an Android window and gives the test the buffer EGL queued to it.
#![cfg(target_os = "android")]

use exact_gpu_device::*;
use exact_gpu_gles::GlesDevice;
use std::{ffi::c_void, ptr::null_mut};

type Ptr = *mut c_void;

#[link(name = "mediandk")]
unsafe extern "C" {
    fn AImageReader_new(w: i32, h: i32, format: i32, count: i32, out: *mut Ptr) -> i32;
    fn AImageReader_getWindow(reader: Ptr, out: *mut Ptr) -> i32;
    fn AImageReader_acquireNextImage(reader: Ptr, out: *mut Ptr) -> i32;
    fn AImageReader_delete(reader: Ptr);
    fn AImage_getPlaneRowStride(image: Ptr, plane: i32, out: *mut i32) -> i32;
    fn AImage_getPlaneData(image: Ptr, plane: i32, out: *mut *mut u8, len: *mut i32) -> i32;
    fn AImage_delete(image: Ptr);
}

#[test]
fn a_replacement_window_shows_the_same_texture_upright_at_full_size() {
    let mut device = GlesDevice::open().unwrap();
    println!("{}", device.adapter());
    let texture = Handle::new(1, 1);
    let mut frame = Frame::default();
    frame.bytes.extend([255, 0, 0, 255, 0, 0, 255, 255]);
    frame.commands.push(Command::CreateTexture(
        texture,
        TextureDesc {
            size: Size {
                width: 1,
                height: 2,
            },
            format: Format::Rgba8Unorm,
            usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_DST,
            samples: SampleCount::One,
            layers: 0,
        },
    ));
    frame.commands.push(Command::WriteTexture(
        texture,
        Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 2,
        },
        ByteRange {
            offset: 0,
            length: 8,
        },
        4,
        0,
    ));
    let surface = SurfaceId(7);
    let present = Command::Present {
        target: PresentTarget::Surface { surface, texture },
    };
    frame.commands.push(present.clone());
    for side in [16, 32] {
        let (mut reader, mut window, mut image) = (null_mut(), null_mut(), null_mut());
        // SAFETY: the reader owns the window until detach and the image owns its plane.
        // Every out parameter points to a local of the NDK type.
        unsafe {
            assert_eq!(AImageReader_new(side, side, 1, 2, &mut reader), 0);
            assert_eq!(AImageReader_getWindow(reader, &mut window), 0);
            device.attach_android_surface(surface, window).unwrap();
            assert!(device.detach_android_surface(SurfaceId(8)).is_err());
            // Another device can take this thread between attach and submit.
            let _other = GlesDevice::open().unwrap();
            device.submit(SubmissionId(side as u64), &frame);
            device.finish();
            for reply in device.poll() {
                assert!(
                    matches!(
                        reply.body,
                        ReplyBody::Committed | ReplyBody::Presentation(_)
                    ),
                    "{:?}",
                    reply.body
                );
            }
            assert_eq!(AImageReader_acquireNextImage(reader, &mut image), 0);
            let (mut data, mut len, mut stride) = (null_mut(), 0, 0);
            assert_eq!(AImage_getPlaneRowStride(image, 0, &mut stride), 0);
            assert_eq!(AImage_getPlaneData(image, 0, &mut data, &mut len), 0);
            let bytes = std::slice::from_raw_parts(data, len as usize);
            assert_eq!(&bytes[..4], &[255, 0, 0, 255]);
            let end = ((side - 1) * stride + side * 4) as usize;
            assert_eq!(&bytes[end - 4..end], &[0, 0, 255, 255]);
            AImage_delete(image);
            device.detach_android_surface(surface).unwrap();
            AImageReader_delete(reader);
        }
        frame.commands = vec![present.clone()];
        device.submit(SubmissionId(side as u64 + 1), &frame);
        assert!(device.poll().iter().any(
            |r| matches!(&r.body, ReplyBody::Refused(e) if e.reason.contains("not attached"))
        ));
    }
}
