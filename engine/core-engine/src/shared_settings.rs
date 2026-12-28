//! A persisted root state saved by one window reaches the app's other windows
//! (`LLP 1172.009` E7). Each window keeps its own store handle. The shared
//! `ExactApp` orders the saves and tells the other windows which slots to read again.

use crate::app::ExactApp;
use exact_core_plan::{ActionError, RootSettings};
use exact_engine_api::{Cause, Verdict};
use exact_plan::{Plan, SlotsId, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The saves of one app's windows, in the order the store took them.
#[derive(Default)]
pub(crate) struct Saves {
    epoch: AtomicU64,
    /// For each persisted root slot, the epoch and session of its last save.
    last: Mutex<BTreeMap<u32, (u64, u64)>>,
    /// The epoch of each `reset`, and what it left in the slots saved since the one before.
    /// Changes only under the lock of `last`. Threads cannot share a `Value`, so these are bytes.
    resets: Mutex<Vec<(u64, Vec<(SlotsId, Vec<u8>)>)>>,
}

/// One window's handle on the store its app shares.
pub(crate) struct Shared {
    store: Arc<dyn RootSettings>,
    app: Arc<ExactApp>,
    session: u64,
    /// The epoch this window has read the other windows' saves up to.
    seen: AtomicU64,
    /// Slots this window is taking from the store. Their turn saves nothing.
    adopting: Mutex<Vec<SlotsId>>,
    /// This window took a value, and its host has not heard of it yet.
    pub(crate) adopted: AtomicBool,
}

impl Shared {
    /// Note the settings that a turn with a `reset` leaves behind.
    pub(crate) fn note_reset(&self, plan: &Plan) {
        let saves = &self.app.saves;
        let last = saves.last.lock().unwrap();
        let mut resets = saves.resets.lock().unwrap();
        let before = resets.last().map_or(0, |reset| reset.0);
        let changed = last.iter().filter(|(_, (epoch, _))| *epoch > before);
        let left: Vec<_> = changed
            .filter_map(|(&id, _)| {
                let value = self.store.load(plan, SlotsId(id))?;
                Some((SlotsId(id), value.to_bytes()))
            })
            .collect();
        if !left.is_empty() {
            resets.push((saves.epoch.load(Ordering::Relaxed), left));
        }
    }
}

impl RootSettings for Shared {
    fn load(&self, plan: &Plan, id: SlotsId) -> Option<Value> {
        self.store.load(plan, id)
    }

    // Saves run one at a time, so the last one recorded is the value the store holds.
    fn save(&self, plan: &Plan, id: SlotsId, value: &Value) {
        if self.adopting.lock().unwrap().contains(&id) {
            return;
        }
        let saves = &self.app.saves;
        {
            let mut last = saves.last.lock().unwrap();
            self.store.save(plan, id, value);
            let epoch = saves.epoch.load(Ordering::Relaxed) + 1;
            last.insert(id.0, (epoch, self.session));
            saves.epoch.store(epoch, Ordering::Release);
        }
        self.app.wake_siblings(self.session);
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    crate::CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Share the root settings in `store` with the other windows of `app`, before the first
    /// open. This is for a host that registers its windows with `app` and ends their login by
    /// itself: unlike [`Self::attach_app`], it does not join the app's navigation fence.
    pub fn share_settings(&mut self, app: Arc<ExactApp>, store: Arc<dyn RootSettings>) {
        self.admitted.set_root_settings(store);
        self.share_root_settings(app);
    }

    /// Route this window's saves through `app`. The store is installed first, and the
    /// session opens afterwards.
    pub(crate) fn share_root_settings(&mut self, app: Arc<ExactApp>) {
        let store = match self.shared_settings.take() {
            Some(previous) => previous.store.clone(),
            None => match self.admitted.root_settings() {
                Some(store) => store.clone(),
                None => return,
            },
        };
        let shared = Arc::new(Shared {
            store,
            seen: AtomicU64::new(app.saves.epoch.load(Ordering::Acquire)),
            app,
            session: self.view.scene.session(),
            adopting: Mutex::default(),
            adopted: AtomicBool::default(),
        });
        self.admitted.set_root_settings(shared.clone());
        self.shared_settings = Some(shared);
    }

    /// Read again each slot another window saved, and settle the values that
    /// differ in one turn. An absent or invalid stored value and a refused
    /// turn leave this window's value alone. No window removes a setting, so
    /// an absent value is a save the store did not keep.
    ///
    /// The store can already hold the token of the next person. Set over the last one's, it
    /// would leave every `when token != ""` open, with the last person's answers on screen. So
    /// what a `reset` left behind settles first, in a turn of its own.
    pub(crate) fn adopt_saved_settings(&mut self) {
        let Some(shared) = &self.shared_settings else {
            return;
        };
        let (saves, seen) = (&shared.app.saves, shared.seen.load(Ordering::Relaxed));
        if saves.epoch.load(Ordering::Acquire) == seen {
            return;
        }
        let plan = &self.plan;
        let turns = {
            let last = saves.last.lock().unwrap();
            // A refused turn is not tried again: the same values would be
            // refused before every input. The slot's next save offers it again.
            shared
                .seen
                .store(saves.epoch.load(Ordering::Relaxed), Ordering::Relaxed);
            let others = last
                .iter()
                .filter(|(_, &(epoch, by))| epoch > seen && by != shared.session);
            let now: Vec<(SlotsId, Value)> = others
                .filter_map(|(&id, _)| Some((SlotsId(id), shared.store.load(plan, SlotsId(id))?)))
                .filter(|(id, value)| value.conforms(plan, plan.slot(*id).ty))
                .collect();
            let resets = saves.resets.lock().unwrap();
            // None is this window's own: each of its turns first reads the saves before it.
            let missed = resets.iter().filter(|(epoch, _)| *epoch > seen);
            let mut turns: Vec<Vec<_>> = missed
                .map(|(_, left)| {
                    let values = left
                        .iter()
                        .filter_map(|(id, bytes)| Some((*id, Value::from_bytes(bytes).ok()?)));
                    // Only what has changed again since needs a turn of its own.
                    values
                        .filter(|(id, value)| now.iter().any(|(slot, v)| slot == id && v != value))
                        .collect()
                })
                .collect();
            turns.push(now);
            turns
        };
        // A session that has not opened reads the store when it boots.
        if self.session.is_none() {
            return;
        }
        let shared = shared.clone();
        for mut writes in turns {
            let session = self.session.as_mut().expect("open session");
            let locale = self.plan.locale;
            // A chosen language holds when the system's changes, even if both name one table.
            writes.retain(|(id, value)| session.slot(*id) != Some(value) || locale == Some(*id));
            if writes.is_empty() {
                continue;
            }
            *shared.adopting.lock().unwrap() = writes.iter().map(|(id, _)| *id).collect();
            #[cfg(any(exact_native, exact_engine_development))]
            self.start_password_turn();
            let session = self.session.as_mut().expect("open session");
            let settled = session.write_slots(writes, Vec::new());
            // A guard can refuse a tab for want of the value, and resets this window. The others
            // know: the value came from one of them, and the next person can be in there by now.
            session.take_did_reset();
            shared.adopting.lock().unwrap().clear();
            if self.record_root_state(settled) == Verdict::Accepted {
                shared.adopted.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Settle the `writes` that differ in one turn. A refused turn leaves every slot alone.
    pub fn settle_root_state(&mut self, mut writes: Vec<(SlotsId, Value)>) -> Verdict {
        let Some(session) = self.session.as_ref() else {
            return Verdict::Dropped;
        };
        writes.retain(|(id, value)| session.slot(*id) != Some(value));
        if writes.is_empty() {
            return Verdict::Idle;
        }
        #[cfg(any(exact_native, exact_engine_development))]
        self.start_password_turn();
        let now = self.read_live_now();
        let session = self.session.as_mut().expect("open session");
        // A timer that this turn starts counts from the live time.
        if let Some(now) = now {
            crate::clock_arm::advance_to(session, now);
        }
        let settled = session.write_slots(writes, Vec::new());
        self.record_root_state(settled)
    }

    fn record_root_state(&mut self, settled: Result<Vec<SlotsId>, ActionError>) -> Verdict {
        let cause = Cause::Open(self.url.clone());
        match settled {
            Ok(changed) => {
                #[cfg(any(exact_native, exact_engine_development))]
                self.sample_passwords();
                let windows = self.project_changes(&changed, false);
                let session = self.session.as_ref().expect("committed session");
                let recorded = changed
                    .into_iter()
                    .filter_map(|id| Some(crate::journal::write(&self.plan, id, session.slot(id)?)))
                    .collect();
                self.record(cause, Verdict::Accepted, recorded);
                self.apply_changes(windows);
                Verdict::Accepted
            }
            Err(error) => {
                let index = self.log.next_index();
                let (reason, verdict) = crate::refusal::Reason::delivery(None, error);
                self.log.refused.push((index, reason));
                self.record(cause, verdict, Vec::new());
                verdict
            }
        }
    }
}
