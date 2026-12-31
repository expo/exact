//! Publishes the bundle and its receipts together on the two supported stamping hosts.
use crate::{
    stamp::{self, StampedProduct},
    SdkTarget, StampError,
};
use std::fs;
use std::path::Path;

/// A sibling of the destination so one rename publishes the bundle and receipts.
pub struct Staged<'a> {
    temp: tempfile::TempDir,
    out: &'a Path,
    sdk: SdkTarget,
    signed: bool,
}

fn io(err: impl std::fmt::Display) -> StampError {
    StampError::new("stamp.publication", err.to_string())
}

impl<'a> Staged<'a> {
    pub fn new(out: &'a Path, sdk: SdkTarget, signed: bool) -> Result<Self, StampError> {
        let private = signed && sdk == SdkTarget::Device;
        if private {
            check_output(out, signed, sdk)?;
        }
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(io)?;
        let mut temp = tempfile::Builder::new();
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::PermissionsExt;
            temp.permissions(fs::Permissions::from_mode(0o700));
        }
        let temp = temp
            .prefix(".exact-ios-stage-")
            .tempdir_in(parent)
            .map_err(io)?;
        Ok(Self {
            temp,
            out,
            sdk,
            signed,
        })
    }

    pub fn path(&self) -> &Path {
        self.temp.path()
    }

    #[cfg(any(target_os = "linux", target_vendor = "apple"))]
    pub fn publish(self) -> Result<(), StampError> {
        use rustix::fs::{renameat_with, RenameFlags, CWD};
        let parent = self.path().parent().expect("stage is in the output parent");
        let writer = fs::File::open(parent).map_err(io)?;
        writer.lock().map_err(io)?;
        // Check again under the lock. Another writer may have published during the link.
        let flags = match check_output(self.out, self.signed, self.sdk)? {
            None => RenameFlags::NOREPLACE,
            Some(permissions) => {
                if !self.signed || self.sdk != SdkTarget::Device {
                    fs::set_permissions(self.path(), permissions).map_err(io)?;
                }
                RenameFlags::EXCHANGE
            }
        };
        renameat_with(CWD, self.path(), CWD, self.out, flags).map_err(io)
    }

    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    pub fn publish(self) -> Result<(), StampError> {
        Err(io("iOS stamping requires a Linux or Apple host"))
    }
}

#[derive(serde::Deserialize)]
struct SignedLink {
    bundle: std::path::PathBuf,
    signed: bool,
    distributable: bool,
}

// An exchange displaces every entry. A standalone link owns only the recorded
// app and product.json. Only a stamp can also own the cohort and build records.
fn check_output(
    out: &Path,
    signed: bool,
    sdk: SdkTarget,
) -> Result<Option<fs::Permissions>, StampError> {
    let device = sdk == SdkTarget::Device;
    let meta = match fs::symlink_metadata(out) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
        Ok(meta) if meta.is_dir() => meta,
        Ok(_) => return Err(io("--out must be a directory without a symbolic link")),
    };
    let mut entries = fs::read_dir(out).map_err(io)?.peekable();
    if entries.peek().is_none() {
        return Ok(Some(meta.permissions()));
    }
    let invalid = || io("choose an empty --out or a previous iOS build");
    let bytes =
        crate::fs_confined::read_no_follow(&out.join("product.json")).map_err(|_| invalid())?;
    let stamp = serde_json::from_slice::<StampedProduct>(&bytes).ok();
    let previous = if let Some(product) = &stamp {
        if product.signed != signed && (product.signing_inputs.is_some() || device) {
            return Err(io(
                "choose separate --out directories for unsigned and signed device builds",
            ));
        }
        product.bundle.clone()
    } else {
        let link: SignedLink = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if !signed || !device || !link.signed || link.distributable {
            return Err(invalid());
        }
        link.bundle
    };
    let bundle = previous.file_name().ok_or_else(invalid)?;
    let file =
        |marker: &str| crate::fs_confined::join_confined(out, Path::new(bundle).join(marker));
    if previous.extension().is_none_or(|ext| ext != "app")
        || stamp.is_some() && !file("exact-cohort.json")?.is_file()
        || signed && device && !file("embedded.mobileprovision")?.is_file()
    {
        return Err(invalid());
    }
    for entry in entries {
        let entry = entry.map_err(io)?;
        let name = entry.file_name();
        if name == bundle {
            continue;
        }
        let receipt = name == "product.json"
            || stamp.as_ref().is_some_and(|product| {
                [
                    "entitlements.plist",
                    "exact-cohort.json",
                    "build-record.json",
                ]
                .iter()
                .any(|file| name == *file)
                    || (name == stamp::WIDGET_ENTITLEMENTS
                        && product.signing_inputs.as_ref().is_some_and(|inputs| {
                            inputs
                                .extensions
                                .contains_key(Path::new(stamp::WIDGET_EXTENSION))
                        }))
                    || product.ipa.as_ref().is_some_and(|path| {
                        path == &previous.with_extension("ipa")
                            && path.file_name() == Some(name.as_os_str())
                    })
            });
        if !receipt || !entry.file_type().map_err(io)?.is_file() {
            return Err(io(format!(
                "output contains an unrelated entry {name:?}; choose a dedicated output directory"
            )));
        }
    }
    Ok(Some(meta.permissions()))
}
