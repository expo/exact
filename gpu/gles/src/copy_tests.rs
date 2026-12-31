use super::*;

/// Two one-pixel copies exchange the rows of the painter's texture.
pub(super) fn copy_rows(format: Format) -> Frame {
    let source = Handle::new(1, 1);
    let target = Handle::new(2, 1);
    let desc = TextureDesc {
        size: Size {
            width: 1,
            height: 2,
        },
        format,
        usage: TextureUsage::COPY_SRC | TextureUsage::COPY_DST,
        samples: SampleCount::One,
        layers: 0,
    };
    let mut frame = Frame::default();
    let pitch = format.bytes_per_pixel();
    frame.bytes = (0..2 * pitch).map(|i| (13 + i * 11) as u8).collect();
    frame
        .commands
        .push(Command::CreateTexture(source, desc.clone()));
    frame.commands.push(Command::CreateTexture(target, desc));
    frame.commands.push(Command::WriteTexture(
        source,
        Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 2,
        },
        ByteRange {
            offset: 0,
            length: 2 * pitch,
        },
        pitch,
        0,
    ));
    for y in 0..2 {
        frame.commands.push(Command::CopyTexture {
            source,
            region: Rect {
                x: 0,
                y: 1 - y,
                width: 1,
                height: 1,
            },
            target,
            x: 0,
            y,
        });
    }
    frame.commands.push(Command::ReadTexture {
        texture: target,
        into: 1,
    });
    frame
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs Mesa's EGL and OpenGL ES libraries"
)]
fn the_painter_copies_backdrops_and_reads_one_byte_per_r8_texel() {
    for format in [Format::Rgba8Unorm, Format::R8Unorm] {
        let mut device = GlesDevice::open().unwrap();
        let mut frame = copy_rows(format);
        device.submit(SubmissionId(1), &frame);
        device.finish();
        let replies = device.poll();
        frame.bytes.rotate_left(format.bytes_per_pixel() as usize);
        assert_eq!(replies.len(), 2, "{replies:?}");
        assert_eq!(replies[0].body, ReplyBody::Committed);
        assert_eq!(
            replies[1].body,
            ReplyBody::Readback {
                id: 1,
                width: 1,
                height: 2,
                format,
                bytes: frame.bytes,
            }
        );
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs Mesa's EGL and OpenGL ES libraries"
)]
fn other_copy_formats_are_refused_before_the_frame_commits() {
    let mut device = GlesDevice::open().unwrap();
    for format in [Format::Rgba8UnormSrgb, Format::Rgba16Float] {
        let frame = copy_rows(format);
        device.submit(SubmissionId(1), &frame);
        let replies = device.poll();
        assert!(
            matches!(replies.as_slice(), [Reply { body: ReplyBody::Refused(e), .. }]
            if e.reason.contains("CopyTexture needs linear RGBA8 or R8; fix:")),
            "{replies:?}"
        );
    }
}
