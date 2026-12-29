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

    /// Who is signed in, as an Android window hears it: the subject in the answer to
    /// `exactAccount`, and nobody after an `exactSignOut` that succeeded, which a host follows
    /// with a new answer to `exactAccount`.
    pub(super) fn name_window_account(&mut self, ticket: Ticket, reply: &Reply) {
        let Reply::Called(answer) = reply else {
            return;
        };
        if self.test_work.is_none() || !self.test_live(ticket) {
            return;
        }
        let signs_out = match self.books.held[&ticket].1.url.as_str() {
            "exactAccount" => false,
            "exactSignOut" => true,
            _ => return,
        };
        if let Some(engine) = self.engine.windowed() {
            let answer = answer.as_ref().ok();
            let answer = answer.and_then(|bytes| Value::from_bytes(bytes).ok());
            let read = |source, name| field(engine.plan(), source, name, answer.as_ref()?);
            if !signs_out {
                let subject = read("exactAccount", "subject");
                let subject = subject.and_then(|value| Some(value.as_str()?.to_owned()));
                engine.set_window_account(&subject.unwrap_or_default());
            } else if answer.is_some() && read("exactSignOut", "ok") != Some(&Value::Bool(false)) {
                engine.set_window_account("");
            }
        }
    }
}

/// The field `name` of the answer to `source`, if the app declares it.
fn field<'a>(plan: &Plan, source: &str, name: &str, answer: &'a Value) -> Option<&'a Value> {
    let mut sources = plan.sources.iter();
    let source = sources.find(|row| plan.str(row.name) == source)?;
    let mut fields = plan.type_(source.ty).fields.iter();
    let index = fields.position(|id| plan.str(plan.field(id).name) == name)?;
    let Value::Record(values) = answer else {
        return None;
    };
    values.get(index)
}
