//! Fachliche Beurteilung (`pruefen`): jeder Befund an einem dafür
//! veränderten Hobbyraum aus Beispiel 1 (1290,7 W, Heizkörper 3083 W bei 75/65/20).

mod gemeinsam;

use danbasic8::Project;
use danbasic8::catalog::VdiRadiatorRow;
use danbasic8::fachpruefung::{
    Befund, Stufe, brauchbar, catalog_row_problem, project_findings, thermal_limit_w, zeile,
};
use gemeinsam::*;

const HK: &str = "HKD01000000101";

/// Befunde zum Hobbyraum und seinem Heizkörper nach einer Änderung am Projekt.
fn befunde(change: impl Fn(&mut Project)) -> Vec<Befund> {
    let mut project = sample(1);
    change(&mut project);
    hobbyraum(project_findings(&project, &catalog(), Some(&sta_path())))
}

fn hobbyraum(findings: Vec<Befund>) -> Vec<Befund> {
    findings
        .into_iter()
        .filter(|b| b.ort == HK || b.ort == "FB7010000001")
        .collect()
}

fn mit_code<'a>(findings: &'a [Befund], code: &str) -> Vec<&'a Befund> {
    findings.iter().filter(|b| b.code == code).collect()
}

#[track_caller]
fn einziger<'a>(findings: &'a [Befund], code: &str, stufe: Stufe) -> &'a str {
    let found = mit_code(findings, code);
    assert_eq!(found.len(), 1, "{code}: {findings:?}");
    assert_eq!(found[0].stufe, stufe, "{code}");
    &found[0].text
}

/// Setzt die Last von Hand und die dazu passenden gespeicherten Optimierungswerte nicht.
fn last(project: &mut Project, watt: f64) {
    project.rooms[0].manual_radiator_load_w = Some(watt);
}

#[test]
fn unchanged_sample_is_usable_with_one_remark() {
    let (projekt, katalog, sta) = (
        text(&sample_path(1)),
        text(&catalog_path()),
        text(&sta_path()),
    );
    let args = ["pruefen", &projekt, "--catalog", &katalog, "--sta", &sta];
    let lauf = dreifach(&args, "--require-valid");
    enthaelt(
        &lauf.text,
        &[
            "Beurteilt: 11 Räume, 14 Heizkörper, 0 Fußbodenkreise",
            "Hinweis · HKD01000000101 · VENTIL_ZU_KLEIN · Basis: benötigt kv 0.823",
            "Für eine Auslegung brauchbar: ja, Hinweise beachten",
        ],
    );
    assert_eq!(lauf.json["valid"], true);
    assert_eq!(lauf.json["findings"].as_array().unwrap().len(), 1);
    lauf.streng.ok();
}

#[test]
fn floor_circuits_without_output_are_never_called_usable() {
    let (projekt, katalog, sta) = (
        text(&sample_path(5)),
        text(&catalog_path()),
        text(&sta_path()),
    );
    let args = ["pruefen", &projekt, "--catalog", &katalog, "--sta", &sta];
    let lauf = dreifach(&args, "--require-valid");
    enthaelt(
        &lauf.text,
        &[
            "NICHT GEPRÜFT · FB7010000003 · FLAECHENLEISTUNG · Wohn- und Esszimmer · 3 Fußbodenkreis(e)",
            "Für eine Auslegung brauchbar: nein",
        ],
    );
    assert_eq!(lauf.json["valid"], false);
    assert_eq!(lauf.json["findings"][0]["stufe"], "nicht_geprueft");
    enthaelt(
        &lauf.streng.fehler(),
        &["gesperrt oder nicht vollständig geprüft"],
    );
}

