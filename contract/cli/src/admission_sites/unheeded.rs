use super::*;

/// What `target` accepts and does nothing with, and rows its window cannot reach.
pub fn unheeded_uses(plan: &Plan, target: &str) -> Vec<(AdmissionSite, String)> {
    use exact_core_plan::{presentation, BindingKey as _, Declaration};
    let native = matches!(target, "android" | "ios" | "macos");
    let rows = native.then(|| crate::page_growth::unscrolled_rows(plan));
    let mut uses = Vec::from_iter(rows.flatten());
    if matches!(target, "ios" | "macos") {
        for (index, node) in plan.nodes.iter().enumerate() {
            let shared = |id: &BindingsId| plan.binding(*id).is_prop(PropId::SharedElement);
            let Some(id) = node.bindings.iter().find(shared) else {
                continue;
            };
            if [NodeType::Text as u8, NodeType::Image as u8].contains(&node.node_type)
                && exact_core_plan::node_bindings(plan, &node).any(|b| {
                    b.is_style(StyleId::LayoutTransition)
                        && b.direct_text(plan).is_none_or(|text| {
                            exact_motion::Transitions::parse(text).is_ok_and(|rows| {
                                rows.matching(exact_motion::Property::Layout)
                                    .and_then(|row| row.native())
                                    .is_some_and(|t| t.duration + t.delay > 0.)
                            })
                        })
                })
            {
                continue;
            }
            let message = if target == "ios" {
                let page = |parent| {
                    exact_core_plan::node_bindings(plan, &plan.node(parent))
                        .any(|b| b.is_prop(PropId::NavigationKey))
                };
                if plan.router.is_some()
                    && exact_core_plan::ancestor_nodes(plan, node.parent, node.arm)
                        .into_iter()
                        .any(page)
                {
                    continue;
                }
                "On one iOS screen, this `sharedElement` appears in its new place at once. It can move between screens of a stack."
            } else {
                "macOS shows this `sharedElement` in its new place at once."
            };
            let site = AdmissionSite::NodeBinding(NodesId(index as u32), id);
            let instead = if node.node_type == NodeType::Text as u8 {
                " To move a label on one screen, give both texts the same name and an `-exact-layout-transition`."
            } else if node.node_type == NodeType::Image as u8 {
                " To grow a picture on one screen, give both images the same name and an `-exact-layout-transition`."
            } else {
                ""
            };
            uses.push((site, format!("{message}{instead}")));
        }
    }
    if matches!(target, "ios" | "macos") {
        uses.extend(dead_links(plan, target));
    }
    if target == "ios" {
        unhosted_tabs(plan, &mut uses);
    }
    let reader = match target {
        "ios" => "iOS",
        "macos" => "macOS",
        "android" => "Android",
        "linux" => "Linux",
        "windows" => "Windows",
        "web" => "The browser",
        _ => return uses,
    };
    loose_sticky(plan, target, reader, &mut uses);
    let silent = |prop, tree_item: bool| match target {
        "macos" if prop == PropId::AccessibilityPosInSet => !tree_item,
        "macos" => !matches!(
            prop,
            PropId::AccessibilityRowCount
                | PropId::AccessibilityColCount
                | PropId::AccessibilityRowIndex
        ),
        // Android has no field for it.
        "android" => prop == PropId::AccessibilityReadOnly,
        "windows" | "web" => false,
        // Neither GTK nor AccessKit passes these numbers to AT-SPI.
        "linux" => matches!(
            prop,
            PropId::AccessibilityRowCount
                | PropId::AccessibilityColCount
                | PropId::AccessibilityRowIndex
                | PropId::AccessibilityColIndex
        ),
        _ => true,
    };
    for (index, node) in plan.nodes.iter().enumerate() {
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            let Some(prop) = PropId::from_wire(binding.id).filter(|&prop| binding.is_prop(prop))
            else {
                continue;
            };
            let Some(attr) = prop.widget_aria() else {
                continue;
            };
            let tree_item = target == "macos"
                && prop == PropId::AccessibilityPosInSet
                && node.bindings.iter().any(|id| {
                    let role = plan.binding(id);
                    if !role.is_prop(PropId::AccessibilityRole) {
                        return false;
                    }
                    let mut item = false;
                    exact_core_plan::closed_string_words(plan, &role, |raw| {
                        item |= contract_lower::applied_role(raw) == Some("treeitem");
                    });
                    item
                });
            if silent(prop, tree_item) {
                let site = AdmissionSite::NodeBinding(NodesId(index as u32), id);
                uses.push((site, format!("{reader} does not tell its screen reader about `{}`. What people need to know there belongs in the `aria-label` of the element.", attr.name)));
            }
        }
    }
    if target != "android" {
        return uses;
    }
    let photos: BTreeSet<_> = (0..plan.nodes.len() as u32)
        .filter_map(|id| presentation::drag(plan, NodesId(id), true))
        .map(|(target, _)| target)
        .collect();
    let heard = heard_keys(plan);
    for (index, node) in plan.nodes.iter().enumerate() {
        for id in node.handlers.iter() {
            let sends = match plan.handler(id).event {
                EventKind::Key | EventKind::Keycapture | EventKind::Keyup
                    if heard.contains(&id) =>
                {
                    continue
                }
                // TalkBack sends it the arrow keys.
                EventKind::Key if exact_core_plan::is_own_spinbutton(plan, &node) => continue,
                EventKind::Key => "sends `keydown` only to a text field and to a `canvas` or `view` with `tabindex`, and to what is around it",
                EventKind::Keycapture => "sends `keycapture` only around a text field, or a `canvas` or `view` with `tabindex` and `keydown` or `keyup`",
                EventKind::Keyup => "sends `keyup` only to a text field and to a `canvas` or `view` with `tabindex`, and to what is around it",
                _ => continue,
            };
            let site = AdmissionSite::Handler(NodesId(index as u32), id);
            uses.push((site, format!("Android {sends}, so this action never runs, even with a hardware keyboard. Offer the same action as a button, or as `submit` on a field.")));
        }
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            let style = [StyleId::Animation, StyleId::ExitAnimation]
                .into_iter()
                .find(|&style| binding.is_style(style));
            let Some(style) = style else { continue };
            let exit = style == StyleId::ExitAnimation;
            let (mut plays, mut paints) = (false, false);
            let known = exact_core_plan::binding_closed_values(plan, &binding, |value| {
                let list = exact_core_plan::parse_keyframe_animation(plan, exit, &value)?;
                if let Declaration::KeyframeAnims(list) = list {
                    plays = true;
                    let mut stops = list.entries().iter().flat_map(|a| a.stops.iter());
                    paints |= stops.any(|stop| stop.background.is_some());
                }
                Some(())
            });
            let owner = NodesId(index as u32);
            let message = if !plays && known.is_some() {
                continue;
            } else if !exit
                && (presentation::may_have_gesture(plan, &node) || photos.contains(&owner))
            {
                "Android does not play `animation` on a box that a `gesture` or `transformDragFor` moves. Put the animation on a box around it or inside it."
            } else if exit && paints {
                "Android does not play the `background-color` of an exit animation. The view keeps its background."
            } else {
                continue;
            };
            uses.push((AdmissionSite::NodeBinding(owner, id), message.into()));
        }
    }
    uses
}

