//! Beschädigte und fremde Datenbanken: Der Leser nennt die Ursache, der
//! Schreiber hinterlässt weder eine halbe Kopie noch Hilfsdateien.

mod gemeinsam;

use std::path::Path;

use danbasic8::catalog::{inspect_catalog, load_vdi_radiator_rows};
use danbasic8::db::{open_copy, open_readonly};
use danbasic8::storage::validate_for_save;
use danbasic8::{Project, find_default_project, load_project, save_project_copy};
use gemeinsam::*;

const HK: &str = "HKD01000000101";
const RAUM: &str = "FB7010000001";

type Aenderung = fn(&mut Project);

#[test]
fn bundled_sample_is_the_default_project() {
    let path = find_default_project().unwrap();
    assert!(path.ends_with("testdata/sample1/ddb8.db3"));
    assert_eq!(load_project(path).unwrap().name, "sample1");
}

#[test]
fn missing_tables_and_records_are_named() {
    for (sql, meldung) in [
        ("DROP TABLE AGD", "AGD fehlt. Außentemperatur unbekannt."),
        ("DELETE FROM AGD", "AGD ohne Datensatz"),
        (
            "INSERT INTO AGD SELECT 'AGD02', DATEN FROM AGD",
            "eindeutigen AGD-Datensatz",
        ),
        ("DROP TABLE FB7", "Projekt ohne Räume"),
        (
            "DROP TABLE HKD",
            "FB7010000001: erwartet 1 Heizkörper, gelesen 0",
        ),
        (
            "UPDATE FB7 SET KEY='FB7ABC' WHERE KEY LIKE 'FB7010000001%'",
            "Ungültiger oder doppelter Raumschlüssel FB7ABC",
        ),
        (
            "UPDATE HKD SET KEY='HKD01' WHERE KEY LIKE 'HKD01000000101%'",
            "Ungültiger Schlüssel HKD01",
        ),
        (
            "UPDATE HKD SET KEY='HKD01000009901' WHERE KEY LIKE 'HKD01000000101%'",
            "HKD01000009901: Raum fehlt",
        ),
        (
            "ALTER TABLE FHK RENAME COLUMN DATEN TO INHALT",
            "cannot prepare read of table FHK",
        ),
    ] {
        let copy = Kopie::sample(1, "tabellen");
        copy.sql(sql);
        let error = copy.load_error();
        assert!(error.contains(meldung), "{sql}: {error}");
    }
}

#[test]
fn projects_without_levels_or_floor_table_are_still_readable() {
    let copy = Kopie::sample(1, "ohneebenen");
    copy.sql("DROP TABLE EBD; DROP TABLE FHK");
    let project = load_project(&copy.path).unwrap();
    assert!(project.levels.is_empty() && project.floor_circuits.is_empty());
    assert_eq!(project.rooms[0].level_label(&project.levels), "01");
    // Zu kurze Ebenenschlüssel entfallen, leere Namen bekommen die Nummer.
    let copy = Kopie::sample(1, "ebenen");
    copy.patch("EBD", "EBD0102", 42, &[0; 36]);
    copy.sql("INSERT INTO EBD SELECT 'EBD1', DATEN FROM EBD WHERE KEY LIKE 'EBD0101%'");
    let levels = load_project(&copy.path).unwrap().levels;
    let names: Vec<_> = levels.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Keller", "Ebene 02", "OG"]);
}

