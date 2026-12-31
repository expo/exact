//! Linux Secret Service (`org.freedesktop.secrets`) store for compiled app code (LLP 1279 step 5d).
//!
//! Uses `libsecret-1.so.0` dynamically (`dlopen`) scoped under `app_id`, storing arbitrary binary
//! byte payloads (`application/octet-stream`) with no Exact-imposed size cap. When
//! `org.freedesktop.secrets` is absent on the D-Bus session bus, returns `E_UNAVAILABLE` naming
//! `org.freedesktop.secrets` and never writes any secret to a plain file.

use super::linux_dbus::{
    connect_bus, dbus_name_available, load_sym, open_so, take_gerror, GError, GioDbusApi,
    G_BUS_TYPE_SESSION,
};
use exact_service_secrets::native::{NativeSecretStore, SecretError, SecretOptions};
use std::{
    ffi::{c_char, c_int, c_void, CString},
    ptr,
    sync::{Mutex, OnceLock},
};

const SECRET_SERVICE_OPEN_SESSION: u32 = 1 << 1;
const SECRET_COLLECTION_NONE: u32 = 0;
const SECRET_SCHEMA_NONE: u32 = 0;
const SECRET_SCHEMA_ATTRIBUTE_STRING: u32 = 0;
const SECRET_SEARCH_ALL: u32 = 1 << 1;
const SECRET_ITEM_CREATE_REPLACE: u32 = 1 << 1;

#[repr(C)]
struct GList {
    data: *mut c_void,
    next: *mut GList,
    prev: *mut GList,
}

#[derive(Clone, Copy)]
struct LibSecretApi {
    gio: GioDbusApi,
    // GLib hash table & list
    g_str_hash: *const c_void,
    g_str_equal: *const c_void,
    g_hash_table_new: unsafe extern "C" fn(*const c_void, *const c_void) -> *mut c_void,
    g_hash_table_insert: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> c_int,
    g_hash_table_unref: unsafe extern "C" fn(*mut c_void),
    g_list_free: unsafe extern "C" fn(*mut GList),
    g_list_free_full: unsafe extern "C" fn(*mut GList, Option<unsafe extern "C" fn(*mut c_void)>),
    // libsecret-1
    secret_service_get_sync:
        unsafe extern "C" fn(u32, *mut c_void, *mut *mut GError) -> *mut c_void,
    secret_collection_for_alias_sync: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        u32,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    secret_collection_get_locked: unsafe extern "C" fn(*mut c_void) -> c_int,
    secret_collection_search_sync: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        u32,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut GList,
    secret_schema_new: unsafe extern "C" fn(*const c_char, u32, ...) -> *mut c_void,
    secret_schema_unref: unsafe extern "C" fn(*mut c_void),
    secret_value_new: unsafe extern "C" fn(*const c_char, isize, *const c_char) -> *mut c_void,
    secret_value_get: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    secret_value_unref: unsafe extern "C" fn(*mut c_void),
    secret_item_get_locked: unsafe extern "C" fn(*mut c_void) -> c_int,
    secret_item_load_secret_sync:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int,
    secret_item_get_secret: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    secret_item_create_sync: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *const c_char,
        *mut c_void,
        u32,
        *mut c_void,
        *mut *mut GError,
    ) -> *mut c_void,
    secret_item_delete_sync:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int,
}

unsafe impl Send for LibSecretApi {}
unsafe impl Sync for LibSecretApi {}

static CACHED_SECRET_API: OnceLock<Result<LibSecretApi, String>> = OnceLock::new();

impl LibSecretApi {
    fn load() -> Result<Self, SecretError> {
        CACHED_SECRET_API
            .get_or_init(Self::load_uncached)
            .clone()
            .map_err(|msg| {
                SecretError::new(
                    "E_UNAVAILABLE",
                    format!(
                        "org.freedesktop.secrets client library unavailable ({msg}); install libsecret-1-0"
                    ),
                )
            })
    }

