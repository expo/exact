//! Read the members and the cell positions of toolbars and grids from a Linux presentation.
use super::*;
use exact_core_engine::recovery::{recovery_order, FocusCell};
use exact_scene::Role;
use std::collections::HashSet;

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

/// The toolbars and grids whose own actions hear the keys. The keys of a text field are its own.
pub(super) fn keyed(
    scene: &exact_scene::Snapshot,
    companion: &exact_core_engine::TerminalCompanion,
) -> HashSet<u32> {
    let role = |id: u32| {
        let tag = companion.node(id).and_then(|m| m.semantic_tag.as_deref());
        match tag {
            Some("dialog") => Role::Dialog,
            _ => scene.role(id).unwrap_or(Role::None),
        }
    };
    let listens = |id: &u32| {
        let kind = scene.item(*id).and_then(|item| Kind::of(item.node.kind));
        kind != Some(Kind::Field)
    };
    let heard = companion
        .nodes
        .iter()
        .filter(|(_, meta)| meta.supplies_keys);
    heard
        .map(|(&id, _)| id)
        .filter(listens)
        .filter_map(|id| {
            std::iter::successors(Some(id), |&id| scene.parent(id)).find(|&id| boundary(role(id)))
        })
        .collect()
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

/// Where an element stands in its group, with the sides of its cell.
#[derive(Clone, Copy, Default)]
struct Place {
    row: Option<u32>,
    cell: Option<(u32, (f64, f64))>,
    selected: bool,
}

/// The controls of a toolbar or a grid that keys reach, in order.
#[derive(Default)]
pub(super) struct Group {
    grid: bool,
    pub cells: Vec<FocusCell>,
    last: Option<u32>,
    pub stops: Vec<Target>,
    /// The members that `aria-hidden` keeps from the keys and from Tab.
    pub hidden: Vec<Target>,
    /// The first stop of a grid that shows as selected.
    pub selected: Option<usize>,
}

impl Group {
    fn new(grid: bool) -> Self {
        Self {
            grid,
            ..Self::default()
        }
    }

    /// Whether the control is a member. In a grid, one outside the cells is none.
    fn add(&mut self, place: Place, target: Target, hidden: bool) -> bool {
        let (row, (id, (left, right))) = match (self.grid, place.row, place.cell) {
            (true, Some(row), Some(cell)) => (row, cell),
            (true, ..) => return false,
            (false, ..) => (0, (target.node, (0., 0.))),
        };
        if hidden {
            self.hidden.push(target);
            return true;
        }
        if self.last != Some(id) {
            self.cells.push(FocusCell {
                row,
                count: 0,
                left,
                right,
            });
            self.last = Some(id);
        }
        self.cells.last_mut().unwrap().count += 1;
        if self.grid && place.selected && self.selected.is_none() {
            self.selected = Some(self.stops.len());
        }
        self.stops.push(target);
        true
    }

    fn candidates(
        self,
        focused: Target,
        controls: &[Control],
    ) -> Option<impl Iterator<Item = Target>> {
        let at = self.stops.iter().position(|&t| t == focused)?;
        let live: HashSet<_> = controls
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
    fn child(
        self,
        id: u32,
        role: Role,
        selected: bool,
        sides: impl FnOnce() -> (f64, f64),
    ) -> Self {
        let mut place = self;
        place.selected |= selected;
        match role {
            Role::Row => {
                place.row = Some(id);
                place.cell = None;
            }
            Role::Gridcell | Role::Columnheader | Role::Rowheader
                if place.row.is_some() && place.cell.is_none() =>
            {
                place.cell = Some((id, sides()));
            }
            _ => (),
        }
        place
    }
}

/// The mounted elements by widget.
pub(super) type Mounted<'a> = HashMap<Widget, (Target, &'a Native)>;

pub(super) fn mounted(widgets: &HashMap<Target, Native>) -> Mounted<'_> {
    let natives = widgets.iter();
    natives.map(|(&t, n)| (n.widget.clone(), (t, n))).collect()
}

/// Reads a group from the widgets. The siblings of the last mounted tree keep their order until
/// the first widget is rebound.
pub(super) fn read(
    owner: &Native,
    nodes: &Mounted<'_>,
    selected: impl Fn(Target) -> bool,
    sides: impl Fn(Target, &Widget) -> (f64, f64),
) -> Group {
    let mut group = Group::new(owner.written == Role::Grid);
    let mut stack = vec![(owner.widget.clone(), Place::default(), false)];
    while let Some((widget, mut place, mut hidden)) = stack.pop() {
        if widget != owner.widget {
            if let Some(&(target, native)) = nodes.get(&widget) {
                if boundary(native.written) || !widget.is_sensitive() {
                    continue;
                }
                hidden |= native.hidden();
                place = place.child(target.node, native.written, selected(target), || {
                    sides(target, &widget)
                });
                if member(native.kind) {
                    group.add(place, target, hidden);
                }
            }
        }
        let children = std::iter::successors(widget.last_child(), WidgetExt::prev_sibling);
        stack.extend(children.map(|child| (child, place, hidden)));
    }
    group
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
        .find_map(|p| old.get(&p).filter(|n| boundary(n.written)))?;
    if !matches!(owner.written, Role::Grid | Role::Toolbar)
        || controls.iter().any(|c| c.target == focused && eligible(c))
    {
        return None;
    }
    let sides = |_, cell: &Widget| {
        cell.compute_bounds(&owner.widget)
            .map_or((f64::NAN, f64::NAN), |b| {
                (b.x() as f64, (b.x() + b.width()) as f64)
            })
    };
    read(owner, &mounted(old), |_| false, sides).candidates(focused, controls)
}

/// The toolbar or grid around a control of the direct presenter.
#[cfg(feature = "wayland-desktop")]
pub(super) fn owner(controls: &[Control], member_of: Target) -> Option<&Control> {
    let find = |t: Target| controls.iter().find(|c| c.target == t);
    let current = find(member_of).filter(|c| member(c.kind))?;
    std::iter::successors(current.parent, |p| find(*p)?.parent)
        .find_map(|p| find(p).filter(|c| boundary(c.written)))
        .filter(|c| matches!(c.written, Role::Grid | Role::Toolbar))
}

#[cfg(feature = "wayland-desktop")]
pub(super) fn read_direct(controls: &[Control], owner: &Control) -> Group {
    let mut places = HashMap::from([(owner.target, (Place::default(), 0))]);
    let mut group = Group::new(owner.written == Role::Grid);
    for c in controls {
        let Some((parent, origin)) = c.parent.as_ref().and_then(|p| places.get(p)) else {
            continue;
        };
        if boundary(c.written) || !c.enabled {
            continue;
        }
        let x = origin + c.rect.x;
        let selected = c.state & exact_scene::state::SELECTED != 0;
        let place = parent.child(c.target.node, c.written, selected, || {
            (x as f64, x as f64 + c.rect.w as f64)
        });
        if member(c.kind) {
            group.add(place, c.target, c.hidden);
        }
        places.insert(c.target, (place, c.content_left(x)));
    }
    group
}

#[cfg(feature = "wayland-desktop")]
pub(super) fn direct(old: &[Control], focused: Target, controls: &[Control]) -> Option<Target> {
    let group = read_direct(old, owner(old, focused)?);
    let next = group.candidates(focused, controls)?.next();
    next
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
        // GTK scrolls to what gets the focus, in later frames.
        let passed = Rc::new(Cell::new(false));
        let far = passed.clone();
        button("Far").connect_has_focus_notify(move |_| far.set(true));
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
        assert!(!passed.get(), "the focus went by way of Far");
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
