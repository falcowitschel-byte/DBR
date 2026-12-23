//! Read-only inspection of the installed DB8vdi radiator catalog.
//!
//! The structural inventory reports table names, row counts and blob sizes;
//! the optional label pass decodes CP1252 labels from tables `1000` and
//! `1100`. `load_vdi_radiator_rows` additionally pairs tables `7000`/`7102`
//! and exposes the construction group/type, mode, correction and heating
//! performance fields used by the catalog-backed heating-output path.

use std::path::Path;

use anyhow::{Context, Result, bail};
use encoding_rs::WINDOWS_1252;
use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct CatalogTable {
    pub name: String,
    pub rows: u64,
    pub min_blob_bytes: usize,
    pub max_blob_bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct CatalogInventory {
    pub path: String,
    pub total_tables: usize,
    pub total_rows: u64,
    pub tables: Vec<CatalogTable>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<CatalogLabel>,
}

#[derive(Debug, Serialize)]
pub struct CatalogLabel {
    pub key: String,
    pub strings: Vec<String>,
}

/// One radiator body/performance pair reconstructed from the installed
/// DB8vdi tables `7000` and `7102`. The 2022-01 VDI 3805 Part 6 standard names
/// the two performance values used by the heating calculation: field 3 is the
/// standard heating output at 75/65/20 °C (per 1000 mm reference length) and
/// field 4 is the heating exponent.
#[derive(Clone, Debug, PartialEq)]
pub struct VdiRadiatorRow {
    pub body_key: String,
    /// Baulängen aus 7101. Der alte kleine Testkatalog hat keine 7101-Tabelle.
    pub lengths_mm: Option<Vec<f64>>,
    pub performance_key: String,
    /// First nine key digits of table7000 (the construction group stored in
    /// `HKD[252:261]`).
    pub construction_group_code: String,
    /// VDI700 field6 construction type at blob offset225.
    pub construction_type_code: String,
    /// VDI700 field8 performance-unit mode at byte267 (`M` per metre,
    /// `S` per section, `A` absolute, `E` electric).
    pub mode: char,
    pub height_mm: f64,
    pub thickness_mm: f64,
    /// VDI700 field9 section length (`a350.p4`).
    pub section_length_mm: f64,
    /// VDI700 field10 differential length (`a350.p5`).
    pub differential_length_mm: f64,
    /// VDI700 field11 blind length (`a350.p6`).
    pub blind_length_mm: f64,
    /// VDI700 field12 blind-length output reduction percent (`a350.p7`).
    pub blind_output_reduction_percent: f64,
    pub norm_heat_output_w: f64,
    pub heating_exponent: f64,
}

impl VdiRadiatorRow {
    pub fn matches_radiator(&self, radiator: &crate::model::Radiator) -> bool {
        self.construction_group_code == radiator.construction_group_code
            && self.construction_type_code == radiator.construction_type_code
            && self.height_mm == radiator.height_mm
            && self.thickness_mm == radiator.thickness_mm
            && self
                .lengths_mm
                .as_ref()
                .is_none_or(|lengths| lengths.contains(&radiator.length_mm))
    }
}

fn f64_le_at(blob: &[u8], offset: usize) -> Result<f64> {
    let bytes: [u8; 8] = blob
        .get(offset..offset + 8)
        .and_then(|slice| slice.try_into().ok())
        .with_context(|| format!("catalog record too short for f64 at offset {offset}"))?;
    Ok(f64::from_le_bytes(bytes))
}

fn read_key_blobs(connection: &Connection, table: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut statement = connection.prepare(&format!(
        "SELECT KEY, DATEN FROM {} ORDER BY KEY",
        quoted(table)
    ))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(key, blob)| (key.trim_end_matches('\0').to_owned(), blob))
        .collect())
}

fn cstr_ascii_at(blob: &[u8], offset: usize, max_len: usize) -> Result<String> {
    let bytes = blob
        .get(offset..offset + max_len)
        .with_context(|| format!("catalog record too short for text at offset {offset}"))?;
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    let text = std::str::from_utf8(&bytes[..end])
        .with_context(|| format!("catalog text at offset {offset} is not ASCII/UTF-8"))?;
    Ok(text.trim().to_owned())
}

