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
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_path")]
    pub path: String,
}

fn default_db_path() -> String {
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
                path: default_db_path(),
            },
            pack: PackConfig {
                page_target: default_page_target(),
            },
            render: RenderConfig::default(),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: default_db_path(),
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
    /// Discover config: `SKILLSBASE_CONFIG` → upward `skillsbase.toml` → defaults.
    pub fn load() -> Result<Self> {
        if let Ok(path) = env::var("SKILLSBASE_CONFIG") {
            return Self::from_file(Path::new(&path));
        }
        let cwd = env::current_dir().map_err(|e| Error::Internal(e.to_string()))?;
        if let Some(path) = find_upward(&cwd, "skillsbase.toml") {
            return Self::from_file(&path);
        }
        Ok(Self::default())
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Internal(format!("read config {}: {e}", path.display())))?;
        toml::from_str(&text)
            .map_err(|e| Error::Internal(format!("parse config {}: {e}", path.display())))
    }

    pub fn database_path(&self) -> PathBuf {
        expand_path(&self.database.path)
    }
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
}
