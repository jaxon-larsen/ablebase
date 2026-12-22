//! Self-update helpers for standalone CLI and Desktop CLI co-updates.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use flate2::read::GzDecoder;
use semver::Version;
use serde::{Deserialize, Serialize};
use tar::Archive;
use zip::ZipArchive;

use crate::embed::sha256_hex;
use crate::error::{Error, Result};

pub const DEFAULT_RELEASES_BASE: &str =
    "https://github.com/jaxon-larsen/ablebase-releases/releases";

const METADATA_TIMEOUT: Duration = Duration::from_secs(15);
const ARCHIVE_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 2 * 1024 * 1024;
const USER_AGENT: &str = concat!("ablebase-updater/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CliUpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub artifact_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CliUpdateOutcome {
    pub cli_path: String,
    pub previous_version: String,
    pub updated_version: String,
    pub updated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LatestManifest {
    version: String,
}

pub fn platform_cli_artifact() -> Result<(&'static str, &'static str)> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Ok(("ablebase-cli-windows-x86_64.zip", "ablebase.exe"))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok(("ablebase-cli-linux-x86_64.tar.gz", "ablebase"))
    } else if cfg!(target_os = "macos") {
        Ok(("ablebase-cli-macos.tar.gz", "ablebase"))
    } else {
        Err(Error::InvalidParams(format!(
            "CLI self-update is not supported on {}/{}",
            env::consts::OS,
            env::consts::ARCH
        )))
    }
}

fn parse_version(raw: &str) -> Result<Version> {
    let trimmed = raw.trim().trim_start_matches('v');
    Version::parse(trimmed)
        .map_err(|e| Error::InvalidParams(format!("invalid version '{raw}': {e}")))
}

fn build_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn fetch_bytes(url: &str, timeout: Duration, limit: u64) -> Result<Vec<u8>> {
    let agent = build_agent(timeout);
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| Error::Internal(format!("fetch {url}: {e}")))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Internal(format!("fetch {url}: HTTP {status}")));
    }
    resp.into_body()
        .into_with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| Error::Internal(format!("read {url}: {e}")))
}

fn fetch_text(url: &str) -> Result<String> {
    let bytes = fetch_bytes(url, METADATA_TIMEOUT, MAX_METADATA_BYTES)?;
    String::from_utf8(bytes).map_err(|e| Error::Internal(format!("decode UTF-8 from {url}: {e}")))
}

fn base_trimmed(base_url: &str) -> &str {
    base_url.trim_end_matches('/')
}

pub fn parse_sha256sums(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(rest) = parts.next() else {
            continue;
        };
        let name = rest.trim().trim_start_matches('*');
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !name.is_empty() {
            let basename = Path::new(name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(name);
            map.insert(basename.to_string(), hash.to_ascii_lowercase());
        }
    }
    map
}

pub fn check_cli_update(current_version: &str) -> Result<CliUpdateCheck> {
    check_cli_update_at(DEFAULT_RELEASES_BASE, current_version)
}

pub fn check_cli_update_at(base_url: &str, current_version: &str) -> Result<CliUpdateCheck> {
    let (artifact_name, _) = platform_cli_artifact()?;
    let current = parse_version(current_version)?;
    let url = format!("{}/latest/download/latest.json", base_trimmed(base_url));
    let manifest_raw = fetch_text(&url)?;
    let manifest: LatestManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| Error::Internal(format!("parse {url}: {e}")))?;
    let latest = parse_version(&manifest.version)?;
    Ok(CliUpdateCheck {
        current_version: current.to_string(),
        latest_version: latest.to_string(),
        update_available: latest > current,
        artifact_name: artifact_name.to_string(),
    })
}

pub fn install_cli_update(
    target_exe: &Path,
    current_version: &str,
    target_version: Option<&str>,
) -> Result<CliUpdateOutcome> {
    install_cli_update_at(
        DEFAULT_RELEASES_BASE,
        target_exe,
        current_version,
        target_version,
    )
}

