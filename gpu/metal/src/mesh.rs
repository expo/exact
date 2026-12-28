//! Optional Metal object and mesh stages for indirect render pipelines.
#![allow(unsafe_code)]
#[cfg(target_os = "macos")]
use super::*;

/// Each entry binds one read-only buffer at its position in the stage list.
#[derive(Clone, Copy)]
pub enum MeshBuffer {
    Binding {
        group: u32,
        binding: u32,
        minimum: u64,
    },
    /// The draw's indirect buffer, bound from byte zero.
    Indirect { minimum: u64 },
}

/// A native replacement for a portable indirect draw. The render pass,
/// attachment formats, blending, depth and culling come from its pipeline.
pub struct MeshProgram {
    pub vertex: &'static str,
    /// Optional (portable, native) entry names for the grid producer.
    pub compute: Option<(&'static str, &'static str)>,
    pub library: &'static [u8],
    pub object: Option<&'static str>,
    pub mesh: &'static str,
    pub fragment: Option<&'static str>,
    pub object_buffers: &'static [MeshBuffer],
    pub mesh_buffers: &'static [MeshBuffer],
    pub fragment_buffers: &'static [MeshBuffer],
    pub object_threads: usize,
    pub mesh_threads: usize,
    pub payload_bytes: usize,
    pub max_mesh_groups: usize,
    /// Byte distance from the portable draw arguments to three u32 grid dimensions.
    pub grid_offset: u64,
}

#[cfg(target_os = "macos")]
impl MetalDevice {
    /// Register before creating pipelines. Unsupported devices keep both
    /// the portable grid producer and its matching indirect draw.
    ///
    /// # Safety
    /// Supply trusted libraries and unique entry names. The native compute
    /// entry must share the portable layout. All submitted grids, shader
    /// accesses and buffer layouts must satisfy the registered functions.
    pub unsafe fn set_mesh_programs(&mut self, programs: &'static [MeshProgram]) -> bool {
        if !self.raw.supportsFamily(MTLGPUFamily::Apple9) || !valid(programs) {
            return false;
        }
        self.mesh_programs = programs;
        true
    }
}

#[cfg(target_os = "macos")]
fn valid(programs: &[MeshProgram]) -> bool {
    programs.iter().enumerate().all(|(i, p)| {
        !p.vertex.is_empty()
            && !p.library.is_empty()
            && !p.mesh.is_empty()
            && p.grid_offset.is_multiple_of(4)
            && (1..=1024).contains(&p.mesh_threads)
            && (1..=1024).contains(&p.object_threads)
            && p.max_mesh_groups > 0
            && (p.object.is_some() || (p.object_buffers.is_empty() && p.payload_bytes == 0))
            && (p.fragment.is_some() || p.fragment_buffers.is_empty())
            && [p.object_buffers, p.mesh_buffers, p.fragment_buffers]
                .iter()
                .all(|stage| {
                    stage.len() <= 31
                        && stage
                            .iter()
                            .all(|b| !matches!(b,MeshBuffer::Binding{group,..} if *group>=8))
                })
            && programs[..i].iter().all(|other| {
                other.vertex != p.vertex
                    && !matches!((p.compute,other.compute),(Some((a,_)),Some((b,_))) if a==b)
            })
    })
}

#[cfg(target_os = "macos")]
impl MeshProgram {
    pub(super) fn create(
        &self,
        device: &ProtocolObject<dyn MTLDevice>,
        portable: &MTLRenderPipelineDescriptor,
        d: &PipelineDesc,
    ) -> Result<Obj<dyn MTLRenderPipelineState>, String> {
        let data = dispatch2::DispatchData::from_bytes(self.library);
        let lib = device
            .newLibraryWithData_error(&data)
            .map_err(|e| ffi::error_text(Some(&e)))?;
        let function = |name: &str| -> Result<_, String> {
            lib.newFunctionWithName(&*ffi::shader_name(name)?)
                .ok_or_else(|| format!("missing Metal function {name}"))
        };
        let desc = MTLMeshRenderPipelineDescriptor::new();
        let object = self.object.map(function).transpose()?;
        let mesh = function(self.mesh)?;
        let fragment = self.fragment.map(function).transpose()?;
        // SAFETY: registered functions come from the same trusted library.
        // The portable pipeline has already validated its attachment slots.
        unsafe {
            desc.setObjectFunction(object.as_deref());
            desc.setMeshFunction(Some(&mesh));
            desc.setFragmentFunction(fragment.as_deref());
            desc.setRasterSampleCount(samples(d.samples));
            for i in 0..d.targets.len() {
                let attachment = ffi::pipeline_color(portable, i)?;
                desc.colorAttachments()
                    .setObject_atIndexedSubscript(Some(&attachment), i);
            }
        }
        desc.setDepthAttachmentPixelFormat(portable.depthAttachmentPixelFormat());
        if object.is_some() {
            desc.setMaxTotalThreadsPerObjectThreadgroup(self.object_threads);
            desc.setPayloadMemoryLength(self.payload_bytes);
            desc.setMaxTotalThreadgroupsPerMeshGrid(self.max_mesh_groups);
        }
        desc.setMaxTotalThreadsPerMeshThreadgroup(self.mesh_threads);
        device
            .newRenderPipelineStateWithMeshDescriptor_options_reflection_error(
                &desc,
                MTLPipelineOption::empty(),
                None,
            )
            .map_err(|e| ffi::error_text(Some(&e)))
    }

