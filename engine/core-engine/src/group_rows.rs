//! Keys that reach unmounted rows of a virtualized group (LLP 1172.015 E11).
use super::*;
#[cfg(exact_core_no_std)]
use alloc::collections::BTreeMap as HashMap;
use exact_core::scene_delta::{Properties, ReaderProjection, StringProperty};
use exact_core::style_ir::Display;
use exact_core_plan::{BOUNDARIES, OFF};
use exact_scene::choices::starts;
#[cfg(not(exact_core_no_std))]
use std::collections::HashMap;

/// The virtualized lists in a keyboard group, in reading order.
pub struct GroupRows(pub Vec<ListRows>);

pub struct ListRows {
    pub list: u32,
    /// The element around each mounted row, and its index.
    pub mounted: HashMap<u32, usize>,
    pub count: usize,
}

/// Where an item stands to the rows of the virtualized lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlace {
    /// How many of the lists come before it.
    Outside(usize),
    /// The list, and the row in it.
    Row(usize, usize),
}

impl GroupRows {
    /// The place of the element around a mounted row.
    pub fn row(&self, node: u32) -> Option<RowPlace> {
        let mut lists = self.0.iter().enumerate();
        lists.find_map(|(at, list)| Some(RowPlace::Row(at, *list.mounted.get(&node)?)))
    }
}

/// An item that takes the focus, as the host shows it.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub node: u32,
    pub place: RowPlace,
    /// Whether the typed text starts its label.
    pub named: bool,
}

/// What the keys of a group reach in the frame of the host, in reading order. The page can have
/// changed since.
#[derive(Clone, Debug, Default)]
pub struct Stops {
    /// The virtualized lists that the places count.
    pub lists: Vec<u32>,
    pub items: Vec<Stop>,
}

/// Where a key goes from the focused item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    First,
    Last,
    Next,
    /// The first item after the focused branch that no other item holds.
    Child,
    /// The first item under the focused one, which has this level, in a tree of flat rows.
    LowerLevel(u32),
    /// The item that the focused one is under in such a tree.
    UpperLevel(u32),
    Previous,
    /// The next item whose label starts with what a person typed. A single letter starts after the
    /// focused item.
    Typed(String),
}

/// What the keys reach, in reading order.
#[derive(Clone, Copy)]
enum Spot {
    /// A mounted item, by its place in the stops of the host.
    Stop(usize),
    /// A half-open range of rows of a list without mounted stops. Seeking the last item
    /// of a long menu needs only the last row of this range.
    Rows(usize, usize, usize),
    /// One of the items of such a row that take the focus, if the row had the focus.
    Item(usize, usize, usize),
}

/// What a search does at an item.
enum Found {
    Passes,
    Takes,
    /// No item further on can be the one.
    Ends,
}

/// Whether the keys of a listbox or a tree reach a list in it.
#[cfg(all(exact_choice_keys, not(exact_android_canvas)))]
pub(super) fn in_choices(reader: &ReaderProjection, list: SlotId) -> bool {
    let owner = reader.ancestor(list, |id| {
        id != list && reader.get(id).is_some_and(|row| boundary(&row.properties))
    });
    owner.and_then(|id| reader.get(id)).is_some_and(|row| {
        row.properties.has_role_token("listbox") || row.properties.has_role_token("tree")
    })
}

fn boundary(row: &Properties) -> bool {
    row.string(StringProperty::SemanticTag)
        .is_some_and(|tag| tag == "dialog")
        || BOUNDARIES.iter().any(|word| row.has_role_token(word))
}

