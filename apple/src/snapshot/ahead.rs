//! A second copy of the host's scene, which the engine's thread brings to the next revision. The host's then
//! takes its place, and the host does not apply that revision itself (LLP 1172.023.008 D11).
use super::Held;
use exact_scene::{Revision, Snapshot};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};

/// The host's side of it.
#[derive(Default)]
pub(super) struct Next {
    /// The next copy, if the engine's thread makes one.
    copy: Option<Arc<Mutex<Spare>>>,
    /// What the scrollers hold that were asked for since the last change.
    extents: RefCell<Vec<Extent>>,
}

/// What a scroller holds, for one that starts `inset` points inside its box.
#[derive(Clone, Copy)]
struct Extent {
    scroll: u32,
    inset: f32,
    size: (f32, f32),
    is_asked: bool,
}

#[derive(Default)]
struct Spare {
    scene: Snapshot,
    /// Which of the host's lists stay as they are with `scene`, while that is a revision that the host does
    /// not have.
    next: Option<(bool, bool)>,
    /// The last of these.
    last: Option<Box<Revision>>,
    /// Those that the host asked for. They hold for `scene`.
    extents: Vec<Extent>,
}

/// The copy, for the engine's thread.
#[derive(Clone)]
pub struct Ahead(Arc<Mutex<Spare>>);

impl Ahead {
    /// Makes one for the host's.
    ///
    /// # Safety
    /// `raw` is null or a live consumer, and nothing changes it during the call.
    pub unsafe fn of(raw: *mut std::ffi::c_void) -> Option<Self> {
        let held = raw.cast::<Held>().as_mut()?;
        let scene = held.scene.clone();
        let spare = Arc::new(Mutex::new(Spare {
            scene,
            ..Spare::default()
        }));
        held.ahead.copy = Some(spare.clone());
        Some(Self(spare))
    }

    /// Brings the copy to `revision`, which the host is given next.
    pub fn prepare(&self, revision: &Revision) {
        let Ok(mut spare) = self.0.lock() else {
            return;
        };
        let spare = &mut *spare;
        // The host took the copy at the last one, and what it left here is one behind.
        let last = spare.last.take().filter(|_| spare.next.is_none());
        let is_level = last.is_none_or(|last| spare.scene.apply(&last).is_ok());
        let next = is_level.then(|| spare.scene.apply_tracking_orders(revision));
        spare.next = next.and_then(Result::ok);
        if spare.next.is_none() {
            // It begins again with a whole scene.
            *spare = Spare::default();
            return;
        }
        for it in &mut spare.extents {
            it.size = super::extent(&spare.scene, it.scroll, it.inset);
            it.is_asked = false;
        }
        spare.last = Some(Box::new(revision.clone()));
    }

    /// Whether the host took the copy at the last revision that this was given.
    #[cfg(test)]
    pub(crate) fn is_taken(&self) -> bool {
        let spare = self.0.lock().unwrap();
        spare.last.is_some() && spare.next.is_none()
    }
}

impl Held {
    /// What a scroller holds, which the engine's thread may have found.
    pub(super) fn asked_extent(&self, scroll: u32, inset: f32) -> (f32, f32) {
        if self.ahead.copy.is_none() {
            return super::extent(&self.scene, scroll, inset);
        }
        let mut extents = self.ahead.extents.borrow_mut();
        let mut known = extents.iter_mut();
        if let Some(it) = known.find(|it| (it.scroll, it.inset) == (scroll, inset)) {
            it.is_asked = true;
            return it.size;
        }
        let size = super::extent(&self.scene, scroll, inset);
        extents.push(Extent {
            scroll,
            inset,
            size,
            is_asked: true,
        });
        size
    }

    /// Takes the scene that the engine's thread has at `revision`.
    pub(super) fn take_ahead(&mut self, revision: &Revision) -> Option<(bool, bool)> {
        let next = self.exchange(revision);
        if next.is_none() {
            self.ahead.extents.get_mut().clear();
        }
        next
    }

    fn exchange(&mut self, revision: &Revision) -> Option<(bool, bool)> {
        let mut spare = self.ahead.copy.as_ref()?.lock().ok()?;
        let spare = &mut *spare;
        if spare.scene.header != revision.header {
            return None;
        }
        let next = spare.next.take()?;
        #[cfg(all(exact_native, exact_popovers))]
        if spare.scene.modal_panels() != self.scene.modal_panels() {
            let panels = self.scene.modal_panels().to_vec();
            spare.scene.set_modal_panels(panels);
        }
        std::mem::swap(&mut self.scene, &mut spare.scene);
        let extents = self.ahead.extents.get_mut();
        extents.retain(|it| it.is_asked);
        std::mem::swap(extents, &mut spare.extents);
        Some(next)
    }
}
