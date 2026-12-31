#![cfg(any(target_os = "macos", target_env = "sim"))]
mod support;
use exact_gpu_device::*;
use exact_gpu_metal::MetalDevice;
use exact_gpu_web_fixture::scene;
use support::*;

/// Builds a two-pass scene that writes uniform buffer 2 to color `a`, draws to target 0,
/// rewrites the SAME uniform buffer 2 to color `b`, draws to target 1, and reads both back.
fn rewrite_same_buffer_scene(a: [f32; 4], b: [f32; 4]) -> Frame {
    let mut f = scene(1);
    let shader = f
        .commands
        .iter_mut()
        .find_map(|c| match c {
            Command::CreateShaderModule(_, r, _) => Some(r),
            _ => None,
        })
        .unwrap();
    let source = std::str::from_utf8(
        &f.bytes[shader.offset as usize..(shader.offset + shader.length) as usize],
    )
    .unwrap()
    .replace("* uniforms.scale.xy", "")
    .replace("out.color = color", "out.color = uniforms.scale");
    *shader = ByteRange {
        offset: f.bytes.len() as u32,
        length: source.len() as u32,
    };
    f.bytes.extend_from_slice(source.as_bytes());

    let tex1 = Handle::new(10, 1);
    let view1 = Handle::new(10, 1);
    let tex_desc = f
        .commands
        .iter()
        .find_map(|c| match c {
            Command::CreateTexture(h, d) if h.index == 0 => Some(d.clone()),
            _ => None,
        })
        .unwrap();
    let ubuf = Handle::new(2, 1);
    let a_off = f.bytes.len() as u32;
    for v in a {
        f.bytes.extend_from_slice(&v.to_le_bytes());
    }
    let b_off = f.bytes.len() as u32;
    for v in b {
        f.bytes.extend_from_slice(&v.to_le_bytes());
    }

    // Replace the initial uniform WriteBuffer with color `a`.
    for c in &mut f.commands {
        if let Command::WriteBuffer { buffer, bytes, .. } = c
            && *buffer == ubuf
        {
            *bytes = ByteRange {
                offset: a_off,
                length: 16,
            };
        }
    }

    // Create a second render target before the first pass.
    let begin = f
        .commands
        .iter()
        .position(|c| matches!(c, Command::BeginRenderPass(_)))
        .unwrap();
    let end = f
        .commands
        .iter()
        .position(|c| matches!(c, Command::EndRenderPass))
        .unwrap();
    let mut pass2 = f.commands[begin..=end].to_vec();
    if let Command::BeginRenderPass(p) = &mut pass2[0] {
        p.colors[0].view = view1;
        p.pass = 1;
    }
    f.commands.splice(
        begin..begin,
        [
            Command::CreateTexture(tex1, tex_desc),
            Command::CreateTextureView(view1, tex1),
        ],
    );

    // Insert the second WriteBuffer to the SAME buffer and the second pass before ReadTexture.
    let read_pos = f
        .commands
        .iter()
        .position(|c| matches!(c, Command::ReadTexture { .. }))
        .unwrap();
    let mut tail = vec![Command::WriteBuffer {
        buffer: ubuf,
        offset: 0,
        bytes: ByteRange {
            offset: b_off,
            length: 16,
        },
    }];
    tail.extend(pass2);
    f.commands.splice(read_pos..read_pos, tail);
    f.commands.push(Command::ReadTexture {
        texture: tex1,
        into: 1,
    });
    f
}

/// Write -> draw -> write SAME buffer -> draw in one command buffer must keep command order:
/// the first pass sees the first bytes, the second pass sees the rewritten bytes, matching wgpu.
#[test]
fn write_draw_write_same_buffer_draw_keeps_order_in_one_frame() {
    let f = rewrite_same_buffer_scene([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]);
    let images = assert_byte_equal_with_wgpu(&[f]);
    assert_eq!(images.len(), 2);
    let red = images[0]
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [255, 0, 0, 255])
        .count();
    let blue = images[1]
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [0, 0, 255, 255])
        .count();
    assert_eq!(red, 12800, "first pass must see the first uniform bytes");
    assert_eq!(
        blue, 12800,
        "second pass must see the overwritten uniform bytes"
    );
}

