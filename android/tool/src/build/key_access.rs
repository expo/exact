//! Windows permissions for the Android test key (LLP 1209.002 D1).
use crate::Result;
use std::fs::{File, OpenOptions};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{addr_of_mut, null_mut};
use windows_sys::Win32::Foundation::{LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SetSecurityInfo, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION,
};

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

fn grant(storage: &mut [u64; 16], sid: PSID, flags: u32) -> Result<*mut ACL> {
    let acl = storage.as_mut_ptr().cast();
    // SAFETY: the aligned ACL buffer fits one full-size SID and both headers.
    // The caller keeps the SID live until the grant has been copied.
    unsafe {
        if InitializeAcl(acl, size_of_val(storage) as u32, ACL_REVISION) == 0
            || AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, sid) == 0
        {
            return Err(error(std::io::Error::last_os_error()));
        }
    }
    Ok(acl)
}

pub(super) struct Stage(PathBuf);

impl Stage {
    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Create the directory with the user's SID even when the token's default
/// owner is a group. Only that user gets access to keytool's output.
pub(super) fn stage(parent: &Path) -> Result<Stage> {
    let mut user = [0; 16];
    let sid = user_sid(&mut user)?;
    let mut storage = [0; 16];
    let mut security = SECURITY_DESCRIPTOR {
        Revision: SECURITY_DESCRIPTOR_REVISION as u8,
        Control: SE_DACL_PRESENT | SE_DACL_PROTECTED,
        Owner: sid,
        Dacl: grant(
            &mut storage,
            sid,
            OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
        )?,
        ..Default::default()
    };
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: addr_of_mut!(security).cast(),
        ..Default::default()
    };
    // Stage removes the directory and its contents. The builder only supplies
    // a fresh name and retries collisions.
    let stage = tempfile::Builder::new()
        .disable_cleanup(true)
        .make_in(parent, |path| {
            let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: the path is terminated and both SID and ACL outlive this call.
            if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Stage(path.to_owned()))
        })
        .map_err(error)?
        .into_file();
    check(&directory_with_access(stage.path(), READ_CONTROL)?, sid)?;
    Ok(stage)
}

/// Only the new file inside the private stage inherits FILE_ALL_ACCESS.
/// Never change the owner or permissions of a published key.
pub(super) fn protect_key(path: &Path) -> Result<()> {
    let file = OpenOptions::new()
        .access_mode(WRITE_DAC | WRITE_OWNER | READ_CONTROL)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(error)?;
    let mut user = [0; 16];
    let sid = user_sid(&mut user)?;
    let mut storage = [0; 16];
    let acl = grant(&mut storage, sid, 0)?;
    // SAFETY: the handle, SID and ACL remain live for the synchronous call.
    unsafe {
        let code = SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            SECURITY | PROTECTED_DACL_SECURITY_INFORMATION,
            sid,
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
    directory_with_access(path, 0)
}

fn directory_with_access(path: &Path, access: u32) -> Result<File> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | access)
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
        let mut control = 0;
        let allowed = GetSecurityDescriptorControl(descriptor, &mut control, &mut 0) != 0
            && control & SE_DACL_PROTECTED != 0
            && !owner.is_null()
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
