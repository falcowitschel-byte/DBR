//! Randfälle der nachgebauten Rechenfunktionen. Die Sollwerte sind von Hand
//! gerechnet, der Rechenweg steht jeweils daneben.

mod gemeinsam;

use danbasic8::Project;
use danbasic8::calc::{apply_recalculated, effective_component_areas};
use danbasic8::floor::{
    pressure_loss_from_length_mbar, pressure_loss_mismatches, pressure_loss_model_is_exact,
};
use danbasic8::flow_controller::{
    FlowSettingBranchAInput, FlowSettingBranchSInput, FlowSettingFallbackInput,
    flow_setting_branch_a_45e220, flow_setting_branch_s_45e220,
    flow_setting_fallback_below_last_45e220, load_v31d_kvs_for_key,
};
use danbasic8::qt_setting::qt_setting_460890;
use danbasic8::radiator::{
    H1024OptimizedReturnInput, base_mass_flow_mismatches, density_mismatches,
    h1024_optimized_return_temperature_c, optimized_mass_flow_mismatches, radiator_output_sum_w,
    recompute_optimized_return, recompute_radiator_chain, unchecked_radiators,
};
use danbasic8::schnellauslegung::SchnellauslegungState;
use danbasic8::strand::{load_pressure_weighting_factor, load_strand_records};
use danbasic8::v31x::load_v31d_rows_for_head;
use gemeinsam::*;

#[test]
fn roof_window_reduces_the_roof_and_rooms_without_size_have_no_specific_load() {
    let mut room = sample(1).rooms[0].clone();
    room.component_present = [false; 10];
    room.component_present[1] = true;
    room.component_present[6] = true;
    room.component_areas_m2[1] = 2.0;
    room.component_areas_m2[6] = 12.0;
    room.deduct_roof_window_from_roof = false;
    assert_eq!(effective_component_areas(&room)[6], 12.0);
    room.deduct_roof_window_from_roof = true;
    assert_eq!(effective_component_areas(&room)[6], 10.0);
    // Dach (0,9 + 0,1) · 10 m² · 30 K = 300 W, Dachfenster (1,9 + 0,1) · 2 · 30 = 120 W.
    room.u_values[1] = 1.9;
    room.u_values[6] = 0.9;
    room.area_m2 = 0.0;
    room.volume_m3 = 0.0;
    let load = apply_recalculated(&mut room, -10.0);
    assert!((load.heating_load_w - 420.0).abs() < 1.0e-9);
    assert_eq!(room.specific_load_w_per_m2, 0.0);
    assert_eq!(room.specific_load_w_per_m3, 0.0);
}

#[test]
fn floor_circuits_lose_one_and_a_half_mbar_per_metre() {
    assert_eq!(pressure_loss_from_length_mbar(100.0), Some(150.0));
    assert_eq!(pressure_loss_from_length_mbar(-1.0), None);
    assert_eq!(pressure_loss_from_length_mbar(f64::NAN), None);
    let mut project = sample(5);
    assert!(pressure_loss_model_is_exact(&project));
    let room = project.floor_circuits[0].room_index.unwrap();
    let in_room = project.floor_circuits_for_room(room);
    assert!(in_room.iter().all(|c| c.room_index == Some(room)));
    assert_eq!(in_room.len(), 3);
    project.floor_circuits[0].length_m = 100.0;
    project.floor_circuits[0].pressure_loss_mbar = 149.0;
    let found = pressure_loss_mismatches(&project);
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("1 (stored 149.000 mbar, recomputed 150.000 mbar)"));
    assert!(!pressure_loss_model_is_exact(&project));
    // Ohne brauchbare Länge gibt es keinen Vergleichswert.
    project.floor_circuits[0].length_m = -1.0;
    assert!(pressure_loss_mismatches(&project).is_empty());
}

