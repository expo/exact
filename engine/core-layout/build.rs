//! Compile shrinking text and text size limits only for a plan that declares them.
#[path = "../../plan/build/product.rs"]
#[allow(dead_code)]
mod product;

fn main() {
    product::marked("exact_text_fit", product::code_links::TEXT_FIT);
    product::marked("exact_text_limit", product::code_links::TEXT_SIZE_LIMIT);
}
