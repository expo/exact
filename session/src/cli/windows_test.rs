//! Publish once per app and open a fresh private desktop for each case.
use super::*;
use crate::test_driver::TestResult;
use contract_syntax::{Step, TapForm};
use test_files::Case;
use web_test::{Problem, Unpublished};

pub trait WindowsTestHost {
    fn tap(&mut self, id: &str) -> Result<(), Problem>;
    fn expect_text(&mut self, id: &str, value: &str) -> Result<(), Problem>;
}

pub type Start = Box<dyn Fn() -> Result<Box<dyn WindowsTestHost>, String>>;
pub(super) type Publish = fn(&Path, &Path) -> Result<Start, Unpublished>;

pub fn windows_test(request: &Request, publish: Publish) -> Outcome {
    run_tests(request, None, Some(Driver::Windows(publish)))
}

enum Action<'a> {
    Tap(&'a str),
    Text(&'a str, &'a str),
}

fn admit(
    test: &contract_syntax::TestDecl,
) -> Result<Vec<Action<'_>>, (contract_syntax::Span, String)> {
    if !test.hosts.is_empty() && !test.hosts.iter().any(|host| host == "windows") {
        return Err((
            test.span,
            format!("requires a host from {}", test.hosts.join(", ")),
        ));
    }
    test.steps
        .iter()
        .map(|step| match step {
            Step::Tap {
                target,
                form: TapForm::Press,
                modifiers,
                ..
            } if modifiers.is_empty() => Ok(Action::Tap(target)),
            Step::ExpectText { target, value, .. } if !target.is_empty() => {
                Ok(Action::Text(target, value))
            }
            _ => {
                let why = format!(
                    "Windows tests do not support {}. Use plain tap or expect text with a testId.",
                    step.kind()
                );
                Err((step.span(), why))
            }
        })
        .collect()
}

pub(super) fn run(
    publish: Publish,
    app: &Path,
    cases: &[Case<'_>],
    findings: &mut Vec<Diagnostic>,
) -> Vec<(TestResult, Vec<String>)> {
    let mut built = None;
    let mut rows: Vec<_> = cases
        .iter()
        .map(|_| (TestResult::default(), Vec::new()))
        .collect();
    for (case, (result, inputs)) in cases.iter().zip(&mut rows) {
        let test = case.test;
        let steps = match admit(test) {
            Ok(steps) => steps,
            Err(reason) => {
                result.unknown = Some(reason);
                continue;
            }
        };
        let published =
            built.get_or_insert_with(|| case.publish(app, "windows", findings, publish));
        let mut window = match published
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|(start, _)| start())
        {
            Ok(window) => window,
            Err(why) => {
                result.unknown = Some((test.span, why));
                continue;
            }
        };
        for (step, action) in test.steps.iter().zip(steps) {
            let answer = match action {
                Action::Tap(id) => window.tap(id).map(|()| inputs.push(format!("tap {id}"))),
                Action::Text(id, value) => window.expect_text(id, value),
            };
            if let Err(problem) = answer {
                problem.record(step.span(), result);
                break;
            }
        }
    }
    rows
}
