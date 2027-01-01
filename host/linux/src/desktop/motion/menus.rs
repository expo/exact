//! The open menus, which the window lifts out of the boxes that can hide them.
use super::*;

/// An open menu. The window lifts it out of the boxes around it, which can still hide it.
pub(in crate::desktop) struct Lifted {
    root: Target,
    /// Each of these boxes, and whether its style shows it.
    around: Vec<(u64, Option<bool>)>,
}

impl Lifted {
    pub(in crate::desktop) fn read(surface: &backend::Surface<'_>, visit: u64) -> Vec<Self> {
        let (scene, companion) = (surface.view.snapshot, surface.view.companion);
        let menus = surface.view.menus.into_iter();
        let open = menus.flat_map(|m| m.stack.iter().chain(m.hint.as_deref()));
        open.filter_map(|b| {
            let around = companion.hiders(scene, b.root.node).filter_map(|id| {
                let style = companion.node(id)?.motion.as_ref()?;
                let generation = scene.item(id)?.node.generation;
                Some((numbered(generation, id), style.visible))
            });
            let around: Vec<_> = around.collect();
            let root = Target {
                visit,
                node: b.root.node,
                generation: b.root.generation,
            };
            (!around.is_empty()).then_some(Self { root, around })
        })
        .collect()
    }
}

/// The widget of a menu that its `visibility` or a box around it can hide.
pub(super) struct Veiled {
    key: u64,
    widget: Widget,
    /// The GTK popover around a hint, which draws a surface of its own.
    surface: Option<Widget>,
    around: Vec<(u64, Option<bool>)>,
    /// The app keeps it from a screen reader, also while it is visible.
    unread: bool,
}

impl Veiled {
    /// A frame gives the widget its state again, so what is hidden hides again after each.
    fn hide(&self, hidden: bool) {
        // A menu that its keyframes hid while it was hidden here gets no focus back from them.
        if hidden || !self.widget.is_child_visible() || !self.widget.can_focus() {
            self.widget.set_child_visible(!hidden);
            self.widget.set_can_focus(!hidden);
            let state = gtk4::accessible::State::Hidden(hidden || self.unread);
            native::spoken(&self.widget).update_state(&[state]);
        }
        self.surface(hidden);
    }

    fn surface(&self, hidden: bool) {
        if let Some(surface) = &self.surface {
            surface.set_opacity(if hidden { 0. } else { 1. });
            surface.update_state(&[gtk4::accessible::State::Hidden(hidden)]);
        }
    }
}

impl State {
    /// Hide each menu that a box around it hides now. The style answers for a box without a record.
    pub(super) fn veil_menus(&self) {
        for menu in &self.menus {
            // `veil` has hidden or emptied a menu that nests.
            if (self.boxes.get(&menu.key)).is_some_and(|m| m.nest.is_some()) {
                menu.surface(!menu.widget.is_child_visible());
                continue;
            }
            // A nested box already carries the visibility it inherits, even when hollow.
            let visible = menu.around.iter().find_map(|(key, style)| {
                let Some(moved) = self.boxes.get(key) else {
                    return *style;
                };
                (moved.nest.is_some() || style.is_some() || !moved.visible())
                    .then(|| moved.visible())
            });
            menu.hide(visible == Some(false));
        }
    }

    pub(super) fn lift(&mut self, menus: Vec<Lifted>, widgets: &HashMap<Target, Native>) {
        let menus = menus.into_iter().filter_map(|menu| {
            let native = widgets.get(&menu.root)?;
            Some(Veiled {
                key: key(menu.root),
                widget: native.widget.clone(),
                surface: native.widget.ancestor(gtk4::Popover::static_type()),
                around: menu.around,
                unread: native.unread(),
            })
        });
        let last = std::mem::replace(&mut self.menus, menus.collect());
        for old in last {
            if self.menus.iter().all(|menu| menu.widget != old.widget) {
                old.hide(false);
            }
        }
    }
}