/// Beispiel 1, Hobbyraum mit genau einem Heizkörper.
fn hobbyraum(change: fn(&mut Project)) -> Project {
    let mut project = sample(1);
    change(&mut project);
    project
}

#[test]
fn mass_flows_without_spread_or_load_are_named_as_not_computable() {
    let project = hobbyraum(|p| p.rooms[0].return_temperature_c = 56.0);
    let found = base_mass_flow_mismatches(&project);
    assert_eq!(
        found,
        ["HKD01000000101 1 (stored 182.700 kg/h bei 1701.0 W und 0.0 K, nicht nachrechenbar)"]
    );
    assert_eq!(
        unchecked_radiators(&project),
        ["HKD01000000101: keine Leistung oder keine Spreizung"]
    );
    let still = hobbyraum(|p| {
        p.rooms[0].return_temperature_c = 56.0;
        p.radiators[0].mass_flow_kg_h = 0.0;
    });
    assert!(base_mass_flow_mismatches(&still).is_empty());

    let no_load = hobbyraum(|p| p.rooms[0].heating_load_w = 0.0);
    assert_eq!(
        optimized_mass_flow_mismatches(&no_load),
        ["HKD01000000101 1 (stored 60.900, nicht nachrechenbar)"]
    );
    let consistent = hobbyraum(|p| {
        p.rooms[0].heating_load_w = 0.0;
        p.radiators[0].mass_flow_optimized_kg_h = 0.0;
    });
    assert!(optimized_mass_flow_mismatches(&consistent).is_empty());
}

#[test]
fn radiators_without_a_room_are_skipped_or_named() {
    let mut project = hobbyraum(|p| p.radiators[0].density_kg_per_m3 = 1.0);
    assert_eq!(density_mismatches(&project).len(), 1);
    let radiator = project.radiators[0].clone();
    assert_eq!(project.room_of(&radiator).unwrap().1.name, "Hobbyraum");
    for (index, message) in [
        (None, "HKD01000000101: kein Raum zugeordnet"),
        (
            Some(99),
            "HKD01000000101: Raumindex 99 liegt außerhalb der Raumliste",
        ),
    ] {
        project.radiators[0].room_index = index;
        let radiator = project.radiators[0].clone();
        assert_eq!(project.room_of(&radiator).unwrap_err().to_string(), message);
        assert!(density_mismatches(&project).is_empty());
    }
}

#[test]
fn recomputation_needs_an_output_in_the_room() {
    let rows = catalog();
    let mut project = sample(1);
    let radiator = project.radiators[0].clone();
    let row = rows.iter().find(|r| r.matches_radiator(&radiator)).unwrap();
    let total = radiator_output_sum_w(&project, 0);
    assert_eq!(total, 1701.0);
    let room = &project.rooms[0];
    assert!(recompute_optimized_return(row, &radiator, room, total).is_some());
    assert!(recompute_optimized_return(row, &radiator, room, 0.0).is_none());
    assert!(recompute_radiator_chain(row, &radiator, room, 0.0).is_none());
    // Bei 50/49 °C liegt die Spreizung unter 1,9 K: keine Leistung, kein Durchfluss.
    let room = &mut project.rooms[0];
    room.radiator_optimization_enabled = false;
    room.supply_temperature_c = 50.0;
    room.return_temperature_c = 49.0;
    let chain = recompute_radiator_chain(row, &radiator, room, total).unwrap();
    assert_eq!(chain.base_output_w, 0.0);
    assert_eq!(chain.base_mass_flow_kg_h, 0.0);
    assert_eq!(chain.base_volume_flow_l_per_h, 0.0);
    assert_eq!(chain.optimized, None);
}

