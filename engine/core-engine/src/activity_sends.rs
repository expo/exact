//! The sends of Live Activities on their way to ActivityKit (LLP 1126.001 WP9).
use super::*;
use exact_plan::TypesId;

const SENDS: [&str; 3] = ["startActivity", "updateActivity", "endActivity"];

/// One send. The compiler gives the type of each argument, because the plan declares none.
pub struct ActivitySend {
    pub capability: Capability,
    pub name: &'static str,
    pub args: Vec<(Value, TypesId)>,
}

impl ActivitySend {
    fn new(capability: Capability, name: &'static str, args: &[u8]) -> Option<Self> {
        let Ok(Value::List(args)) = Value::from_bytes(args) else {
            return None;
        };
        let (types, args) = args.split_last()?;
        let types = types.as_str()?.split(',').map(|id| id.parse().map(TypesId));
        let args = args.iter().zip(types);
        let args = args.map(|(arg, ty)| Some((arg.clone(), ty.ok()?)));
        Some(Self {
            capability,
            name,
            args: args.collect::<Option<_>>()?,
        })
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// A test of the app answers the sends itself.
    pub(super) fn issued_activity_sends(&mut self) -> Vec<ActivitySend> {
        let mut sends = Vec::new();
        if self.authored_test() {
            return sends;
        }
        for name in SENDS {
            let session = self.session.as_mut();
            for issued in session.map_or_else(Vec::new, |s| s.take_calls_to(name)) {
                let capability = self.capability(issued.capability);
                sends.extend(ActivitySend::new(capability, name, &issued.call.args));
            }
        }
        sends
    }

    /// The sends that wait for the host. It answers each with `deliver`.
    pub fn take_activity_sends(&mut self) -> Vec<ActivitySend> {
        #[cfg(exact_activities)]
        let mut sends = std::mem::take(&mut self.window.activity_sends);
        #[cfg(not(exact_activities))]
        let mut sends = Vec::new();
        sends.extend(self.issued_activity_sends());
        sends
    }
}