fn unhosted_tabs(plan: &Plan, uses: &mut Vec<(AdmissionSite, String)>) {
    use exact_core_plan::{
        any_word, enclosing_row, literal_text, node_bindings, BindingKey, Mounts,
    };
    use std::cell::LazyCell;
    let mut cache = Default::default();
    let mounts: Mounts<'_> = Mounts::new(plan, &mut cache);
    let outside_route = |site| {
        mounts.can_mount_through(site, |id| {
            let node = plan.node(id);
            enclosing_row(plan, &node).is_none()
                || !node_bindings(plan, &node).any(|b| b.is_prop(PropId::NavigationKey))
        })
    };
    let bars = LazyCell::new(|| native_tab_hosts(&mounts, outside_route));
    let parents = |id| {
        let node = plan.node(id);
        mounts.ancestors_until(node.parent, node.arm, None, |_, _, _| true)
    };
    let has_sidebar = |column| {
        let beside = parents(column);
        bars.iter().any(|&bar| {
            parents(bar).iter().any(|id| beside.contains(id))
                && node_bindings(plan, &plan.node(bar)).any(|b| {
                    b.is_prop(PropId::ToolbarPlacement)
                        && any_word(plan, &b, |s| {
                            matches!(s, "sidebar-adaptable" | "sidebar-adaptable customizable")
                        })
                })
        })
    };
    let needs_bar = |name| {
        format!(
            r#"`{name}` needs a native iOS tab bar. Declare at least two `tab` routes. Keep only tabs in the horizontal root `row role="tablist"` and omit `appearance="none"`. Give each tab a name and a direct, visible image such as `image "symbol:book"`. Put actions in the header or a sibling accessory. See `contract vocab duo`."#
        )
    };
    for (index, node) in plan.nodes.iter().enumerate() {
        let row = NodesId(index as u32);
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            if !binding.is_prop(PropId::ToolbarPlacement) {
                continue;
            }
            let message = match binding.direct_text(plan) {
                Some("sidebar-adaptable" | "sidebar-adaptable customizable") if !bars.contains(&row) =>
                    needs_bar("toolbarPlacement=\"sidebar-adaptable\""),
                Some("tab-accessory") if !outside_route(row) =>
                    r#"iOS won't mount `navigationTabAccessory` inside a route. Move the row beside the root `row role="tablist"` to share it across tabs, or remove the attribute for a control in this page."#.into(),
                Some("tab-accessory") if bars.is_empty() => needs_bar("navigationTabAccessory"),
                Some("sidebar") if literal_text(plan, &node, PropId::SemanticTag) != Some("aside") && !has_sidebar(row) =>
                    r#"iOS has no sidebar for this column. Put it beside the root `row role="tablist"` and give the row `toolbarPlacement="sidebar-adaptable"`. Keep essential actions on the page when the sidebar is hidden."#.into(),
                _ => continue,
            };
            uses.push((AdmissionSite::NodeBinding(row, id), message));
        }
    }
}

