//! Single-level RGBA8 atlases. Tile coordinates are independent of pixel uploads.
use crate::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AtlasTile {
    pub x: u32,
    pub y: u32,
}

/// Ordinary creation for devices without sparse textures.
pub fn atlas_texture(size: Size) -> TextureDesc {
    TextureDesc {
        size,
        format: Format::Rgba8Unorm,
        usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST | TextureUsage::COPY_SRC,
        samples: SampleCount::One,
        layers: 0,
    }
}

/// A snapshot of a sparse atlas. Replace it only after the backend finishes
/// mapping and initializing the added tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasResidency {
    size: Size,
    tile: Size,
    capacity: usize,
    resident: BTreeSet<AtlasTile>,
}

impl AtlasResidency {
    pub fn new(size: Size, tile: Size, capacity: usize) -> Result<Self, String> {
        if [size.width, size.height, tile.width, tile.height].contains(&0) || capacity == 0 {
            return Err("atlas dimensions and tile capacity must be positive".into());
        }
        Ok(Self {
            size,
            tile,
            capacity,
            resident: BTreeSet::new(),
        })
    }

    pub fn tile_size(&self) -> Size {
        self.tile
    }

    pub fn resident(&self) -> &BTreeSet<AtlasTile> {
        &self.resident
    }

    pub fn region(&self, tile: AtlasTile) -> Option<Rect> {
        let x = tile.x.checked_mul(self.tile.width)?;
        let y = tile.y.checked_mul(self.tile.height)?;
        (x < self.size.width && y < self.size.height).then(|| Rect {
            x,
            y,
            width: self.tile.width.min(self.size.width - x),
            height: self.tile.height.min(self.size.height - y),
        })
    }

    pub fn with_tiles(&self, tiles: &[AtlasTile]) -> Result<Self, String> {
        let mut next = Self::new(self.size, self.tile, self.capacity)?;
        for &tile in tiles {
            self.region(tile).ok_or("tile outside atlas")?;
            next.resident.insert(tile);
            if next.resident.len() > self.capacity {
                return Err("atlas tile budget exceeded".into());
            }
        }
        Ok(next)
    }

    pub fn covers(&self, region: &Rect) -> bool {
        let Some(right) = region.x.checked_add(region.width) else {
            return false;
        };
        let Some(bottom) = region.y.checked_add(region.height) else {
            return false;
        };
        right <= self.size.width
            && bottom <= self.size.height
            && (region.y / self.tile.height..bottom.div_ceil(self.tile.height)).all(|y| {
                (region.x / self.tile.width..right.div_ceil(self.tile.width))
                    .all(|x| self.resident.contains(&AtlasTile { x, y }))
            })
    }
}

#[test]
fn atlas_edges_and_budget_are_transactional() {
    let size = Size {
        width: 257,
        height: 129,
    };
    let tile = Size {
        width: 128,
        height: 128,
    };
    let edge = AtlasTile { x: 2, y: 1 };
    let first = AtlasTile { x: 0, y: 0 };
    let state = AtlasResidency::new(size, tile, 1)
        .unwrap()
        .with_tiles(&[edge, edge])
        .unwrap();
    let pixel = Rect {
        x: 256,
        y: 128,
        width: 1,
        height: 1,
    };
    assert_eq!(state.region(edge), Some(pixel.clone()));
    assert!(state.covers(&pixel));
    assert!(!state.covers(&Rect {
        x: 255,
        width: 2,
        ..pixel
    }));
    assert!(state.with_tiles(&[edge, first]).is_err());
    assert!(
        state
            .with_tiles(&[AtlasTile { x: u32::MAX, y: 0 }])
            .is_err()
    );
    assert_eq!(state.resident(), &BTreeSet::from([edge]));
    assert!(!state.with_tiles(&[first]).unwrap().covers(&pixel));
}
