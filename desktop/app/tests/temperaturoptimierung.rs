//! Randfälle der dreistufigen Temperatursuche. Die Leistung ist hier ein
//! einfaches Modell, dadurch lässt sich jeder Suchlauf von Hand nachgehen.

mod gemeinsam;

use danbasic8::temperature::{
    RoomOutputModel, TemperatureOptimizationInput, TemperatureOutputModel,
    evaluate_temperature_project, load_temperature_settings, optimize_temperature,
    room_radiator_output_sum_at,
};
use gemeinsam::*;

/// Leistung 10 W je Grad Vorlauf. `last` ist der Ersatzwert nach einer
/// Teilrechnung des letzten Heizkörpers.
struct Modell {
    sum: f64,
    last: Option<f64>,
}

impl TemperatureOutputModel for Modell {
    fn recompute_all(&mut self, flow: f64, _return: f64) {
        self.sum = flow * 10.0;
    }
    fn recompute_last(&mut self, flow: f64, _return: f64) {
        self.sum = self.last.unwrap_or(flow * 10.0);
    }
    fn running_sum(&self) -> f64 {
        self.sum
    }
}

/// Sucht ab `start` (Vorlauf, Rücklauf). Rücklauf mindestens `min`, Spreizung `spread`.
fn suche(start: (f64, f64), min: f64, spread: f64, load: f64, last: Option<f64>) -> (f64, f64) {
    let input = TemperatureOptimizationInput {
        enabled: true,
        start_flow_temperature_c: start.0,
        start_return_temperature_c: start.1,
        min_return_temperature_c: min,
        spread_k: spread,
        max_optimization: true,
        heating_load_w: load,
    };
    let mut model = Modell {
        sum: start.0 * 10.0,
        last,
    };
    let result = optimize_temperature(&input, &mut model);
    (result.flow_temperature_c, result.return_temperature_c)
}

#[test]
fn too_cold_a_start_is_raised_until_the_load_is_covered() {
    // 450 W brauchen 45 °C. Das Original geht danach noch einen Schritt weiter.
    assert_eq!(suche((40.0, 30.0), 30.0, 10.0, 450.0, None), (46.0, 36.0));
}

#[test]
fn unreachable_load_stops_at_ninety_degrees() {
    assert_eq!(suche((40.0, 30.0), 30.0, 10.0, 5000.0, None), (90.0, 80.0));
}

#[test]
fn failing_last_radiator_undoes_the_extra_step_until_the_limit() {
    // Ab 45 °C nimmt jeder Durchlauf den Zusatzschritt zurück und steigt um 1 K.
    // Nach 100 Durchläufen steht der Vorlauf bei 40 + 100 °C.
    assert_eq!(
        suche((40.0, 30.0), 30.0, 10.0, 450.0, Some(0.0)),
        (140.0, 130.0)
    );
}

#[test]
fn ample_output_lowers_the_pair_to_thirty_degrees_return() {
    // Rücklauf 55 → 40, Vorlauf 70 → 60, danach beide gemeinsam bis Rücklauf 30.
    assert_eq!(suche((70.0, 55.0), 40.0, 20.0, 100.0, None), (50.0, 30.0));
}

#[test]
fn room_without_load_keeps_its_pair() {
    assert_eq!(suche((70.0, 55.0), 40.0, 20.0, 0.0, None), (70.0, 55.0));
}

#[test]
fn unknown_radiators_keep_the_stored_output() {
    let project = sample(1);
    let rows = catalog();
    assert_eq!(
        room_radiator_output_sum_at(&project, &rows, 0, 56.0, 48.0),
        Some(1701.0)
    );
    assert_eq!(
        room_radiator_output_sum_at(&project, &[], 0, 56.0, 48.0),
        None
    );
    let twice = [rows.clone(), rows.clone()].concat();
    assert_eq!(
        room_radiator_output_sum_at(&project, &twice, 0, 56.0, 48.0),
        None
    );
    let mut model = RoomOutputModel::new(&project, &[], 0).unwrap();
    model.recompute_all(70.0, 55.0);
    model.recompute_last(70.0, 55.0);
    assert_eq!(model.running_sum(), 1701.0);
    assert!(RoomOutputModel::new(&project, &rows, 99).is_none());
    let settings = load_temperature_settings(&sample_path(1)).unwrap();
    let error = evaluate_temperature_project(&project, &[], settings).unwrap_err();
    assert!(error.to_string().starts_with("FB7010000001: Katalogzeile"));
}

#[test]
fn settings_need_a_complete_project_record() {
    let missing = sample_path(1).with_file_name("fehlt.db3");
    let error = load_temperature_settings(&missing).unwrap_err();
    assert!(error.to_string().contains("project database not found"));
    let copy = Kopie::sample(1, "agdkurz");
    copy.kuerzen("AGD", "AGD01", 0x17f);
    let error = load_temperature_settings(&copy.path).unwrap_err();
    assert!(error.to_string().contains("AGD too short for 0x17f"));
}