pub fn install_cli_update_at(
    base_url: &str,
    target_exe: &Path,
    current_version: &str,
    target_version: Option<&str>,
) -> Result<CliUpdateOutcome> {
    let (artifact_name, bin_name) = platform_cli_artifact()?;
    let current = parse_version(current_version)?;
    let target_ver = match target_version {
        Some(v) => parse_version(v)?,
        None => {
            let check = check_cli_update_at(base_url, &current.to_string())?;
            parse_version(&check.latest_version)?
        }
    };

    if target_ver <= current {
        return Ok(CliUpdateOutcome {
            cli_path: target_exe.to_string_lossy().to_string(),
            previous_version: current.to_string(),
            updated_version: current.to_string(),
            updated: false,
            skipped_reason: Some("already up to date".into()),
        });
    }

    let base = base_trimmed(base_url);
    let tag = format!("v{target_ver}");
    let sums_url = format!("{base}/download/{tag}/SHA256SUMS.txt");
    let sums_raw = fetch_text(&sums_url)?;
    let sums = parse_sha256sums(&sums_raw);
    let expected_sha = sums.get(artifact_name).ok_or_else(|| {
        Error::Internal(format!(
            "checksums at {sums_url} do not list {artifact_name}"
        ))
    })?;

    let archive_url = format!("{base}/download/{tag}/{artifact_name}");
    let archive_bytes = fetch_bytes(&archive_url, ARCHIVE_TIMEOUT, MAX_ARCHIVE_BYTES)?;
    let actual_sha = sha256_hex(&archive_bytes);
    if !actual_sha.eq_ignore_ascii_case(expected_sha) {
        return Err(Error::Internal(format!(
            "SHA-256 mismatch for {artifact_name}: expected {expected_sha}, got {actual_sha}"
        )));
    }

    let resolved = resolve_cli_target(target_exe);
    let target_exe = resolved.as_path();

    let target_dir = target_exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| Error::InvalidParams("invalid target executable path".into()))?;
    fs::create_dir_all(target_dir).map_err(|e| {
        Error::Internal(format!(
            "prepare CLI directory {}: {e}",
            target_dir.display()
        ))
    })?;

    let stage_dir = tempfile::Builder::new()
        .prefix(".ablebase-update-")
        .tempdir_in(target_dir)
        .map_err(|e| Error::Internal(format!("create staging directory: {e}")))?;

    let staged_files = extract_archive_flat(artifact_name, &archive_bytes, stage_dir.path())?;
    if staged_files
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
        != staged_files.len()
    {
        return Err(Error::InvalidParams("duplicate CLI archive entry".into()));
    }
    let has_bin = staged_files.iter().any(|name| name == bin_name);
    if !has_bin {
        return Err(Error::Internal(format!(
            "downloaded archive {artifact_name} did not contain {bin_name}"
        )));
    }

    let runtime = if cfg!(windows) {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    if staged_files
        .iter()
        .any(|file| file != bin_name && file != runtime)
    {
        return Err(Error::InvalidParams("unexpected CLI archive entry".into()));
    }
    crate::upgrade::retain_reader(target_exe)?;
    // Keep the complete previous set until every replacement succeeds.
    let mut installed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let install = (|| {
        for name in &staged_files {
            let src = stage_dir.path().join(name);
            let dest = if name == bin_name {
                target_exe.to_path_buf()
            } else {
                target_dir.join(name)
            };
            if dest.is_dir() {
                return Err(Error::Conflict(format!("directory at {}", dest.display())));
            }
            let previous = if dest.exists() {
                let backup = stage_dir.path().join(format!("{name}.previous"));
                fs::rename(&dest, &backup).map_err(|e| {
                    Error::Internal(format!("stage previous {}: {e}", dest.display()))
                })?;
                Some(backup)
            } else {
                None
            };
            installed.push((dest.clone(), previous));
            install_staged_file(&src, &dest, name == bin_name)?;
        }
        Ok(())
    })();
    if let Err(error) = install {
        for (dest, previous) in installed.into_iter().rev() {
            let rollback = if let Some(backup) = previous {
                fs::rename(backup, &dest)
            } else if dest.exists() {
                fs::remove_file(&dest)
            } else {
                Ok(())
            };
            if let Err(restore) = rollback {
                let recovery = stage_dir.keep();
                return Err(Error::Internal(format!(
                    "{error}, rollback failed: {restore}. Recovery files: {}",
                    recovery.display()
                )));
            }
        }
        return Err(error);
    }

    Ok(CliUpdateOutcome {
        cli_path: target_exe.to_string_lossy().to_string(),
        previous_version: current.to_string(),
        updated_version: target_ver.to_string(),
        updated: true,
        skipped_reason: None,
    })
}

