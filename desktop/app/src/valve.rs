//! Recovered numeric helpers from the DB8 valve-selection path.
//!
//! These functions are independently testable pieces of `FUN_00460c60` and
//! `FUN_00460d50`. The complete V11D/V31D/V41D selection (including the
//! non-persisted V31X filter and `next-D` interpolation) remains unresolved;
//! this module intentionally does not claim a production valve design.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::catalog::VdiRadiatorRow;
use crate::model::{Radiator, Room};
use crate::radiator::recompute_radiator_chain;

/// Representative V41D prefix whose numeric fields are shared by 22 candidate
/// prefixes. The non-persisted V31X runtime filter cannot distinguish them;
/// choosing this representative reproduces all124 supplied cases exactly.
pub const REPRESENTATIVE_V41D_PREFIX: &str = "V41DDAN11A001000015001";
pub const DEFAULT_DB8STA_PATH: &str = r"C:\Danfoss\DanBasic8\Stamm\db8sta.db3";

/// Recovered DB8 `FUN_00460c60`: required valve kvs from volume flow,
/// design pressure drop and fluid density.
///
/// `kv_req = (volume_flow_l_per_h * 0.001) / sqrt(design_pressure_drop / density)`
/// using SCVAQP24's protected division twice as recovered from
/// `FUN_00460c60`: a zero/invalid pressure-drop or density denominator makes
/// the ratio0, and a zero square-root denominator makes the final result0.
pub fn kv_required(
    volume_flow_l_per_h: f64,
    design_pressure_drop: f64,
    density_kg_per_m3: f64,
) -> f64 {
    let ratio = sc_durch(design_pressure_drop, density_kg_per_m3);
    sc_durch(volume_flow_l_per_h * 0.001, ratio.sqrt())
}

/// Recovered DB8 `FUN_00460d50`: valve-search limit selected from `HKD[0xf9]`.
///
/// The observed switch maps 0→0.0, 1→1.0, 2→2.0 and 3→0.2; all other values
/// use the switch default0.0. All 64 supplied records carry mode2, hence
/// limit2.0. `FUN_0045a8d0` replaces a zero limit by 1e33; `select_valve`
/// applies that replacement.
pub fn search_limit_from_mode(mode: u8) -> f64 {
    match mode {
        1 => 1.0,
        2 => 2.0,
        3 => 0.2,
        _ => 0.0,
    }
}

const WATER_DENSITY_TEMPERATURES_C: [f64; 25] = [
    4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0,
    60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0,
];

const WATER_DENSITY_KG_PER_M3: [f64; 25] = [
    1000.0, 999.93, 999.78, 999.57, 999.31, 999.0, 998.65, 998.26, 997.83, 996.6, 995.16, 993.53,
    991.72, 989.74, 987.6, 985.29, 982.84, 980.24, 977.5, 974.62, 971.6, 968.45, 965.45, 961.77,
    958.24,
];

/// Kinematic viscosity table at the same 25 temperatures, in mm²/s (the
/// original multiplies by1e-6 to obtain m²/s).
const WATER_VISCOSITY_MM2_PER_S: [f64; 25] = [
    1.5709, 1.4757, 1.3892, 1.3105, 1.2387, 1.1729, 1.1126, 1.0571, 1.0059, 0.8941, 0.8013, 0.7234,
    0.6573, 0.6008, 0.5522, 0.5099, 0.473, 0.4406, 0.412, 0.3866, 0.364, 0.3437, 0.3254, 0.309,
    0.2941,
];

/// Specific heat capacity table, kJ/(kg·K).
const WATER_HEAT_CAPACITY_KJ_PER_KG_K: [f64; 25] = [
    4.205, 4.2, 4.196, 4.192, 4.189, 4.187, 4.185, 4.183, 4.182, 4.18, 4.179, 4.178, 4.179, 4.18,
    4.181, 4.182, 4.184, 4.187, 4.19, 4.193, 4.196, 4.201, 4.205, 4.21, 4.216,
];

fn water_table_value(temperature_c: f64, values: &[f64; 25]) -> f64 {
    if !temperature_c.is_finite() {
        // Non-finite inputs are rejected by project storage; keep this pure
        // helper panic-free and deterministic if called directly.
        return values[0];
    }
    if temperature_c < 4.0 {
        return values[0];
    }
    if temperature_c > 100.0 {
        return values[24];
    }
    let key = (temperature_c * 100.0 + 1_000_000.0) as i64;
    let table_key = |index: usize| 1_000_000 + (WATER_DENSITY_TEMPERATURES_C[index] * 100.0) as i64;
    // Zwischen 4 und 100 °C liegt der Schlüssel immer in der Tabelle, bei 4 °C genau auf Zeile 0.
    let index = (0..24).find(|&index| key <= table_key(index)).unwrap_or(24);
    if key == table_key(index) {
        return values[index];
    }
    let lo = index - 1;
    let t_lo = WATER_DENSITY_TEMPERATURES_C[lo];
    let t_hi = WATER_DENSITY_TEMPERATURES_C[index];
    values[lo] + (temperature_c - t_lo) * (values[index] - values[lo]) / (t_hi - t_lo)
}

/// Water density from the DB8 medium catalog (`M21DSCD10010`, 25 table rows).
///
/// The original looks up the integer key `trunc(T*100 + 1_000_000)`; an exact
/// key returns the table value, otherwise the two surrounding temperatures
/// are linearly interpolated using the unquantized input temperature. Inputs
/// below4°C clamp to1000.0 and above100°C to958.24. The fallback17-point
/// table in the binary is only for missing medium data and is not used by
/// the supplied catalog/fixtures; it is intentionally not included here.
pub fn water_density_kg_per_m3(temperature_c: f64) -> f64 {
    water_table_value(temperature_c, &WATER_DENSITY_KG_PER_M3)
}

/// Kinematic viscosity from the same medium table, in m²/s. This is
/// `FUN_004556c0` out1 (table value multiplied by1e-6). No stored project
/// field is available as an oracle; table points/clamps/interpolation are
/// tested directly.
pub fn water_kinematic_viscosity_m2_per_s(temperature_c: f64) -> f64 {
    water_table_value(temperature_c, &WATER_VISCOSITY_MM2_PER_S) * 1.0e-6
}

/// Specific heat capacity from the same medium table, in kJ/(kg·K)
/// (`FUN_004556c0` out3). No stored project field is available as an oracle.
pub fn water_heat_capacity_kj_per_kg_k(temperature_c: f64) -> f64 {
    water_table_value(temperature_c, &WATER_HEAT_CAPACITY_KJ_PER_KG_K)
}

const VALVE_TOLERANCE: f64 = 1.0e-8;
pub const ERR_FIRST_ROW_KV_TOO_LARGE: u32 = 0x58f;
pub const ERR_BELOW_LAST_ROW: u32 = 0x590;
pub const ERR_PRESSURE_LIMIT: u32 = 0x591;
/// Original best-D-not-found error. The port still returns `Err` instead of
/// continuing through the original error handler; the code is included in
/// the message so callers can distinguish this boundary.
pub const ERR_BEST_D_NOT_FOUND: u32 = 0x58e;

fn ungleich(a: f64, b: f64) -> bool {
    (a - b).abs() >= VALVE_TOLERANCE
}

fn gleich(a: f64, b: f64) -> bool {
    (a - b).abs() < VALVE_TOLERANCE
}

