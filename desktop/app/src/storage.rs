//! Reader and guarded copy writer for the original DanBasic 8 SQLite project files.
//!
//! The reader uses only the decoded, observed layout.  The writer always
//! creates a new file, updates only recovered FB7/AGD fields, and validates
//! the copy before atomically publishing it.  It never opens the source
//! database for writing.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use encoding_rs::WINDOWS_1252;
use rusqlite::{Connection, params};

use crate::model::{FloorCircuit, Level, Project, ProjectMeta, Radiator, Room};

const FB7_LEN: usize = 1256;
const HKD_LEN: usize = 424;
const FHK_LEN: usize = 120;
/// Die Rücklauf- und Vorlaufsuche geht in Schritten von 0,1 und 1 K. Mit
/// beschädigten Temperaturen wie 1e300 käme sie nie ans Ende.
const TEMPERATURE_RANGE_C: std::ops::RangeInclusive<f64> = -100.0..=1000.0;

fn heating_surface_room(ids: &HashMap<&str, usize>, key: &str, prefix: &str) -> Result<usize> {
    let digits = key.strip_prefix(prefix).context("Heizflächenschlüssel")?;
    if digits.len() != 11 || !digits.bytes().all(|v| v.is_ascii_digit()) {
        bail!("Ungültiger Schlüssel {key}");
    }
    ids.get(&digits[..9])
        .copied()
        .with_context(|| format!("{key}: Raum fehlt"))
}

pub fn load_project(path: impl AsRef<Path>) -> Result<Project> {
    let path = path.as_ref();
    let conn = crate::db::open_readonly(path)
        .with_context(|| format!("cannot open project database {}", path.display()))?;

    let table_names = read_table_names(&conn)?;
    let mut table_counts = BTreeMap::new();
    for table in &table_names {
        let count: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {}", quote_ident(table)),
                [],
                |row| row.get(0),
            )
            .with_context(|| format!("cannot count table {table}"))?;
        table_counts.insert(table.clone(), count.max(0) as usize);
    }

    let mut warnings = Vec::new();

    let meta = if table_names.iter().any(|name| name == "AGD") {
        match read_blobs(&conn, "AGD")?.into_iter().next() {
            Some((_key, blob)) => parse_meta(&blob)?,
            None => bail!("AGD ohne Datensatz. Außentemperatur unbekannt."),
        }
    } else {
        bail!("AGD fehlt. Außentemperatur unbekannt.")
    };

    let levels = if table_names.iter().any(|name| name == "EBD") {
        parse_levels(&read_blobs(&conn, "EBD")?)
    } else {
        Vec::new()
    };

    let rooms = load_rooms(&conn, &table_names, &mut warnings)?;

    let mut radiators = load_radiators(&conn, &table_names, &mut warnings)?;

    let room_ids = link_radiators(&table_counts, &rooms, &mut radiators)?;

    let mut floor_circuits = load_floor_circuits(conn, table_names, &mut warnings)?;

    for circuit in &mut floor_circuits {
        circuit.room_index = Some(heating_surface_room(&room_ids, &circuit.key, "FHK")?);
    }
    if !warnings.is_empty() {
        bail!("Unvollständig gelesen: {}", warnings.join(", "));
    }

    let name = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Unbenanntes Projekt")
        .to_string();

    Ok(Project {
        name,
        source_path: path.display().to_string(),
        meta,
        levels,
        rooms,
        radiators,
        floor_circuits,
        table_counts,
        warnings,
    })
}

fn load_rooms(
    conn: &Connection,
    table_names: &[String],
    warnings: &mut Vec<String>,
) -> Result<Vec<Room>, anyhow::Error> {
    let rooms = if table_names.iter().any(|name| name == "FB7") {
        let records = read_blobs(conn, "FB7")?;
        let mut parsed = Vec::with_capacity(records.len());
        for (key, blob) in records {
            match parse_room(&key, &blob) {
                Ok(room) => parsed.push(room),
                Err(error) => warnings.push(format!("skipped FB7 record {key:?}: {error}")),
            }
        }
        parsed
    } else {
        warnings.push("FB7 table is missing; this project has no room records".to_string());
        Vec::new()
    };
    Ok(rooms)
}

