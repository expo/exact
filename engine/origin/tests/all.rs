// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "device_graph.rs"]
mod device_graph;
#[path = "origin.rs"]
mod origin;
#[path = "origin_answers.rs"]
mod origin_answers;
#[path = "origin_arguments.rs"]
mod origin_arguments;
#[path = "origin_cost.rs"]
mod origin_cost;
#[path = "origin_model.rs"]
mod origin_model;
#[path = "origin_outcomes.rs"]
mod origin_outcomes;
#[path = "origin_queue.rs"]
mod origin_queue;
#[path = "origin_repairs.rs"]
mod origin_repairs;
#[path = "origin_scenarios.rs"]
mod origin_scenarios;
#[path = "origin_stores.rs"]
mod origin_stores;
#[path = "served_forms.rs"]
mod served_forms;
#[path = "served_paging.rs"]
mod served_paging;
