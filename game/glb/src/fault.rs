/// A refusal, before it is placed in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// `A-missing`, `A-kind`, `A-collision`, `A-setting`, `A-fact`, `A-decode`,
    /// `A-layout`, `A-budget`, `A-model-budget`, `A-syntax`, `A-rect`.
    pub id: &'static str,
    pub message: String,
    pub nearest: Option<String>,
    pub fix: String,
}

impl Fault {
    pub fn new(id: &'static str, message: String, fix: &str) -> Fault {
        let (nearest, fix) = (None, fix.into());
        Fault {
            id,
            message,
            nearest,
            fix,
        }
    }
}
