//! Wo die Stammdateien von DanBasic 8 liegen. Fenster und Kommandozeile suchen
//! in derselben Reihenfolge, das Fenster zusätzlich zuerst im gewählten Ordner.

use std::path::{Path, PathBuf};

/// Heizkörperkatalog nach VDI 3805.
pub const VDI_FILE: &str = "DB8vdi.db3";
/// Armaturenstamm mit den Ventilfamilien.
pub const STA_FILE: &str = "db8sta.db3";
/// Ordner einer üblichen DanBasic-Installation.
pub const INSTALLED_FOLDER: &str = r"C:\Danfoss\DanBasic8\Stamm";

/// Beide Dateien gehören zusammen und werden nie aus zwei Ordnern gemischt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogFolder(PathBuf);

impl CatalogFolder {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn vdi(&self) -> PathBuf {
        self.file(VDI_FILE)
    }

    pub fn sta(&self) -> PathBuf {
        self.file(STA_FILE)
    }

    /// Der Installationspfad behält auch außerhalb von Windows seine Schreibweise.
    fn file(&self, name: &str) -> PathBuf {
        if self.0 == Path::new(INSTALLED_FOLDER) {
            PathBuf::from(format!(r"{INSTALLED_FOLDER}\{name}"))
        } else {
            self.0.join(name)
        }
    }

    /// Welche der beiden Dateien fehlen.
    pub fn missing(&self) -> Vec<&'static str> {
        [(VDI_FILE, self.vdi()), (STA_FILE, self.sta())]
            .into_iter()
            .filter(|(_, path)| !path.is_file())
            .map(|(name, _)| name)
            .collect()
    }
}

/// „Stamm“ neben dem Programm, der Programmordner selbst, die Installation.
pub fn search_order(program: Option<&Path>) -> Vec<CatalogFolder> {
    let beside = program.and_then(Path::parent);
    beside
        .into_iter()
        .flat_map(|folder| [folder.join("Stamm"), folder.to_path_buf()])
        .chain([PathBuf::from(INSTALLED_FOLDER)])
        .map(CatalogFolder)
        .collect()
}

/// Erster Ordner mit beiden Dateien, sonst die Installation. Fehlt sie auch,
/// nennt die Fehlermeldung diesen üblichen Ort.
pub fn first_complete(order: &[CatalogFolder]) -> CatalogFolder {
    order
        .iter()
        .find(|folder| folder.missing().is_empty())
        .cloned()
        .unwrap_or_else(|| CatalogFolder::new(INSTALLED_FOLDER))
}

/// Vorgabe der Kommandozeile, wenn `--catalog` oder `--sta` fehlen.
pub fn default_folder() -> CatalogFolder {
    first_complete(&search_order(std::env::current_exe().ok().as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_folder_with_both_files_wins() {
        let root = std::env::temp_dir().join(format!("dbr-kataloge-{}", std::process::id()));
        let stamm = root.join("Stamm");
        std::fs::create_dir_all(&stamm).unwrap();
        let order = search_order(Some(&root.join("dbr.exe")));
        let folders: Vec<&Path> = order.iter().map(CatalogFolder::path).collect();
        assert_eq!(folders, [&stamm, &root, Path::new(INSTALLED_FOLDER)]);
        assert_eq!(search_order(None).len(), 1);

        let installed = CatalogFolder::new(INSTALLED_FOLDER);
        assert_eq!(first_complete(&order), installed);
        assert_eq!(
            installed.vdi(),
            PathBuf::from(r"C:\Danfoss\DanBasic8\Stamm\DB8vdi.db3")
        );

        // Ein halber Ordner zählt nicht, der vollständige daneben schon.
        std::fs::write(stamm.join(VDI_FILE), b"").unwrap();
        assert_eq!(order[0].missing(), [STA_FILE]);
        for name in [VDI_FILE, STA_FILE] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        assert_eq!(first_complete(&order).path(), root);
        std::fs::write(stamm.join(STA_FILE), b"").unwrap();
        assert_eq!(first_complete(&order).sta(), stamm.join(STA_FILE));
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!default_folder().path().starts_with(&root));
    }
}
