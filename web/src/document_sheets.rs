use super::*;

pub(crate) struct Sheets {
    pub(crate) root_css: String,
    pub(super) layout_css: String,
    pub(super) scheme: Option<&'static str>,
}

pub(crate) fn sheets(
    plan: &plan::Plan,
    census: &mut census::Census,
    page: &projection::Page,
    fonts: &str,
    pointer_local_insets: u32,
    control_sides: projection::styles::Sides,
    file: Option<&str>,
    icons: &BTreeSet<String>,
) -> Result<Sheets, Box<Diagnostic>> {
    let root_css = if page.root_height {
        projection::styles::ROOT_CHAIN
    } else {
        pick(routes::joined(plan), "html,body{height:100%}")
    };
    let accent = crate::tint::sheet(plan, census).map_err(projection::unsupported)?;
    let whole = census.embed.is_none() && census.fragment.is_none();
    let mut sides = page.sides;
    sides |= control_sides;
    sides |= accent.sides;
    // Inside another page, system colours and materials follow that page.
    let paint_scheme =
        sides.pair || whole && sides.system && !sides.fixed || census.edit_scheme != "light dark";
    if let Some(file) = file.filter(|_| paint_scheme && census.edit_scripts.is_some()) {
        census.paired_documents.insert(file.to_owned());
    }
    let scheme = (paint_scheme || !page.grouped_style.is_empty()).then_some(census.edit_scheme);
    let mut mode_css = crate::dial::sheet(plan, census);
    mode_css.extend(census.mode_css.values().map(String::as_str));
    if let Some(file) = file.filter(|_| census.edit_scripts.is_some()) {
        // A fragment keeps its accent when a development edit replaces the page's sheet.
        let mut fixed = crate::dial::sheet(plan, census);
        // A page has the formulas of its tokens on the root, in the sheet that an edit replaces.
        let replaced = |rule: &str| whole && rule.starts_with(crate::dial::root(census));
        let rules = census.mode_css.values().map(String::as_str);
        fixed.extend(rules.filter(|rule| !replaced(rule)));
        if census.fragment.is_some() {
            fixed.push_str(&accent.css);
        }
        if !fixed.is_empty() {
            census.edit_mode_css.insert(file.to_owned(), fixed);
        }
    }
    use projection::styles::{html_css, local_insets, HtmlCss};
    let (pointer, _) = census.pointer.sheets();
    let mut layout_css =
        census.layout_defaults.css() + html_css(&mode_css, HtmlCss::StyleElement).as_ref();
    census.css_sheet.apply_doc(
        &mut layout_css,
        page.covered,
        !page.drag_style.is_empty(),
        !census.sites.is_empty(),
        census.paint.is_some(),
    );
    plan.facts.replies.style(plan, icons, &mut layout_css);
    active::events::refresh_style(plan, &mut layout_css);
    if crate::list_window::scrolls_smoothly(plan) {
        layout_css
            .push_str("@media(prefers-reduced-motion:reduce){*{scroll-behavior:auto!important}}");
    }
    // A script can show any other control later: in another arm, or on the next route.
    let scripted = !page.activation.is_empty();
    let shown = |site: &usize| scripted || page.control_sites.contains(site);
    let rules = census.control_paint.iter().filter(|(site, _)| shown(site));
    let rules = projection::styles::shared_control_paint(rules);
    layout_css.push_str(html_css(&rules, HtmlCss::StyleElement).as_ref());
    layout_css.push_str(html_css(pointer, HtmlCss::StyleElement).as_ref());
    layout_css.push_str(html_css(&page.part_style, HtmlCss::StyleElement).as_ref());
    let sheet = routes::split::sheet_selector(plan).filter(|_| whole);
    if let Some(selector) = sheet {
        layout_css.push_str(&routes::split::sheet_style(plan, selector));
    }
    layout_css.push_str(html_css(&page.animation_style, HtmlCss::StyleElement).as_ref());
    layout_css.push_str(html_css(&page.grouped_style, HtmlCss::StyleElement).as_ref());
    layout_css.push_str(html_css(&page.drag_style, HtmlCss::StyleElement).as_ref());
    let button_scheme =
        (scheme.is_none() && census.scheme_cookie.is_none()).then_some(census.edit_scheme);
    if whole && button_scheme.is_some() && page.confirmation {
        // Keep the system fallback local. A document rule would recolour the rest of the page.
        layout_css.push_str(
            r#":where(dialog[role=alertdialog][closedby=closerequest]:not([class],[style*=":"]"#,
        );
        if page.inherited_alert {
            layout_css.push_str(",[data-exact-inherit]");
        }
        layout_css.push_str(")){color-scheme:light dark}");
    }
    page.destructive_ink
        .append_css(&mut layout_css, button_scheme, page.inherited_alert);
    sizing_titles_css(plan, &mut layout_css);
    layout_css.push_str(crate::option_lines::css(plan));
    let insets = census.local_insets
        | pointer_local_insets
        | projection::styles::reads_local_inset(&page.grouped_style);
    layout_css.push_str(html_css(&accent.css, HtmlCss::StyleElement).as_ref());
    if insets != 0 {
        let selector = census.fragment.as_ref().map_or(":root", |_| ":scope");
        census.css_sheet.inline_direction |= local_insets(&mut layout_css, selector, insets, sheet);
    }
    let cover = page.covered || census.embed.is_some() && routes::joined(plan);
    let route_css = if cover && page.split_style.is_empty() {
        output::covering_css(plan)
    } else {
        &page.split_style
    };
    let ground = &page.ground.css;
    let page_css = crate::page_scroll::css(plan) + &crate::scroll_clip::css(plan);
    let mut root_css = format!(
        "{root_css}{page_css}{ground}{layout_css}{route_css}{}",
        fonts
    );
    let options = &plan.facts.route_options;
    if options.page_slide {
        root_css.extend(include_str!("route-slide.css").lines());
        if routes::slide::shared(plan) {
            root_css.extend(include_str!("route-shared.css").lines());
        }
    }
    if options.page_fade {
        root_css.extend(include_str!("route-fade.css").lines());
    }
    if options.page_motion {
        root_css.extend(include_str!("page-motion.css").lines());
    }
    if let Some(scheme) = scheme {
        output::append_scheme(&mut root_css, scheme);
    }
    Ok(Sheets {
        root_css,
        layout_css,
        scheme,
    })
}

/// A button's other titles follow its caption's text in a box with no height, so the longest
/// sets the width. They wrap only if the text may, and every space counts, so no caption is
/// wider. Generated content stays out of selection and Find, and hidden content out of the
/// accessibility tree. Layout containment keeps the button's baseline on its own title.
fn sizing_titles_css(plan: &plan::Plan<'_>, css: &mut String) {
    let titles = exact_kernel_style::PropId::TextReservation;
    if plan::has_prop(plan.bindings.iter(), titles) {
        css.push_str("[data-exact-titles]::after{content:attr(data-exact-titles);display:block;height:0;overflow:hidden;visibility:hidden;white-space:pre-wrap;text-wrap-mode:inherit;contain:layout}");
    }
}
