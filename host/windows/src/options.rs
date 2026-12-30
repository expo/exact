//! The window runs a nested message loop while a menu or file dialog is open.
use crate::tree::Id;

pub(crate) enum Request<F, M> {
    Files(F),
    Select(u64, Id, M),
}

#[derive(Default)]
pub(crate) enum Pending<F, M> {
    #[default]
    Idle,
    Queued(Request<F, M>),
    Files,
    Menu(Id),
}

impl<F, M> Pending<F, M> {
    pub fn post(&mut self, request: Request<F, M>) -> bool {
        // A newer press can replace a queued menu, but cannot displace a file choice.
        if !matches!(self, Self::Idle | Self::Queued(Request::Select(..))) {
            return false;
        }
        *self = Self::Queued(request);
        true
    }

    pub fn begin(&mut self, version: u64) -> Option<Request<F, M>> {
        let request = match std::mem::take(self) {
            Self::Queued(request) => request,
            other => {
                *self = other;
                return None;
            }
        };
        // Only the menu has to line up with a box in the frame.
        *self = match &request {
            Request::Files(_) => Self::Files,
            Request::Select(at, id, _) if *at == version => Self::Menu(*id),
            _ => return None,
        };
        Some(request)
    }

    pub fn lists(&self, id: Id) -> bool {
        matches!(self, Self::Menu(open) if *open == id)
    }
}

#[cfg(test)]
const SELECT: Id = Id {
    session: 1,
    node: 2,
    generation: 3,
    opening: 0,
};

#[test]
fn a_repaint_invalidates_only_the_menu_anchor() {
    let mut pending = Pending::default();
    assert!(pending.post(Request::Select(3, SELECT, ())));
    assert!(pending.begin(4).is_none());
    assert!(pending.post(Request::Select(4, SELECT, ())));
    assert!(pending.post(Request::Files(())));
    assert!(!pending.post(Request::Select(5, SELECT, ())));
    assert!(matches!(pending.begin(5), Some(Request::Files(_))));
}

#[test]
fn an_open_dialog_excludes_a_menu_until_it_returns() {
    let mut pending = Pending::default();
    assert!(pending.post(Request::Files(())));
    assert!(pending.begin(4).is_some());
    assert!(!pending.post(Request::Select(4, SELECT, ())));
    assert!(!pending.lists(SELECT));
    pending = Pending::Idle;
    assert!(pending.post(Request::Select(4, SELECT, ())));
    assert!(pending.begin(4).is_some());
    assert!(pending.lists(SELECT));
    assert!(!pending.post(Request::Files(())));
}
