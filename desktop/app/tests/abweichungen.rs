//! Je Prüfbefehl ein gezielt verfälschter Datensatz: Text, JSON und
//! `--require-exact` müssen die Abweichung melden, sonst wäre das Bestehen wertlos.
//!
//! Vergleichswerte sind die von DanBasic in Beispiel 1 gespeicherten Zahlen:
//! HKD01000000101 mit 1701 W, 182,7 kg/h, 37,8 °C und 60,9 kg/h.

mod gemeinsam;

use gemeinsam::*;
use serde_json::{Value, json};

const HK: &str = "HKD01000000101";
const RAUM: &str = "FB7010000001";
const STRENG: &str = "--require-exact";
/// Byte der Lastwahl. 0 schaltet den zweiten Rechengang ab.
const GATE: usize = 1056;

fn mit_katalog<'a>(befehl: &'a str, projekt: &'a str, katalog: &'a str) -> Vec<&'a str> {
    vec![befehl, projekt, "--catalog", katalog]
}

fn anzahl(value: &Value) -> usize {
    value.as_array().unwrap().len()
}

#[test]
fn verify_names_the_room_with_a_changed_load() {
    let copy = Kopie::sample(1, "verify");
    copy.zahl("FB7", RAUM, 904, 1300.0);
    let lauf = dreifach(&["verify", &copy.text()], STRENG);
    enthaelt(
        &lauf.text,
        &[
            "Standardverfahren exakt: nein",
            "Dämmvariante): FB7010000001\n",
        ],
    );
    assert_eq!(lauf.json["standard_model_exact"], false);
    assert_eq!(lauf.json["mismatched_room_keys"], json!([RAUM]));
    enthaelt(&lauf.streng.fehler(), &["mismatch in 1 room(s)"]);
    let summary = run(&["summary", &copy.text()]).ok();
    enthaelt(&summary, &["deckt alle Räume: nein"]);
}

#[test]
fn audit_reports_every_invariant_separately() {
    let faelle = [
        (
            "volume_flow",
            104,
            185.0,
            "Volumenstrom: HKD01000000101 1 base (stored 185.000000",
        ),
        (
            "base_mass_flow",
            96,
            180.0,
            "Basis-Massenstrom: HKD01000000101 1 (stored 180.000, recomputed 182.700)",
        ),
        (
            "optimized_mass_flow",
            160,
            60.0,
            "Optimierter Massenstrom: HKD01000000101 1 (stored 60.000, recomputed 60.900)",
        ),
        (
            "density",
            112,
            1000.0,
            "Dichte: HKD01000000101 1 (stored 1000.000, recomputed 984.800)",
        ),
        // 1701 W / 1290,705 W = 1,317884
        (
            "oversizing_factor",
            192,
            2.0,
            "Überdimensionierung: HKD01000000101 1 (stored 2.000000, recomputed 1.317884)",
        ),
    ];
    for (feld, offset, wert, meldung) in faelle {
        let copy = Kopie::sample(1, feld);
        copy.zahl("HKD", HK, offset, wert);
        let lauf = dreifach(&["audit", &copy.text()], STRENG);
        enthaelt(&lauf.text, &["Alle Prüfungen exakt: nein", meldung]);
        assert_eq!(lauf.json["all_exact"], false, "{feld}");
        assert_eq!(lauf.json[feld]["exact"], false, "{feld}");
        assert_eq!(anzahl(&lauf.json[feld]["mismatches"]), 1, "{feld}");
        assert_eq!(lauf.json["room_load"]["exact"], true);
        enthaelt(&lauf.streng.fehler(), &["Invariante weicht ab"]);
    }
}

#[test]
fn audit_checks_floor_circuits_and_names_what_it_cannot_check() {
    let copy = Kopie::sample(5, "auditfbh");
    let key = danbasic8::load_project(&copy.path).unwrap().floor_circuits[0].clone();
    copy.zahl("FHK", &key.key, 40, 1.0);
    // Ohne gespeicherte Leistung fehlt der Bezug für Faktor und Massenstrom.
    copy.zahl("HKD", HK, 88, 0.0);
    let lauf = dreifach(&["audit", &copy.text()], STRENG);
    let soll = format!("recomputed {:.3} mbar", key.length_m * 1.5);
    enthaelt(
        &lauf.text,
        &[
            "Fußbodenheizung Druckverlust (6 FHK-Records): abweichend",
            "(stored 1.000 mbar",
            &soll,
            "Nicht vollständig prüfbar: HKD01000000101: Raum ohne Heizlast oder Heizkörperleistung",
            "nicht nachrechenbar",
        ],
    );
    assert_eq!(lauf.json["floor_pressure_loss"]["records"], 6);
    assert_eq!(anzahl(&lauf.json["unchecked_radiators"]), 1);
    lauf.streng.fehler();
}

