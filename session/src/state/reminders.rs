//! A test session’s waiting reminders and the removals that reopening can undo.
use super::*;
use crate::test_faults::Table;
use contract::test_permission::{posting, Posting};

#[derive(Default)]
pub(super) struct Queue {
    waiting: Vec<Reminder>,
    // Hidden shows have no event in the journal. Keep the removal turn and
    // position so reopening also restores the order of equal deadlines.
    removed: Vec<(usize, usize, Reminder)>,
}

impl Queue {
    fn remove(&mut self, index: usize, turn: usize) -> &Reminder {
        self.removed.push((turn, index, self.waiting.remove(index)));
        &self.removed.last().unwrap().2
    }

    pub(super) fn reopen(&mut self, turn: usize) {
        while self.removed.last().is_some_and(|(at, ..)| *at > turn) {
            let (_, index, reminder) = self.removed.pop().unwrap();
            self.waiting.insert(index, reminder);
        }
        self.waiting.retain(|r| r.posted <= turn);
    }
}

struct Reminder {
    posted: usize,
    id: String,
    event: String,
    due_ms: f64,
}

impl<E: Carries + crate::Resolved + crate::Provenance> State<E> {
    /// Take what the call `ticket` did once its answer has landed. A reminder replaces the one
    /// with its id.
    pub(super) fn post_reminder(&mut self, ticket: Ticket) {
        let engine = self.engine.read_engine();
        let work = &self.books.held[&ticket].1;
        let Some(posting) = (self.pending_failures.is_some() && work.method == CALL)
            .then(|| posting(engine.plan(), &work.url, &work.body))
            .flatten()
        else {
            return;
        };
        let posted = self.journal.len();
        let queue = self.reminders.get_or_insert_with(Default::default);
        let (Posting::Cancelled(id) | Posting::Reminder { id, .. }) = &posting;
        if let Some(index) = queue.waiting.iter().position(|r| &r.id == id) {
            queue.remove(index, posted);
        }
        if let Posting::Reminder { id, event, at } = posting {
            let now = engine.now_ms();
            let epoch = engine.wall_time().0;
            let due_ms = at.map_or(now, |at| (at - epoch).max(now));
            queue.waiting.push(Reminder {
                id,
                event,
                due_ms,
                posted,
            });
        }
    }

    pub(super) fn next_reminder(&self) -> Option<f64> {
        self.reminders
            .as_ref()?
            .waiting
            .iter()
            .map(|r| r.due_ms)
            .reduce(f64::min)
    }

    /// Show the first reminder that is due. A hidden page does not hear that it appeared.
    pub(super) fn show_reminder(&mut self, table: &mut Table) -> bool {
        let engine = self.engine.read_engine();
        let (now, hidden) = (engine.now_ms(), engine.page_hidden());
        let due = self.next_reminder().filter(|due| *due <= now);
        let Some(due) = due.filter(|_| self.deferred.is_none()) else {
            return false;
        };
        let queue = self.reminders.as_mut().unwrap();
        let first = queue.waiting.iter().position(|r| r.due_ms == due).unwrap();
        if hidden {
            queue.remove(first, self.journal.len());
            return true;
        }
        let event = "notificationshow".into();
        let payload = queue.waiting[first].event.clone();
        let mut verdict = self.engine.post(Event::Module { event, payload });
        if verdict == Verdict::Queued {
            verdict = self.engine.run();
        }
        self.absorb(None);
        let queue = self.reminders.as_mut().unwrap();
        let shown = queue.remove(first, self.journal.len());
        // The turn of a refused action reports it.
        if !matches!(verdict, Verdict::Accepted | Verdict::CommitRefused) {
            let id = &shown.id;
            table.error(format!(
                "The app did not take the reminder {id:?} ({verdict:?})."
            ));
        }
        true
    }
}
