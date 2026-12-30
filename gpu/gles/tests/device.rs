//! The device on Mesa's software renderer, with shaders baked by the build's own target.
#![cfg(target_os = "linux")]

use exact_gpu_bake::{Gles, bake_platform, reflect_wgsl, shader_key};
use exact_gpu_device::*;
use exact_gpu_gles::GlesDevice;
use exact_gpu_manifest::{encode_platform_manifest, gles::ABI, platform::BakedPlatformShader};

const SIDE: u32 = 8;
const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 255, 255];

/// Covers the left half of the target's top half, anticlockwise as seen.
const CORNER: &str = "
@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    var at = array(vec2f(-1, 1), vec2f(-1, 0), vec2f(0, 1), vec2f(0, 1), vec2f(-1, 0), vec2f(0, 0));
    return vec4f(at[i], 0.5, 1);
}
@fragment fn fragment() -> @location(0) vec4f { return vec4f(1, 0, 0, 1); }
";

/// Covers the target with what `color` gives for each pixel.
fn full(color: &str) -> String {
    format!(
        "@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {{
            return vec4f(vec2f(vec2u(i & 1, i >> 1) * 4) - 1, 0.5, 1);
        }}
        {color}"
    )
}

/// The frame that draws one pass into a target of `SIDE` pixels and reads it back.
struct Scene {
    frame: Frame,
    layouts: Vec<BindingLayout>,
    group: Vec<Binding>,
    pipeline: PipelineDesc,
}

fn handle<T>(index: u32) -> Handle<T> {
    Handle::new(index, 1)
}

impl Scene {
    fn new(wgsl: &str) -> Self {
        let mut scene = Self {
            frame: Frame::default(),
            layouts: vec![],
            group: vec![],
            pipeline: PipelineDesc {
                layout: handle(0),
                shader: handle(0),
                vertex_entry: ByteRange {
                    offset: 0,
                    length: 0,
                },
                fragment_entry: None,
                vertices: vec![],
                targets: vec![ColorTarget {
                    format: Format::Rgba8Unorm,
                    blend: None,
                    write_mask: 15,
                }],
                depth: None,
                topology: Topology::TriangleList,
                strip_index: None,
                samples: SampleCount::One,
                cull: Cull::None,
                front: FrontFace::Ccw,
            },
        };
        scene.pipeline.vertex_entry = scene.bytes(b"vertex");
        scene.pipeline.fragment_entry = Some(scene.bytes(b"fragment"));
        let target = TextureDesc {
            size: Size {
                width: SIDE,
                height: SIDE,
            },
            format: Format::Rgba8Unorm,
            usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
            samples: SampleCount::One,
            layers: 0,
        };
        let key = shader_key(wgsl).unwrap();
        scene.frame.commands = vec![
            Command::CreateTexture(handle(0), target),
            Command::CreateTextureView(handle(0), handle(0)),
            Command::CreateBakedShaderModule(handle(0), key, Capabilities::default()),
        ];
        scene
    }

    fn bytes(&mut self, bytes: &[u8]) -> ByteRange {
        let offset = self.frame.bytes.len() as u32;
        self.frame.bytes.extend(bytes);
        self.frame
            .bytes
            .resize(self.frame.bytes.len().next_multiple_of(4), 0);
        ByteRange {
            offset,
            length: bytes.len() as u32,
        }
    }

    fn buffer(&mut self, index: u32, usage: BufferUsage, bytes: &[u8]) {
        let usage = usage | BufferUsage::COPY_DST;
        let size = bytes.len() as u64;
        let create = Command::CreateBuffer(handle(index), BufferDesc { size, usage });
        self.frame.commands.push(create);
        self.write(index, 0, bytes);
    }

    fn write(&mut self, index: u32, offset: u64, bytes: &[u8]) {
        let bytes = self.bytes(bytes);
        self.frame.commands.push(Command::WriteBuffer {
            buffer: handle(index),
            offset,
            bytes,
        });
    }

