//! Keyboard navigation over the keys of a virtualized list (LLP 1172.015 E11).
use super::*;
use crate::vocab::{PropId, StyleId};
use crate::{node_bindings, BindingKey};
use exact_core_regions::template::Enclosing;

// Bound a missed prefix independently of the number of files in a directory.
const SEARCH_ROWS: usize = 4096;

struct Choice {
    role: Option<Vec<Step>>,
    blocked: Vec<Vec<Step>>,
    label: Option<Vec<Step>>,
    text: Option<Vec<Step>>,
}

impl Choice {
    fn read(p: &Plan, root: NodesId, typing: bool, skip_aria_disabled: bool) -> Option<Self> {
        let mut role = None;
        let mut blocked = Vec::new();
        let mut label = None;
        let mut text = None;
        for b in node_bindings(p, &p.node(root)) {
            let steps = || exact_core_eval::lower(&p.code_at(b.expr)).ok();
            if b.is_prop(PropId::Disabled)
                || b.is_prop(PropId::Inert)
                || b.is_prop(PropId::AccessibilityElementsHidden)
                || skip_aria_disabled && b.is_prop(PropId::AccessibilityDisabled)
                || b.is_style(StyleId::Display)
                || b.is_style(StyleId::Visibility)
            {
                blocked.push(steps()?);
            } else if b.is_prop(PropId::AccessibilityRole) && b.direct_text(p).is_none() {
                role = Some(steps()?);
            } else if typing && b.is_prop(PropId::AccessibilityLabel) {
                label = Some(steps()?);
            } else if typing && b.is_prop(PropId::Text) {
                text = Some(steps()?);
            }
        }
        // A button's short title is a text child. A conditional subtree may
        // have a different name for each mount and needs an explicit label.
        if typing && text.is_none() {
            let mut children = p.nodes.iter().filter(|n| n.parent == Some(root));
            if let Some(child) = children.next().filter(|_| children.next().is_none()) {
                let title = node_bindings(p, &child).find(|b| b.is_prop(PropId::Text));
                if let Some(b) = title {
                    text = Some(exact_core_eval::lower(&p.code_at(b.expr)).ok()?);
                }
            }
        }
        Some(Self {
            role,
            blocked,
            label,
            text,
        })
    }

    fn accepts(
        &self,
        member: Option<u32>,
        mut read: impl FnMut(&[Step]) -> Option<Value>,
        named: Option<&dyn Fn(&str) -> bool>,
    ) -> Option<bool> {
        if let Some(role) = &self.role {
            let value = read(role)?;
            let bound = value.as_str()?.split_ascii_whitespace().find_map(|word| {
                crate::catalog::ROLES
                    .iter()
                    .find(|(token, _)| token.eq_ignore_ascii_case(word))
            })?;
            if Some(bound.1) != member {
                return Some(false);
            }
        }
        for test in &self.blocked {
            let value = read(test)?;
            if value == Value::Bool(true) || matches!(value.as_str(), Some("none" | "hidden")) {
                return Some(false);
            }
        }
        let Some(matches) = named else {
            return Some(true);
        };
        if let Some(label) = &self.label {
            let value = read(label)?;
            let text = value.as_str()?;
            if !text.is_empty() {
                return Some(matches(text));
            }
        }
        Some(matches(read(self.text.as_ref()?)?.as_str()?))
    }
}

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// The list and the logical position of the row that holds an item.
    pub(super) fn choice_row(&self, item: SlotId) -> Option<(SlotId, usize)> {
        let wrapper = self.core.layout_output(item)?.parent?;
        let id = self.core.layout_output(wrapper)?.parent?;
        let mut rows = self.list(id)?.mounted.iter();
        match rows.find(|m| m.slot == Some(wrapper))?.child {
            Child::Row(at) => Some((id, at)),
            _ => None,
        }
    }

    /// The list and logical position of a keyboard destination. Only the
    /// eligibility and name bindings run, in the enclosing row's lexical scope.
    pub fn choice_position(
        &self,
        focused: SlotId,
        key: &str,
        typing: bool,
        skip_aria_disabled: bool,
        starts: fn(&str, &str) -> bool,
    ) -> Option<(SlotId, usize)> {
        let (id, at) = self.choice_row(focused)?;
        let list = self.list(id)?;
        let root = self.node_site(focused)?;
        let spec = Choice::read(&self.plan, root, typing, skip_aria_disabled)?;
        let member = self.reader().get(focused)?.properties.role();
        let state = self.state.as_ref()?;
        let changes = BTreeMap::new();
        let mut image = Image::<DATA>::new(state, &changes);
        let mut scratch = exact_core_eval::Scratch::default();
        let named = |name: &str| starts(name, key);
        let named = typing.then_some(&named as &dyn Fn(&str) -> bool);
        within(&list.site.frames, &mut image, |scope| {
            let mut accepts = |&i: &usize| {
                let row = Enclosing {
                    region: list.site.region,
                    context: list.site.context.clone(),
                    index: Some(i),
                    value: Some(list.row(i).item.clone()),
                    lazy: None,
                };
                within(&[row], scope, |scope| {
                    spec.accepts(
                        member,
                        |steps| scratch.run(steps, &self.plan, scope).ok(),
                        named,
                    )
                }) == Some(true)
            };
            let len = list.len();
            let position = if typing {
                let start = at + usize::from(key.chars().count() == 1);
                (start..len).chain(0..start).take(SEARCH_ROWS).find(accepts)
            } else {
                match key {
                    "Home" => (0..len).find(accepts),
                    "End" => (0..len).rev().find(accepts),
                    "PageDown" | "PageUp" => {
                        // Leave one row of overlap and move at least one item.
                        let index = list.index.borrow();
                        let height = f64::from(self.list_port(id)?.height);
                        let step = (height - index.height(at)?).max(0.);
                        let top = index.prefix(at)?;
                        if key == "PageDown" {
                            let page = index
                                .row_at(top + step)
                                .ok()?
                                .unwrap_or(len - 1)
                                .max(at + 1);
                            (page..len)
                                .find(&mut accepts)
                                .or_else(|| (at + 1..page).rev().find(accepts))
                        } else {
                            let page = index
                                .row_at((top - step).max(0.))
                                .ok()??
                                .min(at.checked_sub(1)?);
                            (0..=page)
                                .rev()
                                .find(&mut accepts)
                                .or_else(|| (page + 1..at).find(accepts))
                        }
                    }
                    _ => None,
                }
            }?;
            (position != at).then_some((id, position))
        })
    }
}
