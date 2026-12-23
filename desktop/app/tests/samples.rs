use std::path::PathBuf;

use danbasic8::calc::{recalculate_standard, standard_model_is_exact, standard_model_mismatches};
use danbasic8::load_project;
use danbasic8::radiator::{
    oversizing_mismatches, oversizing_model_is_exact, recomputed_oversizing_factor,
};
use danbasic8::report::{home_summary, html_report, room_row_joined, rooms_tsv, summary_json};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
        .join("ddb8.db3")
}

/// Captured verbatim from the original DanBasic 8.01.02 accessibility tree
/// (`rust/research/ui-samples/sample1-heizlast-tree.txt`).
const SAMPLE1_UI_ROWS: [&str; 11] = [
    "01, 101, Hobbyraum, 20.0, 6.46, 4.29, 27.71, 2.30, 63.73, 0.50, 966, 325, 1291, 46.6, 60.9, 1",
    "01, 102, Flur (innerhalb Nutzungseinheit), 20.0, 3.56, 2.88, 10.25, 2.30, 23.58, 0.50, 481, 120, 601, 58.7, 20.6, 1",
    "02, 201, Wohn- und Esszimmer, 20.0, 6.09, 6.09, 37.13, 2.50, 92.83, 0.50, 2418, 473, 2892, 77.9, 170.8, 3",
    "02, 202, Diele, 20.0, 3.77, 3.77, 14.24, 2.50, 35.60, 0.50, 643, 182, 825, 57.9, 31.2, 1",
    "02, 203, Küche, 20.0, 3.34, 3.58, 11.96, 2.50, 29.90, 0.50, 868, 152, 1020, 85.3, 95.3, 1",
    "02, 204, WC - Gäste, 20.0, 1.05, 2.35, 2.47, 2.50, 6.18, 0.50, 267, 32, 298, 120.7, 48.3, 1",
    "03, 301, Schlafzimmer, 20.0, 6.47, 3.87, 25.04, 2.50, 62.60, 0.50, 1375, 319, 1694, 67.7, 119.3, 2",
    "03, 302, Kind 1, 20.0, 4.25, 2.93, 12.45, 2.50, 31.13, 0.50, 805, 159, 964, 77.4, 57.5, 1",
    "03, 303, Diele, 20.0, 2.77, 3.63, 10.06, 2.50, 25.15, 0.50, 255, 128, 384, 38.1, 23.7, 1",
    "03, 304, Bad, 24.0, 2.32, 2.77, 6.43, 2.50, 16.08, 0.50, 522, 93, 615, 95.6, 25.0, 1",
    "03, 305, Kind 2, 20.0, 3.97, 3.87, 15.36, 2.50, 38.40, 0.50, 901, 196, 1097, 71.4, 61.6, 1",
];

#[test]
fn sample1_room_rows_match_original_ui_exactly() {
    let project = load_project(fixture("sample1")).expect("sample1 loads");
    assert_eq!(project.rooms.len(), 11);
    assert_eq!(project.radiators.len(), 14);
    assert_eq!(project.floor_circuits.len(), 0);
    let actual: Vec<String> = (0..project.rooms.len())
        .map(|index| room_row_joined(&project, index))
        .collect();
    assert_eq!(actual, SAMPLE1_UI_ROWS);
}

#[test]
fn sample1_metadata_and_levels_match_original_ui() {
    let project = load_project(fixture("sample1")).expect("sample1 loads");
    assert_eq!(project.meta.building_name, "Gebäude 1");
    assert_eq!(project.meta.date, "15.01.2024");
    assert_eq!(project.meta.postal_code, "63322");
    assert_eq!(project.meta.location, "Rödermark");
    assert_eq!(project.meta.outdoor_temperature_c, -10.0);
    let levels: Vec<(&str, &str)> = project
        .levels
        .iter()
        .map(|level| (level.number.as_str(), level.name.as_str()))
        .collect();
    assert_eq!(
        levels,
        vec![("01", "Keller"), ("02", "Erdgeschoss"), ("03", "OG")]
    );
    assert_eq!(project.rooms[4].name, "Küche");
    assert_eq!(project.rooms[5].name, "WC - Gäste");
    assert_eq!(project.table_counts["FB7"], 11);
    assert_eq!(project.table_counts["HKD"], 14);
    assert!(project.warnings.is_empty());
}

#[test]
fn all_standard_rooms_recalculate_exactly() {
    for sample in ["sample1", "sample2", "sample3", "sample4", "sample5"] {
        let project = load_project(fixture(sample)).expect("fixture loads");
        assert!(
            standard_model_is_exact(&project),
            "{sample}: {:?}",
            standard_model_mismatches(&project)
        );
        for room in &project.rooms {
            let calc = recalculate_standard(room, project.meta.outdoor_temperature_c);
            assert!((calc.heating_load_w - room.heating_load_w).abs() < 0.002);
            assert!((calc.transmission_loss_w - room.transmission_loss_w).abs() < 0.002);
            assert!((calc.ventilation_loss_w - room.ventilation_loss_w).abs() < 0.002);
        }
    }
}

