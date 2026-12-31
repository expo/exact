//! Windows measures the pointer and glass margins in pixels. The page keeps the width in DIPs.
//! Every `dpi` here includes the system's text scale, as the painted page does.
const SLOP: i32 = 4;

pub(crate) fn width(x: i32, dpi: u32) -> i32 {
    let dpi = dpi.max(96) as i32;
    ((x * 96 + dpi / 2) / dpi).clamp(160, 320)
}

pub(crate) fn pixels(dip: i32, dpi: u32) -> i32 {
    (dip * dpi.max(96) as i32 + 48) / 96
}

/// Whether a press at `x` takes the divider of a pane that is `dip` wide.
pub(crate) fn covers(x: i32, dip: i32, dpi: u32) -> bool {
    (x - pixels(dip, dpi)).abs() <= SLOP
}

pub(crate) fn extend(
    pane: Option<i32>,
    dpi: u32,
    #[cfg(feature = "titlebar")] caption: Option<(&crate::caption::Caption, Option<i32>)>,
    apply: impl FnOnce((i32, i32)) -> bool,
) -> bool {
    let request = (pixels(pane.unwrap_or_default(), dpi), 0);
    #[cfg(feature = "titlebar")]
    if let Some((bar, height)) = caption {
        return bar.extend(Some(request), height, apply);
    }
    apply(request)
}
