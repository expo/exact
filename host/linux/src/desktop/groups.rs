//! One Tab stop and arrow keys in each keyboard group of a GTK window (LLP 1172.011 E6).
use super::recovery::{mounted, read, Group};
use super::*;
use exact_core_engine::recovery::{recovery_order, GroupKeys};
use glib::Propagation::{Proceed, Stop};
use gtk4::prelude::GtkWindowExt;
use gtk4::DirectionType;
use std::collections::HashSet;

/// What survives a change of page: the node and its generation.
type Node = (u32, u32);

fn node(t: Target) -> Node {
    (t.node, t.generation)
}

/// What the controls of a frame say about its groups.
#[derive(Default)]
pub(super) struct Facts {
    owners: Vec<(Target, GroupKeys, bool)>,
    selected: HashSet<Target>,
    /// The sides of each control of a page with a grid, and the left edge of its content. A widget
    /// has none before its first layout.
    sides: HashMap<Target, ((i32, i32), i32)>,
}

impl Facts {
    fn read(controls: &[Control]) -> Self {
        let owners = controls.iter();
        let owners: Vec<_> = owners
            .filter_map(|c| Some((c.target, c.keys?, c.rtl)))
            .collect();
        let selected = |c: &&Control| recovery::selected(c);
        let selected = match owners.is_empty() {
            true => HashSet::new(),
            false => controls.iter().filter(selected).map(|c| c.target).collect(),
        };
        let mut sides = HashMap::new();
        if owners.iter().any(|(_, keys, _)| *keys == GroupKeys::Grid) {
            for c in controls {
                let around = c.parent.and_then(|p| sides.get(&p));
                let left = around.map_or(0, |&(_, inside)| inside) + c.rect.x;
                sides.insert(c.target, ((left, left + c.rect.w), c.content_left(left)));
            }
        }
        Self {
            owners,
            selected,
            sides,
        }
    }
}

/// A group on display.
struct Shown {
    owner: Target,
    keys: GroupKeys,
    rtl: bool,
    group: Group,
    /// The widgets of the stops of the group, and those of its hidden members.
    stops: Vec<Widget>,
    hidden: Vec<Widget>,
    /// The member that had the focus last. A group behind a dialog keeps it.
    last: Option<Node>,
}

impl Shown {
    fn position(&self, at: Node) -> Option<usize> {
        self.group.stops.iter().position(|&t| node(t) == at)
    }

    /// Where Tab enters the group.
    fn stop(&self, focus: Option<&Widget>) -> usize {
        let focused = focus.and_then(|f| self.stops.iter().position(|w| w == f));
        let last = || self.last.and_then(|at| self.position(at));
        focused.or(self.group.entry()).or_else(last).unwrap_or(0)
    }
}

#[derive(Default)]
pub(super) struct Groups {
    shown: RefCell<Vec<Shown>>,
    /// An action of the app hears the keys first, and gives them to [`Groups::press`].
    pub heard: Cell<bool>,
    #[cfg(test)]
    pub scans: Cell<usize>,
}

impl Groups {
    /// Only an app that can have a group reads its controls.
    pub(super) fn facts(&self, controls: &[Control]) -> Facts {
        #[cfg(test)]
        self.scans.set(self.scans.get() + 1);
        Facts::read(controls)
    }

    /// Before the widgets change, remember a neighbour of each last member that goes. An open
    /// `dialog` turns off the members behind it for a while.
    pub(super) fn hold(&self, controls: &[Control], dialog: bool) {
        let mut shown = self.shown.borrow_mut();
        if shown.is_empty() {
            return;
        }
        let live = controls.iter().filter(|c| c.enabled && !c.hidden);
        let live: HashSet<_> = live.map(|c| node(c.target)).collect();
        for group in shown.iter_mut() {
            let Some(last) = group.last.filter(|last| !live.contains(last)) else {
                continue;
            };
            let next = group.position(last).and_then(|at| {
                let order = recovery_order(&group.group.cells, at).into_iter();
                let mut order = order.map(|i| node(group.group.stops[i]));
                order.find(|at| live.contains(at))
            });
            let mut owners = controls.iter().filter(|c| c.target == group.owner);
            if next.is_some() || !dialog || owners.any(|c| c.modal) {
                group.last = next;
            }
        }
    }

