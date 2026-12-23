//! Suchreihenfolge der Kommandozeile, wenn `--catalog` und `--sta` fehlen.
//! Dafür läuft eine Kopie des Programms in einem eigenen Ordner.

use std::path::{Path, PathBuf};
use std::process::Command;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

/// Meldung von `pruefen` als Text, Ausgabe und Fehler zusammen.
fn check(program: &Path, extra: &[&str]) -> String {
    let output = Command::new(program)
        .current_dir(program.parent().unwrap())
        .arg("pruefen")
        .arg(data("sample1/ddb8.db3"))
        .args(extra)
        .output()
        .unwrap();
    String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
}

#[test]
fn catalogs_beside_the_program_are_found_and_explicit_paths_win() {
    let folder = std::env::temp_dir().join(format!("dbr-suche-{}", std::process::id()));
    let stamm = folder.join("Stamm");
    std::fs::create_dir_all(&stamm).unwrap();
    let program = folder.join(format!("dbr{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_danbasic8"), &program).unwrap();
    let place = |target: &Path| {
        std::fs::copy(data("vdi-catalog-sample.db3"), target.join("DB8vdi.db3")).unwrap();
        std::fs::copy(data("db8sta-v41d-sample.db3"), target.join("db8sta.db3")).unwrap();
    };
    let assessed = "Beurteilt: 11 Räume, 14 Heizkörper, 0 Fußbodenkreise";

    if !Path::new(r"C:\Danfoss\DanBasic8\Stamm\DB8vdi.db3").is_file() {
        let nothing = check(&program, &[]);
        assert!(
            nothing.contains(r"C:\Danfoss\DanBasic8\Stamm\DB8vdi.db3"),
            "Meldung nennt den üblichen Ort: {nothing}"
        );
    }
    place(&folder);
    let beside = check(&program, &[]);
    assert!(beside.contains(assessed), "{beside}");

    // „Stamm“ geht dem Programmordner vor: Ein defekter Katalog dort fällt auf.
    place(&stamm);
    std::fs::write(stamm.join("DB8vdi.db3"), b"kaputt").unwrap();
    let broken = check(&program, &[]);
    assert!(!broken.contains(assessed), "{broken}");
    let explicit = data("vdi-catalog-sample.db3");
    let named = check(&program, &["--catalog", explicit.to_str().unwrap()]);
    assert!(named.contains(assessed), "{named}");
    std::fs::remove_dir_all(&folder).unwrap();
}
