use super::*;

fn target() -> (SharedTarget, Handle<Texture>, Handle<TextureView>) {
    let target = SharedTarget::new([4; 2], 1, Default::default()).unwrap();
    let generation = target.generation();
    (
        target,
        Handle::new(0, generation),
        Handle::new(1, generation),
    )
}

fn create(texture: Handle<Texture>, side: u32) -> Command {
    Command::CreateTexture(
        texture,
        TextureDesc {
            size: Size {
                width: side,
                height: side,
            },
            samples: SampleCount::One,
            usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
            format: Format::Bgra8Unorm,
            layers: 0,
        },
    )
}

fn pass(view: Handle<TextureView>, resolve: Option<Handle<TextureView>>, store: Store) -> Command {
    Command::BeginRenderPass(PassDesc {
        colors: vec![ColorAttachment {
            view,
            resolve,
            load: ColorLoad::Load,
            store,
        }],
        depth: None,
        reads: vec![],
        pass: 1,
    })
}

fn frame(commands: Vec<Command>) -> Frame {
    Frame {
        bytes: Vec::new(),
        commands,
    }
}

fn first(texture: Handle<Texture>, view: Handle<TextureView>, side: u32) -> Frame {
    frame(vec![
        create(texture, side),
        Command::CreateTextureView(view, texture),
        pass(view, None, Store::Store),
        Command::EndRenderPass,
    ])
}

fn next(target: &mut SharedTarget) -> SharedFrame {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(picture) = target.poll().unwrap().1 {
            return picture;
        }
        assert!(std::time::Instant::now() < end);
        std::thread::yield_now();
    }
}

#[test]
fn a_commit_and_a_failed_buffer_never_publish_a_shared_frame() {
    let (mut target, texture, view) = target();
    let mut frame = first(texture, view, 4);
    assert!(
        target
            .submit(&mut frame, Some(texture), [1., 0., 0., 0.])
            .unwrap_err()
            .contains("premultiplied")
    );
    target.device.hold_completion_at(Some(0));
    target.submit(&mut frame, Some(texture), [0.; 4]).unwrap();
    let (replies, picture) = target.poll().unwrap();
    assert!(
        replies
            .iter()
            .any(|r| matches!(r.body, ReplyBody::Committed))
    );
    assert!(picture.is_none());
    assert!(!target.available());
    target.device.fail_next_command_buffer();
    assert!(target.poll().is_err());
    assert!(target.poll().is_err());
}

#[test]
fn a_refused_submission_ends_the_target() {
    let (mut target, texture, view) = target();
    let refused = target
        .submit(&mut first(texture, view, 8), Some(texture), [0.; 4])
        .unwrap_err();
    assert!(refused.contains("layer memory"), "{refused}");
    let again = target
        .submit(&mut first(texture, view, 4), Some(texture), [0.; 4])
        .unwrap_err();
    assert_eq!(target.device.commands_in_flight(), 0);
    assert!(again.contains("recreate the shared target"), "{again}");
    assert!(target.poll().is_err());
}

#[test]
fn a_turn_with_commands_alone_needs_no_slot() {
    let (mut target, texture, view) = target();
    target
        .submit(&mut first(texture, view, 4), Some(texture), [0.; 4])
        .unwrap();
    let held = next(&mut target);
    assert!(!target.available());
    let mut upload = frame(vec![create(Handle::new(2, target.generation()), 4)]);
    target.submit(&mut upload, None, [0.; 4]).unwrap();
    let (replies, picture) = target.poll().unwrap();
    assert!(
        replies
            .iter()
            .any(|r| matches!(r.body, ReplyBody::Committed))
    );
    assert!(picture.is_none());
    let mut again = frame(vec![pass(view, None, Store::Store), Command::EndRenderPass]);
    assert!(target.submit(&mut again, Some(texture), [0.; 4]).is_err());
    drop(held);
    target.submit(&mut again, Some(texture), [0.; 4]).unwrap();
}

/// Each command could write or read a slot after its reader has it.
#[test]
fn a_shared_attachment_has_no_alias() {
    let drawn = || {
        let (mut target, texture, view) = target();
        target
            .submit(&mut first(texture, view, 4), Some(texture), [0.; 4])
            .unwrap();
        drop(next(&mut target));
        (target, texture, view)
    };
    let (mut copied, texture, view) = drawn();
    let generation = copied.generation();
    let other: Handle<TextureView> = Handle::new(2, generation);
    let refused: [(&str, Command); 8] = [
        ("one full view", Command::CreateTextureView(other, texture)),
        (
            "one full view",
            Command::CreateTextureViewMip {
                handle: other,
                texture,
                base_mip: 0,
                mip_count: 1,
            },
        ),
        (
            "texture until teardown",
            Command::Destroy(Kind::Texture, Handle::new(0, generation)),
        ),
        (
            "view until teardown",
            Command::Destroy(Kind::TextureView, Handle::new(1, generation)),
        ),
        ("single-sample", pass(other, Some(view), Store::Store)),
        ("store the shared", pass(view, None, Store::Discard)),
        (
            "omit presentation",
            Command::Present {
                target: PresentTarget::SharedTexture(texture),
            },
        ),
        (
            "omit presentation",
            Command::ReadTexture { texture, into: 1 },
        ),
    ];
    for (why, command) in refused {
        let (mut target, ..) = drawn();
        let mut commands = vec![
            command,
            pass(view, None, Store::Store),
            Command::EndRenderPass,
        ];
        let answer = target
            .submit(&mut frame(commands.clone()), Some(texture), [0.; 4])
            .unwrap_err();
        assert!(answer.contains(why), "{why}: {answer}");
        // The caller's world has moved on, so a frame that would be valid is refused too.
        let answer = target
            .submit(&mut frame(commands.split_off(1)), Some(texture), [0.; 4])
            .unwrap_err();
        assert!(answer.contains("recreate the shared target"), "{answer}");
    }
    // The attachment serves passes alone, so no copy or bind group reaches it.
    let copy = Command::CopyTexture {
        source: texture,
        region: Rect {
            x: 0,
            y: 0,
            width: 4,
            height: 4,
        },
        target: Handle::new(3, generation),
        x: 0,
        y: 0,
    };
    let mut into = create(Handle::new(3, generation), 4);
    if let Command::CreateTexture(_, desc) = &mut into {
        desc.usage = TextureUsage::COPY_DST;
    }
    let mut frame = frame(vec![into, copy]);
    let answer = copied.submit(&mut frame, None, [0.; 4]).unwrap_err();
    assert!(answer.contains("COPY_SRC"), "{answer}");
    // A mip texture would keep the usage that its caller asked for.
    let (mut target, texture, view) = self::target();
    let mut frame = first(texture, view, 4);
    if let Command::CreateTexture(_, desc) = &frame.commands[0] {
        frame.commands[0] = Command::CreateMipTexture(texture, desc.clone(), 1);
    }
    let answer = target
        .submit(&mut frame, Some(texture), [0.; 4])
        .unwrap_err();
    assert!(answer.contains("one full view together"), "{answer}");
}