/// The item of a mounted row at a place that `exact_core_plan::RowItem` gives.
fn item_at(
    reader: &ReaderProjection,
    node: SlotId,
    role: &str,
    left: &mut usize,
) -> Option<SlotId> {
    let row = reader.get(node)?.properties;
    if boundary(&row) {
        return None;
    }
    if row.has_role_token(role)
        || role == "menuitem"
            && (row.has_role_token("menuitemcheckbox") || row.has_role_token("menuitemradio"))
    {
        if *left == 0 {
            return Some(node);
        }
        *left -= 1;
    }
    let mut children = Vec::new();
    let children = reader.append_children(node, &mut children);
    let mut children = children.iter();
    children.find_map(|&child| item_at(reader, child, role, left))
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The virtualized lists among the items of a group, or the group itself, in reading order.
    /// None if one holds another. A list that is off, or stands in something that is, has no items.
    fn group_lists(&self, group: u32) -> Option<Vec<SlotId>> {
        if const { SELECT & exact_core_plan::WINDOWS == 0 } {
            return None;
        }
        let (session, group) = self.mounted_node(group)?;
        let reader = session.reader();
        let inside = |list: &SlotId| {
            let mut off = publication::visibility::hidden(&reader, *list);
            let mut around = None;
            reader.ancestor(*list, |id| {
                let Some(row) = reader.get(id) else {
                    return true;
                };
                // The keys still move in a group that only a screen reader passes over.
                let heard = |flag| around.is_some() && flag == PropId::AccessibilityElementsHidden;
                off |= OFF
                    .iter()
                    .any(|&flag| !heard(flag) && row.properties.flag(flag as u16) == Some(true))
                    || row.layout.is_some_and(|l| l.display == Display::None);
                if around.is_none() && (id == group || boundary(&row.properties)) {
                    around = Some(id);
                }
                false
            });
            around == Some(group) && !off
        };
        let lists = session.virtualized_list_slots().into_iter().filter(inside);
        let mut lists: Vec<_> = lists.collect();
        if lists.len() > 1 {
            let nested = |&list: &SlotId| {
                let around =
                    reader.ancestor(list, |id| id == group || id != list && lists.contains(&id));
                around != Some(group)
            };
            if lists.iter().any(nested) {
                return None;
            }
            // The place of each element around the list among the children of its parent.
            let path = |&list: &SlotId| {
                let mut path = Vec::new();
                let mut child = list;
                reader.ancestor(list, |id| {
                    if id != child {
                        let mut children = Vec::new();
                        let children = reader.append_children(id, &mut children);
                        path.push(children.iter().position(|&at| at == child));
                        child = id;
                    }
                    id == group
                });
                path.reverse();
                path
            };
            lists.sort_by_cached_key(path);
        }
        // A list with sections mounts a part of a row, so its items stand outside the others.
        lists.retain(|&list| session.list_rows_mounted(list).is_some());
        (!lists.is_empty()).then_some(lists)
    }

    /// None if the keys of the group need only its mounted items.
    pub fn group_rows(&self, group: u32) -> Option<GroupRows> {
        let rows = self.indexed_group(group)?;
        let more = |list: &ListRows| list.mounted.len() != list.count;
        rows.0.iter().any(more).then_some(rows)
    }

    fn indexed_group(&self, group: u32) -> Option<GroupRows> {
        let lists = self.group_lists(group)?;
        let session = self.session.as_ref()?;
        let reader = session.reader();
        let lists = lists.into_iter().map(|list| {
            let (rows, count) = session.list_rows_mounted(list)?;
            let mounted = rows
                .into_iter()
                .filter_map(|(slot, row)| Some((reader.number(slot)?, row)));
            Some(ListRows {
                list: reader.number(list)?,
                mounted: mounted.collect(),
                count,
            })
        });
        lists.collect::<Option<_>>().map(GroupRows)
    }

    /// The `aria-level` of an element.
    pub fn level(&self, node: u32) -> Option<u32> {
        let (session, node) = self.mounted_node(node)?;
        session.reader().get(node)?.properties.heading_level()
    }

    /// The item that a key reaches, and the list that holds it or is beside it. Its row is mounted
    /// then. `focused` is no stop when Tab enters the group. None keeps the focus.
    pub fn reach_item(
        &mut self,
        group: u32,
        focused: u32,
        stops: &Stops,
        reach: &Reach,
    ) -> Option<(u32, u32)> {
        let lists = self.group_lists(group)?;
        let session = self.session.as_ref()?;
        let reader = session.reader();
        let (_, group) = self.mounted_node(group)?;
        let owner = reader.get(group)?.properties;
        let (role, wraps) = if owner.has_role_token("menu") {
            ("menuitem", true)
        } else if owner.has_role_token("tablist") {
            ("tab", true)
        } else if owner.has_role_token("tree") {
            ("treeitem", false)
        } else {
            ("option", false)
        };
        // A list can have gone or come since that frame.
        let position = |&id: &u32| {
            lists
                .iter()
                .position(|&list| reader.number(list) == Some(id))
        };
        let places: Vec<_> = stops.lists.iter().map(position).collect();
        let now = |stop: &Stop| {
            let place = match stop.place {
                RowPlace::Row(list, row) => RowPlace::Row((*places.get(list)?)?, row),
                RowPlace::Outside(before) => {
                    let before = places.iter().take(before).flatten().last();
                    RowPlace::Outside(before.map_or(0, |list| list + 1))
                }
            };
            Some(Stop { place, ..*stop })
        };
        let stops: Vec<_> = stops.items.iter().filter_map(now).collect();
        let from = stops.iter().position(|stop| stop.node == focused);
        let mut order = Vec::new();
        let mut counts = Vec::new();
        let mut next = 0;
        let outside = |order: &mut Vec<_>, next: &mut usize, at| {
            while (stops.get(*next)).is_some_and(|stop| stop.place == RowPlace::Outside(at)) {
                order.push(Spot::Stop(*next));
                *next += 1;
            }
        };
        for (at, &list) in lists.iter().enumerate() {
            outside(&mut order, &mut next, at);
            let (rows, count) = session.list_rows_mounted(list)?;
            counts.push(count);
            let rows: HashMap<_, _> = rows.into_iter().collect();
            // The list can have moved since the host read its stops.
            let mounted = |stop: &Stop, row| {
                let id = self.view.numbers.resolve(&reader, stop.node);
                let held = id.and_then(|id| reader.ancestor(id, |id| rows.contains_key(&id)));
                held.is_some_and(|held| rows[&held] == row)
            };
            let mut row = 0;
            while row < count {
                let end = match stops.get(next).map(|stop| stop.place) {
                    Some(RowPlace::Row(of, held)) if of == at => held.min(count),
                    _ => count,
                };
                if row < end {
                    order.push(Spot::Rows(at, row, end));
                    row = end;
                    continue;
                }
                let start = next;
                while stops
                    .get(next)
                    .is_some_and(|stop| stop.place == RowPlace::Row(at, row))
                {
                    next += 1;
                }
                if start < next && stops[start..next].iter().all(|stop| mounted(stop, row)) {
                    order.extend((start..next).map(Spot::Stop));
                } else if from.is_some_and(|from| (start..next).contains(&from)) {
                    let items = session.row_items(list, row, role)?;
                    let items = items.iter().filter(|item| !item.off).count();
                    order.extend((0..items).map(|item| Spot::Item(at, row, item)));
                } else {
                    order.push(Spot::Rows(at, row, row + 1));
                }
                row += 1;
            }
            // The list can have lost the last rows of that frame.
            let lost = |stop: &Stop| matches!(stop.place, RowPlace::Row(of, _) if of == at);
            while stops.get(next).is_some_and(lost) {
                order.push(Spot::Stop(next));
                next += 1;
            }
        }
        outside(&mut order, &mut next, lists.len());
        let at = from.and_then(|from| {
            let before = stops[..from].iter().rev();
            let nth = before
                .take_while(|stop| stop.place == stops[from].place)
                .count();
            order.iter().position(|spot| match *spot {
                Spot::Stop(i) => i == from,
                Spot::Rows(..) => false,
                Spot::Item(_, _, item) => item == nth,
            })
        });
        // An item without a level is at the first one.
        let level = |node| self.level(node).unwrap_or(1);
        let (backward, typed) = match reach {
            Reach::First => (false, ""),
            Reach::Last => (true, ""),
            Reach::Next if wraps => {
                order.rotate_left(at? + 1);
                (false, "")
            }
            Reach::Previous if wraps => {
                order.rotate_left(at?);
                (true, "")
            }
            Reach::Next | Reach::Child | Reach::LowerLevel(_) => {
                order.drain(..=at?);
                (false, "")
            }
            Reach::Previous | Reach::UpperLevel(_) => {
                order.truncate(at?);
                (true, "")
            }
            Reach::Typed(text) => {
                let single = usize::from(text.chars().count() == 1);
                order.rotate_left(at? + single);
                (false, text.as_str())
            }
        };
        // The lowest level since the focused item. An item with a higher one is under another.
        let lowest = core::cell::Cell::new(u32::MAX);
        let judge = |off: bool, level: u32, fits: bool| match *reach {
            Reach::UpperLevel(own) if level >= own => Found::Passes,
            Reach::UpperLevel(_) if off => Found::Ends,
            Reach::LowerLevel(own) if level <= own => Found::Ends,
            Reach::LowerLevel(_) if level > lowest.get() => Found::Passes,
            _ if off || !fits => {
                lowest.set(level);
                Found::Passes
            }
            _ => Found::Takes,
        };
        let read = |item: &exact_core_plan::RowItem| {
            let inner = if item.nested { u32::MAX } else { 1 };
            let fits =
                starts(&item.label, typed) && !(item.nested && matches!(reach, Reach::Child));
            judge(item.off, item.level.unwrap_or(inner), fits)
        };
        enum Destination {
            Mounted(u32, usize),
            InRow(usize, usize, usize),
        }
        // `Some(None)` ends the search.
        let find = |spot: Spot| match spot {
            Spot::Stop(i) => {
                let stop = &stops[i];
                let (list, lost) = match stop.place {
                    RowPlace::Row(list, row) => (list, row >= counts[list]),
                    RowPlace::Outside(before) => (before.min(lists.len() - 1), false),
                };
                match judge(lost, level(stop.node), typed.is_empty() || stop.named) {
                    Found::Passes => None,
                    Found::Takes => Some(Some(Destination::Mounted(stop.node, list))),
                    Found::Ends => Some(None),
                }
            }
            Spot::Rows(at, start, end) => {
                let in_row = |row| {
                    let items = session.row_items(lists[at], row, role)?;
                    let found = |item: &exact_core_plan::RowItem| match read(item) {
                        Found::Passes => None,
                        Found::Takes => Some(Some(Destination::InRow(at, row, item.at))),
                        Found::Ends => Some(None),
                    };
                    if backward {
                        items.iter().rev().find_map(found)
                    } else {
                        items.iter().find_map(found)
                    }
                };
                if backward {
                    (start..end).rev().find_map(in_row)
                } else {
                    (start..end).find_map(in_row)
                }
            }
            Spot::Item(at, row, item) => {
                let items = session.row_items(lists[at], row, role)?;
                let item = items.iter().filter(|item| !item.off).nth(item)?;
                match read(item) {
                    Found::Passes => None,
                    Found::Takes => Some(Some(Destination::InRow(at, row, item.at))),
                    Found::Ends => Some(None),
                }
            }
        };
        let destination = if backward {
            order.into_iter().rev().find_map(find)
        } else {
            order.into_iter().find_map(find)
        }??;
        let (list, row, mut item) = match destination {
            Destination::Mounted(node, list) => return Some((node, reader.number(lists[list])?)),
            Destination::InRow(list, row, item) => (lists[list], row, item),
        };
        let number = reader.number(list)?;
        let session = self.session.as_mut()?;
        let row = session.reveal_position(list, row).ok()??;
        self.view.forget_frames();
        self.view.status.changed(false);
        let reader = self.session.as_ref()?.reader();
        let item = item_at(&reader, row, role, &mut item)?;
        Some((reader.number(item)?, number))
    }
}

