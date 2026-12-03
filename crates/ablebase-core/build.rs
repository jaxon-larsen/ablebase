//! Locate / download Microsoft's ONNX Runtime shared library for ort `load-dynamic`.
//!
//! Cache layout (matches `embed.rs`): `<cache>/ablebase/onnxruntime/<ver>/<lib>` where `<cache>` is
//! `%LOCALAPPDATA%`, else `$XDG_CACHE_HOME`, else `$HOME/.cache`.
//!
//! - Windows: downloads `runtimes/win-x64/native/onnxruntime.dll` from the NuGet package.
//! - Linux:   `runtimes/linux-x64|linux-arm64/native/libonnxruntime.so`.
//! - macOS:   `runtimes/osx-arm64|osx-x64/native/libonnxruntime.dylib`.
//!
//! Env knobs: `ORT_DYLIB_PATH` (use as-is), `ABLEBASE_SKIP_ORT_DOWNLOAD=1` (never hit the network).
//! On success sets `cargo:rustc-env=ABLEBASE_ORT_DLL=<path>`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// Must match the major.minor expected by `ort` (via fastembed).
const ORT_VERSION: &str = "1.24.4";

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
enum TargetOs {
    Windows,
    Linux,
    Darwin,
}

struct Platform {
    os: TargetOs,
    /// NuGet runtime id, e.g. `linux-x64`.
    rid: &'static str,
    /// Shared library file name inside `runtimes/<rid>/native/`.
    lib: &'static str,
}

fn platform(target: &str) -> Option<Platform> {
    let arm = target.starts_with("aarch64");
    let x64 = target.starts_with("x86_64");
    if target.contains("windows") {
        x64.then_some(Platform {
            os: TargetOs::Windows,
            rid: "win-x64",
            lib: "onnxruntime.dll",
        })
    } else if target.contains("apple") {
        let rid = if arm {
            "osx-arm64"
        } else if x64 {
            "osx-x64"
        } else {
            return None;
        };
        Some(Platform {
            os: TargetOs::Darwin,
            rid,
            lib: "libonnxruntime.dylib",
        })
    } else if target.contains("linux") {
        let rid = if arm {
            "linux-arm64"
        } else if x64 {
            "linux-x64"
        } else {
            return None;
        };
        Some(Platform {
            os: TargetOs::Linux,
            rid,
            lib: "libonnxruntime.so",
        })
    } else {
        None
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=ORT_DYLIB_PATH");
    println!("cargo:rerun-if-env-changed=ABLEBASE_SKIP_ORT_DOWNLOAD");

    let target = env::var("TARGET").unwrap_or_default();
    let Some(plat) = platform(&target) else {
        println!("cargo:warning=ablebase-core: no ONNX Runtime packaging for target '{target}'; set ORT_DYLIB_PATH at runtime or use ABLEBASE_LEXICAL_ONLY=1");
        return;
    };

    let cache = cache_dir();
    let cached = cache.join(plat.lib);

    // An explicit ORT_DYLIB_PATH always beats the cached copy.
    let found = if let Some(p) = env::var_os("ORT_DYLIB_PATH")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        Some(p)
    } else if cached.is_file() {
        Some(cached.clone())
    } else {
        try_download(&plat, &cache, &cached).or_else(|| search_system(&plat))
    };

    let Some(lib) = found else {
        print_instructions(&plat, &cache);
        return;
    };

    copy_beside_outputs(&lib, plat.lib);
    println!("cargo:rustc-env=ABLEBASE_ORT_DLL={}", lib.display());
}

fn try_download(plat: &Platform, cache: &Path, cached: &Path) -> Option<PathBuf> {
    if env::var("ABLEBASE_SKIP_ORT_DOWNLOAD").is_ok_and(|v| !v.is_empty() && v != "0") {
        println!("cargo:warning=ABLEBASE_SKIP_ORT_DOWNLOAD set; not downloading ONNX Runtime");
        return None;
    }
    match download_ort(plat, cache) {
        Ok(()) if cached.is_file() => Some(cached.to_path_buf()),
        Ok(()) => None,
        Err(e) => {
            println!("cargo:warning=ONNX Runtime download failed: {e}");
            None
        }
    }
}

fn cache_dir() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".ablebase"));
    base.join("ablebase").join("onnxruntime").join(ORT_VERSION)
}

/// Copy beside build outputs so `cargo run` / tests can find the library next to the binary.
fn copy_beside_outputs(lib: &Path, name: &str) {
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    // OUT_DIR is .../target/<profile>/build/ablebase-core-xxx/out; walk up to target/<profile>.
    let mut profile_dir = PathBuf::from(&out_dir);
    for _ in 0..3 {
        profile_dir.pop();
    }
    let _ = fs::copy(lib, profile_dir.join(name));
    let _ = fs::copy(lib, profile_dir.join("deps").join(name));
}

