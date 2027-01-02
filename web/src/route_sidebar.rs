//! A sidebar follows the first visit in the next column, even beneath a sheet.
use super::*;

pub(crate) fn enabled(plan: &Plan) -> bool {
    plan.view_nodes()
        .any(|(site, _)| props::direct(plan, site, PropId::ListStyle) == Some("sidebar"))
}

pub(crate) fn current(
    plan: &Plan,
    runner: &DevStyleSnapshot,
    list: &SsrNode<'_>,
) -> Option<SsrViewId> {
    let mut pane = *list;
    let key = loop {
        if let Some(key) = cold_pane_key(plan, runner, &pane) {
            break key;
        }
        pane = runner.view_node(pane.parent?)?;
    };
    if pane.props.str(PropId::NavigationScroll)? != list.props.str(PropId::Id)? {
        return None;
    }
    let stack = selected_stack(plan, runner)?;
    let i = stack
        .iter()
        .position(|v| visit_key(v).as_ref() == Some(&key))?;
    let modal = cold_modal(plan, &pane, runner);
    if modal.is_some_and(|m| m.index <= i + 1) {
        return None;
    }
    let collapsed = cold_collapsed(plan, runner, &pane);
    cold_column(plan, runner, &key, false, &collapsed, false, modal)?.list?;
    let Value::Record(detail) = stack.get(i + 1)? else {
        return None;
    };
    let href = detail.get(2)?.as_str()?;
    let mut rows: Vec<_> = list.child_nodes().collect();
    let mut found = None;
    while let Some(row) = rows.pop() {
        // The `href` of an SVG `use` names a drawing.
        if row.props.str(PropId::ListStyle) == Some("sidebar")
            || row.node_type == exact_kernel_style::NodeType::SvgUse
        {
            continue;
        }
        let target = row
            .props
            .str(PropId::Href)
            .and_then(|raw| crate::routes::href(plan, raw).ok());
        if target.as_deref() == Some(href) && found.replace(row.id).is_some() {
            return None;
        }
        rows.extend(row.child_nodes());
    }
    found
}
