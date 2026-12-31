//! A Swift library that the tests of one process share: the first test compiles it and every other
//! test loads the file.

use std::{
    ffi::{c_void, CString},
    path::{Path, PathBuf},
};

/// Loads the library of `name`. `compile` gets a folder of the library's own, the paths of
/// `sources` in `native-views`, and where to write the library.
pub(crate) fn load(
    name: &str,
    sources: &[&str],
    compile: impl FnOnce(&Path, &[PathBuf], &Path),
) -> impl Fn(&str) -> *mut c_void {
    let dir = std::env::temp_dir().join(format!("exact-{name}-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("library.dylib");
    let building = std::fs::File::create(dir.join("building")).unwrap();
    building.lock().unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("native-views");
    let sources: Vec<_> = sources.iter().map(|source| folder.join(source)).collect();
    let modified = |path: &PathBuf| std::fs::metadata(path).and_then(|file| file.modified());
    // An earlier process can have had the same number, and older sources.
    let made = modified(&library).ok();
    if sources
        .iter()
        .any(|source| Some(modified(source).unwrap()) >= made)
    {
        compile(&dir, &sources, &library);
    }
    drop(building);
    let path = CString::new(library.to_str().unwrap()).unwrap();
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
    assert!(!handle.is_null(), "dlopen failed");
    move |symbol| {
        let c = CString::new(symbol).unwrap();
        let found = unsafe { libc::dlsym(handle, c.as_ptr()) };
        assert!(!found.is_null(), "missing symbol {symbol}");
        found
    }
}
