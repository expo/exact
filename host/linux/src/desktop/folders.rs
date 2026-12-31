//! The folder below `XDG_DATA_HOME` that holds the data of an app.
use super::api;

/// What reads for the windows of `app`, with the pictures that it keeps.
#[cfg(feature = "reads")]
pub fn reads(app: &api::App) -> Result<crate::reads::Reads, String> {
    reads_in(app, || {
        let space = if app.dev { "dev" } else { "apps" };
        Ok(cache_root()?.join(space).join(&app.id))
    })
}

/// As [`reads`], for a window whose account data has the name `namespace`. The pictures lie below
/// `cache`.
#[cfg(feature = "account")]
pub(super) fn account_reads(
    app: &api::App,
    namespace: &str,
    cache: impl FnOnce() -> Result<std::path::PathBuf, String>,
) -> Result<crate::reads::Reads, String> {
    reads_in(app, || Ok(cache()?.join("accounts").join(namespace)))
}

#[cfg(feature = "reads")]
fn reads_in(
    app: &api::App,
    folder: impl FnOnce() -> Result<std::path::PathBuf, String>,
) -> Result<crate::reads::Reads, String> {
    #[cfg(feature = "picture-cache")]
    if let Some(cache) = app.images.cache.as_deref() {
        return crate::reads::Reads::cached(folder()?.join("pictures"), cache.clone());
    }
    let _ = (app, folder);
    crate::reads::Reads::open()
}

pub(crate) fn data_dir(app: &api::App) -> Result<std::path::PathBuf, String> {
    app_dir(&app.id, app.dev)
}

pub(super) fn app_dir(id: &str, dev: bool) -> Result<std::path::PathBuf, String> {
    Ok(api::app_dir(&data_root()?, id, dev))
}

/// The files that the live queries of `app` keep. Its pictures and requests read the same data
/// folder.
#[cfg(feature = "query-files")]
pub(super) fn query_files(
    app: &api::App,
    other: crate::live::Needs,
) -> Result<crate::live::Needs, String> {
    let space = if app.dev { "dev" } else { "apps" };
    let cache = cache_root()?.join(space).join(&app.id);
    let (grants, data) = (api::live::grants(app).to_owned(), data_dir(app)?);
    let open = move || {
        Ok(exact_engine_carrier::Folders {
            grants: grants.clone(),
            data: data.clone(),
            cache: cache.join("cache"),
            tmp: cache.join("tmp"),
        })
    };
    Ok(Box::new(exact_engine_carrier::Files::new(other, open)))
}

#[cfg(any(feature = "reads", feature = "query-files"))]
pub(super) fn cache_root() -> Result<std::path::PathBuf, String> {
    base("XDG_CACHE_HOME", ".cache")
}

pub(super) fn data_root() -> Result<std::path::PathBuf, String> {
    base("XDG_DATA_HOME", ".local/share")
}

/// Exact's folder below the one that `name` gives, or below `home` in the home folder.
fn base(name: &str, home: &str) -> Result<std::path::PathBuf, String> {
    let absolute = |name| {
        let path = std::env::var_os(name).map(std::path::PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    let base = absolute(name).or_else(|| Some(absolute("HOME")?.join(home)));
    let base = base.ok_or_else(|| format!("set HOME or {name} to an absolute path"))?;
    Ok(base.join("exact"))
}