fn load_radiators(
    conn: &Connection,
    table_names: &[String],
    warnings: &mut Vec<String>,
) -> Result<Vec<Radiator>, anyhow::Error> {
    let radiators = if table_names.iter().any(|name| name == "HKD") {
        let records = read_blobs(conn, "HKD")?;
        let mut parsed = Vec::with_capacity(records.len());
        for (idx, (key, blob)) in records.into_iter().enumerate() {
            match parse_radiator(idx + 1, &key, &blob) {
                Ok(radiator) => parsed.push(radiator),
                Err(error) => warnings.push(format!("skipped HKD record {key:?}: {error}")),
            }
        }
        parsed
    } else {
        Vec::new()
    };
    Ok(radiators)
}

fn link_radiators<'a>(
    table_counts: &BTreeMap<String, usize>,
    rooms: &'a [Room],
    radiators: &mut [Radiator],
) -> Result<HashMap<&'a str, usize>> {
    let mut room_ids = HashMap::new();
    if rooms.is_empty() || table_counts.get("AGD") != Some(&1) {
        bail!("Projekt ohne Räume oder eindeutigen AGD-Datensatz");
    }
    for (idx, room) in rooms.iter().enumerate() {
        let id = room.key.strip_prefix("FB7").context("FB7-Schlüssel")?;
        if id.len() != 9
            || !id.bytes().all(|v| v.is_ascii_digit())
            || room_ids.insert(id, idx).is_some()
        {
            bail!("Ungültiger oder doppelter Raumschlüssel {}", room.key);
        }
    }
    let mut assigned = vec![0; rooms.len()];
    for radiator in radiators {
        let idx = heating_surface_room(&room_ids, &radiator.key, "HKD")?;
        radiator.room_index = Some(idx);
        assigned[idx] += 1;
    }
    for (room, actual) in rooms.iter().zip(assigned) {
        if actual != room.radiator_count {
            bail!(
                "{}: erwartet {} Heizkörper, gelesen {}",
                room.key,
                room.radiator_count,
                actual
            );
        }
    }
    Ok(room_ids)
}

fn load_floor_circuits(
    conn: Connection,
    table_names: Vec<String>,
    warnings: &mut Vec<String>,
) -> Result<Vec<FloorCircuit>, anyhow::Error> {
    let floor_circuits = if table_names.iter().any(|name| name == "FHK") {
        let records = read_blobs(&conn, "FHK")?;
        let mut parsed = Vec::with_capacity(records.len());
        for (idx, (key, blob)) in records.into_iter().enumerate() {
            match parse_floor_circuit(idx + 1, &key, &blob) {
                Ok(circuit) => parsed.push(circuit),
                Err(error) => warnings.push(format!("skipped FHK record {key:?}: {error}")),
            }
        }
        parsed
    } else {
        Vec::new()
    };
    Ok(floor_circuits)
}

fn read_table_names(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut names = Vec::new();
    for row in rows {
        names.push(row?);
    }
    Ok(names)
}

fn read_blobs(conn: &Connection, table: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let sql = format!("SELECT KEY, DATEN FROM {} ORDER BY KEY", quote_ident(table));
    let mut stmt = conn
        .prepare(&sql)
        .with_context(|| format!("cannot prepare read of table {table}"))?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
    })?;
    let mut result = Vec::new();
    for row in rows {
        let (key, blob) = row?;
        let blob =
            blob.with_context(|| format!("{table} {}: Datensatz ohne Inhalt", clean_key(&key)))?;
        result.push((key, blob));
    }
    Ok(result)
}

fn quote_ident(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn clean_key(key: &str) -> String {
    key.trim_end_matches('\0').to_string()
}

fn f64_at(blob: &[u8], offset: usize) -> Result<f64> {
    let bytes: [u8; 8] = blob
        .get(offset..offset + 8)
        .with_context(|| format!("record has no f64 at offset {offset}"))?
        .try_into()
        .expect("slice has exactly eight bytes");
    let value = f64::from_le_bytes(bytes);
    if !value.is_finite() {
        bail!("non-finite f64 at offset {offset}");
    }
    Ok(value)
}

fn temperature_at(blob: &[u8], offset: usize) -> Result<f64> {
    let value = f64_at(blob, offset)?;
    if !TEMPERATURE_RANGE_C.contains(&value) {
        bail!("Temperatur {value} °C bei Offset {offset} ist unplausibel");
    }
    Ok(value)
}

fn f64_arrays(blob: &[u8], offset: usize, count: usize) -> Result<Vec<f64>> {
    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        values.push(f64_at(blob, offset + index * 8)?);
    }
    Ok(values)
}

