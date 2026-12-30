// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "footprints_and_certify.rs"]
mod footprints_and_certify;
#[path = "guards.rs"]
mod guards;
#[path = "id_and_enum.rs"]
mod id_and_enum;
#[path = "protocol_double.rs"]
mod protocol_double;
#[path = "readings.rs"]
mod readings;
#[path = "s4_protocol_validate_scene.rs"]
mod s4_protocol_validate_scene;
#[path = "script_http.rs"]
mod script_http;
#[path = "script_secrets.rs"]
mod script_secrets;
#[path = "served.rs"]
mod served;
#[path = "verify.rs"]
mod verify;
