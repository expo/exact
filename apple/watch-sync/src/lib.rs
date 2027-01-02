//! Secret sync from an iPhone to its watch app (LLP 1126.002 D8), as pure decisions that the
//! hosts perform: the phone numbers each sealed snapshot, and the watch imports it in journaled
//! steps. Each side is a function of its saved state and one event.
pub mod import;

#[cfg(test)]
mod import_tests;
