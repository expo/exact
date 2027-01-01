//! Resolve the colour between authored stops only after the host has supplied its colours.
use alloc::vec::Vec;
use exact_color::{ramp, Interpolation, Space, Wide};
use exact_scene::{GradientRamp, GradientStop};

/// # Safety
/// The caller exclusively holds the ramp and lends the interpolation string for this call.
#[no_mangle]
pub unsafe extern "C" fn exact_apple_mix_gradient(
    row: *mut GradientRamp,
    method: *const core::ffi::c_char,
) {
    let row = &mut *row;
    let method = core::ffi::CStr::from_ptr(method)
        .to_str()
        .unwrap_or_default();
    let Some(stops) = row.stops.get(..row.count as usize) else {
        return;
    };
    if let [last] = stops {
        row.stops[1] = GradientStop::new(1., last.rgba);
        row.count = 2;
        return;
    }
    let max = row.stops.len();
    let baked = if method.is_empty() {
        let colours: Vec<_> = stops.iter().map(|s| (s.at, s.rgba)).collect();
        ramp::thinned(
            &ramp::premultiplied(&colours),
            stops.iter().map(|s| s.at),
            max,
        )
    } else {
        let Some((how, _)) = Interpolation::parse(&method.split_whitespace().collect::<Vec<_>>())
        else {
            return;
        };
        let colours: Vec<_> = stops
            .iter()
            .map(|s| {
                let [r, g, b, a] = s.rgba.to_be_bytes().map(|v| f64::from(v) / 255.);
                (s.at, Wide::new(Space::Srgb, [r, g, b], a))
            })
            .collect();
        ramp::baked(&colours, how, max)
    };
    if let Some(baked) = baked {
        row.count = baked.len() as u32;
        for (stop, &[at, rgba]) in row.stops.iter_mut().zip(baked.iter()) {
            *stop = GradientStop::new(f32::from_bits(at), rgba);
        }
    }
}
