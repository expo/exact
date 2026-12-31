//! The value of a spinbutton that the app draws itself (LLP 1172.001).
use super::{semantics::button_window, *};
use gtk4::{ffi, AccessibleProperty, AccessibleRange};

const APP: &str = r#"component App:
  state boxes = 2
  state most = 9
  action adjust(key: string):
    if key == "ArrowUp":
      boxes = min(most, boxes + 1)
    elif key == "ArrowDown":
      boxes = max(0, boxes - 1)
  action cut:
    most = 5
  view:
    column width=240 height=300:
      ELEMENT role="spinbutton" tabindex=0 keydown=adjust aria-label="Boxes" aria-valuenow=boxes aria-valuemin=0 aria-valuemax=most aria-valuetext=(boxes == 1 ? "1 box" : `${boxes} boxes`) testId="boxes":
        text "Boxes"
      column role="spinbutton" tabindex=0 keydown=adjust aria-label="Bare" aria-valuenow=boxes:
        text "Bare"
      button "Cut" testId="cut" press=cut
"#;

const LEAVES: &str = r#"component App:
  state boxes = 2
  state heard = 0
  state locked = false
  action adjust(key: string):
    if boxes == 3:
      STOP
    boxes = boxes + 1
  action hear(key: string):
    heard = heard + 1
  view:
    column keydown=hear:
      column role="spinbutton" tabindex=0 keydown=adjust aria-label="Boxes" aria-valuenow=boxes testId="boxes" STATE:
        text "Plain"
      text `${boxes} after ${heard}` testId="seen"
      dialog id="full" aria-label="Full":
        text `${boxes} after ${heard}`
"#;

fn reads(w: &Widget, property: AccessibleProperty, expected: f64) -> bool {
    use glib::translate::{IntoGlib, ToGlibPtr};
    // SAFETY: GTK takes a double for these properties and returns an owned message or NULL.
    let message: Option<glib::GString> = unsafe {
        glib::translate::from_glib_full(ffi::gtk_test_accessible_check_property(
            w.upcast_ref::<gtk4::Accessible>().to_glib_none().0,
            property.into_glib(),
            expected,
        ))
    };
    message.is_none()
}

fn says(w: &Widget, expected: &str) -> bool {
    use glib::translate::{IntoGlib, ToGlibPtr};
    let expected = std::ffi::CString::new(expected).unwrap();
    // SAFETY: GTK takes a string for this property and returns an owned message or NULL.
    let message: Option<glib::GString> = unsafe {
        glib::translate::from_glib_full(ffi::gtk_test_accessible_check_property(
            w.upcast_ref::<gtk4::Accessible>().to_glib_none().0,
            AccessibleProperty::ValueText.into_glib(),
            expected.as_ptr(),
        ))
    };
    message.is_none()
}

/// A box, a row and a fading one, since each is a class of its own.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn an_own_spinbutton_has_the_value_of_the_app() {
    for element in ["column", "row", "column opacity=0.5", "row opacity=0.5"] {
        let plan = contract::compile(&APP.replace("ELEMENT", element)).unwrap();
        exact_linux_api::describe(tempfile::tempdir().unwrap().path(), &plan, false).unwrap();
        let host = Host::boot(plan, "/", (), (), (240, 300)).unwrap();
        let (boxes, cut) = (target(&host, "boxes"), target(&host, "cut"));
        let frames = replies(
            host,
            [
                Action::Presented(1),
                Action::Spin(boxes, 4.),
                // The first key makes a frame. The others wait for the display and share one.
                Action::Presented(2),
                Action::Presented(3),
                Action::Press(cut),
                Action::Presented(4),
                // Past the end, the app stops at its own limit.
                Action::Spin(boxes, 8.),
                Action::Presented(5),
                Action::Spin(boxes, 1.),
                Action::Presented(6),
                Action::Presented(7),
                Action::End,
            ],
        );
        let expected = [
            (2., 9.),
            (3., 9.),
            (4., 9.),
            (4., 5.),
            (5., 5.),
            (4., 5.),
            (1., 5.),
        ];
        assert_eq!(frames.len(), expected.len(), "{element}");
        let (tx, asked) = mpsc::channel();
        let mut state = button_window(tx);
        state.window.present();
        for (frame, (now, most)) in frames.into_iter().zip(expected) {
            let find = |name: &str| {
                frame
                    .controls
                    .iter()
                    .find(|c| c.name == name)
                    .unwrap()
                    .target
            };
            let (boxes, bare) = (find("Boxes"), find("Bare"));
            state.present(frame).unwrap();
            let widget = |t| state.widgets[&t].widget.clone();
            let (spin, bare) = (widget(boxes), widget(bare));
            assert_eq!(spin.accessible_role(), gtk4::AccessibleRole::SpinButton);
            assert!(reads(&spin, AccessibleProperty::ValueNow, now), "{now}");
            assert!(reads(&spin, AccessibleProperty::ValueMin, 0.));
            assert!(reads(&spin, AccessibleProperty::ValueMax, most), "{most}");
            let text = if now == 1. {
                "1 box".into()
            } else {
                format!("{now} boxes")
            };
            assert!(says(&spin, &text), "{text}");
            // Without words the number is the text, and without limits there is no end.
            assert!(says(&bare, &now.to_string()));
            assert!(reads(&bare, AccessibleProperty::ValueMax, f64::MAX));

            assert!(ask(&spin, 3.) && !ask(&spin, f64::NAN));
            spin.set_sensitive(false);
            assert!(!ask(&spin, 3.));
            spin.set_sensitive(true);
            let sent: Vec<_> = asked.try_iter().collect();
            assert!(matches!(sent[..], [Action::Spin(t, to)] if t == boxes && to == 3.));
        }
        state.window.destroy();
    }
}

/// The app can take the element away with a key while the frame of an earlier key waits.
#[test]
fn an_own_spinbutton_that_the_app_takes_away_gets_no_more_keys() {
    for (stop, state) in [
        ("locked = true", "inert=locked"),
        ("locked = true", "disabled=locked"),
        ("locked = true", "display=(locked ? \"none\" : \"flex\")"),
        ("showModal(\"full\")", ""),
    ] {
        let source = LEAVES
            .replace("STOP", stop)
            .replace(" STATE", &format!(" {state}"));
        let plan = contract::compile(&source).unwrap();
        let host = Host::boot(plan, "/", (), (), (240, 300)).unwrap();
        let boxes = target(&host, "boxes");
        let frames = replies(
            host,
            [
                Action::Presented(1),
                Action::Spin(boxes, 8.),
                Action::Presented(2),
                Action::Presented(3),
                Action::End,
            ],
        );
        let last = frames.last().unwrap();
        let seen: Vec<_> = last.controls.iter().map(|c| &*c.title).collect();
        assert!(seen.contains(&"4 after 0"), "{stop} {state}: {seen:?}");
    }
}

/// GTK calls this when a client of AT-SPI sets the value.
fn ask(w: &Widget, to: f64) -> bool {
    use glib::translate::ToGlibPtr;
    let range = w.dynamic_cast_ref::<AccessibleRange>().unwrap();
    let table = range.interface::<AccessibleRange>().unwrap();
    // SAFETY: GTK fills in the method of a class that has none, and the widget is of this class.
    unsafe { table.as_ref().set_current_value.unwrap()(range.to_glib_none().0, to) != 0 }
}
