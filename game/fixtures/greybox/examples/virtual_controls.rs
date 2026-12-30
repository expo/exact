//! Grey Box's page with author-mapped fingers alongside the original stick, and a
//! shake that its bindings may name.
#![forbid(unsafe_code)]
pub use exact_game_greybox::*;
#[cfg(target_arch = "wasm32")]
exact_game_web::export_virtual_controls!();
#[cfg(target_arch = "wasm32")]
exact_game_web::export_shake!();
