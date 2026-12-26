//! Steps that the page's helper sends as several browser events (LLP 1172.025.000 §1.7).
use super::{Browser, Move, Problem, Requests};
use crate::hosts::journal::TestJournal;
use contract_syntax::{Step, TapForm};
use serde_json::{json, Value};
use std::path::Path;

/// A browser exchange has 30 seconds. One wait takes at most this much of it.
const LONGEST_MS: f64 = 20_000.;

enum Event {
    Send(Value),
    /// Time passes for the person and on the page's clock.
    Wait(f64),
}

pub(super) struct Gesture {
    /// The input as a report names it.
    name: String,
    /// What happens, in order.
    events: Vec<Event>,
    /// The text may belong to a secure field, so the checkpoint leaves it out.
    typed: bool,
}

/// `None` if no browser input stands for the step.
pub(super) fn read(step: &Step, root: &Path) -> Option<Result<Gesture, String>> {
    let (target, form, modifiers, refused) = match step {
        Step::Scroll { target, .. } => {
            return Some(Ok(one("scroll", target, json!({}))));
        }
        Step::Key {
            target,
            key,
            phase,
            duration,
            ..
        } => return Some(press(target, key, phase.as_deref(), *duration)),
        Step::Type {
            target,
            text,
            append,
            ..
        } => {
            return Some(Ok(edit(
                "type",
                target,
                json!({"text":text,"append":append}),
            )))
        }
        Step::TypeRefusal {
            target,
            text,
            append,
            ..
        } => {
            let more = json!({"text":text,"append":append,"refused":true});
            return Some(Ok(edit("type", target, more)));
        }
        Step::Clipboard {
            target,
            edit: kind,
            text,
            ..
        } => return Some(Ok(edit(kind, target, json!({ "text": text })))),
        Step::Pick { target, paths, .. } => {
            let files = files(paths, root);
            return Some(files.map(|files| one("pick", target, json!({ "files": files }))));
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
    let mut more = more;
    more["refused"] = json!(refused);
    Some(Ok(one(kind, target, more)))
}

fn edit(form: &str, target: &str, event: Value) -> Gesture {
    Gesture {
        typed: true,
        ..one(form, target, event)
    }
}

fn press(
    target: &str,
    key: &str,
    phase: Option<&str>,
    duration: Option<f64>,
) -> Result<Gesture, String> {
    let half = |phase: Option<&str>| one("key", target, json!({"key":key,"phase":phase}));
    let Some(ms) = duration else {
        return Ok(half(phase));
    };
    let mut held = half(Some("down"));
    held.events.push(wait("for", ms)?);
    held.events.extend(half(Some("up")).events);
    Ok(held)
}

fn wait(word: &str, ms: f64) -> Result<Event, String> {
    if (0. ..=LONGEST_MS).contains(&ms) {
        return Ok(Event::Wait(ms));
    }
    Err(format!(
        "`{word}` takes from 0 to {LONGEST_MS} milliseconds in a browser"
    ))
}

/// Paths are relative to the test file, and the browser needs whole ones.
fn files(paths: &[String], root: &Path) -> Result<Vec<String>, String> {
    let read = |path: &String| {
        let file = root.join(path);
        let file = file.canonicalize().ok().filter(|file| file.is_file());
        let file = file.ok_or(format!("there is no file {path:?} beside the test file"))?;
        Ok(file.display().to_string())
    };
    paths.iter().map(read).collect()
}

fn one(form: &str, target: &str, mut event: Value) -> Gesture {
    event["form"] = json!(form);
    event["target"] = json!(target);
    Gesture {
        name: format!("{form} {target}"),
        events: vec![Event::Send(event)],
        typed: false,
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
        requests: &mut Requests,
        inputs: &mut Vec<String>,
    ) -> Result<(), Problem> {
        let ask = |browser: &mut dyn Browser, event: &Value| {
            let reply = browser.ask(&json!({ "gesture": event }));
            let reply = reply.map_err(|why| Problem::browser(&self.name, why))?;
            match reply["inputRefusal"].as_str() {
                Some(why) => Err(Problem::Failed(why.into())),
                None => Ok(()),
            }
        };
        for event in &self.events {
            match event {
                Event::Send(event) => {
                    ask(browser, event)?;
                    journal.gestured(&match self.typed {
                        true => self.name.clone(),
                        false => event.to_string(),
                    });
                }
                Event::Wait(ms) => {
                    ask(browser, &json!({"form":"wait","ms":ms}))?;
                    requests.clock(browser, journal, Move::By(*ms))?;
                }
            }
        }
        inputs.push(self.name);
        Ok(())
    }
}
