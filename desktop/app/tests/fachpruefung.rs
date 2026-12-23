//! Fehler, die der reine Zahlenvergleich nicht zeigt. Alle Fälle entstehen
//! aus Kopien von Beispiel 1, die Vorlage bleibt unverändert.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use danbasic8::catalog::{VdiRadiatorRow, load_vdi_radiator_rows};
use danbasic8::fachpruefung::{Befund, Stufe, brauchbar, project_findings};
use danbasic8::radiator::{
    density_mismatches, optimized_mass_flow_mismatches, unchecked_radiators,
};
use danbasic8::report::{html_report, rooms_csv, write_html_report};
use danbasic8::temperature::{evaluate_temperature_project, load_temperature_settings};
use danbasic8::{Project, load_project};
use rusqlite::{Connection, params};

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

fn sample() -> Project {
    load_project(data("sample1/ddb8.db3")).unwrap()
}

fn catalog() -> Vec<VdiRadiatorRow> {
    let name = std::fs::read_dir(data(""))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "db3") && load_vdi_radiator_rows(p).is_ok())
        .expect("Katalogauszug");
    load_vdi_radiator_rows(&name).unwrap()
}

struct Copy(PathBuf);

impl Copy {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dbr-fach-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(data("sample1/ddb8.db3"), dir.join("ddb8.db3")).unwrap();
        Self(dir)
    }
    fn path(&self) -> PathBuf {
        self.0.join("ddb8.db3")
    }
    fn sql(&self, sql: &str) {
        Connection::open(self.path())
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }
    fn patch(&self, table: &str, offset: usize, bytes: &[u8]) {
        let db = Connection::open(self.path()).unwrap();
        let rows: Vec<(String, Vec<u8>)> = db
            .prepare(&format!("SELECT KEY, DATEN FROM {table}"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (key, mut blob) in rows {
            blob[offset..offset + bytes.len()].copy_from_slice(bytes);
            db.execute(
                &format!("UPDATE {table} SET DATEN=? WHERE KEY=?"),
                params![blob, key],
            )
            .unwrap();
        }
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_danbasic8"))
        .args(args)
        .output()
        .unwrap()
}

fn has(findings: &[Befund], code: &str, stufe: Stufe) -> bool {
    findings.iter().any(|b| b.code == code && b.stufe == stufe)
}

#[test]
fn unreachable_load_is_blocked_although_the_original_number_is_reproduced() {
    let rows = catalog();
    let mut project = sample();
    let before = project_findings(&project, &rows, None);
    assert!(!has(&before, "LAST_UNERREICHBAR", Stufe::Sperre));
    let room = project.radiators[0].room_index.unwrap();
    project.rooms[room].manual_radiator_load_w = Some(9000.0);
    let after = project_findings(&project, &rows, None);
    assert!(has(&after, "LAST_UNERREICHBAR", Stufe::Sperre));
    assert!(has(&after, "UNTERDECKUNG", Stufe::Hinweis));
    // Der gespeicherte Rücklauf gehört zur alten Last.
    assert!(has(&after, "ABWEICHUNG", Stufe::Sperre));
    assert!(!has(&before, "ABWEICHUNG", Stufe::Sperre));
    assert!(!brauchbar(&after));
}

#[test]
fn missing_valve_data_counts_as_unchecked_never_as_passed() {
    let rows = catalog();
    let project = sample();
    let without = project_findings(&project, &rows, None);
    assert_eq!(
        without
            .iter()
            .filter(|b| b.stufe == Stufe::NichtGeprueft)
            .count(),
        project.radiators.len()
    );
    assert!(!brauchbar(&without));
    assert_eq!(
        project.radiators[0].valve_family_prefix().as_deref(),
        Some("V41DDAN11A001000015001")
    );
}

#[test]
fn defective_catalog_row_is_blocked() {
    let mut rows = catalog();
    for row in &mut rows {
        row.mode = '3';
    }
    let findings = project_findings(&sample(), &rows, None);
    assert!(has(&findings, "KATALOG_DEFEKT", Stufe::Sperre));
}

#[test]
fn stale_optimizer_values_and_wrong_density_are_reported() {
    let mut project = sample();
    assert!(density_mismatches(&project).is_empty());
    assert!(unchecked_radiators(&project).is_empty());
    let index = project
        .radiators
        .iter()
        .position(|r| r.mass_flow_optimized_kg_h > 0.0)
        .unwrap();
    let room = project.radiators[index].room_index.unwrap();
    project.rooms[room].radiator_optimization_enabled = false;
    assert!(!optimized_mass_flow_mismatches(&project).is_empty());
    project.radiators[index].density_kg_per_m3 = 1000.0;
    assert_eq!(density_mismatches(&project).len(), 1);
    project.rooms[room].heating_load_w = 0.0;
    assert!(!unchecked_radiators(&project).is_empty());
}

#[test]
fn global_temperature_pair_below_a_room_optimum_fails() {
    let rows = catalog();
    let settings = load_temperature_settings(&data("sample1/ddb8.db3")).unwrap();
    let mut project = sample();
    assert!(
        evaluate_temperature_project(&project, &rows, settings)
            .unwrap()
            .globally_applicable
    );
    // Optimum des Hobbyraums für alle. Die Küche braucht 56 °C.
    for room in &mut project.rooms {
        room.supply_temperature_c = 51.0;
        room.return_temperature_c = 43.0;
    }
    let result = evaluate_temperature_project(&project, &rows, settings).unwrap();
    assert!(result.matching_individual_room_count > 0);
    assert!(!result.globally_applicable);
}

#[test]
fn unreadable_records_stop_the_reader() {
    let empty = Copy::new("null");
    empty.sql("UPDATE AGD SET DATEN=NULL");
    assert!(load_project(empty.path()).is_err());
    let outdoor = Copy::new("aussen");
    outdoor.patch("AGD", 160, &f64::NAN.to_le_bytes());
    let error = load_project(outdoor.path()).unwrap_err();
    assert!(
        format!("{error:#}").contains("Außentemperatur"),
        "{error:#}"
    );
}

#[test]
fn export_never_replaces_a_database() {
    let copy = Copy::new("export");
    let path = copy.path();
    let before = std::fs::read(&path).unwrap();
    let text = path.to_str().unwrap();
    assert!(!run(&["export", text, "--html", text]).status.success());
    assert!(!run(&["export", text, "--csv", text]).status.success());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let report = copy.0.join("bericht.html");
    let name = report.to_str().unwrap();
    assert!(
        !run(&["export", text, "--html", name, "--csv", name])
            .status
            .success()
    );
    // Ein alter Bericht darf ersetzt werden.
    write_html_report(&sample(), &report).unwrap();
    write_html_report(&sample(), &report).unwrap();
}

#[test]
fn csv_uses_decimal_comma_and_keeps_formulas_as_text() {
    let mut project = sample();
    project.rooms[0].name = "=HYPERLINK(1)".into();
    let csv = rooms_csv(&project);
    assert!(csv.contains(";'=HYPERLINK(1);"));
    let line = csv.lines().nth(2).unwrap();
    assert!(line.contains(',') && !line.contains('.'), "{line}");
}

#[test]
fn foreign_triggers_and_views_never_run_while_saving() {
    let copy = Copy::new("trigger");
    copy.sql("CREATE TABLE spur(x); CREATE TRIGGER t AFTER UPDATE ON FB7 BEGIN INSERT INTO spur VALUES(1); END");
    let project = load_project(copy.path()).unwrap();
    let target = copy.0.join("neu.db3");
    let error = danbasic8::save_project_copy(&project, &target).unwrap_err();
    assert!(format!("{error:#}").contains("Trigger"), "{error:#}");
    assert!(!target.exists());
}

#[test]
fn reader_connection_cannot_write() {
    let copy = Copy::new("lesen");
    let db = danbasic8::db::open_readonly(copy.path()).unwrap();
    assert!(db.execute("DELETE FROM HKD", []).is_err());
    assert!(html_report(&sample()).contains("default-src 'none'"));
}

#[test]
fn html_shows_the_preset_without_its_internal_key() {
    let html = html_report(&sample());
    assert!(html.contains("<td>7.00</td>"));
    assert!(!html.contains("0010050057.00"));
}

#[test]
fn preview_rejects_what_cannot_be_saved_and_names_stale_results() {
    let source = data("sample1/ddb8.db3");
    let source = source.to_str().unwrap();
    let room = |extra: &[&str]| {
        let mut args = vec![
            "set-room",
            source,
            "--out",
            "nie.db3",
            "--room",
            "101",
            "--dry-run",
        ];
        args.extend(extra);
        run(&args)
    };
    assert!(!room(&["--indoor-temperature", "NaN"]).status.success());
    assert!(!room(&["--area", "0=-50"]).status.success());
    let ok = room(&["--area", "1=50"]);
    let text = String::from_utf8_lossy(&ok.stdout).to_string();
    assert!(ok.status.success());
    assert!(
        text.contains("hat keine Wirkung") && text.contains("Heizkörper bleiben"),
        "{text}"
    );
    let meta = [
        "set-meta",
        source,
        "--out",
        "nie.db3",
        "--postal-code",
        "1234567890",
        "--dry-run",
    ];
    assert!(!run(&meta).status.success());
    assert!(!Path::new("nie.db3").exists());
}

#[test]
fn open_transaction_beside_the_source_blocks_saving() {
    let copy = Copy::new("journal");
    let project = load_project(copy.path()).unwrap();
    std::fs::write(copy.0.join("ddb8.db3-wal"), b"offen").unwrap();
    let target = copy.0.join("neu.db3");
    assert!(danbasic8::save_project_copy(&project, &target).is_err());
    assert!(!target.exists());
    std::fs::remove_file(copy.0.join("ddb8.db3-wal")).unwrap();
    // Abgeschlossenes Journal mit genulltem Kopf, wie bei ATS-BadFBH.
    std::fs::write(copy.0.join("ddb8.db3-journal"), [0u8; 512]).unwrap();
    danbasic8::save_project_copy(&project, &target).unwrap();
}

#[test]
fn mcp_rejects_option_like_paths_and_oversized_messages() {
    use std::io::Write;
    let ask = |input: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_danbasic8"))
            .arg("mcp")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(input);
        child.wait_with_output().unwrap()
    };
    let call = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"project_audit","arguments":{"project":"--help"}}}
"#;
    let text = String::from_utf8(ask(call).stdout).unwrap();
    assert!(text.contains("must not start with"), "{text}");
    assert!(!ask(&vec![b'x'; 2 * 1024 * 1024]).status.success());
}