#[test]
fn damaged_records_are_not_skipped_silently() {
    let faelle: [(&str, &str, usize, &str); 2] = [
        // Der gekürzte Raum fällt schon über seinen Heizkörper auf.
        ("FB7", RAUM, 1000, "Raum fehlt"),
        ("AGD", "AGD01", 100, "AGD: Außentemperatur nicht lesbar"),
    ];
    for (table, key, length, meldung) in faelle {
        let copy = Kopie::sample(1, "kurz");
        copy.kuerzen(table, key, length);
        let error = copy.load_error();
        assert!(error.contains(meldung), "{table}: {error}");
    }
    // WC-Raum ohne zugehörigen Heizkörper: Die Meldung nennt den Datensatz.
    let copy = Kopie::sample(5, "kurzfb7");
    copy.sql("DELETE FROM FHK WHERE KEY LIKE 'FHK010000012%'");
    copy.kuerzen("FB7", "FB7010000012", 1000);
    enthaelt(
        &copy.load_error(),
        &[
            "Unvollständig gelesen",
            "FB7010000012",
            "1000 bytes, expected at least 1256",
        ],
    );
    let copy = Kopie::sample(5, "kurzfhk");
    let key = load_project(&copy.path).unwrap().floor_circuits[0]
        .key
        .clone();
    copy.kuerzen("FHK", &key, 60);
    enthaelt(
        &copy.load_error(),
        &["skipped FHK record", "60 bytes, expected at least 120"],
    );
    let copy = Kopie::sample(1, "kurzhkd");
    copy.zahl("FB7", RAUM, 968, 0.0);
    copy.kuerzen("HKD", HK, 200);
    enthaelt(
        &copy.load_error(),
        &["skipped HKD record", "200 bytes, expected at least 424"],
    );
}

/// Fehlermeldung nach Änderung des WC-Raums aus Beispiel 5 (ohne Heizkörper).
fn raumfehler(offset: usize, bytes: &[u8]) -> String {
    let copy = Kopie::sample(5, &format!("raumfeld{offset}"));
    copy.sql("DELETE FROM FHK WHERE KEY LIKE 'FHK010000012%'");
    copy.patch("FB7", "FB7010000012", offset, bytes);
    copy.load_error()
}

#[test]
fn implausible_room_fields_are_rejected() {
    enthaelt(&raumfehler(1056, &[7]), &["unbekannte Lastwahl 7"]);
    // Lastwahl 2 verlangt eine positive Handvorgabe an Offset 960.
    let copy = Kopie::sample(1, "handlast");
    copy.zahl("FB7", RAUM, 960, 1500.0)
        .patch("FB7", RAUM, 1056, &[2]);
    let room = load_project(&copy.path).unwrap().rooms[0].clone();
    assert_eq!(room.manual_radiator_load_w, Some(1500.0));
    assert_eq!(room.radiator_load_w(), 1500.0);
    let copy = Kopie::sample(5, "handlastnull");
    copy.sql("DELETE FROM FHK WHERE KEY LIKE 'FHK010000012%'");
    copy.zahl("FB7", "FB7010000012", 960, 0.0)
        .patch("FB7", "FB7010000012", 1056, &[2]);
    enthaelt(&copy.load_error(), &["ungültige manuelle Heizkörperlast"]);
    enthaelt(
        &raumfehler(968, &0.5f64.to_le_bytes()),
        &["ungültige Heizkörperanzahl"],
    );
    enthaelt(
        &raumfehler(904, &f64::NAN.to_le_bytes()),
        &["non-finite f64 at offset 904"],
    );
}

#[test]
fn damaged_temperatures_never_start_an_endless_search() {
    // Mit 1e300 °C änderte ein Schritt von 1 K oder 0,1 K nichts mehr, `pruefen`
    // und `temperature-results` kamen nie zurück.
    for offset in [592, 928, 936, 944, 952] {
        for value in [1.0e300, -1.0e300, 1.0e9] {
            let error = raumfehler(offset, &f64::to_le_bytes(value));
            let place = format!("bei Offset {offset} ist unplausibel");
            enthaelt(&error, &[&place]);
        }
    }
}

#[test]
fn unusual_texts_are_read_without_guessing() {
    let copy = Kopie::sample(1, "texte");
    copy.patch("FB7", RAUM, 976, b"01-01101");
    copy.patch("HKD", HK, 283, b"voll\0");
    copy.kuerzen("AGD", "AGD01", 330);
    let project = load_project(&copy.path).unwrap();
    let room = &project.rooms[0];
    assert_eq!(
        (room.code.as_str(), room.room_no.as_str()),
        ("01-01101", "")
    );
    assert_eq!(project.radiators[0].preset_without_heating_load, "voll");
    assert_eq!(
        project.radiators[0].preset_without_heating_load_suffix(),
        "voll"
    );
    // Postleitzahl abgeschnitten, Ort liegt ganz hinter dem Datensatz.
    assert_eq!(project.meta.postal_code, "633");
    assert_eq!(project.meta.location, "");
}

