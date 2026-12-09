//! A list row rebound to another item (LLP 1078) is, to the person, a new
//! row: a pointer resting on it enters the new item, and a selection in the
//! old one does not stay on the new one's text.
use exact_kernel::ViewId;
use exact_painted::presenter::PainterChoice;
use exact_painted::Presenter;
use exact_plan::Value;

/// A second after it boots, the list's every item is replaced: `ITEMS`
/// items, from 0, then from 1000.
const APP: &str = r##"component App
  state page = 0
  state hovered = -1
  action next
    page = page + 1
  action over(n: number, on: bool)
    hovered = on ? n : (hovered == n ? -1 : hovered)
  task swap mount
    after(1000, next)
  view
    column width=400 height=400 background-color="#ffffff"
      list virtualized=true appearance="none" estimated-item-height=40 width=400 height=400
        for n in range(ITEMS).map(i => page * 1000 + i) key=n
          row testId=`row-${n}` hover=over(n) height=40 align-items="center" gap=16 padding-left=16
            text `Item ${n}` width=120 color="#000000"
            text "tag" testId=`tag-${n}` user-select="text" color="#000000"
"##;

fn boot(items: usize) -> Presenter<()> {
    let plan = contract::compile(&APP.replace("ITEMS", &items.to_string())).unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 400.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.host_mut().runner_mut().set_row_reuse(true);
    p.frame();
    p
}

fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host().kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

/// The timer replaces the items, and `view`, rebound, shows a new one.
fn replace(p: &mut Presenter<()>, view: ViewId) {
    assert!(p.advance(1500.).is_none());
    p.frame();
    assert_eq!(p.host().runner().slot("page"), Some(&Value::Number(1.)));
    let k = p.host().kernel();
    let shown = k
        .node(view)
        .and_then(|n| n.props.str(exact_kernel::PropId::TestId));
    assert!(shown.is_some_and(|t| t.contains("-10")), "{shown:?}");
}

/// One row, rebound where it is: the item it shows under the resting
/// pointer is hovered once the pointer follows the page.
#[test]
fn a_pointer_resting_on_a_rebound_row_enters_its_new_item() {
    let mut p = boot(1);
    let row = id(&p, "row-0");
    p.hover(row).unwrap();
    assert_eq!(p.host().runner().slot("hovered"), Some(&Value::Number(0.)));
    replace(&mut p, row);
    p.follow_pointer();
    assert_eq!(id(&p, "row-1000"), row);
    assert_eq!(
        p.host().runner().slot("hovered"),
        Some(&Value::Number(1000.))
    );
}

#[test]
fn a_selection_in_a_rebound_row_does_not_stay_on_its_new_item() {
    let mut p = boot(100);
    let tag = id(&p, "tag-5");
    let (x, y, w, h) = p.rect_of(tag).unwrap();
    // A drag across the word selects it.
    p.set_pointer_kind(exact_painted::presenter::PointerKind::Mouse);
    p.pointer_down(x + 1., y + h / 2., 0.).unwrap();
    p.pointer_move(x + w / 2., y + h / 2., 16.).unwrap();
    p.pointer_move(x + w - 1., y + h / 2., 32.).unwrap();
    p.pointer_up(x + w - 1., y + h / 2., 48.).unwrap();
    let picture = |p: &mut Presenter<()>, view: ViewId| {
        let (x, y, w, h) = p.rect_of(view).unwrap();
        let frame = p.frame();
        (0..h as u32)
            .flat_map(|dy| (0..w as u32).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| frame.pixel(x as u32 + dx, y as u32 + dy).unwrap().red())
            .collect::<Vec<_>>()
    };
    let other = id(&p, "tag-3");
    assert_ne!(picture(&mut p, tag), picture(&mut p, other), "selected");
    replace(&mut p, tag);
    // The view shows another item's "tag", drawn as any unselected one is.
    assert!(p.host().kernel().node(tag).is_some());
    let other = (1000..1005)
        .map(|n| id(&p, &format!("tag-{n}")))
        .find(|v| *v != tag)
        .unwrap();
    assert_eq!(picture(&mut p, tag), picture(&mut p, other));
}
