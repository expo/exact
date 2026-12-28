use super::*;
pub(crate) struct SparseAtlas {
    pub residency: AtlasResidency,
    pub fence: Obj<dyn MTLFence>,
    // Metal needs the heap for subsequent tile mappings, even after texture creation.
    _heap: Obj<dyn MTLHeap>,
}

pub(crate) fn sparse_atlas(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &TextureDesc,
    budget: usize,
    clear_bytes: usize,
) -> Option<(Obj<dyn MTLTexture>, SparseAtlas)> {
    if !device.supportsFamily(MTLGPUFamily::Apple6) || cfg!(target_env = "sim") {
        return None;
    }
    let spec = encode::describe(desc, 1)?;
    // SAFETY: atlas_texture selects a single-sample RGBA8 2D image.
    let tile = unsafe {
        device.sparseTileSizeWithTextureType_pixelFormat_sampleCount(
            spec.textureType(),
            spec.pixelFormat(),
            1,
        )
    };
    let tile = Size {
        width: tile.width.try_into().ok()?,
        height: tile.height.try_into().ok()?,
    };
    let state = AtlasResidency::new(desc.size, tile, budget).ok()?;
    let pitch = (tile.width as usize)
        .checked_mul(4)?
        .checked_next_multiple_of(256)?;
    if pitch.checked_mul(tile.height as usize)? > clear_bytes {
        return None;
    }
    let count = u64::from(desc.size.width.div_ceil(tile.width))
        * u64::from(desc.size.height.div_ceil(tile.height));
    if count <= budget as u64 {
        return None;
    }
    let heap = MTLHeapDescriptor::new();
    heap.setType(MTLHeapType::Sparse);
    heap.setStorageMode(MTLStorageMode::Private);
    heap.setHazardTrackingMode(MTLHazardTrackingMode::Tracked);
    // Filling a sparse heap to its last page can silently drop the first
    // mapping under load. Keep one page free without raising the resident limit.
    let pages = budget.checked_add(1)?;
    heap.setSize(device.sparseTileSizeInBytes().checked_mul(pages)?);
    let storage = device.newHeapWithDescriptor(&heap)?;
    let texture = storage.newTextureWithDescriptor(&spec)?;
    let fence = device.newFence()?;
    (texture.isSparse() && texture.firstMipmapInTail() > 0).then_some((
        texture,
        SparseAtlas {
            residency: state,
            fence,
            _heap: storage,
        },
    ))
}

pub(crate) fn map_tiles(
    encoder: &ProtocolObject<dyn MTLResourceStateCommandEncoder>,
    texture: &ProtocolObject<dyn MTLTexture>,
    mode: MTLSparseTextureMappingMode,
    tiles: impl Iterator<Item = AtlasTile>,
) {
    for tile in tiles {
        let region = MTLRegion {
            origin: MTLOrigin {
                x: tile.x as usize,
                y: tile.y as usize,
                z: 0,
            },
            size: MTLSize {
                width: 1,
                height: 1,
                depth: 1,
            },
        };
        // SAFETY: The validated delta names in-bounds tiles at level and
        // slice zero. The command buffer retains the texture through completion.
        unsafe {
            encoder.updateTextureMapping_mode_region_mipLevel_slice(texture, mode, region, 0, 0)
        };
    }
}
