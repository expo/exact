//! Windows permissions for the Android test key (LLP 1209.002 D1).
use crate::Result;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{addr_of_mut, null_mut};
use windows_sys::Win32::Foundation::{LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SetSecurityInfo, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;

fn error(e: std::io::Error) -> String {
    format!("Check access to your local application data directory. {e}")
}

fn user_sid(buffer: &mut [u64; 16]) -> Result<PSID> {
    // SAFETY: -4 is GetCurrentProcessToken(). The aligned buffer holds TOKEN_USER
    // and the largest SID. The caller keeps it alive while using the returned SID.
    unsafe {
        if GetTokenInformation(
            -4isize as HANDLE,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer) as u32,
            &mut 0,
        ) == 0
        {
            return Err(error(std::io::Error::last_os_error()));
        }
        Ok((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

const SECURITY: u32 = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;

/// Protect the empty directory before keytool runs. Its files inherit the same
/// single grant. Protect the finished file against changes in the cache's ACL.
pub(super) fn restrict(path: &Path, directory: bool) -> Result<()> {
    let file = OpenOptions::new()
        .access_mode(WRITE_DAC | READ_CONTROL | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(error)?;
    let mut user = [0; 16];
    let sid = user_sid(&mut user)?;
    let mut storage = [0u64; 16];
    let acl = storage.as_mut_ptr().cast();
    let flags = if directory {
        OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
    } else {
        0
    };
    // SAFETY: the aligned ACL buffer fits one full-size SID and both headers.
    // The handle, ACL and SID remain live for the synchronous calls.
    unsafe {
        if InitializeAcl(acl, size_of_val(&storage) as u32, ACL_REVISION) == 0
            || AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, sid) == 0
        {
            return Err(error(std::io::Error::last_os_error()));
        }
        let code = SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            acl,
            null_mut(),
        );
        if code != 0 {
            return Err(error(std::io::Error::from_raw_os_error(code as i32)));
        }
    }
    check(&file, sid)
}

/// Deny renames until the signer finishes, but allow other builds to stage files.
pub(crate) fn directory(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(error)?;
    let meta = file.metadata().map_err(error)?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        bail!("Use a directory without links for the Android test key.");
    }
    Ok(file)
}

/// Keep writers and renames out while the signer opens the key by name.
pub(crate) fn open(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(error)?;
    let meta = file.metadata().map_err(error)?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        bail!("Use a regular file for the Android test key.");
    }
    let mut user = [0; 16];
    check(&file, user_sid(&mut user)?)?;
    Ok(file)
}

fn check(file: &File, sid: PSID) -> Result<()> {
    let (mut owner, mut acl, mut descriptor, mut entry) =
        (null_mut(), null_mut(), null_mut(), null_mut());
    // SAFETY: GetSecurityInfo owns the returned owner and ACL in descriptor
    // until LocalFree. Read the SID only for a standard access-allowed entry.
    let private = unsafe {
        let code = GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            SECURITY,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        );
        if code != 0 {
            return Err(error(std::io::Error::from_raw_os_error(code as i32)));
        }
        let allowed = !owner.is_null()
            && EqualSid(owner, sid) != 0
            && !acl.is_null()
            && (*acl).AceCount == 1
            && GetAce(acl, 0, &mut entry) != 0
            && (*entry.cast::<ACE_HEADER>()).AceType as u32 == ACCESS_ALLOWED_ACE_TYPE
            && (*entry.cast::<ACE_HEADER>()).AceFlags as u32 & INHERIT_ONLY_ACE == 0
            && (*entry.cast::<ACCESS_ALLOWED_ACE>()).Mask & FILE_READ_DATA != 0
            && EqualSid(
                addr_of_mut!((*entry.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast(),
                sid,
            ) != 0;
        LocalFree(descriptor);
        allowed
    };
    if !private {
        bail!("Use a local drive with access limited to your account.");
    }
    Ok(())
}