    /// Lets the fragment stage read `resource` at the next binding of group 0.
    fn bind(&mut self, kind: BindingKind, resource: BindingResource) {
        let binding = self.group.len() as u32;
        self.layouts.push(BindingLayout {
            binding,
            visibility: Stages::Fragment,
            kind,
        });
        self.group.push(Binding { binding, resource });
    }

    /// The frame with a pass that clears the target and gives these commands.
    fn draw(mut self, commands: Vec<Command>) -> Frame {
        let clear = CLEAR.map(|channel| Scalar::new(f32::from(channel) / 255.0));
        let read = |entry: &Binding| match entry.resource {
            BindingResource::Texture(view) => Some(handle(view.index)),
            _ => None,
        };
        let pass = PassDesc {
            colors: vec![ColorAttachment {
                view: handle(0),
                resolve: None,
                load: ColorLoad::Clear(clear),
                store: Store::Store,
            }],
            depth: None,
            reads: self.group.iter().filter_map(read).collect(),
            pass: 0,
        };
        self.frame.commands.extend([
            Command::CreateBindGroupLayout(handle(0), self.layouts),
            Command::CreateBindGroup(handle(0), handle(0), self.group),
            Command::CreatePipelineLayout(handle(0), vec![handle(0)]),
            Command::CreateRenderPipeline(handle(0), self.pipeline),
            Command::BeginRenderPass(pass),
            Command::SetPipeline(handle(0)),
            Command::SetBindGroup(0, handle(0)),
        ]);
        self.frame.commands.extend(commands);
        self.frame.commands.extend([
            Command::EndRenderPass,
            Command::ReadTexture {
                texture: handle(0),
                into: 1,
            },
        ]);
        self.frame
    }
}

fn span(start: u32, end: u32) -> Span {
    Span { start, end }
}

fn triangles(vertices: u32) -> Vec<Command> {
    vec![Command::Draw(span(0, vertices), span(0, 1))]
}

fn device(wgsl: &str, layouts: &[VertexLayout]) -> GlesDevice {
    let shader = bake_platform(wgsl, &[layouts], &Gles).unwrap();
    let mut device = GlesDevice::open().unwrap();
    device
        .register_shaders(&encode_platform_manifest(ABI, &[shader]).unwrap())
        .unwrap();
    device
}

/// The pixels that a frame reads back, or why the device refused it.
fn submit(device: &mut GlesDevice, frame: &Frame) -> Result<Vec<[u8; 4]>, String> {
    device.submit(SubmissionId(1), frame);
    device.finish();
    let mut pixels = None;
    for reply in device.poll() {
        match reply.body {
            ReplyBody::Refused(refusal) => return Err(refusal.reason),
            ReplyBody::Fault { reason, .. } => panic!("{reason}"),
            ReplyBody::Readback { bytes, .. } => pixels = Some(bytes),
            _ => (),
        }
    }
    let bytes = pixels.expect("a picture");
    Ok(bytes.as_chunks().0.to_vec())
}

fn drawn(wgsl: &str, frame: &Frame) -> Vec<[u8; 4]> {
    submit(&mut device(wgsl, &[]), frame).unwrap()
}

/// A target that is red where `inside` says so and clear elsewhere.
fn red(inside: impl Fn(u32, u32) -> bool) -> Vec<[u8; 4]> {
    let color = |x, y| if inside(x, y) { RED } else { CLEAR };
    let rows = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    rows.map(|(x, y)| color(x, y)).collect()
}

