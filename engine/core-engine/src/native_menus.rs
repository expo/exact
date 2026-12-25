//! Resolve menus within a parent or navigation entry. Authored ids
//! can repeat across visits, including the ids of submenu actions.
use super::*;

pub(super) const POPOVER_ERR: &str =
    "UIKit requires a named popover, alert dialog, button menu or link menu";

#[derive(Default)]
pub(super) struct Menus {
    pub panels: BTreeSet<u32>,
    pub openers: BTreeMap<u32, u32>,
    pub actions: BTreeSet<u32>,
    contexts: BTreeMap<u32, u32>,
    flat: BTreeMap<u32, FlatMenu>,
}

/// A menu that buttons and links open. It has no menu inside.
struct FlatMenu {
    entry: Option<u32>,
    name: Text,
    /// Its rows open other menus of the entry, which only a bar button can present.
    grouped: bool,
}

fn route(reader: &ReaderProjection, node: u32) -> Option<u32> {
    let mut id = reader.resolve(node)?;
    loop {
        let row = reader.get(id)?;
        if row
            .properties
            .string(StringProperty::NavigationKey)
            .is_some()
        {
            return Some(row.number);
        }
        id = row.layout?.parent?;
    }
}

fn parent(reader: &ReaderProjection, node: u32) -> Option<u32> {
    let slot = reader.get(reader.resolve(node)?)?.layout?.parent?;
    Some(reader.get(slot)?.number)
}

pub(super) fn context_id(props: &Properties) -> Option<Text> {
    let columns = props.carried()?;
    let Value::Str(name) = columns.get(PropId::ContextPopover as u16)? else {
        return None;
    };
    (!name.with_str(str::is_empty)).then(|| name.clone())
}

fn points_to(props: &Properties, name: &Text) -> bool {
    props.carried().is_some_and(|c| {
        c.get(PropId::Commandfor as u16).is_none()
            && matches!(c.get(PropId::Popovertarget as u16), Some(Value::Str(id)) if id == name)
    })
}

/// A section holds no text but the one its `aria-labelledby` names.
fn names_section(reader: &ReaderProjection, section: u32, text: u32) -> bool {
    let row = |node| reader.resolve(node).and_then(|id| reader.get(id));
    row(section).zip(row(text)).is_some_and(|(section, text)| {
        crate::carried::owned_text(&section.properties, PropId::AccessibilityLabelledBy)
            .is_some_and(|name| {
                text.properties
                    .string(StringProperty::Id)
                    .is_some_and(|id| id == name.as_str())
            })
    })
}

/// UIKit's order for the rows of the menu this trigger opens.
pub(super) fn menu_order(props: &Properties) -> u32 {
    let columns = props.carried();
    match columns
        .as_ref()
        .and_then(|c| c.get(PropId::MenuOrder as u16))
    {
        Some(Value::Str(order)) if *order == "fixed" => 1,
        Some(Value::Str(order)) if *order == "priority" => 2,
        _ => 0,
    }
}

