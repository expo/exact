//! What a drag in an authored test does to an element with `pan` and to a list whose rows move,
//! without a host's gesture recognizer.

use crate::*;
use alloc::vec::Vec;
use exact_core_plan::{vocab::StyleId, BindingKey};
use exact_plan::EventKind;
use exact_scene::ReorderDropPayload;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Whether a finger that moves `by` from the middle of this element pans it on every host. A
    /// box that scrolls the same way can take the drag, unless the element has a `touch-action`.
    pub fn test_pans(&self, node: u32, by: [f64; 2]) -> bool {
        let Some((session, id)) = self.mounted_node(node).filter(|_| self.authored_test()) else {
            return false;
        };
        let site = session.node_site(id);
        let Some(site) = site.and_then(|site| self.plan.nodes.get(site.0 as usize)) else {
            return false;
        };
        let binds = |find: &dyn Fn(&exact_plan::BindingsRow) -> bool| {
            (site.bindings.iter()).any(|binding| find(&self.plan.binding(binding)))
        };
        // A `gesture` and a place where a pan can start are in the dataset.
        let pans = session.handler(id, EventKind::Pan).is_some();
        if !pans || binds(&|b| b.is_prop(PropId::Dataset)) || self.visible_mount(id).is_none() {
            return false;
        }
        let horizontal = by[0].abs() > by[1].abs();
        let reader = session.reader();
        binds(&|b| b.is_style(StyleId::TouchAction))
            || reader
                .ancestor(id, |slot| {
                    let number = reader.get(slot).map(|row| row.number);
                    number.is_some_and(|at| {
                        self.test_scroll_horizontal(at) == Some(horizontal)
                            || self.test_scrolls_across(at, !horizontal)
                    })
                })
                .is_none()
    }

    /// The finger moves an element with `pan` and lifts at rest.
    pub(crate) fn authored_drag(
        &mut self,
        node: u32,
        by: [f64; 2],
        writes: &mut Vec<Write>,
    ) -> Verdict {
        if !self.test_pans(node, by) {
            return Verdict::Dropped;
        }
        let (_, id) = self.mounted_node(node).expect("an element that pans");
        let moved = self.deliver_action_args(id, EventKind::Pan, &by.map(Value::Number), writes);
        // The pan can unmount its element.
        let lifted = self
            .mounted_node(node)
            .filter(|(session, id)| session.handler(*id, EventKind::Panrelease).is_some());
        match lifted {
            Some((_, id)) if moved == Verdict::Accepted => {
                let still = [0.; 2].map(Value::Number);
                self.deliver_action_args(id, EventKind::Panrelease, &still, writes)
            }
            _ => moved,
        }
    }

    /// A grip moves its row to the place of another.
    pub(crate) fn authored_drop(
        &mut self,
        grip: u32,
        onto: u32,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        if !self.authored_test() {
            return Verdict::AppRefused;
        }
        let drop = self.test_drop(grip, onto);
        let drop = drop.and_then(|(list, mount, drop)| self.prepare_drop(list, mount, drop));
        drop.map_or(Verdict::Dropped, |(id, args)| {
            self.deliver_action_args(id, EventKind::Reorderdrop, &args, writes)
        })
    }

    /// The list that the row lands in, the generation of its mount and what moves.
    fn test_drop(&self, grip: u32, onto: u32) -> Option<(u32, u32, ReorderDropPayload)> {
        let session = self.session.as_ref()?;
        let reader = session.reader();
        let shown = |node| {
            reader
                .resolve(node)
                .filter(|&id| self.visible_mount(id).is_some())
        };
        let (grip, from_list_id) = crate::reorder::enabled_grip(&reader, shown(grip)?)?;
        let onto = shown(onto)?;
        let source = reader.ancestor(grip, |slot| {
            (reader.get(slot)).is_some_and(|row| crate::reorder::named(&row, &from_list_id))
        })?;
        let target = reader.ancestor(onto, |slot| {
            session.handler(slot, EventKind::Reorderdrop).is_some()
        })?;
        let list = reader.get(target)?;
        let to_list_id = list
            .properties
            .string(StringProperty::Id)?
            .with_str(|id| String::from(id));
        let core = session.style_reader();
        let rows = |list, id: &str| {
            let (_, site) = self.view.sites.site(session.core(), list)?;
            crate::reorder::rows(&core, &reader, list, site.declaration, id)
        };
        let holding = |rows: &[(SlotId, String)], inner| {
            let row = reader.ancestor(inner, |slot| rows.iter().any(|row| row.0 == slot))?;
            rows.iter().position(|(at, _)| *at == row)
        };
        let (from, to) = (rows(source, &from_list_id)?, rows(target, &to_list_id)?);
        let (at, place) = (holding(&from, grip)?, holding(&to, onto)?);
        // A row that moves down lands after the row whose place it takes.
        let before = place + usize::from(source == target && at < place);
        let drop = ReorderDropPayload {
            item_key: from[at].1.clone(),
            copy: false,
            before_key: to.get(before).map(|row| row.1.clone()),
            from_list_id,
            to_list_id,
        };
        let mount = core.list_generation(target);
        Some((list.number, mount.unwrap_or(list.mount_generation), drop))
    }
}