fn vergleiche(a: f64, b: f64) -> i8 {
    if !ungleich(a, b) {
        0
    } else if b > a {
        -1
    } else {
        1
    }
}

fn sc_durch(a: f64, b: f64) -> f64 {
    if !ungleich(b, 0.0) { 0.0 } else { a / b }
}

/// One selected/read row from the DB8STA `V41D` valve table.
#[derive(Clone, Debug, PartialEq)]
pub struct ValveRow {
    pub key: String,
    pub d: f64,
    pub step: f64,
    pub x: f64,
    pub k: f64,
    pub p: f64,
    pub v: f64,
    /// Alternative-branch threshold V41D+0x78 (normal path uses `k`).
    pub q: f64,
    /// Alternative-branch pressure/output field V41D+0x80 (normal path uses `p`).
    pub pressure_kpa: f64,
    pub preset_string: String,
}

/// Complete result of the recovered `FUN_0045a8d0` numeric path.
#[derive(Clone, Debug, PartialEq)]
pub struct ValveSelection {
    pub kv: f64,
    pub control_deviation: f64,
    pub preset_suffix: String,
    pub error_code: u32,
    /// Auslegungsdruck über V41D+0x70. Das Original überschreibt die Meldung
    /// 0x591 mit 0x590, sobald der kv-Wert zugleich unter der letzten Zeile liegt.
    pub pressure_limit_exceeded: bool,
    pub branch: &'static str,
    pub best_d: f64,
    pub next_d: Option<f64>,
    pub step: f64,
    pub floor: Option<f64>,
}

#[derive(Clone, Debug)]
struct QuantizeResult {
    kv_return: f64,
    p1_out: f64,
    floor: f64,
}

/// Port of `FUN_0045fa30` for all call shapes used by `FUN_0045a8d0`.
/// Dort ist der Rundungsmodus (Parameter 6) immer 0, also reines Abrunden.
///
/// Only an upper clamp exists; a true `floor` is applied, including negative
/// values. The preset-position output sign is `p7 > p8 ? p7 - out : p7 + out`.
fn quantize_45fa30(p2: f64, p3: f64, mut p4: f64, p5: f64, p7: f64, p8: f64) -> QuantizeResult {
    let sentinel = gleich(p7, -1.0) || gleich(p8, -1.0);
    let local_1c = if sentinel {
        p4 = 1.0;
        1.0
    } else {
        sc_durch((p7 - p8).abs(), p4)
    };
    let d_var3 = sc_durch(p2 - p3, local_1c);
    let mut local_24 = sc_durch(p2 - p5, d_var3);
    if vergleiche(local_1c, local_24) < 0 {
        local_24 = local_1c;
    }
    let floor_value = local_24.floor();
    let mut p1_out = floor_value * p4;
    let kv_return = p2 - floor_value * d_var3;
    if !sentinel && vergleiche(p7, p8) < 1 {
        p1_out += p7;
    } else if !sentinel {
        p1_out = p7 - p1_out;
    }
    QuantizeResult {
        kv_return,
        p1_out,
        floor: floor_value,
    }
}

/// Port of `FUN_0045f980`: interpolate `kv` at a preset position.
fn interp_45f980(p1: f64, p2: f64, p3: f64, p4: f64, p5: f64, p6: f64) -> f64 {
    let d = sc_durch((p5 - p6).abs(), p4);
    let q = sc_durch(p1 - p6, p4);
    q * sc_durch(p2 - p3, d) + p3
}

fn apply_preset(row: &ValveRow, preset: &mut String, local_20: &mut String, local_7e4: &mut f64) {
    if !ungleich(row.v, 0.0) {
        *preset = row.preset_string.clone();
        *local_20 = preset.clone();
    } else {
        *preset = format!("{:.2}", row.v);
        *local_7e4 = row.v;
    }
}

/// Full numeric model of DB8 `FUN_0045a8d0` for `HKD[0x163] == 0`.
///
/// `rows` must be in ascending key order of the selected V41D family. The
/// calculation includes both passes, bracket branches A/B, backward search,
/// 0x590/0x591 handling and the next-D block with the greatest D strictly
/// below bestD after the corrected task-7 direction. Errors are returned only
/// for an empty table or impossible bestD, not for the original diagnostic
/// codes, which are preserved in `ValveSelection::error_code`.
pub fn select_valve(
    rows: &[ValveRow],
    kv_required: f64,
    design_pressure_drop: f64,
    limit: f64,
) -> Result<ValveSelection, String> {
    if rows.is_empty() {
        return Err("V41D rows are empty".to_string());
    }
    let limit = if gleich(limit, 0.0) { 1.0e33 } else { limit };
    let mut best_d = -1.0e33;
    let mut multi = false;
    for row in rows {
        if vergleiche(best_d, row.d) < 0 && vergleiche(limit, row.d) >= 0 {
            best_d = row.d;
        }
        if ungleich(best_d, 0.0) && ungleich(best_d, row.d) {
            multi = true;
        }
    }

    let mut state = ValveSearch {
        prev: None,
        first_row_pending: true,
        local_7d4: 0.0,
        local_7e4: 0.0,
        local_820: 0.0,
        b_var3: false,
        local_20: String::new(),
        kv: kv_required,
        preset: String::new(),
        error_code: 0u32,
        branch: "exhausted",
    };
    state.scan(rows, best_d);

    let last_index = rows
        .iter()
        .rposition(|row| !ungleich(best_d, row.d))
        .ok_or_else(|| format!("0x{ERR_BEST_D_NOT_FOUND:x}: bestD not found in V41D rows"))?;
    let last = &rows[last_index];
    let pressure_limit_exceeded =
        ungleich(last.p, 0.0) && vergleiche(design_pressure_drop, last.p) > 0;
    state.update_limit(last, pressure_limit_exceeded);
    let step = last.step;

    let (control_deviation, next_d, floor_value) =
        state.interpolate(rows, best_d, multi, kv_required, step, last.d);
    Ok(ValveSelection {
        kv: state.kv,
        control_deviation,
        preset_suffix: state.preset,
        error_code: state.error_code,
        pressure_limit_exceeded,
        branch: state.branch,
        best_d,
        next_d,
        step,
        floor: floor_value,
    })
}

struct ValveSearch {
    prev: Option<ValveRow>,
    first_row_pending: bool,
    local_7d4: f64,
    local_7e4: f64,
    local_820: f64,
    b_var3: bool,
    local_20: String,
    kv: f64,
    preset: String,
    error_code: u32,
    branch: &'static str,
}