#[test]
fn values_that_cannot_be_stored_are_named_by_field() {
    let project = sample(1);
    let refused = |change: Aenderung| {
        let mut edited = project.clone();
        change(&mut edited);
        validate_for_save(&edited).unwrap_err().to_string()
    };
    let faelle: [(Aenderung, &str); 9] = [
        (
            |p| p.meta.outdoor_temperature_c = f64::NAN,
            "Außentemperatur ist keine Zahl",
        ),
        (
            |p| p.rooms[0].width_m = f64::NAN,
            "FB7010000001: width is not finite",
        ),
        (
            |p| p.rooms[0].air_change_rate_per_h = -0.1,
            "air change rate must not be negative",
        ),
        (
            |p| p.rooms[0].volume_m3 = -1.0,
            "room dimensions/areas must not be negative",
        ),
        (
            |p| p.rooms[0].u_values[2] = -1.0,
            "U-value slot 2 is invalid",
        ),
        (
            |p| p.rooms[0].insulation_classes[1] = 9,
            "insulation class slot 1 must be 0..=8",
        ),
        (
            |p| p.rooms[0].heating_load_w = f64::INFINITY,
            "heating load is not finite",
        ),
        (
            |p| p.rooms[0].supply_temperature_c = f64::NAN,
            "supply temperature NaN °C is implausible",
        ),
        (
            |p| p.meta.date = "1.1.\0".into(),
            "date must not start or end with blanks or contain NUL",
        ),
    ];
    for (change, meldung) in faelle {
        let error = refused(change);
        assert!(error.contains(meldung), "{error}");
    }
    let copy = Kopie::sample(1, "nichtendlich");
    let mut edited = load_project(&copy.path).unwrap();
    edited.rooms[0].component_losses_w[4] = f64::NAN;
    // Teilverlust 4 liegt an 808 + 4 · 8 = 840.
    let error = speichern(&copy, &edited);
    enthaelt(&error, &["refusing to write non-finite f64 at offset 840"]);
}

/// Speichert in eine neue Datei, die nach dem Fehler nicht existieren darf.
fn speichern(copy: &Kopie, project: &Project) -> String {
    let target = copy.file("ziel.db3");
    let error = save_project_copy(project, &target).unwrap_err();
    let left: Vec<_> = std::fs::read_dir(&copy.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["ddb8.db3"]);
    format!("{error:#}")
}

#[test]
fn source_that_changed_since_loading_is_never_saved() {
    // Doppelte Schlüssel sind nur ohne die Eindeutigkeit des Originals möglich.
    let doppelt = |table: &str| {
        format!(
            "CREATE TABLE neu(KEY TEXT, DATEN BLOB); INSERT INTO neu SELECT * FROM {table};
             INSERT INTO neu SELECT * FROM {table}; DROP TABLE {table}; ALTER TABLE neu RENAME TO {table};"
        )
    };
    for (sql, meldung) in [
        (doppelt("AGD"), "AGD update changed 2 rows"),
        (doppelt("FB7"), "updating room FB7010000001 changed 2 rows"),
        ("DELETE FROM AGD".into(), "AGD ohne Datensatz"),
        (
            "DELETE FROM FB7 WHERE KEY LIKE 'FB7010000001%'".into(),
            "FB7 record FB7010000001 is missing from the copy",
        ),
        (
            "UPDATE FB7 SET DATEN=substr(DATEN,1,900)".into(),
            "FB7 record is 900 bytes",
        ),
        (
            "UPDATE AGD SET DATEN=substr(DATEN,1,350)".into(),
            "AGD record has no location field at offset 336",
        ),
        (
            "UPDATE AGD SET DATEN=substr(DATEN,1,100)".into(),
            "record has no f64 slot at offset 160",
        ),
    ] {
        let copy = Kopie::sample(1, "geaendert");
        let project = load_project(&copy.path).unwrap();
        copy.sql(&sql);
        let error = speichern(&copy, &project);
        assert!(error.contains(meldung), "{sql}: {error}");
    }
    let copy = Kopie::sample(1, "neuerhk");
    let project = load_project(&copy.path).unwrap();
    copy.zahl("HKD", HK, 88, 1700.0);
    let error = speichern(&copy, &project);
    enthaelt(&error, &["radiator or floor circuit records differ"]);
}

