//! The functions through which Swift reads the largest text size of a control.

const HEADER: &str = "\
typedef struct { uint32_t node, category; } ExactTextSizeLimit;
const ExactTextSizeLimit *exact_revision_text_size_limits(const void *, size_t *);
uint32_t exact_snapshot_text_size_limit(const void *, uint32_t);
";

/// The host with images has a scene of another type, whose functions have names of their own.
pub(super) fn emit(images: bool, header: &mut String, swift: &mut String) {
    if !images {
        return header.push_str(HEADER);
    }
    for name in ["revision_text_size_limits", "snapshot_text_size_limit"] {
        *swift += &format!("let exact_{name} = exact_images_{name}\n");
    }
    *header += &HEADER.replace("exact_", "exact_images_");
}