fn validate_flat_archive_name(rel: &Path) -> Result<Option<String>> {
    let mut normals = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => normals.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Error::Internal(format!(
                    "unsafe path in CLI archive: {}",
                    rel.display()
                )));
            }
        }
    }
    if normals.len() != 1 {
        return Ok(None);
    }
    let name = normals[0]
        .to_str()
        .ok_or_else(|| Error::Internal("non-UTF-8 entry in CLI archive".into()))?
        .to_string();
    if name.contains([':', '\\']) {
        return Err(Error::InvalidParams("unsafe archive name".into()));
    }
    Ok(Some(name))
}

fn extract_archive_flat(
    artifact_name: &str,
    archive_bytes: &[u8],
    dest_dir: &Path,
) -> Result<Vec<String>> {
    let mut names = Vec::new();
    if artifact_name.ends_with(".zip") {
        let mut zip = ZipArchive::new(Cursor::new(archive_bytes))
            .map_err(|e| Error::Internal(format!("open zip archive {artifact_name}: {e}")))?;
        for idx in 0..zip.len() {
            let mut file = zip
                .by_index(idx)
                .map_err(|e| Error::Internal(format!("read zip entry {idx}: {e}")))?;
            if file.is_dir() {
                continue;
            }
            let enclosed = file
                .enclosed_name()
                .ok_or_else(|| Error::Internal("unsafe path in zip archive".into()))?;
            let Some(name) = validate_flat_archive_name(&enclosed)? else {
                continue;
            };
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)
                .map_err(|e| Error::Internal(format!("read {name} from zip: {e}")))?;
            fs::write(dest_dir.join(&name), &buf)
                .map_err(|e| Error::Internal(format!("write staged {name}: {e}")))?;
            names.push(name);
        }
    } else if artifact_name.ends_with(".tar.gz") {
        let gz = GzDecoder::new(Cursor::new(archive_bytes));
        let mut archive = Archive::new(gz);
        let entries = archive
            .entries()
            .map_err(|e| Error::Internal(format!("open tar.gz archive {artifact_name}: {e}")))?;
        for entry_res in entries {
            let mut entry =
                entry_res.map_err(|e| Error::Internal(format!("read tar entry: {e}")))?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let entry_path = entry
                .path()
                .map_err(|e| Error::Internal(format!("read tar path: {e}")))?
                .into_owned();
            let Some(name) = validate_flat_archive_name(&entry_path)? else {
                continue;
            };
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| Error::Internal(format!("read {name} from tar: {e}")))?;
            fs::write(dest_dir.join(&name), &buf)
                .map_err(|e| Error::Internal(format!("write staged {name}: {e}")))?;
            names.push(name);
        }
    } else {
        return Err(Error::InvalidParams(format!(
            "unsupported CLI archive format: {artifact_name}"
        )));
    }
    Ok(names)
}

fn install_staged_file(src: &Path, dest: &Path, executable: bool) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if executable {
            fs::set_permissions(src, fs::Permissions::from_mode(0o755))
                .map_err(|e| Error::Internal(format!("chmod {}: {e}", src.display())))?;
        }
    }
    let _ = executable;

    fs::rename(src, dest).map_err(|e| Error::Internal(format!("install {}: {e}", dest.display())))
}

/// Locate a user-installed standalone `ablebase` CLI executable if present on the machine.
pub fn detect_installed_cli() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "ablebase.exe"
    } else {
        "ablebase"
    };
    let mut candidates = Vec::new();
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            candidates.push(dir.join(bin_name));
        }
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local/bin").join(bin_name));
    }
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("ablebase").join(bin_name));
        candidates.push(local.join("ablebase").join("bin").join(bin_name));
        // Installed layout used on Windows and Linux: .../Ablebase/cli/ablebase
        candidates.push(local.join("Ablebase").join("cli").join(bin_name));
        candidates.push(local.join("ablebase").join("cli").join(bin_name));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| resolve_cli_target(&p))
}

