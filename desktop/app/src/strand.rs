//! Recovered SAD/STD strand records and their verified pressure identities.
//!
//! The full pressure-optimization/pump design is not reconstructed: the
//! supplied projects contain only one 344-byte SAD and one STD row, no pump
//! catalog/pressure-variant database, and several armature types remain
//! unported. This module decodes those records and verifies the three
//! identities demonstrated over all 10 records by `SUBAGENT_PUMP_TRACE.md`.

use std::path::Path;

use anyhow::{Context, Result, bail};
use rusqlite::Connection;

use crate::radiator::ffcc_round;

/// Coefficient shared by all ten SAD/STD records for `loss = k * mass²`.
pub const STRAND_LOSS_COEFFICIENT: f64 = 0.000_162_388_738_341;

/// Recovered DB8 `FUN_00460850`: `ffcc1(base + offset + factor*length)`.
pub fn pressure_460850(
    weighting_factor: f64,
    length_m: f64,
    base_pressure_mbar: f64,
    offset_pressure_mbar: f64,
) -> f64 {
    ffcc_round(
        base_pressure_mbar + offset_pressure_mbar + weighting_factor * length_m,
        1,
    )
}

/// Recovered DB8 `FUN_004607f0`: armature types0,2,3 keep the current pump
/// head; all other types replace it with `ffcc1(pressure*0.01)`. The stored
/// fixture values follow a different path, so this helper is present only as
/// a pure, directly tested building block.
pub fn pump_head_4607f0(current_value: f64, armature_type: i32, pressure_mbar: f64) -> f64 {
    match armature_type {
        0 | 2 | 3 => current_value,
        _ => ffcc_round(pressure_mbar * 0.01, 1),
    }
}

/// One decoded 344-byte SAD (strand design) or STD (strand) record.
#[derive(Clone, Debug, PartialEq)]
pub struct StrandRecord {
    pub table: &'static str,
    pub key: String,
    pub flow_temperature_c: f64,
    pub return_temperature_c: f64,
    pub load_w: f64,
    pub mass_flow_kg_h: f64,
    pub volume_flow_l_per_h: f64,
    pub length_m: f64,
    pub base_pressure_mbar: f64,
    pub offset_pressure_mbar: f64,
    pub stored_pressure_mbar: f64,
    pub density_kg_per_m3: f64,
    pub heat_capacity_kj_per_kg_k: f64,
    pub constant_98: f64,
    pub loss_mbar: f64,
    pub setpoint_mbar: f64,
    pub constant_c0: f64,
    pub stored_pump_head_m: f64,
    pub descriptor: String,
    pub setpoint_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrandChecks {
    pub expected_pressure_mbar: f64,
    pub pressure_match: bool,
    pub expected_loss_mbar: f64,
    pub loss_match: bool,
    pub expected_pump_head_m: f64,
    pub pump_head_match: bool,
    pub expected_volume_flow_l_per_h: Option<f64>,
    pub volume_flow_match: bool,
}

impl StrandRecord {
    /// `FUN_00460850`: `ffcc1(base + offset + factor * length)`.
    pub fn expected_pressure_mbar(&self, weighting_factor: f64) -> f64 {
        pressure_460850(
            weighting_factor,
            self.length_m,
            self.base_pressure_mbar,
            self.offset_pressure_mbar,
        )
    }

    /// Beobachtete Armatur: m in kg/h, rho in kg/m³, kv in m³/h, Ergebnis in mbar.
    /// Bei anderem Armaturtyp zuerst den Bedeutungsnachweis für 0xc0 führen.
    pub fn expected_loss_mbar(&self) -> f64 {
        // Nachkommastellen des bisherigen V1-Beiwerts für den Ausgabeabgleich erhalten.
        let k = 1.0 / (self.density_kg_per_m3 * self.constant_c0.powi(2));
        let coefficient = ffcc_round(k, 15);
        coefficient * self.mass_flow_kg_h * self.mass_flow_kg_h
    }

    /// Recovered identity `(10 + loss + setpoint) / 100`, interpreted as pump
    /// head in metres. Other write paths/modes exist in the original; this
    /// identity covers exactly the stored records supplied here.
    pub fn expected_pump_head_m(&self) -> f64 {
        (10.0 + self.loss_mbar + self.setpoint_mbar) / 100.0
    }

    /// Stored volume flow is mass/density*1000 in all ten records.
    pub fn expected_volume_flow_l_per_h(&self) -> Option<f64> {
        if self.density_kg_per_m3 > 0.0 && self.mass_flow_kg_h > 0.0 {
            Some(self.mass_flow_kg_h / self.density_kg_per_m3 * 1000.0)
        } else {
            None
        }
    }

