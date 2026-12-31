use super::{
    compile_module,
    native::{raw, take},
    worker_session,
};
use exact_apple_session::{
    app_modules::{exact_app_modules_live, exact_app_modules_publish, exact_app_modules_reply},
    mac_calls::{
        exact_mac_calls_close, exact_mac_calls_idle, exact_mac_calls_pump, exact_mac_calls_start,
    },
};
use exact_engine_api::{Acknowledgement, Engine};
use exact_plan::{builder::PlanBuilder, TypeKind};
use std::{ffi::c_void, ptr::null_mut, sync::mpsc, time::Duration};

#[test]
fn one_module_sample_per_pull_and_one_page_update_per_yield() {
    read(false, false);
}

#[test]
fn an_end_does_not_repeat_the_last_yield() {
    read(true, false);
}

#[test]
fn a_provider_can_end_between_reads() {
    read(true, true);
    read(false, true);
}

fn read(success: bool, early: bool) {
    let mut builder = PlanBuilder::from_plan(
        contract::compile(
            r#"
component App:
  resource reading = read() as shape number else empty()
  view:
    text (failed(reading) ? "disconnected" : `Read ${reading}`)
"#,
        )
        .unwrap(),
    );
    let number = builder.primitive(TypeKind::Number);
    let frames = builder.source("frames", &[], number);
    builder.module(
        frames,
        ("workspace", "local/workspace"),
        "frames",
        false,
        true,
        "",
        "",
        "",
    );
    let plan = builder.finish().unwrap().encode();
    let code = compile_module(
        "app.ts",
        r#"
        let answer, fail;
        function wait() {
            return new Promise((ok, no) => { answer = ok; fail = no; });
        }
        export function __exactLocalPump() {
            const reply = __exact_turn_host("poll", "");
            if (!reply) return false;
            if (reply.includes(":+")) answer(JSON.parse(reply.slice(reply.indexOf(":") + 2))[0]);
            else fail(Error(reply));
            return true;
        }
        export async function* read() {
            const stream = __exact_turn_host("@stream local/workspace#frames", "{}");
            while (true) {
                const value = await wait();
                if (value === undefined) return;
                yield 2 * value;
                __exact_turn_host("@next", stream);
            }
        }
    "#,
    )
    .unwrap()
    .bytes;
    type Signal = mpsc::Sender<bool>;
    unsafe extern "C" fn wake(ctx: *mut c_void, refused: bool) {
        let _ = (&*ctx.cast::<Signal>()).send(refused);
    }
    unsafe extern "C" fn release(ctx: *mut c_void) {
        drop(Box::from_raw(ctx.cast::<Signal>()));
    }
    let mut session = worker_session(&plan);
    let (tx, rx) = mpsc::channel::<bool>();
    let worker = unsafe {
        exact_mac_calls_start(
            plan.as_ptr(),
            plan.len(),
            code.as_ptr(),
            code.len(),
            null_mut(),
            Box::into_raw(Box::new(tx)).cast(),
            wake,
            release,
        )
    };
    assert!(!worker.is_null());
    let mut scene = exact_scene::Snapshot::default();
    let mut show = |session: &mut exact_apple_session::Session, label: &str| {
        let revision = session.take().expect("missing revision");
        scene.apply(&revision).unwrap();
        assert!(session.acknowledge_revision(Acknowledgement {
            session: revision.header.session,
            revision: revision.header.revision,
            generation: revision.header.generation,
        }));
        assert!(
            scene
                .tables()
                .sides
                .texts
                .values()
                .any(|(_, value)| value == label),
            "{label}"
        );
    };
    let pump = |session: &mut exact_apple_session::Session| {
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(false));
        assert!(unsafe { exact_mac_calls_pump(worker, raw(session)) });
        take(session)
    };
    assert!(take(&mut session).is_empty());
    assert!(unsafe { exact_mac_calls_pump(worker, raw(&mut session)) });
    show(&mut session, "Read 0");
    let notices = pump(&mut session);
    let id = notices[0].0;
    assert_eq!(
        notices,
        [(id, b"local/workspace.frames".to_vec()), (id, vec![])]
    );
    for n in 1..=3 {
        let body = n.to_string();
        let publish = |s: &mut exact_apple_session::Session| unsafe {
            exact_app_modules_publish(raw(s), id, body.as_ptr(), body.len(), &mut false)
        };
        assert!(publish(&mut session));
        assert!(
            !publish(&mut session),
            "no second value before the next pull"
        );
        if early && n == 3 {
            unsafe {
                exact_app_modules_reply(raw(&mut session), id, success, null_mut(), 0);
                assert!(!exact_app_modules_live(raw(&mut session), id));
                // A late reply cannot replace the result waiting for the next pull.
                exact_app_modules_reply(raw(&mut session), id, !success, null_mut(), 0);
            }
        }
        assert!(pump(&mut session).is_empty());
        show(&mut session, &format!("Read {}", 2 * n));
        if early && n == 3 {
            assert!(pump(&mut session).is_empty());
        } else {
            assert_eq!(pump(&mut session), [(id, vec![])]);
        }
        assert!(
            unsafe { exact_mac_calls_idle(worker) },
            "a subscription must not block a save"
        );
    }
    let turns = session.engine().unwrap().next_turn_index();
    if !early {
        unsafe { exact_app_modules_reply(raw(&mut session), id, success, null_mut(), 0) };
    }
    assert!(pump(&mut session).is_empty());
    if success {
        assert_eq!(session.engine().unwrap().next_turn_index(), turns);
    } else {
        show(&mut session, "disconnected");
    }
    assert!(unsafe { exact_mac_calls_idle(worker) });
    unsafe { exact_mac_calls_close(worker) };
}
