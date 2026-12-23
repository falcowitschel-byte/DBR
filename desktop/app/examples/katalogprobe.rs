//! Prüft die tatsächlich von DBR auswählbaren Artikel ohne Projektänderungen.
#![forbid(unsafe_code)]
use anyhow::{Context, Result};
use danbasic8::{
    catalog::{VdiRadiatorRow, load_vdi_radiator_rows},
    model::Radiator,
    radiator::{VdiRadiatorHeatingInput, vdi_radiator_heating_output_w},
};
use serde_json::json;
use std::path::PathBuf;

fn leistung(row: &VdiRadiatorRow, length_mm: f64, tv: f64, tr: f64) -> Option<f64> {
    vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
        mode: row.mode,
        norm_heat_output_w: row.norm_heat_output_w,
        heating_exponent: row.heating_exponent,
        length_mm,
        section_length_mm: row.section_length_mm,
        differential_length_mm: row.differential_length_mm,
        blind_length_mm: row.blind_length_mm,
        blind_output_reduction_percent: row.blind_output_reduction_percent,
        flow_temperature_c: tv,
        return_temperature_c: tr,
        room_temperature_c: 20.0,
        deduction_percent: 0.0,
    })
}

fn main() -> Result<()> {
    let path = PathBuf::from(std::env::args_os().nth(1).context("Katalogpfad fehlt")?);
    let rows = load_vdi_radiator_rows(&path)?;
    let mut result = Vec::new();
    for row in &rows {
        for &length_mm in row.lengths_mm.as_ref().context("7101 fehlt")? {
            let item = Radiator {
                construction_group_code: row.construction_group_code.clone(),
                construction_type_code: row.construction_type_code.clone(),
                height_mm: row.height_mm,
                thickness_mm: row.thickness_mm,
                length_mm,
                ..Default::default()
            };
            let count = rows.iter().filter(|r| r.matches_radiator(&item)).count();
            let valid = count == 1
                && length_mm > 0.0
                && matches!(row.mode, 'A' | 'M' | 'S')
                && (row.mode != 'S' || row.section_length_mm > 0.0)
                && row.blind_length_mm >= 0.0
                && (0.0..=100.0).contains(&row.blind_output_reduction_percent)
                && row.norm_heat_output_w > 0.0
                && row.heating_exponent > 0.0;
            let powers = valid.then(|| {
                [
                    leistung(row, length_mm, 75.0, 65.0),
                    leistung(row, length_mm, 55.0, 45.0),
                ]
            });
            result.push(json!([row.body_key, length_mm, count, powers]));
        }
    }
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    Ok(())
}
