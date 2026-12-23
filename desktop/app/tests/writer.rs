use std::fs;
use std::path::{Path, PathBuf};

use danbasic8::calc::{
    apply_recalculated, recalculate_standard, standard_model_is_exact, standard_model_matches_room,
};
use danbasic8::radiator::{oversizing_mismatches, oversizing_model_is_exact};
use danbasic8::report::room_mass_flow_kg_h;
use danbasic8::{load_project, save_project_copy};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
        .join("ddb8.db3")
}

struct TempPath(PathBuf);

impl TempPath {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("danbasic8-writer-{}-{tag}.db3", std::process::id()));
        let _ = fs::remove_file(&path);
        Self(path)
    }

    fn as_path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn read_room_blob(path: &Path, room_key_prefix: &str) -> Vec<u8> {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    conn.query_row(
        "SELECT DATEN FROM FB7 WHERE KEY LIKE ? ORDER BY KEY LIMIT 1",
        [format!("{room_key_prefix}%")],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn edited_copy_roundtrip_preserves_source_and_other_rooms() {
    let source = fixture("sample1");
    let source_bytes_before = fs::read(&source).unwrap();
    let project = load_project(&source).unwrap();
    let mut edited = project.clone();
    let original_room = edited.rooms[0].clone();
    assert!(standard_model_matches_room(
        &original_room,
        edited.meta.outdoor_temperature_c
    ));

    // Change four supported inputs on room 101: temperature, air change,
    // exterior-window U-value and area.
    edited.rooms[0].indoor_temperature_c = 21.0;
    edited.rooms[0].air_change_rate_per_h = 0.6;
    edited.rooms[0].u_values[0] = 3.2;
    edited.rooms[0].component_areas_m2[0] = 1.8;
    let recalculated = apply_recalculated(&mut edited.rooms[0], edited.meta.outdoor_temperature_c);

    assert!(recalculated.heating_load_w > original_room.heating_load_w);
    assert!((recalculated.component_losses_w[0] - 184.14).abs() < 1e-9);
    assert!((recalculated.heating_load_w - edited.rooms[0].heating_load_w).abs() < 1e-12);

    let target = TempPath::new("roundtrip");
    save_project_copy(&edited, target.as_path()).unwrap();

    // The original file is untouched byte-for-byte.
    assert_eq!(fs::read(&source).unwrap(), source_bytes_before);

    let reloaded = load_project(target.as_path()).unwrap();
    let conn = rusqlite::Connection::open_with_flags(
        target.as_path(),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
    let room = &reloaded.rooms[0];
    assert_eq!(room.indoor_temperature_c, 21.0);
    assert_eq!(room.air_change_rate_per_h, 0.6);
    assert_eq!(room.u_values[0], 3.2);
    assert_eq!(room.component_areas_m2[0], 1.8);
    assert_eq!(room.component_losses_w, recalculated.component_losses_w);
    assert_eq!(room.transmission_loss_w, recalculated.transmission_loss_w);
    assert_eq!(room.ventilation_loss_w, recalculated.ventilation_loss_w);
    assert_eq!(room.heating_load_w, recalculated.heating_load_w);
    assert_eq!(
        room.specific_load_w_per_m2,
        recalculated.specific_load_w_per_m2
    );
    assert_eq!(
        room.specific_load_w_per_m3,
        recalculated.specific_load_w_per_m3
    );
    assert!(standard_model_is_exact(&reloaded));

    // The other ten rooms and radiator/floor metadata remain exactly stored.
    for index in 1..project.rooms.len() {
        assert_eq!(
            reloaded.rooms[index].heating_load_w,
            project.rooms[index].heating_load_w
        );
        assert_eq!(
            reloaded.rooms[index].transmission_loss_w,
            project.rooms[index].transmission_loss_w
        );
        assert_eq!(
            reloaded.rooms[index].component_losses_w,
            project.rooms[index].component_losses_w
        );
    }
    assert_eq!(reloaded.radiators, project.radiators);
    assert_eq!(reloaded.floor_circuits, project.floor_circuits);
    assert_eq!(reloaded.table_counts, project.table_counts);
    assert_eq!(reloaded.meta.outdoor_temperature_c, -10.0);

    // The original writes the duplicated load field at FB7[960] only when the
    // flag at FB7[1056] equals 1.  Room 101 has that flag set.
    let blob = read_room_blob(target.as_path(), "FB7010000001");
    let duplicate = f64::from_le_bytes(blob[960..968].try_into().unwrap());
    assert_eq!(duplicate, recalculated.heating_load_w);
    assert_eq!(blob[1056], 1);
    assert_eq!(
        f64::from_le_bytes(blob[904..912].try_into().unwrap()),
        recalculated.heating_load_w
    );
}

#[test]
fn edit_does_not_change_existing_radiator_mass_flow_values() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    let flow_before = room_mass_flow_kg_h(&edited, 0);

    edited.rooms[0].indoor_temperature_c = 19.0;
    edited.rooms[0].air_change_rate_per_h = 0.35;
    apply_recalculated(&mut edited.rooms[0], edited.meta.outdoor_temperature_c);
    let target = TempPath::new("radiator-untouched");
    save_project_copy(&edited, target.as_path()).unwrap();

    let reloaded = load_project(target.as_path()).unwrap();
    assert_eq!(room_mass_flow_kg_h(&reloaded, 0), flow_before);
    assert_eq!(reloaded.radiators, edited.radiators);
    assert_ne!(reloaded.rooms[0].heating_load_w, 1290.705);
}

#[test]
fn duplicate_heating_load_field_is_untouched_for_flag_zero_room() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    let index = edited
        .rooms
        .iter()
        .position(|room| room.room_no == "204")
        .expect("sample 1 contains room 204");
    let old_blob = read_room_blob(&source, &edited.rooms[index].key);
    assert_eq!(old_blob[1056], 0);
    assert_eq!(
        f64::from_le_bytes(old_blob[960..968].try_into().unwrap()),
        0.0
    );
    let old_load = edited.rooms[index].heating_load_w;

    edited.rooms[index].indoor_temperature_c = 23.0;
    edited.rooms[index].air_change_rate_per_h = 0.7;
    let recalculated =
        apply_recalculated(&mut edited.rooms[index], edited.meta.outdoor_temperature_c);
    assert_ne!(recalculated.heating_load_w, old_load);
    let target = TempPath::new("flag-zero");
    save_project_copy(&edited, target.as_path()).unwrap();

    let new_blob = read_room_blob(target.as_path(), &edited.rooms[index].key);
    assert_eq!(new_blob[1056], 0);
    assert_eq!(
        f64::from_le_bytes(new_blob[960..968].try_into().unwrap()),
        0.0
    );
    assert_eq!(
        f64::from_le_bytes(new_blob[904..912].try_into().unwrap()),
        recalculated.heating_load_w
    );
    let reloaded = load_project(target.as_path()).unwrap();
    assert_eq!(
        reloaded.rooms[index].heating_load_w,
        recalculated.heating_load_w
    );
    assert_eq!(reloaded.rooms[index].indoor_temperature_c, 23.0);
}

#[test]
fn writer_refuses_to_overwrite_an_existing_file_or_the_source() {
    let source = fixture("sample1");
    let source_bytes = fs::read(&source).unwrap();
    let project = load_project(&source).unwrap();

    let error = save_project_copy(&project, &source).unwrap_err();
    assert!(error.to_string().contains("refusing to overwrite"));
    assert_eq!(fs::read(&source).unwrap(), source_bytes);

    let target = TempPath::new("existing");
    fs::write(target.as_path(), b"keep me").unwrap();
    let error = save_project_copy(&project, target.as_path()).unwrap_err();
    assert!(error.to_string().contains("refusing to overwrite"));
    assert_eq!(fs::read(target.as_path()).unwrap(), b"keep me");
}

#[test]
fn writer_rejects_invalid_values_before_publishing() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    edited.rooms[0].u_values[0] = -0.25;
    let target = TempPath::new("invalid");
    let error = save_project_copy(&edited, target.as_path()).unwrap_err();
    assert!(error.to_string().contains("U-value slot 0"));
    assert!(!target.as_path().exists());
}