/// Two disjoint parts sharing one command buffer (Write A -> Pass A -> Write B -> Pass B)
/// and a cleared render target must open zero blit encoders and allocate zero staging chunks on
/// unified memory.
#[cfg(debug_assertions)]
#[test]
fn disjoint_writes_across_passes_and_cleared_targets_open_no_blit_encoder() {
    use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
    if !MTLCreateSystemDefaultDevice().unwrap().hasUnifiedMemory() {
        return;
    }
    let mut base = scene(1);
    // Drop ReadTexture and Present so only uploads + render passes run.
    base.commands
        .retain(|c| !matches!(c, Command::ReadTexture { .. } | Command::Present { .. }));

    // Add a second uniform buffer + bind group + render target after the first pass so the
    // second part writes its own disjoint buffer AFTER pass 0.
    let (layout, entries) = base
        .commands
        .iter()
        .find_map(|c| match c {
            Command::CreateBindGroup(_, layout, entries) => Some((*layout, entries.clone())),
            _ => None,
        })
        .unwrap();
    let tex_desc = base
        .commands
        .iter()
        .find_map(|c| match c {
            Command::CreateTexture(h, d) if h.index == 0 => Some(d.clone()),
            _ => None,
        })
        .unwrap();
    let ubuf2 = Handle::new(20, 1);
    let bg2 = Handle::new(20, 1);
    let tex2 = Handle::new(20, 1);
    let view2 = Handle::new(20, 1);
    let mut entries2 = entries;
    entries2[0].resource = BindingResource::Buffer(ubuf2, 0, 16);

    let begin = base
        .commands
        .iter()
        .position(|c| matches!(c, Command::BeginRenderPass(_)))
        .unwrap();
    let end = base
        .commands
        .iter()
        .position(|c| matches!(c, Command::EndRenderPass))
        .unwrap();
    let mut pass2 = base.commands[begin..=end].to_vec();
    if let Command::BeginRenderPass(p) = &mut pass2[0] {
        p.colors[0].view = view2;
        p.pass = 1;
    }
    for c in &mut pass2 {
        if let Command::SetBindGroup(0, h) = c {
            *h = bg2;
        }
    }

    let u2_off = base.bytes.len() as u32;
    for v in [1.0f32, 1.0, 0.0, 1.0] {
        base.bytes.extend_from_slice(&v.to_le_bytes());
    }
    base.commands.splice(
        begin..begin,
        [
            Command::CreateBuffer(
                ubuf2,
                BufferDesc {
                    size: 16,
                    usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
                },
            ),
            Command::CreateBindGroup(bg2, layout, entries2),
            Command::CreateTexture(tex2, tex_desc),
            Command::CreateTextureView(view2, tex2),
        ],
    );
    // Append a shared sampled texture created + zeroed + updated via WriteTexture + pass2.
    let atlas = Handle::new(21, 1);
    let glyph_off = base.bytes.len() as u32;
    base.bytes.extend_from_slice(&[200u8; 16]);
    base.commands.push(Command::CreateTexture(
        atlas,
        TextureDesc {
            size: Size {
                width: 16,
                height: 16,
            },
            format: Format::R8Unorm,
            usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
            samples: SampleCount::One,
            layers: 0,
        },
    ));
    base.commands.push(Command::WriteTexture(
        atlas,
        Rect {
            x: 2,
            y: 2,
            width: 4,
            height: 4,
        },
        ByteRange {
            offset: glyph_off,
            length: 16,
        },
        4,
        0,
    ));
    // As large as the table of colours for a display.
    let lut = Handle::new(22, 1);
    let lut_len = 1089 * 33 * 8;
    let lut_off = base.bytes.len() as u32;
    base.bytes.resize(base.bytes.len() + lut_len, 0x3c);
    base.commands.push(Command::CreateTexture(
        lut,
        TextureDesc {
            size: Size {
                width: 1089,
                height: 33,
            },
            format: Format::Rgba16Float,
            usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
            samples: SampleCount::One,
            layers: 0,
        },
    ));
    base.commands.push(Command::WriteTexture(
        lut,
        Rect {
            x: 0,
            y: 0,
            width: 1089,
            height: 33,
        },
        ByteRange {
            offset: lut_off,
            length: lut_len as u32,
        },
        1089 * 8,
        0,
    ));
    base.commands
        .push(Command::CreateTextureView(Handle::new(22, 1), lut));
    base.commands.push(Command::WriteBuffer {
        buffer: ubuf2,
        offset: 0,
        bytes: ByteRange {
            offset: u2_off,
            length: 16,
        },
    });
    base.commands.extend(pass2);

    let rec = bake(&[base]);
    let mut d = MetalDevice::new(Capabilities::default()).unwrap();
    d.register_shaders(rec.metal_variants).unwrap();
    d.reset_counters();
    replay(&mut d, &rec.frames);
    let c = d.counters();
    assert_eq!(
        c.staging_allocations, 0,
        "direct CPU writes must allocate zero staging chunks: {c:?}"
    );
    assert_eq!(
        c.encoders_opened, 2,
        "only the two render passes may open encoders (zero blit encoders): {c:?}"
    );
}

