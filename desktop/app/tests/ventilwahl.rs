//! Ventilwahl an kleinen, von Hand gebauten Tabellen: Fehlercodes, Druckgrenze
//! und die Übernahme der Voreinstellung in die Zeilen mit kleinerer Abweichung.

mod gemeinsam;

use danbasic8::radiator::radiator_output_sum_w;
use danbasic8::valve::{
    AltValveError, AltValveResult, ERR_BELOW_LAST_ROW, ERR_FIRST_ROW_KV_TOO_LARGE,
    ERR_PRESSURE_LIMIT, ValveRow, load_v41d_family, recompute_forward_alt_valve,
    recompute_forward_valve, select_valve, select_valve_alt,
};
use gemeinsam::*;

/// Zeile mit Regelabweichung `d`, kv-Wert `k` und Voreinstellung als Zahl oder Text.
fn zeile(d: f64, k: f64, v: f64, name: &str) -> ValveRow {
    ValveRow {
        key: String::new(),
        d,
        step: 0.1,
        x: if v == 0.0 { 0.0 } else { 0.5 },
        k,
        p: 100.0,
        v,
        q: k,
        pressure_kpa: 100.0,
        preset_string: name.into(),
    }
}

#[test]
fn single_row_family_reports_too_large_exact_and_too_small_demand() {
    let rows = [zeile(1.0, 0.5, 3.0, "")];
    let choose = |kv, dp| select_valve(&rows, kv, dp, 2.0).unwrap();
    let large = choose(0.6, 50.0);
    assert_eq!(large.error_code, ERR_FIRST_ROW_KV_TOO_LARGE);
    assert_eq!((large.kv, large.preset_suffix.as_str()), (0.5, "3.00"));
    let exact = choose(0.5, 50.0);
    assert_eq!((exact.error_code, exact.branch), (0, "exhausted_no_error"));
    assert_eq!((exact.kv, exact.next_d), (0.5, None));
    let small = choose(0.4, 50.0);
    assert_eq!(small.error_code, ERR_BELOW_LAST_ROW);
    assert_eq!((small.kv, small.preset_suffix.as_str()), (0.5, "3.00"));
    assert!(select_valve(&[], 0.5, 50.0, 2.0).is_err());
}

#[test]
fn pressure_limit_stays_visible_behind_a_later_message() {
    let rows = [zeile(1.0, 0.5, 3.0, "")];
    let at_limit = select_valve(&rows, 0.5, 100.0, 2.0).unwrap();
    assert!(!at_limit.pressure_limit_exceeded);
    let above = select_valve(&rows, 0.5, 150.0, 2.0).unwrap();
    assert_eq!(above.error_code, ERR_PRESSURE_LIMIT);
    assert!(above.pressure_limit_exceeded);
    // Das Original überschreibt 0x591 mit 0x590, die Überschreitung bleibt aber bestehen.
    let hidden = select_valve(&rows, 0.4, 150.0, 2.0).unwrap();
    assert_eq!(hidden.error_code, ERR_BELOW_LAST_ROW);
    assert!(hidden.pressure_limit_exceeded);
}

#[test]
fn text_presets_are_matched_by_name_in_the_next_deviation_class() {
    let rows = [
        zeile(2.0, 0.8, 0.0, "A"),
        zeile(2.0, 0.4, 0.0, "B"),
        zeile(1.0, 0.6, 0.0, "A"),
        zeile(1.0, 0.3, 0.0, "B"),
    ];
    // Bedarf genau auf der unteren Zeile: Stellung B, volle 2 K Abweichung.
    let result = select_valve(&rows, 0.4, 50.0, 2.0).unwrap();
    assert_eq!((result.branch, result.preset_suffix.as_str()), ("A", "B"));
    assert_eq!((result.kv, result.control_deviation), (0.4, 2.0));
    assert_eq!((result.best_d, result.next_d), (2.0, Some(1.0)));
    // Mit Grenze 1 K gibt es keine kleinere Klasse mehr.
    let narrow = select_valve(&rows, 0.3, 50.0, 1.0).unwrap();
    assert_eq!((narrow.best_d, narrow.next_d), (1.0, None));
    assert_eq!(narrow.control_deviation, 1.0);
}

#[test]
fn rising_preset_numbers_are_counted_upwards() {
    let rows = [zeile(1.0, 0.8, 3.0, ""), zeile(1.0, 0.4, 4.0, "")];
    // Zwei Stufen zu 0,5 zwischen 3 und 4, je kv 0,2. Bedarf 0,55 liegt 1,25 Stufen
    // unter 0,8, abgerundet eine: Voreinstellung 3,5 mit kv 0,6.
    let result = select_valve(&rows, 0.55, 50.0, 2.0).unwrap();
    assert_eq!(
        (result.branch, result.preset_suffix.as_str()),
        ("B", "3.50")
    );
    assert!((result.kv - 0.6).abs() < 1.0e-12);
}

