//! What a frame does, as calls of the current context.
use crate::{
    convert,
    ffi::{self, Context, Fence, Name, Texels, gl},
    objects::{Bound, Buffer, Group, Object, Objects, Pipeline, Texture},
};
use exact_gpu_device::*;
use exact_gpu_manifest::gles::{Fact, Place, Slot};
use std::{collections::BTreeMap, rc::Rc};

/// A copy of a texture that the processor reads when the GPU has done the frame.
pub(crate) struct Readback {
    id: ReadbackId,
    buffer: Name,
    size: Size,
    format: Format,
}

impl Readback {
    pub fn read(&self, cx: &Context) -> Option<ReplyBody> {
        let Size { width, height } = self.size;
        cx.glBindBuffer(gl::PIXEL_PACK_BUFFER, self.buffer.raw);
        let bytes = cx.buffer_read(gl::PIXEL_PACK_BUFFER, (width * height * 4) as usize);
        cx.glBindBuffer(gl::PIXEL_PACK_BUFFER, 0);
        let mut bytes = bytes?;
        // ES guarantees RGBA/UNSIGNED_BYTE for normalized color attachments.
        if self.format == Format::R8Unorm {
            for i in 0..bytes.len() / 4 {
                bytes[i] = bytes[i * 4];
            }
            bytes.truncate(bytes.len() / 4);
        }
        Some(ReplyBody::Readback {
            id: self.id,
            width,
            height,
            format: self.format,
            bytes,
        })
    }
}

/// The framebuffer of each set of attachments, by their textures' indices: a colour, then the
/// depth or `u32::MAX`.
pub(crate) type Framebuffers = BTreeMap<Vec<u32>, Name>;

/// What a pass has set. A draw first binds what changed since the last one.
#[derive(Default)]
struct Pass {
    pipeline: Option<Rc<Pipeline>>,
    groups: BTreeMap<u32, Rc<Group>>,
    vertices: BTreeMap<u32, (Rc<Buffer>, u64)>,
    index: Option<(Rc<Buffer>, IndexFormat, u64)>,
    groups_bound: bool,
    index_bound: bool,
    /// The base vertex and the first instance that the vertex buffers are bound for.
    vertices_bound: Option<(u32, u32)>,
    /// Attachments that the pass leaves undefined.
    discard: Vec<u32>,
}

pub(crate) struct Encoder<'a> {
    pub cx: &'a Rc<Context>,
    pub objects: &'a Objects,
    pub framebuffers: &'a mut Framebuffers,
    #[cfg(target_os = "android")]
    pub window: Option<&'a ffi::Window>,
    pub presentation: Presentation,
    pub frame: &'a Frame,
}

