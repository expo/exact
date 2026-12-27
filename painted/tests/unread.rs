//! A drawing names what its other fields cannot hold.
mod support;
use exact_painted::read;

fn unread(element: &str) -> Vec<&'static str> {
    let page = support::source(&format!(
        "component Page:\n  view:\n    column width=200 height=200:\n      {element}\n"
    ));
    let read = read(page.snapshot()).unwrap();
    read.display.iter().filter_map(|d| d.unread).collect()
}

#[test]
fn a_drawing_names_the_kinds_it_cannot_hold() {
    let svg = "svg width=20 height=20 viewBox=\"0 0 20 20\":\n        path d=\"M0 0H20V20Z\" fill=\"#ff0000\"";
    for (element, what) in [
        (svg, "a vector"),
        ("iframe src=\"/page/index.html\"", "a web view"),
        ("video src=\"/clip.mp4\" width=20 height=20", "a video"),
    ] {
        assert_eq!(unread(element).first(), Some(&what), "{element}");
    }
    let plain = "column width=20 height=20 background-color=\"#ff0000\" border-radius=4";
    assert_eq!(unread(plain), [""; 0]);
}

#[cfg(exact_native)]
#[test]
fn a_drawing_names_the_effects_it_cannot_hold() {
    for (style, what) in [
        ("opacity=0.5", "an opacity"),
        ("box-shadow=\"0 1px 2px #000000\"", "a shadow"),
        ("translate=\"4px 0\"", "a transform"),
    ] {
        assert_eq!(
            unread(&format!("column width=20 height=20 {style}")),
            [what]
        );
    }
    assert_eq!(unread("column width=20 height=20 opacity=1"), [""; 0]);
}