fn alternativ(rows: &[ValveRow], liter: f64) -> AltValveResult {
    select_valve_alt(rows, liter, 2.0).unwrap()
}

#[test]
fn alternative_branch_joins_number_and_text_of_a_preset() {
    let rows = [zeile(2.0, 0.08, 4.0, "rot"), zeile(2.0, 0.04, 3.0, "blau")];
    // 100 l/h sind mehr als die erste Zeile: Meldung 0x5a1, größte Stellung.
    let large = alternativ(&rows, 100.0);
    assert_eq!((large.error_code, large.branch), (0x5a1, "B"));
    assert_eq!(large.preset_suffix, "4.00 / rot");
    // 40 l/h treffen die untere Zeile genau.
    let exact = alternativ(&rows, 40.0);
    assert_eq!((exact.error_code, exact.floor), (0, Some(2.0)));
    assert_eq!(exact.preset_suffix, "3.00 / blau");
    let unnamed = [zeile(2.0, 0.08, 0.0, ""), zeile(2.0, 0.04, 0.0, "")];
    assert_eq!(alternativ(&unnamed, 40.0).preset_suffix, "");
}

#[test]
fn alternative_branch_matches_text_presets_in_the_next_class() {
    let mut rows = [
        zeile(2.0, 0.10, 0.0, "A"),
        zeile(2.0, 0.05, 0.0, "B"),
        zeile(1.0, 0.08, 0.0, "A"),
        zeile(1.0, 0.04, 0.0, "B"),
    ];
    let result = alternativ(&rows, 50.0);
    assert_eq!((result.branch, result.preset_suffix.as_str()), ("A", "B"));
    assert_eq!((result.next_d, result.floor), (Some(1.0), Some(0.0)));
    assert_eq!(result.control_deviation, 2.0);
    // Liegt schon die 1-K-Zeile über dem Bedarf, entfällt die Nachrechnung.
    rows[3].q = 0.06;
    let above = alternativ(&rows, 50.0);
    assert_eq!((above.control_deviation, above.floor), (2.0, Some(1.0)));
}

#[test]
fn alternative_branch_rejects_incomplete_families() {
    let unsupported = select_valve_alt(&[], 50.0, 2.0).unwrap_err();
    assert_eq!(unsupported, AltValveError::LegacyOrUnsupported);
    assert!(unsupported.to_string().contains("branch not ported"));
    let single = select_valve_alt(&[zeile(2.0, 0.1, 1.0, "")], 50.0, 2.0).unwrap_err();
    assert_eq!(single, AltValveError::OriginalCode(0x592));
    assert_eq!(single.to_string(), "alternative valve error 0x592");
}

#[test]
fn valve_table_must_exist_and_be_complete() {
    let family = "V41DDAN11A001000015001";
    let missing = sta_path().with_file_name("fehlt.db3");
    let error = load_v41d_family(&missing, family).unwrap_err();
    assert!(error.to_string().contains("DB8STA catalog not found"));
    let error = load_v41d_family(&sta_path(), "V41DDAN99A001000015001").unwrap_err();
    assert!(error.to_string().contains("no V41D rows"));
    let copy = Kopie::of(&sta_path(), "v41kurz");
    copy.kuerzen("V41D", "V41DDAN11A001000015001003", 100);
    let error = load_v41d_family(&copy.path, family).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("is 100 bytes, expected at least208")
    );
}

#[test]
fn optimized_pass_needs_the_room_gate() {
    let rows = catalog();
    let mut project = sample(1);
    let valves = load_v41d_family(&sta_path(), "V41DDAN11A001000015001").unwrap();
    let radiator = project.radiators[0].clone();
    let row = rows.iter().find(|r| r.matches_radiator(&radiator)).unwrap();
    let total = radiator_output_sum_w(&project, 0);
    let on = recompute_forward_valve(row, &radiator, &project.rooms[0], total, &valves, true);
    assert_eq!(on.unwrap().selection.preset_suffix, "4.50");
    project.rooms[0].radiator_optimization_enabled = false;
    let off = recompute_forward_valve(row, &radiator, &project.rooms[0], total, &valves, true);
    assert!(off.unwrap_err().contains("bei deaktiviertem FB7-Gate"));
    let mut other = radiator.clone();
    other.valve_alternative_branch = true;
    let off = recompute_forward_alt_valve(row, &other, &project.rooms[0], total, &valves, true);
    assert!(off.unwrap_err().contains("bei deaktiviertem FB7-Gate"));
}