#[test]
fn edited_outdoor_temperature_is_persisted_and_recalculation_still_checks() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    edited.meta.outdoor_temperature_c = -12.0;
    for room in &mut edited.rooms {
        apply_recalculated(room, -12.0);
    }
    let target = TempPath::new("outdoor");
    save_project_copy(&edited, target.as_path()).unwrap();

    let reloaded = load_project(target.as_path()).unwrap();
    assert_eq!(reloaded.meta.outdoor_temperature_c, -12.0);
    for (before, after) in edited.rooms.iter().zip(&reloaded.rooms) {
        assert_eq!(before.heating_load_w, after.heating_load_w);
        assert_eq!(
            recalculate_standard(after, reloaded.meta.outdoor_temperature_c).heating_load_w,
            after.heating_load_w
        );
    }
    assert!(standard_model_is_exact(&reloaded));
}

#[test]
fn metadata_roundtrip_writes_windows1252_strings_without_touching_rooms() {
    let source = fixture("sample1");
    let source_bytes = fs::read(&source).unwrap();
    let mut edited = load_project(&source).unwrap();
    edited.meta.building_name = "Wohnhaus Müller".to_string();
    edited.meta.date = "21.12.2026".to_string();
    edited.meta.postal_code = "80331".to_string();
    edited.meta.location = "München".to_string();
    let target = TempPath::new("metadata");
    save_project_copy(&edited, target.as_path()).unwrap();

    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    let reloaded = load_project(target.as_path()).unwrap();
    assert_eq!(reloaded.meta.building_name, "Wohnhaus Müller");
    assert_eq!(reloaded.meta.date, "21.12.2026");
    assert_eq!(reloaded.meta.postal_code, "80331");
    assert_eq!(reloaded.meta.location, "München");
    assert_eq!(
        reloaded.meta.outdoor_temperature_c,
        edited.meta.outdoor_temperature_c
    );
    assert_eq!(reloaded.rooms, edited.rooms);
    assert!(standard_model_is_exact(&reloaded));
}

