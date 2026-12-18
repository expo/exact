use super::*;
use core_foundation_sys::string::CFStringRef;

// Links.swift supplies these only in packaged AppKit products with persisted slots.
unsafe extern "C" {
    fn exact_mac_probe_settings() -> bool;
    fn exact_mac_probe_load(key: CFStringRef, bytes: *mut u8, limit: usize) -> usize;
    fn exact_mac_probe_save(key: CFStringRef, bytes: *const u8, len: usize, limit: usize);
}

pub(super) struct Probe(pub(super) Preferences);

impl Probe {
    pub(super) fn selected() -> bool {
        // SAFETY: No inputs. The host validates the directory before creating any session.
        unsafe { exact_mac_probe_settings() }
    }
}

impl RootSettings for Probe {
    fn load(&self, plan: &Plan, id: SlotsId) -> Option<Value> {
        let key = self.0.key(plan, id)?;
        let mut bytes = vec![0; PERSIST_LIMIT];
        // SAFETY: The host borrows the key and fills at most bytes.len() bytes.
        let len = unsafe {
            exact_mac_probe_load(key.as_concrete_TypeRef(), bytes.as_mut_ptr(), bytes.len())
        };
        decode(plan, plan.slot(id).ty, bytes.get(..len)?)
    }

    fn save(&self, plan: &Plan, id: SlotsId, value: &Value) {
        let Some(key) = self.0.key(plan, id) else {
            return;
        };
        let mut text = String::new();
        encode(value, &mut text);
        // SAFETY: The host borrows both inputs only until the atomic write returns.
        unsafe {
            exact_mac_probe_save(
                key.as_concrete_TypeRef(),
                text.as_ptr(),
                text.len(),
                PERSIST_LIMIT,
            )
        }
    }
}