#[test]
fn insulated_sample_recalculates_exactly_without_overwriting() {
    let project = load_project(fixture("sample3")).expect("sample3 loads");
    let mismatches = standard_model_mismatches(&project);
    assert!(mismatches.is_empty(), "{mismatches:?}");
    assert!(standard_model_is_exact(&project));
    // Stored results remain untouched by the reader.
    assert!((project.rooms[0].heating_load_w - 1166.3178).abs() < 0.0001);
    assert!((project.rooms[0].transmission_loss_w - 841.2948).abs() < 0.0001);
    assert_eq!(project.rooms[0].insulation_classes[1], 2);
    let recalculated = recalculate_standard(&project.rooms[0], -10.0);
    assert!((recalculated.heating_load_w - 1166.3178).abs() < 0.0001);
}

#[test]
fn sample5_floor_circuits_are_decoded() {
    let project = load_project(fixture("sample5")).expect("sample5 loads");
    assert_eq!(project.rooms.len(), 11);
    assert_eq!(project.radiators.len(), 8);
    assert_eq!(project.floor_circuits.len(), 6);
    let first = &project.floor_circuits[0];
    assert_eq!(first.area_m2, 9.0);
    assert!((first.water_flow_l_per_min - 1.9753010006115443).abs() < 1e-12);
    assert_eq!(first.length_m, 90.0);
    assert_eq!(first.pressure_loss_mbar, 135.0);
    assert_eq!(first.descriptor, "000000101");
    assert_eq!(project.radiators[2].room_index, Some(5));
    assert!((project.radiators[2].oversizing_factor - 1.6093907685770434).abs() < 1e-12);
}

#[test]
fn radiator_values_match_original_heater_page_for_room101() {
    let project = load_project(fixture("sample1")).expect("sample1 loads");
    let heaters = project.radiators_for_room(0);
    assert_eq!(heaters.len(), 1);
    let h = heaters[0];
    assert_eq!(h.thickness_mm, 102.0);
    assert_eq!(h.height_mm, 600.0);
    assert_eq!(h.length_mm, 1800.0);
    assert_eq!(h.output_w, 1701.0);
    assert_eq!(h.mass_flow_kg_h, 182.7);
    assert_eq!(h.kv_without_heating_load, 0.85);
    assert_eq!(h.control_deviation_without_heating_load_k, 2.4);
    assert_eq!(h.preset_without_heating_load, "N");
    assert!((h.kv_optimized - 0.2775).abs() < 1e-10);
    assert_eq!(h.control_deviation_optimized_k, 1.5);
    assert_eq!(h.return_temperature_optimized_c, 37.8);
    assert_eq!(h.mass_flow_optimized_kg_h, 60.9);
    assert_eq!(h.preset_with_heating_load.as_deref(), Some("4.50"));
    assert!((h.oversizing_factor - 1.3178844120073911).abs() < 1e-12);

    // Values visible on the original Temperaturoptimierung page.
    let factors: Vec<f64> = project
        .radiators
        .iter()
        .take(5)
        .map(|h| h.oversizing_factor)
        .collect();
    let expected = [
        1.3178844120073911,
        1.7447478764472342,
        1.1830398903345192,
        1.1830398903345192,
        1.1830398903345192,
    ];
    assert_eq!(factors, expected);
}

#[test]
fn text_json_and_html_projections_are_consistent() {
    let project = load_project(fixture("sample1")).expect("sample1 loads");
    let tsv = rooms_tsv(&project);
    assert_eq!(tsv.lines().count(), 12);
    assert!(
        tsv.lines()
            .nth(1)
            .unwrap()
            .starts_with("01\t101\tHobbyraum\t20.0\t6.46")
    );
    let summary = summary_json(&project);
    assert_eq!(summary["schema"], "danbasic8.rebuild.summary.v1");
    assert_eq!(summary["totals"]["rooms"], 11);
    assert_eq!(summary["invariant_status"]["all_exact"], true);
    assert_eq!(summary["invariant_status"]["oversizing_factor_exact"], true);
    assert_eq!(
        summary["invariant_status"]["optimized_mass_flow_exact"],
        true
    );
    assert!(
        summary["calculation_status"]["standard_model_exact"]
            .as_bool()
            .unwrap()
    );
    assert!((summary["totals"]["heating_load_w"].as_f64().unwrap() - 11680.838).abs() < 0.01);
    let html = html_report(&project);
    assert!(html.contains("Wohn- und Esszimmer"));
    assert!(html.contains("63322 Rödermark"));
    assert!(html.contains("Heizlast-Nachrechnung"));
    assert!(html.contains("HKD-Invarianten"));
    assert!(!html.contains("<script"));
    assert!(home_summary(&project).contains("Gesamtheizlast: 11680.838 W"));
}

#[test]
fn stored_oversizing_factors_equal_radiator_output_sum_div_room_load() {
    let mut checked = 0usize;
    for sample in ["sample1", "sample2", "sample3", "sample4", "sample5"] {
        let project = load_project(fixture(sample)).expect("sample loads");
        let mismatches = oversizing_mismatches(&project);
        assert!(
            mismatches.is_empty(),
            "{sample}: oversizing factor mismatches: {mismatches:?}"
        );
        assert!(oversizing_model_is_exact(&project));
        for (index, room) in project.rooms.iter().enumerate() {
            let radiators = project.radiators_for_room(index);
            if radiators.is_empty() {
                continue;
            }
            let output_sum: f64 = radiators.iter().map(|radiator| radiator.output_w).sum();
            let expected = output_sum / room.heating_load_w;
            let actual = recomputed_oversizing_factor(&project, index).unwrap();
            assert_eq!(actual, expected);
            for radiator in radiators {
                assert_eq!(radiator.oversizing_factor, expected);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 64, "14+14+14+14+8 HKD records checked");
}