#[test]
fn cooling_search_rises_to_two_kelvin_below_the_room() {
    // Der Heizteil der Leistungsformel liefert unter Raumtemperatur immer 0 W.
    // Kein Kandidat ist besser, die Suche läuft bis Raum − 2 K = 22 °C durch.
    let result = h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
        target_output_w: 500.0,
        base_output_w: 800.0,
        flow_temperature_c: 10.0,
        start_return_temperature_c: 15.0,
        room_temperature_c: 24.0,
        reference_output_w: 1000.0,
        exponent: 1.3,
        mode: 'M',
        deduction_percent: 0.0,
        cooling_branch: true,
        alternate_reference: false,
    });
    assert_eq!(result, 22.0);
}

#[test]
fn branch_a_counts_upwards_when_the_lower_row_has_the_larger_setting() {
    // Vier Stufen zwischen 10 und 20 (Schrittweite 2,5), je 0,125 m³/h.
    // q = 0,75 liegt zwei Stufen unter 1,0: Einstellung 15, Druck 100 + 2/2,5·100.
    let input = FlowSettingBranchAInput {
        q_m3h: 0.75,
        q_hi: 1.0,
        x_hi: 10.0,
        a_hi: 2.5,
        y_hi: 100.0,
        q_lo: 0.5,
        x_lo: 20.0,
        y_lo: 200.0,
    };
    let result = flow_setting_branch_a_45e220(input).unwrap();
    assert_eq!(result.step, 2.0);
    assert_eq!(result.setting, 15.0);
    assert_eq!(result.setpoint_m3h, 0.75);
    assert_eq!(result.p6, 180.0);
    let falling = FlowSettingBranchAInput {
        x_hi: 20.0,
        x_lo: 10.0,
        ..input
    };
    assert_eq!(flow_setting_branch_a_45e220(falling).unwrap().setting, 15.0);
}

#[test]
fn branch_s_never_steps_beyond_the_lower_row() {
    // q liegt innerhalb der Vergleichstoleranz unter q_lo, der Quotient über 1.
    let q_lo = 1.0 - 1.0e-7;
    let input = FlowSettingBranchSInput {
        q_m3h: q_lo - 0.9e-8,
        q_hi: 1.0,
        x_hi: 4.0,
        a_hi: 0.0,
        y_hi: 0.0,
        q_lo,
        x_lo: 3.0,
        y_lo: 200.0,
        kvs: 0.0,
        rho: 1000.0,
    };
    let result = flow_setting_branch_s_45e220(input).unwrap();
    assert_eq!((result.step, result.setting), (1.0, 3.0));
    // Fehlt einer der beiden Drücke, gilt der obere (hier 0), Kvs 0 bringt keinen Verlust.
    assert_eq!((result.local_71c, result.p6), (0.0, 0.0));
}

#[test]
fn fallback_applies_only_at_or_below_the_last_row() {
    let input = FlowSettingFallbackInput {
        q_m3h: 0.4,
        last_q: 0.5,
        last_x: 0.0,
        last_y: 200.0,
        kvs: 0.0,
        rho: 1000.0,
    };
    let result = flow_setting_fallback_below_last_45e220(input).unwrap();
    assert_eq!(result.numeric_text, None);
    assert_eq!((result.setpoint_m3h, result.p6), (0.5, 200.0));
    let above = FlowSettingFallbackInput {
        q_m3h: 0.6,
        ..input
    };
    assert_eq!(flow_setting_fallback_below_last_45e220(above), None);
}

#[test]
fn controller_keys_and_records_that_are_too_short_are_rejected() {
    let error = load_v31d_kvs_for_key(&regler_path(), "V31DSYN13N").unwrap_err();
    assert!(format!("{error:#}").contains("22-byte prefix, got 10 bytes"));
    let copy = Kopie::of(&regler_path(), "kurzv31d");
    let key = "V31DSYN13N001000025001";
    assert_eq!(load_v31d_kvs_for_key(&copy.path, key).unwrap(), Some(0.0));
    copy.kuerzen("V31D", key, 40);
    let error = load_v31d_kvs_for_key(&copy.path, key).unwrap_err();
    assert!(format!("{error:#}").contains("is 40 bytes, expected at least64"));
}

