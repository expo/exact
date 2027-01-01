//! Declared Age Range and Play Age Signals (LLP 1172.008.000).
use super::*;

pub const PACKAGE_ID: &str = "@exact/age-range";
pub(super) const CALLS: &[(&str, &[&str])] = &[
    ("eligibility", &["isEligibleForAgeFeatures"]),
    ("requirements", &["requiredRegulatoryFeatures"]),
    ("request", &["requestAgeRange"]),
];

const PLAY: &[(&str, &[&str])] = &[("play", &["requestPlayAgeSignals"])];

pub fn android(plan: &exact_plan::Plan, id: &str) -> Result<ModuleSchema, String> {
    linked_slice(
        plan,
        id,
        schema(),
        PLAY,
        include_bytes!("../../../registry/declarations/age-range.json"),
    )
}

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("age range interface");
    let mut schema = interface.schema;
    schema.doc = "Check age requirements and ask a person to share their age range.".into();
    native_targets(
        &mut schema,
        |target| match target {
            Target::Ios => Some(("DeclaredAgeRange", None)),
            Target::Android => Some(("com.google.android.play.agesignals.AgeSignalsManager", None)),
            _ => None,
        },
        "Use @exact/age-range in a standalone iOS or Android app. On this host, omit the age checks and request.",
    );
    for row in &mut schema.providers[0].targets {
        row.receipt_class = ReceiptClass::Attended;
        let (calls, remedy) = match row.target {
            Target::Ios => (CALLS, "Use requestAgeRange on iOS. Only Android supports requestPlayAgeSignals."),
            Target::Android => (PLAY, "Use requestPlayAgeSignals on Android. The other age checks and request require iOS."),
            _ => continue,
        };
        row.predicates.push(SupportPredicate {
            field: SLICE_PREDICATE.into(),
            allowed_values: calls.iter().map(|(name, _)| (*name).into()).collect(),
        });
        row.refusal_reason = Some(remedy.into());
    }
    let core = schema.slices.pop().unwrap();
    for &(slice, calls) in CALLS.iter().chain(PLAY) {
        let op = schema
            .operations
            .iter_mut()
            .find(|op| calls.contains(&op.name.as_str()))
            .unwrap();
        op.slice = slice.into();
        schema.slices.push(SliceDecl {
            name: slice.into(),
            link_unit: format!("exact_pkg_age_range_{slice}"),
            contributions: vec![if slice == "play" {
                BundleContribution::AdapterSources {
                    target: Target::Android,
                    paths: vec!["android/PlayAge.kt".into()],
                }
            } else {
                BundleContribution::AdapterSources {
                    target: Target::Ios,
                    paths: vec![
                        "swift/Module.swift".into(),
                        format!("swift/{}.swift", codegen::pascal_slug(slice)),
                    ],
                }
            }],
            ..core.clone()
        });
    }
    schema
}
