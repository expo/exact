#[path = "button_core.rs"]
mod button_core;
use exact_scene::{flag, Label, Role, Snapshot, Text};

pub const PRESSES: [&str; 8] = [
    "btn-a",
    "btn-a",
    "btn-c",
    "toggle-load-a",
    "btn-b",
    "toggle-show-b",
    "toggle-show-b",
    "toggle-load-a",
];

#[derive(Debug, PartialEq)]
pub struct Node {
    role: Option<Role>,
    label: String,
    text: String,
    disabled: bool,
    children: Vec<Node>,
}

pub fn frame(scene: &Snapshot) -> Vec<Node> {
    fn read(scene: &Snapshot, id: u32) -> Node {
        let item = scene.item(id).unwrap();
        Node {
            role: scene.role(id),
            label: scene
                .row::<Label>(id)
                .map(|(_, s)| s.clone())
                .unwrap_or_default(),
            text: scene
                .row::<Text>(id)
                .map(|(_, s)| s.clone())
                .unwrap_or_default(),
            disabled: item.node.flags & flag::DISABLED != 0,
            children: item.children.iter().map(|&c| read(scene, c)).collect(),
        }
    }
    scene.roots().iter().map(|&id| read(scene, id)).collect()
}

fn find<'a>(nodes: &'a [Node], name: &str) -> Option<&'a Node> {
    nodes.iter().find_map(|n| {
        if n.label == name || n.text == name {
            Some(n)
        } else {
            find(&n.children, name)
        }
    })
}

pub fn check(hosts: &[&str], run: impl Fn(&exact_plan::Plan) -> Vec<Vec<Node>>) {
    let plans = button_core::plans(false, false);
    for host in hosts {
        for plan in &plans {
            contract::check_plan_target(plan, host, None, std::path::Path::new("app.contract"))
                .unwrap();
        }
        let diagnostics = plans.each_ref().map(|p| {
            contract::unheeded_uses(p, host)
                .into_iter()
                .map(|(_, msg)| msg)
                .collect::<Vec<_>>()
        });
        assert_eq!(diagnostics[0], diagnostics[1], "{host}");
    }
    let [framed, inline] = plans.each_ref().map(run);
    assert_eq!(framed.len(), inline.len());
    for (step, (tree, expected)) in framed.iter().zip(&inline).enumerate() {
        assert_eq!(tree, expected, "frame {step}");
        let loading = (4..8).contains(&step);
        let a = find(tree, "Alpha").unwrap();
        assert_eq!(a.role, Some(Role::Button));
        assert_eq!(a.disabled, loading);
        assert!(find(&a.children, "SlotA").is_some());
        assert!(find(&a.children, if step == 1 { "D:B" } else { "U:B" }).is_some());
        let loader = find(&a.children, "Loading");
        assert_eq!(loader.is_some(), loading);
        if let Some(loader) = loader {
            assert_eq!(loader.role, Some(Role::Progressbar));
            assert!(find(&loader.children, "L:24:100").is_some());
        }
        let b = find(tree, "Beta");
        assert_eq!(b.is_some(), step != 6);
        if let Some(b) = b {
            assert!(!b.disabled);
            assert!(find(&b.children, "SlotB").is_some());
            assert!(find(&b.children, if step == 5 { "D:B" } else { "U:B" }).is_some());
        }
    }
    assert!(find(&framed[1], "A:1 B:0 A;").is_some());
    assert!(find(&framed[5], "A:3 B:1 A;A;A;B;").is_some());
}
