use exact_engine_api::{CallFailure, CallFailureKind, Reply};
use exact_plan::Value;

pub struct Store;

impl Store {
    pub fn open(_: std::path::PathBuf) -> Result<Self, String> {
        Ok(Self)
    }

    pub fn call(&mut self, _: &str, args: &[u8]) -> Reply {
        let Value::List(values) = Value::from_bytes(args).unwrap() else {
            panic!()
        };
        let draft = values[0].as_str().unwrap();
        if draft == "Wait" {
            let start = std::time::Instant::now();
            while !std::path::Path::new("release").exists() {
                assert!(start.elapsed().as_secs() < 30);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        if draft == "Draft" {
            std::fs::write("saved", draft).unwrap();
            Reply::Called(Ok(Value::Bool(true).to_bytes()))
        } else {
            Reply::Called(Err(CallFailure::new(
                CallFailureKind::BadArguments,
                "Rejected",
            )))
        }
    }
}