#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_range_below_the_shaders_least_is_refused_and_leaves_no_trace() {
    let wgsl = full(
        "struct Tint { a: vec4f, b: vec4f }
        @group(0) @binding(0) var<uniform> tint: Tint;
        @fragment fn fragment() -> @location(0) vec4f { return tint.a + tint.b; }",
    );
    let frame = |size| {
        let mut scene = Scene::new(&wgsl);
        let tint = [1.0f32, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5];
        let tint: Vec<_> = tint.iter().flat_map(|part| part.to_ne_bytes()).collect();
        scene.buffer(0, BufferUsage::UNIFORM, &tint);
        let range = BindingResource::Buffer(handle(0), 0, size);
        scene.bind(BindingKind::Uniform, range);
        scene.draw(triangles(3))
    };
    let mut device = device(&wgsl, &[]);
    let refused = submit(&mut device, &frame(16)).unwrap_err();
    assert_eq!(
        refused,
        "OpenGL ES group 0 binding 0 has 16 bytes, and the shader reads 32; fix: bind at least those"
    );
    // The refused frame made none of these handles, so another may.
    let pixels = submit(&mut device, &frame(32)).unwrap();
    assert_eq!(pixels, red(|_, _| true));
}

#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_bundle_that_the_device_cannot_draw_is_refused_whole() {
    let compute = "@compute @workgroup_size(1) fn simulate() {}";
    let (_, reflection) = reflect_wgsl(compute).unwrap();
    let compute = BakedPlatformShader::new(ABI, reflection, &[&[]], vec![vec![1]]).unwrap();
    let corner = bake_platform(CORNER, &[&[]], &Gles).unwrap();
    let mut both = [corner.clone(), compute];
    both.sort_by_key(|shader| shader.reflection.key);
    let mut device = GlesDevice::open().unwrap();
    let bundle = encode_platform_manifest(ABI, &both).unwrap();
    let refused = device.register_shaders(&bundle).unwrap_err();
    assert_eq!(
        refused,
        "OpenGL ES device has no compute stage, and the bundle has `simulate`; fix: use the Vulkan device"
    );
    let frame = Scene::new(CORNER).draw(triangles(6));
    let refused = submit(&mut device, &frame).unwrap_err();
    assert!(refused.starts_with("unregistered shader key"), "{refused}");

    let artifacts = corner.artifacts;
    let other = BakedPlatformShader::new("other", corner.reflection, &[&[]], artifacts).unwrap();
    let bundle = encode_platform_manifest("other", &[other]).unwrap();
    assert!(device.register_shaders(&bundle).is_err());
}