#[test]
fn audit_without_radiators_claims_nothing_about_them() {
    let copy = Kopie::sample(1, "auditleer");
    ohne_heizkoerper(&copy);
    let out = run(&["audit", &copy.text()]).ok();
    enthaelt(
        &out,
        &[
            "Heizlast-Nachrechnung (11 Räume): exakt",
            "Basis-Massenstrom (0 HKD-Records): nicht geprüft",
        ],
    );
}

fn ohne_heizkoerper(copy: &Kopie) {
    copy.sql("DELETE FROM HKD");
    for raum in 1..=11 {
        copy.zahl("FB7", &format!("FB7{:09}", 10_000_000 + raum), 968, 0.0);
    }
}

#[test]
fn comparison_without_a_single_record_is_no_proof() {
    let copy = Kopie::sample(1, "leer");
    ohne_heizkoerper(&copy);
    let (projekt, katalog, sta) = (copy.text(), text(&catalog_path()), text(&sta_path()));
    for befehl in [
        "heating-outputs",
        "optimized-returns",
        "hk-results",
        "valve-results",
    ] {
        let mut args = mit_katalog(befehl, &projekt, &katalog);
        if befehl == "valve-results" {
            args.extend(["--sta", &sta]);
        }
        let frei = run(&args);
        assert_eq!(frei.code, Some(0), "{befehl}");
        enthaelt(&frei.err, &["belegt nichts"]);
        args.push(STRENG);
        enthaelt(
            &run(&args).fehler(),
            &["kein Heizkörperdatensatz verglichen"],
        );
    }
}

#[test]
fn heating_outputs_show_stored_and_computed_value() {
    let katalog = text(&catalog_path());
    let original = text(&sample_path(1));
    let gut = run(&mit_katalog("heating-outputs", &original, &katalog)).ok();
    enthaelt(
        &gut,
        &[
            "HKD01000000101: gespeichert 1701.0 W, berechnet 1701.0 W (exakt)",
            "Heizleistung aus VDI 710.02 (14 HKD-Records): exakt",
        ],
    );
    let copy = Kopie::sample(1, "leistung");
    copy.zahl("HKD", HK, 88, 1700.0);
    let projekt = copy.text();
    let lauf = dreifach(&mit_katalog("heating-outputs", &projekt, &katalog), STRENG);
    enthaelt(
        &lauf.text,
        &[
            "berechnet 1701.0 W (abweichend)",
            "(14 HKD-Records): abweichend",
            "HKD01000000101 gespeichert 1700.000 W, berechnet 1701.000 W",
        ],
    );
    assert_eq!(lauf.json["all_exact"], false);
    assert_eq!(lauf.json["records"][0]["computed_output_w"], 1701.0);
    assert_eq!(anzahl(&lauf.json["mismatches"]), 1);
    enthaelt(
        &lauf.streng.fehler(),
        &["kataloggestützte Heizleistung weicht ab"],
    );
}

#[test]
fn optimized_returns_show_stored_and_computed_pair() {
    let katalog = text(&catalog_path());
    let copy = Kopie::sample(1, "ruecklauf");
    copy.zahl("HKD", HK, 152, 38.0);
    let projekt = copy.text();
    let lauf = dreifach(
        &mit_katalog("optimized-returns", &projekt, &katalog),
        STRENG,
    );
    enthaelt(
        &lauf.text,
        &[
            "HKD01000000101: Rücklauf gespeichert 38.0 °C, berechnet 37.8 °C",
            "(13 positive HKD-Records, 1 übersprungen): abweichend",
            "Rücklauf gespeichert 38.000 °C, berechnet 37.800 °C; Masse gespeichert 60.900 kg/h, berechnet 60.900 kg/h",
        ],
    );
    assert_eq!(lauf.json["records"][0]["return_exact"], false);
    assert_eq!(lauf.json["records"][0]["mass_flow_exact"], true);
    enthaelt(
        &lauf.streng.fehler(),
        &["optimierte Rücklauftemperatur oder Masse"],
    );
}

