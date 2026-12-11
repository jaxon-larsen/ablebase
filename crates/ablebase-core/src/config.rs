use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Host-local state shared across Desktop and CLI (`%LOCALAPPDATA%\ablebase\state.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HostState {
    pub last_db_path: Option<String>,
    pub semantic_ranking: bool,
    pub(crate) semantic_generation: u64,
}

impl HostState {
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(raw.trim_start_matches('\u{FEFF}')).unwrap_or_default()
    }

    fn update(path: &Path, edit: impl FnOnce(&mut Self)) -> Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let io_error = |e| Error::Internal(format!("update {}: {e}", path.display()));
        fs::create_dir_all(parent).map_err(io_error)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(io_error)?;
        fs2::FileExt::lock_exclusive(&lock).map_err(io_error)?;
        let mut state = match fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(raw.trim_start_matches('\u{FEFF}'))
                .map_err(|e| Error::Internal(format!("read {}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(io_error(e)),
        };
        edit(&mut state);
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(io_error)?;
        temp.write_all(&serde_json::to_vec_pretty(&state)?)
            .and_then(|()| temp.as_file().sync_all())
            .map_err(io_error)?;
        temp.persist(path).map_err(|e| io_error(e.error))?;
        Ok(())
    }

    pub(crate) fn save_semantic_ranking(enabled: bool) -> Result<()> {
        Self::save_semantic_ranking_to(&app_state_path(), enabled)
    }

    fn save_semantic_ranking_to(path: &Path, enabled: bool) -> Result<()> {
        Self::update(path, |state| {
            state.semantic_ranking = enabled;
            if !enabled {
                state.semantic_generation = state.semantic_generation.wrapping_add(1);
            }
        })
    }

    /// Return `last_db_path` only if it still exists on disk.
    pub fn load_last_db_path() -> Option<PathBuf> {
        Self::load_last_db_path_from(&app_state_path())
    }

    pub fn load_last_db_path_from(state_path: &Path) -> Option<PathBuf> {
        let state = Self::load_from(state_path);
        let raw = state.last_db_path?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let p = expand_path(trimmed);
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    }

    pub fn save_last_db_path(db_path: &Path) -> Result<()> {
        Self::save_last_db_path_to(&app_state_path(), db_path)
    }

    pub fn save_last_db_path_to(state_path: &Path, db_path: &Path) -> Result<()> {
        let abs = absolutize_path(db_path);
        Self::update(state_path, |state| {
            state.last_db_path = Some(abs.to_string_lossy().into_owned());
        })
    }
}

/// Host database discovery for CLI and Desktop (`ABLEBASE_DB` -> `state.json` -> app-data DB).
#[derive(Debug, Clone)]
pub struct Config {
    pub db_path: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            db_path: app_data_db_path(),
        }
    }
}

impl Config {
    /// Discover host DB path: `ABLEBASE_DB` -> `state.json` (`last_db_path` if present) -> app-data default.
    pub fn load() -> Self {
        let env_db = env::var("ABLEBASE_DB").ok();
        let last_db = HostState::load_last_db_path();
        Self {
            db_path: resolve_db_path(env_db.as_deref(), last_db.as_deref()),
        }
    }
}

pub fn resolve_db_path(env_db: Option<&str>, last_db: Option<&Path>) -> PathBuf {
    if let Some(raw) = env_db.map(str::trim).filter(|s| !s.is_empty()) {
        return expand_path(raw);
    }
    if let Some(p) = last_db {
        if p.is_file() {
            return p.to_path_buf();
        }
    }
    app_data_db_path()
}

/// Platform app-data library path (e.g. `%APPDATA%\ablebase\library.db`).
pub fn app_data_db_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ablebase")
        .join("library.db")
}

/// Platform local-app-data host state path (e.g. `%LOCALAPPDATA%\ablebase\state.json`).
pub fn app_state_path() -> PathBuf {
    #[cfg(windows)]
    let local_data = env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::data_local_dir);
    #[cfg(not(windows))]
    let local_data = dirs::data_local_dir();
    local_data
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ablebase")
        .join("state.json")
}

/// Platform local-app-data output directory (e.g. `%LOCALAPPDATA%\ablebase\output`).
pub fn app_local_output_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ablebase")
        .join("output")
}

fn absolutize_path(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn expand_path(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn default_uses_app_data_db() {
        let p = Config::default().db_path;
        assert!(p.ends_with(Path::new("ablebase").join("library.db")));
        assert!(p.is_absolute());
    }

    #[test]
    fn resolve_prefers_env_then_existing_state_then_default() {
        let dir = tempdir().unwrap();
        let existing = dir.path().join("custom.db");
        fs::write(&existing, b"").unwrap();
        let missing = dir.path().join("deleted.db");

        assert_eq!(
            resolve_db_path(Some("override.db"), Some(&existing)),
            PathBuf::from("override.db")
        );
        assert_eq!(resolve_db_path(None, Some(&existing)), existing);
        assert_eq!(resolve_db_path(None, Some(&missing)), app_data_db_path());
        assert_eq!(resolve_db_path(None, None), app_data_db_path());
    }

    #[test]
    fn host_state_roundtrip_and_ignores_missing_db() {
        let dir = tempdir().unwrap();
        let state_path = dir.path().join("state.json");
        let db_path = dir.path().join("my.db");
        fs::write(&db_path, b"").unwrap();

        HostState::save_last_db_path_to(&state_path, &db_path).unwrap();
        assert!(!HostState::load_from(&state_path).semantic_ranking);
        HostState::save_semantic_ranking_to(&state_path, true).unwrap();
        let loaded = HostState::load_last_db_path_from(&state_path).unwrap();
        assert_eq!(
            fs::canonicalize(&loaded).unwrap(),
            fs::canonicalize(&db_path).unwrap()
        );
        HostState::save_last_db_path_to(&state_path, &db_path).unwrap();
        assert!(HostState::load_from(&state_path).semantic_ranking);
        HostState::save_semantic_ranking_to(&state_path, false).unwrap();
        let state = HostState::load_from(&state_path);
        assert!(!state.semantic_ranking);
        assert_eq!(state.semantic_generation, 1);

        fs::remove_file(&db_path).unwrap();
        assert!(HostState::load_last_db_path_from(&state_path).is_none());
    }
}