#[test]
fn metadata_writer_rejects_overlong_or_non_cp1252_text() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    edited.meta.building_name = "x".repeat(60);
    let target = TempPath::new("metadata-too-long");
    let error = save_project_copy(&edited, target.as_path()).unwrap_err();
    assert!(error.to_string().contains("building name is 60 bytes"));
    assert!(!target.as_path().exists());

    edited.meta.building_name = "Wohnhaus Müller".to_string();
    edited.meta.location = "東京".to_string();
    let target = TempPath::new("metadata-bad-encoding");
    let error = save_project_copy(&edited, target.as_path()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("characters that Windows-1252 cannot encode")
    );
    assert!(!target.as_path().exists());
}

#[test]
fn editing_room_load_makes_stored_oversizing_factor_visibly_stale() {
    let source = fixture("sample1");
    let mut edited = load_project(&source).unwrap();
    assert!(oversizing_model_is_exact(&edited));
    edited.rooms[0].indoor_temperature_c = 21.0;
    apply_recalculated(&mut edited.rooms[0], edited.meta.outdoor_temperature_c);

    let mismatches = oversizing_mismatches(&edited);
    assert_eq!(mismatches.len(), 1, "{mismatches:?}");
    assert!(mismatches[0].contains("HK"));

    // The saved copy preserves the stored HKD factor (no invented optimizer
    // writeback), so the mismatch remains visible until a real optimizer
    // produces a new value.
    let target = TempPath::new("stale-oversizing");
    save_project_copy(&edited, target.as_path()).unwrap();
    let reloaded = load_project(target.as_path()).unwrap();
    assert_eq!(reloaded.radiators, edited.radiators);
    assert_eq!(oversizing_mismatches(&reloaded).len(), 1);
}
