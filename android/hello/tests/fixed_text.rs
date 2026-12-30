//! Hello's session with the links and settings of its release, run on the build computer.
//! `hourly_refuses_another_plan_in_hellos_session` stages the plans and starts this test.
#![cfg(exact_text_root)]

use exact_android_session::*;
use exact_core_engine::{edits, routes};
use exact_core_plan::Links;
use exact_scene::Array;
use std::{fs, path::Path, sync::mpsc, time::Duration};

const LINKS: Links = include!(concat!(env!("OUT_DIR"), "/links.rs"));

/// The text on the first screen of `plan`, or the reason that the session gives for refusing it.
fn boot(plan: &str, delivery: bool) -> Result<String, String> {
    let bytes = fs::read(Path::new(env!("EXACT_ANDROID_PLAN")).with_file_name(plan)).unwrap();
    let decode = if delivery {
        app_create
    } else {
        app_create_product::<{ LINKS.admitted_tables_mask() }, { LINKS.paged_code() }>
    };
    let app = decode(&bytes, "files".into(), "cache".into())?;
    let (wake, woken) = mpsc::channel();
    let mut session = session_create_product::<
        { edits(&LINKS) },
        { routes(&LINKS) },
        { LINKS.selection() },
    >(&app, LINKS, 1, 1080., 1920., 2., 1., [0; 24], move || {
        let _ = wake.send(());
    })?;
    woken.recv_timeout(Duration::from_secs(10)).unwrap();
    let shown = session_drain(&mut session)?.revision?.unwrap();
    let revision = session_revision(&session, shown.ticket)?;
    let utf8 = revision.array(Array::Utf8);
    let bytes = unsafe { std::slice::from_raw_parts(utf8.address.cast(), utf8.byte_len) };
    Ok(std::str::from_utf8(bytes).unwrap().into())
}

#[test]
fn shows_its_own_text_and_refuses_another_plan() {
    for delivery in [false, true] {
        assert_eq!(boot("hello.plan", delivery).unwrap(), "Hello world");
        assert_eq!(boot("replacement.plan", delivery).unwrap(), "Replacement");
        for (plan, reason) in [
            ("state.plan", "table"),
            ("container.plan", "layout.text-root"),
            ("styled.plan", "layout.text-root"),
        ] {
            let why = boot(plan, delivery).unwrap_err();
            assert!(why.contains(reason), "{plan} (delivery={delivery}): {why}");
        }
    }
}
