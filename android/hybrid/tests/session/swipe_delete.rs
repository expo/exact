//! The Delete of a row with `delete=` on Android: its colours, its place and the action that
//! TalkBack offers (LLP 1263.004).
use super::swipe_toggle::{app, App, CARDS, GROUPED, PLAIN};

/// The WCAG contrast of two opaque ARGB colours.
#[cfg(exact_dynamic_colours)]
fn contrast(a: u32, b: u32) -> f64 {
    let luminance = |argb: u32| {
        let part = |shift: u32| {
            let c = f64::from((argb >> shift) & 0xff) / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The error colours are Material's own, which a palette without a wallpaper has.
#[cfg(exact_dynamic_colours)]
#[test]
fn delete_is_readable_in_both_schemes() {
    for list in [GROUPED, PLAIN, CARDS] {
        for (dark, ink, fill) in [
            (false, 0xffff_ffff, 0xffb3_261e),
            (true, 0xff60_1410, 0xfff2_b8b5),
        ] {
            let mut app = App::boot(&app(list, ""), dark);
            app.set_error(0xffb3_261e, 0xfff2_b8b5);
            let delete = app.scene.by_test_id("row-a-delete").unwrap();
            let words = app.scene.nodes[&delete].children[0];
            let shown = (
                app.scene.nodes[&words].text_color,
                app.scene.nodes[&delete].background,
            );
            assert_eq!(shown, (ink, fill), "{list}, dark {dark}");
            assert!(contrast(shown.0, shown.1) >= 4.5, "{list}, dark {dark}");
        }
    }
}

#[test]
fn delete_stands_inside_the_travel_of_its_row_in_both_directions() {
    for list in [GROUPED, PLAIN, CARDS] {
        for direction in ["ltr", "rtl"] {
            let source = app(list, "").replace(
                "height=\"100%\":",
                &format!("height=\"100%\" direction=\"{direction}\":"),
            );
            let app = App::new(&source);
            let (row, content, travel) = app.swipe("a");
            let delete = app.scene.by_test_id("row-a-delete").unwrap();
            let [x, _, width, _] = app.scene.nodes[&delete].frame;
            let across = app.scene.nodes[&app.scene.by_test_id("row-a").unwrap()].frame[2];
            let port = app.scene.nodes[&row].frame[2];
            // Delete shows at one end of the travel, and stands beside the content.
            let (shown, beside) = match direction {
                "ltr" => (travel, x >= content + across - 0.02),
                _ => (0., x + width <= content + 0.02),
            };
            assert!(
                x >= shown - 0.02 && x + width <= shown + port + 0.02,
                "{list}, {direction}: {x} and {width} at {shown}"
            );
            assert!(
                travel > 0. && beside,
                "{list}, {direction}: {x} beside {content}"
            );
        }
    }
}

#[cfg(exact_native)]
#[test]
fn a_closed_row_offers_its_own_delete() {
    for list in [GROUPED, PLAIN, CARDS] {
        let mut app = App::new(&app(list, ""));
        let delete = |app: &App, item| {
            let id = app.scene.by_test_id(&format!("row-{item}-delete"));
            id.unwrap()
        };
        let mut offers = 0;
        for item in ["a", "b", "c"] {
            let (row, ..) = app.swipe(item);
            assert_eq!(app.scene.nodes[&row].row_actions, [delete(&app, item)]);
            offers += 1;
        }
        let marked = app.scene.nodes.values();
        let marked = marked.filter(|n| !n.row_actions.is_empty()).count();
        assert_eq!(marked, offers, "{list}");

        // The second row is closed when the action presses its Delete.
        let button = delete(&app, "b");
        let generation = app.scene.nodes[&button].generation;
        assert!(app.press(button, generation));
        let shown = ["a", "b", "c"].map(|i| app.scene.by_test_id(&format!("row-{i}")).is_some());
        assert_eq!(shown, [true, false, true], "{list}");
        assert!(!app.press(button, generation), "a second press");
        assert!(app.scene.by_test_id("row-a").is_some() && app.scene.by_test_id("row-c").is_some());
    }
}
