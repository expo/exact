//! Steps that the page's helper sends as several browser events (LLP 1172.025.000 §1.7).
use super::{Browser, Problem};
use crate::hosts::journal::TestJournal;
use contract_syntax::{Step, TapForm};
use serde_json::{json, Value};

pub(super) struct Gesture {
    /// The input as a report names it.
    name: String,
    /// What the helper sends, in order.
    events: Vec<Value>,
}

/// `None` if no browser input stands for the step.
pub(super) fn read(step: &Step) -> Option<Result<Gesture, String>> {
    let (target, form, modifiers, refused) = match step {
        Step::Scroll { target, .. } => {
            return Some(Ok(one("scroll", target, json!({}))));
        }
        Step::Tap {
            target,
            form,
            modifiers,
            ..
        } => (target, form, modifiers, false),
        Step::TapRefusal {
            target,
            form,
            modifiers,
            ..
        } => (target, form, modifiers, true),
        _ => return None,
    };
    let (kind, more) = match form {
        TapForm::Press => match held(modifiers) {
            Ok(held) => ("press", json!({ "held": held })),
            Err(why) => return Some(Err(why)),
        },
        TapForm::PressAt(x, y) => ("press", json!({"at":[x, y]})),
        TapForm::Hover => ("hover", json!({})),
        TapForm::Dblclick => ("dblclick", json!({})),
        TapForm::Contextmenu => ("contextmenu", json!({})),
        TapForm::Wheel { dx, dy } => ("wheel", json!({"by":[dx, dy]})),
        TapForm::Into(key) => ("into", json!({ "key": key })),
        TapForm::History(by) => ("history", json!({ "by": by })),
        TapForm::DragEnter(_)
        | TapForm::Drop { .. }
        | TapForm::Pinch { .. }
        | TapForm::MediaSession { .. } => return None,
    };
    if refused && matches!(form, TapForm::Into(_) | TapForm::History(_)) {
        return None;
    }
    let mut gesture = one(kind, target, more);
    gesture.events[0]["refused"] = json!(refused);
    Some(Ok(gesture))
}

fn one(form: &str, target: &str, mut event: Value) -> Gesture {
    event["form"] = json!(form);
    event["target"] = json!(target);
    Gesture {
        name: format!("{form} {target}"),
        events: vec![event],
    }
}

/// The keys of `modifiers "Shift+Meta"`.
fn held(modifiers: &str) -> Result<Vec<&str>, String> {
    let keys: Vec<_> = modifiers.split('+').filter(|key| !key.is_empty()).collect();
    match (keys.iter()).find(|key| !["Alt", "Control", "Meta", "Shift"].contains(key)) {
        None => Ok(keys),
        Some(key) => Err(format!(
            "`modifiers` does not know the key {key:?}. Join `Alt`, `Control`, `Meta` and `Shift` with `+`"
        )),
    }
}

impl Gesture {
    pub(super) fn execute(
        self,
        browser: &mut dyn Browser,
        journal: &mut TestJournal,
        inputs: &mut Vec<String>,
    ) -> Result<(), Problem> {
        for event in &self.events {
            let reply = browser.ask(&json!({ "gesture": event }));
            let reply = reply.map_err(|why| Problem::browser(&self.name, why))?;
            if let Some(why) = reply["inputRefusal"].as_str() {
                return Err(Problem::Failed(why.into()));
            }
            journal.gestured(&event.to_string());
        }
        inputs.push(self.name);
        Ok(())
    }
}
