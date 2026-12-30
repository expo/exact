// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "bots.rs"]
mod bots;
#[path = "cost.rs"]
mod cost;
#[path = "hitscan.rs"]
mod hitscan;
#[path = "movement.rs"]
mod movement;
#[path = "rounds.rs"]
mod rounds;
#[path = "scenarios.rs"]
mod scenarios;
#[path = "weapons.rs"]
mod weapons;
