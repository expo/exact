//! The windows of a plan, with those over rows that the calls of a component supply.
use super::{admit, pitch, visit_list, Window};
use crate::plan::Plan;
use exact_core_engine::DevStyleSnapshot;
use exact_kernel_style::NodeType;
use exact_plan::{ArmsId, NodesId, NodesRow, RegionsRow};
use std::collections::BTreeMap;

/// The windows of a plan.
#[derive(Default)]
pub(crate) struct Windows {
    pub(super) lists: BTreeMap<usize, Window>,
    /// For the children of each call that a windowed list shows: that list, and its window over
    /// the rows of this call.
    fills: BTreeMap<ArmsId, (NodesId, Window)>,
}

impl Window {
    /// One window for a list of a shared component, whose calls each supply their own rows.
    fn over(self, other: &Self) -> Self {
        let (known, guess) = if self.measured {
            (other, &self)
        } else {
            (&self, other)
        };
        Window {
            pitch: guess.pitch,
            estimate: guess.estimate,
            measured: guess.measured,
            short: self.short && other.short,
            by_call: self.by_call || known.height() != guess.height(),
            pins: self.pins || other.pins,
            glides: self.glides || other.glides,
            edge_margin: self.edge_margin || other.edge_margin,
            fragments: self.fragments || other.fragments,
            patch_items: self.patch_items || other.patch_items,
            fragment_children: self.fragment_children || other.fragment_children,
            image_rows: self.image_rows || other.image_rows,
            lazy: self.lazy || other.lazy,
            recycle: self.recycle && other.recycle,
            item_only_key: self.item_only_key || other.item_only_key,
            images: self.images || other.images,
            ..self
        }
    }

    /// The height of every row, where the plan gives it.
    fn height(&self) -> Option<f64> {
        (!self.measured).then_some(self.pitch)
    }

    /// What a call adds to its rows, for a list whose calls supply rows of different heights.
    pub fn of_call(self, rows: String) -> String {
        match self.height().filter(|_| self.by_call) {
            Some(height) => format!("Object.assign({rows},{{pitch:{height}}})"),
            None => rows,
        }
    }
}

/// The only region under a parent, where nothing else is.
fn sole_region<'a>(
    plan: &'a Plan,
    parent: Option<NodesId>,
    arm: Option<ArmsId>,
) -> Option<&'a RegionsRow> {
    match plan.sole_children(parent, arm)? {
        ([], [region]) => Some(&plan.regions[*region]),
        _ => None,
    }
}

pub(super) fn all_windows<'a>(plan: &'a Plan) -> &'a Windows {
    plan.facts.list_windows.get_or_init(|| {
        let mut found = Windows::default();
        for (i, node) in plan.nodes.iter().enumerate() {
            let id = NodesId(i as u32);
            if node.node_type != NodeType::List as u8
                || crate::routes::split::pane(plan, i)
                || visit_list(plan, id)
            {
                continue;
            }
            let mut slots = plan.slots_at(Some(id), node.arm);
            let window = match slots.next() {
                Some((_, slot)) if slots.next().is_none() => {
                    admit_fills(plan, id, &node, slot.def, &mut found.fills)
                }
                Some(_) => None,
                None => sole_region(plan, Some(id), node.arm).and_then(|region| {
                    admit(plan, id, &node, region).filter(|window| !window.short)
                }),
            };
            found.lists.extend(window.map(|window| (i, window)));
        }
        found
    })
}

/// Admit a list that shows the children of its component. Every call has to pass, as the calls
/// share one element.
fn admit_fills(
    plan: &Plan,
    id: NodesId,
    node: &NodesRow,
    def: exact_plan::ComponentDefsId,
    fills: &mut BTreeMap<ArmsId, (NodesId, Window)>,
) -> Option<Window> {
    if plan.children(Some(id), node.arm) != (&[], &[]) {
        return None;
    }
    let frames = plan.component_use_frames.iter();
    let calls = frames
        .filter(|frame| plan.component_use(frame.use_id).def == def)
        .filter_map(|frame| frame.slot_arm)
        .map(|fill| Some((fill, sole_region(plan, None, Some(fill))?)))
        .collect::<Option<Vec<_>>>()?;
    let own = calls
        .iter()
        .map(|(_, region)| admit(plan, id, node, region))
        .collect::<Option<Vec<_>>>()?;
    let window = own.iter().copied().reduce(|all, own| all.over(&own))?;
    if window.short {
        return None;
    }
    fills.extend(calls.iter().zip(own).map(|(&(fill, _), own)| {
        let own = Window {
            lazy: own.lazy,
            item_only_key: own.item_only_key,
            row_root: own.row_root,
            pitch: own.pitch,
            estimate: own.estimate,
            measured: own.measured,
            ..window
        };
        (fill, (id, own))
    }));
    Some(window)
}

