// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "agent_eval.rs"]
mod agent_eval;
#[path = "charts.rs"]
mod charts;
#[path = "hot_path_parity.rs"]
mod hot_path_parity;
#[path = "math_and_diagram.rs"]
mod math_and_diagram;
#[path = "native_bridge_contract.rs"]
mod native_bridge_contract;
#[path = "notes_assistant_e2e.rs"]
mod notes_assistant_e2e;
#[path = "notes_assistant_live_web.rs"]
mod notes_assistant_live_web;
#[path = "sdui_demo_e2e.rs"]
mod sdui_demo_e2e;
#[path = "web_parity_1222.rs"]
mod web_parity_1222;
#[path = "widgets.rs"]
mod widgets;
