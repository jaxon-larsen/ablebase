//! On Windows, download Microsoft's onnxruntime.dll for ort `load-dynamic`.
//! Cached under LOCALAPPDATA/skillsbase/onnxruntime/<ver>/.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// Must match the major.minor expected by `ort` (via fastembed).
const ORT_VERSION: &str = "1.24.4";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let cache = cache_dir();
    let dll_cached = cache.join("onnxruntime.dll");
    if !dll_cached.is_file() {
        if let Err(e) = download_ort_dll(&cache) {
            println!("cargo:warning=onnxruntime.dll download failed: {e}");
            println!("cargo:warning=Set ORT_DYLIB_PATH to a local onnxruntime.dll, or upgrade VS2022 ≥ 17.14 for static ort");
            return;
        }
    }

    // Copy beside build outputs so `cargo run` / tests can find it.
    if let Ok(out_dir) = env::var("OUT_DIR") {
        // OUT_DIR is .../target/debug/build/ablebase-core-xxx/out
        // Walk up to target/debug (or release)
        let mut profile_dir = PathBuf::from(&out_dir);
        for _ in 0..3 {
            profile_dir.pop();
        }
        let dest = profile_dir.join("onnxruntime.dll");
        let _ = fs::copy(&dll_cached, &dest);
        // Also deps folder for some test runners
        let _ = fs::copy(&dll_cached, profile_dir.join("deps").join("onnxruntime.dll"));
    }

    println!("cargo:rustc-env=ABLEBASE_ORT_DLL={}", dll_cached.display());
    println!("cargo:rustc-env=SKILLSBASE_ORT_DLL={}", dll_cached.display());
}

fn cache_dir() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".ablebase"));
    let old = base.join("skillsbase").join("onnxruntime").join(ORT_VERSION);
    if old.join("onnxruntime.dll").is_file() {
        return old;
    }
    base.join("ablebase")
        .join("onnxruntime")
        .join(ORT_VERSION)
}

fn download_ort_dll(cache: &Path) -> Result<(), String> {
    fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let nupkg = cache.join(format!("Microsoft.ML.OnnxRuntime.{ORT_VERSION}.nupkg"));
    let url = format!(
        "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/{ORT_VERSION}"
    );
    if !nupkg.is_file() {
        let status = Command::new("curl.exe")
            .args(["-fsSL", "-o"])
            .arg(&nupkg)
            .arg(&url)
            .status()
            .map_err(|e| format!("curl: {e}"))?;
        if !status.success() {
            return Err(format!("curl failed downloading {url}"));
        }
    }

    // nupkg is a zip; Expand-Archive requires a .zip extension.
    let zip_path = cache.join("ort.zip");
    fs::copy(&nupkg, &zip_path).map_err(|e| e.to_string())?;
    let extract = cache.join("extract");
    let _ = fs::remove_dir_all(&extract);
    fs::create_dir_all(&extract).map_err(|e| e.to_string())?;
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_path.display(),
                extract.display()
            ),
        ])
        .status()
        .map_err(|e| format!("powershell: {e}"))?;
    if !status.success() {
        return Err("Expand-Archive failed".into());
    }

    let src = extract
        .join("runtimes")
        .join("win-x64")
        .join("native")
        .join("onnxruntime.dll");
    if !src.is_file() {
        return Err(format!("dll not found at {}", src.display()));
    }
    fs::copy(&src, cache.join("onnxruntime.dll")).map_err(|e| e.to_string())?;
    Ok(())
}