    pub fn checks(&self, weighting_factor: f64) -> StrandChecks {
        let expected_pressure_mbar = self.expected_pressure_mbar(weighting_factor);
        let expected_loss_mbar = self.expected_loss_mbar();
        let expected_pump_head_m = self.expected_pump_head_m();
        let expected_volume_flow_l_per_h = self.expected_volume_flow_l_per_h();
        StrandChecks {
            expected_pressure_mbar,
            pressure_match: close(self.stored_pressure_mbar, expected_pressure_mbar),
            expected_loss_mbar,
            loss_match: close(self.loss_mbar, expected_loss_mbar),
            expected_pump_head_m,
            pump_head_match: close(self.stored_pump_head_m, expected_pump_head_m),
            expected_volume_flow_l_per_h,
            volume_flow_match: expected_volume_flow_l_per_h
                .is_some_and(|expected| close(self.volume_flow_l_per_h, expected)),
        }
    }
}

fn close(stored: f64, recomputed: f64) -> bool {
    (stored - recomputed).abs() <= 1.0e-9 * stored.abs().max(recomputed.abs()).max(1.0)
}

fn f64_at(blob: &[u8], offset: usize) -> Result<f64> {
    let bytes: [u8; 8] = blob
        .get(offset..offset + 8)
        .with_context(|| format!("strand record too short for double at {offset}"))?
        .try_into()
        .expect("slice length checked");
    Ok(f64::from_le_bytes(bytes))
}

fn first_ascii_run(bytes: &[u8]) -> String {
    let Some(start) = bytes.iter().position(|&byte| byte != 0) else {
        return String::new();
    };
    let tail = &bytes[start..];
    let end = tail
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(tail.len());
    String::from_utf8_lossy(&tail[..end]).to_string()
}

fn open_readonly(path: &Path) -> Result<Connection> {
    if !path.is_file() {
        bail!("project database not found: {}", path.display());
    }
    crate::db::open_readonly(path)
        .with_context(|| format!("cannot open project read-only: {}", path.display()))
}

/// Read the project pressure weighting factor from `AGD` offset176.
pub fn load_pressure_weighting_factor(project_path: &Path) -> Result<f64> {
    let connection = open_readonly(project_path)?;
    let blob: Vec<u8> = connection
        .query_row(
            "SELECT DATEN FROM \"AGD\" ORDER BY KEY LIMIT 1",
            [],
            |row| row.get(0),
        )
        .context("AGD record missing")?;
    f64_at(&blob, 176)
}

/// Decode SAD or STD rows from a project database read-only.
pub fn load_strand_records(project_path: &Path, table: &str) -> Result<Vec<StrandRecord>> {
    if table != "SAD" && table != "STD" {
        bail!("unsupported strand table {table:?}");
    }
    let connection = open_readonly(project_path)?;
    let mut statement =
        connection.prepare(&format!("SELECT KEY, DATEN FROM \"{table}\" ORDER BY KEY"))?;
    let mut rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut result = Vec::new();
    for row in &mut rows {
        let (key, blob) = row?;
        if blob.len() < 344 {
            bail!(
                "{table} record {key} is {} bytes, expected at least344",
                blob.len()
            );
        }
        for offset in [0x88, 0xc0] {
            let value = f64_at(&blob, offset)?;
            if !value.is_finite() || value <= 0.0 {
                bail!("{table} {key}: Dichte oder Durchflusskennwert ungültig");
            }
        }
        result.push(StrandRecord {
            table: if table == "SAD" { "SAD" } else { "STD" },
            key: key.trim_end_matches('\0').to_string(),
            flow_temperature_c: f64_at(&blob, 0x40)?,
            return_temperature_c: f64_at(&blob, 0x48)?,
            load_w: f64_at(&blob, 0x50)?,
            mass_flow_kg_h: f64_at(&blob, 0x58)?,
            volume_flow_l_per_h: f64_at(&blob, 0x60)?,
            length_m: f64_at(&blob, 0x68)?,
            base_pressure_mbar: f64_at(&blob, 0x70)?,
            offset_pressure_mbar: f64_at(&blob, 0x78)?,
            stored_pressure_mbar: f64_at(&blob, 0x80)?,
            density_kg_per_m3: f64_at(&blob, 0x88)?,
            heat_capacity_kj_per_kg_k: f64_at(&blob, 0x90)?,
            constant_98: f64_at(&blob, 0x98)?,
            loss_mbar: f64_at(&blob, 0xa8)?,
            setpoint_mbar: f64_at(&blob, 0xb0)?,
            constant_c0: f64_at(&blob, 0xc0)?,
            stored_pump_head_m: f64_at(&blob, 0xc8)?,
            descriptor: first_ascii_run(&blob[0xd8..0x104]),
            setpoint_label: first_ascii_run(&blob[0x104..0x158]),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn strand_identities_hold_for_all_ten_records_and_sample2_variant() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let mut total = 0usize;
        for sample in 1..=5 {
            let path = root.join(format!("sample{sample}/ddb8.db3"));
            let factor = load_pressure_weighting_factor(&path).unwrap();
            assert_eq!(factor, 0.75);
            let mut sample_records = 0usize;
            for table in ["SAD", "STD"] {
                let records = load_strand_records(&path, table).unwrap();
                assert_eq!(records.len(), 1);
                for record in records {
                    let checks = record.checks(factor);
                    assert!(checks.pressure_match, "{} {table}", record.key);
                    assert!(checks.loss_match, "{} {table}", record.key);
                    assert!(checks.pump_head_match, "{} {table}", record.key);
                    assert!(checks.volume_flow_match, "{} {table}", record.key);
                    if sample == 2 && table == "SAD" {
                        assert_eq!(record.setpoint_mbar, 100.0);
                        assert_eq!(record.setpoint_label, "Festwert 100mbar");
                        assert!((record.stored_pump_head_m - 1.105_331_693_2).abs() < 1.0e-10);
                    }
                    total += 1;
                    sample_records += 1;
                }
            }
            assert_eq!(sample_records, 2);
        }
        assert_eq!(total, 10);
    }

    #[test]
    fn pressure_and_pump_helpers_match_recovered_branches() {
        assert_eq!(pressure_460850(0.75, 30.0, 50.0, 0.0), 72.5);
        assert_eq!(pressure_460850(0.75, 0.0, 50.0, 0.0), 50.0);
        for armature_type in [0, 2, 3] {
            assert_eq!(pump_head_4607f0(0.725, armature_type, 72.5), 0.725);
        }
        for armature_type in [-1, 1, 4, 8] {
            assert_eq!(pump_head_4607f0(0.725, armature_type, 72.5), 0.7);
            assert_eq!(pump_head_4607f0(0.725, armature_type, 84.96), 0.8);
        }
    }
}