/// Read the radiator body and performance rows from DB8vdi without modifying
/// the installed catalog. Tables `7000` and `7102` each contain 1,940 rows;
/// their keys share the same body suffix in the same order.
pub fn load_vdi_radiator_rows(path: &Path) -> Result<Vec<VdiRadiatorRow>> {
    if !path.is_file() {
        bail!("catalog database not found: {}", path.display());
    }
    let connection = crate::db::open_readonly(path)
        .with_context(|| format!("cannot open catalog read-only: {}", path.display()))?;
    let has_lengths: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='7101')",
        [],
        |r| r.get(0),
    )?;
    let mut lengths = std::collections::BTreeMap::<String, Vec<f64>>::new();
    if has_lengths {
        for (key, blob) in read_key_blobs(&connection, "7101")? {
            let suffix = key
                .strip_prefix("7101")
                .and_then(|k| k.get(..14))
                .context("Ungültiger 7101-Schlüssel")?;
            lengths
                .entry(suffix.to_owned())
                .or_default()
                .push(f64_le_at(&blob, 32)?);
        }
    }
    let bodies = read_key_blobs(&connection, "7000")?;
    let data = read_key_blobs(&connection, "7102")?;
    if bodies.len() != data.len() {
        bail!(
            "radiator catalog table mismatch: 7000 has {} rows, 7102 has {}",
            bodies.len(),
            data.len()
        );
    }
    let mut rows = Vec::with_capacity(bodies.len());
    for ((body_key, body_blob), (performance_key, performance_blob)) in bodies.into_iter().zip(data)
    {
        let body_suffix = body_key
            .strip_prefix("7000")
            .with_context(|| format!("unexpected radiator body key {body_key:?} in table 7000"))?;
        let performance_suffix = performance_key.strip_prefix("7102").with_context(|| {
            format!("unexpected performance key {performance_key:?} in table 7102")
        })?;
        if !performance_suffix.starts_with(body_suffix) {
            bail!("radiator catalog key alignment failed: {body_key:?} vs {performance_key:?}");
        }
        let construction_group_code = body_suffix
            .get(..9)
            .with_context(|| format!("radiator body key {body_key:?} is too short"))?
            .to_owned();
        let mode = *body_blob
            .get(267)
            .context("radiator body record is too short for the performance-unit mode byte")?
            as char;
        let lengths_mm = if has_lengths {
            Some(
                lengths
                    .remove(body_suffix)
                    .context("Baulängenzuordnung fehlt")?,
            )
        } else {
            None
        };
        rows.push(VdiRadiatorRow {
            lengths_mm,
            body_key,
            performance_key,
            construction_group_code,
            construction_type_code: cstr_ascii_at(&body_blob, 225, 20)?,
            mode,
            height_mm: f64_le_at(&body_blob, 32)?,
            thickness_mm: f64_le_at(&body_blob, 40)?,
            section_length_mm: f64_le_at(&body_blob, 48)?,
            differential_length_mm: f64_le_at(&body_blob, 56)?,
            blind_length_mm: f64_le_at(&body_blob, 64)?,
            blind_output_reduction_percent: f64_le_at(&body_blob, 72)?,
            norm_heat_output_w: f64_le_at(&performance_blob, 32)?,
            heating_exponent: f64_le_at(&performance_blob, 40)?,
        });
    }
    if !lengths.is_empty() {
        bail!("Verwaiste Baulängen ohne Katalogartikel");
    }
    Ok(rows)
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn inspect_catalog(path: &Path) -> Result<CatalogInventory> {
    inspect_catalog_impl(path, false)
}

/// Same read-only structural inventory as [`inspect_catalog`], plus decoded
/// label strings for tables `1000` and `1100`.
pub fn inspect_catalog_with_labels(path: &Path) -> Result<CatalogInventory> {
    inspect_catalog_impl(path, true)
}

fn inspect_catalog_impl(path: &Path, include_labels: bool) -> Result<CatalogInventory> {
    if !path.is_file() {
        bail!("catalog database not found: {}", path.display());
    }
    let connection = crate::db::open_readonly(path)
        .with_context(|| format!("cannot open catalog read-only: {}", path.display()))?;
    let mut names_statement =
        connection.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
    let names = names_statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut tables = Vec::with_capacity(names.len());
    let mut labels = Vec::new();
    let mut total_rows = 0u64;
    for name in names {
        let table = quoted(&name);
        let rows: i64 =
            connection.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })?;
        let rows = rows.max(0) as u64;
        let mut lengths_statement =
            connection.prepare(&format!("SELECT COALESCE(LENGTH(DATEN), 0) FROM {table}"))?;
        let lengths = lengths_statement
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let min_blob_bytes = lengths.iter().min().copied().unwrap_or(0).max(0) as usize;
        let max_blob_bytes = lengths.iter().max().copied().unwrap_or(0).max(0) as usize;
        if include_labels && (name == "1000" || name == "1100") {
            let mut statement =
                connection.prepare(&format!("SELECT KEY, DATEN FROM {table} ORDER BY KEY"))?;
            let rows = statement.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
            })?;
            for row in rows {
                let (key, blob) = row?;
                labels.push(CatalogLabel {
                    key: key.trim_end_matches('\0').to_owned(),
                    strings: label_strings(blob.as_deref().unwrap_or(&[])),
                });
            }
        }
        total_rows += rows;
        tables.push(CatalogTable {
            name,
            rows,
            min_blob_bytes,
            max_blob_bytes,
        });
    }
    Ok(CatalogInventory {
        path: path.display().to_string(),
        total_tables: tables.len(),
        total_rows,
        tables,
        labels,
    })
}

