use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};

/// V1 keys only — docs/config.md
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub pack: PackConfig,
    #[serde(default)]
    pub render: RenderConfig,
    /// Directory containing the loaded `skillsbase.toml`, if any.
    #[serde(skip)]
    pub config_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_path_placeholder")]
    pub path: String,
}

/// Placeholder for serde; `Config::load` / `Default` replace with app-data when no file.
fn default_db_path_placeholder() -> String {
    "library.db".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct PackConfig {
    #[serde(default = "default_page_target")]
    pub page_target: f32,
}

fn default_page_target() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct RenderConfig {
    #[serde(default = "default_template")]
    pub template: String,
    #[serde(default)]
    pub presentation: PresentationConfig,
}

fn default_template() -> String {
    "default".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct PresentationConfig {
    #[serde(default = "default_section_order")]
    pub section_order: Vec<String>,
    #[serde(default = "default_skill_headings")]
    pub skill_headings: Vec<String>,
    #[serde(default)]
    pub show_project_type: bool,
}

fn default_section_order() -> Vec<String> {
    crate::presentation::default_section_order()
}

fn default_skill_headings() -> Vec<String> {
    crate::presentation::SKILL_HEADINGS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            database: DatabaseConfig {
                path: app_data_db_path().to_string_lossy().into_owned(),
            },
            pack: PackConfig {
                page_target: default_page_target(),
            },
            render: RenderConfig::default(),
            config_dir: None,
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: app_data_db_path().to_string_lossy().into_owned(),
        }
    }
}

impl Default for PackConfig {
    fn default() -> Self {
        Self {
            page_target: default_page_target(),
        }
    }
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            template: default_template(),
            presentation: PresentationConfig::default(),
        }
    }
}

impl Default for PresentationConfig {
    fn default() -> Self {
        Self {
            section_order: default_section_order(),
            skill_headings: default_skill_headings(),
            show_project_type: false,
        }
    }
}

impl Config {
    /// Discover config: `ABLEBASE_CONFIG` / `SKILLSBASE_CONFIG` → upward `ablebase.toml` / `skillsbase.toml` → app-data defaults.
    /// `ABLEBASE_DB` / `SKILLSBASE_DB` overrides the database path when set.
    pub fn load() -> Result<Self> {
        let mut cfg = if let Ok(path) = env::var("ABLEBASE_CONFIG").or_else(|_| env::var("SKILLSBASE_CONFIG")) {
            Self::from_file(Path::new(&path))?
        } else {
            let cwd = env::current_dir().map_err(|e| Error::Internal(e.to_string()))?;
            if let Some(path) = find_upward(&cwd, "ablebase.toml").or_else(|| find_upward(&cwd, "skillsbase.toml")) {
                Self::from_file(&path)?
            } else {
                Self::default()
            }
        };
        if let Ok(db) = env::var("ABLEBASE_DB").or_else(|_| env::var("SKILLSBASE_DB")) {
            cfg.database.path = db;
            cfg.config_dir = None; // absolute/env path — don't join config dir
        }
        Ok(cfg)
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Internal(format!("read config {}: {e}", path.display())))?;
        let mut cfg: Config = toml::from_str(&text)
            .map_err(|e| Error::Internal(format!("parse config {}: {e}", path.display())))?;
        cfg.config_dir = path.parent().map(|p| p.to_path_buf());
        Ok(cfg)
    }

    pub fn database_path(&self) -> PathBuf {
        let raw = expand_path(&self.database.path);
        if raw.is_absolute() {
            raw
        } else if let Some(dir) = &self.config_dir {
            dir.join(raw)
        } else {
            raw
        }
    }
}

/// Platform app-data library path (e.g. `%APPDATA%\ablebase\library.db`).
pub fn app_data_db_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let ablebase_path = base.join("ablebase").join("library.db");
    if ablebase_path.exists() {
        return ablebase_path;
    }
    let skillsbase_path = base.join("skillsbase").join("library.db");
    if skillsbase_path.exists() {
        return skillsbase_path;
    }
    ablebase_path
}

fn find_upward(start: &Path, name: &str) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            return None;
        }
    }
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

    #[test]
    fn default_config_parses_empty_toml() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.pack.page_target, 1.0);
        assert_eq!(c.render.template, "default");
        assert!(!c.render.presentation.show_project_type);
        assert_eq!(c.render.presentation.skill_headings.len(), 5);
    }

    #[test]
    fn default_uses_app_data_db() {
        let c = Config::default();
        let p = c.database_path();
        assert!(
            p.ends_with(Path::new("ablebase").join("library.db"))
                || p.ends_with(Path::new("skillsbase").join("library.db"))
        );
        assert!(p.is_absolute());
    }

    #[test]
    fn relative_db_resolves_against_config_dir() {
        let mut c = Config::default();
        c.database.path = "dogfood.db".into();
        c.config_dir = Some(PathBuf::from("C:/proj"));
        assert_eq!(c.database_path(), PathBuf::from("C:/proj/dogfood.db"));
    }
}
