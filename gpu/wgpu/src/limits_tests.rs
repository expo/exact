use super::*;
#[test]
fn a_refused_limit_names_the_resource_its_size_and_the_limit() {
    let device = pollster::block_on(WgpuDevice::new(Capabilities::default())).unwrap();
    let limits = wgpu::Limits {
        max_texture_dimension_2d: 32,
        max_buffer_size: 1024,
        ..Default::default()
    };
    let buffer = |usage, size| {
        let usage = usage | BufferUsage::COPY_DST;
        vec![Command::CreateBuffer(
            Handle::new(0, 1),
            BufferDesc { size, usage },
        )]
    };
    let texture = |width, height| {
        Command::CreateTexture(
            Handle::new(1, 1),
            TextureDesc {
                size: Size { width, height },
                format: Format::Rgba8Unorm,
                usage: TextureUsage::COPY_SRC,
                samples: SampleCount::One,
                layers: 0,
            },
        )
    };
    let read_buffer = |size| {
        vec![Command::ReadBuffer {
            buffer: Handle::new(0, 1),
            offset: 0,
            size,
            into: 0,
        }]
    };
    let read_texture = |height| {
        let texture_read = Command::ReadTexture {
            texture: Handle::new(1, 1),
            into: 0,
        };
        vec![texture(16, height), texture_read]
    };
    let split = "exceeds the device's limit of 1024 bytes; fix: put at most 1024 bytes in one buffer, counting everything that shares it";
    let side = "pixels exceeds the device's limit of 32 pixels per side; fix: make each side at most 32 pixels";
    let cases = [
        // What fits, what does not, and its refusal. A texture is held to its sides
        // when it is made, and to the buffer limit only when it is read back.
        (
            buffer(BufferUsage::VERTEX, 1024),
            buffer(BufferUsage::VERTEX, 1025),
            format!("vertex buffer of 1025 bytes {split}"),
        ),
        (
            buffer(BufferUsage::INDEX, 1024),
            buffer(BufferUsage::INDEX, u64::MAX),
            format!("index buffer of {} bytes {split}", u64::MAX),
        ),
        (
            buffer(BufferUsage::STORAGE | BufferUsage::INDIRECT, 1024),
            buffer(BufferUsage::STORAGE | BufferUsage::INDIRECT, 1028),
            format!("storage buffer of 1028 bytes {split}"),
        ),
        (
            buffer(BufferUsage::UNIFORM, 1024),
            buffer(BufferUsage::UNIFORM, 1040),
            format!("uniform buffer of 1040 bytes {split}"),
        ),
        (
            buffer(BufferUsage::COPY_SRC, 0),
            buffer(BufferUsage::COPY_SRC, 1025),
            format!("buffer of 1025 bytes {split}"),
        ),
        (
            read_buffer(1024),
            read_buffer(1028),
            "buffer readback of 1028 bytes exceeds the device's limit of 1024 bytes; fix: read at most 1024 bytes at a time".into(),
        ),
        (
            vec![texture(32, 32)],
            vec![texture(33, 1)],
            format!("texture of 33x1 {side}"),
        ),
        (
            vec![texture(1, 32)],
            vec![texture(1, u32::MAX)],
            format!("texture of 1x{} {side}", u32::MAX),
        ),
        (
            read_texture(4),
            read_texture(5),
            "readback of a 16x5 texture needs 1280 bytes, its rows padded to 256, and exceeds the device's limit of 1024 bytes; fix: read a smaller texture".into(),
        ),
    ];
    for (fits, over, reason) in cases {
        let check = |commands| {
            let bytes = vec![];
            device.check_limits(&Frame { commands, bytes }, &limits)
        };
        assert_eq!(check(fits), Ok(()), "{reason}");
        let command_index = over.len() as u32 - 1;
        let refusal = Refusal {
            command_index,
            reason,
        };
        assert_eq!(check(over), Err(refusal));
    }
}
