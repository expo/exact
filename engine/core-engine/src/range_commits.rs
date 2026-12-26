//! `commitTextRange` on its way to the field's editor and back (LLP 1258.001 D3.2).
use super::*;

/// A replacement that the host carries out only while the editor still holds the range's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeCommit {
    pub ticket: u64,
    /// The node, its mounted editor and the count of edits, as the host named them.
    pub text: [u32; 3],
    pub offsets: [u32; 2],
    /// `None` only checks the range.
    pub replacement: Option<String>,
}

impl RangeCommit {
    /// An app cannot build a `TextRange`, so the host wrote every word of this one.
    fn new(ticket: u64, args: &[u8]) -> Option<Self> {
        let Ok(Value::List(args)) = Value::from_bytes(args) else {
            return None;
        };
        let [Value::Record(range), Value::Option(replacement)] = args.as_slice() else {
            return None;
        };
        let [start, end, text] = range.as_slice() else {
            return None;
        };
        let mut words = text.as_str()?.split('.').map(|word| word.parse().ok());
        let mut word = || words.next().flatten();
        Some(Self {
            ticket,
            text: [word()?, word()?, word()?],
            offsets: [start.as_number()? as u32, end.as_number()? as u32],
            replacement: (replacement.as_ref()).and_then(|text| text.as_str().map(Into::into)),
        })
    }
}

/// The `TextRange` an action receives.
pub(super) fn range(offsets: [u32; 2], text: &str) -> Value {
    let [start, end] = offsets.map(|offset| Value::Number(offset.into()));
    Value::record(vec![start, end, Value::str(text)])
}

/// The host's `status` or `status start end text` as a `RangeResult`.
fn result(answer: &str) -> Option<Value> {
    let mut words = answer.split(' ');
    let status = Value::str(words.next()?);
    let range = match (words.next(), words.next(), words.next()) {
        (Some(start), Some(end), Some(text)) => {
            Value::some(range([start.parse().ok()?, end.parse().ok()?], text))
        }
        (None, ..) => Value::NONE,
        _ => return None,
    };
    Some(Value::record(vec![status, range]))
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Turn the commits into host commands before a carrier takes the other sends. A test of the
    /// app answers them itself.
    pub(super) fn collect_range_commits(&mut self) {
        if !DATA || self.authored_test() {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        for issued in session.take_calls_to(exact_plan::COMMIT_TEXT_RANGE) {
            let capability = self.capability(issued.capability);
            if let Some(commit) = RangeCommit::new(capability.ticket(), &issued.call.args) {
                self.window.range_commits.push(capability);
                let command = HostCommand::CommitRange(Box::new(commit));
                self.window.pending_host_commands.push(command);
            }
        }
    }

    /// Settle the mutation whose commit the host has answered.
    pub(super) fn finish_range_commit(
        &mut self,
        ticket: u64,
        answer: &str,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        let Some(result) = result(answer) else {
            return Verdict::AppRefused;
        };
        let waiting = &mut self.window.range_commits;
        let Some(at) = waiting.iter().position(|c| c.ticket() == ticket) else {
            return Verdict::Dropped;
        };
        let capability = waiting.swap_remove(at);
        let now = self.prepare_input();
        let reply = Reply::Called(Ok(result.to_bytes()));
        let (verdict, changed) = self.land_reply(&capability, Some(reply), now, true);
        writes.extend(changed);
        verdict
    }
}

#[cfg(all(test, exact_native, any(exact_host_appkit, target_os = "ios")))]
#[path = "range_commits_tests.rs"]
mod tests;