impl ValveSearch {
    fn scan(&mut self, rows: &[ValveRow], best_d: f64) {
        for row in rows {
            if ungleich(best_d, row.d) {
                continue;
            }
            if self.first_row_pending {
                self.first_row_pending = false;
                if vergleiche(self.kv, row.k) > 0 {
                    self.error_code = ERR_FIRST_ROW_KV_TOO_LARGE;
                    self.kv = row.k;
                    self.set_first(row);
                    self.branch = "first_row_0x58f";
                    break;
                }
            }
            if let Some(previous) = self.prev.as_ref()
                && vergleiche(previous.k, self.kv) >= 0
                && vergleiche(self.kv, row.k) >= 0
            {
                self.set_bracket(row, &previous.clone());
                break;
            }
            self.prev = Some(row.clone());
        }
    }
    fn set_first(&mut self, row: &ValveRow) {
        if !ungleich(row.v, 0.0) {
            self.preset = row.preset_string.clone();
            self.local_20 = self.preset.clone();
        } else {
            self.preset = format!("{:.2}", row.v);
            self.local_7e4 = row.v;
        }
    }
    fn set_bracket(&mut self, row: &ValveRow, previous: &ValveRow) {
        if (!ungleich(previous.v, 0.0) && !ungleich(row.v, 0.0)) || !ungleich(previous.x, 0.0) {
            let q = quantize_45fa30(previous.k, row.k, 1.0, self.kv, -1.0, -1.0);
            self.local_7d4 = q.p1_out;
            self.kv = q.kv_return;
            let chosen = if ungleich(q.p1_out, 0.0) {
                row
            } else {
                previous
            };
            apply_preset(
                chosen,
                &mut self.preset,
                &mut self.local_20,
                &mut self.local_7e4,
            );
            self.branch = "A";
        } else {
            let q = quantize_45fa30(previous.k, row.k, previous.x, self.kv, previous.v, row.v);
            self.local_7d4 = q.p1_out;
            self.kv = q.kv_return;
            self.preset = format!("{:.2}", q.p1_out);
            self.local_7e4 = row.v;
            self.local_820 = previous.v;
            self.b_var3 = true;
            self.branch = "B";
        }
    }
    fn update_limit(&mut self, last: &ValveRow, pressure_limit_exceeded: bool) {
        if pressure_limit_exceeded {
            self.error_code = ERR_PRESSURE_LIMIT;
        }
        if vergleiche(self.kv, last.k) < 0 {
            self.error_code = ERR_BELOW_LAST_ROW;
            self.kv = last.k;
            apply_preset(
                last,
                &mut self.preset,
                &mut self.local_20,
                &mut self.local_7e4,
            );
        }
        if self.branch == "exhausted" {
            self.branch = if self.error_code == ERR_BELOW_LAST_ROW {
                "exhausted_0x590"
            } else {
                "exhausted_no_error"
            };
        }
    }
    fn preset_row<'a>(&mut self, rows: &'a [ValveRow], candidate: f64) -> Option<&'a ValveRow> {
        let mut cur: Option<&ValveRow> = None;
        for row in rows {
            if ungleich(candidate, row.d) {
                continue;
            }
            if self.b_var3 && gleich(self.local_820, row.v) {
                self.prev = Some(row.clone());
            }
            if self.local_20.is_empty() {
                if gleich(self.local_7e4, row.v) {
                    cur = Some(row);
                    break;
                }
            } else if self.local_20 == row.preset_string {
                cur = Some(row);
                break;
            }
        }
        cur
    }
    fn interpolate(
        &mut self,
        rows: &[ValveRow],
        best_d: f64,
        multi: bool,
        kv_required: f64,
        step: f64,
        mut control_deviation: f64,
    ) -> (f64, Option<f64>, Option<f64>) {
        let mut next_d = None;
        let mut floor_value = None;
        if multi {
            let mut candidate = -1.0e33;
            let mut next_found = false;
            for row in rows {
                if vergleiche(best_d, row.d) > 0 && vergleiche(candidate, row.d) < 0 {
                    candidate = row.d;
                    next_found = true;
                }
            }
            if next_found {
                next_d = Some(candidate);
                let cur = self.preset_row(rows, candidate);
                let cur = cur.unwrap_or_else(|| rows.last().expect("nonempty rows"));
                let prev_k = self.prev.as_ref().map_or(0.0, |row| row.k);
                let prev_v = self.prev.as_ref().map_or(0.0, |row| row.v);
                let interpolated =
                    interp_45f980(self.local_7d4, prev_k, cur.k, cur.x, prev_v, cur.v);
                let q = quantize_45fa30(
                    self.kv,
                    interpolated,
                    step,
                    kv_required,
                    control_deviation,
                    cur.d,
                );
                self.kv = q.kv_return;
                control_deviation = q.p1_out;
                floor_value = Some(q.floor);
            }
        }
        (control_deviation, next_d, floor_value)
    }
}
fn v41d_f64(blob: &[u8], offset: usize) -> Result<f64> {
    let bytes: [u8; 8] = blob
        .get(offset..offset + 8)
        .with_context(|| format!("V41D record is too short for double at offset {offset}"))?
        .try_into()
        .expect("slice length checked");
    Ok(f64::from_le_bytes(bytes))
}

fn v41d_cstr(blob: &[u8], offset: usize, length: usize) -> Result<String> {
    let bytes = blob
        .get(offset..offset + length)
        .with_context(|| format!("V41D record is too short for string at offset {offset}"))?;
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    Ok(String::from_utf8_lossy(&bytes[..end]).to_string())
}

/// Read one V41D key-prefix family from a DB8STA database read-only, in key
/// order. Fields are the seven values read by `FUN_0045a8d0`.
pub fn load_v41d_family(path: &Path, prefix: &str) -> Result<Vec<ValveRow>> {
    if !path.is_file() {
        bail!("DB8STA catalog not found: {}", path.display());
    }
    if prefix.len() != 22 || !prefix.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        bail!("V41D prefix must be exactly22 ASCII alphanumeric bytes, got {prefix:?}");
    }
    let connection = crate::db::open_readonly(path)
        .with_context(|| format!("cannot open DB8STA read-only: {}", path.display()))?;
    let mut statement = connection
        .prepare("SELECT KEY, DATEN FROM \"V41D\" WHERE substr(KEY,1,22)=?1 ORDER BY KEY")?;
    let mut rows = statement.query_map([prefix], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut result = Vec::new();
    for row in &mut rows {
        let (key, blob) = row?;
        if blob.len() < 208 {
            bail!(
                "V41D record {} is {} bytes, expected at least208",
                key,
                blob.len()
            );
        }
        result.push(ValveRow {
            key: key.trim_end_matches('\0').to_string(),
            d: v41d_f64(&blob, 0x38)?,
            step: v41d_f64(&blob, 0x40)?,
            x: v41d_f64(&blob, 0x50)?,
            k: v41d_f64(&blob, 0x60)?,
            p: v41d_f64(&blob, 0x70)?,
            v: v41d_f64(&blob, 0x88)?,
            q: v41d_f64(&blob, 0x78)?,
            pressure_kpa: v41d_f64(&blob, 0x80)?,
            preset_string: v41d_cstr(&blob, 0x90, 0x40)?,
        });
    }
    if result.is_empty() {
        bail!("no V41D rows for prefix {prefix:?}");
    }
    Ok(result)
}

/// Result of the statically recovered type-L alternative valve path
/// (`FUN_0045b720` main branch; HKD\[0x163\]!=0). No project fixture enables
/// this branch; vectors come from the task-16 trace and real type-L rows.
#[derive(Clone, Debug, PartialEq)]
pub struct AltValveResult {
    pub error_code: u32,
    pub preset_suffix: String,
    pub control_deviation: f64,
    pub pressure_out_kpa: f64,
    pub best_d: f64,
    pub next_d: Option<f64>,
    pub branch: &'static str,
    pub floor: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AltValveError {
    OriginalCode(u32),
    LegacyOrUnsupported,
}

impl std::fmt::Display for AltValveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OriginalCode(code) => write!(f, "alternative valve error 0x{code:x}"),
            Self::LegacyOrUnsupported => {
                write!(f, "alternative valve legacy/non-type-L branch not ported")
            }
        }
    }
}

