//! The choice of a swapchain format and color space from the pairs the window advertises.
use super::*;

type Output = vk::SurfaceFormatKHR;
const SRGB: vk::ColorSpaceKHR = vk::ColorSpaceKHR::SRGB_NONLINEAR;
const BGRA: vk::Format = vk::Format::B8G8R8A8_UNORM;

pub(super) fn choose(
    platform: Option<SurfacePlatform>,
    formats: &[Output],
    format: vk::Format,
    can_blit: impl FnOnce(vk::Format) -> bool,
) -> std::result::Result<Output, Error> {
    use SurfacePlatform::*;
    let srgb = match platform {
        None | Some(Xlib | Wayland | Headless | Android) => false,
        #[cfg(feature = "win32-window")]
        Some(Win32) => true,
    };
    let choices = || formats.iter().filter(|f| !srgb || f.color_space == SRGB);
    if let Some(f) = choices().find(|f| f.format == format || f.format == vk::Format::UNDEFINED) {
        return Ok(Output { format, ..*f });
    }
    if let Some(f) = choices().find(|f| f.format == BGRA)
        && can_blit(BGRA)
    {
        return Ok(*f);
    }
    let space = if srgb { " sRGB" } else { "" };
    Err(format!(
        "unsupported{space} surface format {format:?}; fix: attach in an advertised{space} format"
    )
    .into())
}

#[cfg(all(test, feature = "win32-window"))]
#[test]
fn a_win32_window_only_presents_srgb_even_when_a_blit_swaps_the_channels() {
    let rgba = vk::Format::R8G8B8A8_UNORM;
    let direct = Output::default().format(rgba).color_space(SRGB);
    let p3 = direct.color_space(vk::ColorSpaceKHR::DISPLAY_P3_NONLINEAR_EXT);
    let swap = direct.format(BGRA);
    let pick = |list: &[Output], blit| choose(Some(SurfacePlatform::Win32), list, rgba, |_| blit);
    let any = vk::Format::UNDEFINED;
    for next in [direct, direct.format(any)] {
        let f = pick(&[p3, swap, next], true).unwrap();
        assert_eq!((f.format, f.color_space), (rgba, SRGB));
    }
    let mixed = [p3, p3.format(BGRA), swap];
    let f = pick(&mixed, true).unwrap();
    assert_eq!((f.format, f.color_space), (BGRA, SRGB));
    assert!(pick(&mixed, false).is_err());
    assert!(pick(&mixed[..2], true).is_err());
    assert!(pick(&[p3.format(any)], true).is_err());
    let f = choose(
        Some(SurfacePlatform::Wayland),
        &mixed,
        rgba,
        |_| unreachable!(),
    )
    .unwrap();
    assert_eq!((f.format, f.color_space), (rgba, p3.color_space));
}
