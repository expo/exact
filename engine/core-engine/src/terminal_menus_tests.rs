use super::*;

fn menu(root: u32, rtl: bool) -> Binding {
    let at = |node| Occurrence {
        node,
        generation: 1,
        visit: None,
        surface: None,
    };
    Binding {
        opener: at(1),
        root: at(root),
        area: Default::default(),
        rtl,
        hide: false,
        anchor: None,
        name: "menu".into(),
        site: 1,
        parent: None,
        label: Default::default(),
        command: None,
    }
}

#[test]
fn a_menu_that_only_turns_is_the_menu_already_shown() {
    let mut shown = [menu(2, false)];
    assert!(turn(&mut shown, &[menu(2, true)]));
    assert!(shown == [menu(2, true)]);
    assert!(!turn(&mut shown, &[menu(2, true)]));
    turn(&mut shown, &[menu(3, true)]);
    assert!(shown != [menu(3, true)]);
    // One menu may close under another, which then has a new depth.
    let mut shown = [menu(2, false), menu(3, false)];
    assert!(turn(&mut shown, &[menu(3, true)]));
    assert!(shown == [menu(2, false), menu(3, true)]);
}

#[test]
fn an_automatic_layer_closes_those_that_do_not_lead_to_it() {
    let manual = |root| root == 3;
    let within = |root, parent| Binding {
        parent: Some(parent),
        ..menu(root, false)
    };
    let open = |bindings: &[Binding]| {
        let mut menus = Menus::default();
        for binding in bindings {
            assert!(menus.activate_with(binding.clone(), manual));
        }
        let stack = menus.stack.iter().map(|b| b.root.node);
        stack.collect::<Vec<_>>()
    };
    let [auto, kept] = [menu(2, false), menu(3, false)];
    assert_eq!(open(&[auto.clone(), kept.clone(), within(4, 3)]), [3, 4]);
    // The manual panel itself opened from the automatic one.
    assert_eq!(open(&[auto, within(3, 2), within(4, 3)]), [2, 3, 4]);
    assert_eq!(open(&[kept, within(4, 3), within(5, 3)]), [3, 5]);
}