    pub(super) fn encode(
        &self,
        enc: &Encoder,
        groups: &[Option<&[(u32, Bound)]>],
        indirect: &ProtocolObject<dyn MTLBuffer>,
        offset: u64,
    ) -> Result<(), String> {
        let grid = offset
            .checked_add(self.grid_offset)
            .filter(|&n| n <= (indirect.length() as u64).saturating_sub(12))
            .ok_or("mesh grid outside indirect buffer")?;
        for (stage, bindings) in [
            self.object_buffers,
            self.mesh_buffers,
            self.fragment_buffers,
        ]
        .into_iter()
        .enumerate()
        {
            for (slot, source) in bindings.iter().enumerate() {
                let (buffer, start, minimum) = match *source {
                    MeshBuffer::Indirect { minimum } => (indirect, 0, minimum),
                    MeshBuffer::Binding {
                        group,
                        binding,
                        minimum,
                    } => {
                        let Some((_, Bound::Buffer(b, start, len))) = groups[group as usize]
                            .and_then(|g| g.iter().find(|(key, _)| *key == binding))
                        else {
                            return Err("missing mesh buffer".into());
                        };
                        if *len < minimum {
                            return Err("mesh binding truncated".into());
                        }
                        (&**b, *start, minimum)
                    }
                };
                if start >= buffer.length() || minimum > (buffer.length() - start) as u64 {
                    return Err("mesh buffer truncated".into());
                }
                // SAFETY: registration bounds each slot and group. The draw
                // retains the buffers and the bound range was checked above.
                unsafe {
                    match stage {
                        0 => enc.setObjectBuffer_offset_atIndex(Some(buffer), start, slot),
                        1 => enc.setMeshBuffer_offset_atIndex(Some(buffer), start, slot),
                        _ => enc.setFragmentBuffer_offset_atIndex(Some(buffer), start, slot),
                    }
                }
            }
        }
        let threads = |width| MTLSize {
            width,
            height: 1,
            depth: 1,
        };
        // SAFETY: the three grid words fit the live indirect buffer. The
        // registered producer guarantees valid group counts for this device.
        unsafe {
            enc.drawMeshThreadgroupsWithIndirectBuffer_indirectBufferOffset_threadsPerObjectThreadgroup_threadsPerMeshThreadgroup(indirect,grid as usize,threads(self.object_threads),threads(self.mesh_threads));
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn mesh_registration_rejects_ambiguous_entries_and_invalid_slots() {
        let program = || MeshProgram {
            vertex: "portable",
            compute: Some(("produce", "produce_grid")),
            library: &[1],
            object: Some("object"),
            mesh: "mesh",
            fragment: None,
            object_buffers: &[MeshBuffer::Indirect { minimum: 16 }],
            mesh_buffers: &[MeshBuffer::Binding {
                group: 7,
                binding: 2,
                minimum: 8,
            }],
            fragment_buffers: &[],
            object_threads: 32,
            mesh_threads: 32,
            payload_bytes: 16,
            max_mesh_groups: 1,
            grid_offset: 16,
        };
        assert!(valid(&[program()]));
        assert!(!valid(&[program(), program()]));
        assert!(!valid(&[
            program(),
            MeshProgram {
                vertex: "other",
                ..program()
            }
        ]));
        assert!(!valid(&[MeshProgram {
            grid_offset: 3,
            ..program()
        }]));
        assert!(!valid(&[MeshProgram {
            object: None,
            ..program()
        }]));
        assert!(!valid(&[MeshProgram {
            mesh_buffers: &[MeshBuffer::Binding {
                group: 8,
                binding: 0,
                minimum: 4
            }],
            ..program()
        }]));
    }
}
