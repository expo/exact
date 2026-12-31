//! The widgets of a window by target, and the drawing area of one of them.
use super::*;

pub(super) fn drawing_area(widget: &Widget) -> DrawingArea {
    #[cfg(feature = "canvas-trial")]
    if let Some(overlay) = widget.downcast_ref::<gtk4::Overlay>() {
        return overlay.child().and_downcast().unwrap();
    }
    if let Some(button) = widget.downcast_ref::<Button>() {
        button
            .child()
            .and_downcast::<DrawingArea>()
            .unwrap_or_else(|| {
                let child = DrawingArea::new();
                child.set_accessible_role(gtk4::AccessibleRole::Presentation);
                button.set_child(Some(&child));
                child
            })
    } else {
        widget.clone().downcast::<DrawingArea>().unwrap()
    }
}

pub(super) type Widgets = HashMap<Target, Native>;

pub(super) fn refill(map: &mut Widgets, spare: Option<Widgets>, count: usize) -> Widgets {
    let n = map.len().min(count);
    let next = spare.filter(|s| (n..=n * 2).contains(&s.capacity()));
    std::mem::replace(map, next.unwrap_or_else(|| Widgets::with_capacity(n)))
}

pub(super) fn recycle(mut old: Widgets, live: usize) -> Option<Widgets> {
    let retired = !old.is_empty();
    old.clear();
    (retired && old.capacity() <= live * 2).then_some(old)
}

impl WindowState {
    pub(super) fn container(&self, parent: Option<Target>, modal: bool, _sidebar: bool) -> &Fixed {
        match parent {
            #[cfg(feature = "commands")]
            Some(t) if let Some(pane) = self.workspace.as_ref().and_then(|w| w.pane(t)) => pane,
            Some(t) => self.widgets[&t].container(),
            None if modal => self.card.popup(),
            #[cfg(feature = "custom-sidebar")]
            None if _sidebar => &self.sidebar.as_ref().unwrap().fixed,
            None => &self.fixed,
        }
    }

    pub(super) fn roots(&self, dialog: bool) -> places::Roots {
        #[cfg(feature = "custom-sidebar")]
        let sidebar = self.sidebar.as_ref().map(|sidebar| sidebar.fixed.clone());
        #[cfg(not(feature = "custom-sidebar"))]
        let sidebar = None;
        let card = dialog.then(|| self.card.popup().clone());
        [Some(self.fixed.clone()), card, sidebar]
    }

    /// Hand over the boxes that play an exit: the outermost ones gone from a page still shown.
    pub(super) fn leave(&self, old: &mut Widgets, visits: [u64; 2], folded: &HashMap<u32, u32>) {
        let Some(motion) = &self.motion else { return };
        let gone = |t: &Target| {
            visits.contains(&t.visit)
                && !folded.contains_key(&t.node)
                && !self.widgets.contains_key(t)
        };
        // A list also drops the rows that scroll away.
        let seen = |w: &Widget| {
            let port = w.ancestor(gtk4::ScrolledWindow::static_type());
            port.is_none_or(|port| {
                let (wide, high) = (port.width() as f32, port.height() as f32);
                let view = gtk4::graphene::Rect::new(0., 0., wide, high);
                let bounds = w.compute_bounds(&port);
                bounds.is_some_and(|b| b.intersection(&view).is_some())
            })
        };
        // A list has an item of its own around each row, and it goes with the row.
        let item = |row: &Widget| {
            let item = row.parent().filter(|w| {
                w.accessible_role() == gtk4::AccessibleRole::ListItem
                    && w.first_child() == w.last_child()
            })?;
            old.values().any(|n| n.widget == item).then_some(item)
        };
        let mut roots: Vec<_> = old
            .iter()
            .filter(|(t, n)| {
                gone(t) && motion.exits(**t) && n.widget.is_mapped() && seen(&n.widget)
            })
            .map(|(t, n)| (*t, item(&n.widget).unwrap_or(n.widget.clone())))
            .collect();
        roots.retain(|(_, root)| {
            root.parent().is_some_and(|w| w.is::<Fixed>())
                && !old.values().any(|n| root.is_ancestor(&n.widget))
        });
        for (target, root) in roots {
            let inside = |w: &Widget| *w == root || w.is_ancestor(&root);
            let focus = || gtk4::prelude::GtkWindowExt::focus(&self.window).filter(inside);
            if let Some((w, parent)) = focus().zip(root.parent().and_downcast()) {
                scroll::retire_press(&w, &parent);
            }
            if focus().is_some() {
                gtk4::prelude::GtkWindowExt::set_focus(&self.window, None::<&Widget>);
            }
            let parts = old.extract_if(|_, n| inside(&n.widget)).map(|(_, n)| n);
            let parts: Vec<_> = parts.collect();
            for part in &parts {
                self.editors.forget(&part.widget);
            }
            motion.leave(target, root, parts);
        }
    }
}