    fn show(&self, facts: Facts, widgets: &HashMap<Target, Native>) {
        let mut shown = self.shown.borrow_mut();
        let old = std::mem::take(&mut *shown);
        if facts.owners.is_empty() {
            return;
        }
        let nodes = mounted(widgets);
        for (owner, keys, rtl) in facts.owners {
            let Some(native) = widgets.get(&owner) else {
                continue;
            };
            let selected = |t| facts.selected.contains(&t);
            let sides = |t| {
                let ((left, right), _) = facts.sides.get(&t).copied().unwrap_or_default();
                (left.into(), right.into())
            };
            let group = read(native, &nodes, selected, |t, _| sides(t));
            let widget = |t: &Target| widgets[t].widget.clone();
            let last = old.iter().find(|g| node(g.owner) == node(owner));
            shown.push(Shown {
                owner,
                keys,
                rtl,
                stops: group.stops.iter().map(widget).collect(),
                hidden: group.hidden.iter().map(widget).collect(),
                group,
                last: last.and_then(|g| g.last),
            });
        }
    }

    fn remember(&self, window: &Window) {
        let Some(focus) = GtkWindowExt::focus(window) else {
            return;
        };
        for group in self.shown.borrow_mut().iter_mut() {
            if let Some(at) = group.stops.iter().position(|w| *w == focus) {
                group.last = Some(node(group.group.stops[at]));
            }
        }
    }

    /// Moves the focus within its group. False leaves the key to the focused control.
    pub(super) fn press(
        &self,
        window: &Window,
        key: gdk::Key,
        mods: gdk::ModifierType,
        allow_radio: bool,
    ) -> bool {
        let Some(name) = keydown::editing_name(key) else {
            return false;
        };
        let Some(step) = crate::focus_group::step(&name) else {
            return false;
        };
        let held = mods & gtk4::accelerator_get_default_mod_mask();
        let control = held == gdk::ModifierType::CONTROL_MASK;
        let Some(focus) = GtkWindowExt::focus(window).filter(|_| control || held.is_empty()) else {
            return false;
        };
        // A move of the focus reads the groups again.
        let next: Option<(Vec<_>, bool)> = self.shown.borrow().iter().find_map(|group| {
            if group.group.radio() && !allow_radio {
                return None;
            }
            let at = group.stops.iter().position(|w| *w == focus)?;
            let order = group
                .group
                .order(at, group.keys, step, control, group.rtl)?;
            Some((
                order.into_iter().map(|i| group.stops[i].clone()).collect(),
                group.group.radio(),
            ))
        });
        let Some((next, radio)) = next else {
            return false;
        };
        let moved = next.iter().find(|w| w.grab_focus());
        if let Some(widget) = moved.filter(|_| radio) {
            widget.downcast_ref::<Button>().unwrap().emit_clicked();
        }
        window.set_focus_visible(true);
        true
    }

    /// The members that Tab passes over.
    pub(super) fn passed(&self, window: &Window) -> Vec<Widget> {
        let focus = GtkWindowExt::focus(window);
        let mut passed = Vec::new();
        for group in self.shown.borrow().iter() {
            let stop = group.stop(focus.as_ref());
            let others = group.stops.iter().enumerate().filter(|(i, _)| *i != stop);
            passed.extend(others.map(|(_, w)| w).chain(&group.hidden).cloned());
        }
        passed
    }

