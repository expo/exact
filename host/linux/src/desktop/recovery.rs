//! Read group membership and cell positions from the previous Linux presentation.
use super::*;
use exact_core_engine::recovery::{recovery_order, FocusCell};
use exact_scene::Role;

/// A `focus` of the action has priority when its element can take the focus.
pub(super) fn allowed(
    active: bool,
    aim: &[(u32, crate::host::Aimed)],
    controls: &[Control],
) -> bool {
    let takes = |node: u32| controls.iter().any(|c| c.target.node == node && c.enabled);
    active
        && !aim
            .iter()
            .any(|(node, action)| matches!(action, crate::host::Aimed::Focus) && takes(*node))
}

fn boundary(role: Role) -> bool {
    matches!(
        role,
        Role::Toolbar | Role::Grid | Role::Tablist | Role::Radiogroup | Role::Menu | Role::Dialog
    )
}

pub(super) fn member(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Button | Kind::Pressable | Kind::Checkbox | Kind::Switch
    )
}

fn eligible(c: &Control) -> bool {
    c.enabled && !c.hidden && member(c.kind)
}

#[derive(Clone, Copy, Default)]
struct Place {
    row: Option<u32>,
    cell: Option<(u32, f64, f64)>,
}

#[derive(Default)]
struct Group {
    cells: Vec<FocusCell>,
    stops: Vec<Target>,
    last: Option<u32>,
}

impl Group {
    fn add(&mut self, place: Place, target: Target, grid: bool) {
        let (row, cell, left, right) = if grid {
            let (Some(row), Some((cell, left, right))) = (place.row, place.cell) else {
                return;
            };
            (row, cell, left, right)
        } else {
            (0, target.node, 0., 0.)
        };
        if self.last != Some(cell) {
            self.cells.push(FocusCell {
                row,
                count: 0,
                left,
                right,
            });
            self.last = Some(cell);
        }
        self.cells.last_mut().unwrap().count += 1;
        self.stops.push(target);
    }

    fn candidates(
        self,
        focused: Target,
        controls: &[Control],
    ) -> Option<impl Iterator<Item = Target>> {
        let at = self.stops.iter().position(|&t| t == focused)?;
        let live: std::collections::HashSet<_> = controls
            .iter()
            .filter(|c| eligible(c))
            .map(|c| c.target)
            .collect();
        Some(
            recovery_order(&self.cells, at)
                .into_iter()
                .map(move |i| self.stops[i])
                .filter(move |t| live.contains(t)),
        )
    }
}

impl Place {
    fn child(mut self, id: u32, role: Role, bounds: impl FnOnce() -> (f64, f64)) -> Self {
        match role {
            Role::Row => {
                self.row = Some(id);
                self.cell = None;
            }
            Role::Gridcell | Role::Columnheader | Role::Rowheader
                if self.row.is_some() && self.cell.is_none() =>
            {
                let (left, right) = bounds();
                self.cell = Some((id, left, right));
            }
            _ => (),
        }
        self
    }
}

pub(super) fn replacements(
    old: &HashMap<Target, Native>,
    focused: Target,
    controls: &[Control],
) -> Option<impl Iterator<Item = Target>> {
    let current = old.get(&focused)?;
    if !member(current.kind) {
        return None;
    }
    let owner = std::iter::successors(current.parent, |p| old.get(p)?.parent)
        .find_map(|p| old.get(&p).filter(|n| boundary(n.role)))?;
    if !matches!(owner.role, Role::Grid | Role::Toolbar)
        || controls.iter().any(|c| c.target == focused && eligible(c))
    {
        return None;
    }
    // Sibling order in the last mounted tree survives until the first widget is rebound.
    let nodes: HashMap<_, _> = old
        .iter()
        .map(|(&t, n)| (n.widget.clone(), (t, n)))
        .collect();
    let mut group = Group::default();
    let mut stack = vec![(owner.widget.clone(), Place::default())];
    while let Some((widget, mut place)) = stack.pop() {
        if widget != owner.widget {
            if let Some(&(target, native)) = nodes.get(&widget) {
                if boundary(native.role) || native.hidden() || !widget.is_sensitive() {
                    continue;
                }
                place = place.child(target.node, native.role, || {
                    widget
                        .compute_bounds(&owner.widget)
                        .map_or((f64::NAN, f64::NAN), |b| {
                            (b.x() as f64, (b.x() + b.width()) as f64)
                        })
                });
                if member(native.kind) {
                    group.add(place, target, owner.role == Role::Grid);
                }
            }
        }
        let children = std::iter::successors(widget.last_child(), WidgetExt::prev_sibling);
        stack.extend(children.map(|child| (child, place)));
    }
    group.candidates(focused, controls)
}

#[cfg(feature = "wayland-desktop")]
pub(super) fn direct(old: &[Control], focused: Target, controls: &[Control]) -> Option<Target> {
    let by_id: HashMap<_, _> = old.iter().map(|c| (c.target, c)).collect();
    let current = by_id.get(&focused)?;
    if !member(current.kind) {
        return None;
    }
    let owner = std::iter::successors(current.parent, |p| by_id.get(p)?.parent)
        .find_map(|p| by_id.get(&p).filter(|c| boundary(c.role)))?;
    if !matches!(owner.role, Role::Grid | Role::Toolbar) {
        return None;
    }
    let mut places = HashMap::from([(owner.target, (Place::default(), 0))]);
    let mut group = Group::default();
    for c in old {
        let Some(&(parent, origin)) = c.parent.as_ref().and_then(|p| places.get(p)) else {
            continue;
        };
        if boundary(c.role) || c.hidden || !c.enabled {
            continue;
        }
        let x = origin + c.rect.x;
        let place = parent.child(c.target.node, c.role, || {
            (x as f64, x as f64 + c.rect.w as f64)
        });
        places.insert(c.target, (place, c.content_left(x)));
        if member(c.kind) {
            group.add(place, c.target, owner.role == Role::Grid);
        }
    }
    group.candidates(focused, controls)?.next()
}

