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
        let read = |name| field(plan, "exactAccount", name, answer.as_ref()?)?.as_str();
        let account_state = read("state").unwrap_or_default().to_owned();
        let subject = read("subject").or_else(|| {
            let signed_in = account_state == "signed-in";
            signed_in.then_some(crate::test_faults::SUBJECT)
        });
        let subject = subject.unwrap_or_default().to_owned();
        let identity = (account_state, subject.clone());
        if let Some(prev) = &self.last_account {
            if prev != &identity {
                self.account_epoch += 1;
            }
        }
        self.last_account = Some(identity);
        self.engine.name_window_account(&subject);
    }
}

/// Whether `reply` signed somebody in or out, by its `ok`, or by its `code` in an app that does
/// not declare `ok`. `None` leaves the account as it is.
pub(crate) fn account_change(plan: &Plan, source: &str, reply: &Reply) -> Option<bool> {
    let (signs_in, codes): (_, &[_]) = match source {
        "exactSignIn" => (true, &["signed_in"]),
        "exactSignOut" => (false, &["", "signed_out"]),
        _ => return None,
    };
    let Reply::Called(Ok(answer)) = reply else {
        return None;
    };
    let answer = Value::from_bytes(answer).ok()?;
    let read = |name| field(plan, source, name, &answer);
    let done = match (read("ok"), read("code")) {
        (Some(ok), _) => *ok == Value::Bool(true),
        (None, Some(code)) => code.as_str().is_some_and(|code| codes.contains(&code)),
        // Only a sign-out succeeds without an answer from the test.
        (None, None) => !signs_in,
    };
    done.then_some(signs_in)
}

/// The field `name` of the answer to `source`, if the app declares it.
fn field<'a>(plan: &Plan, source: &str, name: &str, answer: &'a Value) -> Option<&'a Value> {
    let mut sources = plan.sources.iter();
    let source = sources.find(|row| plan.str(row.name) == source)?;
    let Value::Record(values) = answer else {
        return None;
    };
    values.get(plan.field_index(source.ty, name)?)
}
