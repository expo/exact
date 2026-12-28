//! Metal compute pass encoder and pipeline construction (LLP 1232.002 D3).
use super::*;

pub(super) fn prepare_compute_pipeline(
    device: &ProtocolObject<dyn MTLDevice>,
    frame: &Frame,
    d: &ComputePipelineDesc,
    variant: &BakedMetalVariant,
    libraries: &StageLibraries,
    programs: &[MeshProgram],
    minimums: validate::BindingSizes,
) -> Result<ComputeState, String> {
    let name = arena(frame, d.entry)?;
    let selected = programs
        .iter()
        .filter_map(|p| p.compute)
        .find(|(entry, _)| entry.as_bytes() == name)
        .map_or(name, |(_, native)| native.as_bytes());
    let held = variant
        .stage(selected, Stages::Compute)
        .ok_or("missing Metal compute stage map")?;
    let (slots, library) = (held.slots, &libraries.raw[held.library]);
    let function = ffi::stage_function(library, &slots.entry_msl, &libraries.constants)?;
    let state = ffi::compute_pipeline(device, &function)?;
    let [wx, wy, wz] = slots.workgroup_size;
    let total = u64::from(wx)
        .saturating_mul(u64::from(wy))
        .saturating_mul(u64::from(wz));
    let pipeline_max = state.maxTotalThreadsPerThreadgroup() as u64;
    if total == 0 || total > pipeline_max {
        return Err(format!(
            "Metal compute workgroup_size {:?} ({total} threads) exceeds pipeline maxTotalThreadsPerThreadgroup ({pipeline_max}); fix: reduce the shader workgroup size",
            slots.workgroup_size
        ));
    }
    let buffers = held
        .entry
        .bindings
        .iter()
        .filter_map(|b| match b.kind {
            BindingKind::StorageReadWrite => Some((b.group, b.binding, true)),
            BindingKind::Uniform | BindingKind::StorageRead => Some((b.group, b.binding, false)),
            _ => None,
        })
        .collect();
    Ok(ComputeState {
        buffers,
        state,
        slots: slots.clone(),
        workgroup_size: slots.workgroup_size,
        minimums,
    })
}

pub(super) fn compute(
    scope: &ffi::EncoderScope<'_>,
    commands: &[Command],
    r: &Resources,
    sample: Option<(&ProtocolObject<dyn MTLCounterSampleBuffer>, usize, usize)>,
    count: &mut MetalCounters,
) -> Result<(), String> {
    let raw_enc = if let Some((buf, start, end)) = sample {
        let desc = MTLComputePassDescriptor::computePassDescriptor();
        ffi::attach_compute_timestamps(&desc, buf, start, end);
        scope.cmd.computeCommandEncoderWithDescriptor(&desc)
    } else {
        scope.cmd.computeCommandEncoder()
    }
    .ok_or("Metal compute encoder allocation failed")?;
    let enc = scope.open(raw_enc);
    count.encoders_opened(1);

    // A serial compute encoder orders dependent dispatches. Reset logical
    // bindings at each pass even though the native encoder remains open.
    for body in commands.split(|c| matches!(c, Command::EndComputePass)) {
        let body = match body {
            [Command::BeginComputePass(_), rest @ ..] => rest,
            _ => body,
        };
        encode_pass(&enc, body, r, count);
    }
    enc.end();
    Ok(())
}

fn encode_pass(
    enc: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    commands: &[Command],
    r: &Resources,
    count: &mut MetalCounters,
) {
    let mut pipeline: Option<(u32, &ComputeState)> = None;
    let mut pipeline_dirty = true;
    let mut dirty_groups = 0u8;
    let mut last_group = None;
    let mut groups: [Option<&[(u32, Bound)]>; 8] = [None; 8];
    let mut lengths = [0u64; BUFFER_LIMIT as usize];
    let mut sizes_valid = false;

    for c in commands {
        match c {
            Command::SetComputePipeline(h) => {
                if pipeline.is_some_and(|(index, _)| index == h.index) {
                    continue;
                }
                let p = r.compute_pipeline(h.index);
                enc.setComputePipelineState(&p.state);
                count.pipeline_sets(1);
                pipeline = Some((h.index, p));
                pipeline_dirty = true;
                sizes_valid = false;
            }
            Command::SetComputeBindGroup(i, h) => {
                if last_group.replace((*i, h.index)) == Some((*i, h.index)) {
                    continue;
                }
                count.bind_group_lookups(1);
                let group = &**r.group(h.index);
                let slot = *i as usize;
                let changed =
                    groups[slot].is_none_or(|old| !std::ptr::eq(old.as_ptr(), group.as_ptr()));
                if changed {
                    groups[slot] = Some(group);
                    dirty_groups |= 1u8 << slot;
                }
            }
            Command::DispatchWorkgroups(..) | Command::DispatchWorkgroupsIndirect(..) => {
                let (_, p) = pipeline.expect("validated compute pipeline");
                if pipeline_dirty || dirty_groups != 0 {
                    let s = &p.slots;
                    let mut sizes_changed = !sizes_valid;
                    for b in &s.bindings {
                        if !pipeline_dirty && (dirty_groups & (1u8 << b.group)) == 0 {
                            continue;
                        }
                        let entries = groups[b.group as usize].expect("validated compute group");
                        let bound = render::find_binding(entries, b.binding);
                        let slot = b
                            .buffer
                            .or(b.texture)
                            .or(b.sampler)
                            .expect("verified namespace");
                        if let Bound::Buffer(_, _, size) = bound
                            && lengths[slot as usize] != *size
                        {
                            lengths[slot as usize] = *size;
                            sizes_changed = true;
                        }
                        ffi::compute_bind(enc, slot, bound);
                        count.resource_binds(1);
                    }
                    if let Some(slot) = s.sizes_buffer_slot
                        && sizes_changed
                    {
                        render::with_packed_sizes(s, &lengths, |words| {
                            ffi::compute_sizes(enc, slot, words);
                        });
                        count.size_uploads(1);
                        sizes_valid = true;
                    }
                    pipeline_dirty = false;
                    dirty_groups = 0;
                }
                match c {
                    Command::DispatchWorkgroups(x, y, z) => {
                        ffi::dispatch(enc, [*x, *y, *z], p.workgroup_size);
                    }
                    Command::DispatchWorkgroupsIndirect(buf, offset) => {
                        ffi::dispatch_indirect(
                            enc,
                            r.buffer(buf.index),
                            *offset as usize,
                            p.workgroup_size,
                        );
                    }
                    _ => unreachable!(),
                }
                count.draws(1);
            }
            _ => unreachable!("validated compute pass"),
        }
    }
}