#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn what_the_device_does_not_do_is_refused_by_name() {
    let mut device = device(CORNER, &[]);
    let mut refused = |change: fn(&mut Scene), commands: Vec<Command>, name: &str| {
        let mut scene = Scene::new(CORNER);
        change(&mut scene);
        let reason = submit(&mut device, &scene.draw(commands)).unwrap_err();
        assert!(
            reason.contains(name) && reason.contains("; fix: "),
            "{reason}"
        );
    };
    let source = |scene: &mut Scene| {
        let text = scene.bytes(CORNER.as_bytes());
        let create = Command::CreateShaderModule(handle(1), text, Capabilities::default());
        scene.frame.commands.push(create);
    };
    refused(source, triangles(3), "compiles no WGSL");
    let bgra = |scene: &mut Scene| {
        let Command::CreateTexture(_, desc) = &mut scene.frame.commands[0] else {
            unreachable!()
        };
        desc.format = Format::Bgra8Unorm;
        scene.pipeline.targets[0].format = Format::Bgra8Unorm;
    };
    refused(bgra, triangles(3), "Bgra8Unorm");
    let wide = |scene: &mut Scene| {
        let desc = TextureDesc {
            size: Size {
                width: 1 << 20,
                height: 1,
            },
            format: Format::Rgba8Unorm,
            usage: TextureUsage::TEXTURE_BINDING,
            samples: SampleCount::One,
            layers: 0,
        };
        let create = Command::CreateTexture(handle(1), desc);
        scene.frame.commands.push(create);
    };
    refused(wide, triangles(3), "pixels a side");
    // Its store, rounded up to whole texels, would be larger than a 32-bit driver takes.
    let huge = |scene: &mut Scene| {
        let desc = BufferDesc {
            size: i32::MAX as u64,
            usage: BufferUsage::VERTEX,
        };
        let create = Command::CreateBuffer(handle(1), desc);
        scene.frame.commands.push(create);
    };
    refused(huge, triangles(3), "buffer above 2147483632 bytes");
    let half = Viewport {
        x: Scalar::new(0.5),
        y: Scalar::new(0.0),
        width: Scalar::new(4.0),
        height: Scalar::new(4.0),
        min_depth: Scalar::new(0.0),
        max_depth: Scalar::new(1.0),
    };
    refused(|_| (), vec![Command::SetViewport(half)], "viewport");
    // ES takes these counts as signed.
    for (vertices, instances) in [
        (span(0, 1 << 31), span(0, 1)),
        (span(u32::MAX - 3, u32::MAX), span(0, 1)),
        (span(0, 3), span(0, 1 << 31)),
    ] {
        let draw = Command::Draw(vertices, instances);
        refused(|_| (), vec![draw], "draw above 2147483647");
    }
    let empty = PassDesc {
        colors: vec![],
        depth: None,
        reads: vec![],
        pass: 1,
    };
    let empty = vec![Command::EndRenderPass, Command::BeginRenderPass(empty)];
    refused(|_| (), empty, "pass with no attachment");
    // A pipeline is refused when it is made, before a scene has a texture for it.
    let target = |scene: &mut Scene| scene.pipeline.targets[0].format = Format::Bgra8Unorm;
    refused(target, vec![], "Bgra8Unorm");
    let depth = |scene: &mut Scene| {
        scene.pipeline.depth = Some(DepthState {
            format: Format::Depth16Unorm,
            write: true,
            compare: Compare::Less,
            bias_constant: 0,
            bias_slope: Scalar::new(0.0),
            stencil: StencilState::default(),
        });
    };
    refused(depth, vec![], "Depth16Unorm");
}

/// A front face, the scissor and a texture's first row are where the other devices have them, and
/// a clear is not cut by the mask or the scissor of the pass before it.
#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn the_picture_is_upright_and_its_front_faces_forward() {
    let corner = |x, y| x < SIDE / 2 && y < SIDE / 2;
    let mut device = device(CORNER, &[]);
    let faces = [
        (Cull::Back, FrontFace::Ccw, true),
        (Cull::Front, FrontFace::Ccw, false),
        (Cull::Back, FrontFace::Cw, false),
        (Cull::Front, FrontFace::Cw, true),
    ];
    for (cull, front, seen) in faces {
        let mut scene = Scene::new(CORNER);
        (scene.pipeline.cull, scene.pipeline.front) = (cull, front);
        let frame = scene.draw(triangles(6));
        let pixels = submit(&mut device, &frame).unwrap();
        assert_eq!(pixels, red(|x, y| seen && corner(x, y)));
        device = self::device(CORNER, &[]);
    }

    let mut scene = Scene::new(CORNER);
    scene.pipeline.targets[0].write_mask = 0;
    let rect = |x, y, width, height| {
        Command::SetScissor(Rect {
            x,
            y,
            width,
            height,
        })
    };
    // The first pass draws the corner, then leaves a mask and a scissor that let nothing through.
    let mut commands = vec![Command::SetPipeline(handle(1))];
    commands.extend(triangles(6));
    commands.extend([Command::SetPipeline(handle(0)), rect(1, 2, 7, 1)]);
    commands.extend(triangles(6));
    let mut frame = scene.draw(commands);
    // The second pass clears the target and draws one row of the corner.
    let begin = |c: &Command| matches!(c, Command::BeginRenderPass(_));
    let at = frame.commands.iter().position(begin).unwrap();
    let mut second = vec![frame.commands[at].clone()];
    second.extend([
        Command::SetPipeline(handle(1)),
        Command::SetBindGroup(0, handle(0)),
        rect(1, 2, 7, 1),
    ]);
    second.extend(triangles(6));
    second.push(Command::EndRenderPass);
    let create = |c: &Command| match c {
        Command::CreateRenderPipeline(_, desc) => Some(desc.clone()),
        _ => None,
    };
    let mut desc = frame.commands.iter().find_map(create).unwrap();
    desc.targets[0].write_mask = 15;
    let read = frame.commands.pop().unwrap();
    second.push(read);
    let create = Command::CreateRenderPipeline(handle(1), desc);
    frame.commands.insert(at, create);
    frame.commands.extend(second);
    let pixels = submit(&mut device, &frame).unwrap();
    assert_eq!(pixels, red(|x, y| corner(x, y) && x >= 1 && y == 2));
}