#[test]
fn filter_fields_are_shown_as_text() {
    let rows = load_v31d_rows_for_head(&regler_path(), "SYN12B00100").unwrap();
    assert_eq!(rows[0].filter_lossy(0), "A");
    assert_eq!(rows[0].filter_lossy(3), "D");
}

#[test]
fn sensor_setting_respects_the_table_anomaly_and_the_tolerance() {
    // DN > 20, Bereich 0: Zeile 90 % beginnt wegen des Rohwerts 39,0 erst bei 31,5 °C,
    // Zeile 80 % schon bei 30,5 °C. Dazwischen fehlt die Stützstelle.
    assert_eq!(qt_setting_460890(31.0, 0, 85.0, 25.0), None);
    assert!(qt_setting_460890(31.5, 0, 85.0, 25.0).is_some());
    // 5e-9 K unter der Stützstelle gilt als gleich und wird darauf begrenzt.
    // 20 %, DN 15: 38 °C ist die erste Stützstelle, dort 0 Umdrehungen.
    assert_eq!(qt_setting_460890(38.0, 0, 20.0, 15.0), Some(0.0));
    assert_eq!(qt_setting_460890(38.0 - 5.0e-9, 0, 20.0, 15.0), Some(0.0));
}

#[test]
fn dialog_fields_ignore_an_unchanged_value() {
    let mut state = SchnellauslegungState {
        tv_c: 70.0,
        tr_c: 55.0,
        power_w: 1000.0,
        mass_flow_kg_h: 57.0,
        volume_flow_l_h: 58.0,
        length_m: 10.0,
        dp_a_mbar: 50.0,
        dp_b_mbar: 5.0,
        combined_pressure_mbar: 62.5,
        pump_head_m: 0.7,
        difference_pressure_mbar: 100.0,
        density_kg_per_m3: 977.5,
        heat_capacity_kj_per_kg_k: 4.2,
        weighting_factor: 0.75,
        mode: 0,
    };
    let before = state.clone();
    assert!(!state.update_tr(55.0));
    assert!(!state.update_dp_a(50.0));
    assert!(!state.update_dp_b(5.0));
    assert!(!state.update_combined_pressure(62.5));
    assert!(!state.update_pump_head(0.7));
    assert!(!state.update_difference_pressure(100.0));
    assert_eq!(state, before);
    // 60 + 5 + 0,75 · 10 = 72,5 mbar
    assert!(state.update_dp_a(60.0));
    assert_eq!(state.combined_pressure_mbar, 72.5);
}

#[test]
fn strand_records_must_be_complete_and_plausible() {
    let source = sample_path(1);
    let missing = source.with_file_name("fehlt.db3");
    let error = load_pressure_weighting_factor(&missing).unwrap_err();
    assert!(format!("{error:#}").contains("project database not found"));
    let error = load_strand_records(&source, "FB7").unwrap_err();
    assert!(format!("{error:#}").contains("unsupported strand table"));

    let copy = Kopie::sample(1, "strangdaten");
    copy.patch("STD", "STD0101", 0xd8, &[0; 0x2c]);
    copy.zahl("STD", "STD0101", 0x58, 0.0);
    let record = &load_strand_records(&copy.path, "STD").unwrap()[0];
    assert_eq!(record.descriptor, "");
    let checks = record.checks(0.75);
    assert_eq!(checks.expected_volume_flow_l_per_h, None);
    assert!(!checks.volume_flow_match);
    assert!(checks.pressure_match);

    copy.zahl("STD", "STD0101", 0x88, 0.0);
    let error = load_strand_records(&copy.path, "STD").unwrap_err();
    assert!(format!("{error:#}").contains("Dichte oder Durchflusskennwert ungültig"));
    copy.kuerzen("STD", "STD0101", 300);
    let error = load_strand_records(&copy.path, "STD").unwrap_err();
    assert!(format!("{error:#}").contains("is 300 bytes, expected at least344"));
}
