//! End-to-end checks for side effects that stdout-only recorded cases cannot cover.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_danbasic8")
}

fn sample1() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("sample1")
        .join("ddb8.db3")
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "danbasic8-cli-contract-{}-{name}",
        std::process::id()
    ));
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

fn run(args: &[std::ffi::OsString]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("run danbasic8 CLI")
}

#[test]
fn dry_run_previews_do_not_create_the_output_database() {
    let dir = scratch_dir("dry-run");
    let out = dir.join("unused-preview.db3");
    let project = sample1();
    let out_arg = out.as_os_str().to_owned();
    let project_arg = project.as_os_str().to_owned();

    let room_args = vec![
        "set-room".into(),
        project_arg.clone(),
        "--out".into(),
        out_arg.clone(),
        "--room".into(),
        "101".into(),
        "--indoor-temperature".into(),
        "21.0".into(),
        "--air-change".into(),
        "0.6".into(),
        "--u".into(),
        "0=3.2".into(),
        "--area".into(),
        "0=1.8".into(),
        "--insulation".into(),
        "3=2".into(),
        "--dry-run".into(),
    ];
    let room = run(&room_args);
    assert!(room.status.success(), "{room:?}");
    let room_stdout = String::from_utf8_lossy(&room.stdout);
    assert!(room_stdout.contains("Vorschau (nicht gespeichert)"));
    assert!(room_stdout.contains("Heizlast: 1290.705 W -> 1441.851 W"));
    assert!(!out.exists());

    let outdoor_args = vec![
        "set-outdoor".into(),
        project_arg.clone(),
        "--out".into(),
        out_arg.clone(),
        "--outdoor-temperature".into(),
        "-12.0".into(),
        "--dry-run".into(),
    ];
    let outdoor = run(&outdoor_args);
    assert!(outdoor.status.success(), "{outdoor:?}");
    let outdoor_stdout = String::from_utf8_lossy(&outdoor.stdout);
    assert!(outdoor_stdout.contains("Gebäude-Heizlast: 11680.8 W -> 12454.7 W"));
    assert!(!out.exists());

    let meta_args = vec![
        "set-meta".into(),
        project_arg,
        "--out".into(),
        out_arg,
        "--building-name".into(),
        "Musterhaus".into(),
        "--date".into(),
        "20.12.2026".into(),
        "--postal-code".into(),
        "12345".into(),
        "--location".into(),
        "Musterstadt".into(),
        "--dry-run".into(),
    ];
    let meta = run(&meta_args);
    assert!(meta.status.success(), "{meta:?}");
    let meta_stdout = String::from_utf8_lossy(&meta.stdout);
    assert!(meta_stdout.contains("Gebäude: Musterhaus"));
    assert!(meta_stdout.contains("PLZ/Ort: 12345 Musterstadt"));
    assert!(!out.exists());

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn saved_room_edit_is_stale_for_audit_until_optimizer_results_exist() {
    let dir = scratch_dir("stale-audit");
    let out = dir.join("edited-room.db3");
    if out.exists() {
        fs::remove_file(&out).expect("remove stale scratch output");
    }
    let project = sample1();
    let project_arg = project.as_os_str().to_owned();
    let out_arg = out.as_os_str().to_owned();

    let edit = run(&[
        "set-room".into(),
        project_arg,
        "--out".into(),
        out_arg.clone(),
        "--room".into(),
        "101".into(),
        "--indoor-temperature".into(),
        "21.0".into(),
        "--air-change".into(),
        "0.6".into(),
        "--u".into(),
        "0=3.2".into(),
        "--area".into(),
        "0=1.8".into(),
        "--insulation".into(),
        "3=2".into(),
    ]);
    assert!(edit.status.success(), "{edit:?}");
    assert!(out.is_file());
    assert!(String::from_utf8_lossy(&edit.stdout).contains("Bearbeitete Kopie gespeichert:"));

    let audit = run(&["audit".into(), out_arg, "--require-exact".into()]);
    assert!(!audit.status.success());
    let stdout = String::from_utf8_lossy(&audit.stdout);
    assert!(stdout.contains("Überdimensionierungsfaktor (14 HKD-Records): abweichend"));
    assert!(
        stdout.contains("Optimierter Massenstrom (13 positive von 14 HKD-Records): abweichend")
    );
    assert!(stdout.contains("Überdimensionierung: HKD01000000101 1"));
    assert!(stdout.contains("Optimierter Massenstrom: HKD01000000101 1"));
    assert!(stdout.contains("Volumenstrom (14 HKD-Records, Basis und optimiert): exakt"));
    assert!(stdout.contains("Basis-Massenstrom (14 HKD-Records): exakt"));

    let _ = fs::remove_file(&out);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn heating_outputs_recomputes_from_committed_catalog_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let catalog_arg = root.join("vdi-catalog-sample.db3").into_os_string();
    for (sample, expected_count, first_output) in [
        (1, 14, 1701.0),
        (2, 14, 2461.0),
        (3, 14, 2461.0),
        (4, 14, 2461.0),
        (5, 8, 2461.0),
    ] {
        let project_arg = root
            .join(format!("sample{sample}/ddb8.db3"))
            .into_os_string();
        let output = run(&[
            "heating-outputs".into(),
            project_arg,
            "--catalog".into(),
            catalog_arg.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid heating-output JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.heating-outputs.v1");
        assert_eq!(report["all_exact"], true);
        assert_eq!(report["radiators"], expected_count);
        let records = report["records"].as_array().expect("records array");
        assert_eq!(records.len(), expected_count);
        assert!(records.iter().all(|record| record["exact"] == true));
        assert!(
            records
                .iter()
                .all(|record| record["matching_body_rows"] == 1)
        );
        let first = records
            .iter()
            .find(|record| record["radiator_key"] == "HKD01000000101")
            .expect("first radiator");
        assert_eq!(first["computed_output_w"], first_output);
        assert_eq!(first["stored_output_w"], first_output);
        assert_eq!(first["construction_group_code"], "001001001");
        assert_eq!(first["construction_type_code"], "22");
        assert_eq!(first["performance_mode"], "M");
    }
}

#[test]
fn optimized_returns_recompute_all_positive_stored_values_from_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let catalog_arg = root.join("vdi-catalog-sample.db3").into_os_string();
    for (sample, positive, skipped) in [(1, 13, 1), (2, 13, 1), (3, 13, 1), (4, 13, 1), (5, 8, 0)] {
        let output = run(&[
            "optimized-returns".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog_arg.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid optimized-returns JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.optimized-returns.v1");
        assert_eq!(report["all_exact"], true);
        assert_eq!(report["positive_optimized_records"], positive);
        assert_eq!(
            report["skipped_zero_optimized_keys"]
                .as_array()
                .expect("skipped array")
                .len(),
            skipped
        );
        let records = report["records"].as_array().expect("records array");
        assert_eq!(records.len(), positive);
        assert!(records.iter().all(|record| {
            record["return_exact"] == true
                && record["mass_flow_exact"] == true
                && record["base_output_exact"] == true
        }));
        if sample <= 4 {
            assert_eq!(report["skipped_zero_optimized_keys"][0], "HKD01000000601");
            let skipped_records = report["skipped_zero_optimized_records"]
                .as_array()
                .expect("skipped diagnostics");
            assert_eq!(skipped_records.len(), 1);
            assert_eq!(skipped_records[0]["stored_fields_zero"], true);
            assert_eq!(skipped_records[0]["return_temperature_optimized_c"], 0.0);
            assert_eq!(skipped_records[0]["mass_flow_optimized_kg_h"], 0.0);
        }
        if sample == 1 {
            let first = records
                .iter()
                .find(|record| record["radiator_key"] == "HKD01000000101")
                .expect("first radiator");
            assert_eq!(first["computed_return_temperature_optimized_c"], 37.8);
            assert_eq!(first["stored_return_temperature_optimized_c"], 37.8);
            assert_eq!(first["computed_mass_flow_optimized_kg_h"], 60.9);
            assert_eq!(first["stored_mass_flow_optimized_kg_h"], 60.9);
        }
    }
}

#[test]
fn optimized_returns_require_exact_rejects_stale_edited_copy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let edited = root.join("../../reports/sample1-room101-edit.db3");
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    let output = run(&[
        "optimized-returns".into(),
        edited.as_os_str().to_owned(),
        "--catalog".into(),
        catalog.clone(),
        "--json".into(),
    ]);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("valid optimized-returns JSON");
    assert_eq!(report["all_exact"], false);
    let first = report["records"]
        .as_array()
        .expect("records")
        .iter()
        .find(|record| record["radiator_key"] == "HKD01000000101")
        .expect("first radiator");
    assert_eq!(first["base_output_w"], 1630.0);
    assert_eq!(first["stored_base_output_w"], 1701.0);
    assert_eq!(first["base_output_exact"], false);
    assert_eq!(first["computed_return_temperature_optimized_c"], 43.2);
    assert_eq!(first["stored_return_temperature_optimized_c"], 37.8);
    assert_eq!(first["return_exact"], false);
    assert!(
        report["mismatches"]
            .as_array()
            .is_some_and(|m| !m.is_empty())
    );

    let failed = run(&[
        "optimized-returns".into(),
        edited.as_os_str().to_owned(),
        "--catalog".into(),
        catalog,
        "--require-exact".into(),
    ]);
    assert!(!failed.status.success());
    assert_eq!(failed.status.code(), Some(1));
}

#[test]
fn valve_results_recompute_all_124_tuples_from_committed_family_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let sta = root.join("db8sta-v41d-sample.db3").into_os_string();
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    for (sample, base_cases, optimized_cases) in [
        (1, 14, 13),
        (2, 14, 13),
        (3, 14, 13),
        (4, 14, 13),
        (5, 8, 8),
    ] {
        let output = run(&[
            "valve-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--sta".into(),
            sta.clone(),
            "--catalog".into(),
            catalog.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid valve-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.valve-results.v1");
        assert_eq!(report["all_exact"], true);
        assert_eq!(report["v41d_rows"], 16);
        assert_eq!(report["base_cases"], base_cases);
        assert_eq!(report["optimized_cases"], optimized_cases);
        let records = report["records"].as_array().expect("records");
        assert_eq!(records.len(), base_cases + optimized_cases);
        assert!(records.iter().all(|record| {
            record["kv_exact"] == true
                && record["control_deviation_exact"] == true
                && record["preset_exact"] == true
                && record["density_exact"] == true
                && record["chain_exact"] == true
        }));
        if sample == 1 {
            let first_base = records
                .iter()
                .find(|record| {
                    record["radiator_key"] == "HKD01000000101" && record["mode"] == "base"
                })
                .expect("first base");
            assert_eq!(first_base["computed_kv"], 0.85);
            assert_eq!(first_base["computed_control_deviation_k"], 2.4);
            assert_eq!(first_base["computed_preset_suffix"], "N");
            assert_eq!(first_base["floor"], -4.0);
            assert_eq!(first_base["branch"], "first_row_0x58f");
            assert_eq!(first_base["error_code"], 0x58f);
            let first_opt = records
                .iter()
                .find(|record| {
                    record["radiator_key"] == "HKD01000000101" && record["mode"] == "optimized"
                })
                .expect("first optimized");
            assert!((first_opt["computed_kv"].as_f64().unwrap() - 0.2775).abs() < 1.0e-15);
            assert_eq!(first_opt["computed_control_deviation_k"], 1.5);
            assert_eq!(first_opt["computed_preset_suffix"], "4.50");
            assert_eq!(first_opt["floor"], 5.0);
        }
    }
}

#[test]
fn strand_results_verify_pressure_identities_for_all_samples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    for sample in 1..=5 {
        let output = run(&[
            "strand-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid strand-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.strand-results.v1");
        assert_eq!(report["all_exact"], true);
        assert_eq!(report["records"], 2);
        assert_eq!(report["weighting_factor"], 0.75);
        let results = report["results"].as_array().expect("results");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|record| {
            record["pressure_match"] == true
                && record["loss_match"] == true
                && record["pump_head_match"] == true
                && record["volume_flow_match"] == true
                && record["all_exact"] == true
        }));
        let sad = results
            .iter()
            .find(|record| record["table"] == "SAD")
            .expect("SAD");
        let std = results
            .iter()
            .find(|record| record["table"] == "STD")
            .expect("STD");
        assert_eq!(sad["descriptor"], "Strang");
        assert_eq!(std["descriptor"], "000000101Strang 1");
        if sample == 1 {
            assert!((sad["stored_pump_head_m"].as_f64().unwrap() - 0.6053316932).abs() < 1e-10);
            assert!((std["stored_pump_head_m"].as_f64().unwrap() - 1.0489890854).abs() < 1e-10);
        }
        if sample == 2 {
            assert_eq!(sad["setpoint_mbar"], 100.0);
            assert_eq!(sad["setpoint_label"], "Festwert 100mbar");
            assert!((sad["stored_pump_head_m"].as_f64().unwrap() - 1.1053316932).abs() < 1e-10);
        }
    }
}

#[test]
fn temperature_results_match_sample1_global_scenario_and_disabled_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    for sample in 1..=5 {
        let output = run(&[
            "temperature-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid temperature-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.temperature-results.v1");
        assert_eq!(report["verification_passed"], true);
        assert_eq!(report["globally_applicable"], true);
        assert_eq!(report["stored_active_pair_uniform"], true);
        let rooms = report["rooms"].as_array().expect("rooms");
        assert_eq!(rooms.len(), 11);
        if sample == 1 {
            assert_eq!(report["settings"]["enabled"], true);
            assert_eq!(report["settings"]["spread_k"], 8.0);
            assert_eq!(report["settings"]["generator_kind"], 4);
            assert_eq!(report["settings"]["max_optimization"], true);
            assert_eq!(report["stored_active_pair"]["flow_temperature_c"], 56.0);
            assert_eq!(report["stored_active_pair"]["return_temperature_c"], 48.0);
            assert_eq!(report["matching_individual_room_count"], 1);
            assert_eq!(report["all_individual_match_stored"], false);
            let kitchen = rooms
                .iter()
                .find(|room| room["room_name"] == "Küche")
                .expect("kitchen");
            assert_eq!(kitchen["computed_individual_flow_temperature_c"], 56.0);
            assert_eq!(kitchen["computed_individual_return_temperature_c"], 48.0);
            assert_eq!(kitchen["matches_stored_active"], true);
            let hobby = rooms
                .iter()
                .find(|room| room["room_name"] == "Hobbyraum")
                .expect("hobby");
            assert_eq!(hobby["computed_individual_flow_temperature_c"], 51.0);
            assert_eq!(hobby["computed_individual_return_temperature_c"], 43.0);
            assert_eq!(hobby["matches_stored_active"], false);
        } else {
            assert_eq!(report["settings"]["enabled"], false);
            assert_eq!(report["settings"]["spread_k"], 15.0);
            assert_eq!(report["all_individual_match_stored"], true);
            assert!(rooms.iter().all(|room| {
                room["computed_individual_flow_temperature_c"] == 70.0
                    && room["computed_individual_return_temperature_c"] == 55.0
                    && room["matches_stored_active"] == true
                    && room["matches_prior"] == true
            }));
        }
    }
}

#[test]
fn temperature_results_match_all_55_committed_golden_room_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-temperature-golden.json")).unwrap())
            .expect("golden JSON");
    assert_eq!(golden["schema"], "danbasic8.rebuild.temperature-golden.v1");
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    let samples = golden["samples"].as_array().expect("samples");
    assert_eq!(samples.len(), 5);
    for expected in samples {
        let sample = expected["sample"].as_u64().unwrap();
        let output = run(&[
            "temperature-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid temperature-results JSON");
        assert_eq!(report["settings"], expected["settings"]);
        assert_eq!(
            report["stored_active_pair_uniform"],
            expected["stored_active_pair_uniform"]
        );
        assert_eq!(report["stored_active_pair"], expected["stored_active_pair"]);
        assert_eq!(
            report["matching_individual_room_count"],
            expected["matching_individual_room_count"]
        );
        assert_eq!(
            report["all_individual_match_stored"],
            expected["all_individual_match_stored"]
        );
        assert_eq!(
            report["globally_applicable"],
            expected["globally_applicable"]
        );
        let rooms = report["rooms"].as_array().expect("rooms");
        let expected_rooms = expected["rooms"].as_array().expect("golden rooms");
        assert_eq!(rooms.len(), expected_rooms.len());
        for golden_room in expected_rooms {
            let key = golden_room["room_key"].as_str().unwrap();
            let room = rooms
                .iter()
                .find(|room| room["room_key"] == key)
                .unwrap_or_else(|| panic!("sample {sample}: room {key} missing"));
            assert_eq!(room["room_code"], golden_room["room_code"]);
            assert_eq!(room["room_name"], golden_room["room_name"]);
            assert_eq!(room["heating_load_w"], golden_room["heating_load_w"]);
            assert_eq!(
                room["matches_stored_active"],
                golden_room["matches_stored_active"]
            );
            assert_eq!(room["matches_prior"], golden_room["matches_prior"]);
            let pairs = [
                (
                    "starting_prior_flow_temperature_c",
                    "starting_prior_return_temperature_c",
                    "prior",
                ),
                (
                    "computed_individual_flow_temperature_c",
                    "computed_individual_return_temperature_c",
                    "computed_individual",
                ),
                (
                    "stored_active_flow_temperature_c",
                    "stored_active_return_temperature_c",
                    "stored_active",
                ),
            ];
            for (flow_key, return_key, golden_key) in pairs {
                assert_eq!(room[flow_key], golden_room[golden_key][0]);
                assert_eq!(room[return_key], golden_room[golden_key][1]);
            }
        }
    }
}

#[test]
fn strand_results_match_all_10_committed_pressure_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-strand-golden.json")).unwrap())
            .expect("strand golden JSON");
    assert_eq!(golden["schema"], "danbasic8.rebuild.strand-golden.v1");
    let samples = golden["samples"].as_array().expect("samples");
    assert_eq!(samples.len(), 5);
    let mut record_count = 0usize;
    for expected in samples {
        let sample = expected["sample"].as_u64().unwrap();
        let output = run(&[
            "strand-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid strand-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.strand-results.v1");
        assert_eq!(report["weighting_factor"], expected["weighting_factor"]);
        assert_eq!(report["all_exact"], expected["all_exact"]);
        assert_eq!(
            report["records"],
            expected["records"].as_array().unwrap().len()
        );
        assert_eq!(report["results"], expected["records"]);
        record_count += report["results"].as_array().unwrap().len();
    }
    assert_eq!(record_count, 10);
}

#[test]
fn optimized_returns_match_60_positive_and_four_zero_gate_golden_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-optimized-returns-golden.json")).unwrap(),
    )
    .expect("optimized-returns golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.optimized-returns-golden.v1"
    );
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    let samples = golden["samples"].as_array().expect("samples");
    assert_eq!(samples.len(), 5);
    let mut positive = 0usize;
    let mut skipped = 0usize;
    for expected in samples {
        let sample = expected["sample"].as_u64().unwrap();
        let output = run(&[
            "optimized-returns".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid optimized-returns JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.optimized-returns.v1");
        assert_eq!(report["all_exact"], expected["all_exact"]);
        assert_eq!(
            report["positive_optimized_records"],
            expected["positive_optimized_records"]
        );
        assert_eq!(
            report["skipped_zero_optimized_records"],
            expected["skipped_zero_optimized_records"]
        );
        assert_eq!(
            report["skipped_zero_optimized_keys"],
            expected["skipped_zero_optimized_keys"]
        );
        assert_eq!(report["records"], expected["records"]);
        positive += expected["records"].as_array().unwrap().len();
        skipped += expected["skipped_zero_optimized_keys"]
            .as_array()
            .unwrap()
            .len();
    }
    assert_eq!(positive, 60);
    assert_eq!(skipped, 4);
}

#[test]
fn valve_results_match_all_124_full_golden_records_and_gate_skips() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-valve-results-golden.json")).unwrap())
            .expect("valve-results golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.valve-results-golden.v1"
    );
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    let sta = root.join("db8sta-v41d-sample.db3").into_os_string();
    let samples = golden["samples"].as_array().expect("samples");
    assert_eq!(samples.len(), 5);
    let mut records_total = 0usize;
    let mut skipped_total = 0usize;
    for expected in samples {
        let sample = expected["sample"].as_u64().unwrap();
        let output = run(&[
            "valve-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog.clone(),
            "--sta".into(),
            sta.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("valid valve-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.valve-results.v1");
        assert_eq!(report["base_cases"], expected["base_cases"]);
        assert_eq!(report["optimized_cases"], expected["optimized_cases"]);
        assert_eq!(
            report["skipped_optimized_records"],
            expected["skipped_optimized_records"]
        );
        assert_eq!(
            report["skipped_optimized_keys"],
            expected["skipped_optimized_keys"]
        );
        assert_eq!(report["all_exact"], expected["all_exact"]);
        assert_eq!(report["records"], expected["records"]);
        records_total += expected["records"].as_array().unwrap().len();
        skipped_total += expected["skipped_optimized_keys"].as_array().unwrap().len();
    }
    assert_eq!(records_total, 124);
    assert_eq!(skipped_total, 4);
}

#[test]
fn alt_valve_probe_exposes_only_derived_type_l_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let sta = Path::new(r"C:\Danfoss\DanBasic8\Stamm\db8sta.db3");
    if !sta.is_file() {
        return;
    }
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-alt-valve-probe-golden.json")).unwrap(),
    )
    .expect("alt-valve-probe golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.alt-valve-probe-golden.v1"
    );
    assert_eq!(golden["derived_static_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    let cases = golden["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 14);
    for case in cases {
        let prefix = case["v41d_prefix"].as_str().unwrap();
        let volume = case["volume_l_h"].as_f64().unwrap();
        let output = run(&[
            "alt-valve-probe".into(),
            "--sta".into(),
            sta.as_os_str().to_os_string(),
            "--v41d-prefix".into(),
            prefix.to_string().into(),
            "--volume-l-h".into(),
            volume.to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{prefix}/{volume}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("alt probe JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.alt-valve-probe.v1");
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["v41d_prefix"], prefix);
        assert_eq!(report["volume_l_h"], volume);
        assert_eq!(report["result"], case["expected"], "{prefix}/{volume}");
    }
    assert_eq!(
        cases
            .iter()
            .filter(|case| case["expected"]["ok"] == true)
            .count(),
        13
    );
    let output = run(&[
        "alt-valve-probe".into(),
        "--sta".into(),
        sta.as_os_str().to_os_string(),
        "--v41d-prefix".into(),
        "V41DDAN11L001000010001".into(),
        "--volume-l-h".into(),
        "61.84".into(),
    ]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("statisch abgeleitet"));
    assert!(text.contains("ctrl=1.5"));
}

#[test]
fn hk_results_recompute_collection_and_hnachrechnen_for_all_64() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let catalog = root.join("vdi-catalog-sample.db3").into_os_string();
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-hk-results-golden.json")).unwrap())
            .expect("hk-results golden JSON");
    assert_eq!(golden["schema"], "danbasic8.rebuild.hk-results-golden.v1");
    let golden_samples = golden["samples"].as_array().unwrap();
    assert_eq!(golden_samples.len(), 5);
    let mut records = 0usize;
    let mut optimized = 0usize;
    for sample in 1..=5 {
        let expected = &golden_samples[sample - 1];
        let output = run(&[
            "hk-results".into(),
            root.join(format!("sample{sample}/ddb8.db3"))
                .into_os_string(),
            "--catalog".into(),
            catalog.clone(),
            "--json".into(),
            "--require-exact".into(),
        ]);
        assert!(output.status.success(), "sample {sample}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("hk-results JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.hk-results.v1");
        assert_eq!(report["radiators"], expected["radiators"]);
        assert_eq!(report["optimized_cases"], expected["optimized_cases"]);
        assert_eq!(
            report["skipped_optimized_comparisons"],
            expected["skipped_optimized_comparisons"]
        );
        assert_eq!(report["all_exact_scope"], expected["all_exact_scope"]);
        assert_eq!(report["records"], expected["records"]);
        assert_eq!(report["all_exact"], true);
        assert_eq!(report["mismatches"], serde_json::json!([]));
        let sample_records = report["records"].as_array().unwrap();
        assert_eq!(
            sample_records.len(),
            report["radiators"].as_u64().unwrap() as usize
        );
        records += sample_records.len();
        optimized += report["optimized_cases"].as_u64().unwrap() as usize;
        for record in sample_records {
            assert_eq!(record["heating_count"], 1);
            assert_eq!(record["second_count"], 1);
            assert_eq!(record["first_valid_heating"], 0);
            assert_eq!(record["scalar_second_exponent_last"], 0.0);
            assert_eq!(record["base_exact"], true);
            assert_eq!(record["collection_exact"], true);
            assert_eq!(record["record_exact"], true);
            assert_eq!(record["base_output_w"], record["stored_output_w"]);
            if record["optimization_enabled"] == true {
                assert_eq!(record["optimized_comparison_skipped"], false);
                assert_eq!(record["optimized_return_exact"], true);
                assert_eq!(record["optimized_mass_exact"], true);
                assert_eq!(record["lmtd_exact"], true);
                assert!(record["optimized_return_c"].is_number());
                assert!(record["mean_temperature_difference_k"].is_number());
                assert_eq!(
                    record["optimized_return_c"],
                    record["stored_optimized_return_c"]
                );
                assert_eq!(
                    record["optimized_mass_flow_kg_h"],
                    record["stored_optimized_mass_flow_kg_h"]
                );
            } else {
                assert_eq!(record["optimized_comparison_skipped"], true);
                assert_eq!(record["stored_optimized_fields_zero"], true);
                assert_eq!(record["optimized_return_exact"], serde_json::Value::Null);
                assert_eq!(record["optimized_mass_exact"], serde_json::Value::Null);
                assert_eq!(record["lmtd_exact"], serde_json::Value::Null);
                assert_eq!(record["optimized_return_c"], serde_json::Value::Null);
                assert_eq!(record["optimized_mass_flow_kg_h"], serde_json::Value::Null);
                assert_eq!(
                    record["mean_temperature_difference_k"],
                    serde_json::Value::Null
                );
                assert_eq!(record["stored_optimized_return_c"], 0.0);
                assert_eq!(record["stored_optimized_mass_flow_kg_h"], 0.0);
            }
            assert_eq!(record["limit_ok"], false);
            assert_eq!(record["limit_out_percent"], 0.0);
            assert_eq!(record["linear_difference"], 0.0);
            assert_eq!(record["second_reference_output_w"], 0.0);
            assert_eq!(record["second_base_output_w"], 0.0);
            assert_eq!(record["second_optimized_return_c"], 2.0);
            assert_eq!(record["second_lmtd_k"], 1.0);
            assert_eq!(record["second_optimized_mass_flow_kg_h"], 0.0);
        }
        let second = report["records"][1].clone();
        assert_eq!(second["first_valid_second"], 0);
    }
    assert_eq!(records, 64);
    assert_eq!(optimized, 60);
    let output = run(&[
        "hk-results".into(),
        root.join("sample1/ddb8.db3").into_os_string(),
        "--catalog".into(),
        catalog,
    ]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("H1024-Kollektion/hkNachrechnen (14 HKD, 13 aktiv): exakt"));
}

#[test]
fn backcalc_probe_exposes_derived_scan_vectors_boundaries_and_mode_e() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-backcalc-probe-golden.json")).unwrap(),
    )
    .expect("backcalc golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.backcalc-probe-golden.v1"
    );
    assert_eq!(golden["derived_static_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    let golden_cases = golden["cases"].as_array().unwrap();
    assert_eq!(golden_cases.len(), 10);
    check_backcalc_vectors(golden_cases);
    assert_eq!(
        golden_cases
            .iter()
            .filter(|case| !case["expected"]["result"].is_null())
            .count(),
        9
    );
    let cases = [
        (
            "56",
            "20",
            "3083",
            "1.327",
            "M",
            None,
            255usize,
            47.40000000000036,
            47.50000000000036,
            1678.0,
            167.6,
            167.4,
        ),
        (
            "70",
            "24",
            "2155",
            "1.344",
            "M",
            None,
            315usize,
            57.400000000000446,
            57.50000000000045,
            1570.0,
            107.0,
            106.7,
        ),
        (
            "56",
            "20",
            "3083",
            "1.327",
            "E",
            Some("0"),
            1usize,
            22.0,
            22.1,
            454.0,
            0.0,
            167.4,
        ),
    ];
    for (
        old_flow,
        room,
        reference,
        exponent,
        mode,
        threshold,
        iterations,
        tested,
        next,
        output,
        mass,
        design_mass,
    ) in cases
    {
        let mut arguments: Vec<std::ffi::OsString> = vec![
            "backcalc-probe".into(),
            "--old-flow-c".into(),
            old_flow.into(),
            "--room-c".into(),
            room.into(),
            "--reference-output-w".into(),
            reference.into(),
            "--exponent".into(),
            exponent.into(),
            "--mode".into(),
            mode.into(),
            "--json".into(),
        ];
        if let Some(threshold) = threshold {
            arguments.extend(["--design-mass-kg-h".into(), threshold.into()]);
        }
        let output_result = run(&arguments);
        assert!(
            output_result.status.success(),
            "{old_flow}/{mode}: {output_result:?}"
        );
        let report: serde_json::Value =
            serde_json::from_slice(&output_result.stdout).expect("backcalc JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.backcalc-probe.v1");
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["threshold_overridden"], threshold.is_some());
        if threshold.is_none() {
            assert_eq!(report["design_90_70"]["mass_flow_kg_h"], design_mass);
        }
        let result = &report["result"];
        assert_eq!(result["iterations"], iterations as u64);
        assert_eq!(result["evaluated_return_temperature_c"], tested);
        assert_eq!(result["return_temperature_next_c"], next);
        assert_eq!(result["output_w"], output);
        assert_eq!(result["mass_flow_kg_h"], mass);
        assert_eq!(result["stopped_on_mass_threshold"], true);
    }
    let boundary = run(&[
        "backcalc-probe".into(),
        "--old-flow-c".into(),
        "24".into(),
        "--room-c".into(),
        "20".into(),
        "--json".into(),
    ]);
    assert!(boundary.status.success());
    let report: serde_json::Value = serde_json::from_slice(&boundary.stdout).unwrap();
    assert_eq!(report["result"]["iterations"], 1);
    assert_eq!(report["result"]["stopped_on_mass_threshold"], false);
    assert_eq!(report["result"]["evaluated_return_temperature_c"], 22.0);
    assert_eq!(report["result"]["return_temperature_next_c"], 22.1);
    let outside = run(&[
        "backcalc-probe".into(),
        "--old-flow-c".into(),
        "23.999999".into(),
        "--room-c".into(),
        "20".into(),
        "--json".into(),
    ]);
    assert!(outside.status.success());
    let report: serde_json::Value = serde_json::from_slice(&outside.stdout).unwrap();
    assert_eq!(report["result"], serde_json::Value::Null);
    for bad in [
        vec!["--old-flow-c", "NaN"],
        vec!["--room-c", "NaN"],
        vec!["--old-flow-c", "inf"],
        vec!["--design-mass-kg-h", "NaN"],
    ] {
        let mut arguments: Vec<std::ffi::OsString> = vec!["backcalc-probe".into()];
        arguments.extend(bad.iter().map(|value| (*value).into()));
        arguments.push("--json".into());
        let rejected = run(&arguments);
        assert!(!rejected.status.success(), "{bad:?}");
        let stderr = String::from_utf8_lossy(&rejected.stderr);
        assert!(stderr.contains("endlich"), "{bad:?}: {stderr}");
    }
    let invalid_mode = run(&[
        "backcalc-probe".into(),
        "--mode".into(),
        "X".into(),
        "--json".into(),
    ]);
    assert!(!invalid_mode.status.success());
    let invalid_mode = String::from_utf8_lossy(&invalid_mode.stderr);
    assert!(invalid_mode.contains("M, S, A, E"), "{invalid_mode}");
    let negative_space = run(&[
        "backcalc-probe".into(),
        "--old-flow-c".into(),
        "24".into(),
        "--room-c".into(),
        "-5".into(),
        "--json".into(),
    ]);
    assert!(
        negative_space.status.success(),
        "negative option value: {negative_space:?}"
    );
    let negative_equals = run(&[
        "backcalc-probe".into(),
        "--old-flow-c=24".into(),
        "--room-c=-5".into(),
        "--json".into(),
    ]);
    assert!(negative_equals.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&negative_space.stdout).unwrap(),
        serde_json::from_slice::<serde_json::Value>(&negative_equals.stdout).unwrap()
    );
    let text = run(&[
        "backcalc-probe".into(),
        "--old-flow-c".into(),
        "56".into(),
        "--room-c".into(),
        "20".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("statisch abgeleitet"));
    assert!(text.contains("255 Iterationen"));
}

fn check_backcalc_vectors(golden_cases: &Vec<serde_json::Value>) {
    for case in golden_cases {
        let mut arguments: Vec<std::ffi::OsString> = vec![
            "backcalc-probe".into(),
            "--old-flow-c".into(),
            case["old_flow_c"].as_f64().unwrap().to_string().into(),
            "--room-c".into(),
            case["room_c"].as_f64().unwrap().to_string().into(),
            "--reference-output-w".into(),
            case["reference_output_w"]
                .as_f64()
                .unwrap()
                .to_string()
                .into(),
            "--exponent".into(),
            case["exponent"].as_f64().unwrap().to_string().into(),
            "--mode".into(),
            case["mode"].as_str().unwrap().into(),
            "--json".into(),
        ];
        if let Some(threshold) = case["design_mass_kg_h_override"].as_f64() {
            arguments.extend(["--design-mass-kg-h".into(), threshold.to_string().into()]);
        }
        let output_result = run(&arguments);
        assert!(output_result.status.success(), "{case}: {output_result:?}");
        let report: serde_json::Value = serde_json::from_slice(&output_result.stdout).unwrap();
        assert_eq!(report["design_90_70"], case["expected"]["design_90_70"]);
        assert_eq!(report["threshold_kg_h"], case["expected"]["threshold_kg_h"]);
        assert_eq!(report["result"], case["expected"]["result"]);
        assert_eq!(
            report["threshold_overridden"],
            case["design_mass_kg_h_override"].is_number()
        );
        assert_eq!(report["state_after"], case["expected"]["state_after"]);
        if case["design_mass_kg_h_override"].is_number() || case["expected"]["result"].is_null() {
            assert!(report["state_after"].is_null());
        } else {
            let state = &report["state_after"];
            assert_eq!(
                state["saved_old_flow_temperature_c"].as_f64(),
                case["old_flow_c"].as_f64()
            );
            assert_eq!(state["flow_temperature_c_after"], 90.0);
            assert_eq!(state["return_temperature_c_after"], 70.0);
            assert_eq!(
                state["design_output_w"],
                case["expected"]["design_90_70"]["output_w"]
            );
            assert_eq!(
                state["design_mass_flow_threshold_kg_h"],
                case["expected"]["design_90_70"]["mass_flow_kg_h"]
            );
            for key in [
                "output_w",
                "evaluated_return_temperature_c",
                "return_temperature_next_c",
                "mass_flow_kg_h",
                "iterations",
                "stopped_on_mass_threshold",
            ] {
                assert_eq!(state[key], case["expected"]["result"][key], "{key}");
            }
        }
    }
}

#[test]
fn einrohr_probe_exposes_derived_qt_formula_vectors_and_rejects_bad_arity() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-einrohr-probe-golden.json")).unwrap())
            .expect("einrohr golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.einrohr-probe-golden.v1"
    );
    assert_eq!(golden["derived_static_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    assert_eq!(golden["project_data"], false);
    let golden_cases = golden["cases"].as_array().unwrap();
    assert_eq!(golden_cases.len(), 18);
    for case in golden_cases {
        let formula = case["formula"].as_str().unwrap();
        let values_list: Vec<String> = case["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap().to_string())
            .collect();
        let output = run(&[
            "einrohr-probe".into(),
            "--formula".into(),
            formula.into(),
            "--values".into(),
            values_list.join(",").into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["schema"], "danbasic8.rebuild.einrohr-probe.v1");
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["project_data"], false);
        assert_eq!(report["formula"], formula);
        assert_eq!(report["values"], case["values"]);
        assert_eq!(report["result"], case["expected_result"], "{case}");
    }
    let cases: [(&str, &str, f64); 10] = [
        ("pump-head", "2,300,1.2,0.75,20,20", 1.62330141591),
        ("pump-head", "1,600,1.8,0.6,15,25", 1.47182348081),
        ("pump-head", "3,0,1.2,0.75,20,30", 0.45),
        ("pump-head", "2,300,0,0.75,20,30", 0.45),
        ("pump-head", "0,300,1.2,0.75,20,20", 0.35),
        (
            "pump-head",
            "1,551.7241379310345,1.5,0.75,20,25",
            1.77810611694,
        ),
        ("spread", "10", 1.0),
        ("spread", "20.0001", 0.45),
        ("pressure-loss", "600,0,985.29,1,1.5,0,0", 157.6464),
        ("pressure-loss", "1,0.6,980,2,1,10,0", 17.64),
    ];
    for (formula, values, expected) in cases {
        let output = run(&[
            "einrohr-probe".into(),
            "--formula".into(),
            formula.into(),
            "--values".into(),
            values.into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{formula}/{values}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("einrohr JSON");
        assert_eq!(report["schema"], "danbasic8.rebuild.einrohr-probe.v1");
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["project_data"], false);
        assert_eq!(report["formula"], formula);
        let actual = report["result"].as_f64().unwrap();
        assert!(
            (actual - expected).abs() < 1.0e-11,
            "{formula}/{values}: {actual} vs {expected}"
        );
    }
    let bad = run(&[
        "einrohr-probe".into(),
        "--formula".into(),
        "pump-head".into(),
        "--values".into(),
        "1,2".into(),
    ]);
    assert!(!bad.status.success());
    let nan = run(&[
        "einrohr-probe".into(),
        "--formula".into(),
        "spread".into(),
        "--values".into(),
        "NaN".into(),
    ]);
    assert!(!nan.status.success());
    let bad_mode = run(&[
        "einrohr-probe".into(),
        "--formula".into(),
        "pressure-loss".into(),
        "--values".into(),
        "600,0,985.29,3.5,1.5,0,0".into(),
    ]);
    assert!(!bad_mode.status.success());
    let text = run(&[
        "einrohr-probe".into(),
        "--values".into(),
        "2,300,1.2,0.75,20,20".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("statisch abgeleitet"));
    assert!(text.contains("1.62330141591"));
}

#[test]
fn mcp_adapter_exposes_only_readonly_tools_and_relays_cli_results() {
    let project = sample1();
    let requests = [
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "cli-contract-test", "version": "1"}
            }
        }),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "project_summary", "arguments": {"project": project}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "einrohr_probe", "arguments": {"formula": "spread", "values": [10]}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {"name": "backcalc_probe", "arguments": {"mode": "X"}}
        }),
        serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": "does/not/exist"}),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": "set_room", "arguments": {}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 8, "method": "tools/call",
            "params": {"name": "project_rooms", "arguments": {"project": project, "format": "json"}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": {"name": "vdi_part06_probe", "arguments": {"formula": "heating", "values": [75, 69, 20, 0.538]}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 10, "method": "tools/call",
            "params": {"name": "vdi_part06_probe", "arguments": {"formula": "heating", "values": [1, 2, 3]}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 11, "method": "tools/call",
            "params": {"name": "qt_setting_probe", "arguments": {"tr_c": 39.25, "bereich_index": 0, "regler_percent": 25, "dn": 15}}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 12, "method": "tools/call",
            "params": {"name": "flow_controller_probe", "arguments": {
                "q_m3h": 0.6, "q_hi": 0.68, "x_hi": 40, "a_hi": 2.5, "y_hi": 200,
                "q_lo": 0.51, "x_lo": 30, "y_lo": 200
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 13, "method": "tools/call",
            "params": {"name": "flow_controller_probe", "arguments": {
                "branch": "s", "q_m3h": 20.0, "q_hi": 23.8, "x_hi": 4, "a_hi": 0, "y_hi": 200,
                "q_lo": 19.7, "x_lo": 3, "y_lo": 200, "kvs": 60, "rho": 985.29
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 14, "method": "tools/call",
            "params": {"name": "flow_controller_evaluate_probe", "arguments": {
                "family": "V44DDAN13N001000025001", "q_m3h": 0.6, "kvs": 0, "rho": 985.29
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 15, "method": "tools/call",
            "params": {"name": "flow_controller_evaluate_probe", "arguments": {
                "v31d_key": "V31DDAN23H023000065001", "q_m3h": 20, "rho": 985.29
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 16, "method": "tools/call",
            "params": {"name": "holevent_tag_probe", "arguments": {
                "tag_hex": "000144414e31314130303130303030313530303130303130303030303030303130303030303130303130303130303100"
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 17, "method": "tools/call",
            "params": {"name": "holevent_tag_probe", "arguments": {
                "tag_hex": "000144414e31314130303130303030313530303130303130303030303030303130303030303130303130303130303100",
                "sta": "C:\\Danfoss\\DanBasic8\\Stamm\\db8sta.db3"
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 18, "method": "tools/call",
            "params": {"name": "flow_controller_evaluate_probe", "arguments": {
                "tag_hex": "000144414e32334830323330303030363530303130303130303030303030303130303030303130303130303130303100",
                "q_m3h": 20, "rho": 985.29
            }}
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 19, "method": "tools/call",
            "params": {"name": "flow_controller_evaluate_probe", "arguments": {
                "tag_hex": "000144414e32334830323330303030363530303130303130303030303030303130303030303130303130303130303100",
                "q_m3h": 20, "rho": 985.29, "kvs": null
            }}
        }),
    ];
    let mut child = Command::new(binary())
        .arg("mcp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn MCP adapter");
    {
        let mut stdin = child.stdin.take().expect("MCP stdin");
        for request in &requests {
            writeln!(stdin, "{request}").expect("write MCP request");
        }
    }
    let output = child.wait_with_output().expect("wait for MCP adapter");
    assert!(
        output.status.success(),
        "MCP adapter failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "adapter wrote stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .expect("MCP stdout UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("MCP response JSON"))
        .collect();
    assert_eq!(responses.len(), 19, "notification must not get a response");
    let by_id = |id: u64| {
        responses
            .iter()
            .find(|response| response["id"] == id)
            .unwrap_or_else(|| panic!("missing response id {id}"))
    };
    let initialize = by_id(1);
    assert_eq!(initialize["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        initialize["result"]["serverInfo"]["name"],
        "danbasic8-mcp-adapter"
    );
    assert_eq!(
        initialize["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    let list = by_id(2);
    let tools = list["result"]["tools"].as_array().expect("tools array");
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    for expected in [
        "project_summary",
        "project_rooms",
        "project_audit",
        "heating_outputs",
        "optimized_returns",
        "valve_results",
        "strand_results",
        "temperature_results",
        "hk_results",
        "catalog_inspect",
        "alt_valve_probe",
        "backcalc_probe",
        "einrohr_probe",
        "vdi_part06_probe",
        "qt_setting_probe",
        "flow_controller_probe",
        "flow_controller_evaluate_probe",
        "holevent_tag_probe",
    ] {
        assert!(names.contains(&expected), "missing MCP tool {expected}");
    }
    assert_eq!(names.len(), 18);
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{tool}");
        assert!(tool["inputSchema"]["type"] == "object", "{tool}");
    }
    for forbidden in ["set_room", "set_outdoor", "set_meta", "export", "gui"] {
        assert!(
            !names.contains(&forbidden),
            "write/GUI tool exposed: {forbidden}"
        );
    }

    let summary_call = by_id(3);
    assert_eq!(summary_call["result"]["isError"], false);
    let summary_text = summary_call["result"]["content"][0]["text"]
        .as_str()
        .expect("summary text");
    let summary: serde_json::Value = serde_json::from_str(summary_text).expect("summary JSON");
    assert_eq!(summary["calculation_status"]["standard_model_exact"], true);
    assert!(summary["invariant_status"]["all_exact"].is_boolean());
    assert!(summary["rooms"].is_array());

    let probe_call = by_id(4);
    assert_eq!(probe_call["result"]["isError"], false);
    let probe_text = probe_call["result"]["content"][0]["text"].as_str().unwrap();
    let probe: serde_json::Value = serde_json::from_str(probe_text).expect("probe JSON");
    assert_eq!(probe["schema"], "danbasic8.rebuild.einrohr-probe.v1");
    assert_eq!(probe["stored_oracle"], false);
    assert_eq!(probe["result"], 1.0);

    // A CLI validation failure is a tool execution error, not a crash.
    let bad_mode = by_id(5);
    assert_eq!(bad_mode["result"]["isError"], true);
    assert!(
        bad_mode["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("M, S, A, E")
    );
    assert_eq!(by_id(6)["error"]["code"], -32601);
    assert_eq!(by_id(7)["error"]["code"], -32602);
    let rooms_call = by_id(8);
    assert_eq!(rooms_call["result"]["isError"], false);
    let rooms: serde_json::Value =
        serde_json::from_str(rooms_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("rooms JSON");
    assert!(rooms.is_array());
    assert!(!rooms.as_array().unwrap().is_empty());
    let vdi_call = by_id(9);
    assert_eq!(vdi_call["result"]["isError"], false);
    let vdi: serde_json::Value =
        serde_json::from_str(vdi_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("VDI probe JSON");
    assert_eq!(vdi["schema"], "danbasic8.rebuild.vdi-part06-probe.v1");
    assert_eq!(vdi["reference_only"], true);
    assert_eq!(vdi["proprietary_danbasic_script"], false);
    assert_eq!(vdi["result"].as_array().unwrap().len(), 5);
    let vdi_bad = by_id(10);
    assert_eq!(vdi_bad["result"]["isError"], true);
    assert!(
        vdi_bad["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("expects exactly 4 values")
    );
    let qt_call = by_id(11);
    assert_eq!(qt_call["result"]["isError"], false);
    let qt: serde_json::Value =
        serde_json::from_str(qt_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("QT probe JSON");
    assert_eq!(qt["schema"], "danbasic8.rebuild.qt-setting-probe.v1");
    assert_eq!(qt["stored_oracle"], false);
    assert_eq!(qt["result"], 0.7);
    let flow_call = by_id(12);
    assert_eq!(flow_call["result"]["isError"], false);
    let flow: serde_json::Value =
        serde_json::from_str(flow_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("flow-controller probe JSON");
    assert_eq!(flow["schema"], "danbasic8.rebuild.flow-controller-probe.v1");
    assert_eq!(flow["stored_oracle"], false);
    assert_eq!(flow["result"]["formatted_setting"], "37.50");
    assert_eq!(flow["result"]["step"], 1.0);
    let flow_s_call = by_id(13);
    assert_eq!(flow_s_call["result"]["isError"], false);
    let flow_s: serde_json::Value = serde_json::from_str(
        flow_s_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .expect("Branch-S probe JSON");
    assert_eq!(flow_s["branch"], "s");
    assert_eq!(flow_s["result"]["numeric_text"], "4.00");
    assert_eq!(flow_s["result"]["step"], 0.0);
    let flow_s_p6 = flow_s["result"]["p6"].as_f64().unwrap();
    let flow_s_expected = 200.00010947666667_f64;
    assert!(
        (flow_s_p6 - flow_s_expected).abs() <= 4.0 * f64::EPSILON * flow_s_expected,
        "{flow_s_p6} vs {flow_s_expected}"
    );
    let eval_call = by_id(14);
    assert_eq!(eval_call["result"]["isError"], false);
    let eval: serde_json::Value =
        serde_json::from_str(eval_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("composed evaluate JSON");
    assert_eq!(
        eval["schema"],
        "danbasic8.rebuild.flow-controller-evaluate-probe.v1"
    );
    assert_eq!(eval["evaluation"]["kind"], "branch_a");
    assert_eq!(eval["evaluation"]["cur"], 6);
    assert_eq!(eval["evaluation"]["next"], 7);
    assert_eq!(eval["evaluation"]["result"]["formatted_setting"], "37.50");
    let v31d_call = by_id(15);
    assert_eq!(v31d_call["result"]["isError"], false);
    let v31d: serde_json::Value =
        serde_json::from_str(v31d_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("V31D evaluate JSON");
    assert_eq!(v31d["selector"], "v31d_key");
    assert_eq!(v31d["family"], "V44DDAN23H023000065001");
    assert_eq!(v31d["inputs"]["kvs"], 60.0);
    assert_eq!(v31d["evaluation"]["kind"], "branch_s");
    assert_eq!(v31d["evaluation"]["cur"], 1);
    assert_eq!(v31d["evaluation"]["next"], 2);
    let tag_call = by_id(16);
    assert_eq!(tag_call["result"]["isError"], false);
    let tag_report: serde_json::Value =
        serde_json::from_str(tag_call["result"]["content"][0]["text"].as_str().unwrap())
            .expect("holevent tag JSON");
    assert_eq!(
        tag_report["schema"],
        "danbasic8.rebuild.holevent-tag-probe.v1"
    );
    assert_eq!(tag_report["keys"]["v31d_key"], "V31DDAN11A001000015001");
    assert_eq!(
        tag_report["keys"]["v31x_key"],
        "V31XDAN11A001000010000000010000010010010015001"
    );
    assert_eq!(tag_report["selection"]["available"], false);
    let selected_call = by_id(17);
    assert_eq!(selected_call["result"]["isError"], false);
    let selected: serde_json::Value = serde_json::from_str(
        selected_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .expect("holevent selection JSON");
    assert_eq!(selected["selection"]["available"], true);
    assert_eq!(selected["selection"]["outcome"], "selected");
    assert_eq!(selected["selection"]["v31d_key"], "V31DDAN11A001000015001");
    assert_eq!(
        selected["selection"]["v44d_family"],
        "V44DDAN11A001000015001"
    );
    assert_eq!(selected["selection"]["kvs"], 0.9);
    let tag_flow_call = by_id(18);
    assert_eq!(tag_flow_call["result"]["isError"], false);
    let tag_flow: serde_json::Value = serde_json::from_str(
        tag_flow_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .expect("tag flow JSON");
    assert_eq!(tag_flow["selector"], "tag_hex");
    assert_eq!(tag_flow["v31d_key"], "V31DDAN23H023000065001");
    assert_eq!(tag_flow["family"], "V44DDAN23H023000065001");
    assert_eq!(tag_flow["inputs"]["kvs"], 60.0);
    assert_eq!(tag_flow["evaluation"]["kind"], "branch_s");
    assert_eq!(tag_flow["evaluation"]["cur"], 1);
    assert_eq!(tag_flow["evaluation"]["next"], 2);
    assert_eq!(tag_flow["evaluation"]["result"]["numeric_text"], "4.00");
    // kvs:null is treated as absent for the tag_hex selector.
    let null_kvs_call = by_id(19);
    assert_eq!(null_kvs_call["result"]["isError"], false);
    let null_kvs: serde_json::Value = serde_json::from_str(
        null_kvs_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .expect("tag flow with null kvs");
    assert_eq!(null_kvs["selector"], "tag_hex");
    assert_eq!(null_kvs["evaluation"]["kind"], "branch_s");
}

#[test]
fn mcp_adapter_handles_batches_envelopes_versions_and_option_injection() {
    let project = sample1();
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("vdi-catalog-sample.db3");
    let initialize = |id: u64, version: &str| {
        serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "initialize",
            "params": {
                "protocolVersion": version,
                "capabilities": {},
                "clientInfo": {"name": "hardening-test", "version": "1"}
            }
        })
    };
    let mut lines = vec![
        initialize(1, "2025-03-26").to_string(),
        initialize(2, "1999-01-01").to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "initialize"}).to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}).to_string(),
        serde_json::json!({"id": 5, "method": "ping"}).to_string(),
        serde_json::json!({"jsonrpc": "1.0", "id": 6, "method": "ping"}).to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": null, "method": "ping"}).to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": true, "method": "ping"}).to_string(),
        serde_json::json!({"jsonrpc": "2.0"}).to_string(),
        "[]".to_string(),
        "42".to_string(),
        serde_json::json!([
            {"jsonrpc": "2.0", "id": 12, "method": "ping"},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 13, "method": "ping"}
        ])
        .to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": 14, "method": "ping"}).to_string(),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 15, "method": "tools/call",
            "params": {"name": "project_summary", "arguments": {"project": "--help"}}
        })
        .to_string(),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 16, "method": "tools/call",
            "params": {"name": "heating_outputs", "arguments": {
                "project": project, "catalog": catalog, "deduction_percent": -5
            }}
        })
        .to_string(),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 17, "method": "tools/call",
            "params": {"name": "alt_valve_probe", "arguments": {"volume_l_h": -61.84}}
        })
        .to_string(),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 18, "method": "tools/call",
            "params": {"name": "project_rooms", "arguments": {"project": project, "format": "xml"}}
        })
        .to_string(),
        "{not json".to_string(),
        serde_json::json!({"jsonrpc": "2.0", "id": 19, "method": "ping"}).to_string(),
    ];
    // `initialize` with missing params is the third request; every other line
    // is one JSON-RPC message or batch.
    assert_eq!(lines.len(), 19);
    let mut payload = format!("{}\n", lines.join("\n")).into_bytes();
    // Invalid UTF-8 must produce a parse error without terminating the adapter.
    payload.extend_from_slice(b"{\xff}\n");
    payload.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":20,\"method\":\"ping\"}\n");
    lines.clear();
    let mut child = Command::new(binary())
        .arg("mcp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn MCP adapter");
    child
        .stdin
        .take()
        .expect("MCP stdin")
        .write_all(&payload)
        .expect("write MCP payload");
    let output = child.wait_with_output().expect("wait for MCP adapter");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let responses: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("response JSON"))
        .collect();
    assert_eq!(responses.len(), 21);
    let by_id = |id: u64| -> &serde_json::Value {
        responses
            .iter()
            .find(|response| response.get("id") == Some(&serde_json::json!(id)))
            .unwrap_or_else(|| panic!("missing response id {id}"))
    };
    assert_eq!(by_id(1)["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(by_id(2)["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(by_id(3)["error"]["code"], -32602);
    assert_eq!(by_id(4)["result"], serde_json::json!({}));
    assert_eq!(by_id(5)["error"]["code"], -32600);
    assert_eq!(by_id(6)["error"]["code"], -32600);
    let batches: Vec<&serde_json::Value> = responses
        .iter()
        .filter(|response| response.is_array())
        .collect();
    assert_eq!(batches.len(), 1, "one batch response expected");
    let batch = batches[0].as_array().unwrap();
    assert_eq!(batch.len(), 2, "notification inside batch must not respond");
    assert_eq!(batch[0]["id"], 12);
    assert_eq!(batch[0]["result"], serde_json::json!({}));
    assert_eq!(batch[1]["id"], 13);
    assert_eq!(by_id(14)["result"], serde_json::json!({}));
    assert_eq!(by_id(19)["result"], serde_json::json!({}));
    assert_eq!(by_id(20)["result"], serde_json::json!({}));
    // Null-id error responses: id null, id true, missing method, empty batch,
    // scalar message, plus JSON and invalid-UTF-8 parse errors.
    let null_errors = responses
        .iter()
        .filter(|response| {
            response.get("error").is_some() && response.get("id") == Some(&serde_json::Value::Null)
        })
        .count();
    assert_eq!(null_errors, 7);
    let parse_errors: Vec<&serde_json::Value> = responses
        .iter()
        .filter(|response| response.pointer("/error/code") == Some(&serde_json::json!(-32700)))
        .collect();
    assert_eq!(parse_errors.len(), 2);

    let injected = by_id(15);
    assert_eq!(injected["result"]["isError"], true);
    let injected_text = injected["result"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!injected_text.contains("Usage: danbasic8"));
    assert!(!injected_text.contains("standard_model_exact"));

    let negative_heating = by_id(16);
    assert_eq!(
        negative_heating["result"]["isError"], false,
        "{negative_heating}"
    );
    let heating_json: serde_json::Value = serde_json::from_str(
        negative_heating["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(heating_json["deduction_percent"], -5.0);

    let negative_alt = by_id(17);
    assert_eq!(negative_alt["result"]["isError"], false, "{negative_alt}");
    let alt_json: serde_json::Value = serde_json::from_str(
        negative_alt["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(alt_json["volume_l_h"], -61.84);

    let bad_format = by_id(18);
    assert_eq!(bad_format["result"]["isError"], true);
    assert!(
        bad_format["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("json, csv or tsv")
    );
}

#[test]
fn mcp_adapter_enforces_tool_timeout_and_keeps_session_alive() {
    let project = sample1();
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("vdi-catalog-sample.db3");
    let sta = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("db8sta-v41d-sample.db3");
    let requests = [
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "timeout-test", "version": "1"}
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "valve_results", "arguments": {
                "project": project, "catalog": catalog, "sta": sta
            }}
        }),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
    ];
    let mut child = Command::new(binary())
        .arg("mcp")
        .env("DANBASIC_MCP_TOOL_TIMEOUT_MS", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn MCP adapter");
    {
        let mut stdin = child.stdin.take().expect("MCP stdin");
        for request in &requests {
            writeln!(stdin, "{request}").expect("write MCP request");
        }
    }
    let output = child.wait_with_output().expect("wait for MCP adapter");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let responses: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 3);
    let by_id = |id: u64| {
        responses
            .iter()
            .find(|response| response["id"] == id)
            .unwrap()
    };
    let init = by_id(1);
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    let timed_out = by_id(2);
    assert_eq!(timed_out["result"]["isError"], true, "{timed_out}");
    let text = timed_out["result"]["content"][0]["text"]
        .as_str()
        .expect("timeout text");
    assert!(text.contains("exceeded tool timeout (1 ms)"), "{text}");
    assert_eq!(by_id(3)["result"], serde_json::json!({}));
}

#[test]
fn vdi_part06_probe_exposes_standard_reference_vectors_and_validation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-vdi-part06-probe-golden.json")).unwrap(),
    )
    .expect("VDI Part 6 golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.vdi-part06-probe-golden.v1"
    );
    assert_eq!(golden["reference_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    assert_eq!(golden["proprietary_danbasic_script"], false);
    let cases = golden["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 3);
    for case in cases {
        let formula = case["formula"].as_str().unwrap();
        let values: Vec<String> = case["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap().to_string())
            .collect();
        let output = run(&[
            "vdi-part06-probe".into(),
            "--formula".into(),
            formula.into(),
            "--values".into(),
            values.join(",").into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["schema"], "danbasic8.rebuild.vdi-part06-probe.v1");
        assert_eq!(report["reference_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["proprietary_danbasic_script"], false);
        assert_eq!(report["formula"], formula);
        assert_eq!(report["values"], case["values"]);
        assert_eq!(report["result"], case["expected_result"], "{case}");
    }
    let bad_arity = run(&[
        "vdi-part06-probe".into(),
        "--formula".into(),
        "heating".into(),
        "--values".into(),
        "1,2,3".into(),
    ]);
    assert!(!bad_arity.status.success());
    let nan = run(&[
        "vdi-part06-probe".into(),
        "--formula".into(),
        "air".into(),
        "--values".into(),
        "NaN,70".into(),
    ]);
    assert!(!nan.status.success());
    for (formula, values) in [
        ("heating", "75,75,20,0.538"),
        ("cooling", "16,16,27,70,1.090"),
        ("heating", "75,69,20,0"),
    ] {
        let output = run(&[
            "vdi-part06-probe".into(),
            "--formula".into(),
            formula.into(),
            "--values".into(),
            values.into(),
            "--json".into(),
        ]);
        assert!(!output.status.success(), "{formula}/{values}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("nicht-endliche Ergebnisse"), "{stderr}");
    }
    let bad_formula = run(&[
        "vdi-part06-probe".into(),
        "--formula".into(),
        "unknown".into(),
        "--values".into(),
        "1".into(),
    ]);
    assert!(!bad_formula.status.success());
    let text = run(&[
        "vdi-part06-probe".into(),
        "--formula".into(),
        "heating".into(),
        "--values".into(),
        "75,69,20,0.538".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("Referenzbeispiel"));
    assert!(text.contains("Stufe 5"));
}

#[test]
fn qt_setting_probe_matches_derived_table_vectors_and_guards_domain() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("db8-qt-setting-golden.json")).unwrap())
            .expect("QT setting golden JSON");
    assert_eq!(golden["schema"], "danbasic8.rebuild.qt-setting-golden.v1");
    assert_eq!(golden["derived_static_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    let cases = golden["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 30);
    let mut valid = 0;
    for case in cases {
        let raw_expected = case["report_expected_raw"]
            .as_f64()
            .expect("finite report_expected_raw");
        let cols: Vec<i64> = case["expected_class_row_cols"]
            .as_array()
            .expect("expected_class_row_cols array")
            .iter()
            .map(|value| value.as_i64().expect("integer meta"))
            .collect();
        assert_eq!(cols.len(), 4);
        let guarded = cols[1] < 0 || cols[2] < 0 || cols[3] < 0;
        assert_eq!(guarded, case["expected_result"].is_null());
        if !guarded {
            assert_eq!(
                raw_expected.to_bits(),
                case["expected_result"]
                    .as_f64()
                    .expect("finite expected_result")
                    .to_bits()
            );
        }
        let output = run(&[
            "qt-setting-probe".into(),
            "--tr-c".into(),
            case["tr_c"].as_f64().unwrap().to_string().into(),
            "--bereich-index".into(),
            case["bereich_index"].as_u64().unwrap().to_string().into(),
            "--regler-percent".into(),
            case["regler_percent"].as_f64().unwrap().to_string().into(),
            "--dn".into(),
            case["dn"].as_f64().unwrap().to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["schema"], "danbasic8.rebuild.qt-setting-probe.v1");
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["project_data"], false);
        assert_eq!(report["inputs"]["tr_c"], case["tr_c"]);
        assert_eq!(report["inputs"]["bereich_index"], case["bereich_index"]);
        if case["expected_result"].is_null() {
            assert!(report["result"].is_null(), "{case}");
        } else {
            let expected = case["expected_result"].as_f64().unwrap();
            let actual = report["result"].as_f64().expect("finite QT result");
            assert_eq!(actual.to_bits(), expected.to_bits(), "{case}");
            valid += 1;
        }
    }
    assert_eq!(valid, 22);
    for argument in [vec!["--tr-c", "NaN"], vec!["--bereich-index", "2"]] {
        let mut args: Vec<std::ffi::OsString> = vec!["qt-setting-probe".into()];
        args.extend(argument.iter().map(|value| (*value).into()));
        args.extend([
            "--regler-percent".into(),
            "25".into(),
            "--dn".into(),
            "15".into(),
        ]);
        let bad = run(&args);
        assert!(!bad.status.success(), "{argument:?}");
    }
    for argument in [
        vec![
            "--tr-c",
            "-5",
            "--bereich-index",
            "0",
            "--regler-percent",
            "25",
            "--dn",
            "15",
            "--json",
        ],
        vec![
            "--tr-c",
            "40",
            "--bereich-index",
            "0",
            "--regler-percent",
            "-5",
            "--dn",
            "15",
            "--json",
        ],
    ] {
        let mut args: Vec<std::ffi::OsString> = vec!["qt-setting-probe".into()];
        args.extend(argument.iter().map(|value| (*value).into()));
        let negative = run(&args);
        assert!(negative.status.success(), "{argument:?}: {negative:?}");
        let report: serde_json::Value = serde_json::from_slice(&negative.stdout).unwrap();
        assert!(report["result"].is_null());
    }
    let text = run(&[
        "qt-setting-probe".into(),
        "--tr-c".into(),
        "39.25".into(),
        "--bereich-index".into(),
        "0".into(),
        "--regler-percent".into(),
        "25".into(),
        "--dn".into(),
        "15".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("FUN_00460890"));
    assert!(text.contains("0.7"));
}

#[test]
fn flow_controller_probe_matches_all_derived_branch_a_vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-flow-controller-branch-a-golden.json")).unwrap(),
    )
    .expect("flow-controller golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.flow-controller-branch-a-golden.v1"
    );
    let cases = golden["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 10);
    for case in cases {
        let field = |key: &str| case[key].as_f64().expect("finite fixture field");
        let output = run(&[
            "flow-controller-probe".into(),
            "--q-m3h".into(),
            field("q_m3h").to_string().into(),
            "--q-hi".into(),
            field("q_hi").to_string().into(),
            "--x-hi".into(),
            field("x_hi").to_string().into(),
            "--a-hi".into(),
            field("a_hi").to_string().into(),
            "--y-hi".into(),
            field("y_hi").to_string().into(),
            "--q-lo".into(),
            field("q_lo").to_string().into(),
            "--x-lo".into(),
            field("x_lo").to_string().into(),
            "--y-lo".into(),
            field("y_lo").to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            report["schema"],
            "danbasic8.rebuild.flow-controller-probe.v1"
        );
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["project_data"], false);
        assert_eq!(report["inputs"]["q_m3h"], case["q_m3h"]);
        let result = &report["result"];
        for key in ["setting", "step", "setpoint_m3h", "local_71c", "dp", "p6"] {
            assert_eq!(
                result[key].as_f64().unwrap().to_bits(),
                case[format!("expected_{key}")].as_f64().unwrap().to_bits(),
                "{case}: {key}"
            );
        }
        assert_eq!(
            result["formatted_setting"],
            case["expected_formatted_setting"]
        );
    }
    // q outside the bracket is a valid CLI run returning null.
    let outside = run(&[
        "flow-controller-probe".into(),
        "--q-m3h".into(),
        "0.3".into(),
        "--q-hi".into(),
        "0.68".into(),
        "--x-hi".into(),
        "40".into(),
        "--a-hi".into(),
        "2.5".into(),
        "--y-hi".into(),
        "200".into(),
        "--q-lo".into(),
        "0.51".into(),
        "--x-lo".into(),
        "30".into(),
        "--y-lo".into(),
        "200".into(),
        "--json".into(),
    ]);
    assert!(outside.status.success());
    let outside: serde_json::Value = serde_json::from_slice(&outside.stdout).unwrap();
    assert!(outside["result"].is_null());
    // Non-finite numeric input is rejected at the CLI boundary.
    let nan = run(&[
        "flow-controller-probe".into(),
        "--q-m3h".into(),
        "NaN".into(),
        "--q-hi".into(),
        "0.68".into(),
        "--x-hi".into(),
        "40".into(),
        "--a-hi".into(),
        "2.5".into(),
        "--y-hi".into(),
        "200".into(),
        "--q-lo".into(),
        "0.51".into(),
        "--x-lo".into(),
        "30".into(),
        "--y-lo".into(),
        "200".into(),
    ]);
    assert!(!nan.status.success());
    let text = run(&[
        "flow-controller-probe".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--q-hi".into(),
        "0.68".into(),
        "--x-hi".into(),
        "40".into(),
        "--a-hi".into(),
        "2.5".into(),
        "--y-hi".into(),
        "200".into(),
        "--q-lo".into(),
        "0.51".into(),
        "--x-lo".into(),
        "30".into(),
        "--y-lo".into(),
        "200".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("FUN_0045e220"));
    assert!(text.contains("37.5"));
    assert!(text.contains("37.50"));
    // F1 regression: zero-digit scFloor end rounding uses floor(v+0.5), so
    // the huge finite step rounds up above 2^52 like the original.
    let large = run(&[
        "flow-controller-probe".into(),
        "--q-m3h".into(),
        "0".into(),
        "--q-hi".into(),
        "1e8".into(),
        "--x-hi".into(),
        "4503599627370497".into(),
        "--a-hi".into(),
        "1".into(),
        "--y-hi".into(),
        "200".into(),
        "--q-lo".into(),
        "0".into(),
        "--x-lo".into(),
        "0".into(),
        "--y-lo".into(),
        "200".into(),
        "--json".into(),
    ]);
    assert!(large.status.success());
    let large: serde_json::Value = serde_json::from_slice(&large.stdout).unwrap();
    assert_eq!(large["result"]["step"], 4503599627370498.0);
    assert_eq!(large["result"]["setting"], -1.0);
    assert_eq!(large["result"]["formatted_setting"], "-1.00");
    assert_eq!(large["result"]["setpoint_m3h"], -2.9802322387695312e-8);
    // Branch-S in-bracket vectors via the same probe with --branch s.
    for case in golden["branch_s_cases"].as_array().unwrap() {
        let field = |key: &str| case[key].as_f64().expect("finite Branch-S field");
        let output = run(&[
            "flow-controller-probe".into(),
            "--branch".into(),
            "s".into(),
            "--q-m3h".into(),
            field("q_m3h").to_string().into(),
            "--q-hi".into(),
            field("q_hi").to_string().into(),
            "--x-hi".into(),
            field("x_hi").to_string().into(),
            "--a-hi".into(),
            field("a_hi").to_string().into(),
            "--y-hi".into(),
            field("y_hi").to_string().into(),
            "--q-lo".into(),
            field("q_lo").to_string().into(),
            "--x-lo".into(),
            field("x_lo").to_string().into(),
            "--y-lo".into(),
            field("y_lo").to_string().into(),
            "--kvs".into(),
            field("kvs").to_string().into(),
            "--rho".into(),
            field("rho").to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["branch"], "s");
        assert_eq!(report["inputs"]["kvs"], case["kvs"]);
        let result = &report["result"];
        for key in ["step", "setting", "setpoint_m3h", "local_71c"] {
            assert_eq!(
                result[key].as_f64().unwrap().to_bits(),
                field(&format!("expected_{key}")).to_bits(),
                "{case}: {key}"
            );
        }
        assert_eq!(result["numeric_text"], case["expected_numeric_text"]);
        for key in ["dp", "p6"] {
            let actual = result[key].as_f64().unwrap();
            let expected = field(&format!("expected_{key}"));
            assert!(
                (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                "{case}: {key} {actual} vs {expected}"
            );
        }
        let p6 = result["p6"].as_f64().unwrap();
        let added = result["local_71c"].as_f64().unwrap() + result["dp"].as_f64().unwrap();
        assert!(
            (p6 - added).abs() <= 4.0 * f64::EPSILON * added.abs(),
            "{case}: p6 {p6} vs local+dp {added}"
        );
    }
    let call = |extra: &[&str]| {
        let mut args: Vec<std::ffi::OsString> = vec!["flow-controller-probe".into()];
        args.extend(extra.iter().map(|value| (*value).into()));
        run(&args)
    };
    let base = [
        "--q-m3h", "0.6", "--q-hi", "0.68", "--x-hi", "40", "--a-hi", "2.5", "--y-hi", "200",
        "--q-lo", "0.51", "--x-lo", "30", "--y-lo", "200",
    ];
    // x=-1 with A!=0 is handled inside FUN_0045fa30 within Branch A.
    let sentinel_args = [
        "--branch", "a", "--q-m3h", "0.6", "--q-hi", "0.68", "--x-hi", "-1", "--a-hi", "2.5",
        "--y-hi", "200", "--q-lo", "0.51", "--x-lo", "30", "--y-lo", "200", "--json",
    ];
    let sentinel = call(&sentinel_args);
    assert!(sentinel.status.success(), "{sentinel:?}");
    let sentinel: serde_json::Value = serde_json::from_slice(&sentinel.stdout).unwrap();
    assert_eq!(sentinel["branch"], "a");
    assert_eq!(sentinel["result"]["step"], 0.0);
    assert_eq!(sentinel["result"]["setting"], 0.0);
    assert_eq!(sentinel["result"]["formatted_setting"], "0.00");
    assert_eq!(sentinel["result"]["setpoint_m3h"], 0.68);
    assert_eq!(sentinel["result"]["p6"], 200.0);
    // Invalid branch and missing/nonfinite S-only arguments are CLI errors.
    let mut bad_branch = vec!["--branch", "z"];
    bad_branch.extend(base);
    assert!(!call(&bad_branch).status.success());
    let mut missing_kvs = vec!["--branch", "s", "--rho", "985"];
    missing_kvs.extend(base);
    let missing_kvs = call(&missing_kvs);
    assert!(!missing_kvs.status.success());
    assert!(String::from_utf8_lossy(&missing_kvs.stderr).contains("--kvs"));
    let mut missing_rho = vec!["--branch", "s", "--kvs", "60"];
    missing_rho.extend(base);
    let missing_rho = call(&missing_rho);
    assert!(!missing_rho.status.success());
    assert!(String::from_utf8_lossy(&missing_rho.stderr).contains("--rho"));
    for extra in [
        vec!["--branch", "a", "--kvs", "NaN"],
        vec!["--branch", "a", "--rho", "inf"],
        vec!["--branch", "s", "--kvs", "NaN", "--rho", "985"],
    ] {
        let mut args = extra;
        args.extend(base);
        assert!(!call(&args).status.success(), "{args:?}");
    }
    // F1: finite extreme inputs must not serialize inf/NaN as JSON null.
    let overflow_s = call(&[
        "--branch",
        "s",
        "--q-m3h",
        "20",
        "--q-hi",
        "23.8",
        "--x-hi",
        "4",
        "--a-hi",
        "0",
        "--y-hi",
        "200",
        "--q-lo",
        "19.7",
        "--x-lo",
        "3",
        "--y-lo",
        "200",
        "--kvs",
        "1.0000001e-8",
        "--rho",
        "1e308",
        "--json",
    ]);
    assert!(!overflow_s.status.success());
    assert!(String::from_utf8_lossy(&overflow_s.stderr).contains("nicht-endliche Ergebnisse"));
    let overflow_eval = run(&[
        "flow-controller-evaluate-probe".into(),
        "--family".into(),
        "V44DDAN23H023000065001".into(),
        "--q-m3h".into(),
        "20".into(),
        "--kvs".into(),
        "1.0000001e-8".into(),
        "--rho".into(),
        "1e308".into(),
        "--json".into(),
    ]);
    assert!(!overflow_eval.status.success());
    assert!(String::from_utf8_lossy(&overflow_eval.stderr).contains("nicht-endliche Ergebnisse"));
}

#[test]
fn flow_controller_evaluate_probe_composes_db_family_search_dispatch_and_arithmetic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-flow-controller-evaluate-golden.json")).unwrap(),
    )
    .expect("flow-controller evaluate golden JSON");
    let cases = golden["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 17);
    let compare_result = |case: &serde_json::Value, result: &serde_json::Value| {
        let expected = &case["expected"]["result"];
        for (key, exp) in expected.as_object().unwrap() {
            if let Some(text) = exp.as_str() {
                assert_eq!(result[key], text, "{case}: {key}");
            } else {
                let actual = result[key]
                    .as_f64()
                    .unwrap_or_else(|| panic!("{case}: {key}"));
                let expected = exp.as_f64().unwrap();
                if key == "dp" || key == "p6" {
                    assert!(
                        (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                        "{case}: {key} {actual} vs {expected}"
                    );
                } else {
                    assert_eq!(actual.to_bits(), expected.to_bits(), "{case}: {key}");
                }
            }
        }
    };
    check_controller_cases(cases, compare_result);
    // Family not present in DB8STA is a clean error.
    let missing = run(&[
        "flow-controller-evaluate-probe".into(),
        "--family".into(),
        "V44DDAN13N999000099001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--kvs".into(),
        "0".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("keine V44D-Zeilen"));
    let text = run(&[
        "flow-controller-evaluate-probe".into(),
        "--family".into(),
        "V44DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--kvs".into(),
        "0".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("Bracket(6,7) Branch A"));
    assert!(text.contains("37.50"));
    // V31D key selector: V44D family = "V44D"+key[4:22], Kvs read from V31D+0x38.
    let v31d_a = run(&[
        "flow-controller-evaluate-probe".into(),
        "--v31d-key".into(),
        "V31DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--rho".into(),
        "985.29".into(),
        "--json".into(),
    ]);
    assert!(v31d_a.status.success(), "{v31d_a:?}");
    let report: serde_json::Value = serde_json::from_slice(&v31d_a.stdout).unwrap();
    assert_eq!(report["selector"], "v31d_key");
    assert_eq!(report["v31d_key"], "V31DDAN13N001000025001");
    assert_eq!(report["family"], "V44DDAN13N001000025001");
    assert_eq!(report["rows_count"], 9);
    assert_eq!(report["inputs"]["kvs"], 0.0);
    assert_eq!(report["evaluation"]["kind"], "branch_a");
    assert_eq!(report["evaluation"]["cur"], 6);
    assert_eq!(report["evaluation"]["next"], 7);
    assert_eq!(report["evaluation"]["result"]["formatted_setting"], "37.50");
    let setpoint = report["evaluation"]["result"]["setpoint_m3h"]
        .as_f64()
        .unwrap();
    assert!((setpoint - 0.6375).abs() <= 1e-12, "{setpoint}");
    assert_eq!(report["evaluation"]["result"]["p6"], 200.0);
    let v31d_s = run(&[
        "flow-controller-evaluate-probe".into(),
        "--v31d-key".into(),
        "V31DDAN23H023000065001".into(),
        "--q-m3h".into(),
        "20".into(),
        "--rho".into(),
        "985.29".into(),
        "--json".into(),
    ]);
    assert!(v31d_s.status.success(), "{v31d_s:?}");
    let report: serde_json::Value = serde_json::from_slice(&v31d_s.stdout).unwrap();
    assert_eq!(report["selector"], "v31d_key");
    assert_eq!(report["family"], "V44DDAN23H023000065001");
    assert_eq!(report["inputs"]["kvs"], 60.0);
    assert_eq!(report["evaluation"]["kind"], "branch_s");
    assert_eq!(report["evaluation"]["cur"], 1);
    assert_eq!(report["evaluation"]["next"], 2);
    assert_eq!(report["evaluation"]["result"]["numeric_text"], "4.00");
    assert_eq!(report["evaluation"]["result"]["setting"], 4.0);
    let dp = report["evaluation"]["result"]["dp"].as_f64().unwrap();
    let dp_expected = 0.00010947666666666666_f64;
    assert!((dp - dp_expected).abs() <= 4.0 * f64::EPSILON * dp_expected);
    // Exactly one selector is required; --kvs belongs only to --family.
    let both = run(&[
        "flow-controller-evaluate-probe".into(),
        "--family".into(),
        "V44DDAN13N001000025001".into(),
        "--v31d-key".into(),
        "V31DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--kvs".into(),
        "0".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(!both.status.success());
    let missing_kvs = run(&[
        "flow-controller-evaluate-probe".into(),
        "--family".into(),
        "V44DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(!missing_kvs.status.success());
    let v31d_with_kvs = run(&[
        "flow-controller-evaluate-probe".into(),
        "--v31d-key".into(),
        "V31DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--kvs".into(),
        "0".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(!v31d_with_kvs.status.success());
    let unknown_v31d = run(&[
        "flow-controller-evaluate-probe".into(),
        "--v31d-key".into(),
        "V31DDAN99Z999000099001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(!unknown_v31d.status.success());
    let text = run(&[
        "flow-controller-evaluate-probe".into(),
        "--v31d-key".into(),
        "V31DDAN13N001000025001".into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--rho".into(),
        "985.29".into(),
    ]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("aus V31D V31DDAN13N001000025001"));
    assert!(text.contains("Kvs 0"));
    // Recorded task-38 V31D cases: P1/P1b/P2 plus two tag keys whose derived
    // V44D family does not exist (original erstRec==0 / error 0x596 case).
    let v31d_golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-v31d-flow-evaluate-golden.json")).unwrap(),
    )
    .expect("V31D golden JSON");
    assert_eq!(
        v31d_golden["schema"],
        "danbasic8.rebuild.v31d-flow-evaluate-golden.v1"
    );
    assert_eq!(v31d_golden["derived_static_only"], true);
    assert_eq!(v31d_golden["stored_oracle"], false);
    assert_eq!(v31d_golden["cases"].as_array().unwrap().len(), 3);
    assert_eq!(v31d_golden["negative_cases"].as_array().unwrap().len(), 2);
    check_family_cases(&v31d_golden);
    check_family_limits(v31d_golden);
    // The --sta override works against a small committed fixture with no
    // installed DB8STA: rows deliberately inserted in reverse KEY order.
    let fixture = root.join("db8-v44d-loader-fixture.db3");
    let via_fixture = run(&[
        "flow-controller-evaluate-probe".into(),
        "--sta".into(),
        fixture.as_os_str().to_owned(),
        "--v31d-key".into(),
        "V31DSYN23H023000065001".into(),
        "--q-m3h".into(),
        "20".into(),
        "--rho".into(),
        "985.29".into(),
        "--json".into(),
    ]);
    assert!(via_fixture.status.success(), "{via_fixture:?}");
    let report: serde_json::Value = serde_json::from_slice(&via_fixture.stdout).unwrap();
    assert_eq!(report["family"], "V44DSYN23H023000065001");
    assert_eq!(report["rows_count"], 2);
    assert_eq!(report["inputs"]["kvs"], 60.0);
    assert_eq!(report["evaluation"]["kind"], "branch_s");
    assert_eq!(report["evaluation"]["cur"], 0);
    assert_eq!(report["evaluation"]["next"], 1);
    assert_eq!(report["evaluation"]["result"]["numeric_text"], "5.00");
    assert_eq!(report["evaluation"]["result"]["setting"], 5.0);
}

fn check_controller_cases(
    cases: &Vec<serde_json::Value>,
    compare_result: impl Fn(&serde_json::Value, &serde_json::Value),
) {
    for case in cases {
        let output = run(&[
            "flow-controller-evaluate-probe".into(),
            "--family".into(),
            case["family"].as_str().unwrap().into(),
            "--q-m3h".into(),
            case["q_m3h"].as_f64().unwrap().to_string().into(),
            "--kvs".into(),
            case["kvs"].as_f64().unwrap().to_string().into(),
            "--rho".into(),
            case["rho"].as_f64().unwrap().to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            report["schema"],
            "danbasic8.rebuild.flow-controller-evaluate-probe.v1"
        );
        assert_eq!(report["derived_static_only"], true);
        assert_eq!(report["stored_oracle"], false);
        assert_eq!(report["project_data"], false);
        assert_eq!(report["family"], case["family"]);
        let evaluation = &report["evaluation"];
        let kind = case["expected"]["kind"].as_str().unwrap();
        assert_eq!(evaluation["kind"], kind, "{case}");
        if kind == "branch_a" || kind == "branch_s" {
            assert_eq!(evaluation["cur"], case["expected"]["cur"]);
            assert_eq!(evaluation["next"], case["expected"]["next"]);
            compare_result(case, &evaluation["result"]);
        } else if kind == "fallback_last_row" {
            assert_eq!(evaluation["last"], case["expected"]["last"]);
            compare_result(case, &evaluation["result"]);
        }
    }
}

fn check_family_cases(v31d_golden: &serde_json::Value) {
    for case in v31d_golden["cases"].as_array().unwrap() {
        let output = run(&[
            "flow-controller-evaluate-probe".into(),
            "--v31d-key".into(),
            case["v31d_key"].as_str().unwrap().into(),
            "--q-m3h".into(),
            case["q_m3h"].as_f64().unwrap().to_string().into(),
            "--rho".into(),
            case["rho"].as_f64().unwrap().to_string().into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["selector"], "v31d_key");
        assert_eq!(report["v31d_key"], case["v31d_key"]);
        assert_eq!(report["family"], case["expected_family"]);
        assert_eq!(report["rows_count"], case["expected_rows_count"]);
        assert_eq!(report["inputs"]["kvs"], case["expected_kvs"]);
        let expected = &case["expected_evaluation"];
        let actual = &report["evaluation"];
        check_evaluation(case, actual, expected);
    }
}

fn check_family_limits(v31d_golden: serde_json::Value) {
    for case in v31d_golden["negative_cases"].as_array().unwrap() {
        let output = run(&[
            "flow-controller-evaluate-probe".into(),
            "--v31d-key".into(),
            case["v31d_key"].as_str().unwrap().into(),
            "--q-m3h".into(),
            case["q_m3h"].as_f64().unwrap().to_string().into(),
            "--rho".into(),
            case["rho"].as_f64().unwrap().to_string().into(),
            "--json".into(),
        ]);
        assert!(!output.status.success(), "{case}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let expected = case["expected_error_contains"].as_str().unwrap();
        assert!(stderr.contains(expected), "{case}: {stderr}");
    }
}

#[test]
fn holevent_tag_probe_exposes_key_candidates_without_selecting_a_row() {
    let hkd = "000144414e31314130303130303030313530303130303130303030303030303130303030303130303130303130303100";
    let std = "000144414e31334530303230303030323030303130303130303030303030303130303030303130303130303030303000";
    let call = |hex: &str| {
        run(&[
            "holevent-tag-probe".into(),
            "--tag-hex".into(),
            hex.into(),
            "--json".into(),
        ])
    };
    let output = call(hkd);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema"], "danbasic8.rebuild.holevent-tag-probe.v1");
    assert_eq!(report["derived_static_only"], true);
    assert_eq!(report["stored_oracle"], false);
    assert_eq!(report["project_data"], false);
    assert_eq!(report["tag_bytes"], 48);
    assert_eq!(report["keys"]["v11d_key"], "V11DDAN11A00100");
    assert_eq!(report["keys"]["v21d_key"], "V21DDAN11A001000015");
    assert_eq!(report["keys"]["v31d_filter_prefix"], "V31DDAN11A001000015");
    assert_eq!(report["keys"]["v31d_key"], "V31DDAN11A001000015001");
    assert_eq!(
        report["keys"]["v31x_key"],
        "V31XDAN11A001000010000000010000010010010015001"
    );
    assert_eq!(report["selection"]["available"], false);
    let output = call(std);
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["keys"]["v31d_key"], "V31DDAN13E002000020001");
    assert_eq!(
        report["keys"]["v31x_key"],
        "V31XDAN13E002000010000000010000010010000020001"
    );
    // Full 80-byte tag (four ignored doubles) and whitespace are accepted.
    let full = format!("{}  {}", hkd, "00".repeat(32));
    let output = call(&full);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["tag_bytes"], 80);
    assert_eq!(report["keys"]["v31d_key"], "V31DDAN11A001000015001");
    // Short/non-hex/bad-field inputs fail cleanly.
    assert!(!call("0001").status.success());
    assert!(!call(&format!("zz{}", &hkd[2..])).status.success());
    assert!(!call(&format!("+{}", &hkd[1..])).status.success());
    assert!(!call(&hkd.replace("4441", "2121")).status.success());
    let text = run(&["holevent-tag-probe".into(), "--tag-hex".into(), hkd.into()]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("V31DDAN11A001000015001"));
    assert!(text.contains("KEINE Tag-Auswahl"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-holevent-tag-keys-golden.json")).unwrap(),
    )
    .expect("holeVent tag golden JSON");
    assert_eq!(
        golden["schema"],
        "danbasic8.rebuild.holevent-tag-keys-golden.v1"
    );
    assert_eq!(golden["derived_static_only"], true);
    assert_eq!(golden["stored_oracle"], false);
    assert_eq!(golden["cases"].as_array().unwrap().len(), 4);
    assert_eq!(golden["negative_cases"].as_array().unwrap().len(), 4);
    for case in golden["cases"].as_array().unwrap() {
        let output = call(case["tag_hex"].as_str().unwrap());
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["tag_bytes"], case["tag_bytes"], "{case}");
        assert_eq!(report["selection"]["available"], false, "{case}");
        for (key, expected) in case["expected_keys"].as_object().unwrap() {
            assert_eq!(report["keys"][key], *expected, "{case}: {key}");
        }
    }
    for case in golden["negative_cases"].as_array().unwrap() {
        let output = call(case["tag_hex"].as_str().unwrap());
        assert!(!output.status.success(), "{case}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(case["expected_error_contains"].as_str().unwrap()),
            "{case}: {stderr}"
        );
    }
    // With --sta, the task-40 V31X runtime list is rebuilt and the strict
    // holeVent first-row selection is returned. Recorded against DB8STA.
    let selection_golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-holevent-selection-golden.json")).unwrap(),
    )
    .expect("holeVent selection golden JSON");
    assert_eq!(
        selection_golden["schema"],
        "danbasic8.rebuild.holevent-selection-golden.v1"
    );
    assert_eq!(selection_golden["derived_static_only"], true);
    assert_eq!(selection_golden["stored_oracle"], false);
    assert_eq!(selection_golden["cases"].as_array().unwrap().len(), 4);
    let sta = r"C:\Danfoss\DanBasic8\Stamm\db8sta.db3";
    for case in selection_golden["cases"].as_array().unwrap() {
        let output = run(&[
            "holevent-tag-probe".into(),
            "--tag-hex".into(),
            case["tag_hex"].as_str().unwrap().into(),
            "--sta".into(),
            sta.into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["selection"]["available"], true, "{case}");
        assert_eq!(
            report["selection"], case["expected_selection"],
            "{case}: selection mismatch"
        );
    }
    // End-to-end tag→V31D selection→V44D flow evaluation (17th golden).
    let tag_flow: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("db8-holevent-flow-evaluate-golden.json")).unwrap(),
    )
    .expect("tag flow golden JSON");
    assert_eq!(
        tag_flow["schema"],
        "danbasic8.rebuild.holevent-flow-evaluate-golden.v1"
    );
    assert_eq!(tag_flow["derived_static_only"], true);
    assert_eq!(tag_flow["stored_oracle"], false);
    assert_eq!(tag_flow["cases"].as_array().unwrap().len(), 3);
    assert_eq!(tag_flow["negative_cases"].as_array().unwrap().len(), 5);
    check_tag_flow(sta, &tag_flow);
    check_tag_limits(tag_flow);
    // Offline end-to-end tag→flow against the committed fixture with a
    // synthetic V31D filter head; also exercises the --sta override here.
    let fixture = root.join("db8-v44d-loader-fixture.db3");
    let synthetic_tag = "000153594e31324230303130303030313530303130303130303030303030303130303030303130303130303130303100";
    let offline = run(&[
        "flow-controller-evaluate-probe".into(),
        "--tag-hex".into(),
        synthetic_tag.into(),
        "--q-m3h".into(),
        "0.6".into(),
        "--rho".into(),
        "985.29".into(),
        "--sta".into(),
        fixture.as_os_str().to_owned(),
        "--json".into(),
    ]);
    assert!(offline.status.success(), "{offline:?}");
    let report: serde_json::Value = serde_json::from_slice(&offline.stdout).unwrap();
    assert_eq!(report["selector"], "tag_hex");
    assert_eq!(report["tag_bytes"], 48);
    assert_eq!(report["v31d_key"], "V31DSYN12B001000015001");
    assert_eq!(report["family"], "V44DSYN12B001000015001");
    assert_eq!(report["inputs"]["kvs"], 12.5);
    assert_eq!(report["rows_count"], 2);
    assert_eq!(report["evaluation"]["kind"], "branch_a");
    assert_eq!(report["evaluation"]["cur"], 0);
    assert_eq!(report["evaluation"]["next"], 1);
}

fn check_tag_flow(sta: &str, tag_flow: &serde_json::Value) {
    for case in tag_flow["cases"].as_array().unwrap() {
        let output = run(&[
            "flow-controller-evaluate-probe".into(),
            "--tag-hex".into(),
            case["tag_hex"].as_str().unwrap().into(),
            "--q-m3h".into(),
            case["q_m3h"].as_f64().unwrap().to_string().into(),
            "--rho".into(),
            case["rho"].as_f64().unwrap().to_string().into(),
            "--sta".into(),
            sta.into(),
            "--json".into(),
        ]);
        assert!(output.status.success(), "{case}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["selector"], "tag_hex");
        assert_eq!(report["tag_hex"], case["tag_hex"]);
        assert_eq!(report["tag_bytes"], case["expected_tag_bytes"]);
        assert_eq!(report["v31d_key"], case["expected_v31d_key"]);
        assert_eq!(report["family"], case["expected_family"]);
        assert_eq!(report["inputs"]["kvs"], case["expected_kvs"]);
        assert_eq!(report["rows_count"], case["expected_rows_count"]);
        let expected = &case["expected_evaluation"];
        let actual = &report["evaluation"];
        check_evaluation(case, actual, expected);
    }
}

fn check_tag_limits(tag_flow: serde_json::Value) {
    for case in tag_flow["negative_cases"].as_array().unwrap() {
        let output = run(&[
            "flow-controller-evaluate-probe".into(),
            "--tag-hex".into(),
            case["tag_hex"].as_str().unwrap().into(),
            "--q-m3h".into(),
            case["q_m3h"].as_f64().unwrap().to_string().into(),
            "--rho".into(),
            case["rho"].as_f64().unwrap().to_string().into(),
            "--json".into(),
        ]);
        assert!(!output.status.success(), "{case}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(case["expected_error_contains"].as_str().unwrap()),
            "{case}: {stderr}"
        );
    }
}

fn check_evaluation(
    case: &serde_json::Value,
    actual: &serde_json::Value,
    expected: &serde_json::Value,
) {
    assert_eq!(actual["kind"], expected["kind"], "{case}");
    for key in ["cur", "next", "last"] {
        if expected.get(key).is_some() {
            assert_eq!(actual[key], expected[key], "{case}: {key}");
        }
    }
    for (key, exp) in expected["result"].as_object().unwrap() {
        if let Some(text) = exp.as_str() {
            assert_eq!(actual["result"][key], text, "{case}: {key}");
        } else {
            let got = actual["result"][key].as_f64().unwrap();
            let want = exp.as_f64().unwrap();
            if key == "dp" || key == "p6" {
                assert!(
                    (got - want).abs() <= 4.0 * f64::EPSILON * want.abs(),
                    "{case}: {key} {got} vs {want}"
                );
            } else {
                assert_eq!(got.to_bits(), want.to_bits(), "{case}: {key}");
            }
        }
    }
}