#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const EXAMPLE: &str = r#"component App:
  state tools = ["bold", "italic", "code"]
  state rows = [1, 2, 3, 4, 5, 6]
  state locked = false
  state hidden = false
  state moved = false
  state gone = false
  action drop(name: string):
    tools = tools.filter(tool => tool != name)
  action lock:
    locked = true
  action hide:
    hidden = true
  action cut(row: number):
    rows = rows.filter(other => other != row)
  action vanish:
    gone = true
    focus("off")
  action leave:
    moved = true
    focus("done")
  view:
    column:
      row role="toolbar" aria-label="Format":
        for tool in tools key=tool:
          button tool testId=tool aria-label=`Remove ${tool}` press=drop(tool)
        button "Lock" testId="Lock" aria-label="Lock tools" disabled=locked press=lock
        row role="toolbar" aria-label="More":
          button "New"
        button "Help" testId="Help" aria-label="Show help"
      row role="toolbar" aria-label="Visibility":
        button "Hide" testId="Hide" aria-hidden=hidden press=hide
        button "Skip" aria-hidden=true
        button "Done" id="done" testId="Done"
      row role="toolbar" aria-label="Refused":
        button "First" testId="First"
        button "Off" id="off" disabled=true
        if !gone:
          button "Gone" testId="Gone" press=vanish
      scroll testId="files" height=90 width=300:
        column role="grid" aria-label="Files":
          for row in rows key=row:
            row role="row" height=44:
              button `File ${row}` role="gridcell" testId=`File ${row}` width=80 press=cut(row)
              row role="gridcell" width=210:
                if row == 1:
                  button "Skip" width=44 aria-hidden=true
                button "Open" width=(row == 2 ? 108 : 40)
                button `Cut ${row}` testId=`Cut ${row}` aria-label=`Remove row ${row}` press=cut(row)
      scroll testId="tools" height=60 width=300:
        column role="toolbar" aria-label="Tools":
          if !moved:
            button "Leave" testId="Leave" press=leave
          view height=300
          button "Far" testId="Far"
"#;

#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const MOVES: [(&str, &str); 9] = [
    ("Cut 1", "Cut 2"),
    ("Cut 2", "Cut 3"),
    ("File 6", "File 5"),
    ("Cut 5", "Cut 4"),
    ("Lock", "Help"),
    ("italic", "code"),
    ("Hide", "Done"),
    ("Gone", "First"),
    ("Leave", "Done"),
];

#[cfg(all(test, feature = "context-menus"))]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn group_recovery_on_gtk() {
    use gtk4::ScrolledWindow;
    use layers::tests::{in_window, labelled, Hand};
    let name = "recovery::group_recovery_on_gtk";
    in_window(name, contract::compile(EXAMPLE).unwrap(), async {
        let hand = Hand::opened("bold").await;
        let button = |name| {
            labelled(hand.0.upcast_ref(), name)
                .unwrap()
                .parent()
                .unwrap()
        };
        let scroll = |name| {
            button(name)
                .ancestor(ScrolledWindow::static_type())
                .and_downcast::<ScrolledWindow>()
                .unwrap()
                .vadjustment()
        };
        for (from, to) in MOVES {
            if from == "File 6" {
                let axis = scroll(from);
                axis.set_value(axis.upper());
                assert!(axis.value() > 0.);
            }
            assert!(button(from).grab_focus());
            hand.focused(from).await;
            hand.key("space").await;
            hand.focused(to).await;
        }
        assert_eq!(scroll("Far").value(), 0.);
        hand.0.close();
    });
}

#[cfg(all(test, feature = "context-menus"))]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn focus_outside_a_group_on_gtk() {
    use layers::tests::{in_window, labelled, Hand};
    let source = r#"routes nav:
  home "/":
    note "/note"

component App:
  state swapped = false
  state unread = false
  action hide:
    unread = true
    nav = push(nav, "/note")
  action swap:
    swapped = true
    focus("off")
  view:
    column:
      button "Hide" aria-hidden=unread press=hide
      if !swapped:
        button "Swap" press=swap
      button "Off" id="off" disabled=true
"#;
    let name = "recovery::focus_outside_a_group_on_gtk";
    in_window(name, contract::compile(source).unwrap(), async {
        let hand = Hand::opened("Hide").await;
        let press = |name: &'static str| {
            let button = labelled(hand.0.upcast_ref(), name).unwrap().parent();
            assert!(button.unwrap().grab_focus());
            let hand = &hand;
            async move {
                hand.focused(name).await;
                hand.key("space").await;
            }
        };
        press("Hide").await;
        hand.shows("Back").await;
        hand.focused("Hide").await;
        press("Swap").await;
        hand.focused("Back").await;
        hand.0.close();
    });
}