impl Encoder<'_> {
    /// Gives the GPU a frame's work, with a fence and the readbacks that wait for it when there
    /// is some.
    pub fn run(&mut self) -> Result<Option<(Fence, Vec<Readback>)>, String> {
        let (mut pass, mut readbacks, mut works) = (Pass::default(), Vec::new(), false);
        for c in &self.frame.commands {
            works |= !matches!(c, Command::Destroy(..)) && create_key(c).is_none();
            self.command(c, &mut pass, &mut readbacks)?;
        }
        if !works {
            return Ok(None);
        }
        let fence = Fence::new(self.cx)?;
        self.cx.glFlush();
        match self.cx.error() {
            Some(error) => Err(format!("OpenGL ES frame: {error}")),
            None => Ok(Some((fence, readbacks))),
        }
    }

    fn texture(&self, index: u32) -> &Rc<Texture> {
        match &self.objects[&(Kind::Texture as u32, index)] {
            Object::Texture(texture) => texture,
            _ => unreachable!("validated texture"),
        }
    }

    fn view(&self, index: u32) -> &Rc<Texture> {
        match &self.objects[&(Kind::TextureView as u32, index)] {
            Object::View(texture) => texture,
            _ => unreachable!("validated view"),
        }
    }

    fn buffer(&self, index: u32) -> &Rc<Buffer> {
        match &self.objects[&(Kind::Buffer as u32, index)] {
            Object::Buffer(buffer) => buffer,
            _ => unreachable!("validated buffer"),
        }
    }

    fn bytes(&self, range: ByteRange) -> &[u8] {
        arena(self.frame, range).expect("validated bytes")
    }

    fn command(
        &mut self,
        c: &Command,
        pass: &mut Pass,
        readbacks: &mut Vec<Readback>,
    ) -> Result<(), String> {
        let cx = self.cx;
        use Command::*;
        match c {
            WriteBuffer {
                buffer,
                offset,
                bytes,
            } => {
                let (into, bytes) = (self.buffer(buffer.index), self.bytes(*bytes));
                // This target disturbs neither the index buffer nor a binding point.
                cx.glBindBuffer(gl::COPY_WRITE_BUFFER, into.name.raw);
                cx.buffer_write(gl::COPY_WRITE_BUFFER, *offset as usize, bytes);
                into.show(cx, *offset, bytes.len() as u64);
            }
            WriteTexture(into, region, bytes, pitch, layer) => {
                self.write(into.index, region, *bytes, *pitch, [*layer, 0]);
            }
            WriteTextureMip(into, region, bytes, pitch, layer, level) => {
                self.write(into.index, region, *bytes, *pitch, [*layer, *level]);
            }
            CopyTexture {
                source,
                region,
                target,
                x,
                y,
            } => {
                let source = self.texture(source.index).clone();
                self.framebuffer(&[&source], None)?;
                let into = self.texture(target.index);
                cx.glBindTexture(into.target, into.name.raw);
                cx.glCopyTexSubImage2D(
                    into.target,
                    0,
                    *x as i32,
                    *y as i32,
                    region.x as i32,
                    region.y as i32,
                    region.width as i32,
                    region.height as i32,
                );
            }
            ReadTexture { texture, into } => {
                let texture = self.texture(texture.index).clone();
                let Size { width, height } = texture.desc.size;
                self.framebuffer(&[&texture], None)?;
                let buffer = Name::new(cx, ffi::Kind::Buffer);
                cx.glBindBuffer(gl::PIXEL_PACK_BUFFER, buffer.raw);
                let size = (width * height * 4) as usize;
                cx.buffer_store(gl::PIXEL_PACK_BUFFER, size, gl::STREAM_READ);
                cx.read_pixels(width, height);
                cx.glBindBuffer(gl::PIXEL_PACK_BUFFER, 0);
                readbacks.push(Readback {
                    id: *into,
                    buffer,
                    size: texture.desc.size,
                    format: texture.desc.format,
                });
            }
            BeginRenderPass(desc) => *pass = self.begin(desc)?,
            EndRenderPass => {
                if !pass.discard.is_empty() {
                    cx.invalidate(&pass.discard);
                }
                cx.glBindVertexArray(0);
            }
            SetPipeline(h) => {
                let Object::Pipeline(pipeline) =
                    &self.objects[&(Kind::RenderPipeline as u32, h.index)]
                else {
                    unreachable!("validated pipeline")
                };
                set_pipeline(cx, pipeline);
                pass.pipeline = Some(pipeline.clone());
                (pass.groups_bound, pass.index_bound) = (false, false);
                pass.vertices_bound = None;
            }
            SetBindGroup(slot, h) => {
                let Object::Group(group) = &self.objects[&(Kind::BindGroup as u32, h.index)] else {
                    unreachable!("validated group")
                };
                pass.groups.insert(*slot, group.clone());
                pass.groups_bound = false;
            }
            SetVertexBuffer(slot, h, offset, _) => {
                let buffer = self.buffer(h.index).clone();
                pass.vertices.insert(*slot, (buffer, *offset));
                pass.vertices_bound = None;
            }
            SetIndexBuffer(h, format, offset, _) => {
                pass.index = Some((self.buffer(h.index).clone(), *format, *offset));
                pass.index_bound = false;
            }
            SetViewport(v) => {
                let [x, y, width, height] =
                    [v.x, v.y, v.width, v.height].map(|side| side.value() as i32);
                cx.glViewport(x, y, width, height);
                cx.glDepthRangef(v.min_depth.value(), v.max_depth.value());
            }
            SetScissor(r) => {
                cx.glScissor(r.x as i32, r.y as i32, r.width as i32, r.height as i32);
            }
            SetBlendConstant(k) => {
                let [red, green, blue, alpha] =
                    [k.red, k.green, k.blue, k.alpha].map(Scalar::value);
                cx.glBlendColor(red, green, blue, alpha);
            }
            Draw(vertices, instances) => {
                let count = vertices.end - vertices.start;
                let drawn = instances.end - instances.start;
                if count > 0 && drawn > 0 {
                    let mode = prepare(cx, pass, 0, instances.start);
                    let first = vertices.start as i32;
                    cx.glDrawArraysInstanced(mode, first, count as i32, drawn as i32);
                }
            }
            DrawIndexed(indices, base, instances) => {
                let count = indices.end - indices.start;
                let drawn = instances.end - instances.start;
                if count > 0 && drawn > 0 {
                    let plan = &pass.pipeline.as_ref().expect("validated pipeline").plan;
                    // A driver of ES 3.1 may have no draw from a base vertex, so the buffers
                    // start there, unless the shader counts vertices.
                    let (moved, base) = match plan.counts || *base < 0 {
                        true => (0, *base),
                        false => (*base as u32, 0),
                    };
                    let mode = prepare(cx, pass, moved, instances.start);
                    let (buffer, format, offset) =
                        pass.index.as_ref().expect("validated index buffer");
                    if !std::mem::replace(&mut pass.index_bound, true) {
                        cx.glBindBuffer(gl::ELEMENT_ARRAY_BUFFER, buffer.name.raw);
                    }
                    let (kind, bytes) = convert::index(*format);
                    let offset = offset + u64::from(indices.start) * bytes;
                    cx.draw_indexed(mode, count, kind, offset, drawn, base);
                }
            }
            #[cfg(target_os = "android")]
            Present {
                target: PresentTarget::Surface { texture, .. },
            } => {
                self.presentation = Presentation::PresentSkipped;
                let source = self.texture(texture.index).clone();
                self.framebuffer(&[&source], None)?;
                self.presentation = self
                    .window
                    .expect("validated surface")
                    .present(source.desc.size)?;
            }
            Present { .. } => self.presentation = Presentation::NotReported,
            Destroy(..) => {}
            made => debug_assert!(create_key(made).is_some(), "preflight refuses {made:?}"),
        }
        Ok(())
    }

    fn write(
        &self,
        into: u32,
        region: &Rect,
        bytes: ByteRange,
        pitch: u32,
        [layer, level]: [u32; 2],
    ) {
        let into = self.texture(into);
        let pixel = convert::format(into.desc.format).expect("preflight admits the format");
        let at = Texels {
            level,
            layer,
            origin: [region.x, region.y],
            size: [region.width, region.height],
        };
        self.cx.glBindTexture(into.target, into.name.raw);
        let row = pitch / pixel.bytes;
        self.cx
            .texture_write(into.target, at, pixel, row, self.bytes(bytes));
    }

    /// Binds the framebuffer that draws into these textures.
    fn framebuffer(
        &mut self,
        colors: &[&Rc<Texture>],
        depth: Option<&Rc<Texture>>,
    ) -> Result<(), String> {
        let cx = self.cx;
        let key: Vec<_> = colors
            .iter()
            .map(|texture| texture.index)
            .chain([depth.map_or(u32::MAX, |texture| texture.index)])
            .collect();
        if let Some(made) = self.framebuffers.get(&key) {
            cx.glBindFramebuffer(gl::FRAMEBUFFER, made.raw);
            return Ok(());
        }
        let made = Name::new(cx, ffi::Kind::Framebuffer);
        cx.glBindFramebuffer(gl::FRAMEBUFFER, made.raw);
        let attach = |at, texture: &Texture| {
            let target = texture.target;
            cx.glFramebufferTexture2D(gl::FRAMEBUFFER, at, target, texture.name.raw, 0);
        };
        let points: Vec<_> = (gl::COLOR_ATTACHMENT0..).take(colors.len()).collect();
        for (at, texture) in points.iter().zip(colors) {
            attach(*at, texture);
        }
        if let Some(texture) = depth {
            attach(gl::DEPTH_ATTACHMENT, texture);
        }
        cx.draw_buffers(&points);
        let status = cx.glCheckFramebufferStatus(gl::FRAMEBUFFER);
        if status != gl::FRAMEBUFFER_COMPLETE {
            return Err(format!(
                "OpenGL ES framebuffer has status {status:#x}; fix: use the Vulkan device"
            ));
        }
        self.framebuffers.insert(key, made);
        Ok(())
    }

    fn begin(&mut self, desc: &PassDesc) -> Result<Pass, String> {
        let cx = self.cx;
        let colors = desc.colors.iter().map(|color| self.view(color.view.index));
        let colors: Vec<_> = colors.cloned().collect();
        let depth = desc.depth.as_ref();
        let depth = depth.map(|depth| self.view(depth.view.index).clone());
        self.framebuffer(&colors.iter().collect::<Vec<_>>(), depth.as_ref())?;
        let first = colors.first().or(depth.as_ref());
        let Size { width, height } = first.expect("validated attachments").desc.size;
        cx.glViewport(0, 0, width as i32, height as i32);
        cx.glDepthRangef(0.0, 1.0);
        cx.glScissor(0, 0, width as i32, height as i32);
        // A clear writes what the masks let through.
        cx.glColorMask(1, 1, 1, 1);
        cx.glDepthMask(1);
        let mut discard = vec![];
        for (at, color) in (0..).zip(&desc.colors) {
            if let ColorLoad::Clear(value) = &color.load {
                cx.clear_color(at, value.map(Scalar::value));
            }
            if color.store == Store::Discard {
                discard.push(gl::COLOR_ATTACHMENT0 + at);
            }
        }
        if let Some(depth) = &desc.depth {
            if let DepthLoad::Clear(value) = depth.load {
                cx.clear_depth(value.value());
            }
            if depth.store == Store::Discard {
                discard.push(gl::DEPTH_ATTACHMENT);
            }
        }
        Ok(Pass {
            discard,
            ..Pass::default()
        })
    }
}

