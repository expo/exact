use super::{advance, call, settle, Answer, Client, Op, TestClock};
use crate::api::TestMidi;
use contract_syntax::MidiStep;

/// The longest that a ticking input holds its messages before it delivers them, ms.
const BATCH_MS: f64 = 50.;

fn send(client: &Client, action: TestMidi) -> Result<bool, String> {
    let Answer::TestMidi(answer) = call(client, Op::TestMidi(action))? else {
        return Err("the session did not answer the MIDI step".into());
    };
    answer
}

/// Connect the ports of a `prefer midi` step, before the page opens or after.
pub(super) fn prefer(client: &Client, step: &MidiStep) -> Result<(), String> {
    let MidiStep::Prefer {
        state,
        inputs,
        outputs,
    } = step
    else {
        unreachable!()
    };
    let prefer = TestMidi::Prefer {
        state: state.clone(),
        inputs: inputs.clone(),
        outputs: outputs.clone(),
    };
    send(client, prefer).map(|_| ())
}

/// Run one step. An unmet `expect midi` answers its message, so that the case goes on.
pub(super) fn run(client: &Client, step: &MidiStep) -> Result<Option<String>, String> {
    match step {
        MidiStep::Prefer { .. } => prefer(client, step)?,
        MidiStep::Tap { input, data } => {
            let receive = TestMidi::Receive {
                input: input.clone(),
                packets: vec![(0., data.clone())],
            };
            send(client, receive)?;
        }
        MidiStep::TapClock { input, bpm, ms } => tick(client, input, *bpm, *ms)?,
        MidiStep::Expect {
            output,
            data,
            at,
            present,
        } => {
            let sent = TestMidi::Sent {
                output: output.clone(),
                data: data.clone(),
                at: *at,
            };
            if send(client, sent)? == *present {
                return Ok(None);
            }
            let kind = if *present { "sent" } else { "missing" };
            let mut why = format!("expected midi {kind} {output:?}");
            for byte in data {
                why.push_str(&format!(" {byte:02x}"));
            }
            if let Some(at) = at {
                why.push_str(&format!(" at {at}"));
            }
            return Ok(Some(why));
        }
    }
    settle(client)?;
    Ok(None)
}

/// Pass `ms` on the test's clock while `input` sends 24 ticks a beat. The first tick is one
/// period from now. Each batch keeps the times at which its ticks fell.
fn tick(client: &Client, input: &str, bpm: f64, ms: f64) -> Result<(), String> {
    // The bounds keep a batch within the session's 64 messages.
    if !(1. ..=2500.).contains(&bpm) || !(0. ..=600_000.).contains(&ms) {
        return Err(format!(
            "`tap midi {input:?} clock {bpm} {ms}` needs a tempo from 1 to 2500 and at most 600000 ms"
        ));
    }
    let due = |tick: u32| f64::from(tick) * 2500. / bpm;
    let (mut next, mut passed) = (1, 0.);
    // A step of no length still needs the input that it names.
    loop {
        let edge = ms.min(passed + BATCH_MS);
        advance(client, TestClock::Advance(edge - passed))?;
        let mut packets = Vec::new();
        // The time of a tick that falls on the edge can be rounded to just after it.
        while due(next) <= edge + 1e-6 {
            packets.push(((due(next) - edge).min(0.), vec![0xf8]));
            next += 1;
        }
        let receive = TestMidi::Receive {
            input: input.into(),
            packets,
        };
        send(client, receive)?;
        settle(client)?;
        passed = edge;
        if passed >= ms {
            return Ok(());
        }
    }
}