/// Pixels come from a storage buffer whose writes start and end inside a texel and in its second
/// row of texels.
#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_storage_buffer_holds_what_was_last_written() {
    let wgsl = full(
        "@group(0) @binding(0) var<storage, read> texels: array<u32>;
        @fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
            let pixel = u32(at.x) + u32(at.y) * 8;
            return unpack4x8unorm(texels[4080 + pixel]);
        }",
    );
    let mut words: Vec<u32> = (0..4200u32).map(|i| i.wrapping_mul(0x0105_1301)).collect();
    let bytes = |words: &[u32]| -> Vec<_> { words.iter().flat_map(|w| w.to_ne_bytes()).collect() };
    let mut scene = Scene::new(&wgsl);
    scene.buffer(0, BufferUsage::STORAGE, &bytes(&words));
    for (at, length) in [(4081, 1), (4087, 2), (4095, 3), (4110, 9)] {
        let changed = &mut words[at..at + length];
        changed.fill(0xFF00_FF00 + at as u32);
        scene.write(0, at as u64 * 4, &bytes(changed));
    }
    let size = words.len() as u64 * 4;
    let range = BindingResource::Buffer(handle(0), 0, size);
    scene.bind(BindingKind::StorageRead, range);
    let pixels = drawn(&wgsl, &scene.draw(triangles(3)));
    let expected: Vec<_> = words[4080..][..64]
        .iter()
        .map(|w| w.to_ne_bytes())
        .collect();
    assert_eq!(pixels, expected);
}

/// Each texel of a mip and a layer, from rows with bytes between them.
#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_texture_takes_a_padded_write_to_a_mip_of_a_layer() {
    let wgsl = full(
        "@group(0) @binding(0) var pages: texture_2d_array<f32>;
        @fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
            let levels = f32(textureNumLevels(pages)) / 255;
            return vec4f(textureLoad(pages, vec2u(at.xy), 1, 1).r, levels, 0, 1);
        }",
    );
    let mut scene = Scene::new(&wgsl);
    let desc = TextureDesc {
        size: Size {
            width: 16,
            height: 16,
        },
        format: Format::R8Unorm,
        usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
        samples: SampleCount::One,
        layers: 2,
    };
    let region = Rect {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    };
    let rows: Vec<_> = (0..SIDE as u8 * 12).collect();
    let bytes = scene.bytes(&rows);
    scene.frame.commands.extend([
        Command::CreateMipTexture(handle(1), desc, 3),
        Command::WriteTextureMip(handle(1), region, bytes, 12, 1, 1),
        Command::CreateTextureView(handle(1), handle(1)),
    ]);
    let pages = BindingResource::Texture(handle(1));
    scene.bind(BindingKind::TextureArrayUnfilterable, pages);
    let pixels = drawn(&wgsl, &scene.draw(triangles(3)));
    let rows = (0..8).flat_map(|y| (0..8).map(move |x| [y * 12 + x, 3, 0, 255]));
    assert_eq!(pixels, rows.collect::<Vec<_>>());
}