fn switch(cx: &Context, what: u32, on: bool) {
    match on {
        true => cx.glEnable(what),
        false => cx.glDisable(what),
    }
}

fn set_pipeline(cx: &Context, pipeline: &Pipeline) {
    let desc = &pipeline.desc;
    cx.glUseProgram(pipeline.program.raw);
    cx.glBindVertexArray(pipeline.array.raw);
    // The baked vertex stage turns the picture over, so that a texture's first row is the top
    // one. A front face then turns the other way.
    cx.glFrontFace(match desc.front {
        FrontFace::Ccw => gl::CW,
        FrontFace::Cw => gl::CCW,
    });
    switch(cx, gl::CULL_FACE, desc.cull != Cull::None);
    cx.glCullFace(match desc.cull {
        Cull::Front => gl::FRONT,
        _ => gl::BACK,
    });
    switch(cx, gl::DEPTH_TEST, desc.depth.is_some());
    if let Some(depth) = &desc.depth {
        cx.glDepthFunc(convert::compare(depth.compare));
        cx.glDepthMask(depth.write.into());
    }
    // The offset moves the depth that a fragment shader reads, even without a depth test.
    let bias = desc.depth.as_ref();
    let bias = bias.map(|depth| (depth.bias_slope.value(), depth.bias_constant as f32));
    let (slope, constant) = bias.unwrap_or_default();
    switch(cx, gl::POLYGON_OFFSET_FILL, (slope, constant) != (0.0, 0.0));
    cx.glPolygonOffset(slope, constant);
    if let Some(target) = desc.targets.first() {
        let mask = [1, 2, 4, 8].map(|bit| u8::from(target.write_mask & bit != 0));
        cx.glColorMask(mask[0], mask[1], mask[2], mask[3]);
        switch(cx, gl::BLEND, target.blend.is_some());
        if let Some(BlendState { color, alpha }) = &target.blend {
            let operation = convert::operation;
            cx.glBlendEquationSeparate(operation(color.operation), operation(alpha.operation));
            let [src, dst, src_alpha, dst_alpha] =
                [color.src, color.dst, alpha.src, alpha.dst].map(convert::factor);
            cx.glBlendFuncSeparate(src, dst, src_alpha, dst_alpha);
        }
    }
    // A strip restarts at the greatest index. A list has no index for that.
    let strip = desc.strip_index.is_some();
    switch(cx, gl::PRIMITIVE_RESTART_FIXED_INDEX, strip);
}