    fn load_uncached() -> Result<Self, String> {
        let gio = GioDbusApi::load()?;
        let glib = open_so(c"libglib-2.0.so.0")?;
        let sec = open_so(c"libsecret-1.so.0")?;
        unsafe {
            Ok(Self {
                gio,
                g_str_hash: load_sym(glib, c"g_str_hash")?,
                g_str_equal: load_sym(glib, c"g_str_equal")?,
                g_hash_table_new: load_sym(glib, c"g_hash_table_new")?,
                g_hash_table_insert: load_sym(glib, c"g_hash_table_insert")?,
                g_hash_table_unref: load_sym(glib, c"g_hash_table_unref")?,
                g_list_free: load_sym(glib, c"g_list_free")?,
                g_list_free_full: load_sym(glib, c"g_list_free_full")?,
                secret_service_get_sync: load_sym(sec, c"secret_service_get_sync")?,
                secret_collection_for_alias_sync: load_sym(
                    sec,
                    c"secret_collection_for_alias_sync",
                )?,
                secret_collection_get_locked: load_sym(sec, c"secret_collection_get_locked")?,
                secret_collection_search_sync: load_sym(sec, c"secret_collection_search_sync")?,
                secret_schema_new: load_sym(sec, c"secret_schema_new")?,
                secret_schema_unref: load_sym(sec, c"secret_schema_unref")?,
                secret_value_new: load_sym(sec, c"secret_value_new")?,
                secret_value_get: load_sym(sec, c"secret_value_get")?,
                secret_value_unref: load_sym(sec, c"secret_value_unref")?,
                secret_item_get_locked: load_sym(sec, c"secret_item_get_locked")?,
                secret_item_load_secret_sync: load_sym(sec, c"secret_item_load_secret_sync")?,
                secret_item_get_secret: load_sym(sec, c"secret_item_get_secret")?,
                secret_item_create_sync: load_sym(sec, c"secret_item_create_sync")?,
                secret_item_delete_sync: load_sym(sec, c"secret_item_delete_sync")?,
            })
        }
    }
}

/// Checks whether `org.freedesktop.secrets` is reachable on the D-Bus session bus.
pub fn probe_secret_service() -> Result<(), String> {
    let api = GioDbusApi::load()?;
    let (conn, close_conn) = connect_bus(api, G_BUS_TYPE_SESSION, None).map_err(|e| {
        format!(
            "cannot connect to the D-Bus session bus for org.freedesktop.secrets ({e}); \
             Exact refuses to store secrets in plain files"
        )
    })?;
    let res = dbus_name_available(api, conn, "org.freedesktop.secrets");
    unsafe {
        if close_conn {
            let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
        }
        (api.g_object_unref)(conn);
    }
    match res {
        Ok(true) => Ok(()),
        Ok(false) => Err(
            "Secret Service (org.freedesktop.secrets) is not running or activatable on the \
             D-Bus session bus; start a keyring daemon (such as gnome-keyring or KWallet) — \
             Exact refuses to write secrets to plain files"
                .into(),
        ),
        Err(e) => Err(format!(
            "cannot query D-Bus for org.freedesktop.secrets ({e}); \
             Exact refuses to write secrets to plain files"
        )),
    }
}

struct CachedSession {
    api: LibSecretApi,
    service: *mut c_void,
    collection: *mut c_void,
    schema: *mut c_void,
}

// SAFETY: Access to libsecret handles is serialized by the per-store `Mutex`.
unsafe impl Send for CachedSession {}

impl Drop for CachedSession {
    fn drop(&mut self) {
        unsafe {
            if !self.schema.is_null() {
                (self.api.secret_schema_unref)(self.schema);
            }
            if !self.collection.is_null() {
                (self.api.gio.g_object_unref)(self.collection);
            }
            if !self.service.is_null() {
                (self.api.gio.g_object_unref)(self.service);
            }
        }
    }
}