#[test]
fn source_is_protected_even_under_another_spelling() {
    let copy = Kopie::sample(1, "schreibweise");
    let project = load_project(&copy.path).unwrap();
    // Unter Windows wäre das dieselbe Datei.
    let error = save_project_copy(&project, &copy.file("DDB8.DB3")).unwrap_err();
    enthaelt(
        &error.to_string(),
        &["refusing to overwrite the source project"],
    );
    let error = save_project_copy(&project, Path::new("/")).unwrap_err();
    enthaelt(&error.to_string(), &["refusing to overwrite existing file"]);
}

#[test]
fn target_needs_a_file_name_and_a_writable_folder() {
    let copy = Kopie::sample(1, "zielname");
    let project = load_project(&copy.path).unwrap();
    let error = save_project_copy(&project, &copy.file("fehlt/..")).unwrap_err();
    enthaelt(&error.to_string(), &["destination file name is not valid"]);
    // Ein Ordner kann nicht unterhalb einer Datei entstehen.
    let error = save_project_copy(&project, &copy.file("ddb8.db3/neu.db3")).unwrap_err();
    enthaelt(&error.to_string(), &["cannot create", "ddb8.db3"]);
    save_project_copy(&project, &copy.file("neuer/ordner/neu.db3")).unwrap();
    let new = load_project(copy.file("neuer/ordner/neu.db3")).unwrap();
    assert_eq!(new.rooms, project.rooms);
}

#[test]
fn foreign_temporary_files_are_kept() {
    let copy = Kopie::sample(1, "hilfsdatei");
    let project = load_project(&copy.path).unwrap();
    let foreign = |n: u32| copy.file(&format!(".neu.db3.{}.{n}.tmp", std::process::id()));
    std::fs::write(foreign(0), "fremd").unwrap();
    save_project_copy(&project, &copy.file("neu.db3")).unwrap();
    assert_eq!(std::fs::read_to_string(foreign(0)).unwrap(), "fremd");
    std::fs::remove_file(copy.file("neu.db3")).unwrap();
    for n in 1..100 {
        std::fs::write(foreign(n), "fremd").unwrap();
    }
    let error = save_project_copy(&project, &copy.file("neu.db3")).unwrap_err();
    enthaelt(&error.to_string(), &["cannot allocate temporary file"]);
    assert!(!copy.file("neu.db3").exists());
}

#[test]
fn files_that_are_no_database_are_refused_early() {
    let copy = Kopie::sample(1, "keinedatenbank");
    let huge = copy.file("gross.db3");
    let file = std::fs::File::create(&huge).unwrap();
    file.set_len(512 * 1024 * 1024 + 1).unwrap();
    let error = open_readonly(&huge).unwrap_err();
    enthaelt(&error.to_string(), &["536870913 Bytes zu groß"]);
    assert!(open_readonly(&copy.dir).is_err());
    assert!(open_copy(&copy.dir).is_err());
    let words = copy.file("text.db3");
    std::fs::write(&words, "Dies ist keine Datenbank, sondern nur etwas Text.").unwrap();
    let error = open_copy(&words).unwrap_err();
    enthaelt(&format!("{error:#}"), &["not a database"]);
    let error = load_vdi_radiator_rows(&words).unwrap_err();
    enthaelt(&format!("{error:#}"), &["not a database"]);
}

