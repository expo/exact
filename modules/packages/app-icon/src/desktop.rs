use host::{Context, Fields, Json, Package, Service};

struct FixedIcon;

impl Service for FixedIcon {
    fn invoke(&mut self, _: &Context, operation: &str, _: &Fields) -> Result<Json, String> {
        match operation {
            "appIcon" => {
                let mut state = Json::default();
                state["available"] = false.into();
                state["icon"] = Json::Null;
                state["icons"] = Json::Array(Vec::new());
                Ok(state)
            }
            "setAppIcon" => Err("Alternate icons are unavailable on this desktop.".into()),
            _ => Err(format!("Unknown app icon operation {operation}")),
        }
    }
}

pub fn package(schema: &[u8]) -> Result<Package, String> {
    Package::linked(schema, || Box::new(FixedIcon))
}
