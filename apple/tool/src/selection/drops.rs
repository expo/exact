use super::native_property;
pub use exact_apple_stamp::drag_files::drag_files;
use exact_core_plan::BindingKey;
use exact_plan::{EventKind, Plan};
use exact_schema::PropId;

pub(crate) fn unlinked_file_drops(plan: &Plan) -> Option<(&'static str, &'static str)> {
    file_drops(plan).then_some((
        "dropAccept",
        "Use dropAccept=\"x-exact/file\" in a standalone UIKit app without Canvas or an origin collection, or remove the file target.",
    ))
}

pub fn file_drops(plan: &Plan) -> bool {
    plan.bindings.iter().any(|binding| {
        binding.is_prop(PropId::DropAccept)
            && binding
                .direct_text(plan)
                .is_some_and(exact_core_plan::file_drop_filter)
    })
}

pub fn local_drops(plan: &Plan) -> bool {
    use EventKind::{Dragenter, Dragleave, Dragover, Drop};
    native_property(plan, &[PropId::TransferType])
        && (native_property(plan, &[PropId::DropAccept])
            || plan
                .handlers
                .iter()
                .any(|h| matches!(h.event, Drop | Dragenter | Dragover | Dragleave)))
}

pub fn link_moves(plan: &Plan) -> bool {
    native_property(plan, &[PropId::TransferEffect])
}

pub fn drag_results(plan: &Plan) -> bool {
    plan.takes_event_record(EventKind::Dragend, 0)
}

pub fn drag_links(plan: &Plan) -> bool {
    native_property(
        plan,
        &[
            PropId::TransferText,
            PropId::TransferType,
            PropId::TransferFiles,
        ],
    )
}

pub fn drag_assets(plan: &Plan) -> bool {
    native_property(plan, &[PropId::TransferPictures, PropId::TransferFiles])
}
