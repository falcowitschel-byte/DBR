//! DanBasic 8 Rust reconstruction.
//!
//! This crate is a clean Rust implementation of the project-storage and
//! heating-load behaviours recovered from the shipped DanBasic 8.01.02
//! binaries.  The original application remains untouched as the reference.

pub mod calc;
pub mod catalog;
pub mod db;
pub mod einrohr;
pub mod fachpruefung;
pub mod floor;
pub mod flow_controller;
pub mod hk_collection;
pub mod kataloge;
pub mod model;
pub mod qt_setting;
pub mod radiator;
pub mod report;
pub mod schnellauslegung;
pub mod storage;
pub mod strand;
pub mod temperature;
pub mod v31x;
pub mod valve;
pub mod vdi_part06;

#[cfg(feature = "desktop")]
pub mod ui;

pub use model::Project;
pub use storage::{load_project, save_project_copy};

/// Installierte Stammdatei für Tests, die nur mit der Danfoss-Datenbank laufen.
#[cfg(test)]
pub(crate) fn stamm(name: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(format!(r"C:\Danfoss\DanBasic8\Stamm\{name}"));
    path.is_file().then_some(path)
}

/// Locate one of the bundled project databases without modifying it.
pub fn find_default_project() -> Option<std::path::PathBuf> {
    let candidates = [
        // Nur beim Entwickeln. Der Pfad des Baurechners gehört nicht in die Auslieferung.
        #[cfg(debug_assertions)]
        std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/sample1/ddb8.db3"
        )),
        std::path::PathBuf::from("rust/app/testdata/sample1/ddb8.db3"),
        std::path::PathBuf::from("testdata/sample1/ddb8.db3"),
        std::path::PathBuf::from(
            r"C:\Danfoss\DanBasic8\Projekte\1_Beispielanlage Heizkörper\ddb8.db3",
        ),
        std::path::PathBuf::from(
            r"rust\research\project-snapshots\projects\1_Beispielanlage Heizkörper\ddb8.db3",
        ),
    ];
    candidates.iter().find(|path| path.is_file()).cloned()
}
