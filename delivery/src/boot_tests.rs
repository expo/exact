use super::*;
use crate::{record::Release, ReleaseId, Schema};

#[test]
fn the_boot_record_fits_with_two_releases_and_maximum_width_values() {
    let release = Release {
        id: ReleaseId {
            sequence: u64::MAX,
            manifest_sha256: [1; 32],
        },
        schema: Schema {
            min_read: u32::MAX,
            max_read: u32::MAX,
            writes: u32::MAX,
        },
        envelope_sha256: [2; 32],
        manifest_bytes: u64::MAX,
        envelope_bytes: u64::MAX,
    };
    let mut boot = BootRecord {
        owner: [3; 32],
        binary: [4; 32],
        root_floor: u64::MAX,
        targets_floor: u64::MAX,
        bootstrap_time_floor: u64::MAX,
        active: Some(release),
        healthy: Some(release),
        pending: Some(Attempt {
            id: BootId(u64::MAX),
            stage: BootStage::PostFirstPixel {
                first_pixel_ms: u64::MAX,
                crashed: false,
            },
        }),
        quarantine: u64::MAX,
        last_boot_id: u64::MAX,
        abnormal: u8::MAX,
        stable: false,
        installed_stage: u64::MAX,
        activation: u64::MAX,
        failed_recovery: Some(BootId(u64::MAX)),
        saved_schema: None,
    };
    assert_fits(&boot);
    // A pending writer covers the schema unless it is itself the recovery.
    boot.saved_schema = Some(u32::MAX);
    boot.healthy = None;
    assert_fits(&boot);
    boot.healthy = Some(release);
    boot.pending = None;
    assert_fits(&boot);
}

fn assert_fits(boot: &BootRecord) {
    let bytes = serde_json::to_vec(boot).unwrap();
    assert!(
        bytes.len() <= record::BOOT_BYTES,
        "max-width boot record uses {} bytes",
        bytes.len()
    );
    assert!(serde_json::from_slice::<BootRecord>(&bytes).unwrap() == *boot);
    println!("max-width boot record uses {} bytes", bytes.len());
}