impl CachedSession {
    fn open(api: LibSecretApi) -> Result<Self, SecretError> {
        probe_secret_service().map_err(|msg| SecretError::new("E_UNAVAILABLE", msg))?;
        let mut err: *mut GError = ptr::null_mut();
        let service = unsafe {
            (api.secret_service_get_sync)(SECRET_SERVICE_OPEN_SESSION, ptr::null_mut(), &mut err)
        };
        if service.is_null() {
            let detail = take_gerror(api.gio, err);
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("org.freedesktop.secrets unavailable: {detail}"),
            ));
        }
        let collection = unsafe {
            (api.secret_collection_for_alias_sync)(
                service,
                c"default".as_ptr(),
                SECRET_COLLECTION_NONE,
                ptr::null_mut(),
                &mut err,
            )
        };
        if collection.is_null() {
            let detail = if err.is_null() {
                "no default collection".to_owned()
            } else {
                take_gerror(api.gio, err)
            };
            unsafe { (api.gio.g_object_unref)(service) };
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("org.freedesktop.secrets default collection unavailable: {detail}"),
            ));
        }
        let schema = unsafe {
            (api.secret_schema_new)(
                c"org.exact3.AppSecret".as_ptr(),
                SECRET_SCHEMA_NONE,
                c"application".as_ptr(),
                SECRET_SCHEMA_ATTRIBUTE_STRING,
                c"name".as_ptr(),
                SECRET_SCHEMA_ATTRIBUTE_STRING,
                ptr::null::<c_char>(),
            )
        };
        Ok(Self {
            api,
            service,
            collection,
            schema,
        })
    }

    fn check_unlocked(&self) -> Result<(), SecretError> {
        if unsafe { (self.api.secret_collection_get_locked)(self.collection) } != 0 {
            return Err(SecretError::new(
                "E_LOCKED",
                "org.freedesktop.secrets default collection is locked",
            ));
        }
        Ok(())
    }

    fn build_attrs(&self, app_c: &CString, name_c: &CString) -> *mut c_void {
        unsafe {
            let table = (self.api.g_hash_table_new)(self.api.g_str_hash, self.api.g_str_equal);
            (self.api.g_hash_table_insert)(
                table,
                c"application".as_ptr().cast_mut().cast(),
                app_c.as_ptr().cast_mut().cast(),
            );
            (self.api.g_hash_table_insert)(
                table,
                c"name".as_ptr().cast_mut().cast(),
                name_c.as_ptr().cast_mut().cast(),
            );
            table
        }
    }

    fn find_item(&self, attrs: *mut c_void) -> Result<Option<*mut c_void>, SecretError> {
        self.check_unlocked()?;
        let mut err: *mut GError = ptr::null_mut();
        let list = unsafe {
            (self.api.secret_collection_search_sync)(
                self.collection,
                self.schema,
                attrs,
                SECRET_SEARCH_ALL,
                ptr::null_mut(),
                &mut err,
            )
        };
        if !err.is_null() {
            let detail = take_gerror(self.api.gio, err);
            if !list.is_null() {
                unsafe { (self.api.g_list_free_full)(list, Some(self.api.gio.g_object_unref)) };
            }
            return Err(SecretError::new(
                "E_UNAVAILABLE",
                format!("org.freedesktop.secrets search failed: {detail}"),
            ));
        }
        if list.is_null() {
            return Ok(None);
        }
        let first = unsafe { (*list).data };
        let rest = unsafe { (*list).next };
        if !rest.is_null() {
            unsafe { (self.api.g_list_free_full)(list, Some(self.api.gio.g_object_unref)) };
            return Err(SecretError::new(
                "E_INVALID",
                "org.freedesktop.secrets returned ambiguous duplicate secret items",
            ));
        }
        // Take ownership of `first`, then free only the GList node.
        unsafe {
            (*list).data = ptr::null_mut();
            (self.api.g_list_free)(list);
        }
        if !first.is_null() && unsafe { (self.api.secret_item_get_locked)(first) } != 0 {
            unsafe { (self.api.gio.g_object_unref)(first) };
            return Err(SecretError::new(
                "E_LOCKED",
                "org.freedesktop.secrets item is locked",
            ));
        }
        Ok((!first.is_null()).then_some(first))
    }
}

/// Per-session Linux Secret Service (`org.freedesktop.secrets`) store scoped by `app_id` (P12).
pub struct LinuxSecretServiceStore {
    app_id: String,
    session: Mutex<Option<CachedSession>>,
}

impl LinuxSecretServiceStore {
    pub fn new(app_id: String) -> Self {
        Self {
            app_id,
            session: Mutex::new(None),
        }
    }

    fn with_session<T>(
        &self,
        f: impl Fn(&CachedSession) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        let api = LibSecretApi::load()?;
        let mut slot = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(CachedSession::open(api)?);
        }
        let first = f(slot.as_ref().unwrap());
        match first {
            Ok(val) => Ok(val),
            Err(err) if err.code == "E_UNAVAILABLE" => {
                // Reopen once in case the Secret Service daemon restarted.
                *slot = None;
                let fresh = CachedSession::open(api)?;
                *slot = Some(fresh);
                f(slot.as_ref().unwrap())
            }
            Err(err) => Err(err),
        }
    }
}