fn array10(values: Vec<f64>) -> [f64; 10] {
    let mut result = [0.0; 10];
    result.copy_from_slice(&values);
    result
}

fn cstr_windows_1252(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    let (decoded, _, _) = WINDOWS_1252.decode(&bytes[..end]);
    decoded.trim().to_string()
}

fn cstr_in_range(blob: &[u8], offset: usize, max_len: usize) -> String {
    let end = (offset + max_len).min(blob.len());
    if offset >= end {
        return String::new();
    }
    cstr_windows_1252(&blob[offset..end])
}

fn parse_meta(blob: &[u8]) -> Result<ProjectMeta> {
    let outdoor_temperature_c = f64_at(blob, 160).context("AGD: Außentemperatur nicht lesbar")?;
    Ok(ProjectMeta {
        building_name: cstr_in_range(blob, 252, 60),
        date: cstr_in_range(blob, 313, 14),
        postal_code: cstr_in_range(blob, 327, 8),
        location: cstr_in_range(blob, 336, 40),
        outdoor_temperature_c,
    })
}

fn parse_levels(records: &[(String, Vec<u8>)]) -> Vec<Level> {
    let mut levels = Vec::new();
    for (key, blob) in records {
        let key = clean_key(key);
        let digits = key.strip_prefix("EBD").unwrap_or(&key);
        if digits.len() < 4 {
            continue;
        }
        let number = digits[digits.len() - 2..].to_string();
        let mut name = cstr_in_range(blob, 42, 36);
        if name.is_empty() {
            name = format!("Ebene {number}");
        }
        levels.push(Level { number, name });
    }
    levels.sort_by_key(|level| level.number.parse::<u32>().unwrap_or(u32::MAX));
    levels
}

fn parse_room(key: &str, blob: &[u8]) -> Result<Room> {
    if blob.len() < FB7_LEN {
        bail!(
            "FB7 record is {} bytes, expected at least {FB7_LEN}",
            blob.len()
        );
    }
    let code_bytes = &blob[976..984];
    let code = String::from_utf8_lossy(code_bytes).to_string();
    let (level_no, building_unit_no, room_no) =
        if code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()) {
            (
                code[0..2].to_string(),
                code[2..5].to_string(),
                code[5..8].to_string(),
            )
        } else {
            (String::new(), String::new(), String::new())
        };
    let name = cstr_windows_1252(&blob[985..1025]);
    let mut component_present = [false; 10];
    for (index, value) in component_present.iter_mut().enumerate() {
        *value = blob[1034 + index] != 0;
    }
    let mut insulation_classes = [0u8; 7];
    insulation_classes.copy_from_slice(&blob[1047..1054]);

    let manual_radiator_load_w = match blob[1056] {
        0 | 1 => None,
        2 => {
            let value = f64_at(blob, 960)?;
            if !value.is_finite() || value <= 0.0 {
                bail!("FB7 {key}: ungültige manuelle Heizkörperlast");
            }
            Some(value)
        }
        mode => bail!("FB7 {key}: unbekannte Lastwahl {mode}"),
    };
    let count = f64_at(blob, 968)?;
    if !(0.0..=99.0).contains(&count) || count.fract() != 0.0 {
        bail!("FB7 {key}: ungültige Heizkörperanzahl");
    }
    Ok(Room {
        manual_radiator_load_w,
        key: clean_key(key),
        code,
        level_no,
        building_unit_no,
        room_no,
        name,
        indoor_temperature_c: temperature_at(blob, 592)?,
        air_change_rate_per_h: f64_at(blob, 600)?,
        width_m: f64_at(blob, 608)?,
        length_m: f64_at(blob, 616)?,
        area_m2: f64_at(blob, 624)?,
        height_m: f64_at(blob, 632)?,
        volume_m3: f64_at(blob, 640)?,
        component_present,
        insulation_classes,
        deduct_outer_window_from_wall: blob[1044] != 0,
        deduct_roof_window_from_roof: blob[1045] != 0,
        deduct_outer_door_from_wall: blob[1046] != 0,
        u_values: array10(f64_arrays(blob, 648, 10)?),
        component_areas_m2: array10(f64_arrays(blob, 728, 10)?),
        component_losses_w: array10(f64_arrays(blob, 808, 10)?),
        transmission_loss_w: f64_at(blob, 888)?,
        ventilation_loss_w: f64_at(blob, 896)?,
        heating_load_w: f64_at(blob, 904)?,
        specific_load_w_per_m2: f64_at(blob, 912)?,
        specific_load_w_per_m3: f64_at(blob, 920)?,
        supply_temperature_c: temperature_at(blob, 928)?,
        return_temperature_c: temperature_at(blob, 936)?,
        max_supply_temperature_c: temperature_at(blob, 944)?,
        max_return_temperature_c: temperature_at(blob, 952)?,
        radiator_optimization_enabled: blob[1056] != 0,
        radiator_count: count as usize,
    })
}

