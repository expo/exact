use super::*;

pub(super) struct RateMap {
    pub screen: Size,
    pub raw: Obj<dyn MTLRasterizationRateMap>,
    horizontal: Vec<f32>,
    vertical: Vec<f32>,
}

fn validate(screen: Size, horizontal: &[f32], vertical: &[f32]) -> Result<(), String> {
    for (axis, extent) in [(horizontal, screen.width), (vertical, screen.height)] {
        if axis.is_empty()
            || axis.len() > extent as usize
            || extent > 16384
            || !axis.iter().all(|&x| x > 0. && x <= 1.)
        {
            return Err("Metal rate map requires a nonempty screen and positive rates up to one, at most one per pixel".into());
        }
    }
    Ok(())
}

impl MetalDevice {
    pub fn supports_rasterization_rate_map(&self) -> bool {
        ffi::supports_rate_map(&self.raw)
    }

    /// Apply a single-layer map to this pass ID. Attachments retain their
    /// logical screen size. The returned size bounds the physical output
    /// that a subsequent reconstruction pass should sample.
    pub fn set_rasterization_rate_map(
        &mut self,
        pass: u32,
        screen: Size,
        horizontal: &[f32],
        vertical: &[f32],
    ) -> Result<Size, String> {
        validate(screen, horizontal, vertical)?;
        if !self.supports_rasterization_rate_map() {
            return Err("Metal rasterization rate maps unavailable".into());
        }
        let (raw, physical) = ffi::native("create rasterization rate map", || {
            ffi::rate_map(&self.raw, screen, horizontal, vertical)
        })??;
        self.rate_maps.insert(
            pass,
            RateMap {
                screen,
                raw,
                horizontal: horizontal.to_vec(),
                vertical: vertical.to_vec(),
            },
        );
        Ok(physical)
    }

    pub fn clear_rasterization_rate_map(&mut self, pass: u32) {
        self.rate_maps.remove(&pass);
    }

    pub(super) fn restore_rate_maps(&mut self, previous: &Self) -> Result<(), String> {
        for (&pass, map) in &previous.rate_maps {
            self.set_rasterization_rate_map(pass, map.screen, &map.horizontal, &map.vertical)?;
        }
        Ok(())
    }
}

#[test]
fn rasterization_rate_map_limits() {
    let screen = Size {
        width: 8,
        height: 2,
    };
    validate(screen, &[0.5, 1., 0.5], &[1.]).unwrap();
    for invalid in [&[][..], &[f32::NAN], &[0.], &[-0.1], &[1.01], &[1.; 3]] {
        assert!(validate(screen, &[1.], invalid).is_err());
    }
}