#[test]
fn load_just_below_the_thermal_limit_ends_at_the_upper_search_edge() {
    let project = sample(1);
    let rows = catalog();
    let row = rows
        .iter()
        .find(|r| r.matches_radiator(&project.radiators[0]))
        .unwrap();
    // 3083 · (36 / 49,833)^1,327 = 2002,5 W bei Rücklauf gleich Vorlauf.
    let limit = thermal_limit_w(row, &project.rooms[0], 3083.0);
    assert!((limit - 2002.5).abs() < 0.1, "{limit}");
    let findings = befunde(|p| last(p, 1990.0));
    let text = einziger(&findings, "SUCHGRENZE_OBEN", Stufe::Sperre);
    assert!(text.contains("Spreizung unter 2,1 K"), "{text}");
    assert!(mit_code(&findings, "LAST_UNERREICHBAR").is_empty());
    let beyond = befunde(|p| last(p, 2010.0));
    let line = zeile(mit_code(&beyond, "LAST_UNERREICHBAR")[0]);
    assert!(
        line.starts_with("SPERRE · HKD01000000101 · LAST_UNERREICHBAR · Verlangt sind 2010 W.")
    );
    let text = einziger(&beyond, "LAST_UNERREICHBAR", Stufe::Sperre);
    assert!(text.contains("höchstens 2003 W"), "{text}");
}

#[test]
fn room_warmer_than_the_supply_gives_no_output() {
    let mut project = sample(1);
    project.rooms[0].indoor_temperature_c = 60.0;
    assert_eq!(
        thermal_limit_w(&catalog()[0], &project.rooms[0], 1000.0),
        0.0
    );
}

#[test]
fn tiny_load_ends_at_the_lower_search_edge_and_the_smallest_preset() {
    // Bei 22 °C Rücklauf gibt der Heizkörper noch rund 450 W ab, verlangt sind 100 W.
    let findings = befunde(|p| last(p, 100.0));
    let text = einziger(&findings, "SUCHGRENZE_UNTEN", Stufe::Hinweis);
    assert!(text.contains("unter 22.0 °C"), "{text}");
    // 100 / (34 · 1,164) = 2,5 kg/h, der kleinste Tabellenwert ist kv 0,04.
    let text = einziger(&findings, "KLEINSTE_VOREINSTELLUNG", Stufe::Hinweis);
    assert!(text.contains("die kleinste Stellung hat kv"), "{text}");
    let text = einziger(&findings, "HANDVORGABE", Stufe::Hinweis);
    assert!(text.contains("100 W von Hand") && text.contains("1291 W"));
}

#[test]
fn undersized_valve_blocks_and_contradicts_the_missing_warning_flag() {
    // 61,84 l/h bei nur 5 mbar: kv = 0,06184 · √(984,8 / 5) = 0,868 > 0,73.
    let small = |p: &mut Project| p.radiators[0].valve_design_pressure_drop_base_kpa = 5.0;
    let findings = befunde(small);
    let blocked = mit_code(&findings, "VENTIL_ZU_KLEIN");
    assert_eq!(blocked.len(), 2);
    assert_eq!(blocked[1].stufe, Stufe::Sperre);
    assert!(blocked[1].text.contains("optimiert: benötigt kv 0.868"));
    let text = einziger(&findings, "WARNKENNZEICHEN", Stufe::Hinweis);
    assert_eq!(
        text,
        "Warnkennzeichen im Projekt nicht gesetzt, nach der Nachrechnung zu erwarten."
    );
    let flagged = befunde(|p| {
        small(p);
        p.radiators[0].valve_warning = true;
    });
    assert!(mit_code(&flagged, "WARNKENNZEICHEN").is_empty());
    let needless = befunde(|p| p.radiators[0].valve_warning = true);
    let text = einziger(&needless, "WARNKENNZEICHEN", Stufe::Hinweis);
    assert!(text.ends_with("gesetzt, nach der Nachrechnung nicht zu erwarten."));
}

#[test]
fn pressure_above_the_table_limit_blocks_even_with_the_smallest_preset() {
    // Grenze der Tabelle 200 mbar.
    let high = |p: &mut Project| p.radiators[0].valve_design_pressure_drop_base_kpa = 250.0;
    let findings = befunde(high);
    let blocked = mit_code(&findings, "VENTIL_DRUCKGRENZE");
    assert_eq!(blocked.len(), 2);
    assert!(
        blocked[1]
            .text
            .contains("optimiert: Auslegungsdruck 250 mbar")
    );
    // Kleiner Bedarf: DanBasic meldet nur noch 0x590 („unter der letzten Zeile").
    let small = befunde(|p| {
        high(p);
        last(p, 100.0);
    });
    assert_eq!(mit_code(&small, "KLEINSTE_VOREINSTELLUNG").len(), 1);
    assert_eq!(mit_code(&small, "VENTIL_DRUCKGRENZE").len(), 2);
    assert!(!brauchbar(&small));
}

