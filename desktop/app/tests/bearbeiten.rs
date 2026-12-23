//! Bearbeitungsbefehle: gespeicherte Kopie, Vorschau und abgelehnte Eingaben.
//! Die Quelle bleibt in jedem Fall bytegleich.

mod gemeinsam;

use danbasic8::load_project;
use gemeinsam::*;

const LUFTWECHSEL: [&str; 4] = ["--room", "101", "--air-change", "1.0"];

fn raum(copy: &Kopie, out: &str, extra: &[&str]) -> Lauf {
    let source = copy.text();
    run(&[&["set-room", &source, "--out", out], extra].concat())
}

#[test]
fn saved_room_edit_carries_the_new_load_and_leaves_the_source_alone() {
    let copy = Kopie::sample(1, "raumneu");
    let before = std::fs::read(&copy.path).unwrap();
    let out = text(&copy.file("neu.db3"));
    let old = load_project(&copy.path).unwrap().rooms[0].clone();
    let lauf = raum(&copy, &out, &LUFTWECHSEL).ok();
    // Doppelter Luftwechsel (0,5 → 1,0 1/h) verdoppelt nur den Lüftungsanteil.
    let soll = old.heating_load_w + old.ventilation_loss_w;
    enthaelt(
        &lauf,
        &[
            &format!("Bearbeitete Kopie gespeichert: {out}"),
            "Raum: 101 Hobbyraum",
            &format!("Heizlast: 1290.705 W -> {soll:.3} W"),
            "Für 1 Heizkörper bleiben Faktor",
        ],
    );
    assert!(!lauf.contains("Schon vor der Änderung"));
    let new = load_project(&out).unwrap();
    assert!((new.rooms[0].heating_load_w - soll).abs() < 1.0e-9);
    assert_eq!(std::fs::read(&copy.path).unwrap(), before);
    let again = raum(&copy, &out, &LUFTWECHSEL).fehler();
    enthaelt(&again, &["refusing to overwrite existing file"]);
}

#[test]
fn a_deviation_that_existed_before_the_edit_is_mentioned() {
    let copy = Kopie::sample(1, "vorher");
    copy.zahl("FB7", "FB7010000001", 904, 1300.0);
    let edit = [&LUFTWECHSEL[..], &["--dry-run"]].concat();
    let own = raum(&copy, "nie.db3", &edit).ok();
    enthaelt(&own, &["Schon vor der Änderung", "ab bei FB7010000001."]);
    let other = ["--room", "102", "--air-change", "1.0", "--dry-run"];
    let other = raum(&copy, "nie.db3", &other).ok();
    assert!(!other.contains("Schon vor der Änderung"));
}

#[test]
fn room_edits_with_wrong_arguments_are_rejected() {
    let copy = Kopie::sample(1, "raumfalsch");
    let faelle: [(&[&str], &str); 10] = [
        (&["--room", "999"], "Raum \"999\" wurde nicht gefunden"),
        (&["--room", "101"], "keine Bearbeitung angegeben"),
        (&["--room", "101", "--u", "3"], "--u: erwartet INDEX=VALUE"),
        (&["--room", "101", "--u", "x=1"], "--u: ungültiger Index"),
        (&["--room", "101", "--u", "3=x"], "--u: ungültiger Wert"),
        (
            &["--room", "101", "--area", "10=1"],
            "--area: Index 10 liegt nicht in 0..=9",
        ),
        (
            &["--room", "101", "--insulation", "2=1"],
            "--insulation: Index 2 liegt nicht in 3..=9",
        ),
        (
            &["--room", "101", "--insulation", "3=1.5"],
            "Wert muss ganzzahlig 0..=8 sein",
        ),
        (
            &["--room", "101", "--insulation", "3=9"],
            "Wert muss ganzzahlig 0..=8 sein",
        ),
        (
            &["--room", "101", "--indoor-temperature", "5000"],
            "indoor temperature 5000 °C is implausible",
        ),
    ];
    let out = text(&copy.file("nie.db3"));
    for (args, meldung) in faelle {
        enthaelt(&raum(&copy, &out, args).fehler(), &[meldung]);
    }
    assert!(!copy.file("nie.db3").exists());
    // Zwei Räume mit derselben Nummer 101.
    copy.patch("FB7", "FB7010000002", 976, b"02001101");
    let error = raum(&copy, &out, &LUFTWECHSEL).fehler();
    enthaelt(&error, &["Raumbezeichnung \"101\" ist mehrdeutig: 2"]);
    let edit = ["--room", "FB7010000002", "--air-change", "1.0", "--dry-run"];
    enthaelt(&raum(&copy, &out, &edit).ok(), &["Raum: 101 Flur"]);
}

