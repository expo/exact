//! Only a standalone UIKit link with an orientation binding reads this session record.
use super::{core_product::Selected, wakelock};
use std::fmt::Write;
use std::path::PathBuf;

impl Selected {
    pub(super) fn link_screen_requests(
        &self,
        prefix: &str,
        header: &mut String,
        registry: &mut String,
        sources: &mut Vec<PathBuf>,
    ) -> Result<(), String> {
        wakelock::link(self.wakelock, prefix, header, registry, sources)?;
        if !self.orientationlock {
            return Ok(());
        }
        if prefix == "exact_worker_" {
            return Err("orientationlock requires a main-thread UIKit session. Set apple.workerEngine to false.".into());
        }
        header.push_str(
            "typedef struct { uint8_t manifest, platform, natural, observed; } ExactOrientationSample;\n\
             typedef struct { uint64_t incarnation, revision; uint8_t mask; } ExactOrientationRecord;\n",
        );
        writeln!(header, "bool {prefix}orientationlock(void *, ExactOrientationSample, ExactOrientationRecord *);").unwrap();
        writeln!(registry, "let observeOrientation = {prefix}orientationlock").unwrap();
        let dir = crate::root().join("apple/orientationlock");
        sources.push(dir.join("OrientationPolicy.swift"));
        sources.push(dir.join("OrientationLock.swift"));
        Ok(())
    }
}

#[cfg(test)]
#[path = "orientationlock_tests.rs"]
mod tests;