impl Dialogs {
    pub(super) fn menus<'a>(
        &self,
        reader: &ReaderProjection,
        sides: &Sides,
        item_at: impl Fn(u32) -> Result<&'a exact_scene::Item, String>,
    ) -> Result<Menus, String> {
        let mut result = Menus::default();
        let mut nested = BTreeSet::new();
        let mut flat = BTreeSet::new();
        let mut parents = BTreeMap::new();
        let mut closing = Vec::new();
        for (&node, root) in &self.roots {
            if !exact_core_plan::native_tables::uikit_refuses_popover_root(
                root.popover,
                root.kind != 3,
            ) {
                continue;
            }
            let name = root.id.as_ref().ok_or(POPOVER_ERR)?;
            let props = &self.parts.get(&node).ok_or(POPOVER_ERR)?.0;
            if !name.with_str(str::is_empty)
                && props.string(StringProperty::RoleTokens).is_none_or(|role| {
                    role.with_str(exact_core_plan::native_tables::uikit_panel_role)
                })
                && matches!(props.carried().as_ref().and_then(|c| c.get(PropId::Popover as u16)), Some(Value::Str(mode)) if mode.with_str(exact_core_plan::native_tables::uikit_panel_mode))
            {
                result.panels.insert(node);
                continue;
            }
            if !UIKIT_BAR_MENUS
                || name.with_str(str::is_empty)
                || !props
                    .string(StringProperty::RoleTokens)
                    .is_some_and(|r| r == "menu")
                || !matches!(props.carried().as_ref().and_then(|c|c.get(PropId::Popover as u16)),Some(Value::Str(mode)) if *mode=="auto")
            {
                return Err(POPOVER_ERR.into());
            }
            let children = &item_at(node)?.children;
            let mut submenus = children
                .iter()
                .copied()
                .filter(|c| self.roots.contains_key(c));
            let submenu = submenus.next();
            if let Some(inner) = submenu {
                let owner = route(reader, node).ok_or(POPOVER_ERR)?;
                if submenus.next().is_some()
                    || self.roots[&inner].kind != 3
                    || self.roots[&inner].id.as_ref() == Some(name)
                    || result.contexts.insert(owner, node).is_some()
                {
                    return Err(POPOVER_ERR.into());
                }
                nested.insert(inner);
            } else {
                flat.insert(node);
            }
            let mut opened = false;
            // A section adds its rows to the menu. Its text is the title.
            let role = |id: u32| {
                sides
                    .roles
                    .get(&u64::from(id))
                    .map_or(0, |(row, _)| row.role)
            };
            let mut rows = Vec::new();
            for &child in children {
                if role(child) != exact_scene::Role::Group as u32 {
                    rows.push(child);
                    continue;
                }
                for &row in &item_at(child)?.children {
                    if item_at(row)?.node.kind != Kind::Text as u32 {
                        rows.push(row);
                    } else if !names_section(reader, child, row) {
                        return Err(POPOVER_ERR.into());
                    }
                }
            }
            for child in rows {
                if Some(child) == submenu || role(child) == exact_scene::Role::Separator as u32 {
                    continue;
                }
                let (p, pressed) = self.parts.get(&child).ok_or(POPOVER_ERR)?;
                let kind = item_at(child)?.node.kind;
                let columns = p.carried().ok_or(POPOVER_ERR)?;
                let action = columns.get(PropId::Popovertargetaction as u16);
                if *pressed {
                    if (kind != Kind::Button as u32 && kind != Kind::Pressable as u32)
                        || !matches!(action, Some(Value::Str(a)) if a.with_str(exact_core_plan::native_tables::is_popover_hide_action))
                    {
                        return Err(POPOVER_ERR.into());
                    }
                    closing.push((node, child, p));
                    continue;
                }
                if action.is_some()
                    || (kind != Kind::Button as u32 && kind != Kind::Pressable as u32)
                {
                    return Err(POPOVER_ERR.into());
                }
                let inner = if let Some(inner) = submenu {
                    if opened || !points_to(p, self.roots[&inner].id.as_ref().ok_or(POPOVER_ERR)?) {
                        return Err(POPOVER_ERR.into());
                    }
                    opened = true;
                    inner
                } else {
                    // A bar menu and its named groups are siblings within one visit.
                    let owner = route(reader, node).ok_or(POPOVER_ERR)?;
                    let mut matches = item_at(owner)?.children.iter().copied().filter(|id| {
                        self.roots
                            .get(id)
                            .and_then(|r| r.id.as_ref())
                            .is_some_and(|id| points_to(p, id))
                    });
                    let target = matches.next().ok_or(POPOVER_ERR)?;
                    if matches.next().is_some() || parents.insert(target, node).is_some() {
                        return Err(POPOVER_ERR.into());
                    }
                    nested.insert(target);
                    target
                };
                result.openers.insert(child, inner);
            }
            if opened != submenu.is_some() {
                return Err(POPOVER_ERR.into());
            }
        }
        if !nested.is_subset(&flat) || parents.values().any(|id| nested.contains(id)) {
            return Err(POPOVER_ERR.into());
        }
        // A sibling group's actions dismiss the opening menu. Link menus
        // nest their group inside the menu and dismiss the group itself.
        for (node, child, props) in closing {
            let owner = parents.get(&node).unwrap_or(&node);
            if !points_to(props, self.roots[owner].id.as_ref().ok_or(POPOVER_ERR)?) {
                return Err(POPOVER_ERR.into());
            }
            result.actions.insert(child);
        }
        for &node in flat.difference(&nested) {
            let menu = FlatMenu {
                entry: route(reader, node),
                name: self.roots[&node].id.clone().ok_or(POPOVER_ERR)?,
                grouped: parents.values().any(|&owner| owner == node),
            };
            result.flat.insert(node, menu);
        }
        for (&id, (props, press)) in &self.parts {
            let columns = props.carried();
            let Some(Value::Str(name)) = columns
                .as_ref()
                .filter(|c| {
                    !press
                        && c.get(PropId::Commandfor as u16).is_none()
                        && c.get(PropId::Popovertargetaction as u16).is_none()
                })
                .and_then(|c| c.get(PropId::Popovertarget as u16))
            else {
                continue;
            };
            let mut bar = sides.chrome_items.values().map(|(item, _)| item);
            let bar = bar.find(|item| item.node == id).map(|item| item.route);
            let kind = item_at(id)?.node.kind;
            let button = kind == Kind::Button as u32
                || kind == Kind::Pressable as u32
                    && props
                        .string(StringProperty::RoleTokens)
                        .is_some_and(|role| role == "button");
            if result.openers.contains_key(&id) {
                continue;
            }
            // Two boxes of a page can each have a button and a menu of one name. The menu of a bar
            // button is a child of the entry.
            let around = bar.or_else(|| parent(reader, id));
            let beside = around
                .map(&item_at)
                .transpose()?
                .into_iter()
                .flat_map(|row| &row.children);
            let beside = beside.filter_map(|child| result.flat.get_key_value(child));
            let menu = match only(beside, name)? {
                Some(menu) => Some(menu),
                None => result.nearest(reader, id, name)?,
            };
            if let Some((&node, menu)) = menu {
                if bar.is_none() && (menu.grouped || !button) {
                    return Err(POPOVER_ERR.into());
                }
                result.openers.insert(id, node);
            }
        }
        Ok(result)
    }
}

