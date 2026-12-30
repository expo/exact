//! The file in which an account keeps its small values, beside its partition.

use exact_origin_start::AccountDirectory;
use std::path::{Path, PathBuf};

/// Maximum size of an account-scoped `kept.exkp` image read from disk (`LLP 1162.000` D2).
const ACCOUNT_KEPT_MAX_BYTES: u64 = 512 * 1024;

/// Returns `<base>/Accounts/<account_key>` using `AccountDirectory`'s validated path.
pub(crate) fn account_root(base: &Path, key: &str) -> Option<PathBuf> {
    let dir = AccountDirectory::new(base, key).ok()?;
    Some(dir.path().parent()?.to_owned())
}

pub(crate) fn read_account_kept(base: &Path, key: &str) -> Vec<u8> {
    account_root(base, key)
        .map(|dir| dir.join("kept.exkp"))
        .filter(|path| {
            path.metadata()
                .is_ok_and(|meta| meta.len() <= ACCOUNT_KEPT_MAX_BYTES)
        })
        .and_then(|path| std::fs::read(path).ok())
        .unwrap_or_default()
}

pub(crate) fn write_account_kept(base: &Path, key: &str, bytes: &[u8]) {
    use std::io::Write;
    if bytes.len() as u64 > ACCOUNT_KEPT_MAX_BYTES {
        return;
    }
    let Some(parent) = account_root(base, key) else {
        return;
    };
    let path = parent.join("kept.exkp");
    if std::fs::create_dir_all(&parent).is_err() {
        return;
    }
    let mut nonce_bytes = [0u8; 8];
    if getrandom::fill(&mut nonce_bytes).is_err() {
        return;
    }
    let nonce = u64::from_le_bytes(nonce_bytes);
    let pid = std::process::id();
    let mut created = None;
    for attempt in 0..16u32 {
        let tmp = parent.join(format!("kept.{pid}.{nonce:016x}.{attempt}.tmp"));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        match opts.open(&tmp) {
            Ok(file) => {
                created = Some((tmp, file));
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return,
        }
    }
    let Some((tmp, mut file)) = created else {
        return;
    };
    let write_ok = file.write_all(bytes).and_then(|()| file.sync_all()).is_ok();
    drop(file);
    if !write_ok {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(parent) {
        let _ = dir.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_account_kept_handles_concurrent_same_process_writes_and_refuses_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

        // Concurrent writers in the same process never collide on a shared PID temp file
        // and leave a valid complete payload without stray temp files.
        let payload_a = vec![b'a'; 128];
        let payload_b = vec![b'b'; 128];
        std::thread::scope(|scope| {
            let t1 = scope.spawn(|| {
                for _ in 0..16 {
                    write_account_kept(base, key, &payload_a);
                }
            });
            let t2 = scope.spawn(|| {
                for _ in 0..16 {
                    write_account_kept(base, key, &payload_b);
                }
            });
            t1.join().unwrap();
            t2.join().unwrap();
        });
        let read_back = read_account_kept(base, key);
        assert!(read_back == payload_a || read_back == payload_b);
        let parent = account_root(base, key).unwrap();
        let leftover_tmps: Vec<_> = std::fs::read_dir(&parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(
            leftover_tmps.is_empty(),
            "leftover tmp files: {leftover_tmps:?}"
        );

        // A pre-existing symlink at the predictable PID-only temp name is never followed or overwritten.
        #[cfg(unix)]
        {
            let outside = temp.path().join("outside.txt");
            std::fs::write(&outside, b"untouched").unwrap();
            let pid_tmp = parent.join(format!("kept.{}.tmp", std::process::id()));
            std::os::unix::fs::symlink(&outside, &pid_tmp).unwrap();
            write_account_kept(base, key, b"fresh-bytes");
            assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
            assert_eq!(read_account_kept(base, key), b"fresh-bytes");
        }
    }
}
