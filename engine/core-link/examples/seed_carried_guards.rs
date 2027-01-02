//! A seeded product: the carried plan's emitted links with the admission table's `guards`
//! block selected, which its plan has no guard for. The link-map check must refuse it.
mod fixture;

fixture::product!(
    "products/carried",
    property_mask = BASE.property_mask | exact_core_plan::GUARD_CALLS
);
