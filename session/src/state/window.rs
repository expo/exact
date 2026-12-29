//! The `restore` states of an authored test. A reload keeps them as a returning window does.
use super::State;
use crate::{
    api::{Code, Refused},
    Carries,
};
use exact_engine_api::Reply;
use exact_plan::{Plan, Value};
use exact_session_host::Ticket;

impl<E: Carries + crate::Resolved + crate::Provenance> State<E> {
    pub(super) fn open_window(&mut self) -> Result<(), Refused> {
        let Some(window) = &self.test_window else {
            return Ok(());
        };
        window
            .open(&mut self.engine)
            .map_err(|why| Refused::new(Code::Malformed, why))
    }

    pub(super) fn save_window(&self) {
        if let Some(window) = &self.test_window {
            window.save_window(self.engine.read_engine());
        }
    }

    /// Who is signed in, as an Android window hears it: the subject in the answer to
    /// `exactAccount`. An app that reads only `state` has one subject, that of a test's sign-in.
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
        let answer = answer.as_ref().ok();
        let answer = answer.and_then(|bytes| Value::from_bytes(bytes).ok());
        let plan = self.engine.read_engine().plan();
        let read = |name| field(plan, name, answer.as_ref()?);
        let subject = read("subject").or_else(|| {
            let signed_in = read("state") == Some("signed-in");
            signed_in.then_some(crate::test_faults::SUBJECT)
        });
        let subject = subject.unwrap_or_default().to_owned();
        self.engine.name_window_account(&subject);
    }
}

/// The text in the field `name` of the answer to `exactAccount`, if the app declares it.
fn field<'a>(plan: &Plan, name: &str, answer: &'a Value) -> Option<&'a str> {
    let mut sources = plan.sources.iter();
    let source = sources.find(|row| plan.str(row.name) == "exactAccount")?;
    let Value::Record(values) = answer else {
        return None;
    };
    values.get(plan.field_index(source.ty, name)?)?.as_str()
}
