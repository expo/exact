//! The folder below `XDG_DATA_HOME` that holds the data of an app.
use super::api;

#[cfg(all(feature = "reads", feature = "picture-cache"))]
pub fn cached_reads(app: &api::App) -> Result<crate::reads::Reads, String> {
    let root = api::app_dir(
        &api::xdg_root("XDG_CACHE_HOME", ".cache")?,
        &app.id,
        app.dev,
    );
    let cache = app.images.cache.as_deref().ok_or("missing pictureCache")?;
    crate::reads::Reads::cached(root.join("pictures"), cache.clone())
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
    let cache = api::app_dir(
        &api::xdg_root("XDG_CACHE_HOME", ".cache")?,
        &app.id,
        app.dev,
    );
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

pub(super) fn data_root() -> Result<std::path::PathBuf, String> {
    api::xdg_root("XDG_DATA_HOME", ".local/share")
}