/// A draw starts at its base vertex and its first instance, and so do the numbers of both that a
/// shader reads.
#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_draw_starts_at_its_base_vertex_and_first_instance() {
    let shader = |counts: bool| {
        let (input, number) = match counts {
            true => ("@builtin(vertex_index) i: u32,", "f32(i) / 255"),
            false => ("", "0"),
        };
        format!(
            "struct Out {{ @builtin(position) at: vec4f, @location(0) @interpolate(flat) color: vec4f }}
            @vertex fn vertex({input} @builtin(instance_index) n: u32,
                @location(0) at: vec2f, @location(1) shade: f32) -> Out {{
                return Out(vec4f(at, 0.5, 1), vec4f(shade, f32(n) / 255, {number}, 1));
            }}
            @fragment fn fragment(in: Out) -> @location(0) vec4f {{ return in.color; }}"
        )
    };
    let attribute = |format, location| VertexAttribute {
        format,
        offset: 0,
        location,
    };
    let layouts = [
        VertexLayout {
            stride: 8,
            step: VertexStep::Vertex,
            attributes: vec![attribute(VertexFormat::Float32x2, 0)],
        },
        VertexLayout {
            stride: 4,
            step: VertexStep::Instance,
            attributes: vec![attribute(VertexFormat::Float32, 1)],
        },
    ];
    let floats = |values: &[f32]| -> Vec<_> {
        let bytes = values.iter().flat_map(|v| v.to_ne_bytes());
        bytes.collect()
    };
    // The triangle that covers the target is at vertices 5 to 7. The others have no area.
    let mut vertices = [0.0; 16];
    vertices[10..].copy_from_slice(&[-1.0, -1.0, 3.0, -1.0, -1.0, 3.0]);
    for (counts, first, base) in [
        (false, 0u16, 5),
        (true, 0, 5),
        (true, 7, -2),
        (false, 7, -2),
    ] {
        let wgsl = shader(counts);
        let mut scene = Scene::new(&wgsl);
        scene.pipeline.vertices = layouts.to_vec();
        scene.buffer(0, BufferUsage::VERTEX, &floats(&vertices));
        scene.buffer(1, BufferUsage::VERTEX, &floats(&[0.2, 0.4, 0.6, 0.8]));
        let indices = [first, first + 1, first + 2, 0];
        let indices: Vec<_> = indices.iter().flat_map(|i| i.to_ne_bytes()).collect();
        scene.buffer(2, BufferUsage::INDEX, &indices);
        let frame = scene.draw(vec![
            Command::SetVertexBuffer(0, handle(0), 0, 64),
            Command::SetVertexBuffer(1, handle(1), 0, 16),
            Command::SetIndexBuffer(handle(2), IndexFormat::Uint16, 0, 8),
            Command::DrawIndexed(span(0, 3), base, span(2, 3)),
        ]);
        let pixels = submit(&mut device(&wgsl, &layouts), &frame).unwrap();
        // ES takes a flat value from the last vertex and WGSL from the first.
        let [red, green, blue, _] = pixels[0];
        assert_eq!([red, green], [153, 2], "base {base}");
        assert!(!counts || (5..8).contains(&blue), "vertex {blue}");
        assert!(pixels.iter().all(|pixel| *pixel == pixels[0]));
    }

    let mut scene = Scene::new(&shader(false));
    scene.pipeline.vertices = layouts.to_vec();
    scene.buffer(0, BufferUsage::VERTEX, &floats(&vertices));
    let frame = scene.draw(vec![
        Command::SetVertexBuffer(0, handle(0), 0, 64),
        Command::SetVertexBuffer(1, handle(0), 0, 8),
        Command::Draw(span(5, 8), span(2, 3)),
    ]);
    let refused = submit(&mut device(&shader(false), &layouts), &frame).unwrap_err();
    assert!(refused.contains("reads past a bound vertex"), "{refused}");

    // The first vertex after the slice, and one whose offset does not fit 32 bits.
    for base in [8, i32::MAX] {
        let mut scene = Scene::new(&shader(false));
        scene.pipeline.vertices = layouts.to_vec();
        scene.buffer(0, BufferUsage::VERTEX, &floats(&vertices));
        scene.buffer(1, BufferUsage::INDEX, &[0; 8]);
        let frame = scene.draw(vec![
            Command::SetVertexBuffer(0, handle(0), 0, 64),
            Command::SetVertexBuffer(1, handle(0), 0, 8),
            Command::SetIndexBuffer(handle(1), IndexFormat::Uint16, 0, 8),
            Command::DrawIndexed(span(0, 3), base, span(0, 1)),
        ]);
        let refused = submit(&mut device(&shader(false), &layouts), &frame).unwrap_err();
        assert!(refused.contains("starts past a bound vertex"), "{refused}");
    }
}

