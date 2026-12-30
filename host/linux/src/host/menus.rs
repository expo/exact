//! Open menus and hints, and how a menu or a dialog closes.
use super::*;

/// A menu that a button of the page opened, for a window that shows it in a menu of the system.
#[cfg(feature = "status-item")]
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    /// Each opening has another number.
    pub serial: u64,
    pub binding: exact_core_engine::terminal_menus::Binding,
    /// `None` is a line between two rows.
    pub rows: Vec<Option<status::Row>>,
}

impl<
        C: Calls,
        H: Http,
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    > Host<C, H, DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn menu_binding(
        &self,
        node: u32,
    ) -> Option<exact_core_engine::terminal_menus::Binding> {
        self.companion
            .menu_binding(&self.snapshot, node, &self.menus.stack, |n| {
                self.navigation.covered(&self.snapshot, n)
            })
    }

    /// Whether a menu of the system shows what a button opens, so that no frame paints it.
    pub(super) fn leaves_menus(&self) -> bool {
        cfg!(feature = "status-item") && self.engine.windows_forms()
    }

    /// The box beside which the open menu asks to stand.
    #[cfg(feature = "status-item")]
    pub fn menu_anchor(&self) -> Option<u32> {
        self.companion.anchor(self.menus.stack.last()?.root.node)
    }

    /// Whether the menu of this button is open. `None` for an element that opens no menu.
    #[cfg(feature = "status-item")]
    pub fn unfolds(&self, node: u32) -> Option<bool> {
        let popover = self.companion.node(node)?.popover.as_ref()?;
        let opens = popover.target.is_some() && !popover.hide && self.leaves_menus();
        opens.then(|| self.menus.stack.iter().any(|b| b.opener.node == node))
    }

    /// Close the menu of this button, if it is open.
    #[cfg(feature = "status-item")]
    pub fn fold(&mut self, node: u32) {
        let mut open = self.menus.stack.iter();
        if let Some(depth) = open.position(|b| b.opener.node == node) {
            self.dismiss_menu(depth);
        }
    }

    /// The menu for the system to show now.
    #[cfg(feature = "status-item")]
    pub fn opened_menu(&self) -> Option<Opened> {
        let binding = self.menus.stack.last().filter(|_| self.leaves_menus())?;
        let page = status::Page {
            snapshot: &self.snapshot,
            companion: &self.companion,
        };
        let mut rows = Vec::new();
        page.rows(binding.root.node, &mut rows);
        Some(Opened {
            serial: self.menus.serial,
            binding: binding.clone(),
            rows,
        })
    }

    /// The system closed the menu with this number. Press the row that the person picked, by its
    /// node and generation, unless it changed after the system showed it.
    #[cfg(feature = "status-item")]
    pub fn close_menu(&mut self, serial: u64, picked: Option<(u32, u32)>) -> Result<(), String> {
        let Some(menu) = self.opened_menu().filter(|menu| menu.serial == serial) else {
            return Ok(());
        };
        let live = |&(node, generation): &(u32, u32)| {
            let mut rows = menu.rows.iter().flatten();
            rows.any(|row| row.takes(node, generation))
        };
        if let Some((node, _)) = picked.filter(live) {
            self.press(node)?;
        }
        // The action or the row can have closed it.
        if self.menus.serial == serial {
            self.dismiss_menu(0);
        }
        Ok(())
    }

    /// The hint of `opener`, while both can be shown.
    #[cfg(any(feature = "desktop", feature = "hints"))]
    pub fn hint(&self, opener: u32) -> Option<exact_core_engine::terminal_menus::Binding> {
        self.companion.hint_binding(&self.snapshot, opener, |n| {
            self.navigation.covered(&self.snapshot, n)
        })
    }

    /// Show the hint of `opener`, or none. The presenter owns the delay.
    #[cfg(feature = "desktop")]
    pub(crate) fn show_hint(&mut self, opener: Option<u32>) {
        let hint = opener.and_then(|node| self.hint(node)).map(Box::new);
        if self.menus.hint != hint {
            self.menus.hint = hint;
            self.project_panes();
            self.stale = true;
        }
    }

    pub(super) fn menu_back(&mut self, repeat: bool) -> bool {
        let depth = self.menus.stack.len();
        if depth > 0 && !repeat {
            self.dismiss_menu(depth - 1);
        }
        depth > 0
    }

    pub(crate) fn dismiss_menu(&mut self, depth: usize) {
        self.menus.dismiss(depth);
        self.project_panes();
        self.stale = true;
    }

    pub(super) fn close_dialog(&mut self, id: &str, request: bool) -> Result<(), String> {
        let Some(node) = self.companion.dialog(id) else {
            return Ok(());
        };
        if !self.companion.open_modals.iter().any(|s| s == id) {
            return Ok(());
        }
        if request {
            #[cfg(feature = "dialogs")]
            let opening = self.dialog_opening(id);
            self.prevented = false;
            self.engine.terminal_dialog_event(node, true)?;
            self.settle()?;
            if self.prevented {
                return Ok(());
            }
            // The cancel handler can replace the opening before dismissal.
            #[cfg(feature = "dialogs")]
            if self.dialog_opening(id) != opening {
                return Ok(());
            }
        }
        if self.engine.close_terminal_modal_silently(id) {
            // The close handler can reopen the same dialog before the next frame.
            #[cfg(feature = "dialogs")]
            self.note_closed(id);
            self.engine.terminal_dialog_event(node, false)?;
            self.settle()?;
        }
        Ok(())
    }
}
