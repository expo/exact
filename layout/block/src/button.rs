//! HTML's button layout (HTML §15.5.3) as the pinned browser does it: a button's content is
//! centred safely in its height, and in block flow its automatic width fits its content.
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use exact_layout::*;

/// Prepare a button's computed style: a block or inline-block button centres
/// its content; a flex or grid button keeps its formatting context.
pub fn configure_button_content(style: &mut BoxStyle) -> Result<(), &'static str> {
    if !matches!(
        style.leaf_sizing,
        LeafSizing::Intrinsic | LeafSizing::Button
    ) {
        return Err("button-content-layout");
    }
    match style.display {
        Display::Block | Display::InlineBlock => style.align_content = AlignContent::Center,
        Display::None
        | Display::Flex
        | Display::Grid
        | Display::InlineFlex
        | Display::InlineGrid => (),
        _ => return Err("button-content-layout"),
    }
    style.leaf_sizing = LeafSizing::Button;
    Ok(())
}

/// Whether a box in a block container is a button whose automatic width fits its content: a
/// block-level one that neither floats nor is positioned. Every other container shrinks an
/// automatic width itself, or stretches a button as it does any box.
pub(crate) fn button_fits(style: &BoxStyle) -> bool {
    BUTTON_BOXES
        && style.leaf_sizing == LeafSizing::Button
        && matches!(
            style.display,
            Display::Block | Display::Flex | Display::Grid
        )
        && style.size[0].is_auto()
        && style.float == FloatSide::None
        && !crate::positioned(style)
}

/// Gives a button on a line that has no line itself the end of its content box as its baseline.
/// Its other containers align it as any box without a line.
pub(crate) fn add_baseline(style: &BoxStyle, button: &Fragment, lines: &mut Baselines) {
    if BUTTON_BOXES && style.leaf_sizing == LeafSizing::Button && *lines == Baselines::default() {
        lines.last = Some(button.size.height - button.padding.bottom - button.border.bottom);
    }
}
