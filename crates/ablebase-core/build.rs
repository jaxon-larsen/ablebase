//! Locate / download Microsoft's ONNX Runtime shared library for ort `load-dynamic`.
//!
//! Build cache (matches `embed.rs`): `<cache>/ablebase/onnxruntime/<ORT_VERSION>/<lib>`
//! on Unix, or `<cache>/ablebase-build-cache/onnxruntime/<ORT_VERSION>/<lib>` on Windows,
//! where `<cache>` is `%LOCALAPPDATA%`, else `$XDG_CACHE_HOME`, else `$HOME/.cache`. The runtime is
//! installed there and nowhere else; it is never copied next to build outputs. After a successful
//! install the downloaded `.nupkg` and the `extract/` scratch directory are deleted, and sibling
//! version directories other than `<ORT_VERSION>` are pruned. A failed extraction removes
//! `extract/` but keeps the `.nupkg` for a retry.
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
use std::sync::OnceLock;

// Must match the major.minor expected by `ort` (via fastembed).
// The pin lives in ort-runtime.json so Desktop staging and this build script share it.
fn ort_version() -> &'static str {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION.get_or_init(|| {
        const SPEC: &str = include_str!("ort-runtime.json");
        let marker = "\"version\": \"";
        let start = SPEC
            .find(marker)
            .expect("ort-runtime.json is missing version")
            + marker.len();
        let end = SPEC[start..]
            .find('"')
            .expect("ort-runtime.json version is unterminated")
            + start;
        SPEC[start..end].to_string()
    })
}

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
    println!("cargo:rerun-if-changed=ort-runtime.json");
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

    cleanup_cache(&cache);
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
    let app_dir = if cfg!(windows) {
        "ablebase-build-cache"
    } else {
        "ablebase"
    };
    base.join(app_dir).join("onnxruntime").join(ort_version())
}

/// Remove download leftovers from the version directory and prune stale version directories
/// (`.../onnxruntime/<other-version>`). Best effort: a library that is still loaded (Windows)
/// or a read-only directory is simply left alone.
fn cleanup_cache(cache: &Path) {
    remove_download_artifacts(cache);
    let Some(root) = cache.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let looks_like_version = name
            .to_str()
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
        if path.is_dir() && looks_like_version && name != std::ffi::OsStr::new(ort_version()) {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// Delete the nupkg plus the extraction scratch (see [`remove_extract_scratch`]).
fn remove_download_artifacts(cache: &Path) {
    remove_with_retry(&cache.join(format!("Microsoft.ML.OnnxRuntime.{}.nupkg", ort_version())));
    remove_extract_scratch(cache);
}

/// Delete the `extract/` scratch dir and the `ort.zip` copy older builds made for
/// `Expand-Archive`.
fn remove_extract_scratch(cache: &Path) {
    remove_with_retry(&cache.join("ort.zip"));
    remove_with_retry(&cache.join("extract"));
}

/// Best-effort delete of a file or directory. Windows can hold a just-written file open for a
/// moment (antivirus scan, a child process handle still closing), so retry briefly.
fn remove_with_retry(path: &Path) {
    for attempt in 0..5 {
        let res = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        match res {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) if attempt < 4 => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(_) => return,
        }
    }
}

/// Copy `src` to `dest` via a temp file + rename so a half-written library is never visible.
fn install_runtime(src: &Path, dest: &Path) -> Result<(), String> {
    let tmp = dest.with_extension("tmp");
    fs::copy(src, &tmp).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&tmp, dest) {
        remove_with_retry(&tmp);
        // On Windows a running process that loaded the library keeps it locked, so it cannot be
        // replaced. The path is versioned, so an existing copy is already the right build.
        if dest.is_file() {
            return Ok(());
        }
        return Err(e.to_string());
    }
    Ok(())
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
                "cargo:warning=using system ONNX Runtime at {} (must be {}-compatible; set ORT_DYLIB_PATH to override)",
                p.display(),
                ort_version()
            );
            return Some(p);
        }
    }
    None
}

fn print_instructions(plat: &Platform, cache: &Path) {
    println!(
        "cargo:warning=ONNX Runtime {} ({}) not found. Embeddings need it at runtime; \
         lexical-only mode (ABLEBASE_LEXICAL_ONLY=1) does not.",
        ort_version(),
        plat.lib
    );
    println!(
        "cargo:warning=Fix: place {} in {}, or set ORT_DYLIB_PATH to a {} build \
         (download: https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/{}, \
         file runtimes/{}/native/{}).",
        plat.lib,
        cache.display(),
        ort_version(),
        ort_version(),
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
    let nupkg = cache.join(format!("Microsoft.ML.OnnxRuntime.{}.nupkg", ort_version()));
    let url = format!(
        "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/{}",
        ort_version()
    );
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

    let installed =
        extract_and_install(plat, &nupkg, &cache.join("extract"), &cache.join(plat.lib));
    match installed {
        Ok(()) => {
            remove_download_artifacts(cache);
            Ok(())
        }
        Err(e) => {
            // Keep the verified download (curl -f) so a retry or CI can reuse it; never leave a
            // half-extracted scratch dir behind.
            remove_extract_scratch(cache);
            Err(format!(
                "{e} (package kept at {}; delete it to force a fresh download)",
                nupkg.display()
            ))
        }
    }
}

fn extract_and_install(
    plat: &Platform,
    nupkg: &Path,
    extract: &Path,
    dest: &Path,
) -> Result<(), String> {
    let entry = format!("runtimes/{}/native/{}", plat.rid, plat.lib);
    remove_with_retry(extract);
    fs::create_dir_all(extract).map_err(|e| e.to_string())?;
    if plat.os == TargetOs::Windows {
        extract_windows(nupkg, extract, &entry)?;
    } else {
        extract_unix(nupkg, extract, &entry)?;
    }
    let src = extract.join(&entry);
    if !src.is_file() {
        return Err(format!(
            "{} not found in nupkg ({})",
            plat.lib,
            src.display()
        ));
    }
    install_runtime(&src, dest)
}

/// Extract one entry from the nupkg with .NET `ZipFile`.
///
/// Not `Expand-Archive`: it insists on a `.zip` extension (forcing a copy of the package), its
/// errors are non-terminating so `powershell.exe` can exit 0 without extracting anything, and
/// it unpacks every entry (long paths). Here errors are terminating, only the needed entry is
/// written, and the archive handle is disposed so the nupkg can be deleted afterwards.
fn extract_windows(nupkg: &Path, dest: &Path, entry: &str) -> Result<(), String> {
    let out = dest.join(entry);
    let out_dir = out.parent().unwrap_or(dest);
    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
         Add-Type -AssemblyName System.IO.Compression; \
         Add-Type -AssemblyName System.IO.Compression.FileSystem; \
         $zip = [System.IO.Compression.ZipFile]::OpenRead('{nupkg}'); \
         try {{ \
           $e = $zip.GetEntry('{entry}'); \
           if ($null -eq $e) {{ throw 'entry {entry} not found in package' }}; \
           [void][System.IO.Directory]::CreateDirectory('{out_dir}'); \
           [System.IO.Compression.ZipFileExtensions]::ExtractToFile($e, '{out}', $true) \
         }} finally {{ $zip.Dispose() }}",
        nupkg = ps_quote(nupkg),
        entry = entry.replace('\'', "''"),
        out_dir = ps_quote(out_dir),
        out = ps_quote(&out),
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .map_err(|e| format!("powershell: {e}"))?;
    if !status.success() || !out.is_file() {
        return Err(format!(
            "extracting {entry} with powershell failed ({status})"
        ));
    }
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
