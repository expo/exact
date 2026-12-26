//! An element that takes the name of another moves in from where that one was (LLP 1013.000).
use super::*;

/// Cards of 100 by 80 in a list 400 high. Each opens a page with a picture of 390 by 200. One
/// screen has a box in two sizes, and another has elements that must not fly.
const CARDS: &str = r##"
routes nav:
  home "/"
  photo "/photo/:id"
  box "/box"
  still "/still"
  again "/again"

component App:
  state large = false
  state draft = ""
  action type(value: string):
    draft = value
  action show(id: number):
    nav = push(nav, path("photo", `${id}`))
  action again:
    nav = push(nav, "/again")
  action open:
    nav = push(nav, "/box")
  action rest:
    nav = push(nav, "/still")
  action flip:
    large = !large
  view:
    column width="100%" height="100%" navigationBack="back":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` position="absolute" inset=0:
          if e.name == "home":
            scroll height=400 testId="list":
              for n in range(9) key=n:
                button press=show(n) testId=`card-${n}` width=100 height=80 sharedElement=`photo-${n}` border-radius=10 background-color="#ff0000":
                  text `${n}`
            button press=open testId="open":
              text "Box"
            button press=rest testId="still":
              text "Still"
          elif e.name == "photo":
            column testId="photo" width="100%" height=200 sharedElement=`photo-${e.params.id}` background-color="#0000ff"
            button press=again testId="again":
              text `Photo ${e.params.id}`
          elif e.name == "again":
            column testId="photo" width="100%" height=200 sharedElement="photo-2" background-color="#0000ff"
          elif e.name == "still":
            button press=flip testId="flip" height=50:
              text "Flip"
            box testId="tag" width=100 height=50 sharedElement=(large ? "" : "tag") background-color="#ff0000"
            if large:
              box width=50 height=50 sharedElement="twin" background-color="#0000ff"
              box width=50 height=50 sharedElement="twin" background-color="#0000ff"
              box width=50 height=50 sharedElement="form" background-color="#0000ff":
                input value=draft input=type aria-label="Draft" width=40 height=20
              box testId="tagged" width=200 height=50 sharedElement="tag" background-color="#0000ff"
            else:
              box width=100 height=50 sharedElement="twin" background-color="#ff0000"
              box width=100 height=50 sharedElement="form" background-color="#ff0000"
          elif large:
            button press=flip testId="box" width=300 height=300 sharedElement="box" background-color="#0000ff":
              text "Large"
          else:
            button press=flip testId="box" width=100 height=100 sharedElement="box" background-color="#ff0000":
              text "Small"
"##;

/// What a person does, and the change that it makes.
fn steps(source: &str) -> Vec<(&'static str, Mirror, Vec<u8>)> {
    let mut session = boot_session(source);
    let mut mirror = Mirror::default();
    let mut now = 0;
    [
        "start", "card-2", "back", "card-2", "back", "card-1", "back", "card-2", "again", "back",
        "back", "card-2", "back", "card-2", "back", "card-0", "back", "still", "flip", "flip",
        "back", "open", "box", "box", "back", "card-3", "back",
    ]
    .into_iter()
    .map(|step| {
        now += 10;
        match step {
            "start" => {}
            "back" => assert!(session.back(now)),
            _ => {
                let id = mirror.by_test_id(step).expect(step);
                let generation = mirror.nodes[&id].generation;
                assert!(
                    session.press(mirror.revision, id, generation, now),
                    "{step}"
                );
            }
        }
        let delta = session.take_and_acknowledge_delta().expect(step);
        assert_eq!(session.last_error(), "", "{step}");
        mirror.apply(&delta);
        (step, mirror.clone(), delta)
    })
    .collect()
}

#[test]
fn an_element_sends_the_name_that_it_shares() {
    let steps = steps(CARDS);
    let names = |mirror: &Mirror, test_id: &str| {
        mirror
            .by_test_id(test_id)
            .map(|id| mirror.nodes[&id].shared_element.clone())
    };
    let (_, start, _) = &steps[0];
    assert_eq!(names(start, "card-2").as_deref(), Some("photo-2"));
    assert_eq!(names(start, "open").as_deref(), Some(""));
    let (_, photo, _) = &steps[1];
    assert_eq!(names(photo, "photo").as_deref(), Some("photo-2"));
    let (_, flipped, _) = steps.iter().find(|(step, ..)| *step == "flip").unwrap();
    assert_eq!(names(flipped, "tag").as_deref(), Some(""));
    assert_eq!(names(flipped, "tagged").as_deref(), Some("tag"));
}

/// The changes as `SharedElementsTest` reads them.
pub(super) fn fixture() -> Vec<u8> {
    let mut out = Vec::new();
    for (step, _, delta) in steps(CARDS) {
        for bytes in [step.as_bytes(), &delta] {
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
    out
}