/// A pipeline with a depth bias leaves the depth of a later pipeline's pixels alone.
#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn a_depth_bias_ends_with_its_pipeline() {
    let wgsl = full(
        "@fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
            return vec4f(at.z, 0, 0, 1);
        }",
    );
    let mut frame = Scene::new(&wgsl).draw(triangles(3));
    let at = |frame: &Frame, found: fn(&Command) -> bool| frame.commands.iter().position(found);
    let begin = at(&frame, |c| matches!(c, Command::BeginRenderPass(_))).unwrap();
    let end = at(&frame, |c| matches!(c, Command::EndRenderPass)).unwrap();
    let mut first = frame.commands[begin..=end].to_vec();
    let Command::BeginRenderPass(pass) = &mut first[0] else {
        unreachable!()
    };
    pass.depth = Some(DepthAttachment {
        view: handle(1),
        load: DepthLoad::Clear(Scalar::new(1.0)),
        store: Store::Discard,
    });
    first[1] = Command::SetPipeline(handle(1));
    let Command::CreateRenderPipeline(_, desc) = &frame.commands[begin - 1] else {
        unreachable!()
    };
    let mut desc = desc.clone();
    desc.depth = Some(DepthState {
        format: Format::Depth32Float,
        write: true,
        compare: Compare::Less,
        bias_constant: 1 << 22,
        bias_slope: Scalar::new(0.0),
        stencil: StencilState::default(),
    });
    let side = Size {
        width: SIDE,
        height: SIDE,
    };
    let depth = TextureDesc {
        size: side,
        format: Format::Depth32Float,
        usage: TextureUsage::RENDER_ATTACHMENT,
        samples: SampleCount::One,
        layers: 0,
    };
    let made = [
        Command::CreateTexture(handle(1), depth),
        Command::CreateTextureView(handle(1), handle(1)),
        Command::CreateRenderPipeline(handle(1), desc),
    ];
    frame
        .commands
        .splice(begin..begin, made.into_iter().chain(first));
    let pixels = drawn(&wgsl, &frame);
    assert!((127..=128).contains(&pixels[0][0]), "{:?}", pixels[0]);
}

#[test]
#[ignore = "needs Mesa's EGL and OpenGL ES libraries"]
fn an_srgb_target_reads_back_encoded() {
    let wgsl =
        full("@fragment fn fragment() -> @location(0) vec4f { return vec4f(0.25, 0, 1, 0.5); }");
    let mut scene = Scene::new(&wgsl);
    let Command::CreateTexture(_, desc) = &mut scene.frame.commands[0] else {
        unreachable!()
    };
    desc.format = Format::Rgba8UnormSrgb;
    scene.pipeline.targets[0].format = Format::Rgba8UnormSrgb;
    let pixels = drawn(&wgsl, &scene.draw(triangles(3)));
    assert!(
        pixels.iter().all(|pixel| *pixel == [137, 0, 255, 128]),
        "{:?}",
        pixels[0]
    );
}
