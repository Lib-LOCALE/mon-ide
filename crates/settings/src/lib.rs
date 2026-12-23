use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IdeSettings {
    pub theme: String,
    pub font_size: u32,
    pub tab_size: usize,
    pub autosave: bool,
    pub show_sidebar: bool,
    pub show_terminal: bool,
    pub open_files: Vec<PathBuf>,
    pub active_file: Option<PathBuf>,
}

impl Default for IdeSettings {
    fn default() -> Self {
        Self {
            theme: "frappe".to_string(),
            font_size: 14,
            tab_size: 4,
            autosave: false,
            show_sidebar: true,
            show_terminal: false,
            open_files: Vec::new(),
            active_file: None,
        }
    }
}

impl IdeSettings {
    pub fn config_path() -> Option<PathBuf> {
        #[cfg(windows)]
        let dossier = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let dossier = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        dossier.map(|dir| dir.join("io.github.lib_locale.mon_ide/settings.json"))
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|p| fs::read(&p).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self)?;
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        fs::write(path, json)
    }
}