    /// GTK moves the focus past the members that are no Tab stop. They keep `can-focus` otherwise,
    /// for a click and for `focus(id)`. A GtkCheckButton takes the focus without `focusable`.
    ///
    /// GTK moves the focus by the arrows too. One that the group does not use stays on its member.
    fn moves(&self, window: &Window, direction: DirectionType) -> bool {
        let focus = GtkWindowExt::focus(window);
        if !matches!(
            direction,
            DirectionType::TabForward | DirectionType::TabBackward
        ) {
            let shown = self.shown.borrow();
            let mut members = shown.iter().flat_map(|g| g.stops.iter().chain(&g.hidden));
            return focus.is_some_and(|f| members.any(|w| *w == f));
        }
        let mut passed = self.passed(window);
        passed.retain(|w| w.can_focus() && Some(w) != focus.as_ref());
        if passed.is_empty() {
            return false;
        }
        passed.iter().for_each(|w| w.set_can_focus(false));
        window.child_focus(direction);
        passed.iter().for_each(|w| w.set_can_focus(true));
        true
    }
}

/// The groups of a window. The first one attaches the keys.
#[derive(Default)]
pub(super) struct Keys {
    pub groups: Rc<Groups>,
    wired: Option<Wired>,
}

struct Wired {
    window: Window,
    keys: gtk4::EventControllerKey,
    signals: [glib::SignalHandlerId; 2],
}

impl Keys {
    pub(super) fn show(
        &mut self,
        window: &Window,
        facts: Facts,
        widgets: &HashMap<Target, Native>,
    ) {
        if self.wired.is_none() && !facts.owners.is_empty() {
            self.wired = Some(Wired::attach(window, &self.groups));
        }
        self.groups.show(facts, widgets);
    }
}

impl Wired {
    fn attach(window: &Window, groups: &Rc<Groups>) -> Self {
        let keys = gtk4::EventControllerKey::new();
        // A scroller around a grid takes Control+Home and Control+End.
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let arrows = groups.clone();
        keys.connect_key_pressed(move |keys, key, _, mods| {
            let window = keys.widget().and_downcast::<Window>();
            let window = window.filter(|_| !arrows.heard.get());
            match window.is_some_and(|w| arrows.press(&w, key, mods, true)) {
                true => Stop,
                false => Proceed,
            }
        });
        window.add_controller(keys.clone());
        let tabs = groups.clone();
        let tab = window.connect_move_focus(move |window, direction| {
            if tabs.moves(window, direction) {
                window.stop_signal_emission_by_name("move-focus");
            }
        });
        let focused = groups.clone();
        let focus = window.connect_focus_widget_notify(move |window| focused.remember(window));
        Self {
            window: window.clone(),
            keys,
            signals: [tab, focus],
        }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let Some(wired) = self.wired.take() else {
            return;
        };
        wired.window.remove_controller(&wired.keys);
        for signal in wired.signals {
            wired.window.disconnect(signal);
        }
    }
}

#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const EXAMPLE: &str = include_str!("../../tests/desktop/groups.contract");

/// The pointer over the pad changes nothing but `aria-orientation`. A press would also move the
/// focus, for which the window is drawn again.
#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const TURNS: &str = r#"component App:
  state upright = true
  action turn(over: bool):
    upright = !over
  view:
    column:
      box width=200 height=60 hover=turn:
        text "Pad"
      row role="toolbar" aria-label="Tools" aria-orientation=(upright ? "vertical" : "horizontal"):
        button "One"
        button "Two"
"#;

#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const RADIOS: &str = r#"component App:
  state choice = "B"
  state log = "Picked"
  action pick(value: string):
    choice = value
    log = `${log} ${value}`
  view:
    column:
      button "Before"
      row role="radiogroup" aria-label="Size":
        box role="group" aria-selected=true:
          button "A" role="radio" aria-checked=(choice == "A") press=pick("A")
        button "B" role="radio" aria-checked=(choice == "B") press=pick("B")
        button "More"
      row role="group":
        button "C" role="radio" aria-checked=false
        button "D" role="radio" aria-checked=false press=pick("D")
      text log
"#;

