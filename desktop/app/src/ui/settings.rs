//! Was sich DBR zwischen zwei Starts merkt: je Angabe eine Textdatei unter
//! `%APPDATA%\DBR`. Merken ist Komfort, ein Schreibfehler stört die Arbeit nicht.

use std::path::{Path, PathBuf};

pub const THEME: &str = "darstellung.txt";
pub const CATALOGS: &str = "katalogordner.txt";
pub const PROJECTS: &str = "projektordner.txt";

/// Ohne Ordner gilt alles nur bis zum Schließen.
#[derive(Clone, Default)]
pub struct Settings(Option<PathBuf>);

impl Settings {
    pub fn in_folder(folder: PathBuf) -> Self {
        Self(Some(folder))
    }

    pub fn of_user() -> Self {
        let folder = std::env::var_os("APPDATA");
        folder.map_or_else(Self::default, |folder| {
            Self::in_folder(Path::new(&folder).join("DBR"))
        })
    }

    pub fn read(&self, name: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.0.as_ref()?.join(name)).ok()?;
        Some(text.trim().to_owned()).filter(|text| !text.is_empty())
    }

    pub fn write(&self, name: &str, value: &str) {
        if let Some(folder) = &self.0 {
            let _ = std::fs::create_dir_all(folder);
            let _ = std::fs::write(folder.join(name), value);
        }
    }
}