#[test]
fn leftover_optimizer_values_are_reported_when_the_gate_is_off() {
    let (katalog, sta) = (text(&catalog_path()), text(&sta_path()));
    let copy = Kopie::sample(1, "gate");
    copy.patch("FB7", RAUM, GATE, &[0]);
    let projekt = copy.text();
    let lauf = dreifach(
        &mit_katalog("optimized-returns", &projekt, &katalog),
        STRENG,
    );
    enthaelt(
        &lauf.text,
        &[
            "FB7-Optimierungsgate ist aus",
            "(Rücklauf 37.8, Masse 60.9,",
            "Preset Some(\"4.50\")",
        ],
    );
    assert_eq!(anzahl(&lauf.json["skipped_zero_optimized_keys"]), 2);
    assert_eq!(
        lauf.json["skipped_zero_optimized_records"][0]["stored_fields_zero"],
        false
    );
    lauf.streng.fehler();

    let lauf = dreifach(&mit_katalog("hk-results", &projekt, &katalog), STRENG);
    enthaelt(
        &lauf.text,
        &[
            "Optimierungswerte null: false), Skalar-Exponent 1.327 (abweichend)",
            "Optimierungswerte null: true), Skalar-Exponent 1.293 (exakt (Basis/Kollektion; Opt übersprungen))",
            "HKD01000000101: FB7-Gate aus, aber gespeicherte Optimierungswerte sind nicht null",
            "Übersprungene optimierte Vergleiche (FB7-Gate aus): 2",
        ],
    );
    assert_eq!(lauf.json["records"][0]["optimized_return_exact"], false);
    assert_eq!(lauf.json["records"][0]["optimized_mass_exact"], false);
    lauf.streng.fehler();

    let mut args = mit_katalog("valve-results", &projekt, &katalog);
    args.extend(["--sta", &sta]);
    let lauf = dreifach(&args, STRENG);
    enthaelt(
        &lauf.text,
        &[
            "Optimierungswerte sind nicht null (Rücklauf 37.8",
            "(FB7-Gate aus): 2",
        ],
    );
    assert_eq!(lauf.json["skipped_optimized_records"], 2);
    lauf.streng.fehler();
}

#[test]
fn hk_results_name_each_differing_field() {
    let katalog = text(&catalog_path());
    let copy = Kopie::sample(1, "hk");
    copy.zahl("HKD", HK, 88, 1700.0)
        .zahl("HKD", HK, 152, 38.0)
        .zahl("HKD", HK, 160, 61.0);
    let projekt = copy.text();
    let lauf = dreifach(&mit_katalog("hk-results", &projekt, &katalog), STRENG);
    enthaelt(
        &lauf.text,
        &[
            "Skalar-Exponent 1.327 (abweichend)",
            "H1024-Kollektion/hkNachrechnen (14 HKD, 13 aktiv): abweichend",
            "HKD01000000101: Basis gespeichert 1700 berechnet 1701\n",
            "HKD01000000101: optimierter Rücklauf gespeichert 38 berechnet 37.8 (Gate true)",
            "HKD01000000101: optimierte Masse gespeichert 61 berechnet 60.9 (Gate true)",
        ],
    );
    let record = &lauf.json["records"][0];
    for feld in [
        "base_exact",
        "optimized_return_exact",
        "optimized_mass_exact",
        "record_exact",
    ] {
        assert_eq!(record[feld], false, "{feld}");
    }
    enthaelt(&lauf.streng.fehler(), &["hkNachrechnen-Wert weicht ab"]);
}

#[test]
fn hk_results_reject_an_exponent_that_is_no_number() {
    let catalog = Kopie::of(&catalog_path(), "exponent");
    // Zeile 15 der Gruppe: Typ 22, 600 mm hoch, 102 mm tief.
    catalog.zahl("7102", "710200100100100015", 40, f64::NAN);
    let (projekt, katalog) = (text(&sample_path(1)), catalog.text());
    let lauf = dreifach(&mit_katalog("hk-results", &projekt, &katalog), STRENG);
    enthaelt(
        &lauf.text,
        &["HKD01000000101: Kollektionsmetadaten weichen ab"],
    );
    assert_eq!(lauf.json["records"][0]["collection_exact"], false);
    lauf.streng.fehler();
}

#[test]
fn hk_results_of_a_room_without_output_have_no_target() {
    let copy = Kopie::sample(1, "hknull");
    copy.zahl("HKD", HK, 88, 0.0);
    let projekt = copy.text();
    let katalog = text(&catalog_path());
    let json = dreifach(&mit_katalog("hk-results", &projekt, &katalog), STRENG).json;
    // Ziel 0 W: Die Suche endet sofort bei Raum + 2 K = 22 °C, ohne Durchfluss.
    assert_eq!(json["records"][0]["optimized_return_c"], 22.0);
    assert_eq!(json["records"][0]["optimized_mass_flow_kg_h"], 0.0);
    let error = run(&mit_katalog("optimized-returns", &projekt, &katalog)).fehler();
    enthaelt(
        &error,
        &["HKD01000000101: optimierter Rücklauf nicht berechenbar"],
    );
}