/// Each key in turn, and what has the focus after it.
#[cfg(all(test, any(feature = "context-menus", feature = "wayland-desktop")))]
pub(super) const KEYS: &[(&str, &str)] = &[
    ("Tab", "Bold"),
    // Around the ends of the toolbar, past the disabled button, the field and the hidden button.
    ("Right", "Italic"),
    ("Right", "Code"),
    ("Right", "Bold"),
    // The other arrows stay on the control.
    ("Down", "Bold"),
    ("Up", "Bold"),
    ("shift+Down", "Bold"),
    ("Left", "Code"),
    ("Home", "Bold"),
    ("End", "Code"),
    ("Left", "Italic"),
    // The field is a stop of its own, and the toolbar has one more.
    ("Tab", "seed"),
    ("shift+Tab", "Italic"),
    ("Tab", "seed"),
    ("Tab", "Upper"),
    ("Down", "Lower"),
    ("Down", "Upper"),
    ("Up", "Lower"),
    ("Right", "Lower"),
    ("Left", "Lower"),
    // Tab enters a grid at its selected cell.
    ("Tab", "Day 4"),
    ("Right", "Day 6"),
    ("Right", "Day 6"),
    ("Up", "Day 3"),
    ("ctrl+Down", "Day 3"),
    ("Down", "Day 6"),
    ("Home", "Day 4"),
    ("End", "Day 6"),
    ("Left", "Day 4"),
    ("Up", "Day 1"),
    ("Right", "Day 2"),
    // The next row has no control in this column.
    ("Down", "Day 8"),
    ("Up", "Day 2"),
    ("ctrl+End", "Day 9"),
    ("ctrl+Home", "Day 1"),
    // A cell that is a link is a cell.
    ("Tab", "Left page"),
    ("Right", "Right page"),
    ("Right", "Right page"),
    ("Home", "Left page"),
    ("shift+Tab", "Day 4"),
    ("Tab", "Left page"),
    ("Tab", "Medium"),
    ("Left", "Thick"),
    ("Down", "Thin"),
    ("Tab", "Start"),
    ("Right", "Finish"),
    ("Right", "Start"),
    ("Tab", "Inside"),
    ("Left", "Within"),
    ("Tab", "Alpha"),
    ("shift+Tab", "Within"),
    ("Tab", "Alpha"),
    ("Right", "Beta"),
    ("Tab", "Drop"),
    ("shift+Tab", "Beta"),
    ("Tab", "Drop"),
    // It removes Beta, and Tab returns to the button that followed.
    ("space", "Drop"),
    ("shift+Tab", "Gamma"),
    // Tab goes around the window.
    ("Tab", "Drop"),
    ("Tab", "Before"),
    ("shift+Tab", "Drop"),
    ("Tab", "Before"),
];

