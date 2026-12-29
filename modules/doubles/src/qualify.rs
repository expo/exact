//! Which doubles may stand for a package's protocol in a receipt (LLP 1196 D4).
use crate::{compare_door_traces, L1Reducer, L1SessionHost, ProtocolAssumption};
use exact_module_door::lease::HostCoordinatorRegistry;
use exact_module_door::{Binding, CallOrigin, ModuleDoor};
use exact_module_schema::{digest::target_schema_digest, local, ModuleKind, ModuleSchema, Target};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// A call and the reply that the package's contract gives it, written down apart from the double.
#[derive(Clone, Debug)]
pub struct RecordedCall {
    pub operation: String,
    pub args: BTreeMap<String, Json>,
    pub reply: Result<Json, String>,
}

/// Properties sent to a passive view and independently recorded at its native mount.
#[derive(Clone, Debug)]
pub struct RecordedMount {
    pub view: String,
    pub sent: BTreeMap<String, Json>,
    pub received: BTreeMap<String, Json>,
}

/// A double that matched the recorded calls or mounts of its package.
#[derive(Clone, Debug)]
pub struct QualifiedDouble {
    pub(crate) assumption: ProtocolAssumption,
    operations: BTreeSet<String>,
    mounts: Option<Box<MountedSlices>>,
}

impl QualifiedDouble {
    pub fn package_id(&self) -> &str {
        &self.assumption.package_id
    }

    pub(crate) fn matches_app(&self, app: &std::path::Path, platform: Option<&str>) -> bool {
        let Some(mounts) = &self.mounts else {
            return true;
        };
        if platform.is_some_and(|name| name != mounts.target.as_str()) {
            return false;
        }
        local::load(app, self.package_id(), mounts.target).is_ok_and(|schema| {
            mounts.digests.iter().all(|(slice, digest)| {
                target_schema_digest(&schema, &mounts.provider, slice, mounts.target)
                    .is_ok_and(|current| current == *digest)
            })
        })
    }

    /// Whether the fixture covered the operation or compiled view tag.
    pub fn covers(&self, operation: &str) -> bool {
        self.operations.contains(operation)
    }
}

/// Runs the `fixture`'s calls through one session of `reducer` and one of the fixture, each
/// behind a door that `open` makes. Every reply and both door traces must agree. An operation
/// is covered once the fixture has its success and, if it declares errors, a refusal with one of
/// them; at least one must be.
pub fn qualify_double<R: L1Reducer>(
    schema: &ModuleSchema,
    provider: &str,
    reducer: R,
    fixture: &[RecordedCall],
    open: impl Fn(Binding) -> ModuleDoor,
) -> Result<QualifiedDouble, String> {
    qualify_double_with_views(schema, provider, reducer, fixture, &[], open)
}

/// Checks calls as [`qualify_double`] does. For mounts, `open` must bind the double
/// and fixture to the same provider and target. Compare each declared property with
/// what the provider received. This covers only the mount of a local view without
/// a slot, commands, events or grants. It says nothing about rendered pixels.
pub fn qualify_double_with_views<R: L1Reducer>(
    schema: &ModuleSchema,
    provider: &str,
    reducer: R,
    fixture: &[RecordedCall],
    mounts: &[RecordedMount],
    open: impl Fn(Binding) -> ModuleDoor,
) -> Result<QualifiedDouble, String> {
    qualify_sessions_with_views(schema, provider, reducer, &[fixture], mounts, open)
}

/// Replay independent recordings of one reducer on one target. Each starts at the
/// reducer's initial state with fresh doors. A success and a declared refusal may
/// come from different sessions, but every reply and trace must match.
pub fn qualify_sessions<R: L1Reducer>(
    schema: &ModuleSchema,
    provider: &str,
    reducer: R,
    sessions: &[&[RecordedCall]],
    open: impl Fn(Binding) -> ModuleDoor,
) -> Result<QualifiedDouble, String> {
    qualify_sessions_with_views(schema, provider, reducer, sessions, &[], open)
}

/// Check independent call recordings and passive mounts together. The first
/// session supplies the doors for the mounts. All sessions share one target.
pub fn qualify_sessions_with_views<R: L1Reducer>(
    schema: &ModuleSchema,
    provider: &str,
    mut reducer: R,
    sessions: &[&[RecordedCall]],
    mounts: &[RecordedMount],
    open: impl Fn(Binding) -> ModuleDoor,
) -> Result<QualifiedDouble, String> {
    let package = &schema.package_id;
    let mut evidence = Evidence::default();
    let mut target = None;
    let mut operations = BTreeSet::new();
    let mut mounted = None;
    for (index, fixture) in sessions.iter().enumerate() {
        let double = open(Binding::Double);
        let reference = open(Binding::Fixture);
        let expected = *target.get_or_insert(double.target);
        for (door, binding) in [(&double, Binding::Double), (&reference, Binding::Fixture)] {
            if door.target != expected
                || !door
                    .binding_of(package)
                    .is_some_and(|b| b.provider == provider && b.binding == binding)
            {
                return Err(format!(
                    "session {index} changed the target, provider or binding of `{package}`"
                ));
            }
        }
        if index == 0 && !mounts.is_empty() {
            mounted = Some(Box::new(MountedSlices::qualify(
                schema,
                provider,
                mounts,
                &double,
                &reference,
                &mut operations,
            )?));
        }
        let mut host = L1SessionHost::new(package, provider, Binding::Double, reducer);
        replay(schema, &mut host, fixture, double, reference, &mut evidence).map_err(|why| {
            if sessions.len() == 1 {
                why
            } else {
                format!("session {index}, {why}")
            }
        })?;
        reducer = host.reducer;
    }
    let Evidence { succeeded, refused } = evidence;
    operations.extend(
        (schema.operations.iter())
            .filter(|op| succeeded.contains(&*op.name))
            .filter(|op| op.errors.is_empty() || refused.contains(&*op.name))
            .map(|op| op.name.clone()),
    );
    if operations.is_empty() {
        return Err(format!(
            "the fixture of `{package}` has no operation with both a success and a refusal"
        ));
    }
    Ok(QualifiedDouble {
        assumption: ProtocolAssumption {
            package_id: package.clone(),
            version: schema.version.clone(),
            binding: Binding::Double,
        },
        operations,
        mounts: mounted,
    })
}

