//! The reminders that a test session posted and has not shown. Their package reads each call.
use super::*;
use crate::test_faults::Table;
use contract::test_permission::{posting, Posting};

pub(super) struct Reminder {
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
        let posted = (self.pending_failures.is_some() && work.method == CALL)
            .then(|| posting(engine.plan(), &work.url, &work.body))
            .flatten();
        let now = engine.now_ms();
        let epoch = engine.wall_time().0;
        match posted {
            Some(Posting::Cancelled(id)) => self.reminders.retain(|r| r.id != id),
            Some(Posting::Reminder { id, event, at }) => {
                self.reminders.retain(|r| r.id != id);
                let due_ms = at.map_or(now, |at| (at - epoch).max(now));
                self.reminders.push(Reminder { id, event, due_ms });
            }
            None => {}
        }
    }

    pub(super) fn next_reminder(&self) -> Option<f64> {
        self.reminders.iter().map(|r| r.due_ms).reduce(f64::min)
    }

    /// Show the first reminder that is due. A hidden page does not hear that it appeared.
    pub(super) fn show_reminder(&mut self, table: &mut Table) -> bool {
        let engine = self.engine.read_engine();
        let (now, hidden) = (engine.now_ms(), engine.page_hidden());
        let due = self.next_reminder().filter(|due| *due <= now);
        let Some(due) = due.filter(|_| self.deferred.is_none()) else {
            return false;
        };
        let first = self.reminders.iter().position(|r| r.due_ms == due);
        let shown = self.reminders.remove(first.expect("the earliest reminder"));
        if hidden {
            return true;
        }
        let event = "notificationshow".into();
        let payload = shown.event;
        let mut verdict = self.engine.post(Event::Module { event, payload });
        if verdict == Verdict::Queued {
            verdict = self.engine.run();
        }
        self.absorb(None);
        // The turn of a refused action reports it.
        if !matches!(verdict, Verdict::Accepted | Verdict::CommitRefused) {
            let id = shown.id;
            table.error(format!(
                "The app did not take the reminder {id:?} ({verdict:?})."
            ));
        }
        true
    }
}