fn trailing_number(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut start = bytes.len();
    while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
        start -= 1;
    }
    if start == bytes.len() {
        None
    } else {
        Some(text[start..].to_string())
    }
}

fn parse_radiator(sequence: usize, key: &str, blob: &[u8]) -> Result<Radiator> {
    if blob.len() < HKD_LEN {
        bail!(
            "HKD record is {} bytes, expected at least {HKD_LEN}",
            blob.len()
        );
    }
    let preset_code = cstr_in_range(blob, 283, 20);
    let preset_without_heating_load = if preset_code.to_ascii_uppercase().ends_with('N') {
        "N".to_string()
    } else {
        trailing_number(&preset_code).unwrap_or(preset_code)
    };
    let preset_with = cstr_in_range(blob, 313, 16);

    Ok(Radiator {
        key: clean_key(key),
        sequence,
        room_index: None,
        construction_group_code: cstr_in_range(blob, 252, 9),
        construction_type_code: cstr_in_range(blob, 262, 20),
        thickness_mm: f64_at(blob, 64)?,
        height_mm: f64_at(blob, 72)?,
        length_mm: f64_at(blob, 80)?,
        output_w: f64_at(blob, 88)?,
        mass_flow_kg_h: f64_at(blob, 96)?,
        density_kg_per_m3: f64_at(blob, 112)?,
        volume_flow_l_per_h: f64_at(blob, 104)?,
        volume_flow_optimized_l_per_h: f64_at(blob, 168)?,
        kv_without_heating_load: f64_at(blob, 136)?,
        control_deviation_without_heating_load_k: f64_at(blob, 144)?,
        preset_without_heating_load,
        valve_key: cstr_in_range(blob, 18, 18),
        valve_warning: blob[0x165] != 0,
        valve_search_mode: blob[249],
        valve_alternative_branch: blob[355] != 0,
        valve_design_pressure_drop_base_kpa: f64_at(blob, 120)?,
        valve_design_pressure_drop_optimized_kpa: f64_at(blob, 128)?,
        return_temperature_optimized_c: f64_at(blob, 152)?,
        mass_flow_optimized_kg_h: f64_at(blob, 160)?,
        kv_optimized: f64_at(blob, 176)?,
        control_deviation_optimized_k: f64_at(blob, 184)?,
        oversizing_factor: f64_at(blob, 192)?,
        preset_with_heating_load: if preset_with.is_empty() {
            None
        } else {
            Some(preset_with)
        },
    })
}

fn parse_floor_circuit(sequence: usize, key: &str, blob: &[u8]) -> Result<FloorCircuit> {
    if blob.len() < FHK_LEN {
        bail!(
            "FHK record is {} bytes, expected at least {FHK_LEN}",
            blob.len()
        );
    }
    Ok(FloorCircuit {
        key: clean_key(key),
        sequence,
        room_index: None,
        descriptor: cstr_in_range(blob, 48, 16),
        area_m2: f64_at(blob, 16)?,
        water_flow_l_per_min: f64_at(blob, 24)?,
        length_m: f64_at(blob, 32)?,
        pressure_loss_mbar: f64_at(blob, 40)?,
    })
}