fn alt_preset_fd50(p2: f64, p3: f64, s3: &str, p5: f64, s5: &str) -> String {
    if ungleich(p2, 0.0) {
        let mut out = format!("{p2:.2}");
        if ungleich(p5, 0.0) && gleich(p2, p5) && !s5.is_empty() {
            out.push_str(" / ");
            out.push_str(s5);
        } else if ungleich(p3, 0.0) && gleich(p2, p3) && !s3.is_empty() {
            out.push_str(" / ");
            out.push_str(s3);
        }
        out
    } else if !s3.is_empty() {
        s3.to_string()
    } else {
        String::new()
    }
}

/// Pure port of the type-L main branch of `FUN_0045b720`. Only the
/// non-legacy case (first V41D row has both +0x78 and +0x80 nonzero) is
/// implemented; legacy/V42D/V43D returns `LegacyOrUnsupported`.
pub fn select_valve_alt(
    rows: &[ValveRow],
    volume_flow_l_per_h: f64,
    limit: f64,
) -> std::result::Result<AltValveResult, AltValveError> {
    if rows.is_empty() || (rows[0].q == 0.0 || rows[0].pressure_kpa == 0.0) {
        return Err(AltValveError::LegacyOrUnsupported);
    }
    let volume = volume_flow_l_per_h * 0.001;
    let mut best_d = 0.0;
    let mut min_d = 1.0e33;
    for row in rows {
        if vergleiche(best_d, row.d) < 0 && vergleiche(limit, row.d) >= 0 {
            best_d = row.d;
        }
        if vergleiche(min_d, row.d) > 0 {
            min_d = row.d;
        }
    }
    if gleich(best_d, 0.0) && ungleich(limit, 0.0) {
        return Err(AltValveError::OriginalCode(0x592));
    }
    let multi = best_d != 0.0 && min_d != 0.0 && ungleich(best_d, min_d);
    let mut state = AlternateSearch {
        volume,
        error_code: 0u32,
        prev: None,
        cur: None,
        preset: String::new(),
        local_20: String::new(),
        local_38: String::new(),
        local_a84: 0.0f64,
        local_a98: 0.0f64,
        local_afc: 0.0f64,
        local_ac0: 0.0f64,
        local_ab8: 0.0f64,
        branch: "unset",
        first: true,
    };
    let best_rows: Vec<&ValveRow> = rows.iter().filter(|row| gleich(row.d, best_d)).collect();
    state.scan(&best_rows);
    let cur_row = match state.cur {
        Some(row) => row,
        None => return Err(AltValveError::OriginalCode(0x592)),
    };
    let next_d = rows
        .iter()
        .map(|row| row.d)
        .filter(|d| vergleiche(*d, best_d) < 0)
        .fold(None, |best: Option<f64>, d| match best {
            Some(value) if vergleiche(value, d) >= 0 => Some(value),
            _ => Some(d),
        });
    let (control, next_d_result, floor_result) = state.interpolate(rows, multi, cur_row, next_d);
    Ok(AltValveResult {
        error_code: state.error_code,
        preset_suffix: state.preset,
        control_deviation: control,
        pressure_out_kpa: cur_row.pressure_kpa,
        best_d,
        next_d: next_d_result,
        branch: state.branch,
        floor: floor_result,
    })
}

struct AlternateSearch<'a> {
    volume: f64,
    error_code: u32,
    prev: Option<&'a ValveRow>,
    cur: Option<&'a ValveRow>,
    preset: String,
    local_20: String,
    local_38: String,
    local_a84: f64,
    local_a98: f64,
    local_afc: f64,
    local_ac0: f64,
    local_ab8: f64,
    branch: &'static str,
    first: bool,
}

impl<'a> AlternateSearch<'a> {
    fn scan(&mut self, best_rows: &[&'a ValveRow]) {
        for (index, row) in best_rows.iter().copied().enumerate() {
            if self.first {
                self.first = false;
                if vergleiche(self.volume, row.q) > 0 {
                    self.error_code = 0x5a1;
                    self.preset = alt_preset_fd50(
                        row.v,
                        row.v,
                        &row.preset_string,
                        row.v,
                        &row.preset_string,
                    );
                    self.volume = row.q;
                }
            }
            let Some(previous) = self.prev else {
                self.prev = Some(row);
                continue;
            };
            let in_bracket =
                vergleiche(self.volume, previous.q) <= 0 && vergleiche(self.volume, row.q) >= 0;
            if !in_bracket {
                if index + 1 == best_rows.len() {
                    // local_adc last-row path: no following D==bestD record.
                    self.cur = Some(row);
                    self.local_a84 = row.q * 1000.0;
                    self.preset = alt_preset_fd50(
                        row.v,
                        previous.v,
                        &row.preset_string,
                        previous.v,
                        &previous.preset_string,
                    );
                    self.branch = "last_no_bracket";
                    break;
                }
                self.prev = Some(row);
                continue;
            }
            self.cur = Some(row);
            self.set_bracket(row, previous);
            break;
        }
    }
    fn set_bracket(&mut self, row: &ValveRow, previous: &ValveRow) {
        let branch_a = (gleich(previous.v, 0.0) && gleich(row.v, 0.0)) || gleich(previous.x, 0.0);
        if branch_a {
            self.branch = "A";
            let q = quantize_45fa30(previous.q, row.q, 1.0, self.volume, -1.0, -1.0);
            self.local_a84 = q.kv_return * 1000.0;
            self.local_a98 = q.p1_out;
            self.local_afc = q.floor;
            self.local_20 = row.preset_string.clone();
            self.local_38 = previous.preset_string.clone();
            self.local_ab8 = previous.v;
            let chosen = if gleich(self.local_a98, 0.0) {
                previous
            } else {
                row
            };
            self.preset = alt_preset_fd50(
                chosen.v,
                chosen.v,
                &chosen.preset_string,
                chosen.v,
                &chosen.preset_string,
            );
        } else {
            self.branch = "B";
            let q = quantize_45fa30(
                previous.q,
                row.q,
                previous.x,
                self.volume,
                previous.v,
                row.v,
            );
            self.local_a84 = q.kv_return * 1000.0;
            self.local_a98 = q.p1_out;
            self.local_afc = q.floor;
            // Branch B leaves self.local_20/self.local_38 empty in the original.
            self.preset = alt_preset_fd50(
                self.local_a98,
                row.v,
                &row.preset_string,
                previous.v,
                &previous.preset_string,
            );
            self.local_ab8 = previous.v;
        }
        self.local_ac0 = row.v;
    }
    fn interpolate(
        &self,
        rows: &[ValveRow],
        multi: bool,
        cur_row: &ValveRow,
        next_d: Option<f64>,
    ) -> (f64, Option<f64>, Option<f64>) {
        let mut control = cur_row.d;
        let step = cur_row.step;
        let mut next_d_result = None;
        let mut floor_result = Some(self.local_afc);
        if multi && let Some(next_d) = next_d {
            let (prev_nd, cur_nd) = self.adjacent_presets(rows, cur_row, next_d);
            let b = interp_45f980(
                self.local_a98,
                prev_nd.q,
                cur_nd.q,
                prev_nd.x,
                prev_nd.v,
                cur_nd.v,
            );
            if vergleiche(self.volume - b, 0.0) >= 0 {
                let q = quantize_45fa30(
                    self.local_a84 * 0.001,
                    b,
                    step,
                    self.volume,
                    control,
                    cur_nd.d,
                );
                control = q.p1_out;
                floor_result = Some(q.floor);
            }
            next_d_result = Some(next_d);
        }
        (control, next_d_result, floor_result)
    }

    fn adjacent_presets<'b>(
        &'b self,
        rows: &'b [ValveRow],
        cur_row: &'b ValveRow,
        next_d: f64,
    ) -> (&'b ValveRow, &'b ValveRow) {
        let mut prev_nd = self.prev.unwrap_or(cur_row);
        // `next_d` stammt aus den Zeilen, die Schleife findet also mindestens eine.
        let mut cur_nd = cur_row;
        for row in rows.iter().filter(|row| gleich(row.d, next_d)) {
            if self.local_38.is_empty() {
                if gleich(self.local_ab8, row.v) {
                    prev_nd = row;
                }
            } else if self.local_38 == row.preset_string {
                prev_nd = row;
            }
            let preset_match = if !self.local_20.is_empty() {
                self.local_20 == row.preset_string
            } else {
                gleich(self.local_ac0, row.v)
            };
            cur_nd = row;
            if preset_match {
                break;
            }
        }
        (prev_nd, cur_nd)
    }
}
/// Complete forward-chain valve result for one radiator pass (base or
/// optimized): recomputed density/output/mass/volume feed required kv and
/// V41D selection. Shared by GUI detail display and available for reports.
#[derive(Clone, Debug)]
pub struct ValveForwardResult {
    pub mode: &'static str,
    pub density_kg_per_m3: f64,
    pub base_output_w: f64,
    pub base_mass_flow_kg_h: f64,
    pub base_volume_flow_l_per_h: f64,
    pub compared_return_temperature_c: Option<f64>,
    pub mass_flow_kg_h: f64,
    pub volume_flow_l_per_h: f64,
    pub pressure_drop_kpa: f64,
    pub search_limit: f64,
    pub effective_search_limit: f64,
    pub kv_required: f64,
    pub selection: ValveSelection,
}

