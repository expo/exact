//! `Count` in a link of a grouped list, as the number in libadwaita's sidebar (LLP 1084).
use super::*;

const TITLE: &str = "Notes about the garden and all that grows in it";

#[test]
fn a_count_is_a_sidebar_badge_that_keeps_its_digits_and_leaves_at_zero() {
    let source = format!(
        r#"use Count from "exact:content"
component App:
  state unread = 128
  action read:
    unread = unread == 128 ? 7 : 0
  view:
    column width=240 height=400:
      button "Read" press=read testId="read"
      list listStyle="inset-grouped" flex=1:
        section:
          link href="https://example.com/notes" testId="notes":
            text "{TITLE}"
            Count(value=unread)
"#
    );
    let plan = lines::plan(&source);
    let links = api::window_links(&plan);
    let host: Host = Host::boot_product(plan, "/", (), (), (240, 400), links).unwrap();
    let read = target(&host, "read");
    let events = [
        Action::Presented(1),
        Action::Press(read),
        Action::Presented(2),
        Action::Press(read),
        Action::Presented(3),
        Action::End,
    ];
    let frames = replies(host, events);
    assert_eq!(frames.len(), 3);
    for (frame, digits) in frames.iter().zip(["128", "7", ""]) {
        let mut all = frame.controls.iter();
        let row = all.find(|c| c.meta.test_id.as_deref() == Some("notes"));
        let row = row.unwrap();
        assert_eq!(row.name, format!("{TITLE} {digits}").trim());
        let parts: Vec<_> = (frame.controls.iter())
            .filter(|c| c.parent == Some(row.target))
            .collect();
        // The row draws its chevron itself.
        let [title, badge] = parts.as_slice() else {
            assert_eq!((parts.len(), digits), (1, ""));
            continue;
        };
        assert_eq!(badge.title, digits);
        assert!(title.rect.x + title.rect.w <= badge.rect.x);
        let paint = badge.background.unwrap();
        let fill = [paint.background_light, paint.background_dark];
        assert_eq!(fill, [0x00000652, 0xffffff66]);
        assert!(paint.top_left_x * 2. >= badge.rect.h as f32);
        // One digit is a circle, and more digits widen it.
        let wider = badge.rect.w - badge.rect.h;
        assert_eq!(wider > 1, digits.len() > 1, "{:?}", badge.rect);
    }
}