/// Baulängen 600 und 1000 mm zu jedem Baukörper des Katalogauszugs.
const LAENGEN: &str = "CREATE TABLE \"7101\"(KEY TEXT, DATEN BLOB);
    INSERT INTO \"7101\" SELECT '7101'||substr(KEY,5,14)||'001', CAST(zeroblob(32)||X'0000000000C08240' AS BLOB) FROM \"7000\";
    INSERT INTO \"7101\" SELECT '7101'||substr(KEY,5,14)||'002', CAST(zeroblob(32)||X'0000000000408F40' AS BLOB) FROM \"7000\";";

#[test]
fn catalog_lengths_limit_the_matching_radiators() {
    let copy = Kopie::of(&catalog_path(), "laengen");
    copy.sql(LAENGEN);
    let rows = load_vdi_radiator_rows(&copy.path).unwrap();
    assert_eq!(rows[0].lengths_mm, Some(vec![600.0, 1000.0]));
    let mut radiator = sample(1).radiators[0].clone();
    // 1800 mm kommt in diesem Katalog nicht vor, 1000 mm schon.
    assert!(!rows.iter().any(|row| row.matches_radiator(&radiator)));
    radiator.length_mm = 1000.0;
    assert_eq!(
        rows.iter()
            .filter(|r| r.matches_radiator(&radiator))
            .count(),
        1
    );
}

#[test]
fn inconsistent_catalogs_are_rejected() {
    let missing = catalog_path().with_file_name("fehlt.db3");
    let error = load_vdi_radiator_rows(&missing).unwrap_err();
    enthaelt(&error.to_string(), &["catalog database not found"]);
    assert!(inspect_catalog(&missing).is_err());
    let erste = "WHERE KEY LIKE '700000100100100001%'";
    for (sql, meldung) in [
        (
            "DELETE FROM \"7102\" WHERE KEY LIKE '710200100100100001%'".to_string(),
            "7000 has 29 rows, 7102 has 28",
        ),
        (
            format!("UPDATE \"7000\" SET KEY='6999' {erste}"),
            "unexpected radiator body key \"6999\"",
        ),
        (
            "UPDATE \"7102\" SET KEY='6999' WHERE KEY LIKE '710200100100100001%'".into(),
            "unexpected performance key \"6999\"",
        ),
        (
            format!("UPDATE \"7000\" SET KEY='700000100100100000' {erste}"),
            "key alignment failed",
        ),
        (
            format!("UPDATE \"7000\" SET KEY='7000' {erste}"),
            "radiator body key \"7000\" is too short",
        ),
        (
            format!("UPDATE \"7000\" SET DATEN=zeroblob(100) {erste}"),
            "too short for the performance-unit mode byte",
        ),
        (
            format!(
                "UPDATE \"7000\" SET DATEN=CAST(zeroblob(225)||X'FF'||zeroblob(70) AS BLOB) {erste}"
            ),
            "catalog text at offset 225 is not ASCII/UTF-8",
        ),
        (
            "UPDATE \"7102\" SET DATEN=zeroblob(20)".into(),
            "catalog record too short for f64 at offset 32",
        ),
        (
            format!("{LAENGEN} UPDATE \"7101\" SET KEY='7101x'"),
            "Ungültiger 7101-Schlüssel",
        ),
        (
            format!("{LAENGEN} DELETE FROM \"7101\" WHERE KEY LIKE '710100100100100001%'"),
            "Baulängenzuordnung fehlt",
        ),
        (
            format!(
                "{LAENGEN} INSERT INTO \"7101\" SELECT '710199999999999999001', DATEN FROM \"7101\" LIMIT 1"
            ),
            "Verwaiste Baulängen",
        ),
    ] {
        let copy = Kopie::of(&catalog_path(), "katalogfehler");
        copy.sql(&sql);
        let error = format!("{:#}", load_vdi_radiator_rows(&copy.path).unwrap_err());
        assert!(error.contains(meldung), "{sql}: {error}");
    }
}
