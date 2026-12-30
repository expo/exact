use super::*;
use crate::session_dates::exact_session_date_languages;

fn boot(body: &str) -> SessionState<CoreEngine> {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../semantics/corpus/localized/texts.contract");
    let source = format!(
        r#"component App:
  view:
    column -exact-max-text-size="large":
      text t("plain")
{body}
"#
    );
    let plan = contract::compile_path_source(&file, &source).unwrap();
    prepared(plan)
}

fn prepared(plan: exact_plan::Plan) -> SessionState<CoreEngine> {
    let host = exact_core_engine::HostInputs {
        viewport: DEFAULT_VIEWPORT,
        column: exact_core_plan::StyleColumn::Ios,
        platform: Box::new(StyledFixed),
    };
    let mut links = exact_core_link::apple_window(false, true);
    if !plan.theme.is_empty() {
        links.theme = Some(exact_core_plan::FULL_THEME);
    }
    links.native = Some(&exact_core_plan::native_tables::NativeTables::UIKIT_TEST);
    let engine = CoreEngine::product(&plan, 1, host, links).unwrap();
    SessionState::prepared::<false>(engine).unwrap()
}

#[test]
fn resident_dates_read_the_loaded_plan() {
    unsafe extern "C" fn emit(ctx: *mut c_void, bytes: *const u8, len: usize) {
        let tags = &mut *ctx.cast::<Vec<String>>();
        tags.push(String::from_utf8(std::slice::from_raw_parts(bytes, len).to_vec()).unwrap());
    }
    let read = |mut session: SessionState<CoreEngine>| {
        let mut mask = u32::MAX;
        let mut tags = Vec::<String>::new();
        let ok = unsafe {
            exact_session_date_languages(
                std::ptr::from_mut(&mut session).cast(),
                &mut mask,
                std::ptr::from_mut(&mut tags).cast(),
                emit,
            )
        };
        ok.then_some((tags, mask))
    };
    assert_eq!(read(SessionState::failed("bad plan".into())), None);
    assert_eq!(
        read(boot(r#"      text "Hello" lang="de""#)),
        Some((vec![], 0))
    );
    let session = boot(
        r#"      input type="date" lang="de" aria-label="Day" -exact-max-text-size="x-small"
      input type="checkbox" aria-label="Agree" -exact-max-text-size="small""#,
    );
    let (tags, mask) = read(session).unwrap();
    assert_eq!(tags, ["", "de", "en", "fr"]);
    assert_eq!(mask, 1 << 1 | 1 << 4);
}

#[cfg(all(exact_button_metrics, exact_date_metrics, exact_checkbox_control))]
#[test]
fn resident_dates_leave_unmeasured_checkboxes_at_plain_size() {
    unsafe extern "C" fn measure(
        _: *mut c_void,
        style: u32,
        size: u32,
        _: *const u8,
        _: usize,
        _: i32,
        _: i32,
        _: i32,
        out: *mut Metrics,
    ) {
        if style == 0 && size & 255 <= 11 {
            *out = Metrics::new(111., 34., 22.);
        }
    }
    unsafe extern "C" fn release(_: *mut c_void) {}
    let body = r#"      input type="date" value="2026-09-28" aria-label="Day"
      input type="checkbox" aria-label="Agree"
      input type="radio" name="color" value="red" aria-label="Red""#;
    let mut plain = boot(body);
    plain.engine().unwrap().open("/").unwrap();
    let before = frames(&plain.take().unwrap());
    let mut session = boot(body);
    let raw = std::ptr::from_mut(&mut session).cast();
    assert!(unsafe {
        crate::button_metrics::exact_session_button_metrics(
            raw,
            1,
            std::ptr::null_mut(),
            measure,
            None,
            release,
        )
    });
    session.engine().unwrap().open("/").unwrap();
    let after = frames(&session.take().unwrap());
    assert_eq!(after.len(), 5);
    assert_eq!(after[2][3], 34.);
    for index in [3, 4] {
        assert_eq!(before[index][2..], after[index][2..]);
    }
}

#[cfg(exact_date_metrics)]
#[test]
fn resident_dates_reopen_when_capture_inputs_change() {
    let mut session = boot(r#"      input type="date" lang="de" aria-label="Day""#);
    let loaded = session.engine().unwrap();
    loaded.open("/").unwrap();
    let plan = loaded.engine.plan().clone();
    let mut plain = boot(r#"      text "Hello""#);
    let other = plain.engine().unwrap();
    other.open("/").unwrap();
    assert!(other.engine.replace_presentation(&plan.encode()).is_err());
    for (from, to) in [("de", "es"), ("large", "small")] {
        let mut changed = plan.clone();
        let index = (0..plan.strings.len())
            .find(|i| &plan.strings[*i] == from)
            .unwrap();
        changed.strings.set(index, to);
        let result = loaded.engine.replace_presentation(&changed.encode());
        assert!(result.is_err(), "{from}");
    }
}

#[cfg(exact_date_metrics)]
#[test]
fn resident_dates_reopen_on_limit_token_edit() {
    // Exercise the design publication boundary directly. Contract has no category token kind.
    let plan = contract::compile(
        r#"component App:
  view:
    column -exact-max-text-size="large":
      input type="date" aria-label="Day"
"#,
    )
    .unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
    builder.theme_entry("large", "", "medium");
    let mut changed = builder.finish().unwrap();
    let mut session = prepared(changed.clone());
    let loaded = session.engine().unwrap();
    loaded.open("/").unwrap();
    loaded
        .engine
        .replace_design_plan(&changed.encode())
        .unwrap();
    changed
        .strings
        .set(changed.theme[0].value.0 as usize, "small");
    let reason = loaded
        .engine
        .replace_design_plan(&changed.encode())
        .unwrap_err();
    assert!(reason.contains("Reopen the session"), "{reason}");
}