#[cfg(all(exact_choice_keys, not(exact_android_canvas)))]
impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Apple sends the focused node from the applied scene. Read the stops of
    /// that group here so an item can share a row with other stops.
    pub(super) fn seek_group_item(
        &mut self,
        group: u32,
        focused: u32,
        key: &str,
        typing: bool,
    ) -> Option<u32> {
        use exact_scene::{flag, state, Authored, Kind, Role};
        let reach = match key {
            _ if typing => Reach::Typed(key.to_owned()),
            "Home" => Reach::First,
            "End" => Reach::Last,
            "Next" => Reach::Next,
            "Child" => Reach::Child,
            "Previous" => Reach::Previous,
            _ => return None,
        };
        let rows = self.indexed_group(group)?;
        let scene = self.view.scene.snapshot();
        let owner = scene.role(group)?;
        let mut stops = Vec::new();
        let mut stack = vec![(group, RowPlace::Outside(0))];
        let mut passed = 0;
        while let Some((node, place)) = stack.pop() {
            let item = scene.item(node)?;
            let role = scene.role(node)?;
            if node != group
                && matches!(
                    role,
                    Role::Tree
                        | Role::Listbox
                        | Role::Tablist
                        | Role::Menu
                        | Role::Toolbar
                        | Role::Grid
                        | Role::Radiogroup
                        | Role::Dialog
                )
            {
                continue;
            }
            if item.node.flags & flag::DISABLED != 0
                || scene.inert(node)
                || scene.display_none(node)
                || scene
                    .row::<Authored>(node)
                    .is_some_and(|(a, _)| a.state & (state::HIDDEN | state::ARIADISABLED) != 0)
            {
                continue;
            }
            passed += usize::from(rows.0.get(passed).is_some_and(|rows| rows.list == node));
            let place = match place {
                RowPlace::Outside(_) => rows.row(node).unwrap_or(RowPlace::Outside(passed)),
                row => row,
            };
            let member = match owner {
                Role::Tree => role == Role::Treeitem,
                Role::Listbox => role == Role::Option,
                Role::Tablist => role == Role::Tab,
                Role::Menu => matches!(
                    role,
                    Role::Menuitem | Role::Menuitemradio | Role::Menuitemcheckbox
                ),
                _ => return None,
            };
            if member
                && (item.node.flags & flag::PRESSABLE != 0
                    || matches!(
                        Kind::of(item.node.kind),
                        Some(Kind::Checkbox | Kind::Switch)
                    ))
            {
                stops.push(Stop {
                    node,
                    place,
                    named: typing && scene.name(node).is_some_and(|name| starts(&name, key)),
                });
            }
            stack.extend(item.children.iter().rev().map(|&child| (child, place)));
        }
        if !typing && key == "Child" {
            if owner != Role::Tree || scene.row::<Authored>(focused)?.0.state & state::EXPANDED == 0
            {
                return None;
            }
            let child = |id| exact_scene::choices::branch(&*scene, group, id) == Some(focused);
            // Each row wrapper has the branch of the virtual list's children.
            // Without a list in this branch, its mounted items are all it has.
            let held = |rows: &ListRows| {
                let first = scene.item(rows.list).and_then(|item| item.children.first());
                first.copied().is_some_and(child)
            };
            if !rows.0.iter().any(held) {
                return stops
                    .iter()
                    .find(|stop| child(stop.node))
                    .map(|stop| stop.node);
            }
            stops.retain(|stop| stop.node == focused || child(stop.node));
        }
        #[cfg(not(exact_native))]
        drop(scene);
        let stops = Stops {
            lists: rows.0.iter().map(|rows| rows.list).collect(),
            items: stops,
        };
        let (item, _) = self.reach_item(group, focused, &stops, &reach)?;
        (item != focused).then_some(item)
    }
}