#[test]
fn valve_results_show_both_tuples() {
    let (katalog, sta) = (text(&catalog_path()), text(&sta_path()));
    let copy = Kopie::sample(1, "ventil");
    copy.zahl("HKD", HK, 176, 0.3);
    let projekt = copy.text();
    let mut args = mit_katalog("valve-results", &projekt, &katalog);
    args.extend(["--sta", &sta]);
    let lauf = dreifach(&args, STRENG);
    enthaelt(
        &lauf.text,
        &[
            "(V41D V41DDAN11A001000015001, 16 Zeilen)",
            "HKD01000000101 base: kv gespeichert 0.85 berechnet 0.85; Regelabweichung 2.4 / 2.4; Preset \"N\" / \"N\" (exakt)",
            "Preset \"4.50\" / \"4.50\" (abweichend)",
            "Ventilauswahl (14 Basis, 13 optimiert): abweichend",
            "HKD01000000101 optimized: Kette=true",
            "kv gespeichert 0.3 berechnet 0.27749999999999997;",
        ],
    );
    assert_eq!(lauf.json["records"][1]["kv_exact"], false);
    assert_eq!(lauf.json["records"][1]["preset_exact"], true);
    assert_eq!(anzahl(&lauf.json["mismatches"]), 1);
    enthaelt(&lauf.streng.fehler(), &["Ventil-Auslegungstupel weicht ab"]);
}

#[test]
fn valve_results_never_pass_an_unknown_or_unported_valve() {
    let katalog = text(&catalog_path());
    let sta = Kopie::of(&sta_path(), "fremdventil");
    sta.sql("INSERT INTO V41D SELECT replace(KEY,'DAN11A','XYZ11A'), DATEN FROM V41D");
    let sta_text = sta.text();
    let copy = Kopie::sample(1, "ventiltyp");
    copy.patch("HKD", HK, 18, b"DAN11A001000015999");
    let projekt = copy.text();
    let mut args = mit_katalog("valve-results", &projekt, &katalog);
    args.extend(["--sta", &sta_text]);
    let lauf = dreifach(&args, STRENG);
    enthaelt(
        &lauf.text,
        &["HKD01000000101: nicht prüfbar, no V41D rows for prefix \"V41DDAN11A001000015999\""],
    );
    assert_eq!(lauf.json["base_cases"], 13);
    lauf.streng.fehler();
    // Ausdrücklich genannte Familie gilt für alle Heizkörper.
    args.extend(["--v41d-prefix", "V41DXYZ11A001000015001"]);
    let fest = dreifach(&args, STRENG);
    assert_eq!(fest.json["base_cases"], 14);
    assert_eq!(fest.json["all_exact"], true);

    copy.patch("HKD", HK, 355, &[1]);
    enthaelt(
        &run(&args).fehler(),
        &["alternativer Ventilzweig HKD[0x163]!=0"],
    );
}

#[test]
fn missing_and_ambiguous_catalog_rows_stop_every_comparison() {
    let (gut, sta) = (text(&catalog_path()), text(&sta_path()));
    let copy = Kopie::sample(1, "ohnezeile");
    copy.patch("HKD", HK, 262, b"99");
    let doppelt = Kopie::of(&catalog_path(), "doppelt");
    doppelt.sql(
        "INSERT INTO \"7000\" SELECT '700000100100100099', DATEN FROM \"7000\" WHERE KEY LIKE '700000100100100015%';
         INSERT INTO \"7102\" SELECT '71020010010010009900001', DATEN FROM \"7102\" WHERE KEY LIKE '710200100100100015%';",
    );
    let (projekt, original, katalog) = (copy.text(), text(&sample_path(1)), doppelt.text());
    for (befehl, fehlt, mehrfach) in [
        (
            "heating-outputs",
            "keine eindeutige Katalogzeile für Gruppe 001001001 / Typ 99 / Höhe 600 mm / Dicke 102 mm",
            "ist nicht eindeutig (2 Treffer)",
        ),
        (
            "optimized-returns",
            "keine Katalogzeile für Gruppe 001001001 / Typ 99 / Höhe 600 / Dicke 102",
            "liefert 2 statt einer Zeile",
        ),
        (
            "valve-results",
            "keine Katalogzeile für Gruppe 001001001 / Typ 99 / Höhe 600 / Dicke 102",
            "liefert 2 statt einer Zeile",
        ),
        (
            "hk-results",
            "keine eindeutige DB8vdi-Katalogzeile",
            "mehrdeutige DB8vdi-Katalogzeile",
        ),
        (
            "temperature-results",
            "Katalogzeile für mindestens einen Heizkörper fehlt",
            "Katalogzeile für mindestens einen Heizkörper fehlt",
        ),
    ] {
        for (quelle, stamm, meldung) in [(&projekt, &gut, fehlt), (&original, &katalog, mehrfach)] {
            let mut args = mit_katalog(befehl, quelle, stamm);
            if befehl == "valve-results" {
                args.extend(["--sta", &sta]);
            }
            enthaelt(&run(&args).fehler(), &[meldung]);
        }
    }
}