/// Follow a symlink so an update replaces the real CLI binary, not the link.
fn resolve_cli_target(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn probe_cli_version(cli_path: &Path) -> Result<Option<String>> {
    let out = Command::new(cli_path)
        .arg("--version")
        .output()
        .map_err(|e| Error::Internal(format!("run {} --version: {e}", cli_path.display())))?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let token = text.split_whitespace().last().unwrap_or("").trim();
    if token.is_empty() {
        return Ok(None);
    }
    Ok(parse_version(token).ok().map(|v| v.to_string()))
}

/// Called by Desktop right before relaunch to keep any detected local CLI on the same release.
pub fn sync_installed_cli(target_version: &str) -> Result<Option<CliUpdateOutcome>> {
    sync_installed_cli_at(DEFAULT_RELEASES_BASE, target_version)
}

pub fn sync_installed_cli_at(
    base_url: &str,
    target_version: &str,
) -> Result<Option<CliUpdateOutcome>> {
    let Some(cli_path) = detect_installed_cli() else {
        return Ok(None);
    };
    let installed = probe_cli_version(&cli_path)?.unwrap_or_else(|| "0.0.0".to_string());
    match install_cli_update_at(base_url, &cli_path, &installed, Some(target_version)) {
        Ok(outcome) => Ok(Some(outcome)),
        Err(e) => Ok(Some(CliUpdateOutcome {
            cli_path: cli_path.to_string_lossy().to_string(),
            previous_version: installed,
            updated_version: target_version.trim_start_matches('v').to_string(),
            updated: false,
            skipped_reason: Some(e.to_string()),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn build_test_archive(artifact_name: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        if artifact_name.ends_with(".zip") {
            let mut cursor = Cursor::new(Vec::new());
            {
                let mut writer = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default();
                for (name, content) in files {
                    writer.start_file(*name, opts).unwrap();
                    writer.write_all(content).unwrap();
                }
                writer.finish().unwrap();
            }
            cursor.into_inner()
        } else {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            {
                let mut tar_builder = tar::Builder::new(&mut encoder);
                for (name, content) in files {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(content.len() as u64);
                    header.set_mode(0o755);
                    header.set_cksum();
                    tar_builder
                        .append_data(&mut header, *name, *content)
                        .unwrap();
                }
                tar_builder.finish().unwrap();
            }
            encoder.finish().unwrap()
        }
    }

    fn spawn_mock_release_server(routes: Vec<(String, Vec<u8>, u16)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(routes.len() + 4) {
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                        break;
                    }
                }
                let req_path = request_line.split_whitespace().nth(1).unwrap_or("");
                if let Some((_, body, status)) = routes.iter().find(|(p, _, _)| p == req_path) {
                    let header = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(body);
                } else {
                    let msg = b"not found";
                    let header = format!(
                        "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        msg.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(msg);
                }
            }
        });
        format!("http://{addr}/releases")
    }

    #[test]
    fn parse_sha256sums_handles_standard_and_binary_formats() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let parsed = parse_sha256sums(&format!(
            "# comment\n{h1}  ablebase-cli-linux-x86_64.tar.gz\n{h2} *dir/ablebase-cli-windows-x86_64.zip\ninvalid line\n"
        ));
        assert_eq!(parsed.get("ablebase-cli-linux-x86_64.tar.gz"), Some(&h1));
        assert_eq!(
            parsed.get("ablebase-cli-windows-x86_64.zip"),
            Some(&h2.to_ascii_lowercase())
        );
    }

    #[test]
    fn check_and_install_verifies_checksum_and_replaces_binary() {
        let (artifact_name, bin_name) = platform_cli_artifact().unwrap();
        let new_bin = b"#!/bin/sh\necho ablebase 0.2.1\n";
        let ort_lib = if cfg!(windows) {
            "onnxruntime.dll"
        } else if cfg!(target_os = "macos") {
            "libonnxruntime.dylib"
        } else {
            "libonnxruntime.so"
        };
        let archive = build_test_archive(
            artifact_name,
            &[(bin_name, new_bin), (ort_lib, b"fake-ort")],
        );
        let sum = sha256_hex(&archive);
        let sums_txt = format!("{sum}  {artifact_name}\n");
        let manifest = r#"{"version":"0.2.1","platforms":{}}"#.as_bytes().to_vec();

        let base = spawn_mock_release_server(vec![
            (
                "/releases/latest/download/latest.json".into(),
                manifest,
                200,
            ),
            (
                "/releases/download/v0.2.1/SHA256SUMS.txt".into(),
                sums_txt.into_bytes(),
                200,
            ),
            (
                format!("/releases/download/v0.2.1/{artifact_name}"),
                archive,
                200,
            ),
        ]);

        let dir = tempfile::tempdir().unwrap();
        let target_exe = dir.path().join(bin_name);
        fs::write(&target_exe, b"old-binary").unwrap();

        let unrelated = dir.path().join("notes.old");
        fs::write(&unrelated, b"keep").unwrap();
        let check = check_cli_update_at(&base, "0.2.0").unwrap();
        assert!(check.update_available);
        assert_eq!(check.latest_version, "0.2.1");

        let outcome = install_cli_update_at(&base, &target_exe, "0.2.0", None).unwrap();
        assert!(outcome.updated);
        assert_eq!(fs::read(unrelated).unwrap(), b"keep");
        assert_eq!(outcome.updated_version, "0.2.1");
        assert_eq!(fs::read(&target_exe).unwrap(), new_bin);
        assert_eq!(fs::read(dir.path().join(ort_lib)).unwrap(), b"fake-ort");
    }

    #[test]
    fn install_rejects_bad_checksum_without_touching_binary() {
        let (artifact_name, bin_name) = platform_cli_artifact().unwrap();
        let archive = build_test_archive(artifact_name, &[(bin_name, b"tampered")]);
        let bad_sums = format!("{}  {artifact_name}\n", "0".repeat(64));

        let base = spawn_mock_release_server(vec![
            (
                "/releases/download/v0.2.1/SHA256SUMS.txt".into(),
                bad_sums.into_bytes(),
                200,
            ),
            (
                format!("/releases/download/v0.2.1/{artifact_name}"),
                archive,
                200,
            ),
        ]);

        let dir = tempfile::tempdir().unwrap();
        let target_exe = dir.path().join(bin_name);
        fs::write(&target_exe, b"original").unwrap();

        let err = install_cli_update_at(&base, &target_exe, "0.2.0", Some("0.2.1")).unwrap_err();
        assert!(err.to_string().contains("SHA-256 mismatch"), "{err}");
        assert_eq!(fs::read(&target_exe).unwrap(), b"original");
    }

    #[cfg(unix)]
    #[test]
    fn install_follows_symlink_and_replaces_resolved_target() {
        let (artifact_name, bin_name) = platform_cli_artifact().unwrap();
        let new_bin = b"#!/bin/sh\necho ablebase 0.2.1\n";
        let archive = build_test_archive(artifact_name, &[(bin_name, new_bin)]);
        let sum = sha256_hex(&archive);
        let sums_txt = format!("{sum}  {artifact_name}\n");

        let base = spawn_mock_release_server(vec![
            (
                "/releases/download/v0.2.1/SHA256SUMS.txt".into(),
                sums_txt.into_bytes(),
                200,
            ),
            (
                format!("/releases/download/v0.2.1/{artifact_name}"),
                archive,
                200,
            ),
        ]);

        let dir = tempfile::tempdir().unwrap();
        let real_dir = dir.path().join("Ablebase").join("cli");
        let bin_dir = dir.path().join("bin");
        fs::create_dir_all(&real_dir).unwrap();
        fs::create_dir_all(&bin_dir).unwrap();

        let real_exe = real_dir.join(bin_name);
        let symlink_exe = bin_dir.join(bin_name);
        fs::write(&real_exe, b"old-binary").unwrap();
        std::os::unix::fs::symlink(&real_exe, &symlink_exe).unwrap();

        let outcome = install_cli_update_at(&base, &symlink_exe, "0.2.0", Some("0.2.1")).unwrap();
        assert!(outcome.updated);
        assert!(symlink_exe
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&real_exe).unwrap(), new_bin);
    }
}
