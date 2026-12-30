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
                if let Some(why) = step.host_refusal("windows") {
                    return Err((step.span(), why));
                }
                let name = match step {
                    Step::ScreenshotRegion { within: None, .. } => "remember screenshot",
                    Step::ScreenshotRegion { .. } => "expect screenshot",
                    _ => step.kind(),
                };
                let why = format!(
                    "Windows tests do not support `{name}`. Use plain `tap` or `expect text` with a testId."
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
                let independent =
                    matches!(action, Action::Text(..)) && matches!(problem, Problem::Failed(_));
                problem.record(step.span(), result);
                if !independent {
                    break;
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Window;

    impl WindowsTestHost for Window {
        fn tap(&mut self, _: &str) -> Result<(), Problem> {
            Err(Problem::Failed("missed".into()))
        }

        fn expect_text(&mut self, id: &str, _: &str) -> Result<(), Problem> {
            Err(Problem::Failed(id.into()))
        }
    }

    #[test]
    fn admit_before_launch_and_continue_only_independent_checks() {
        let source = r#"test "excluded" on ios
  tap "title"
test "unsupported":
  tap "title"
  remember screenshot "title" at 0 0 size 2 2 as before
test "checks" on windows
  expect text "one" == "1"
  expect text "two" == "2"
  tap "missing"
  expect text "three" == "3"
test "secret":
  expect stored secret "token" none
"#;
        let file = contract_syntax::parse(source).unwrap();
        let root = Path::new(".");
        let cases: Vec<_> = file
            .tests
            .iter()
            .map(|test| Case { root, source, test })
            .collect();
        let rows = run(
            |_, _| Ok(Box::new(|| Ok(Box::new(Window)))),
            root,
            &cases,
            &mut vec![],
        );
        assert!(rows[0].0.unknown.as_ref().unwrap().1.contains("ios"));
        assert!(rows[1]
            .0
            .unknown
            .as_ref()
            .unwrap()
            .1
            .contains("remember screenshot"));
        assert_eq!(
            rows[3].0.unknown.as_ref().unwrap().1,
            file.tests[3].steps[0].host_refusal("windows").unwrap()
        );
        assert_eq!(
            rows[2]
                .0
                .failures
                .iter()
                .map(|(_, why)| why.as_str())
                .collect::<Vec<_>>(),
            ["one", "two", "missed"]
        );
    }

    #[test]
    fn refusals_name_the_windows_build() {
        let source = "test \"check\":\n  tap \"title\"\n";
        let test = &contract_syntax::parse(source).unwrap().tests[0];
        let root = Path::new(".");
        let rows = run(
            |_, _| Err(Unpublished::Refused(vec![])),
            root,
            &[Case { root, source, test }],
            &mut vec![],
        );
        assert!(rows[0].0.unknown.as_ref().unwrap().1.contains("Windows"));
    }
}