#[test]
fn disabled_optimization_makes_the_base_pass_decisive() {
    let findings = befunde(|p| p.rooms[0].radiator_optimization_enabled = false);
    let text = einziger(&findings, "VERALTET", Stufe::Sperre);
    assert!(text.contains("noch optimierte Werte"));
    let text = einziger(&findings, "VENTIL_ZU_KLEIN", Stufe::Sperre);
    assert!(text.starts_with("Basis: "));
}

#[test]
fn whatever_cannot_be_computed_stays_open() {
    let open = |findings: &[Befund], part: &str| {
        let hits = mit_code(findings, "OFFEN");
        assert!(hits.iter().any(|b| b.text.contains(part)), "{findings:?}");
        assert!(hits.iter().all(|b| b.stufe == Stufe::NichtGeprueft));
        assert!(!brauchbar(findings));
    };
    let findings = befunde(|p| p.radiators[0].output_w = 0.0);
    open(&findings, "Rücklauf ist nicht berechenbar.");
    open(&findings, "Vorwärtskette unvollständig");
    let findings = befunde(|p| p.radiators[0].construction_type_code = "99".into());
    open(&findings, "im Katalog nicht gefunden");
    let findings = befunde(|p| p.radiators[0].valve_key = "?".into());
    open(&findings, "Ventiltyp im Projekt nicht lesbar.");
    let findings = befunde(|p| p.radiators[0].valve_key = "DAN99A001000015001".into());
    open(&findings, "no V41D rows");
    let twice = [catalog(), catalog()].concat();
    let findings = hobbyraum(project_findings(&sample(1), &twice, None));
    open(&findings, "Mehrere Katalogzeilen");
}

#[test]
fn heated_room_without_any_surface_is_named() {
    let mut project = sample(5);
    project.floor_circuits.clear();
    let findings = project_findings(&project, &catalog(), Some(&sta_path()));
    let rooms = mit_code(&findings, "OHNE_HEIZFLAECHE");
    assert_eq!(rooms.len(), 4);
    assert_eq!(
        zeile(rooms[0]),
        "Hinweis · FB7010000003 · OHNE_HEIZFLAECHE · Wohn- und Esszimmer · 2892 W Heizlast, aber keine Heizfläche."
    );
}

#[test]
fn electric_radiators_have_no_water_search_limits() {
    let mut rows = catalog();
    for row in &mut rows {
        row.mode = 'E';
    }
    let mut project = sample(1);
    last(&mut project, 9000.0);
    let findings = hobbyraum(project_findings(&project, &rows, None));
    assert!(mit_code(&findings, "LAST_UNERREICHBAR").is_empty());
    assert_eq!(mit_code(&findings, "KATALOG_DEFEKT").len(), 0);
}

#[test]
fn catalog_rows_are_checked_by_their_unit() {
    let good = catalog()[0].clone();
    assert_eq!(catalog_row_problem(&good), None);
    let broken = |change: fn(&mut VdiRadiatorRow)| {
        let mut row = good.clone();
        change(&mut row);
        catalog_row_problem(&row)
    };
    let incomplete =
        "Leistungsfelder der Katalogzeile 700000100100100001 sind unvollständig oder negativ.";
    for change in [
        (|r| r.norm_heat_output_w = 0.0) as fn(&mut VdiRadiatorRow),
        |r| r.heating_exponent = f64::NAN,
        |r| r.blind_length_mm = -1.0,
        |r| r.mode = 'S',
    ] {
        assert_eq!(broken(change).as_deref(), Some(incomplete));
    }
    let unknown = broken(|r| r.mode = '3').unwrap();
    assert!(unknown.contains("Leistungsbezug '3'"));
    // Absolute Leistung kennt keine Längen, elektrische keine Norm-Wärmeleistung.
    let absolute = |r: &mut VdiRadiatorRow| {
        r.mode = 'A';
        r.blind_length_mm = -1.0;
    };
    assert_eq!(broken(absolute), None);
    let electric = |r: &mut VdiRadiatorRow| {
        r.mode = 'E';
        r.norm_heat_output_w = 0.0;
    };
    assert_eq!(broken(electric), None);
}
