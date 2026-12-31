//! What an authored test can send and what the presented frame acknowledges.
use crate::{Display, Input, Message, Sources};
use display::host::TerminalNodeMeta;
use exact_scene::Kind;

/// Moving the page turns a release into a lift. A lift ends a drag but cannot activate a tap.
pub(super) fn observe<C: Sources>(
    display: &Display<C>,
    message: &Message,
    delivered: Option<usize>,
    dragging: &mut bool,
) -> Option<usize> {
    match message.input {
        Input::Down(..) | Input::Up(..) => *dragging = false,
        Input::MouseUp(..) => (),
        #[cfg(feature = "pointers")]
        Input::MouseDown(..) => *dragging = false,
        #[cfg(feature = "pointers")]
        Input::MouseMove(_, _, _, crate::Button::Down | crate::Button::Dragged) => *dragging = true,
        _ => return delivered,
    }
    match display.view.accept_for::<C>(message)? {
        Input::Cancel => None,
        #[cfg(feature = "pointers")]
        Input::Lift(..) if !*dragging => None,
        _ => delivered.map(|n| n + 1),
    }
}

pub(super) fn editable(kind: Option<Kind>, flags: u32, meta: Option<&TerminalNodeMeta>) -> bool {
    let prefs = meta.and_then(|m| m.preferences.as_ref());
    match kind {
        Some(Kind::Field) => {
            flags & exact_scene::flag::EDITABLE != 0 && !prefs.is_some_and(|p| p.read_only)
        }
        Some(Kind::Canvas) => prefs
            .and_then(|p| p.input_mode.as_deref())
            .is_some_and(|m| m.eq_ignore_ascii_case("text")),
        _ => false,
    }
}

pub(super) fn key_flags(scan: u32, down: bool) -> isize {
    let extended = u32::from(scan >> 8 == 0xe0);
    let flags = if down { 0 } else { 3 << 30 };
    (1 | (scan & 255) << 16 | extended << 24 | flags) as isize
}

#[cfg(all(test, feature = "pointers"))]
mod tests {
    use super::*;
    use crate::{Button, Held};

    #[test]
    fn only_a_drag_can_finish_with_a_lift_after_layout_moves() {
        let plan = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
        let mut page = Display::boot(plan, (100, 100), 96).unwrap();
        page.dispatch(Input::Expose, |frame, _| Ok(frame)).unwrap();
        let targets = page.targets();
        let mut dragging = false;
        let keys = Held::default();
        let down = || targets.capture(Input::MouseDown(5, 5, keys));
        let up = || targets.capture(Input::MouseUp(25, 5, keys));
        let motion = targets.capture(Input::MouseMove(25, 5, keys, Button::Dragged));
        let mut count = observe(&page, &down(), Some(0), &mut dragging);
        count = observe(&page, &motion, count, &mut dragging);
        let end = up();
        page.view.publish(true, true, true);
        assert!(matches!(page.view.accept(&end), Some(Input::Lift(..))));
        assert_eq!(observe(&page, &end, count, &mut dragging), Some(3));
        let press = down();
        let count = observe(&page, &press, Some(0), &mut dragging);
        let release = up();
        page.view.publish(true, true, true);
        assert_eq!(observe(&page, &release, count, &mut dragging), None);
        assert_eq!(observe(&page, &press, Some(0), &mut dragging), None);
    }

    #[cfg(feature = "forms")]
    #[test]
    fn a_field_can_take_focus_even_when_typing_is_refused() {
        struct Page;
        impl crate::Calls for Page {
            fn call(&mut self, source: &str, args: &[exact_plan::Value], answer: crate::Answer) {
                ().call(source, args, answer);
            }
        }
        impl Sources for Page {
            const NAMES: &'static [&'static str] = &[];
            const FORMS: bool = true;
        }
        let plan = contract::compile(
            r#"component App:
  state words = ""
  view:
    column:
      input value=words width=100 height=30 aria-label="Words" testId="words"
      input value="Fixed" readonly=true width=100 height=30 aria-label="Code" testId="code"
"#,
        )
        .unwrap();
        let mut page = Display::with_calls(plan, Page, (300, 200), 96, || {}).unwrap();
        page.dispatch(Input::Expose, |frame, _| Ok(frame)).unwrap();
        for (id, y, writable) in [("words", 5, true), ("code", 35, false)] {
            let (&node, meta) = page
                .host
                .companion()
                .nodes
                .iter()
                .find(|(_, m)| m.test_id.as_deref() == Some(id))
                .unwrap();
            let row = page.host.snapshot().item(node).unwrap().node;
            assert_eq!(
                editable(Kind::of(row.kind), row.flags, Some(meta)),
                writable,
                "{id}"
            );
            for input in [
                Input::MouseDown(5, y, Held::default()),
                Input::MouseUp(5, y, Held::default()),
            ] {
                let message = page.targets().capture(input);
                page.deliver(message, |frame, _| Ok(frame)).unwrap();
            }
            let active = page.forms().active.unwrap();
            assert_eq!(page.host.focus(), Some(node));
            assert_eq!(active.face.field.node, node);
            assert_eq!(active.face.read_only, !writable);
        }
    }

    #[cfg(feature = "surfaces")]
    #[test]
    fn navigation_and_meta_keep_the_extended_scan_code() {
        for (_vk, scan, name) in [
            (36, 0xe047, "Home"),
            (38, 0xe048, "ArrowUp"),
            (33, 0xe049, "PageUp"),
            (37, 0xe04b, "ArrowLeft"),
            (39, 0xe04d, "ArrowRight"),
            (35, 0xe04f, "End"),
            (40, 0xe050, "ArrowDown"),
            (34, 0xe051, "PageDown"),
            (45, 0xe052, "Insert"),
            (46, 0xe053, "Delete"),
            (91, 0xe05b, "MetaLeft"),
        ] {
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                    MapVirtualKeyW, MAPVK_VK_TO_VSC_EX,
                };
                assert_eq!(
                    unsafe { MapVirtualKeyW(_vk, MAPVK_VK_TO_VSC_EX) },
                    scan,
                    "{name}"
                );
            }
            for down in [true, false] {
                let code = |scan| crate::surfaces::physical(key_flags(scan, down)).map(|k| k.0);
                assert_eq!(code(scan), Some(name));
                assert_ne!(code(scan & 255), Some(name));
            }
        }
    }
}