fn label_strings(blob: &[u8]) -> Vec<String> {
    let allowed = |byte: u8| (0x20..=0x7e).contains(&byte) || byte >= 0x80;
    let mut strings = Vec::new();
    let mut start = None;
    for (index, &byte) in blob.iter().enumerate() {
        if allowed(byte) {
            start.get_or_insert(index);
        } else if let Some(first) = start.take()
            && index - first >= 4
        {
            let text = WINDOWS_1252.decode(&blob[first..index]).0;
            strings.push(text.trim().to_owned());
        }
    }
    if let Some(first) = start
        && blob.len() - first >= 4
    {
        let text = WINDOWS_1252.decode(&blob[first..]).0;
        strings.push(text.trim().to_owned());
    }
    strings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stamm;

    const VDI: &str = "DB8vdi.db3";

    #[test]
    fn installed_catalog_structure_matches_read_only_inventory() {
        let Some(path) = stamm(VDI) else { return };
        let path = path.as_path();
        let inventory = inspect_catalog(path).expect("inspect installed catalog");
        assert_eq!(inventory.total_tables, 17);
        assert_eq!(inventory.total_rows, 60_188);
        let names: Vec<&str> = inventory
            .tables
            .iter()
            .map(|table| table.name.as_str())
            .collect();
        assert_eq!(names.first(), Some(&"0100"));
        let table_7111 = inventory
            .tables
            .iter()
            .find(|table| table.name == "7111")
            .expect("7111 table");
        assert_eq!(table_7111.rows, 31_938);
        assert_eq!(table_7111.min_blob_bytes, 48);
        assert_eq!(table_7111.max_blob_bytes, 48);

        let with_labels = inspect_catalog_with_labels(path).expect("inspect labels");
        assert_eq!(with_labels.labels.len(), 25);
        let category = with_labels
            .labels
            .iter()
            .find(|label| label.key == "1000001001")
            .expect("first category");
        assert_eq!(category.strings, vec!["1000001001", "001Flachheizkörper"]);
        let wall = with_labels
            .labels
            .iter()
            .find(|label| label.key == "1100001005003")
            .expect("last construction type");
        assert_eq!(
            wall.strings,
            vec!["1100001005003", "001Heizwand vertikal profiliert"]
        );
        let radiators = load_vdi_radiator_rows(path).expect("read radiator rows");
        assert_eq!(radiators.len(), 1940);
        let first = &radiators[0];
        assert_eq!(first.body_key, "700000100100100001");
        assert_eq!(first.performance_key, "71020010010010000100001");
        assert_eq!(first.height_mm, 300.0);
        assert_eq!(first.thickness_mm, 70.0);
        assert_eq!(first.norm_heat_output_w, 496.0);
        assert_eq!(first.heating_exponent, 1.324);
        assert_eq!(first.construction_group_code, "001001001");
        assert_eq!(first.construction_type_code, "11");
        assert_eq!(first.mode, 'M');
        assert_eq!(first.section_length_mm, 0.0);
        assert_eq!(first.differential_length_mm, 0.0);
        assert_eq!(first.blind_length_mm, 0.0);
        assert_eq!(first.blind_output_reduction_percent, 0.0);
        let matched = radiators
            .iter()
            .find(|row| row.height_mm == 600.0 && row.thickness_mm == 102.0)
            .expect("sample1 body dimensions");
        assert_eq!(matched.norm_heat_output_w, 1713.0);
        assert_eq!(matched.heating_exponent, 1.327);
        assert_eq!(matched.construction_type_code, "22");
        assert_eq!(radiators.iter().filter(|row| row.mode == 'M').count(), 216);
        assert_eq!(radiators.iter().filter(|row| row.mode == 'S').count(), 228);
        assert_eq!(radiators.iter().filter(|row| row.mode == 'A').count(), 1482);
        assert_eq!(
            radiators
                .iter()
                .filter(|row| !matches!(row.mode, 'M' | 'S' | 'A' | 'E'))
                .count(),
            14
        );
        assert_eq!(
            radiators
                .iter()
                .filter(|row| row.construction_group_code == "001001001")
                .count(),
            20
        );
    }
}