fn search_system(plat: &Platform) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    match plat.os {
        TargetOs::Linux => {
            for d in [
                "/usr/lib",
                "/usr/lib64",
                "/usr/local/lib",
                "/usr/lib/x86_64-linux-gnu",
                "/usr/lib/aarch64-linux-gnu",
                "/opt/onnxruntime/lib",
            ] {
                dirs.push(d.into());
            }
        }
        TargetOs::Darwin => {
            for d in [
                "/opt/homebrew/lib",
                "/opt/homebrew/opt/onnxruntime/lib",
                "/usr/local/lib",
                "/usr/local/opt/onnxruntime/lib",
            ] {
                dirs.push(d.into());
            }
        }
        TargetOs::Windows => return None,
    }
    if let Some(dir) = env::var_os("ONNXRUNTIME_LIB_DIR") {
        dirs.insert(0, PathBuf::from(dir));
    }
    for d in dirs {
        let p = d.join(plat.lib);
        if p.is_file() {
            println!(
                "cargo:warning=using system ONNX Runtime at {} (must be {ORT_VERSION}-compatible; set ORT_DYLIB_PATH to override)",
                p.display()
            );
            return Some(p);
        }
    }
    None
}

fn print_instructions(plat: &Platform, cache: &Path) {
    println!(
        "cargo:warning=ONNX Runtime {ORT_VERSION} ({}) not found. Embeddings need it at runtime; \
         lexical-only mode (ABLEBASE_LEXICAL_ONLY=1) does not.",
        plat.lib
    );
    println!(
        "cargo:warning=Fix: place {} in {}, or set ORT_DYLIB_PATH to a {ORT_VERSION} build \
         (download: https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/{ORT_VERSION}, \
         file runtimes/{}/native/{}).",
        plat.lib,
        cache.display(),
        plat.rid,
        plat.lib
    );
}

/// Escape a path for use inside a single-quoted PowerShell string (`'` -> `''`).
fn ps_quote(p: &Path) -> String {
    p.display().to_string().replace('\'', "''")
}

fn curl_program(os: TargetOs) -> &'static str {
    if os == TargetOs::Windows {
        "curl.exe"
    } else {
        "curl"
    }
}

fn download_ort(plat: &Platform, cache: &Path) -> Result<(), String> {
    fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let nupkg = cache.join(format!("Microsoft.ML.OnnxRuntime.{ORT_VERSION}.nupkg"));
    let url =
        format!("https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/{ORT_VERSION}");
    if !nupkg.is_file() {
        let status = Command::new(curl_program(plat.os))
            .args(["-fsSL", "-o"])
            .arg(&nupkg)
            .arg(&url)
            .status()
            .map_err(|e| format!("curl: {e}"))?;
        if !status.success() {
            let _ = fs::remove_file(&nupkg);
            return Err(format!("curl failed downloading {url}"));
        }
    }

    let entry = format!("runtimes/{}/native/{}", plat.rid, plat.lib);
    let extract = cache.join("extract");
    let _ = fs::remove_dir_all(&extract);
    fs::create_dir_all(&extract).map_err(|e| e.to_string())?;

    if plat.os == TargetOs::Windows {
        // nupkg is a zip; Expand-Archive requires a .zip extension.
        let zip_path = cache.join("ort.zip");
        fs::copy(&nupkg, &zip_path).map_err(|e| e.to_string())?;
        let status = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    ps_quote(&zip_path),
                    ps_quote(&extract)
                ),
            ])
            .status()
            .map_err(|e| format!("powershell: {e}"))?;
        if !status.success() {
            return Err("Expand-Archive failed".into());
        }
    } else {
        extract_unix(&nupkg, &extract, &entry)?;
    }

    let src = extract.join(&entry);
    if !src.is_file() {
        return Err(format!("{} not found in nupkg ({})", plat.lib, src.display()));
    }
    fs::copy(&src, cache.join(plat.lib)).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&extract);
    Ok(())
}

/// Extract a single entry from the nupkg (zip) using whichever tool is available.
fn extract_unix(nupkg: &Path, dest: &Path, entry: &str) -> Result<(), String> {
    let attempts: [(&str, Vec<std::ffi::OsString>); 3] = [
        (
            "unzip",
            vec![
                "-q".into(),
                "-o".into(),
                nupkg.into(),
                entry.into(),
                "-d".into(),
                dest.into(),
            ],
        ),
        // bsdtar (macOS, many Linux distros) reads zip archives.
        (
            "bsdtar",
            vec![
                "-xf".into(),
                nupkg.into(),
                "-C".into(),
                dest.into(),
                entry.into(),
            ],
        ),
        (
            "python3",
            vec![
                "-m".into(),
                "zipfile".into(),
                "-e".into(),
                nupkg.into(),
                dest.into(),
            ],
        ),
    ];
    let mut last = String::from("no extractor found (need unzip, bsdtar, or python3)");
    for (prog, args) in attempts {
        match Command::new(prog).args(&args).status() {
            Ok(s) if s.success() && dest.join(entry).is_file() => return Ok(()),
            Ok(s) => last = format!("{prog} exited with {s}"),
            Err(e) => last = format!("{prog}: {e}"),
        }
    }
    Err(last)
}