/// While a previous frame is still in flight (`hold_completion_at`), rewriting an existing buffer
/// must fall back to the staging belt so the in-flight frame keeps its original bytes.
#[cfg(debug_assertions)]
#[test]
fn in_flight_previous_frame_preserves_old_buffer_bytes_via_belt() {
    let mut f1 = scene(1);
    let shader = f1
        .commands
        .iter_mut()
        .find_map(|c| match c {
            Command::CreateShaderModule(_, r, _) => Some(r),
            _ => None,
        })
        .unwrap();
    let source = std::str::from_utf8(
        &f1.bytes[shader.offset as usize..(shader.offset + shader.length) as usize],
    )
    .unwrap()
    .replace("* uniforms.scale.xy", "")
    .replace("out.color = color", "out.color = uniforms.scale");
    *shader = ByteRange {
        offset: f1.bytes.len() as u32,
        length: source.len() as u32,
    };
    f1.bytes.extend_from_slice(source.as_bytes());

    let ubuf = Handle::new(2, 1);
    let red_off = f1.bytes.len() as u32;
    for v in [1.0f32, 0.0, 0.0, 1.0] {
        f1.bytes.extend_from_slice(&v.to_le_bytes());
    }
    for c in &mut f1.commands {
        if let Command::WriteBuffer { buffer, bytes, .. } = c
            && *buffer == ubuf
        {
            *bytes = ByteRange {
                offset: red_off,
                length: 16,
            };
        }
    }
    let begin = f1
        .commands
        .iter()
        .position(|c| matches!(c, Command::BeginRenderPass(_)))
        .unwrap();
    let pass_and_read = f1.commands[begin..].to_vec();

    // Frame 2 overwrites the same uniform buffer with blue and re-runs the pass + readback.
    let mut f2_bytes = Vec::new();
    for v in [0.0f32, 0.0, 1.0, 1.0] {
        f2_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let mut f2_cmds = vec![Command::WriteBuffer {
        buffer: ubuf,
        offset: 0,
        bytes: ByteRange {
            offset: 0,
            length: 16,
        },
    }];
    for mut c in pass_and_read {
        if let Command::ReadTexture { into, .. } = &mut c {
            *into = 2;
        }
        f2_cmds.push(c);
    }
    let f2 = Frame {
        commands: f2_cmds,
        bytes: f2_bytes,
    };

    let rec = bake(&[f1, f2]);
    let mut d = MetalDevice::new(Capabilities::default()).unwrap();
    d.attach_surface(SurfaceId(0));
    d.register_shaders(rec.metal_variants).unwrap();

    // Hold completion so frame 1 stays in `device.flight` when frame 2 is encoded.
    d.hold_completion_at(Some(0));
    d.submit(SubmissionId(1), &rec.frames[0]);
    d.submit(SubmissionId(2), &rec.frames[1]);
    assert!(
        d.counters().staging_allocations >= 1,
        "in-flight rewrite must fall back to the staging belt"
    );
    d.hold_completion_at(None);
    let mut reads = std::collections::BTreeMap::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while reads.len() < 2 {
        for r in d.poll() {
            if let ReplyBody::Readback { id, bytes, .. } = r.body {
                reads.insert(id, bytes);
            }
        }
        assert!(std::time::Instant::now() < deadline);
    }
    let red = reads[&0]
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [255, 0, 0, 255])
        .count();
    let blue = reads[&2]
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [0, 0, 255, 255])
        .count();
    assert_eq!(red, 12800, "in-flight frame 1 must keep red");
    assert_eq!(blue, 12800, "frame 2 must see blue");
}
