//! The `restore` states of an authored test. A reload keeps them as a returning window does.
use super::State;
use crate::Carries;
use exact_engine_api::Reply;
use exact_plan::{Plan, Value};
use exact_session_host::Ticket;

impl<E: Carries + crate::Resolved + crate::Provenance> State<E> {
    pub(super) fn open_window(&mut self) -> Result<(), Refused> {
        match self.test_window.as_ref().zip(self.engine.windowed()) {
            Some((window, engine)) => window
                .open(engine)
                .map_err(|why| Refused::new(Code::Malformed, why)),
            None => Ok(()),
        }
    }

    pub(super) fn save_window(&mut self) {
        if let Some((window, engine)) = self.test_window.as_ref().zip(self.engine.windowed()) {
            window.save_window(engine);
        }
    }

    /// Who is signed in, from the answer to `exactAccount`, as an Android window hears it.
    pub(super) fn name_window_account(&mut self, ticket: Ticket, reply: &Reply) {
        let Reply::Called(answer) = reply else {
            return;
        };
        if self.test_work.is_none()
            || !self.test_live(ticket)
            || self.books.held[&ticket].1.url != "exactAccount"
        {
            return;
        }
        if let Some(engine) = self.engine.windowed() {
            let answer = answer.as_ref().ok();
            let answer = answer.and_then(|bytes| Value::from_bytes(bytes).ok());
            let account = answer.and_then(|answer| account(engine.plan(), &answer));
            engine.set_window_account(&account.unwrap_or_default());
        }
    }
}

/// The subject of the answer to `exactAccount`, which is empty when nobody is signed in.
fn account(plan: &Plan, answer: &Value) -> Option<String> {
    let mut sources = plan.sources.iter();
    let source = sources.find(|row| plan.str(row.name) == "exactAccount")?;
    let mut fields = plan.type_(source.ty).fields.iter();
    let subject = fields.position(|id| plan.str(plan.field(id).name) == "subject")?;
    let Value::Record(values) = answer else {
        return None;
    };
    Some(values[subject].as_str()?.to_owned())
}
