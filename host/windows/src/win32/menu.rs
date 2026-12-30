use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) struct Popup(pub(super) HMENU);

impl Popup {
    pub(super) fn new() -> Option<Self> {
        let raw = unsafe { CreatePopupMenu() };
        (!raw.is_null()).then_some(Self(raw))
    }

    pub(super) fn add(&self, id: usize, name: &str, flags: MENU_ITEM_FLAGS) -> Option<()> {
        append(self.0, id, &name.replace('&', "&&"), flags)
    }

    /// Add the rows of a menu that the page wrote. The command of a row is its place, from 1.
    #[cfg(feature = "tray")]
    pub(super) fn fill(&self, rows: &[Option<display::host::status::Row>]) -> Option<()> {
        for (at, row) in rows.iter().enumerate() {
            match row {
                None => self.add(0, "", MF_SEPARATOR)?,
                Some(row) => {
                    let gray = if row.enabled { 0 } else { MF_GRAYED };
                    let check = if row.checked { MF_CHECKED } else { 0 };
                    self.add(at + 1, &row.name, gray | check)?;
                }
            }
        }
        Some(())
    }

    #[cfg(feature = "shortcut-menu")]
    pub(super) fn build(actions: &[(String, bool)]) -> Option<Self> {
        let menu = Self::new()?;
        for (index, (name, enabled)) in actions.iter().enumerate() {
            menu.add(index + 1, name, if *enabled { 0 } else { MF_GRAYED })?;
        }
        Some(menu)
    }
}

/// Add a row whose text can mark an access key with `&`.
pub(super) fn append(menu: HMENU, id: usize, text: &str, flags: MENU_ITEM_FLAGS) -> Option<()> {
    let text: Vec<_> = text.encode_utf16().chain([0]).collect();
    (unsafe { AppendMenuW(menu, flags, id, text.as_ptr()) } != 0).then_some(())
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}
