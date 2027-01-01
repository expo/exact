//! Listbox and tree keys that reach the rows that a virtualized list has not mounted
//! (LLP 1172.011 E6).
use super::*;
use exact_core::scene_delta::ReaderProjection;
use exact_core_plan::BOUNDARIES;
use exact_scene::choices::starts;
use std::collections::HashMap;

/// A listbox or a tree with one virtualized list that has not mounted every row.
pub struct GroupRows {
    /// The element around each mounted row, and its index.
    pub mounted: HashMap<u32, usize>,
    pub count: usize,
}

/// An item that takes the focus, as the host shows it.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub node: u32,
    /// The row of the virtualized list that holds it.
    pub row: Option<usize>,
    /// Whether the typed text starts its label.
    pub named: bool,
}

/// Where a key goes from the focused item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    First,
    Last,
    Next,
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
    /// A row without a mounted stop.
    Row(usize),
}

/// The item of a mounted row at a place that `exact_core_plan::RowItem` gives.
fn item_at(
    reader: &ReaderProjection,
    node: SlotId,
    role: &str,
    left: &mut usize,
) -> Option<SlotId> {
    let row = reader.get(node)?.properties;
    if BOUNDARIES.iter().any(|word| row.has_role_token(word)) {
        return None;
    }
    if row.has_role_token(role) {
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
    /// The only virtualized list in an element, or the element itself.
    fn group_list(&self, group: u32) -> Option<SlotId> {
        if const { SELECT & exact_core_plan::WINDOWS == 0 } {
            return None;
        }
        let (session, group) = self.mounted_node(group)?;
        let reader = session.reader();
        let inside = |list: &SlotId| reader.ancestor(*list, |id| id == group).is_some();
        let mut lists = session.virtualized_list_slots().into_iter().filter(inside);
        lists.next().filter(|_| lists.next().is_none())
    }

    /// None if the keys of the group need only its mounted items.
    pub fn group_rows(&self, group: u32) -> Option<GroupRows> {
        let list = self.group_list(group)?;
        let session = self.session.as_ref()?;
        let (rows, count) = session.list_rows_mounted(list)?;
        if rows.len() == count {
            return None;
        }
        let reader = session.reader();
        let mounted = rows
            .into_iter()
            .filter_map(|(slot, row)| Some((reader.number(slot)?, row)));
        Some(GroupRows {
            mounted: mounted.collect(),
            count,
        })
    }

    /// The item that a key reaches, and its list. The row is mounted then. `stops` are in
    /// reading order. None keeps the focus.
    pub fn reach_item(
        &mut self,
        group: u32,
        focused: u32,
        stops: &[Stop],
        reach: &Reach,
    ) -> Option<(u32, u32)> {
        let list = self.group_list(group)?;
        let session = self.session.as_ref()?;
        let (rows, count) = session.list_rows_mounted(list)?;
        let reader = session.reader();
        let number = reader.number(list)?;
        let rows: HashMap<_, _> = rows.into_iter().collect();
        // The list can have moved since the host read its stops.
        let mounted = |stop: &Stop| {
            let id = self.view.numbers.resolve(&reader, stop.node);
            let row = id.and_then(|id| reader.ancestor(id, |id| rows.contains_key(&id)));
            row.and_then(|row| rows.get(&row)).copied() == stop.row
        };
        let first = stops.iter().position(|stop| stop.row.is_some())?;
        let after = stops.iter().rposition(|stop| stop.row.is_some())? + 1;
        let mut order: Vec<_> = (0..first).map(Spot::Stop).collect();
        let mut next = first;
        for row in 0..count {
            let start = next;
            while next < after && stops[next].row.is_none_or(|at| at == row) {
                next += 1;
            }
            if start < next && stops[start..next].iter().all(mounted) {
                order.extend((start..next).map(Spot::Stop));
            } else {
                order.push(Spot::Row(row));
            }
        }
        order.extend((after..stops.len()).map(Spot::Stop));
        let from = stops.iter().find(|stop| stop.node == focused)?;
        let at = order.iter().position(|spot| match *spot {
            Spot::Stop(i) => stops[i].node == focused,
            Spot::Row(row) => from.row == Some(row),
        });
        let (backward, typed) = match reach {
            Reach::First => (false, ""),
            Reach::Last => (true, ""),
            Reach::Next => {
                order.drain(..=at?);
                (false, "")
            }
            Reach::Previous => {
                order.truncate(at?);
                (true, "")
            }
            Reach::Typed(text) => {
                let single = usize::from(text.chars().count() == 1);
                order.rotate_left(at? + single);
                (false, text.as_str())
            }
        };
        let (_, group) = self.mounted_node(group)?;
        let tree = reader.get(group)?.properties.has_role_token("tree");
        let role = if tree { "treeitem" } else { "option" };
        let find = |spot: Spot| match spot {
            Spot::Stop(i) => (typed.is_empty() || stops[i].named).then_some((spot, 0)),
            Spot::Row(row) => {
                let items = session.row_items(list, row, role)?;
                let mut items = items.iter().filter(|item| starts(&item.label, typed));
                let item = if backward {
                    items.next_back()
                } else {
                    items.next()
                };
                Some((spot, item?.at))
            }
        };
        let (spot, mut item) = if backward {
            order.into_iter().rev().find_map(find)
        } else {
            order.into_iter().find_map(find)
        }?;
        let row = match spot {
            Spot::Stop(i) => return Some((stops[i].node, number)),
            Spot::Row(row) => row,
        };
        let session = self.session.as_mut()?;
        let row = session.reveal_position(list, row).ok()??;
        self.view.forget_frames();
        self.view.status.changed(false);
        let reader = self.session.as_ref()?.reader();
        let item = item_at(&reader, row, role, &mut item)?;
        Some((reader.number(item)?, number))
    }
}