/// Recompute one base or optimized valve pass using the full forward chain,
/// then recover kv/control deviation/preset from the supplied V41D rows.
/// HKD\[0x78\] is the normal-path pressure drop for both passes; the alternative
/// HKD\[0x163\]!=0 branch remains unported and is rejected explicitly.
pub fn recompute_forward_valve(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    total_radiator_output_w: f64,
    valve_rows: &[ValveRow],
    optimized: bool,
) -> std::result::Result<ValveForwardResult, String> {
    if radiator.valve_alternative_branch {
        return Err(format!(
            "{}: alternativer Ventilzweig HKD[0x163]!=0 nicht portiert",
            radiator.key
        ));
    }
    if optimized && !room.radiator_optimization_enabled {
        return Err(format!(
            "{}: optimierter Pass bei deaktiviertem FB7-Gate nicht definiert",
            radiator.key
        ));
    }
    let chain = recompute_radiator_chain(row, radiator, room, total_radiator_output_w)
        .ok_or_else(|| format!("{}: Vorwärtskette unvollständig", radiator.key))?;
    let (mode, compared_return_temperature_c, mass_flow_kg_h, volume_flow_l_per_h) = if optimized {
        let optimized_chain = chain
            .optimized
            .ok_or_else(|| format!("{}: optimierte Kette fehlt", radiator.key))?;
        (
            "optimized",
            Some(optimized_chain.compared_return_temperature_c),
            optimized_chain.mass_flow_kg_h,
            optimized_chain.volume_flow_l_per_h,
        )
    } else {
        (
            "base",
            None,
            chain.base_mass_flow_kg_h,
            chain.base_volume_flow_l_per_h,
        )
    };
    let pressure_drop_kpa = radiator.valve_design_pressure_drop_base_kpa;
    let search_limit = search_limit_from_mode(radiator.valve_search_mode);
    let effective_search_limit = if search_limit.abs() < 1.0e-8 {
        1.0e33
    } else {
        search_limit
    };
    let kv_required = kv_required(
        volume_flow_l_per_h,
        pressure_drop_kpa,
        chain.density_kg_per_m3,
    );
    let selection = select_valve(valve_rows, kv_required, pressure_drop_kpa, search_limit)?;
    Ok(ValveForwardResult {
        mode,
        density_kg_per_m3: chain.density_kg_per_m3,
        base_output_w: chain.base_output_w,
        base_mass_flow_kg_h: chain.base_mass_flow_kg_h,
        base_volume_flow_l_per_h: chain.base_volume_flow_l_per_h,
        compared_return_temperature_c,
        mass_flow_kg_h,
        volume_flow_l_per_h,
        pressure_drop_kpa,
        search_limit,
        effective_search_limit,
        kv_required,
        selection,
    })
}

/// Alternative-branch forward result: the same recomputed density/mass/volume
/// chain feeds `FUN_0045b720` type-L selection. Unlike the normal path there
/// is no required-kv/rho input; HKD\[0x78\] becomes an output (100 or150kPa).
/// No supplied project enables HKD\[0x163\]!=0, so this is not wired to CLI/GUI.
#[derive(Clone, Debug)]
pub struct AltValveForwardResult {
    pub mode: &'static str,
    pub density_kg_per_m3: f64,
    pub mass_flow_kg_h: f64,
    pub volume_flow_l_per_h: f64,
    pub search_limit: f64,
    pub selection: AltValveResult,
}

