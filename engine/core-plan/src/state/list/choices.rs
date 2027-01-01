//! The options or tree items of a list's rows, which the keys of a listbox or a tree reach before
//! the list mounts them (LLP 1172.011 E6).
use super::*;
use crate::vocab::{NodeType, PropId};
use exact_core::scene_delta::{has_role_token, Field, StringProperty};
use exact_core::style_ir::StylePropId as P;
use exact_plan::EventKind;

/// An item that takes the focus.
#[derive(Debug, PartialEq)]
pub struct RowItem {
    /// Its place among the items of the row, with those that do not take the focus.
    pub at: usize,
    pub label: String,
}

/// What ends a group, as the hosts have it.
pub const BOUNDARIES: [&str; 8] = [
    "toolbar",
    "grid",
    "listbox",
    "tree",
    "tablist",
    "radiogroup",
    "menu",
    "dialog",
];

struct Reader<'a> {
    plan: &'a Plan,
    role: &'a str,
    count: usize,
    found: Vec<RowItem>,
}

fn string(node: &Node<Value>, wanted: Field) -> Option<&str> {
    let mut fields = node.fields.iter();
    fields.find_map(|(field, value)| value.as_ref()?.as_str().filter(|_| *field == wanted))
}

fn on(node: &Node<Value>, flags: &[PropId]) -> bool {
    node.fields.iter().any(|(field, value)| {
        let asked = |id| flags.iter().any(|flag| *flag as u16 == id);
        matches!(field, Field::Column(id, _) if asked(*id))
            && matches!(value, Some(Value::Bool(true)))
    })
}

fn hidden(node: &Node<Value>) -> bool {
    on(node, &[PropId::AccessibilityElementsHidden]) || undisplayed(node)
}

fn undisplayed(node: &Node<Value>) -> bool {
    node.fields.iter().any(|(field, value)| {
        matches!(field, Field::Style(P::DISPLAY, _))
            && value.as_ref().and_then(Value::as_str) == Some("none")
    })
}

fn label(node: &Node<Value>, out: &mut String) {
    if let Some(label) = string(node, Field::String(StringProperty::Label)) {
        out.push_str(label);
        return;
    }
    out.push_str(node.row.text.as_ref().and_then(Value::as_str).unwrap_or(""));
    for child in node.children.iter().filter(|child| !hidden(child)) {
        label(child, out);
    }
}

impl Reader<'_> {
    fn focusable(&self, node: &Node<Value>) -> bool {
        if string(node, Field::String(StringProperty::Href)).is_some() {
            return true;
        }
        let Some(row) = self.plan.nodes.get(node.declaration as usize) else {
            return false;
        };
        let mut handlers = row.handlers.iter();
        [NodeType::Pressable as u8, NodeType::Control as u8].contains(&row.node_type)
            || handlers.any(|h| self.plan.handler(h).event == EventKind::Press)
    }

    fn read(&mut self, node: &Node<Value>, off: bool) {
        let role = string(node, Field::Role).unwrap_or("");
        if BOUNDARIES.iter().any(|word| has_role_token(role, word)) {
            return;
        }
        let off = off
            || undisplayed(node)
            || on(
                node,
                &[
                    PropId::AccessibilityElementsHidden,
                    PropId::AccessibilityDisabled,
                    PropId::Disabled,
                    PropId::Inert,
                ],
            );
        if has_role_token(role, self.role) {
            if !off && self.focusable(node) {
                let mut name = String::new();
                label(node, &mut name);
                self.found.push(RowItem {
                    at: self.count,
                    label: name,
                });
            }
            self.count += 1;
        }
        for child in &node.children {
            self.read(child, off);
        }
    }
}

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// The mounted rows of a list, in order, and how many rows it has. None if its rows form
    /// sections, which mount a part of a row.
    pub fn list_rows_mounted(&self, id: SlotId) -> Option<(Vec<(SlotId, usize)>, usize)> {
        let list = self.list(id)?;
        let rows = list.mounted.iter().filter_map(|m| match m.child {
            Child::Row(at) => Some((m.slot?, at)),
            Child::Space(..) => None,
        });
        let rows: Vec<_> = rows.collect();
        (!list.sections.grouped()).then_some((rows, list.len()))
    }

    /// The items of a row, mounted or not, that take the focus. `role` is `option` or `treeitem`.
    pub fn row_items(&self, id: SlotId, row: usize, role: &str) -> Option<Vec<RowItem>> {
        let list = self.list(id)?;
        list.get_row(row)?;
        let mut reader = Reader {
            plan: &self.plan,
            role,
            count: 0,
            found: Vec::new(),
        };
        reader.read(&self.evaluate_row(list, row)?.node, false);
        Some(reader.found)
    }
}