fn native_tab_hosts(
    mounts: &exact_core_plan::Mounts<'_>,
    include: impl Fn(NodesId) -> bool,
) -> BTreeSet<NodesId> {
    use exact_core_plan::{
        any_word, literal_text,
        native_tables::{bundled_tab_icon, remote_tab_icon},
        node_bindings, BindingKey,
    };
    let plan = mounts.plan();
    let mut bars = BTreeSet::new();
    exact_core_plan::visit_native_tab_bars(mounts, true, include, |row, _| {
        bars.insert(row);
    });
    if bars.is_empty() {
        return bars;
    }
    let mut fixed = BTreeMap::new();
    for (index, tab) in plan.nodes.iter().enumerate() {
        let Some(row) = tab.parent.filter(|id| bars.contains(id)) else {
            continue;
        };
        if node_bindings(plan, &tab).any(|b| {
            b.is_style(StyleId::Display) && b.direct_text(plan).is_none_or(|v| v == "none")
        }) {
            continue;
        }
        if !node_bindings(plan, &tab).any(|b| {
            b.is_prop(PropId::AccessibilityRole)
                && any_word(plan, &b, |s| {
                    s.split_ascii_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("tab"))
                })
        }) {
            bars.remove(&row);
            continue;
        }
        let named = node_bindings(plan, &tab).any(|b| b.is_prop(PropId::AccessibilityLabel));
        fixed.insert(NodesId(index as u32), (row, false, named));
    }
    mounts.visit_child_sites(|child, parent, _| {
        if let Some((_, image, name)) = fixed.get_mut(&parent) {
            let face = plan.node(child);
            if node_bindings(plan, &face)
                .any(|b| b.is_style(StyleId::Display) && b.direct_text(plan) == Some("none"))
            {
                return;
            }
            if face.node_type == NodeType::Image as u8 {
                *image |= literal_text(plan, &face, PropId::ImageSource).is_none_or(|src| {
                    src.starts_with("symbol:")
                        || bundled_tab_icon(src)
                        || (remote_tab_icon(src)
                            && !literal_text(plan, &face, PropId::Loading)
                                .is_some_and(|s| s.eq_ignore_ascii_case("only-if-cached")))
                });
            }
            *name |= face.node_type == NodeType::Text as u8;
        }
    });
    for (row, image, name) in fixed.into_values() {
        if !image || !name {
            bars.remove(&row);
        }
    }
    bars
}

/// Each `position="sticky"` that scrolls away on `target`.
fn loose_sticky(plan: &Plan, target: &str, reader: &str, uses: &mut Vec<(AdmissionSite, String)>) {
    use exact_core_plan::{ancestor_nodes, binding_closed_values, node_bindings, Site};
    use {exact_core_plan::BindingKey as _, exact_plan::Value, NodeType::List, StyleId::*};
    for (index, node) in plan.nodes.iter().enumerate() {
        let row = NodesId(index as u32);
        let (mut sticky, mut top, mut side, mut other) = (None, false, false, false);
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            // Also for a value that only the running app knows.
            let may = |word: &str| {
                let is = |s: &str| s.starts_with(word);
                let not = |v: Value| {
                    !(word == "0" && v.as_number() == Some(0.) || v.as_str().is_some_and(is))
                };
                binding_closed_values(plan, &binding, |v| not(v).then_some(())).is_none()
            };
            match binding.style_id() {
                Some(PositionType) => sticky = may("sticky").then_some(id),
                Some(Top) => top = may("0"),
                Some(Left | Right) => side |= !may("auto"),
                Some(Bottom) => other |= !may("auto"),
                Some(MarginTop | MarginBottom) => other |= !may("0"),
                _ => {}
            }
        }
        let Some(id) = sticky else { continue };
        let top = top && !side && !other;
        let held = match target {
            "android" => {
                top && node.node_type != NodeType::ScrollView as u8 && node.node_type != List as u8
            }
            // A search field at the top of a page has its own place in the bar.
            "ios" | "macos" if node.node_type == NodeType::TextInput as u8 => true,
            "ios" | "macos" => top && Site::section_header(plan, row),
            "web" => {
                // A vertical `list` is the nearest scroller of its rows, also inside a wide one.
                let wide = |n| node_bindings(plan, &plan.node(n)).any(|b| b.is_style(OverflowX));
                let mut above = ancestor_nodes(plan, node.parent, node.arm).into_iter();
                let list = above.find(|&n| wide(n) || plan.node(n).node_type == List as u8);
                !side || list.is_none_or(wide) || !above.any(wide)
            }
            _ => top,
        };
        if !held {
            uses.push((AdmissionSite::NodeBinding(row, id), format!("{reader} lets this box scroll away: it does not hold every `position=\"sticky\"`. See “Keep the first column and the header in sight” in `docs/site/pages/motion.md` for what it holds and for what to write instead.")));
        }
    }
}