fn put_f64(blob: &mut [u8], offset: usize, value: f64) -> Result<()> {
    if !value.is_finite() {
        bail!("refusing to write non-finite f64 at offset {offset}");
    }
    let target = blob
        .get_mut(offset..offset + 8)
        .with_context(|| format!("record has no f64 slot at offset {offset}"))?;
    target.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn put_cp1252_cstr(
    blob: &mut [u8],
    offset: usize,
    width: usize,
    field_name: &str,
    value: &str,
) -> Result<()> {
    // Der Leser schneidet Leerraum am Rand und alles ab dem ersten NUL ab.
    if value != value.trim() || value.contains('\0') {
        bail!("{field_name} must not start or end with blanks or contain NUL");
    }
    let (encoded, _, had_errors) = WINDOWS_1252.encode(value);
    if had_errors {
        bail!("{field_name} contains characters that Windows-1252 cannot encode");
    }
    if encoded.len() >= width {
        bail!(
            "{field_name} is {} bytes in Windows-1252; maximum is {} including NUL",
            encoded.len(),
            width - 1
        );
    }
    let target = blob
        .get_mut(offset..offset + width)
        .with_context(|| format!("AGD record has no {field_name} field at offset {offset}"))?;
    target.fill(0);
    target[..encoded.len()].copy_from_slice(&encoded);
    Ok(())
}

fn patch_meta_strings(blob: &mut [u8], meta: &ProjectMeta) -> Result<()> {
    put_cp1252_cstr(blob, 252, 60, "building name", &meta.building_name)?;
    put_cp1252_cstr(blob, 313, 14, "date", &meta.date)?;
    put_cp1252_cstr(blob, 327, 8, "postal code", &meta.postal_code)?;
    put_cp1252_cstr(blob, 336, 40, "location", &meta.location)?;
    Ok(())
}

fn validate_room_for_save(room: &Room) -> Result<()> {
    let scalars = [
        ("indoor temperature", room.indoor_temperature_c),
        ("air change rate", room.air_change_rate_per_h),
        ("width", room.width_m),
        ("length", room.length_m),
        ("area", room.area_m2),
        ("height", room.height_m),
        ("volume", room.volume_m3),
    ];
    for (name, value) in scalars {
        if !value.is_finite() {
            bail!("{}: {name} is not finite", room.key);
        }
    }
    for (name, value) in [
        ("indoor temperature", room.indoor_temperature_c),
        ("supply temperature", room.supply_temperature_c),
        ("return temperature", room.return_temperature_c),
        ("prior supply temperature", room.max_supply_temperature_c),
        ("prior return temperature", room.max_return_temperature_c),
    ] {
        if !TEMPERATURE_RANGE_C.contains(&value) {
            bail!("{}: {name} {value} °C is implausible", room.key);
        }
    }
    if room.air_change_rate_per_h < 0.0 {
        bail!("{}: air change rate must not be negative", room.key);
    }
    if room.width_m < 0.0
        || room.length_m < 0.0
        || room.area_m2 < 0.0
        || room.height_m < 0.0
        || room.volume_m3 < 0.0
    {
        bail!("{}: room dimensions/areas must not be negative", room.key);
    }
    validate_room_components(room)?;
    Ok(())
}

fn validate_room_components(room: &Room) -> Result<()> {
    for (index, value) in room.u_values.iter().enumerate() {
        if !value.is_finite() || *value < 0.0 {
            bail!("{}: U-value slot {index} is invalid", room.key);
        }
    }
    for (index, value) in room.component_areas_m2.iter().enumerate() {
        if !value.is_finite() || *value < 0.0 {
            bail!("{}: component area slot {index} is invalid", room.key);
        }
    }
    for (index, value) in room.insulation_classes.iter().enumerate() {
        if *value > 8 {
            bail!("{}: insulation class slot {index} must be 0..=8", room.key);
        }
    }
    for (name, value) in [
        ("transmission", room.transmission_loss_w),
        ("ventilation", room.ventilation_loss_w),
        ("heating load", room.heating_load_w),
    ] {
        if !value.is_finite() {
            bail!("{}: {name} is not finite", room.key);
        }
    }
    Ok(())
}

/// Dieselben Prüfungen wie beim Speichern, auch für die Vorschau.
pub fn validate_for_save(project: &Project) -> Result<()> {
    if !project.meta.outdoor_temperature_c.is_finite() {
        bail!("Außentemperatur ist keine Zahl");
    }
    patch_meta_strings(&mut [0u8; 400], &project.meta)?;
    project.rooms.iter().try_for_each(validate_room_for_save)
}

/// Eine offene Transaktion steht nur in der Nebendatei. Die Kopie der
/// Hauptdatei allein wäre dann unvollständig.
fn reject_open_journal(source: &Path) -> Result<()> {
    for suffix in ["-wal", "-journal"] {
        let mut name = source.as_os_str().to_owned();
        name.push(suffix);
        let Ok(content) = fs::read(&name) else {
            continue;
        };
        // Ein Journal mit genulltem Kopf ist abgeschlossen. DanBasic lässt es liegen.
        let finished = suffix == "-journal" && content.iter().take(8).all(|b| *b == 0);
        if !content.is_empty() && !finished {
            bail!(
                "{} vorhanden. Projekt in DanBasic schließen und erneut versuchen.",
                Path::new(&name).display()
            );
        }
    }
    Ok(())
}

fn patch_room_blob(blob: &mut [u8], room: &Room) -> Result<()> {
    if blob.len() < FB7_LEN {
        bail!(
            "{}: FB7 record is {} bytes, expected at least {FB7_LEN}",
            room.key,
            blob.len()
        );
    }
    validate_room_for_save(room)?;

    put_f64(blob, 592, room.indoor_temperature_c)?;
    put_f64(blob, 600, room.air_change_rate_per_h)?;
    put_f64(blob, 608, room.width_m)?;
    put_f64(blob, 616, room.length_m)?;
    put_f64(blob, 624, room.area_m2)?;
    put_f64(blob, 632, room.height_m)?;
    put_f64(blob, 640, room.volume_m3)?;

    for index in 0..10 {
        put_f64(blob, 648 + index * 8, room.u_values[index])?;
        put_f64(blob, 728 + index * 8, room.component_areas_m2[index])?;
        put_f64(blob, 808 + index * 8, room.component_losses_w[index])?;
    }
    put_f64(blob, 888, room.transmission_loss_w)?;
    put_f64(blob, 896, room.ventilation_loss_w)?;
    put_f64(blob, 904, room.heating_load_w)?;
    put_f64(blob, 912, room.specific_load_w_per_m2)?;
    put_f64(blob, 920, room.specific_load_w_per_m3)?;

    put_f64(blob, 928, room.supply_temperature_c)?;
    put_f64(blob, 936, room.return_temperature_c)?;
    put_f64(blob, 944, room.max_supply_temperature_c)?;
    put_f64(blob, 952, room.max_return_temperature_c)?;
    put_f64(blob, 968, room.radiator_count as f64)?;

    // The original recalculation updates the duplicated heat-load field at
    // 0x3c0 (960) only when its flag at 0x420 (1056) is exactly 1.  Mirror
    // that behaviour; otherwise leave the stored duplicate untouched.
    if blob[1056] == 1 {
        put_f64(blob, 960, room.heating_load_w)?;
    }

    // Only boolean-ish "Abzug" flags and the insulation class bytes are exposed
    // for editing.  The component enable bytes at 1034..1044 also carry
    // component-kind codes in the original, so they are intentionally preserved.
    blob[1044] = u8::from(room.deduct_outer_window_from_wall);
    blob[1045] = u8::from(room.deduct_roof_window_from_roof);
    blob[1046] = u8::from(room.deduct_outer_door_from_wall);
    blob[1047..1054].copy_from_slice(&room.insulation_classes);
    Ok(())
}

fn assert_copy_matches(project: &Project, reloaded: &Project) -> Result<()> {
    if project.rooms.len() != reloaded.rooms.len() {
        bail!(
            "validation failed: wrote {} rooms but re-read {}",
            project.rooms.len(),
            reloaded.rooms.len()
        );
    }
    compare_rooms(project, reloaded)?;
    if project.radiators != reloaded.radiators || project.floor_circuits != reloaded.floor_circuits
    {
        bail!("validation failed: radiator or floor circuit records differ");
    }
    if project.meta != reloaded.meta {
        bail!("validation failed: project metadata differs after save");
    }
    Ok(())
}

fn compare_rooms(project: &Project, reloaded: &Project) -> Result<()> {
    for (before, after) in project.rooms.iter().zip(&reloaded.rooms) {
        let fields = [
            (
                "indoor temperature",
                before.indoor_temperature_c,
                after.indoor_temperature_c,
            ),
            (
                "air change rate",
                before.air_change_rate_per_h,
                after.air_change_rate_per_h,
            ),
            ("width", before.width_m, after.width_m),
            ("length", before.length_m, after.length_m),
            ("height", before.height_m, after.height_m),
            (
                "supply temperature",
                before.supply_temperature_c,
                after.supply_temperature_c,
            ),
            (
                "return temperature",
                before.return_temperature_c,
                after.return_temperature_c,
            ),
            ("area", before.area_m2, after.area_m2),
            ("volume", before.volume_m3, after.volume_m3),
            (
                "transmission",
                before.transmission_loss_w,
                after.transmission_loss_w,
            ),
            (
                "ventilation",
                before.ventilation_loss_w,
                after.ventilation_loss_w,
            ),
            ("heating load", before.heating_load_w, after.heating_load_w),
            (
                "specific area load",
                before.specific_load_w_per_m2,
                after.specific_load_w_per_m2,
            ),
            (
                "specific volume load",
                before.specific_load_w_per_m3,
                after.specific_load_w_per_m3,
            ),
        ];
        compare_room_fields(before, fields)?;
        if before.u_values != after.u_values
            || before.component_areas_m2 != after.component_areas_m2
        {
            bail!(
                "validation failed for {}: U-values or areas differ",
                before.key
            );
        }
        for index in 0..10 {
            if (before.component_losses_w[index] - after.component_losses_w[index]).abs() > 1e-9 {
                bail!(
                    "validation failed for {}: component loss {index} differs",
                    before.key
                );
            }
        }
        if before.insulation_classes != after.insulation_classes
            || before.deduct_outer_window_from_wall != after.deduct_outer_window_from_wall
            || before.deduct_roof_window_from_roof != after.deduct_roof_window_from_roof
            || before.deduct_outer_door_from_wall != after.deduct_outer_door_from_wall
        {
            bail!("validation failed for {}: edit flags differ", before.key);
        }
    }
    Ok(())
}

fn compare_room_fields(before: &Room, fields: [(&str, f64, f64); 14]) -> Result<()> {
    for (name, left, right) in fields {
        if (left - right).abs() > 1e-9 * left.abs().max(1.0) {
            bail!(
                "validation failed for {}: {name} changed from {left} to {right}",
                before.key
            );
        }
    }
    Ok(())
}

/// Save an edited `Project` as a **new** SQLite file.
///
/// Safety properties:
/// - refuses to overwrite an existing destination (including `source_path`);
/// - never opens the source database read-write;
/// - writes a temporary sibling, commits one SQLite transaction, re-opens and
///   validates the copy, then renames it into place;
/// - only updates recovered fields.  Room identity/name, component-kind bytes,
///   HKD/FHK records, design temperatures (unless changed in the model) and
///   heating-system/optimizer result fields are not recalculated.
///
/// Call [`crate::calc::apply_recalculated`] before saving if room inputs such
/// as indoor temperature, air-change rate, U-values or component areas were
/// changed.
pub fn save_project_copy(project: &Project, destination: &Path) -> Result<()> {
    validate_for_save(project)?;
    let source = Path::new(&project.source_path);
    reject_open_journal(source)?;
    let source_canonical = fs::canonicalize(source)
        .with_context(|| format!("cannot resolve source project {}", source.display()))?;
    if destination.exists() {
        bail!(
            "refusing to overwrite existing file {}",
            destination.display()
        );
    }
    // Ohne Ordnerangabe entsteht die Datei im aktuellen Ordner.
    check_destination(destination, source_canonical)?;
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dest_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .context("destination file name is not valid UTF-8")?;
    let mut temp = None;
    for attempt in 0..100u32 {
        let candidate = parent.join(format!(
            ".{dest_name}.{}.{}.tmp",
            std::process::id(),
            attempt
        ));
        if !candidate.exists() {
            temp = Some(candidate);
            break;
        }
    }
    let temp = temp.ok_or_else(|| anyhow!("cannot allocate temporary file beside destination"))?;

    let result = (|| -> Result<()> {
        fs::copy(source, &temp)
            .with_context(|| format!("cannot copy project to {}", temp.display()))?;
        {
            let mut conn = crate::db::open_copy(&temp)?;
            let tx = conn.transaction()?;

            // Persist a possibly edited outdoor temperature in the first AGD
            // record (field offset 160, recovered in research/RE_FINDINGS.md).
            if let Some((raw_agd_key, mut agd)) = read_blobs(&tx, "AGD")?.into_iter().next() {
                put_f64(&mut agd, 160, project.meta.outdoor_temperature_c)?;
                patch_meta_strings(&mut agd, &project.meta)?;
                let changed = tx.execute(
                    "UPDATE AGD SET DATEN=? WHERE KEY=?",
                    params![agd, raw_agd_key],
                )?;
                if changed != 1 {
                    bail!("validation failed: AGD update changed {changed} rows");
                }
            }

            let original_fb7 = read_blobs(&tx, "FB7")?;
            let mut raw_by_clean = HashMap::new();
            for (raw_key, blob) in original_fb7 {
                raw_by_clean.insert(clean_key(&raw_key), (raw_key, blob));
            }
            write_rooms(project, &tx, raw_by_clean)?;
            tx.commit()?;
        }

        let reloaded = load_project(&temp)?;
        assert_copy_matches(project, &reloaded)?;
        fs::rename(&temp, destination)
            .with_context(|| format!("cannot publish edited copy {}", destination.display()))?;
        Ok(())
    })();

    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

fn check_destination(
    destination: &Path,
    source_canonical: std::path::PathBuf,
) -> Result<(), anyhow::Error> {
    let _: () = if let (Some(parent), Some(name)) = (destination.parent(), destination.file_name())
        && !parent.as_os_str().is_empty()
    {
        let failed = || format!("cannot create {}", parent.display());
        fs::create_dir_all(parent).with_context(failed)?;
        let target = fs::canonicalize(parent).with_context(failed)?.join(name);
        if target.to_string_lossy().to_lowercase()
            == source_canonical.to_string_lossy().to_lowercase()
        {
            bail!("refusing to overwrite the source project");
        }
    };
    Ok(())
}

fn write_rooms(
    project: &Project,
    tx: &rusqlite::Transaction<'_>,
    raw_by_clean: HashMap<String, (String, Vec<u8>)>,
) -> Result<(), anyhow::Error> {
    let _: () = for room in &project.rooms {
        let (raw_key, original_blob) = raw_by_clean
            .get(&room.key)
            .with_context(|| format!("FB7 record {} is missing from the copy", room.key))?;
        let mut blob = original_blob.clone();
        patch_room_blob(&mut blob, room)?;
        let changed = tx.execute("UPDATE FB7 SET DATEN=? WHERE KEY=?", params![blob, raw_key])?;
        if changed != 1 {
            bail!(
                "validation failed: updating room {} changed {changed} rows",
                room.key
            );
        }
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    type Aenderung = fn(&mut Project);

    /// Prüft den Vergleich nach dem Speichern mit je einem veränderten Feld.
    fn difference(change: Aenderung) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/sample1/ddb8.db3");
        let project = load_project(path).unwrap();
        let mut reloaded = project.clone();
        assert!(assert_copy_matches(&project, &reloaded).is_ok());
        change(&mut reloaded);
        assert_copy_matches(&project, &reloaded)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_copy_that_reads_back_differently_is_never_published() {
        let cases: [(Aenderung, &str); 8] = [
            (|p| p.rooms.truncate(10), "wrote 11 rooms but re-read 10"),
            (|p| p.rooms[0].area_m2 = 1.0, "area changed from 27.71 to 1"),
            (|p| p.rooms[0].u_values[3] = 9.0, "U-values or areas differ"),
            (
                |p| p.rooms[0].component_losses_w[3] += 0.001,
                "component loss 3 differs",
            ),
            (
                |p| p.rooms[0].insulation_classes[0] = 5,
                "edit flags differ",
            ),
            (|p| p.radiators[0].output_w = 1.0, "radiator or floor"),
            (|p| p.meta.date.clear(), "metadata differs"),
            (
                |p| p.rooms[2].deduct_roof_window_from_roof = true,
                "FB7010000003: edit flags differ",
            ),
        ];
        for (change, expected) in cases {
            let error = difference(change);
            assert!(error.contains(expected), "{error}");
        }
    }
}
