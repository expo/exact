use super::*;
use crate::{regressions_tests::fixture, DevSession};
use std::sync::atomic::Ordering::Relaxed;

const HIDDEN: &str = r#"component App:
  view:
    main:
      Card(busy=false)
component Card(busy: bool):
  view:
    column:
      if busy:
        text "Wait" aria-controls="absent"
      else:
        text "Ready"
"#;

fn errors(check: WholeCheck, cache: &mut WholeCache) -> Vec<String> {
    let (errors, _) = check.run(cache, &Arc::new(AtomicBool::new(false)));
    errors.iter().map(exact_diag::render).collect()
}

/// A build into a folder of its own.
fn at(options: &Build, name: &str, development: bool) -> Build {
    Build {
        out: options.out.join(name),
        development,
        ..options.clone()
    }
}

#[test]
fn a_page_is_built_before_the_check_of_what_it_leaves_out() {
    let (_dir, options) = fixture(HIDDEN);
    let (front, _) = DevSession::default().build_observed(&at(&options, "front", true));
    assert_eq!(front.exit_code, 1);
    let front: Vec<_> = front.findings.iter().map(exact_diag::render).collect();
    assert!(front[0].contains("absent"), "{front:?}");

    let page = at(&options, "page", true);
    let (built, _, check) = DevSession::default().build_page(&page);
    assert_eq!(built.exit_code, 0, "{}", built.text);
    assert!(page.out.join("index.html").is_file());
    let check = check.expect("the page leaves a branch out");
    assert_eq!(errors(check, &mut Default::default()), front);

    let source = options.app.join("app.contract");
    let checked = crate::check_source(&source, HIDDEN);
    assert!(checked[0].message.contains("absent"), "{checked:?}");

    // A release stays refused before anything is written.
    let image = r#"image("assets/absent.png", alt="Wait")"#;
    let hidden = HIDDEN.replace(r#"text "Wait" aria-controls="absent""#, image);
    std::fs::write(source, hidden).unwrap();
    let release = at(&options, "release", false);
    let (built, _, check) = DevSession::default().build_page(&release);
    assert!(check.is_none() && !release.out.exists());
    assert_eq!(built.exit_code, 1, "{}", built.text);
    assert!(
        built.findings[0].message.contains("absent"),
        "{}",
        built.text
    );
}

#[test]
fn only_a_page_that_passes_and_leaves_something_out_has_a_check() {
    let shown = HIDDEN.replace("text \"Ready\"", "text \"Ready\" aria-controls=\"absent\"");
    let plain = "component App:\n  view:\n    text \"Ready\"\n";
    for (source, code) in [(shown.as_str(), 1), (plain, 0)] {
        let (_dir, options) = fixture(source);
        let (built, _, check) = DevSession::default().build_page(&at(&options, "page", true));
        assert_eq!(built.exit_code, code, "{source}{}", built.text);
        assert!(check.is_none(), "{source}");
    }
    let (_dir, options) = fixture(MOVED);
    let (built, _, check) = DevSession::default().build_page(&at(&options, "page", true));
    assert_eq!(built.exit_code, 0, "{}", built.text);
    assert_eq!(
        errors(check.unwrap(), &mut Default::default()),
        [""; 0],
        "the check has to look again"
    );
}

/// The second pass, which moves the state of an arm, clears the error of the first.
const MOVED: &str = r#"component App:
  view:
    svg viewBox="0 0 24 24":
      if true:
        Dot()
component Dot:
  state inks = ["red", "blue"]
  view:
    circle r=3 fill=(first(inks) ?? "red")
"#;

#[test]
fn a_stopped_check_projects_no_page() {
    let (_dir, options) = fixture(HIDDEN);
    let (_, _, check) = DevSession::default().build_page(&at(&options, "page", true));
    let stop = Arc::new(AtomicBool::new(false));
    stop.store(true, Relaxed);
    let mut cache = WholeCache::default();
    let (errors, _) = check.unwrap().run(&mut cache, &stop);
    assert!(
        errors.iter().all(|e| !e.message.contains("absent")),
        "{errors:?}"
    );
    assert_eq!(cache.site.projections, 0);
}

#[test]
fn a_stopped_check_does_not_look_again() {
    for stopped in [false, true] {
        let (_dir, options) = fixture(MOVED);
        let (_, _, check) = DevSession::default().build_page(&at(&options, "page", true));
        let check = check.unwrap();
        let again = Arc::new(AtomicBool::new(false));
        let heard = again.clone();
        let jobs = CheckJobs {
            stop: Some(Arc::new(AtomicBool::new(stopped))),
            listen: Some(Arc::new(move |told| {
                heard.fetch_or(matches!(told, Provisional::Again(_)), Relaxed);
            })),
            ..CheckJobs::default()
        };
        let settings = Check {
            jobs: &jobs,
            assets: Some(check.assets),
            outer_fit: false,
            may_retry: true,
            cold_entries: ColdEntries::Automatic,
            drawing_transport: drawing::Transport::Worker,
        };
        let checked = settings.run(
            &check.options,
            &check.plan,
            (&mut None, &mut None),
            &mut None,
            &mut Path::canonicalize,
        );
        assert_eq!(checked.is_err(), stopped);
        assert_eq!(again.load(Relaxed), !stopped);
    }
}

#[test]
fn a_check_beside_a_page_takes_at_most_half_of_the_threads() {
    let workers = |jobs, available| beside(NonZeroUsize::new(jobs), available).get();
    assert_eq!([workers(0, 1), workers(0, 2), workers(0, 6)], [1, 1, 3]);
    assert_eq!(workers(0, 64), 4, "a build uses at most 8");
    assert_eq!([workers(1, 64), workers(5, 64), workers(12, 6)], [1, 2, 3]);
}