impl NativeSecretStore for LinuxSecretServiceStore {
    fn read(&self, name: &str, _options: &SecretOptions) -> Result<Option<Vec<u8>>, SecretError> {
        let app_c = CString::new(self.app_id.as_str())
            .map_err(|_| SecretError::new("E_INVALID", "invalid app id"))?;
        let name_c =
            CString::new(name).map_err(|_| SecretError::new("E_INVALID", "invalid secret name"))?;
        self.with_session(|sess| {
            let attrs = sess.build_attrs(&app_c, &name_c);
            let item = sess.find_item(attrs);
            unsafe { (sess.api.g_hash_table_unref)(attrs) };
            let Some(item) = item? else {
                return Ok(None);
            };
            let mut err: *mut GError = ptr::null_mut();
            let ok =
                unsafe { (sess.api.secret_item_load_secret_sync)(item, ptr::null_mut(), &mut err) };
            if ok == 0 {
                let detail = take_gerror(sess.api.gio, err);
                unsafe { (sess.api.gio.g_object_unref)(item) };
                return Err(SecretError::new(
                    "E_UNAVAILABLE",
                    format!("org.freedesktop.secrets load failed: {detail}"),
                ));
            }
            let val = unsafe { (sess.api.secret_item_get_secret)(item) };
            unsafe { (sess.api.gio.g_object_unref)(item) };
            if val.is_null() {
                return Ok(Some(Vec::new()));
            }
            let mut len = 0usize;
            let data_ptr = unsafe { (sess.api.secret_value_get)(val, &mut len) };
            let bytes = if data_ptr.is_null() || len == 0 {
                Vec::new()
            } else {
                unsafe { std::slice::from_raw_parts(data_ptr.cast::<u8>(), len) }.to_vec()
            };
            unsafe { (sess.api.secret_value_unref)(val) };
            Ok(Some(bytes))
        })
    }

    fn write(&self, name: &str, value: &[u8], _options: &SecretOptions) -> Result<(), SecretError> {
        let app_c = CString::new(self.app_id.as_str())
            .map_err(|_| SecretError::new("E_INVALID", "invalid app id"))?;
        let name_c =
            CString::new(name).map_err(|_| SecretError::new("E_INVALID", "invalid secret name"))?;
        let label_c = CString::new(format!("{}:{name}", self.app_id))
            .map_err(|_| SecretError::new("E_INVALID", "invalid secret label"))?;
        let len = isize::try_from(value.len())
            .map_err(|_| SecretError::new("E_INVALID", "secret length exceeds platform limit"))?;
        self.with_session(|sess| {
            sess.check_unlocked()?;
            let attrs = sess.build_attrs(&app_c, &name_c);
            let sec_val = unsafe {
                (sess.api.secret_value_new)(
                    if value.is_empty() {
                        c"".as_ptr()
                    } else {
                        value.as_ptr().cast()
                    },
                    len,
                    c"application/octet-stream".as_ptr(),
                )
            };
            let mut err: *mut GError = ptr::null_mut();
            let created = unsafe {
                (sess.api.secret_item_create_sync)(
                    sess.collection,
                    sess.schema,
                    attrs,
                    label_c.as_ptr(),
                    sec_val,
                    SECRET_ITEM_CREATE_REPLACE,
                    ptr::null_mut(),
                    &mut err,
                )
            };
            let res = if created.is_null() {
                let detail = take_gerror(sess.api.gio, err);
                Err(SecretError::new(
                    "E_UNAVAILABLE",
                    format!("org.freedesktop.secrets write failed: {detail}"),
                ))
            } else {
                unsafe { (sess.api.gio.g_object_unref)(created) };
                Ok(())
            };
            unsafe {
                (sess.api.secret_value_unref)(sec_val);
                (sess.api.g_hash_table_unref)(attrs);
            }
            res
        })
    }

    fn delete(&self, name: &str, _options: &SecretOptions) -> Result<(), SecretError> {
        let app_c = CString::new(self.app_id.as_str())
            .map_err(|_| SecretError::new("E_INVALID", "invalid app id"))?;
        let name_c =
            CString::new(name).map_err(|_| SecretError::new("E_INVALID", "invalid secret name"))?;
        self.with_session(|sess| {
            let attrs = sess.build_attrs(&app_c, &name_c);
            let item = sess.find_item(attrs);
            unsafe { (sess.api.g_hash_table_unref)(attrs) };
            let Some(item) = item? else {
                return Ok(());
            };
            let mut err: *mut GError = ptr::null_mut();
            let ok = unsafe { (sess.api.secret_item_delete_sync)(item, ptr::null_mut(), &mut err) };
            unsafe { (sess.api.gio.g_object_unref)(item) };
            if ok == 0 {
                let detail = take_gerror(sess.api.gio, err);
                return Err(SecretError::new(
                    "E_UNAVAILABLE",
                    format!("org.freedesktop.secrets delete failed: {detail}"),
                ));
            }
            Ok(())
        })
    }
}