#[derive(Default)]
struct Evidence<'a> {
    succeeded: BTreeSet<&'a str>,
    refused: BTreeSet<&'a str>,
}

fn replay<'a, R: L1Reducer>(
    schema: &ModuleSchema,
    double: &mut L1SessionHost<R>,
    fixture: &'a [RecordedCall],
    mut double_door: ModuleDoor,
    mut fixture_door: ModuleDoor,
    evidence: &mut Evidence<'a>,
) -> Result<(), String> {
    let package = &schema.package_id;
    let Evidence { succeeded, refused } = evidence;
    let gesture = (CallOrigin::UserGesture, true, true);
    let (owner, (origin, activation, foreground)) = (1, gesture);
    let mut double_coords = HostCoordinatorRegistry::default();
    let mut fixture_coords = HostCoordinatorRegistry::default();
    let declares = |operation: &str, code: &String| {
        (schema.operations.iter()).any(|op| op.name == operation && op.errors.contains(code))
    };
    for (index, call) in fixture.iter().enumerate() {
        let operation = &*call.operation;
        let failed = |why: String| format!("call {index}, `{operation}`: {why}");
        let (context, _) = double
            .call(
                &mut double_door,
                &mut double_coords,
                operation,
                call.args.clone(),
                owner,
                origin,
                activation,
                foreground,
                None,
            )
            .map_err(|error| failed(format!("the double refused it: {error:?}")))?;
        let (recorded, _) = fixture_door
            .admit_call(
                &mut fixture_coords,
                package,
                operation,
                &call.args,
                owner,
                origin,
                activation,
                foreground,
                false,
                None,
                None,
            )
            .map_err(|error| failed(format!("the fixture's door refused it: {error:?}")))?;
        fixture_door
            .deliver_reply(&mut fixture_coords, recorded.request_id, &call.reply)
            .map_err(|error| failed(format!("the recorded reply is refused: {error:?}")))?;
        let reply = double.completed_replies.get(&context.request_id);
        if reply != Some(&call.reply) {
            return Err(failed(format!(
                "the double answers {reply:?}, the fixture {:?}",
                call.reply
            )));
        }
        match &call.reply {
            Ok(_) => succeeded.insert(operation),
            Err(code) if declares(operation, code) => refused.insert(operation),
            Err(code) => {
                return Err(failed(format!(
                    "the package declares no error `{code}` for it"
                )))
            }
        };
    }
    compare_door_traces(double_door.trace(), fixture_door.trace())
}

// Local modules share a version number. A tag can survive a change to its protocol.
#[derive(Clone, Debug)]
struct MountedSlices {
    target: Target,
    provider: String,
    digests: BTreeMap<String, String>,
}

impl MountedSlices {
    fn qualify(
        schema: &ModuleSchema,
        provider: &str,
        mounts: &[RecordedMount],
        double: &ModuleDoor,
        fixture: &ModuleDoor,
        operations: &mut BTreeSet<String>,
    ) -> Result<Self, String> {
        let package = &schema.package_id;
        if schema.kind != ModuleKind::AppLocal {
            return Err(format!(
                "expected a local module for recorded mounts of `{package}`"
            ));
        }
        let target = fixture.target;
        let mut digests = BTreeMap::new();
        for mount in mounts {
            let name = &mount.view;
            let view = schema
                .views
                .iter()
                .find(|v| v.name == *name)
                .ok_or_else(|| format!("unknown view `{name}` in `{package}`"))?;
            let slice = &view.slice;
            if view.slot
                || !view.commands.is_empty()
                || !view.events.is_empty()
                || !view.grants.is_empty()
                || schema.slice(slice).is_none_or(|s| !s.grants.is_empty())
            {
                return Err(format!("a mount alone cannot qualify `{name}`"));
            }
            if !digests.contains_key(slice) {
                for (door, binding) in [(double, Binding::Double), (fixture, Binding::Fixture)] {
                    let bound = door
                        .binding_of(package)
                        .is_some_and(|b| b.provider == provider && b.binding == binding);
                    if door.target != target
                        || !bound
                        || !door
                            .availability(package, slice, &BTreeMap::new())
                            .is_callable()
                    {
                        return Err(format!(
                            "bind `{package}` to {binding:?} on {} with `{slice}` available",
                            target.as_str()
                        ));
                    }
                }
                digests.insert(
                    slice.clone(),
                    target_schema_digest(schema, provider, slice, target)?,
                );
            }
            if mount.sent != mount.received || mount.sent.len() != view.props.len() {
                return Err(format!("incomplete or mismatched properties for `{name}`"));
            }
            for prop in &view.props {
                let value = mount
                    .received
                    .get(&prop.name)
                    .ok_or_else(|| format!("missing property `{name}.{}`", prop.name))?;
                exact_module_door::validate_json_value(schema, &prop.name, &prop.ty, value)
                    .map_err(|e| format!("invalid property `{name}.{}`: {e:?}", prop.name))?;
            }
            operations.insert(local::view_tag(package, name));
        }
        Ok(Self {
            target,
            provider: provider.into(),
            digests,
        })
    }
}
