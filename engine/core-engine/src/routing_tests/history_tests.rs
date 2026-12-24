use super::*;

const HISTORY: &str =
    include_str!("../../../../apple/tool/tests/navigation/native_history.contract");

fn history(source: &str) -> (Host, Vec<Entry>) {
    let plan = contract::compile(source).unwrap();
    let mut h = Host::new(&plan);
    h.engine.select_back_guards().unwrap();
    h.engine.open("/").unwrap();
    let (routes, value) = h.engine.session.as_ref().unwrap().route().unwrap();
    let mut router = routes.router(value).unwrap();
    for url in ["/detail", "/detour", "/detail", "/"] {
        let (next, refusal) = exact_route::push(&routes.table, router, url);
        assert_eq!(refusal, None);
        router = next;
    }
    assert_eq!(h.engine.set_router(router), Verdict::Accepted);
    assert!(h.apply(&Op::Present).starts_with("taken"));
    let entries: Vec<_> = h.scene.entries().iter().map(|(e, _)| *e).collect();
    assert_eq!(entries.len(), 5);
    (h, entries)
}

#[test]
fn history_chooses_the_exact_ancestor_in_one_turn() {
    let (mut h, entries) = history(HISTORY);
    let header = h.scene.header;
    let shown = Acknowledgement::new(header.session, header.revision, header.generation);
    let before = h.engine.log.turns.len();
    let event = Event::Traverse {
        shown,
        outlet: entries[4].outlet,
        source: entries[4].visit,
        destination: entries[1].visit,
    };
    assert_eq!(h.engine.post(event.clone()), Verdict::Queued);
    assert_eq!(h.engine.run(), Verdict::Accepted);
    assert_eq!(h.engine.log.turns.len(), before + 1);
    assert_eq!(h.engine.run(), Verdict::Idle);
    assert!(h.apply(&Op::Present).starts_with("taken"));
    assert_eq!(h.scene.header.revision, shown.revision + 1);
    assert_eq!(h.engine.url(), "/detail");
    let visits: Vec<_> = h.scene.entries().iter().map(|(e, _)| e.visit).collect();
    assert_eq!(visits, [entries[0].visit, entries[1].visit]);
    assert!(h.engine.take_revision().unwrap().is_none());
    assert_eq!(h.engine.post(event), Verdict::Queued);
    assert_eq!(h.engine.run(), Verdict::Dropped);
}

#[test]
fn history_refuses_stale_or_foreign_traversals_and_checks_each_departing_visit() {
    let guard = HISTORY.replace(
        "text \"Detour\"",
        "button \"Stay\" id=\"back\" disabled=true press=show",
    );
    let modal = HISTORY.replace("detour \"/detour\"", "detour \"/detour\" modal");
    for source in [HISTORY, &guard, &modal] {
        let (mut h, entries) = history(source);
        let [_, target, skipped, _, top] = entries.as_slice() else {
            unreachable!()
        };
        let header = h.scene.header;
        let shown = Acknowledgement::new(header.session, header.revision, header.generation);
        let mut reject = |shown, outlet, source, destination| {
            let event = Event::Traverse {
                shown,
                outlet,
                source,
                destination,
            };
            assert_eq!(h.engine.post(event), Verdict::Queued);
            assert_eq!(h.engine.run(), Verdict::Dropped);
            assert!(h.engine.take_revision().unwrap().is_none());
            assert_eq!(h.engine.url(), "/");
        };
        if source == HISTORY {
            for stale in [
                Acknowledgement {
                    session: shown.session + 1,
                    ..shown
                },
                Acknowledgement {
                    generation: shown.generation + 1,
                    ..shown
                },
                Acknowledgement {
                    revision: shown.revision - 1,
                    ..shown
                },
            ] {
                reject(stale, top.outlet, top.visit, target.visit);
            }
            reject(shown, top.outlet + 1, top.visit, target.visit);
            reject(shown, top.outlet, skipped.visit, target.visit);
            reject(shown, top.outlet, top.visit, top.visit);
            reject(shown, top.outlet, top.visit, u64::MAX);
        } else {
            assert!(!top.back_guarded());
            if source == guard {
                assert!(skipped.back_guarded());
            } else {
                assert_ne!(skipped.modal_group, target.modal_group);
            }
            reject(shown, top.outlet, top.visit, target.visit);
        }
    }
}