/// Each window with a row element of its own: that of a list, or of a call for a shared list.
pub(super) fn row_windows<'a>(plan: &'a Plan) -> impl Iterator<Item = &'a Window> {
    let Windows { lists, fills } = all_windows(plan);
    lists
        .values()
        .chain(fills.values().map(|(_, window)| window))
}

/// The loops whose rows a windowed list shows: its own, or one for each call that supplies them.
pub(crate) fn loops<'a>(plan: &'a Plan, list: NodesId) -> Vec<&'a RegionsRow> {
    let fills = all_windows(plan).fills.iter();
    let supplied = fills.filter(|(_, (id, _))| *id == list);
    let own = (Some(list), plan.node(list).arm);
    std::iter::once(own)
        .chain(supplied.map(|(&fill, _)| (None, Some(fill))))
        .filter_map(|(parent, arm)| sole_region(plan, parent, arm))
        .collect()
}

/// The windowed list that shows `arm`, the children of a call, and its window over their rows.
pub(crate) fn filled(plan: &Plan, arm: Option<ArmsId>) -> Option<(NodesId, Window)> {
    all_windows(plan).fills.get(&arm?).copied()
}

/// The window of the list at `view`, with the height and the rows that its call gives it.
pub(crate) fn shown(plan: &Plan, runner: &DevStyleSnapshot, view: u32) -> Option<Window> {
    let window = pitch(plan, runner.view_site(view)?)?;
    let supplied = || {
        let row = runner.collection(view)?.rows.first()?;
        let arm = plan.node(runner.view_site(row.root)?).arm?;
        filled(plan, plan.region(plan.arm(arm).region).arm)
    };
    let own = supplied().filter(|_| window.by_call);
    let window = own.map_or(window, |(_, own)| own);
    Some(window.of(runner.view_node(view)?))
}

#[cfg(test)]
mod tests {
    use crate::component_factories::tests::component_page;

    const FEEDS: &str = r#"component App:
  state count = 60
  action more:
    count = count + 1
  view:
    column:
      button "More" press=more
      Feed():
        for i in range(count) key=i:
          text `Fixed ${i}` height=30
      Feed():
        for i in range(count) key=i:
          text `Free ${i}`
component Feed:
  slot
  view:
    list height=120 listStyle="none" virtualized=true estimated-item-height=40:
      children
"#;

    /// The published rows of each list, without the class names and keys of its page.
    fn rows(page: &str) -> Vec<String> {
        let rows = page.split("data-window-item=\"").skip(1);
        rows.map(|row| {
            let (attrs, content) = row.split_once('>').unwrap();
            let style = attrs.split_once("style=").map_or("", |(_, style)| style);
            let text = content.split_once("</").unwrap().0.rsplit('>').next();
            format!("{}: {style}", text.unwrap())
        })
        .collect()
    }

    /// Rows of 30 points take fixed places, and the others follow each other.
    #[test]
    fn each_call_publishes_the_rows_of_its_own_window() {
        let manifest = r#"{"name":"feeds","id":"com.example.feeds","app":{"id":"com.example.feeds","name":"feeds"}}"#;
        let shared = component_page(manifest, FEEDS);
        let (page, feed) = FEEDS.split_once("component Feed:").unwrap();
        let own = page.replacen("Feed()", "Other()", 1);
        let copied = component_page(
            manifest,
            &format!("{own}component Feed:{feed}component Other:{feed}"),
        );
        assert!(shared.contains("function _c0") && !copied.contains("function _c0"));
        assert_eq!(rows(&shared), rows(&copied));
        assert!(
            rows(&shared)[1].starts_with("Fixed 1: \"position:absolute;inset-inline:0;top:30px")
        );
        assert!(shared.contains("{pitch:30}"));
    }
}