/// Binds what a draw reads, and gives its topology.
fn prepare(cx: &Context, pass: &mut Pass, base: u32, first_instance: u32) -> u32 {
    let pipeline = pass.pipeline.as_ref().expect("validated pipeline");
    if !std::mem::replace(&mut pass.groups_bound, true) {
        bind(cx, pipeline, &pass.groups);
    }
    // ES counts instances from zero, so the shader adds the first one and the buffers of
    // instances start there.
    if let Some((at, held)) = &pipeline.first_instance
        && held.replace(first_instance) != first_instance
    {
        cx.glUniform1ui(*at, first_instance);
    }
    let wanted = Some((base, first_instance));
    if std::mem::replace(&mut pass.vertices_bound, wanted) != wanted {
        for (slot, layout) in (0..).zip(&pipeline.desc.vertices) {
            // Preflight holds a draw to the slices that attributes read, and to no other.
            if layout.attributes.is_empty() {
                continue;
            }
            let (buffer, offset) = &pass.vertices[&slot];
            let first = match layout.step {
                VertexStep::Vertex => base,
                VertexStep::Instance => first_instance,
            };
            let offset = offset + u64::from(first) * layout.stride;
            cx.glBindVertexBuffer(slot, buffer.name.raw, offset as isize, layout.stride as i32);
        }
    }
    convert::topology(pipeline.desc.topology)
}

