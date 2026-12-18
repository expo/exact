use super::STYLE_CHOICES;
use exact_plan::Plan;

/// The layout driver a plan's product links, as the path the generated links name.
/// Each solver is linked where a display form names it: a literal's keyword, or a
/// closed alternative of a computed binding. An open domain names them all.
pub fn layout_link(p: &Plan) -> &'static str {
    let (flex, grid) = exact_core_plan::solvers::<STYLE_CHOICES>(p);
    let buttons = p.nodes.iter().any(|n| exact_core_plan::button_box(p, &n));
    driver(p, flex, grid, buttons, false).0
}

pub(super) fn driver(
    p: &Plan,
    flex: bool,
    grid: bool,
    buttons: bool,
    tier2: bool,
) -> (&'static str, u32) {
    if !exact_core_plan::needs_layout(p) {
        return ("None", 0);
    }
    if !tier2 && exact_core_plan::plain_text_root(p) {
        return (
            "Some(exact_core_layout::driver_text_root)",
            exact_core_plan::TEXT_ROOT,
        );
    }
    // Only a possible column needs the driver that resumes a kept column.
    let name = if flex && !exact_core_plan::flex_columns(p) {
        match (tier2, grid, buttons) {
            (false, true, true) => {
                "Some(exact_core_layout::driver_grid_rows_buttons_without_inline)"
            }
            (false, true, false) => "Some(exact_core_layout::driver_grid_rows_without_inline)",
            (false, false, true) => "Some(exact_core_layout::driver_rows_buttons_without_inline)",
            (false, false, false) => "Some(exact_core_layout::driver_rows_without_inline)",
            (true, true, true) => "Some(exact_core_layout::driver_grid_rows_buttons_tier2)",
            (true, true, false) => "Some(exact_core_layout::driver_grid_rows_tier2)",
            (true, false, true) => "Some(exact_core_layout::driver_rows_buttons_tier2)",
            (true, false, false) => "Some(exact_core_layout::driver_rows_tier2)",
        }
    } else {
        match (tier2, grid, flex, buttons) {
            (false, true, true, true) => "Some(exact_core_layout::driver_all_without_inline)",
            (false, true, true, false) => {
                "Some(exact_core_layout::driver_grid_flex_without_inline)"
            }
            (false, true, false, true) => {
                "Some(exact_core_layout::driver_grid_buttons_without_inline)"
            }
            (false, true, false, false) => "Some(exact_core_layout::driver_grid_without_inline)",
            (false, false, true, true) => {
                "Some(exact_core_layout::driver_flex_buttons_without_inline)"
            }
            (false, false, true, false) => "Some(exact_core_layout::driver_flex_without_inline)",
            (false, false, false, true) => {
                "Some(exact_core_layout::driver_block_buttons_without_inline)"
            }
            (false, false, false, false) => "Some(exact_core_layout::driver_block_without_inline)",
            (true, true, true, true) => "Some(exact_core_layout::driver_all_tier2)",
            (true, true, true, false) => "Some(exact_core_layout::driver_grid_flex_tier2)",
            (true, true, false, true) => "Some(exact_core_layout::driver_grid_buttons_tier2)",
            (true, true, false, false) => "Some(exact_core_layout::driver_grid_tier2)",
            (true, false, true, true) => "Some(exact_core_layout::driver_flex_buttons_tier2)",
            (true, false, true, false) => "Some(exact_core_layout::driver_flex_tier2)",
            (true, false, false, true) => "Some(exact_core_layout::driver_block_buttons_tier2)",
            (true, false, false, false) => "Some(exact_core_layout::driver_block_tier2)",
        }
    };
    (name, 0)
}