/// The key handlers on the way to and from each field, canvas or box that takes keys.
fn heard_keys(plan: &Plan) -> BTreeSet<HandlersId> {
    use EventKind::{Key, Keycapture, Keyup};
    let mut index = exact_core_plan::ComponentCache::default();
    let mounts = exact_core_plan::Mounts::new(plan, &mut index);
    let bubbling = exact_core_plan::bubbling_keys(plan);
    let mut heard = BTreeSet::new();
    let surfaces = exact_core_plan::key_surfaces(plan, &[Key, Keyup]);
    for target in surfaces.chain(exact_core_plan::text_fields(plan)) {
        let around = mounts.ancestors(&target);
        let handlers: Vec<_> = (target.handlers.iter())
            .chain(around.iter().flat_map(|&id| plan.node(id).handlers.iter()))
            .map(|id| (id, plan.handler(id)))
            .collect();
        let captures = handlers.iter().filter(|(_, h)| h.event == Keycapture);
        let captures: Vec<_> = captures.map(|(id, _)| *id).collect();
        let own = [Key, Keyup]
            .into_iter()
            .any(|event| exact_core_plan::handles(plan, &target, event));
        if !own && captures.is_empty() {
            continue;
        }
        heard.extend(captures);
        for event in [Key, Keyup] {
            for (id, handler) in handlers.iter().filter(|(_, h)| h.event == event) {
                heard.insert(*id);
                if !bubbling.contains(&handler.action) {
                    break;
                }
            }
        }
    }
    heard
}

/// The Markdown texts that show a web link of their own code as plain words. A link that arrives
/// in state or in a reply cannot be known here, unless the text asks for links.
fn dead_links(plan: &Plan, target: &str) -> Vec<(AdmissionSite, String)> {
    use exact_core_plan::BindingKey as _;
    let holds = |binding: &exact_plan::BindingsRow, part: &str| {
        exact_plan::bytecode::instructions(plan.code(binding.expr)).any(|op| {
            op.is_ok_and(|op| {
                op.op == Opcode::Str && plan.str(StrId(op.args[0] as u32)).contains(part)
            })
        })
    };
    let (reader, host) = if target == "ios" {
        ("iOS", exact_core_plan::AdmissionHost::UIKit)
    } else {
        ("macOS", exact_core_plan::AdmissionHost::AppKit)
    };
    let mut uses = Vec::new();
    for (index, node) in plan.nodes.iter().enumerate() {
        let find = |test: &dyn Fn(&exact_plan::BindingsRow) -> bool| {
            node.bindings.iter().find(|&id| test(&plan.binding(id)))
        };
        let markdown =
            |b: &exact_plan::BindingsRow| b.is_prop(PropId::Markup) && holds(b, "markdown");
        if node.node_type != NodeType::Text as u8 || find(&markdown).is_none() {
            continue;
        }
        let asks =
            find(&|b| b.is_prop(PropId::Dataset) && holds(b, "markdown-links") && holds(b, "true"));
        let node = NodesId(index as u32);
        if asks.is_some() && exact_core_plan::selectable_text::<{ u32::MAX }>(plan, node, host) {
            continue;
        }
        let written =
            find(&|b| b.is_prop(PropId::Text) && (holds(b, "](http://") || holds(b, "](https://")));
        let id = match (asks, written) {
            (Some(id), _) | (None, Some(id)) => id,
            _ => continue,
        };
        uses.push((
            AdmissionSite::NodeBinding(node, id),
            format!("{reader} shows a link in this Markdown as plain words that cannot be pressed. To make it a link, write `user-select=\"text\" data-markdown-links=\"true\"` on the `text` and add \"markdown-links\" to `data` in app.json."),
        ));
    }
    uses
}