fn bind(cx: &Context, pipeline: &Pipeline, groups: &BTreeMap<u32, Rc<Group>>) {
    let bound = |(group, binding): Place| &groups[&group][&binding];
    let show = |unit: u32, target, texture: &Name, sampler| {
        cx.glActiveTexture(gl::TEXTURE0 + unit);
        cx.glBindTexture(target, texture.raw);
        cx.glBindSampler(unit, sampler);
    };
    for slot in &pipeline.plan.slots {
        match *slot {
            Slot::Uniform(unit, at) => {
                let Bound::Buffer(buffer, offset, size) = bound(at) else {
                    unreachable!("validated buffer")
                };
                // The store ends with a whole vector, as the block may.
                let size = size.next_multiple_of(16) as isize;
                let offset = *offset as isize;
                cx.glBindBufferRange(gl::UNIFORM_BUFFER, unit, buffer.name.raw, offset, size);
            }
            Slot::Storage(unit, at) => {
                let Bound::Buffer(buffer, ..) = bound(at) else {
                    unreachable!("validated buffer")
                };
                let texels = buffer.texels.as_ref().expect("validated usage");
                show(unit, gl::TEXTURE_2D, texels, 0);
            }
            Slot::Texture(unit, at, sampler) => {
                let Bound::Texture(texture) = bound(at) else {
                    unreachable!("validated texture")
                };
                let sampler = sampler.map_or(0, |at| match bound(at) {
                    Bound::Sampler(sampler) => sampler.name.raw,
                    _ => unreachable!("validated sampler"),
                });
                show(unit, texture.target, &texture.name, sampler);
            }
            Slot::Facts(_) => {}
        }
    }
    for ((unit, facts), (block, held)) in pipeline.plan.facts.iter().zip(&pipeline.facts) {
        let value = |fact: &Fact| match *fact {
            Fact::Levels(at) => match bound(at) {
                Bound::Texture(texture) => texture.levels,
                _ => unreachable!("validated texture"),
            },
            Fact::Bytes(at) => match bound(at) {
                Bound::Buffer(_, _, size) => *size as u32,
                _ => unreachable!("validated buffer"),
            },
        };
        let mut values: Vec<_> = facts.iter().map(value).collect();
        values.resize(values.len().next_multiple_of(4), 0);
        cx.glBindBuffer(gl::UNIFORM_BUFFER, block.raw);
        if *held.borrow() != values {
            let bytes: Vec<_> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
            // A new store, because the GPU may still read the last one.
            let usage = gl::DYNAMIC_DRAW;
            cx.buffer_data(gl::UNIFORM_BUFFER, bytes.len(), Some(&bytes), usage);
            held.replace(values);
        }
        let size = held.borrow().len() as isize * 4;
        cx.glBindBufferRange(gl::UNIFORM_BUFFER, *unit, block.raw, 0, size);
    }
}