#[test]
fn strand_results_compare_all_four_identities() {
    let copy = Kopie::sample(1, "strang");
    // Verlust 0xa8 steht auch in der Förderhöhe: (10 + Verlust + Sollwert) / 100.
    copy.zahl("STD", "STD0101", 0x80, 70.0)
        .zahl("STD", "STD0101", 0xa8, 20.0)
        .zahl("STD", "STD0101", 0x60, 300.0);
    copy.sql("DROP TABLE SAD");
    let lauf = dreifach(&["strand-results", &copy.text()], STRENG);
    enthaelt(
        &lauf.text,
        &[
            "Gewichtungsfaktor AGD[176]: 0.75",
            "SAD: Tabelle fehlt, nicht geprüft",
            "STD STD0101: Druck 70.0 / 72.5 mbar",
            "Strang-Identitäten (1 Records): abweichend",
            "STD STD0101: Druck 70.000000000000→72.500000000000",
        ],
    );
    assert_eq!(lauf.json["absent_tables"], json!(["SAD"]));
    let record = &lauf.json["results"][0];
    for feld in [
        "pressure_match",
        "loss_match",
        "pump_head_match",
        "volume_flow_match",
    ] {
        assert_eq!(record[feld], false, "{feld}");
    }
    enthaelt(&lauf.streng.fehler(), &["Strang-/Druckidentität weicht ab"]);
    copy.sql("DELETE FROM STD");
    let leer = run(&["strand-results", &copy.text()]).fehler();
    enthaelt(&leer, &["Keine Strangdatensätze vorhanden"]);
    let gut = run(&["strand-results", &text(&sample_path(1))]).ok();
    enthaelt(
        &gut,
        &["l/h (exakt)", "Strang-Identitäten (2 Records): exakt"],
    );
}

#[test]
fn temperature_results_reject_a_pair_that_no_room_explains() {
    let katalog = text(&catalog_path());
    let original = text(&sample_path(1));
    let gut = run(&mit_katalog("temperature-results", &original, &katalog)).ok();
    enthaelt(
        &gut,
        &[
            "Temperaturoptimierung aktiv (RL_min 55, Spread 8, Erzeuger 4, max true)",
            "02001203 Küche: vorher 70.0/55.0 → Einzelraum 56.0/48.0; gespeichert aktiv 56.0/48.0 (global angewandt)",
            "(Einzelraumoptimum)",
            "Prüfung bestanden: ja",
        ],
    );
    let copy = Kopie::sample(1, "temperatur");
    copy.zahl("FB7", RAUM, 928, 57.0);
    let projekt = copy.text();
    let lauf = dreifach(
        &mit_katalog("temperature-results", &projekt, &katalog),
        STRENG,
    );
    enthaelt(
        &lauf.text,
        &["aktive Paare einheitlich=false", "Prüfung bestanden: nein"],
    );
    assert_eq!(lauf.json["verification_passed"], false);
    assert_eq!(lauf.json["stored_active_pair"]["flow_temperature_c"], 57.0);
    enthaelt(&lauf.streng.fehler(), &["Temperaturoptimierung weicht ab"]);
}

#[test]
fn disabled_temperature_optimization_must_leave_the_prior_pair() {
    let katalog = text(&catalog_path());
    let copy = Kopie::sample(3, "temperaturaus");
    copy.zahl("FB7", RAUM, 928, 69.0);
    let projekt = copy.text();
    let lauf = dreifach(
        &mit_katalog("temperature-results", &projekt, &katalog),
        STRENG,
    );
    enthaelt(
        &lauf.text,
        &[
            "Temperaturoptimierung aus",
            "FB7010000001: deaktiviert, gespeichert aktiv 69/55 statt vorher 70/55",
        ],
    );
    assert_eq!(anzahl(&lauf.json["mismatches"]), 1);
    lauf.streng.fehler();
}
