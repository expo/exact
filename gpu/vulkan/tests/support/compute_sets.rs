use super::compute_passes::{compute_frame, h};
use super::*;

#[cfg(debug_assertions)]
#[test]
#[ignore = "requires a Vulkan driver"]
fn compute_rebinds_disturbed_sets() {
    let mut d = native(Capabilities::default());
    let (wgsl, shader) = baked_compute();
    d.register(vec![shader.clone()]).unwrap();
    let (mut frame, _) = compute_frame(wgsl, false);
    let commands = &mut frame.commands;
    let end = commands
        .iter()
        .position(|c| matches!(c, Command::EndComputePass))
        .unwrap();
    commands.truncate(end);
    // The fixture's two pipelines have incompatible set 0. Give the first
    // pipeline a second set, and sample mip 0 throughout this single pass.
    let first = commands
        .iter()
        .position(|c| matches!(c, Command::CreatePipelineLayout(..)))
        .unwrap();
    commands.splice(
        first..=first,
        [
            Command::CreateBindGroupLayout(
                h(2),
                vec![BindingLayout {
                    binding: 0,
                    visibility: Stages::Compute,
                    kind: BindingKind::TextureUnfilterable,
                }],
            ),
            Command::CreateBindGroup(
                h(2),
                h(2),
                vec![Binding {
                    binding: 0,
                    resource: BindingResource::Texture(h(2)),
                }],
            ),
            Command::CreatePipelineLayout(h(0), vec![h(0), h(2)]),
        ],
    );
    for cmd in commands.iter_mut() {
        if let Command::CreateBindGroup(id, _, entries) = cmd
            && *id == h(1)
        {
            entries[1].resource = BindingResource::Texture(h(2));
        }
    }
    commands.insert(commands.len() - 1, Command::SetComputeBindGroup(1, h(2)));
    commands.extend([
        Command::SetComputePipeline(h(1)),
        Command::SetComputeBindGroup(0, h(1)),
        Command::DispatchWorkgroups(1, 1, 1),
        Command::SetComputePipeline(h(0)),
        Command::SetComputeBindGroup(0, h(0)),
        Command::DispatchWorkgroups(1, 1, 1),
        Command::DispatchWorkgroups(1, 1, 1),
        Command::EndComputePass,
    ]);
    d.reset_counters();
    replay(&mut d, SubmissionId(1), &rewrite(&frame, &[(wgsl, shader)]));
    // The final repeated dispatch should reuse both sets.
    assert_eq!(d.counters().descriptor_binds, 2 + 1 + 2);
    assert_clean(d, "compute layout switches");
}

#[test]
#[ignore = "requires a Vulkan driver"]
fn compute_storage_aliases_share_one_transition_per_dispatch() {
    use crate::hazards::{Access, Layout};
    let mut d = native(Capabilities::default());
    let (wgsl, shader) = baked_compute();
    d.register(vec![shader.clone()]).unwrap();
    let (mut frame, _) = compute_frame(wgsl, false);
    let commands = &mut frame.commands;
    let end = commands
        .iter()
        .position(|c| matches!(c, Command::CreatePipelineLayout(..)))
        .unwrap();
    commands.truncate(end);
    for cmd in commands.iter_mut() {
        if let Command::CreateMipTexture(_, desc, levels) = cmd {
            desc.size = Size {
                width: 8,
                height: 8,
            };
            *levels = 3;
        }
    }
    let entry = ByteRange {
        offset: frame.bytes.len() as u32,
        length: "write_pair".len() as u32,
    };
    frame.bytes.extend_from_slice(b"write_pair");
    commands.extend([
        Command::CreateBindGroupLayout(
            h(1),
            vec![BindingLayout {
                binding: 0,
                visibility: Stages::Compute,
                kind: BindingKind::StorageTextureWriteR32Float,
            }],
        ),
        Command::CreatePipelineLayout(h(0), vec![h(0), h(1)]),
        Command::CreateComputePipeline(
            h(0),
            ComputePipelineDesc {
                layout: h(0),
                shader: h(0),
                entry,
            },
        ),
    ]);
    // Group 0 writes mip 1 through view 3. Group 1 writes a different
    // texel through view 4 (also mip 1), then switches to mip 2.
    for (id, mip) in [(4, 1), (5, 2)] {
        commands.extend([
            Command::CreateTextureViewMip {
                handle: h(id),
                texture: h(2),
                base_mip: mip,
                mip_count: 1,
            },
            Command::CreateBindGroup(
                h(id),
                h(1),
                vec![Binding {
                    binding: 0,
                    resource: BindingResource::Texture(h(id)),
                }],
            ),
        ]);
    }
    let pass = commands.len();
    commands.extend([
        Command::BeginComputePass(ComputePassDesc {
            reads: vec![h(2)],
            writes: vec![h(3), h(5)],
            pass: 1,
        }),
        Command::SetComputePipeline(h(0)),
        Command::SetComputeBindGroup(0, h(0)),
        Command::SetComputeBindGroup(1, h(4)),
        Command::DispatchWorkgroups(1, 1, 1),
        Command::SetComputeBindGroup(1, h(5)),
        Command::DispatchWorkgroups(1, 1, 1),
        Command::EndComputePass,
    ]);
    let frame = rewrite(&frame, &[(wgsl, shader)]);
    for (read, refusal) in [
        (true, "read/write hazard"),
        (false, "duplicate compute pass write"),
    ] {
        let mut bad = frame.clone();
        let Command::BeginComputePass(desc) = &mut bad.commands[pass] else {
            unreachable!()
        };
        if read {
            desc.reads.push(h(4));
        } else {
            desc.writes.push(h(4));
        }
        let Err(err) = d.check(&bad) else {
            panic!("conflicting declarations accepted")
        };
        assert_eq!(err.command_index, pass as u32);
        assert!(err.reason.contains(refusal), "{err:?}");
    }
    replay(&mut d, SubmissionId(1), &frame);
    let writes = Access::SHADER_STORAGE_WRITE | Access::SHADER_WRITE;
    let sources: Vec<_> =
        d.cx.trace
            .borrow()
            .images
            .iter()
            .filter(|(_, new, _, dst)| *new == Layout::GENERAL && dst.1.intersects(writes))
            .map(|(old, _, src, _)| (*old, src.1.intersects(writes)))
            .collect();
    // Only one initial transition for the aliases; the next dispatch
    // requires a write-after-write dependency and a fresh mip transition.
    assert_eq!(
        sources,
        [
            (Layout::TRANSFER_DST_OPTIMAL, false),
            (Layout::GENERAL, true),
            (Layout::TRANSFER_DST_OPTIMAL, false),
        ]
    );
    assert_clean(d, "simultaneous compute storage aliases");
}