#[test]
fn saved_outdoor_temperature_reaches_every_room() {
    let copy = Kopie::sample(1, "aussenneu");
    let (source, out) = (copy.text(), text(&copy.file("neu.db3")));
    let set = |value: &str, out: &str| {
        run(&[
            "set-outdoor",
            &source,
            "--out",
            out,
            "--outdoor-temperature",
            value,
        ])
    };
    let lauf = set("20", &out).ok();
    // Bei 20 °C außen verliert nur das Bad (24 °C) noch Wärme: 614,6214 · 4 / 34.
    enthaelt(
        &lauf,
        &[
            &format!("Bearbeitete Kopie gespeichert: {out}"),
            "Norm-Außentemperatur: -10.0 °C -> 20.0 °C",
            "Gebäude-Heizlast: 11680.8 W -> 72.3 W",
            "Für 14 Heizkörper bleiben Faktor",
        ],
    );
    let new = load_project(&out).unwrap();
    assert_eq!(new.meta.outdoor_temperature_c, 20.0);
    assert!((new.total_heating_load_w() - 614.6214 * 4.0 / 34.0).abs() < 1.0e-6);
    for value in ["51", "NaN"] {
        let error = set(value, &text(&copy.file("nie.db3"))).fehler();
        enthaelt(&error, &["zwischen -50 und 50 °C"]);
    }
}

#[test]
fn outdoor_preview_refuses_what_saving_would_refuse() {
    let copy = Kopie::sample(1, "aussenvorschau");
    copy.zahl("FB7", "FB7010000001", 648, -1.0);
    let (source, out) = (copy.text(), text(&copy.file("nie.db3")));
    let args = [
        "set-outdoor",
        &source,
        "--out",
        &out,
        "--outdoor-temperature",
        "-12",
    ];
    for extra in [&[][..], &["--dry-run"]] {
        let error = run(&[&args, extra].concat()).fehler();
        enthaelt(&error, &["FB7010000001: U-value slot 0 is invalid"]);
    }
}

#[test]
fn saved_metadata_is_read_back_and_unusable_text_is_refused_in_the_preview_too() {
    let copy = Kopie::sample(1, "metaneu");
    let (source, out) = (copy.text(), text(&copy.file("neu.db3")));
    let set = |extra: &[&str]| run(&[&["set-meta", &source, "--out", &out], extra].concat());
    enthaelt(&set(&[]).fehler(), &["keine Metadaten angegeben"]);
    for extra in [&["--location", " Dresden"][..], &["--date", "1.1.2027 "]] {
        for preview in [&[][..], &["--dry-run"]] {
            let error = set(&[extra, preview].concat()).fehler();
            enthaelt(&error, &["must not start or end with blanks"]);
        }
    }
    let lauf = set(&["--location", "Dresden-Löbtau", "--postal-code", "01159"]).ok();
    enthaelt(
        &lauf,
        &[
            &format!("Bearbeitete Kopie gespeichert: {out}"),
            "Gebäude: Gebäude 1",
            "PLZ/Ort: 01159 Dresden-Löbtau",
        ],
    );
    let meta = load_project(&out).unwrap().meta;
    assert_eq!(meta.location, "Dresden-Löbtau");
    assert_eq!(meta.date, "15.01.2024");
}

#[test]
fn bare_file_name_is_written_to_the_current_folder() {
    let copy = Kopie::sample(1, "ordner");
    let args = [
        "set-meta", "ddb8.db3", "--out", "neu.db3", "--date", "1.1.2027",
    ];
    run_in(&copy.dir, &args).ok();
    let new = load_project(copy.file("neu.db3")).unwrap();
    assert_eq!(new.meta.date, "1.1.2027");
}
