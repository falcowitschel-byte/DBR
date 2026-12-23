//! Textausgaben, Exportdateien und Aufruffehler der lesenden Befehle.

mod gemeinsam;

use danbasic8::report::{ROOM_TSV_HEADER, rooms_csv, summary_json};
use gemeinsam::*;

#[test]
fn summary_prints_totals_and_json_carries_the_same_numbers() {
    let project = sample(1);
    let path = text(&sample_path(1));
    let out = run(&["summary", &path]).ok();
    enthaelt(
        &out,
        &[
            "Projekt: sample1\n",
            "Standort: 63322 Rödermark\n",
            "Räume: 11\n",
            "Heizkörper: 14\n",
            // 1290,705 + 601,233 + … aus den elf gespeicherten Raumlasten.
            "Gesamtheizlast: 11680.838 W\n",
            "Standard-Nachrechnung deckt alle Räume: ja\n",
        ],
    );
    let json = run(&["summary", &path, "--json"]);
    let direct = serde_json::to_string_pretty(&summary_json(&project)).unwrap();
    assert_eq!(json.out.trim_end(), direct);
    assert_eq!(json.json()["totals"]["radiators"], 14);
}

#[test]
fn summary_counts_a_wrong_density_as_deviation_like_audit_does() {
    let copy = Kopie::sample(1, "dichte");
    copy.zahl("HKD", "HKD01000000101", 112, 1000.0);
    // Volumenstrom passend zur falschen Dichte, damit nur die Dichte abweicht.
    copy.zahl("HKD", "HKD01000000101", 104, 182.7)
        .zahl("HKD", "HKD01000000101", 168, 60.9);
    let status = &run(&["summary", &copy.text(), "--json"]).json()["invariant_status"];
    assert_eq!(status["volume_flow_exact"], true);
    assert_eq!(status["density_exact"], false);
    assert_eq!(status["all_exact"], false);
}

#[test]
fn rooms_are_listed_as_table_csv_and_json() {
    let path = text(&sample_path(1));
    let table = run(&["rooms", &path]).ok();
    let mut lines = table.lines();
    assert_eq!(lines.next(), Some(ROOM_TSV_HEADER));
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("01\t101\tHobbyraum\t20.0")
    );
    assert_eq!(table.lines().count(), 12);
    let csv = run(&["rooms", &path, "--format", "csv"]).ok();
    assert_eq!(csv, rooms_csv(&sample(1)));
    let json = run(&["rooms", &path, "--format", "json"]).json();
    assert_eq!(json.as_array().unwrap().len(), 11);
    assert_eq!(json[4]["name"], "Küche");
}

#[test]
fn verify_confirms_an_unchanged_project() {
    let path = text(&sample_path(1));
    let lauf = dreifach(&["verify", &path], "--require-exact");
    enthaelt(
        &lauf.text,
        &[
            "Räume: 11",
            "Standardverfahren exakt: ja",
            "Alle gespeicherten Raumheizlasten stimmen",
        ],
    );
    assert_eq!(lauf.json["standard_model_exact"], true);
    assert_eq!(lauf.json["mismatched_room_keys"], serde_json::json!([]));
    lauf.streng.ok();
}

#[test]
fn export_writes_both_files_and_needs_a_target() {
    let copy = Kopie::sample(1, "export");
    let html = text(&copy.file("bericht.html"));
    let csv = text(&copy.file("raeume.csv"));
    let source = text(&sample_path(1));
    let out = run(&["export", &source, "--html", &html, "--csv", &csv]).ok();
    enthaelt(
        &out,
        &[
            &format!("HTML-Bericht: {html}"),
            &format!("CSV-Bericht: {csv}"),
        ],
    );
    assert_eq!(
        std::fs::read_to_string(&csv).unwrap(),
        rooms_csv(&sample(1))
    );
    assert!(
        std::fs::read_to_string(&html)
            .unwrap()
            .starts_with("<!doctype html>")
    );
    let only = text(&copy.file("nur.html"));
    let out = run(&["export", &source, "--html", &only]).ok();
    assert_eq!(out, format!("HTML-Bericht: {only}\n"));
    let none = run(&["export", &source]).fehler();
    enthaelt(&none, &["mindestens --html <datei> oder --csv <datei>"]);
    let missing = text(&copy.file("fehlt/raeume.csv"));
    let error = run(&["export", &source, "--csv", &missing]).fehler();
    enthaelt(&error, &["cannot write", "raeume.csv"]);
}

#[test]
fn catalog_lists_tables_and_labels() {
    let catalog = Kopie::of(&catalog_path(), "katalogtext");
    catalog.sql(
        "CREATE TABLE \"1000\" (KEY TEXT, DATEN BLOB);
         INSERT INTO \"1000\" VALUES('1000001001', X'00000000466C6163680041420048656974FC');
         INSERT INTO \"1000\" VALUES('1000001002', NULL);
         CREATE TABLE \"1100\" (KEY TEXT, DATEN BLOB);",
    );
    let path = catalog.text();
    let plain = run(&["catalog", &path]).ok();
    enthaelt(
        &plain,
        &[
            "Tabellen: 4",
            // 29 Baukörper, 29 Leistungszeilen und zwei Beschriftungen.
            "Zeilen gesamt: 60",
            "7000        29   296..296",
            "1100         0     0..0",
        ],
    );
    assert!(!plain.contains("Beschriftungen"));
    let labels = run(&["catalog", &path, "--labels"]).ok();
    // „AB" ist kürzer als vier Zeichen und fällt weg, das ü steht als 0xFC in CP1252.
    enthaelt(
        &labels,
        &[
            "Beschriftungen: 2",
            "1000001001: Flach | Heitü",
            "1000001002: \n",
        ],
    );
    let json = run(&["catalog", &path, "--labels", "--json"]).json();
    assert_eq!(json["labels"][0]["strings"][1], "Heitü");
}

#[test]
fn desktop_command_explains_the_missing_feature() {
    for args in [&["gui"][..], &[]] {
        let error = run(args).fehler();
        enthaelt(&error, &["ohne Desktop-Feature gebaut"]);
    }
}

#[test]
fn unreadable_catalogs_and_projects_are_named() {
    let copy = Kopie::sample(1, "keinedb");
    let broken = copy.file("kein.db3");
    std::fs::write(&broken, "Dies ist keine Datenbank, sondern nur etwas Text.").unwrap();
    let broken = text(&broken);
    let absent = text(&copy.file("fehlt.db3"));
    for (args, expected) in [
        (vec!["catalog", &absent], "catalog database not found"),
        (vec!["catalog", &broken], "not a database"),
        (vec!["summary", &absent], "cannot open project database"),
        (vec!["summary", &broken], "not a database"),
    ] {
        enthaelt(&run(&args).fehler(), &[expected]);
    }
}