pub fn recompute_forward_alt_valve(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    total_radiator_output_w: f64,
    alt_valve_rows: &[ValveRow],
    optimized: bool,
) -> std::result::Result<AltValveForwardResult, String> {
    if !radiator.valve_alternative_branch {
        return Err(format!(
            "{}: alternativer Zweig nicht aktiv (HKD[0x163]==0)",
            radiator.key
        ));
    }
    if optimized && !room.radiator_optimization_enabled {
        return Err(format!(
            "{}: optimierter Pass bei deaktiviertem FB7-Gate nicht definiert",
            radiator.key
        ));
    }
    let chain = recompute_radiator_chain(row, radiator, room, total_radiator_output_w)
        .ok_or_else(|| format!("{}: Vorwärtskette unvollständig", radiator.key))?;
    let (mode, mass_flow_kg_h, volume_flow_l_per_h) = if optimized {
        let value = chain
            .optimized
            .ok_or_else(|| format!("{}: optimierte Kette fehlt", radiator.key))?;
        ("optimized", value.mass_flow_kg_h, value.volume_flow_l_per_h)
    } else {
        (
            "base",
            chain.base_mass_flow_kg_h,
            chain.base_volume_flow_l_per_h,
        )
    };
    let search_limit = search_limit_from_mode(radiator.valve_search_mode);
    let selection = select_valve_alt(alt_valve_rows, volume_flow_l_per_h, search_limit)
        .map_err(|error| format!("{}: {error}", radiator.key))?;
    Ok(AltValveForwardResult {
        mode,
        density_kg_per_m3: chain.density_kg_per_m3,
        mass_flow_kg_h,
        volume_flow_l_per_h,
        search_limit,
        selection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_project;
    use serde::Deserialize;
    use std::path::PathBuf;

    #[derive(Deserialize)]
    struct Golden {
        schema: String,
        v41d_family: GoldenFamily,
        cases: Vec<GoldenCase>,
    }

    #[derive(Deserialize)]
    struct GoldenFamily {
        rows: Vec<GoldenRow>,
    }

    #[derive(Deserialize)]
    struct GoldenRow {
        key: String,
        d: f64,
        step: f64,
        x: f64,
        k: f64,
        p: f64,
        v: f64,
        preset_string: String,
    }

    #[derive(Deserialize)]
    struct GoldenCase {
        sample: u32,
        key: String,
        mode: String,
        volume_flow_l_per_h: f64,
        density_kg_per_m3: f64,
        design_pressure_drop_kpa: f64,
        limit_k: f64,
        kv_required: f64,
        expected_kv: f64,
        expected_control_deviation_k: f64,
        expected_preset_suffix: String,
        reference: GoldenReference,
    }

    #[derive(Deserialize)]
    struct GoldenReference {
        branch: String,
        best_d: f64,
        next_d: Option<f64>,
        step: f64,
        floor: Option<f64>,
        error_code: u32,
    }

    #[test]
    fn kv_required_matches_sample1_base_and_optimized_values() {
        let base = kv_required(185.519_902_5, 50.0, 984.8);
        assert!((base - 0.823_340_587_97).abs() < 1.0e-10, "{base}");
        // Independent recomputation from the exact stored HKD volume-flow
        // value 61.83996750609261 l/h gives0.27444686263, not the rounded
        // 0.274421 printed illustratively in SUBAGENT_KV_TRACE.
        let optimized = kv_required(61.839_967_506_092_61, 50.0, 984.8);
        assert!(
            (optimized - 0.274_446_862_63).abs() < 1.0e-10,
            "optimized kv_req {optimized}"
        );
        // FUN_00460c60 uses two protected divisions: zero/invalid dp or
        // density yields ratio0 and therefore a zero required kv.
        assert_eq!(kv_required(185.5, 0.0, 984.8), 0.0);
        assert_eq!(kv_required(185.5, 50.0, 0.0), 0.0);
        assert_eq!(kv_required(0.0, 50.0, 984.8), 0.0);
    }

    #[test]
    fn search_limit_matches_recovered_switch_table() {
        assert_eq!(search_limit_from_mode(0), 0.0);
        assert_eq!(search_limit_from_mode(1), 1.0);
        assert_eq!(search_limit_from_mode(2), 2.0);
        assert_eq!(search_limit_from_mode(3), 0.2);
        assert_eq!(search_limit_from_mode(4), 0.0);
    }

    #[test]
    fn water_density_reproduces_table_clamps_and_all_64_stored_values() {
        assert_eq!(water_density_kg_per_m3(56.0).to_bits(), 984.8_f64.to_bits());
        assert_eq!(water_density_kg_per_m3(70.0), 977.5);
        assert_eq!(water_density_kg_per_m3(4.0), 1000.0);
        assert_eq!(water_density_kg_per_m3(100.0), 958.24);
        assert_eq!(water_density_kg_per_m3(3.999), 1000.0);
        assert_eq!(water_density_kg_per_m3(100.001), 958.24);
        // Integer key plateau: 55.009 truncates to the exact 55°C key while
        // 55.01 selects the interpolated interval using the real temperature.
        assert_eq!(water_density_kg_per_m3(55.009), 985.29);
        assert!((water_density_kg_per_m3(55.01) - 985.2851).abs() < 1.0e-12);
        assert!((water_kinematic_viscosity_m2_per_s(56.0) - 5.0252e-7).abs() < 1.0e-16);
        assert!((water_heat_capacity_kj_per_kg_k(56.0) - 4.1824).abs() < 1.0e-14);
        assert_eq!(water_kinematic_viscosity_m2_per_s(70.0), 0.412 * 1.0e-6);
        assert_eq!(water_heat_capacity_kj_per_kg_k(70.0), 4.19);
        assert_eq!(water_kinematic_viscosity_m2_per_s(0.0), 1.5709 * 1.0e-6);
        assert_eq!(water_kinematic_viscosity_m2_per_s(150.0), 0.2941 * 1.0e-6);
        assert_eq!(water_heat_capacity_kj_per_kg_k(0.0), 4.205);
        assert_eq!(water_heat_capacity_kj_per_kg_k(150.0), 4.216);
        assert_eq!(water_density_kg_per_m3(f64::NAN), 1000.0);
        assert_eq!(
            water_kinematic_viscosity_m2_per_s(f64::NAN),
            1.5709 * 1.0e-6
        );
        assert_eq!(water_heat_capacity_kj_per_kg_k(f64::INFINITY), 4.205);

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let mut checked = 0usize;
        for sample in 1..=5 {
            let project = load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let room = &project.rooms[radiator.room_index.expect("room")];
                let computed = water_density_kg_per_m3(room.supply_temperature_c);
                assert_eq!(
                    computed.to_bits(),
                    radiator.density_kg_per_m3.to_bits(),
                    "sample {sample} {}",
                    radiator.key
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 64);
    }

    #[test]
    fn select_valve_reproduces_all_124_golden_tuples() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: Golden = serde_json::from_reader(
            std::fs::File::open(root.join("db8-valve-selection-golden.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(golden.schema, "danbasic8.db8-valve-selection-golden/v1");
        let rows: Vec<ValveRow> = golden
            .v41d_family
            .rows
            .iter()
            .map(|row| ValveRow {
                key: row.key.clone(),
                d: row.d,
                step: row.step,
                x: row.x,
                k: row.k,
                p: row.p,
                v: row.v,
                q: 0.0,
                pressure_kpa: 0.0,
                preset_string: row.preset_string.clone(),
            })
            .collect();
        assert_eq!(rows.len(), 16);
        assert_eq!(
            load_v41d_family(
                &root.join("db8sta-v41d-sample.db3"),
                REPRESENTATIVE_V41D_PREFIX
            )
            .unwrap(),
            rows
        );
        assert!(load_v41d_family(&root.join("db8sta-v41d-sample.db3"), "short").is_err());
        assert_eq!(golden.cases.len(), 124);
        let mut base = 0usize;
        let mut optimized = 0usize;
        for case in &golden.cases {
            assert!(
                (kv_required(
                    case.volume_flow_l_per_h,
                    case.design_pressure_drop_kpa,
                    case.density_kg_per_m3
                ) - case.kv_required)
                    .abs()
                    < 1.0e-12
            );
            let actual = select_valve(
                &rows,
                case.kv_required,
                case.design_pressure_drop_kpa,
                case.limit_k,
            )
            .unwrap();
            assert_eq!(
                actual.kv, case.expected_kv,
                "sample {} {} {} kv",
                case.sample, case.key, case.mode
            );
            assert_eq!(actual.control_deviation, case.expected_control_deviation_k);
            assert_eq!(actual.preset_suffix, case.expected_preset_suffix);
            assert_eq!(actual.branch, case.reference.branch);
            assert_eq!(actual.error_code, case.reference.error_code);
            assert_eq!(actual.best_d, case.reference.best_d);
            assert_eq!(actual.next_d, case.reference.next_d);
            assert_eq!(actual.step, case.reference.step);
            assert_eq!(actual.floor, case.reference.floor);
            if case.sample == 1 && case.key == "HKD01000000101" && case.mode == "base" {
                // Limit zero is replaced by 1e33 inside 45a8d0 and must give
                // the same bestD/multi path as the golden limit2.0.
                let zero_limit =
                    select_valve(&rows, case.kv_required, case.design_pressure_drop_kpa, 0.0)
                        .unwrap();
                assert_eq!(zero_limit, actual);
            }
            assert!(["base", "optimized"].contains(&case.mode.as_str()));
            base += usize::from(case.mode == "base");
            optimized += usize::from(case.mode == "optimized");
        }
        assert_eq!(base, 64);
        assert_eq!(optimized, 60);
    }

    #[test]
    fn shared_forward_valve_recompute_matches_all_124_stored_passes() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let catalog = crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3"))
            .expect("catalog fixture");
        let valve_rows = load_v41d_family(
            &root.join("db8sta-v41d-sample.db3"),
            REPRESENTATIVE_V41D_PREFIX,
        )
        .expect("valve fixture");
        let mut base = 0usize;
        let mut optimized = 0usize;
        for sample in 1..=5 {
            let project =
                crate::load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let room_index = radiator.room_index.expect("room index");
                let room = &project.rooms[room_index];
                let row = catalog
                    .iter()
                    .find(|row| {
                        row.construction_group_code == radiator.construction_group_code
                            && row.construction_type_code == radiator.construction_type_code
                            && row.height_mm == radiator.height_mm
                            && row.thickness_mm == radiator.thickness_mm
                    })
                    .expect("catalog row");
                let total = crate::radiator::radiator_output_sum_w(&project, room_index);
                let result =
                    recompute_forward_valve(row, radiator, room, total, &valve_rows, false)
                        .expect("base valve result");
                assert_eq!(result.selection.kv, radiator.kv_without_heating_load);
                assert_eq!(
                    result.selection.control_deviation,
                    radiator.control_deviation_without_heating_load_k
                );
                assert_eq!(
                    result.selection.preset_suffix,
                    radiator.preset_without_heating_load_suffix()
                );
                base += 1;
                if room.radiator_optimization_enabled {
                    let result =
                        recompute_forward_valve(row, radiator, room, total, &valve_rows, true)
                            .expect("optimized valve result");
                    assert_eq!(result.selection.kv, radiator.kv_optimized);
                    assert_eq!(
                        result.selection.control_deviation,
                        radiator.control_deviation_optimized_k
                    );
                    assert_eq!(
                        result.selection.preset_suffix,
                        radiator
                            .preset_with_heating_load
                            .clone()
                            .unwrap_or_default()
                    );
                    optimized += 1;
                } else {
                    assert!(
                        recompute_forward_valve(row, radiator, room, total, &valve_rows, true)
                            .is_err()
                    );
                }
            }
        }
        assert_eq!(base, 64);
        assert_eq!(optimized, 60);
        let project = crate::load_project(root.join("sample1/ddb8.db3")).unwrap();
        let radiator = &project.radiators[0];
        let room = &project.rooms[radiator.room_index.unwrap()];
        let row = catalog
            .iter()
            .find(|row| {
                row.construction_group_code == radiator.construction_group_code
                    && row.construction_type_code == radiator.construction_type_code
                    && row.height_mm == radiator.height_mm
                    && row.thickness_mm == radiator.thickness_mm
            })
            .unwrap();
        let mut alternative = radiator.clone();
        alternative.valve_alternative_branch = true;
        let error = recompute_forward_valve(
            row,
            &alternative,
            room,
            crate::radiator::radiator_output_sum_w(&project, radiator.room_index.unwrap()),
            &valve_rows,
            false,
        )
        .unwrap_err();
        assert!(error.contains("alternativer Ventilzweig"));
    }

    #[test]
    fn forward_valve_uses_base_pressure_for_both_passes_and_reports_effective_limit() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let catalog =
            crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let valve_rows = load_v41d_family(
            &root.join("db8sta-v41d-sample.db3"),
            REPRESENTATIVE_V41D_PREFIX,
        )
        .unwrap();
        let project = crate::load_project(root.join("sample1/ddb8.db3")).unwrap();
        let radiator = project
            .radiators
            .iter()
            .find(|radiator| {
                project.rooms[radiator.room_index.unwrap()].radiator_optimization_enabled
            })
            .unwrap();
        let room_index = radiator.room_index.unwrap();
        let room = &project.rooms[room_index];
        let row = catalog
            .iter()
            .find(|row| {
                row.construction_group_code == radiator.construction_group_code
                    && row.construction_type_code == radiator.construction_type_code
                    && row.height_mm == radiator.height_mm
                    && row.thickness_mm == radiator.thickness_mm
            })
            .unwrap();
        let total = crate::radiator::radiator_output_sum_w(&project, room_index);
        let baseline =
            recompute_forward_valve(row, radiator, room, total, &valve_rows, false).unwrap();
        assert_eq!(baseline.pressure_drop_kpa, 50.0);
        assert_eq!(baseline.effective_search_limit, 2.0);
        let mut altered = radiator.clone();
        altered.valve_design_pressure_drop_optimized_kpa = 40.0;
        let base = recompute_forward_valve(row, &altered, room, total, &valve_rows, false).unwrap();
        let optimized =
            recompute_forward_valve(row, &altered, room, total, &valve_rows, true).unwrap();
        assert_eq!(base.pressure_drop_kpa, 50.0);
        assert_eq!(optimized.pressure_drop_kpa, 50.0);
        assert_eq!(base.selection, baseline.selection);
        assert_eq!(optimized.selection.kv, radiator.kv_optimized);
        for mode in [0u8, 4u8] {
            let mut unlimited = radiator.clone();
            unlimited.valve_search_mode = mode;
            let result =
                recompute_forward_valve(row, &unlimited, room, total, &valve_rows, false).unwrap();
            assert_eq!(result.search_limit, 0.0);
            assert_eq!(result.effective_search_limit, 1.0e33);
            assert_eq!(result.selection, baseline.selection);
        }
        let mut narrow = radiator.clone();
        narrow.valve_search_mode = 3;
        let error =
            recompute_forward_valve(row, &narrow, room, total, &valve_rows, false).unwrap_err();
        assert!(error.contains("0x58e"), "{error}");
    }

    #[test]
    fn alt_valve_type_l_prototype_reproduces_all_eight_corrected_task16_vectors() {
        let rows = load_v41d_family(
            std::path::Path::new(DEFAULT_DB8STA_PATH),
            "V41DDAN11L001000010001",
        )
        .expect("type-L V41D family");
        assert_eq!(rows.len(), 16);
        // Task-18 corrected the task-16 V90 row: the next-D rescan chooses
        // prev_nd=002 (X=0), cur_nd=004, b=0.057 -> floor3 -> ctrl1.7.
        // Task-16's1.9 came from an off-by-one pair004/006.
        let expected: [(f64, u32, &str, f64); 8] = [
            (185.52, 0x5a1, "N", 2.0),
            (90.0, 0, "N", 1.7),
            (74.10, 0, "6.50", 1.8),
            (65.0, 0, "6.00", 1.7),
            (61.84, 0, "6.00", 1.5),
            (50.0, 0, "5.50", 1.4),
            (40.0, 0, "4.50", 1.7),
            (25.0, 0, "3.50", 1.0),
        ];
        for (volume, error_code, preset, ctrl) in expected {
            let result = select_valve_alt(&rows, volume, 2.0).expect("alt result");
            assert_eq!(result.error_code, error_code, "V={volume}");
            assert_eq!(result.preset_suffix, preset, "V={volume}");
            assert_eq!(result.control_deviation, ctrl, "V={volume}");
            assert_eq!(result.pressure_out_kpa, 100.0, "V={volume}");
        }
        let family150 = load_v41d_family(
            std::path::Path::new(DEFAULT_DB8STA_PATH),
            "V41DDAN11L002000020001",
        )
        .expect("150-kPa type-L family");
        let vector150 = select_valve_alt(&family150, 61.84, 2.0).unwrap();
        assert_eq!(vector150.error_code, 0);
        assert_eq!(vector150.preset_suffix, "3.00");
        assert_eq!(vector150.control_deviation, 2.0);
        assert_eq!(vector150.pressure_out_kpa, 150.0);

        let family8 = load_v41d_family(
            std::path::Path::new(DEFAULT_DB8STA_PATH),
            "V41DDAN11L001000010013",
        )
        .expect("8-row type-L family");
        for (volume, preset) in [(50.0, "5.00"), (80.0, "6.00"), (120.0, "N")] {
            let result = select_valve_alt(&family8, volume, 2.0).unwrap();
            assert_eq!(result.error_code, 0);
            assert_eq!(result.preset_suffix, preset, "V={volume}");
            assert_eq!(result.control_deviation, 0.2, "V={volume}");
            assert_eq!(result.pressure_out_kpa, 100.0);
        }
        let below_last = select_valve_alt(&family8, 5.0, 2.0).unwrap();
        assert_eq!(below_last.error_code, 0);
        assert_eq!(below_last.preset_suffix, "1.00");
        assert_eq!(below_last.control_deviation, 0.2);
        assert_eq!(below_last.branch, "last_no_bracket");
    }

    #[test]
    fn type_l_catalog_inventory_matches_task16_pattern_counts_and_error_family() {
        let connection =
            crate::db::open_readonly(std::path::Path::new(DEFAULT_DB8STA_PATH)).unwrap();
        let mut statement = connection
            .prepare(
                "SELECT DISTINCT substr(KEY,1,22) FROM V41D \
                 WHERE substr(KEY,10,1)='L' ORDER BY 1",
            )
            .unwrap();
        let prefixes: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(prefixes.len(), 138);
        let mut counts = [0usize; 5];
        let mut rows_total = 0usize;
        let mut error_family: Option<Vec<ValveRow>> = None;
        for prefix in &prefixes {
            let rows = load_v41d_family(std::path::Path::new(DEFAULT_DB8STA_PATH), prefix)
                .unwrap_or_else(|error| panic!("{prefix}: {error:#}"));
            rows_total += rows.len();
            assert!(
                rows.iter()
                    .all(|row| row.q != 0.0 && row.pressure_kpa != 0.0)
            );
            let pressure = rows[0].pressure_kpa;
            let has_d2 = rows.iter().any(|row| gleich(row.d, 2.0));
            let has_d0 = rows.iter().any(|row| gleich(row.d, 0.0));
            let has_d02 = rows.iter().any(|row| gleich(row.d, 0.2));
            let d2_step = rows
                .iter()
                .find(|row| gleich(row.d, 2.0))
                .map(|row| row.step)
                .unwrap_or(0.0);
            let pattern = if rows.len() == 16 && pressure == 100.0 && gleich(d2_step, 0.1) {
                0
            } else if rows.len() == 16 && pressure == 150.0 && gleich(d2_step, 0.0) {
                1
            } else if rows.len() == 8 && pressure == 100.0 && has_d02 && !has_d2 {
                2
            } else if rows.len() == 8 && pressure == 150.0 && has_d2 {
                3
            } else {
                assert!(
                    rows.len() == 8 && pressure == 100.0 && has_d0 && !has_d2 && !has_d02,
                    "unclassified type-L family {prefix}"
                );
                4
            };
            counts[pattern] += 1;
            if pattern == 4 && error_family.is_none() {
                error_family = Some(rows);
            }
        }
        assert_eq!(rows_total, 1808);
        assert_eq!(counts, [50, 38, 25, 13, 12]);
        let error = select_valve_alt(&error_family.unwrap(), 50.0, 2.0).unwrap_err();
        assert_eq!(error, AltValveError::OriginalCode(0x592));
    }

    #[test]
    fn all_138_type_l_families_alt_smoke_pressure_and_step_patterns() {
        let connection =
            crate::db::open_readonly(std::path::Path::new(DEFAULT_DB8STA_PATH)).unwrap();
        let mut statement = connection
            .prepare(
                "SELECT DISTINCT substr(KEY,1,22) FROM V41D \
                 WHERE substr(KEY,10,1)='L' ORDER BY 1",
            )
            .unwrap();
        let prefixes: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let volumes = [
            5.0, 25.0, 40.0, 50.0, 61.84, 65.0, 74.1, 80.0, 90.0, 120.0, 185.52,
        ];
        for prefix in prefixes {
            let rows =
                load_v41d_family(std::path::Path::new(DEFAULT_DB8STA_PATH), &prefix).unwrap();
            let pressure = rows[0].pressure_kpa;
            let is_d0_family = rows.iter().all(|row| gleich(row.d, 0.0));
            let is_d02_family = rows.iter().all(|row| gleich(row.d, 0.2));
            let is_d2_family = rows.iter().all(|row| gleich(row.d, 2.0));
            for volume in volumes {
                let result = select_valve_alt(&rows, volume, 2.0);
                if is_d0_family {
                    assert_eq!(
                        result,
                        Err(AltValveError::OriginalCode(0x592)),
                        "{prefix} V={volume}"
                    );
                    continue;
                }
                let result = result.unwrap_or_else(|error| panic!("{prefix} V={volume}: {error}"));
                assert!(result.error_code == 0 || result.error_code == 0x5a1);
                assert_eq!(result.pressure_out_kpa, pressure, "{prefix} V={volume}");
                assert!(result.control_deviation.is_finite());
                assert!(result.best_d.is_finite());
                if is_d02_family && volume >= 5.0 {
                    assert_eq!(result.control_deviation, 0.2, "{prefix} V={volume}");
                }
                if is_d2_family {
                    assert_eq!(result.control_deviation, 2.0, "{prefix} V={volume}");
                }
            }
        }
    }

    #[test]
    fn alt_forward_wrapper_composes_recomputed_volume_with_type_l_selection() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let catalog =
            crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let alt_rows = load_v41d_family(
            std::path::Path::new(DEFAULT_DB8STA_PATH),
            "V41DDAN11L001000010001",
        )
        .unwrap();
        let project = crate::load_project(root.join("sample1/ddb8.db3")).unwrap();
        let radiator = project
            .radiators
            .iter()
            .find(|radiator| {
                project.rooms[radiator.room_index.unwrap()].radiator_optimization_enabled
            })
            .unwrap();
        let index = radiator.room_index.unwrap();
        let room = &project.rooms[index];
        let row = catalog
            .iter()
            .find(|row| {
                row.construction_group_code == radiator.construction_group_code
                    && row.construction_type_code == radiator.construction_type_code
                    && row.height_mm == radiator.height_mm
                    && row.thickness_mm == radiator.thickness_mm
            })
            .unwrap();
        let total = crate::radiator::radiator_output_sum_w(&project, index);
        let mut alternative = radiator.clone();
        alternative.valve_alternative_branch = true;
        for optimized in [false, true] {
            let result =
                recompute_forward_alt_valve(row, &alternative, room, total, &alt_rows, optimized)
                    .unwrap();
            assert!(result.volume_flow_l_per_h > 0.0);
            assert!(result.mass_flow_kg_h > 0.0);
            assert_eq!(result.search_limit, 2.0);
            assert!(matches!(result.selection.error_code, 0 | 0x5a1));
            assert_eq!(result.selection.pressure_out_kpa, 100.0);
            assert!(result.selection.control_deviation.is_finite());
        }
        let error =
            recompute_forward_alt_valve(row, radiator, room, total, &alt_rows, false).unwrap_err();
        assert!(error.contains("nicht aktiv"));
    }
}