type Named<'a> = (&'a u32, &'a FlatMenu);

fn only<'a>(
    menus: impl Iterator<Item = Named<'a>>,
    name: &Text,
) -> Result<Option<Named<'a>>, String> {
    let mut named = menus.filter(|(_, menu)| menu.name == *name);
    let first = named.next();
    if named.next().is_some() {
        return Err(POPOVER_ERR.into());
    }
    Ok(first)
}

impl Menus {
    /// The menu of that name in the navigation entry of `node`, else in the closest entry around
    /// it. The menus of other entries are out of reach.
    fn nearest(
        &self,
        reader: &ReaderProjection,
        node: u32,
        name: &Text,
    ) -> Result<Option<Named<'_>>, String> {
        let mut entry = route(reader, node);
        loop {
            let here = self.flat.iter().filter(|(_, menu)| menu.entry == entry);
            let found = only(here, name)?;
            let (None, Some(inner)) = (found, entry) else {
                return Ok(found);
            };
            entry = parent(reader, inner).and_then(|around| route(reader, around));
        }
    }

    pub(super) fn resolve(
        &self,
        reader: &ReaderProjection,
        dialogs: &Dialogs,
        node: u32,
        props: &Properties,
    ) -> Result<Option<exact_scene::ContextMenu>, String> {
        let Some(id) = context_id(props) else {
            return Ok(None);
        };
        let local = route(reader, node)
            .and_then(|r| self.contexts.get(&r))
            .filter(|root| dialogs.roots[root].id.as_ref() == Some(&id));
        let root = match local {
            Some(&root) => root,
            None => self
                .nearest(reader, node, &id)?
                .filter(|(_, menu)| !menu.grouped)
                .map(|(&menu, _)| menu)
                .ok_or(POPOVER_ERR)?,
        };
        if props.string(StringProperty::Href).is_none() {
            return Err(POPOVER_ERR.into());
        }
        Ok(Some(exact_scene::ContextMenu::new(
            node,
            root,
            menu_order(props),
        )))
    }
}
