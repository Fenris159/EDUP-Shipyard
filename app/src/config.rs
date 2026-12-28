//! What the program remembers, apart from the fleet: `config.json` in its own folder.

use serde::{Deserialize, Serialize};
use shipyard_game::{Store, frontier::Status};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Applies when the system starts the program, not when the player does.
    pub start_in_tray: bool,
    /// Minimizing and closing the window leave the program in the tray.
    pub to_tray: bool,
    /// Whether to ask GitHub for new versions.
    pub updates: bool,
    /// The new version the player has looked at: it asks for no more attention.
    pub update_seen: String,
    /// Game folders the player chose; the others are detected.
    pub folders: BTreeMap<Store, PathBuf>,
    /// Commanders' names by their Frontier ID.
    pub commanders: BTreeMap<String, String>,
    pub commander: String,
    /// What is known of the link to Frontier, so that only its own buttons ask the system for the login.
    pub frontier: Status,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            start_in_tray: true,
            to_tray: true,
            updates: true,
            update_seen: String::new(),
            folders: BTreeMap::new(),
            commanders: BTreeMap::new(),
            commander: String::new(),
            frontier: Status::default(),
        }
    }
}

pub fn folder() -> PathBuf {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    if let Some(own) = from("SHIPYARD_CONFIG") {
        own
    } else if cfg!(windows) {
        from("APPDATA").unwrap_or_else(std::env::temp_dir).join("EDUP-Shipyard")
    } else {
        from("XDG_CONFIG_HOME").or_else(|| from("HOME").map(|h| h.join(".config"))).unwrap_or_else(std::env::temp_dir).join("edup-shipyard")
    }
}

impl Config {
    /// A file that cannot be read is set aside and not overwritten.
    pub fn open(folder: &Path) -> Self {
        let path = folder.join("config.json");
        let Ok(text) = fs::read(&path) else { return Self::default() };
        serde_json::from_slice(&text).unwrap_or_else(|_| {
            let _ = fs::rename(&path, path.with_extension("broken.json"));
            Self::default()
        })
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(folder)?;
            let temporary = folder.join("config.json.new");
            let mut file = fs::File::create(&temporary)?;
            file.write_all(&serde_json::to_vec_pretty(self)?)?;
            file.sync_all()?;
            shipyard_files::patiently(|| fs::rename(&temporary, folder.join("config.json")))
        };
        save().map_err(|e| format!("Settings could not be saved in {}: {e}", folder.display()))
    }
}
