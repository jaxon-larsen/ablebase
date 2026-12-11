//! Remove the redundant runtime left under the default Windows install directory.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use libloading::os::windows::{
    Library, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
};

const LAST_LEGACY_VERSION: [u32; 3] = [1, 24, 4];
const RUNTIME_DLL: &str = "onnxruntime.dll";

pub(super) fn cleanup_legacy_runtime() {
    if std::env::var_os("ORT_DYLIB_PATH").is_some() {
        return;
    }
    let (Some(local_data), Ok(exe)) = (dirs_local_data(), std::env::current_exe()) else {
        return;
    };
    let install = local_data.join("Ablebase");
    if !regular_path(&install, true)
        || fs::canonicalize(&install).ok().as_deref()
            != exe
                .parent()
                .and_then(|dir| fs::canonicalize(dir).ok())
                .as_deref()
    {
        return;
    }
    remove_legacy_copy(&install);
}

fn dirs_local_data() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(Into::into)
}

fn remove_legacy_copy(install: &Path) {
    let resources = install.join("resources");
    let cache = install.join("onnxruntime");
    if !regular_path(&resources, true) || !regular_path(&cache, true) {
        return;
    }
    let bundled = resources.join(RUNTIME_DLL);
    let Ok(entries) = fs::read_dir(&cache) else {
        return;
    };
    let legacy_dirs: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(legacy_version))
        .map(|entry| entry.path())
        .filter(|dir| regular_path(dir, true) && regular_path(&dir.join(RUNTIME_DLL), false))
        .collect();
    if legacy_dirs.is_empty() || !regular_path(&bundled, false) || !runtime_available(&bundled) {
        return;
    }
    for dir in legacy_dirs {
        if fs::remove_file(dir.join(RUNTIME_DLL)).is_ok() {
            let _ = fs::remove_dir(dir);
        }
    }
    let _ = fs::remove_dir(cache);
}

fn legacy_version(name: &str) -> bool {
    let mut parts = name.split('.');
    let version = [(); 3].map(|()| parts.next().and_then(|value| value.parse().ok()));
    matches!(version, [Some(1), Some(minor), Some(patch)]
        if [1, minor, patch] <= LAST_LEGACY_VERSION && parts.next().is_none())
}

fn regular_path(path: &Path, directory: bool) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && if directory { m.is_dir() } else { m.is_file() }
    })
}

fn runtime_available(bundled: &Path) -> bool {
    // The installer supplies this DLL. Resolve dependencies from the bundle and system
    // directories, then call the stable ONNX Runtime entry point while the library is open.
    unsafe {
        let Ok(lib) = Library::load_with_flags(
            bundled,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        ) else {
            return false;
        };
        type GetApiBase = unsafe extern "system" fn() -> *const std::ffi::c_void;
        lib.get::<GetApiBase>(b"OrtGetApiBase\0")
            .is_ok_and(|get| !get().is_null())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_requires_a_usable_bundle_and_preserves_unrelated_files() {
        let temp = tempfile::tempdir().unwrap();
        let install = temp.path();
        let root = install.join("onnxruntime");
        let cache = root.join("1.24.4");
        let resources = install.join("resources");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&resources).unwrap();
        let legacy = cache.join(RUNTIME_DLL);
        let bundled = resources.join(RUNTIME_DLL);
        let other_file = cache.join("preserve.txt");
        fs::write(&legacy, b"invalid runtime").unwrap();
        fs::write(&bundled, b"invalid runtime").unwrap();
        fs::write(&other_file, b"keep").unwrap();
        remove_legacy_copy(install);
        assert!(legacy.is_file());

        // Packaged Windows smoke tests can point at the real staged DLL.
        if let Some(runtime) = std::env::var_os("ABLEBASE_TEST_BUNDLED_ORT") {
            let older = root.join("1.23.2");
            let newer = root.join("1.25.0");
            for version in [&older, &newer] {
                fs::create_dir(version).unwrap();
                fs::write(version.join(RUNTIME_DLL), b"different runtime bytes").unwrap();
            }

            fs::copy(&runtime, &bundled).unwrap();
            remove_legacy_copy(install);
            assert!(!legacy.exists());
            assert!(!older.exists());
            assert!(newer.join(RUNTIME_DLL).is_file());
            assert!(bundled.is_file() && other_file.is_file());
        }
    }

    #[test]
    fn recognizes_only_legacy_cache_versions() {
        for version in ["1.24.4", "1.24.3", "1.9.15"] {
            assert!(legacy_version(version), "{version}");
        }
        for version in ["1.24", "1.25.0", "2.0.0", "notes", "1.24.4.0"] {
            assert!(!legacy_version(version), "{version}");
        }
    }
}