#[cfg(all(test, feature = "context-menus"))]
mod tests {
    use super::*;
    use layers::tests::{in_window, labelled, Hand};

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn radio_arrows_respect_prevention_and_press_once_on_gtk() {
        let source = RADIOS.replace(
            "  view:\n    column:",
            r#"  action hear(key: string):
    if key == "ArrowLeft":
      preventDefault()
      log = "Stopped"
  view:
    column keydown=hear:"#,
        );
        let name = "groups::tests::radio_arrows_respect_prevention_and_press_once_on_gtk";
        in_window(name, contract::compile(&source).unwrap(), async {
            let hand = Hand::opened("Before").await;
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            hand.key("Tab").await;
            hand.focused("B").await;
            hand.key("Left").await;
            hand.shows("Stopped").await;
            hand.focused("B").await;
            hand.key("Right").await;
            hand.shows("Stopped A").await;
            hand.focused("A").await;
            hand.key("Tab").await;
            hand.focused("More").await;
            hand.key("shift+Tab").await;
            hand.focused("A").await;
            hand.click("1", "C").await;
            hand.focused("C").await;
            hand.key("Right").await;
            hand.shows("Stopped A D").await;
            hand.focused("D").await;
            hand.0.close();
        });
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn keys_move_in_groups_on_gtk() {
        let name = "groups::tests::keys_move_in_groups_on_gtk";
        in_window(name, contract::compile(EXAMPLE).unwrap(), async {
            let hand = Hand::opened("Before").await;
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            for &(key, name) in KEYS {
                hand.key(key).await;
                if key == "space" {
                    while labelled(hand.0.upcast_ref(), "Beta").is_some() {
                        glib::timeout_future(std::time::Duration::from_millis(20)).await;
                    }
                }
                hand.focused(name).await;
            }
            // A click still reaches a button that Tab passes over.
            hand.click("1", "Alpha").await;
            hand.focused("Alpha").await;
            hand.click("1", "Finish").await;
            hand.focused("Finish").await;
            hand.key("Tab").await;
            hand.focused("Alpha").await;
            hand.0.close();
        });
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn an_app_hears_or_supplies_the_keys_of_a_group_on_gtk() {
        let source = r#"component App:
  state heard = ""
  state checked = false
  action hear(key: string):
    heard = `${heard} ${key}`
  action own(key: string):
    heard = `${heard} own-${key}`
  action up(key: string):
    heard = `${heard} up-${key}`
  view:
    column keydown=hear:
      button "Before"
      row role="toolbar" aria-label="Mirrored" direction="rtl":
        button "One"
        input type="checkbox" checked=checked aria-label="Check"
        button "Two"
      row role="toolbar" aria-label="Own" aria-orientation="vertical" keydown=own:
        button "First"
        button "Second"
      row role="toolbar" aria-label="Held":
        box keydown=own:
          button "Third"
        button "Fourth"
      row role="toolbar" aria-label="Released" keyup=up:
        button "Fifth"
        button "Sixth"
      column role="grid" aria-label="Log":
        list virtualized=true height=80 estimated-item-height=24:
          for n in range(300) key=n:
            row role="row" height=24:
              button `Line ${n}` role="gridcell" height=24
      text `Heard${heard}`
"#;
        let name = "groups::tests::an_app_hears_or_supplies_the_keys_of_a_group_on_gtk";
        in_window(name, contract::compile(source).unwrap(), async {
            let hand = Hand::opened("Before").await;
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            hand.key("Tab").await;
            hand.focused("One").await;
            // The action around the toolbar hears a key that moved the focus.
            hand.key("Right").await;
            hand.focused("Two").await;
            hand.shows("Heard Tab ArrowRight").await;
            hand.key("Right").await;
            hand.shows("Heard Tab ArrowRight ArrowRight").await;
            let focus = GtkWindowExt::focus(&hand.0).unwrap();
            assert!(focus.is::<gtk4::CheckButton>(), "{focus:?}");
            hand.key("Left").await;
            hand.focused("Two").await;
            hand.key("Home").await;
            hand.focused("One").await;
            // A group with an action of its own keeps a Tab stop on each button.
            for name in ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"] {
                hand.key("Tab").await;
                hand.focused(name).await;
            }
            hand.key("Tab").await;
            hand.focused("Line 0").await;
            for n in 1..12 {
                // The list adds rows as it scrolls.
                hand.shows(&format!("Line {n}")).await;
                hand.key("Down").await;
                hand.focused(&format!("Line {n}")).await;
            }
            hand.click("1", "First").await;
            hand.focused("First").await;
            hand.key("Home").await;
            let moves = "Tab ArrowRight ArrowRight ArrowLeft Home Tab";
            let own = "own-Tab own-Tab own-Tab Tab Tab up-Tab";
            let down = " ArrowDown".repeat(11);
            hand.shows(&format!("Heard {moves} {own} Tab up-Tab{down} own-Home"))
                .await;
            hand.focused("First").await;
            let toolbar = labelled(hand.0.upcast_ref(), "First").unwrap();
            let toolbar = toolbar.ancestor(gtk4::Button::static_type()).unwrap();
            assert!(upright(&toolbar.parent().unwrap()));
            // A key pressed before the action has heard the last one still moves the focus.
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            hand.run(&["key", "Tab", "Right"]).await;
            hand.focused("Two").await;
            hand.0.close();
        });
    }

    /// Whether assistive technology reads a vertical orientation.
    fn upright(widget: &Widget) -> bool {
        use gtk4::ffi;
        // SAFETY: GTK takes one orientation for this property and returns null when it matches.
        let wrong: Option<glib::GString> = unsafe {
            glib::translate::from_glib_full(ffi::gtk_test_accessible_check_property(
                widget.upcast_ref::<gtk4::Accessible>().as_ptr(),
                ffi::GTK_ACCESSIBLE_PROPERTY_ORIENTATION,
                ffi::GTK_ORIENTATION_VERTICAL,
            ))
        };
        wrong.is_none()
    }

    /// GTK takes Tab around the window and shows the focus once the key is up.
    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn tab_goes_around_a_window_with_a_toolbar_on_gtk() {
        let source = r#"component App:
  view:
    column:
      button "Before"
      row role="toolbar" aria-label="Format":
        button "Bold"
        button "Italic"
"#;
        let name = "groups::tests::tab_goes_around_a_window_with_a_toolbar_on_gtk";
        in_window(name, contract::compile(source).unwrap(), async {
            let hand = Hand::opened("Before").await;
            for (from, key, to) in [
                ("Before", "Tab", "Bold"),
                ("Before", "shift+Tab", "Bold"),
                ("Italic", "Tab", "Before"),
                ("Italic", "shift+Tab", "Before"),
            ] {
                hand.click("1", from).await;
                hand.focused(from).await;
                hand.0.set_focus_visible(false);
                hand.key(key).await;
                hand.focused(to).await;
                hand.eventually(|window| window.gets_focus_visible()).await;
            }
            hand.0.close();
        });
    }

    /// The cells stay in their columns when one row scrolls sideways, which starts at its right end.
    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_right_to_left_grid_moves_by_what_shows_on_gtk() {
        let source = r#"component App:
  view:
    column width=200 direction="rtl":
      scroll role="grid" aria-label="Wide" overflow-x="hidden" overflow-y="auto" height=120 align-items="flex-start":
        row role="row" width=300 height=40:
          for name in ["One", "Two"] key=name:
            button name role="gridcell" width=100 height=30
        scroll role="row" display="flex" flex-direction="row" overflow-x="auto" overflow-y="hidden" width=200 height=40:
          for name in ["Three", "Four", "Five"] key=name:
            button name role="gridcell" width=100 height=30 flex-shrink=0
"#;
        let name = "groups::tests::a_right_to_left_grid_moves_by_what_shows_on_gtk";
        in_window(name, contract::compile(source).unwrap(), async {
            let hand = Hand::opened("One").await;
            // The grid itself has nothing to its left, so its view keeps the left end.
            let view = labelled(hand.0.upcast_ref(), "One").unwrap();
            let view = view.ancestor(gtk4::Viewport::static_type()).unwrap();
            assert_eq!(view.direction(), gtk4::TextDirection::Ltr);
            hand.click("1", "One").await;
            for (key, name) in [
                ("Left", "Two"),
                ("Right", "One"),
                ("Down", "Three"),
                ("Left", "Four"),
                ("Up", "Two"),
            ] {
                hand.key(key).await;
                hand.focused(name).await;
            }
            hand.0.close();
        });
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_toolbar_whose_controls_were_all_off_starts_again_on_gtk() {
        let source = r#"component App:
  state busy = false
  action turn:
    busy = !busy
  view:
    column:
      row role="toolbar" aria-label="Format":
        button "Bold" disabled=busy
        button "Italic" disabled=busy
      button "Turn" press=turn
      text (busy ? "Busy" : "Ready")
"#;
        let name = "groups::tests::a_toolbar_whose_controls_were_all_off_starts_again_on_gtk";
        in_window(name, contract::compile(source).unwrap(), async {
            let hand = Hand::opened("Ready").await;
            hand.click("1", "Italic").await;
            hand.focused("Italic").await;
            hand.key("Tab").await;
            hand.focused("Turn").await;
            hand.key("space").await;
            hand.shows("Busy").await;
            hand.key("space").await;
            hand.shows("Ready").await;
            hand.key("shift+Tab").await;
            hand.focused("Bold").await;
            hand.0.close();
        });
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_toolbar_that_turns_has_the_other_arrows_on_gtk() {
        let name = "groups::tests::a_toolbar_that_turns_has_the_other_arrows_on_gtk";
        in_window(name, contract::compile(TURNS).unwrap(), async {
            let hand = Hand::opened("Pad").await;
            hand.click("1", "One").await;
            hand.focused("One").await;
            let toolbar = |window: &Window| {
                let button = labelled(window.upcast_ref(), "One").unwrap();
                let button = button.ancestor(gtk4::Button::static_type()).unwrap();
                button.parent().unwrap()
            };
            assert!(upright(&toolbar(&hand.0)));
            hand.key("Down").await;
            hand.focused("Two").await;
            let pad = labelled(hand.0.upcast_ref(), "Pad").unwrap();
            hand.over(&pad, 0.5, &[]).await;
            hand.eventually(|window| !upright(&toolbar(window))).await;
            hand.key("Down").await;
            hand.key("Right").await;
            hand.focused("One").await;
            hand.0.close();
        });
    }

    /// A page with a list to reorder has a Tab order of its own.
    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn tab_enters_a_toolbar_beside_a_reorder_list_on_gtk() {
        let source = r#"component App:
  state rows = ["One", "Two"]
  state checked = false
  action move(item: string, before: option<string>):
    rows = rows
  view:
    column:
      button "Before"
      row role="toolbar" aria-label="Format":
        input type="checkbox" checked=checked aria-label="Check"
        button "Bold"
      button "After"
      list id="rows" virtualized=true reorderdrop=move height=100 estimated-item-height=44:
        for name in rows key=name:
          row height=44:
            box reorderFor="rows" width=44 height=44 touch-action="none" aria-label="Move"
            text name
"#;
        let name = "groups::tests::tab_enters_a_toolbar_beside_a_reorder_list_on_gtk";
        let run = |app: api::App, plan| {
            start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
        };
        let hand = async {
            let hand = Hand::opened("Before").await;
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            let checked = |window: &Window| {
                GtkWindowExt::focus(window).is_some_and(|w| w.is::<gtk4::CheckButton>())
            };
            hand.key("Tab").await;
            hand.eventually(checked).await;
            hand.key("Tab").await;
            hand.focused("After").await;
            hand.key("shift+Tab").await;
            hand.eventually(checked).await;
            hand.key("Right").await;
            hand.focused("Bold").await;
            hand.key("shift+Tab").await;
            hand.focused("Before").await;
            hand.key("Tab").await;
            hand.focused("Bold").await;
            hand.0.close();
        };
        layers::tests::in_app(name, contract::compile(source).unwrap(), hand, run);
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_toolbar_behind_a_dialog_keeps_its_tab_stop_on_gtk() {
        let source = r#"component App:
  action ask:
    showModal("card")
  view:
    column:
      button "Before"
      row role="toolbar" aria-label="Format":
        button "Bold"
        button "Italic"
      button "Ask" press=ask
      dialog id="card" aria-label="Card" width=200:
        button "Inside"
"#;
        let name = "groups::tests::a_toolbar_behind_a_dialog_keeps_its_tab_stop_on_gtk";
        in_window(name, contract::compile(source).unwrap(), async {
            let hand = Hand::opened("Before").await;
            hand.click("1", "Before").await;
            hand.focused("Before").await;
            for (key, name) in [
                ("Tab", "Bold"),
                ("Right", "Italic"),
                ("Tab", "Ask"),
                ("space", "Inside"),
                ("Escape", "Ask"),
                ("shift+Tab", "Italic"),
            ] {
                hand.key(key).await;
                hand.focused(name).await;
            }
            hand.0.close();
        });
    }
}
