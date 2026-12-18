//! LLP 1230 D6. Exercise the full CSS setter and its diagnostics on the
//! authored plan, including declarations outside the native paint tables.

use exact_core_engine::{project_static_snapshot, DevStyleSnapshot, SsrNode};

pub fn project(src: &str) -> DevStyleSnapshot {
    let plan = contract::bake(contract::compile(src).unwrap(), ()).unwrap();
    project_static_snapshot(&plan, &[]).unwrap()
}

pub fn node<'a>(snapshot: &'a DevStyleSnapshot, id: &str) -> SsrNode<'a> {
    snapshot
        .view_node(snapshot.find_views_by_test_id(id)[0])
        .unwrap()
}

pub fn style<'a>(snapshot: &'a DevStyleSnapshot, id: &str) -> &'a exact_kernel_style::StyleProps {
    node(snapshot, id).style
}
