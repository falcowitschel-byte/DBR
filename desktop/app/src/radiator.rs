//! Verified relations between stored radiator records (HKD) and a room.
//!
//! The stored `oversizing_factor` in every HKD record equals the sum of the
//! room's radiator nominal outputs divided by the room heating load.  The
//! relation holds for all 64 radiator records in the five bundled examples;
//! it is a data invariant, not the full H1024 sizing algorithm.

use crate::catalog::VdiRadiatorRow;
use crate::model::{Project, Radiator, Room};
use crate::valve::water_density_kg_per_m3;

/// Relative tolerance for comparing a stored factor with its recomputation.
pub const OVERSIZING_RELATIVE_TOLERANCE: f64 = 1e-9;

/// Sum of the nominal radiator outputs assigned to one room.
pub fn radiator_output_sum_w(project: &Project, room_index: usize) -> f64 {
    project
        .radiators
        .iter()
        .filter(|radiator| radiator.room_index == Some(room_index))
        .map(|radiator| radiator.output_w)
        .sum()
}

/// Recompute the room-level oversizing factor from decoded values.
///
/// Returns `None` if the room has no assigned radiators or a non-positive
/// heating load.  The original stores the same factor in every HKD record of
/// one room.
pub fn recomputed_oversizing_factor(project: &Project, room_index: usize) -> Option<f64> {
    let room = project.rooms.get(room_index)?;
    if room.radiator_load_w() <= 0.0 {
        return None;
    }
    let output = radiator_output_sum_w(project, room_index);
    if output <= 0.0 {
        return None;
    }
    Some(output / room.radiator_load_w())
}

/// Rooms/radiators whose stored oversizing factor differs from the recomputed
/// value by more than [`OVERSIZING_RELATIVE_TOLERANCE`].
pub fn oversizing_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for (room_index, _room) in project.rooms.iter().enumerate() {
        let Some(expected) = recomputed_oversizing_factor(project, room_index) else {
            continue;
        };
        for radiator in project.radiators_for_room(room_index) {
            let difference = (radiator.oversizing_factor - expected).abs();
            if difference > OVERSIZING_RELATIVE_TOLERANCE * expected.abs().max(1.0) {
                mismatches.push(format!(
                    "{} {} (stored {:.6}, recomputed {:.6})",
                    radiator.key, radiator.sequence, radiator.oversizing_factor, expected
                ));
            }
        }
    }
    mismatches
}

pub fn oversizing_model_is_exact(project: &Project) -> bool {
    oversizing_mismatches(project).is_empty()
}

/// Convert a mass flow in kg/h to volume flow in l/h using the density stored
/// in `HKD[112]` (kg/m³): `volume_flow = mass_flow * 1000 / density`.
///
/// This reproduces `HKD[104]` (base) and `HKD[168]` (optimized) for every HKD
/// record in the five bundled examples.
pub fn volume_flow_from_mass_l_per_h(mass_flow_kg_h: f64, density_kg_per_m3: f64) -> Option<f64> {
    if !mass_flow_kg_h.is_finite()
        || !density_kg_per_m3.is_finite()
        || mass_flow_kg_h <= 0.0
        || density_kg_per_m3 <= 0.0
    {
        return None;
    }
    Some(mass_flow_kg_h * 1000.0 / density_kg_per_m3)
}

/// HKD records whose stored base/optimized volume flow disagrees with the
/// mass-flow/density conversion.
pub fn volume_flow_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for radiator in &project.radiators {
        for (kind, mass_flow, stored) in [
            (
                "base",
                radiator.mass_flow_kg_h,
                radiator.volume_flow_l_per_h,
            ),
            (
                "optimized",
                radiator.mass_flow_optimized_kg_h,
                radiator.volume_flow_optimized_l_per_h,
            ),
        ] {
            let expected =
                volume_flow_from_mass_l_per_h(mass_flow, radiator.density_kg_per_m3).unwrap_or(0.0);
            if (stored - expected).abs() > OVERSIZING_RELATIVE_TOLERANCE * expected.abs().max(1.0) {
                mismatches.push(format!(
                    "{} {} {kind} (stored {stored:.6}, recomputed {expected:.6})",
                    radiator.key, radiator.sequence
                ));
            }
        }
    }
    mismatches
}

pub fn volume_flow_model_is_exact(project: &Project) -> bool {
    volume_flow_mismatches(project).is_empty()
}

/// Specific heat capacity factor used by H1024 helper `FUN_1001a760`: the
/// code divides `output_w` by `abs(VL - RL) * 1.164`. The IEEE-754 double
/// `1.164` sits at H1024 VA `0x10038038`; REA xrefs to it from `0x1001a81f`.
pub const WATER_HEAT_CAPACITY_WH_PER_KG_K: f64 = 1.164;

/// Recovered base-mass-flow formula from H1024 helper `FUN_1001a760`:
/// `output / (|VL - RL| * 1.164)`, stored rounded to one decimal (kg/h).
///
/// The pseudocode has a guard for VL == RL that nudges one temperature by
/// 0.2 K; none of the bundled fixtures exercise that branch, so it is not
/// claimed here.
pub fn recovered_base_mass_flow_kg_h(output_w: f64, delta_t_k: f64) -> Option<f64> {
    let delta = delta_t_k.abs();
    if !output_w.is_finite() || !delta.is_finite() || output_w <= 0.0 || delta == 0.0 {
        return None;
    }
    let raw = output_w / (delta * WATER_HEAT_CAPACITY_WH_PER_KG_K);
    Some((raw * 10.0).round() / 10.0)
}

/// HKD base mass-flow values that differ from the recovered formula using the
/// containing room's design VL/RL temperatures.
pub fn base_mass_flow_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for (room_index, room) in project.rooms.iter().enumerate() {
        let delta = (room.supply_temperature_c - room.return_temperature_c).abs();
        for radiator in project.radiators_for_room(room_index) {
            let Some(expected) = recovered_base_mass_flow_kg_h(radiator.output_w, delta) else {
                if radiator.mass_flow_kg_h != 0.0 {
                    mismatches.push(format!(
                        "{} {} (stored {:.3} kg/h bei {:.1} W und {delta:.1} K, nicht nachrechenbar)",
                        radiator.key, radiator.sequence, radiator.mass_flow_kg_h, radiator.output_w
                    ));
                }
                continue;
            };
            if (radiator.mass_flow_kg_h - expected).abs() > 1e-9 {
                mismatches.push(format!(
                    "{} {} (stored {:.3}, recomputed {:.3})",
                    radiator.key, radiator.sequence, radiator.mass_flow_kg_h, expected
                ));
            }
        }
    }
    mismatches
}

pub fn base_mass_flow_model_is_exact(project: &Project) -> bool {
    base_mass_flow_mismatches(project).is_empty()
}

/// Recovered optimized-flow formula for records where the optimizer produced
/// a positive result. The room heating load is shared between the room's
/// radiators in proportion to their HKD nominal output; the H1024 help factor
/// 1.164 and the optimized return temperature are then used exactly as for
/// the base flow.
pub fn recovered_optimized_mass_flow_kg_h(
    room_load_w: f64,
    radiator_output_w: f64,
    total_radiator_output_w: f64,
    supply_temperature_c: f64,
    optimized_return_temperature_c: f64,
) -> Option<f64> {
    let delta = (supply_temperature_c - optimized_return_temperature_c).abs();
    if !room_load_w.is_finite()
        || !radiator_output_w.is_finite()
        || !total_radiator_output_w.is_finite()
        || !delta.is_finite()
        || room_load_w <= 0.0
        || radiator_output_w <= 0.0
        || total_radiator_output_w <= 0.0
        || delta == 0.0
    {
        return None;
    }
    let allocated_load = room_load_w * radiator_output_w / total_radiator_output_w;
    let raw = allocated_load / (delta * WATER_HEAT_CAPACITY_WH_PER_KG_K);
    Some((raw * 10.0).round() / 10.0)
}

/// Port of H1024 `FUN_1001a760` with its actual five cdecl arguments:
/// flow and return temperature, target output, mode, and alternate flag.
///
/// Mode `E` returns zero. If `gleich(flow-return, 0)` holds, the return
/// temperature is nudged to `flow-0.2` (normal flag) or `flow+0.2`; the result
/// is `ffcc(target_output / (abs(flow-return) * 1.164), 1)`. This wrapper is
/// used for the optimized mass-flow chain in `optimized-returns`; the older
/// share-formula helper remains for the recovered HKD invariant audit.
pub fn h1024_mass_flow_1001a760(
    flow_temperature_c: f64,
    return_temperature_c: f64,
    target_output_w: f64,
    mode: char,
    alternate_flag: bool,
) -> f64 {
    if mode == 'E' {
        return 0.0;
    }
    let mut return_temperature = return_temperature_c;
    if h1024_gleich(flow_temperature_c - return_temperature, 0.0) {
        return_temperature = if alternate_flag {
            flow_temperature_c + 0.2
        } else {
            flow_temperature_c - 0.2
        };
    }
    ffcc_round(
        target_output_w
            / ((flow_temperature_c - return_temperature).abs() * WATER_HEAT_CAPACITY_WH_PER_KG_K),
        1,
    )
}

/// Gespeicherte Werte des zweiten Passes, die bei abgeschalteter Optimierung null sein müssen.
pub fn stale_optimization_fields(radiator: &Radiator) -> bool {
    radiator.return_temperature_optimized_c != 0.0
        || radiator.mass_flow_optimized_kg_h != 0.0
        || radiator.volume_flow_optimized_l_per_h != 0.0
        || radiator.kv_optimized != 0.0
        || radiator.control_deviation_optimized_k != 0.0
        || radiator.preset_with_heating_load.is_some()
}

/// Gespeicherte Dichte gegen die Stoffwerttabelle bei Vorlauftemperatur.
pub fn density_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for radiator in &project.radiators {
        let Some(room) = radiator.room_index.and_then(|i| project.rooms.get(i)) else {
            continue;
        };
        let expected = water_density_kg_per_m3(room.supply_temperature_c);
        if (radiator.density_kg_per_m3 - expected).abs() > 1e-9 * expected.abs().max(1.0) {
            mismatches.push(format!(
                "{} {} (stored {:.3}, recomputed {expected:.3})",
                radiator.key, radiator.sequence, radiator.density_kg_per_m3
            ));
        }
    }
    mismatches
}

/// Heizkörper, bei denen mindestens eine der internen Beziehungen mangels
/// Last, Leistung oder Spreizung nicht verglichen werden kann.
pub fn unchecked_radiators(project: &Project) -> Vec<String> {
    let mut out = Vec::new();
    for (index, room) in project.rooms.iter().enumerate() {
        let delta = (room.supply_temperature_c - room.return_temperature_c).abs();
        for radiator in project.radiators_for_room(index) {
            let reason = if recomputed_oversizing_factor(project, index).is_none() {
                "Raum ohne Heizlast oder Heizkörperleistung"
            } else if recovered_base_mass_flow_kg_h(radiator.output_w, delta).is_none() {
                "keine Leistung oder keine Spreizung"
            } else {
                continue;
            };
            out.push(format!("{}: {reason}", radiator.key));
        }
    }
    out
}

/// Optimized HKD mass-flow values on rooms with the FB7 second-pass gate
/// enabled that disagree with the recovered per-radiator share formula.
/// Gate-disabled rooms are skipped (the optimizer produced no result).
pub fn optimized_mass_flow_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for (room_index, room) in project.rooms.iter().enumerate() {
        let total_output = radiator_output_sum_w(project, room_index);
        check_room_flows(project, &mut mismatches, room_index, room, total_output);
    }
    mismatches
}

fn check_room_flows(
    project: &Project,
    mismatches: &mut Vec<String>,
    room_index: usize,
    room: &Room,
    total_output: f64,
) {
    for radiator in project.radiators_for_room(room_index) {
        if !room.radiator_optimization_enabled {
            if stale_optimization_fields(radiator) {
                mismatches.push(format!(
                    "{} {} (Optimierung im Raum aus, gespeicherte Optimierungswerte nicht null)",
                    radiator.key, radiator.sequence
                ));
            }
            continue;
        }
        let Some(expected) = recovered_optimized_mass_flow_kg_h(
            room.radiator_load_w(),
            radiator.output_w,
            total_output,
            room.supply_temperature_c,
            radiator.return_temperature_optimized_c,
        ) else {
            if radiator.mass_flow_optimized_kg_h != 0.0 {
                mismatches.push(format!(
                    "{} {} (stored {:.3}, nicht nachrechenbar)",
                    radiator.key, radiator.sequence, radiator.mass_flow_optimized_kg_h
                ));
            }
            continue;
        };
        if (radiator.mass_flow_optimized_kg_h - expected).abs() > 1e-9 {
            mismatches.push(format!(
                "{} {} (stored {:.3}, recomputed {:.3})",
                radiator.key, radiator.sequence, radiator.mass_flow_optimized_kg_h, expected
            ));
        }
    }
}

pub fn optimized_mass_flow_model_is_exact(project: &Project) -> bool {
    optimized_mass_flow_mismatches(project).is_empty()
}

/// H1024 helper `FUN_1001a1a0`: logarithmic mean temperature difference
/// between a flow/return pair and a room/reference temperature. When the two
/// absolute differences are equal (or one is zero), the pseudocode falls back
/// to the arithmetic mean. The helper is called from `hkNachrechnen` with
/// `tagHK+0x40`, the computed optimized return at `+0x14b8`, and the
/// room-temperature argument at `+0x50`.
///
/// The decompiled helper ends with `ffcc(&value, 3)`, which rounds to three
/// decimals. The rounding operation was recovered from SCVAQP24.dll's
/// exported `ffcc(double, uint)` implementation: `floor(value * 10^digits +
/// 0.5) / 10^digits`. This Rust helper includes that rounding.
/// There is no finite pre-check: for NaN, `gleich(NaN, 0)` is true, the
/// arithmetic fallback propagates NaN, and ffcc returns NaN inside `Some`.
/// The `Option` return type is retained for API compatibility; this helper no
/// longer produces None.
pub fn h1024_mean_temperature_difference_k(
    flow_temperature: f64,
    return_temperature: f64,
    room_temperature: f64,
) -> Option<f64> {
    Some(mean_temperature_difference_core(
        flow_temperature,
        return_temperature,
        room_temperature,
    ))
}

fn mean_temperature_difference_core(
    flow_temperature: f64,
    return_temperature: f64,
    room_temperature: f64,
) -> f64 {
    let d1 = (flow_temperature - room_temperature).abs();
    let d2 = (return_temperature - room_temperature).abs();
    let raw = if h1024_gleich(d1, 0.0) || h1024_gleich(d2, 0.0) || h1024_gleich(d1, d2) {
        (d1 + d2) / 2.0
    } else {
        (flow_temperature - return_temperature).abs() / (d1 / d2).ln()
    };
    ffcc_round(raw, 3)
}

/// SCVAQP24.dll exported `ffcc(double, uint)` rounding helper, imported and
/// called by H1024's calculation helpers. It computes
/// `floor(value * 10^digits + 0.5) / 10^digits`. Because it uses `floor`
/// directly, negative half-way values round toward positive infinity (for
/// example `ffcc(-1.5, 0) == -1.0`), unlike a symmetric half-away-from-zero
/// rounding helper.
pub fn ffcc_round(value: f64, digits: u32) -> f64 {
    let scale = 10.0_f64.powi(digits as i32);
    (value * scale + 0.5).floor() / scale
}

/// SCVAQP24 double equality helper `gleich(double,double)`, the negation of
/// `ungleich(double,double)`. The decompiled predicate treats
/// `(a-b <= -1e-8) || (1e-8 <= a-b)` as unequal, so values within 1e-8 are
/// equal. The comparison form is kept so NaN follows the C predicate behavior
/// (neither unequal comparison fires).
pub fn h1024_gleich(a: f64, b: f64) -> bool {
    !((a - b <= -1e-8) || (1e-8 <= a - b))
}

/// Constants read from H1024.dll at VA `0x10038028` (49.833) and
/// `0x10038030` (9.967). `FUN_1001a440` selects the first when its final
/// integer argument is zero and the second otherwise.
pub const H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K: f64 = 49.833;
pub const H1024_ALTERNATE_REFERENCE_MEAN_TEMPERATURE_DIFF_K: f64 = 9.967;

/// Arithmetic of H1024 helper `FUN_1001a440`, called by `FUN_1001a520`:
/// `reference_output_w * pow(mean_temperature_difference_k / reference, exponent)`.
///
/// The code selects reference 49.833 for integer argument zero (`tagHK` byte
/// +0xf8 is passed by `hkNachrechnen`) and 9.967 otherwise. The decompiled
/// helper ends with `ffcc(&value, 0)`, which rounds the arithmetic result to
/// a whole number using the recovered ffcc operation. Supplying the reference
/// value as the mean difference returns the reference output unchanged.
///
/// The decompiled arithmetic does not reject a negative mean difference: it
/// calls `pow` directly, so a negative base with a fractional exponent yields
/// NaN. This helper now performs no extra finite/negative validation either:
/// it follows `pow` and `ffcc` for all inputs and returns the result inside
/// `Some` (including NaN or infinity propagation). The `Option` return type is
/// retained for caller compatibility; this function no longer produces None.
pub fn h1024_scaled_radiator_output_w(
    reference_output_w: f64,
    mean_temperature_difference_k: f64,
    exponent: f64,
    alternate_reference: bool,
) -> Option<f64> {
    let reference = if alternate_reference {
        H1024_ALTERNATE_REFERENCE_MEAN_TEMPERATURE_DIFF_K
    } else {
        H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K
    };
    let raw = reference_output_w * (mean_temperature_difference_k / reference).powf(exponent);
    Some(ffcc_round(raw, 0))
}

/// Subsequent arithmetic in H1024 `FUN_1001a520`: after producing the scaled
/// output, the caller multiplies it by `(1 - deduction_percent * 0.01)` and
/// applies `ffcc(...,0)`. This helper covers that valid-path arithmetic only;
/// the decompiled temperature guard before it is not encoded here. There is
/// no finite check on `deduction_percent` in the original; a NaN deduction
/// propagates NaN through the product and ffcc, which this helper now also
/// returns as `Some(NaN)`.
pub fn h1024_output_after_deduction_w(
    reference_output_w: f64,
    mean_temperature_difference_k: f64,
    exponent: f64,
    deduction_percent: f64,
    alternate_reference: bool,
) -> Option<f64> {
    h1024_scaled_radiator_output_w(
        reference_output_w,
        mean_temperature_difference_k,
        exponent,
        alternate_reference,
    )
    .map(|scaled| ffcc_round((1.0 - deduction_percent * 0.01) * scaled, 0))
}

/// The two temperature guards at the top of H1024 `FUN_1001a520`, verified
/// against the x86 disassembly at `0x1001a53e-0x1001a5d8`. `alternate_flag`
/// is the final integer argument passed to the helper (tagHK byte `+0xf8`).
/// The assembly uses `comisd` followed by `jbe`/`ja`; unordered NaN inputs
/// take the failing branch and the function returns `0.0` via `fldz`.
pub fn h1024_temperature_guard_passes(
    flow_temperature: f64,
    return_temperature: f64,
    room_temperature: f64,
    alternate_flag: bool,
) -> bool {
    if alternate_flag {
        return_temperature > flow_temperature + 1.9
            && return_temperature > 0.0
            && flow_temperature > 0.0
    } else {
        flow_temperature > return_temperature + 1.9
            && flow_temperature > 0.0
            && return_temperature > 0.0
            && return_temperature > room_temperature + 0.4
    }
}

/// Arithmetic of H1024 helper `FUN_1001a6d0(a,b,c)`:
/// `a * 0.13 * (b - c)`, followed by `ffcc(...,3)` rounding.
///
/// In `hkNachrechnen` it is called with tagHK `+0xb8`, `+0x50`, `+0xc0` only
/// when byte `+0xa8` is non-zero. The result is stored at `+0x248`, then
/// multiplied by tagHK `+0xb0`. No semantic field names are asserted here.
pub fn h1024_linear_difference_1001a6d0(a: f64, b: f64, c: f64) -> f64 {
    ffcc_round(a * 0.13 * (b - c), 3)
}

/// Arithmetic and flag of H1024 helper `FUN_1001b030(flag,a,b,d,out)`.
/// `out` is zero unless the flag is set, `d` is non-zero according to
/// `gleich`, and `a > 0`; then `out = b * 100 / a`. The returned boolean is
/// `a * 0.9 <= b` for the active branch and false for the short-circuited
/// branches. `hkNachrechnen` passes `tagHK[200]`, `+0xd0`, `+0x160`, `+0xd8`
/// and stores the flag at byte `+0x261`, output at `+0x1d30`.
pub fn h1024_limit_check_1001b030(flag: bool, a: f64, b: f64, d: f64) -> (bool, f64) {
    if !flag || h1024_gleich(d, 0.0) {
        return (false, 0.0);
    }
    let out = if a > 0.0 { b * 100.0 / a } else { 0.0 };
    (a * 0.9 <= b, out)
}

/// Arithmetic and returned flag of H1024 helper `FUN_1001aef0(p1..p7,p9)`.
/// The output slot starts at 0. A zero flag or `gleich(p1,0)` returns false.
/// Otherwise `d` is the recovered LMTD of `(p2,p3,p4)`,
/// `v = p5*0.001 * p6*0.001 * d`; when `p7 > 0`, output is `v*100/p7`;
/// the function returns false when `v <= p7` and `!gleich(v,p7)`, otherwise
/// true. The caller passes tagHK-derived arguments at offsets documented in
/// `hkNachrechnen`; their semantic names remain unproven.
#[derive(Clone, Copy, Debug)]
pub struct H1024RatioCheckInput {
    pub p1: f64,
    pub p2: f64,
    pub p3: f64,
    pub p4: f64,
    pub p5: f64,
    pub p6: f64,
    pub p7: f64,
    pub enabled: bool,
}

pub fn h1024_output_ratio_check_1001aef0(input: H1024RatioCheckInput) -> (bool, f64) {
    let H1024RatioCheckInput {
        p1,
        p2,
        p3,
        p4,
        p5,
        p6,
        p7,
        enabled,
    } = input;
    let mut out = 0.0;
    if !enabled || h1024_gleich(p1, 0.0) {
        return (false, out);
    }
    let mtd = mean_temperature_difference_core(p2, p3, p4);
    let v = p5 * 0.001 * p6 * 0.001 * mtd;
    if p7 > 0.0 {
        out = v * 100.0 / p7;
    }
    if v <= p7 && !h1024_gleich(v, p7) {
        return (false, out);
    }
    (true, out)
}

/// SCVAQP24 exported `scDurch(double,double)`: protected division returning
/// zero when the denominator is zero under `ungleich` (i.e. within 1e-8).
pub fn h1024_sc_durch(numerator: f64, denominator: f64) -> f64 {
    if h1024_gleich(denominator, 0.0) {
        0.0
    } else {
        numerator / denominator
    }
}

/// Arithmetic of H1024 helper `FUN_1001a890(p1,p2,p3)`:
/// `x = scDurch(p2*1000, p3); x = scDurch(x*0.0001, p1); return x*x*p3`.
/// Called four times from `getHK`; the physical meaning of the three
/// arguments and result is not asserted.
pub fn h1024_helper_1001a890(p1: f64, p2: f64, p3: f64) -> f64 {
    let x = h1024_sc_durch(p2 * 1000.0, p3);
    let x = h1024_sc_durch(x * 0.0001, p1);
    x * x * p3
}

/// Inputs for H1024 helper `FUN_1001a350(p1..p7, mode)`. `mode` is used with
/// the literal ASCII cases `'E'`, `'S'`, `'M'` in the decompiled helper.
#[derive(Clone, Copy, Debug)]
pub struct H1024FlowInput {
    pub p1: f64,
    pub p2: f64,
    pub p3: char,
    pub p4: f64,
    pub p5: f64,
    pub p6: f64,
    pub p7: f64,
}

/// Arithmetic of H1024 helper `FUN_1001a350`, called twice by `getHK`.
/// For mode `'E'`, returns p2 untouched. For `'S'`, first divides by p4
/// (protected by `gleich(p4,0)` → return 0) after multiplying by 1000.
/// For `'S'` and `'M'`, then scales by
/// `((p1−p5−p6)/1000 + (100−p7)×p6/100000) × value`. Any other non-`'E'`
/// mode skips both transformations. Except for `'E'`, `ffcc(...,0)` rounds
/// the result. Physical meanings of the parameters/modes are not asserted.
pub fn h1024_helper_1001a350(input: H1024FlowInput) -> f64 {
    let H1024FlowInput {
        p1,
        mut p2,
        p3: mode,
        p4,
        p5,
        p6,
        p7,
    } = input;
    if mode == 'E' {
        return p2;
    }
    if mode == 'S' {
        if h1024_gleich(p4, 0.0) {
            return 0.0;
        }
        p2 = (p2 * 1000.0) / p4;
    }
    if mode == 'S' || mode == 'M' {
        let factor = ((p1 - p5 - p6) / 1000.0) + ((100.0 - p7) * p6) / 100000.0;
        p2 *= factor;
    }
    ffcc_round(p2, 0)
}

/// Inputs for the catalog-backed heating output observed on the five supplied
/// DanBasic example projects. The catalog values are VDI 3805 Blatt 6:2022-01
/// record 710.02 fields 3 (specific heating output at 75/65/20 °C, in the
/// unit declared by the 700 mode) and 4 (heating exponent), together with
/// the 700 mode and correction fields used by H1024 `a350`.
#[derive(Clone, Copy, Debug)]
pub struct VdiRadiatorHeatingInput {
    /// VDI700 field8 performance-unit mode: `M` per metre, `S` per section,
    /// `A` absolute, `E` electric.
    pub mode: char,
    pub norm_heat_output_w: f64,
    pub heating_exponent: f64,
    pub length_mm: f64,
    /// VDI700 field9 section length in mm (`a350.p4`, used only by `S` mode).
    pub section_length_mm: f64,
    /// VDI700 field10 differential length (a350 p5).
    pub differential_length_mm: f64,
    /// VDI700 field11 blind length (a350 p6).
    pub blind_length_mm: f64,
    /// VDI700 field12 blind-length output reduction percent (a350 p7).
    pub blind_output_reduction_percent: f64,
    pub flow_temperature_c: f64,
    pub return_temperature_c: f64,
    pub room_temperature_c: f64,
    /// Percentage deduction applied by a520 after scaling (`tagHK+0x1b0`).
    /// Pass zero when checking the stored base output without a deduction.
    pub deduction_percent: f64,
}

/// Catalog-backed heating output for a radiator in the VDI 3805 Part 6 model.
///
/// The length/correction factor is applied and rounded first by the ported
/// `a350` helper using the row's actual mode and correction fields. The
/// temperature difference is then rounded to three decimals (`a1a0`), and
/// exponent scaling plus whole-watt rounding follow (`a440`). The recovered
/// a520 guard returns `Some(0.0)` when it fails; after a passing guard mode
/// `E` returns the a350 output unchanged. On the normal branch the scaled
/// result is multiplied by `1 - deduction_percent*0.01` and rounded once
/// more (`a520`). `Option` is retained; this entry point never returns `None`.
///
/// With deduction zero, the three ffcc roundings before deduction reproduce
/// all 64 stored HKD `output_w` values for the hierarchy-selected catalog
/// rows. Those five body rows are all mode `M` with zero length corrections;
/// other modes/nonzero corrections are passed faithfully to `a350` but are not
/// covered by the stored-output fixtures. The actual tagHK projection and
/// original runtime values remain unobserved; this does not replace the GUI's
/// stored-value path.
pub fn vdi_radiator_heating_output_w(input: VdiRadiatorHeatingInput) -> Option<f64> {
    let output_for_length = h1024_helper_1001a350(H1024FlowInput {
        p1: input.length_mm,
        p2: input.norm_heat_output_w,
        p3: input.mode,
        p4: input.section_length_mm,
        p5: input.differential_length_mm,
        p6: input.blind_length_mm,
        p7: input.blind_output_reduction_percent,
    });
    h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
        flow_temperature: input.flow_temperature_c,
        return_temperature: input.return_temperature_c,
        room_temperature: input.room_temperature_c,
        reference_output_w: output_for_length,
        exponent: input.heating_exponent,
        deduction_percent: input.deduction_percent,
        mode: input.mode,
        alternate_flag: false,
    })
}

/// Inputs for the successful numeric path of H1024 `FUN_1001a520`.
#[derive(Clone, Copy, Debug)]
pub struct H1024EffectiveOutputInput {
    pub flow_temperature: f64,
    pub return_temperature: f64,
    pub room_temperature: f64,
    pub reference_output_w: f64,
    pub exponent: f64,
    pub deduction_percent: f64,
    pub mode: char,
    pub alternate_flag: bool,
}

/// Compose H1024 `FUN_1001a520`, verified against its x86 disassembly:
/// a failed guard returns `Some(0.0)` (`fldz`); after a passing guard, mode
/// `'E'` returns the unscaled reference input (`param_6`) unchanged. The
/// normal branch applies LMTD/scaling, percentage deduction and rounding.
/// The `Option` return is retained for API compatibility and no longer
/// produces `None`. NaN inputs fail the guarded comparisons and therefore
/// return `Some(0.0)`. With `alternate_flag == true`, reversed temperatures
/// can pass the alternate guard but produce a negative LMTD; the original
/// `pow` then yields NaN, which this composition returns as `Some(NaN)`.
pub fn h1024_effective_radiator_output_w(input: H1024EffectiveOutputInput) -> Option<f64> {
    Some(h1024_effective_output_core(input))
}

fn h1024_effective_output_core(input: H1024EffectiveOutputInput) -> f64 {
    if !h1024_temperature_guard_passes(
        input.flow_temperature,
        input.return_temperature,
        input.room_temperature,
        input.alternate_flag,
    ) {
        return 0.0;
    }
    if input.mode == 'E' {
        return input.reference_output_w;
    }
    let mtd = mean_temperature_difference_core(
        input.flow_temperature,
        input.return_temperature,
        input.room_temperature,
    );
    h1024_output_after_deduction_w(
        input.reference_output_w,
        mtd,
        input.exponent,
        input.deduction_percent,
        input.alternate_flag,
    )
    .unwrap_or(f64::NAN)
}

/// Inputs of H1024 `FUN_1001a940` in the actual 11-argument cdecl order
/// recovered from its disassembly (`SUBAGENT_OPTIMIZER_TRACE.md`).
#[derive(Clone, Copy, Debug)]
pub struct H1024OptimizedReturnInput {
    /// p1: target/allocated heating output in watts.
    pub target_output_w: f64,
    /// p2: output at the design return temperature in watts.
    pub base_output_w: f64,
    /// p3: flow temperature in °C.
    pub flow_temperature_c: f64,
    /// p4: starting/design return temperature in °C.
    pub start_return_temperature_c: f64,
    /// p5: room temperature in °C.
    pub room_temperature_c: f64,
    /// p6: length-scaled reference output from a350 in watts.
    pub reference_output_w: f64,
    /// p7: catalogue heating exponent.
    pub exponent: f64,
    /// p8: catalogue performance-unit mode.
    pub mode: char,
    /// p9: a520 deduction percentage (`tagHK+0x1b0`; zero in the DB8 path).
    pub deduction_percent: f64,
    /// p10: zero for the heating search, non-zero for the alternate/cooling
    /// direction and boundaries.
    pub cooling_branch: bool,
    /// p11: alternate reference flag forwarded to a520 (`false` → 49.833 K).
    pub alternate_reference: bool,
}

/// Port of H1024 `FUN_1001a940`: search a return-temperature candidate in
/// 0.1 K steps minimizing `abs(a520(...) - target_output_w)`.
///
/// Candidates begin at the design return temperature. In the heating branch
/// (`p10 == 0`) they decrease while above `room + 2.0`; if the current error
/// becomes strictly worse than the best, the routine steps back and returns
/// the previous candidate. The other branch increases candidates while below
/// `flow - 2.1` and mirrors the stepping rules. `x` is updated by repeated
/// IEEE-754 addition/subtraction of 0.1 (not decimal k*0.1); only normal loop
/// exit applies `ffcc(x,1)`. Three recovered `gleich` early exits return
/// unrounded values: target≈0 → room+2, target≈base → start, exponent≈0 → start.
///
/// The dead a760 result calls in the original do not affect this return
/// value and are omitted. The 60 positive stored optimized-return values are
/// reproduced exactly in the heating/DB8 path. Branch B and early exits have
/// derived static test vectors; the cooling/alternate branches are ported
/// from assembly but are not numerically exercised by current tests.
pub fn h1024_optimized_return_temperature_c(input: H1024OptimizedReturnInput) -> f64 {
    let H1024OptimizedReturnInput {
        target_output_w: target,
        base_output_w: base,
        flow_temperature_c: flow,
        start_return_temperature_c: start,
        room_temperature_c: room,
        reference_output_w: reference,
        exponent,
        mode,
        deduction_percent,
        cooling_branch,
        alternate_reference,
    } = input;
    if h1024_gleich(target, 0.0) {
        return room + 2.0;
    }
    if h1024_gleich(target, base) {
        return start;
    }
    if h1024_gleich(exponent, 0.0) {
        return start;
    }

    let mut x = start;
    let mut best_error = 0.0;
    let mut first = true;
    let evaluated = |return_temperature_c: f64| {
        h1024_effective_output_core(H1024EffectiveOutputInput {
            flow_temperature: flow,
            return_temperature: return_temperature_c,
            room_temperature: room,
            reference_output_w: reference,
            exponent,
            deduction_percent,
            mode,
            alternate_flag: alternate_reference,
        })
    };

    // The original's `comisd` + `jbe` selects this branch for p1 <= p2 and
    // also for unordered comparisons; `!(target > base)` preserves both.
    if target.is_nan() || base.is_nan() || target <= base {
        // Opposing pre-adjustments are not always bit-neutral in IEEE-754.
        if cooling_branch {
            x -= 0.1;
            x += 0.1;
        } else {
            x += 0.1;
            x -= 0.1;
        }
        search_upper_return(
            target,
            room,
            cooling_branch,
            &mut x,
            &mut best_error,
            &mut first,
            evaluated,
        );
    } else {
        if cooling_branch {
            x += 0.1;
            x -= 0.1;
        } else {
            x -= 0.1;
            x += 0.1;
        }
        search_lower_return(
            target,
            flow,
            cooling_branch,
            &mut x,
            best_error,
            first,
            evaluated,
        );
    }
    ffcc_round(x, 1)
}

fn search_upper_return(
    target: f64,
    room: f64,
    cooling_branch: bool,
    x: &mut f64,
    best_error: &mut f64,
    first: &mut bool,
    evaluated: impl Fn(f64) -> f64,
) {
    loop {
        let error = (evaluated(*x) - target).abs();
        if *first || error < *best_error {
            *first = false;
            *best_error = error;
        }
        if *best_error < error {
            *x += if cooling_branch { -0.1 } else { 0.1 };
            break;
        }
        let continue_search = within_upper_bound(*x, room, cooling_branch);
        if !continue_search {
            break;
        }
        *x += if cooling_branch { 0.1 } else { -0.1 };
    }
}

fn search_lower_return(
    target: f64,
    flow: f64,
    cooling_branch: bool,
    x: &mut f64,
    mut best_error: f64,
    mut first: bool,
    evaluated: impl Fn(f64) -> f64,
) {
    loop {
        let error = (evaluated(*x) - target).abs();
        if first || error < best_error {
            first = false;
            best_error = error;
        }
        if best_error < error {
            *x += if cooling_branch { 0.1 } else { -0.1 };
            break;
        }
        let continue_search = within_lower_bound(*x, flow, cooling_branch);
        if !continue_search {
            break;
        }
        *x += if cooling_branch { -0.1 } else { 0.1 };
    }
}
fn within_upper_bound(x: f64, room: f64, cooling_branch: bool) -> bool {
    if cooling_branch {
        x < room - 2.0
    } else {
        x > room + 2.0
    }
}
fn within_lower_bound(x: f64, flow: f64, cooling_branch: bool) -> bool {
    if cooling_branch {
        x > flow + 1.9
    } else {
        x < flow - 2.1
    }
}

/// Inputs of the pure scan core recovered from H1024
/// `hkLeistungRueckrechnen` (`0x10018470`). This deliberately does not model
/// `getHK`, `hkNachrechnen`, tagHK mutation or the caller context; those have
/// no DB8 static caller or stored oracle yet.
#[derive(Clone, Copy, Debug)]
pub struct H1024BackcalcInput {
    pub old_flow_temperature_c: f64,
    pub room_temperature_c: f64,
    pub reference_output_w: f64,
    pub exponent: f64,
    pub mode: char,
    pub design_mass_flow_kg_h: f64,
}

/// Outputs of the recovered back-calculation scan. `evaluated_return` is the
/// candidate whose output/mass were stored; `return_temperature_next_c` is
/// the post-increment value written to `tagHK+0x14b8` by the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct H1024BackcalcResult {
    pub output_w: f64,
    pub evaluated_return_temperature_c: f64,
    pub return_temperature_next_c: f64,
    pub mass_flow_kg_h: f64,
    pub iterations: usize,
    pub stopped_on_mass_threshold: bool,
}

/// Pure port of the 0.1 K scan in H1024 `hkLeistungRueckrechnen`.
///
/// Returns `None` only when the original outer range check rejects
/// (`(room+2)+2 > old_flow` for ordered values). Candidates start at
/// `room+2` and advance by repeated IEEE-754 `+0.1`. Each evaluation uses
/// `a1a0(old_flow,candidate,room)`, `a440(ref, mtd, exponent, false)` and
/// `a760(old_flow,candidate,scaled,mode,false)` with normal flag. After each
/// evaluation the candidate is incremented; if the design mass threshold is
/// not exceeded, the next candidate is evaluated while it is below
/// `old_flow-2.0` or `gleich` to it. Natural exhaustion still returns `Some`
/// with `stopped_on_mass_threshold=false`; the original falls into the same
/// success block.
pub fn h1024_backcalc_scan(input: H1024BackcalcInput) -> Option<H1024BackcalcResult> {
    if !input.old_flow_temperature_c.is_finite()
        || !input.room_temperature_c.is_finite()
        || !input.reference_output_w.is_finite()
        || !input.exponent.is_finite()
        || !input.design_mass_flow_kg_h.is_finite()
    {
        return None;
    }
    let mut candidate = input.room_temperature_c + 2.0;
    if candidate + 2.0 > input.old_flow_temperature_c {
        return None;
    }
    let bound = input.old_flow_temperature_c - 2.0;
    let mut iterations = 0usize;
    loop {
        let mtd = h1024_mean_temperature_difference_k(
            input.old_flow_temperature_c,
            candidate,
            input.room_temperature_c,
        )
        .unwrap_or(f64::NAN);
        let output =
            h1024_scaled_radiator_output_w(input.reference_output_w, mtd, input.exponent, false)
                .unwrap_or(f64::NAN);
        let mass = h1024_mass_flow_1001a760(
            input.old_flow_temperature_c,
            candidate,
            output,
            input.mode,
            false,
        );
        let evaluated = candidate;
        candidate += 0.1;
        iterations += 1;
        if input.design_mass_flow_kg_h <= mass {
            return Some(H1024BackcalcResult {
                output_w: output,
                evaluated_return_temperature_c: evaluated,
                return_temperature_next_c: candidate,
                mass_flow_kg_h: mass,
                iterations,
                stopped_on_mass_threshold: true,
            });
        }
        if candidate < bound || h1024_gleich(candidate, bound) {
            continue;
        }
        return Some(H1024BackcalcResult {
            output_w: output,
            evaluated_return_temperature_c: evaluated,
            return_temperature_next_c: candidate,
            mass_flow_kg_h: mass,
            iterations,
            stopped_on_mass_threshold: false,
        });
    }
}

/// Recovered 90/70 design pass helper: normal-flag a520 at90/70 and the
/// corresponding a760 mass threshold used by the back-calculation scan.
/// `a940` takes its target==base early exit here when `+0xf8==0`, so the
/// design return stays70; this helper models that recovered normal path.
pub fn h1024_backcalc_design_90_70(
    room_temperature_c: f64,
    reference_output_w: f64,
    exponent: f64,
    mode: char,
    deduction_percent: f64,
) -> (f64, f64) {
    let output = h1024_effective_output_core(H1024EffectiveOutputInput {
        flow_temperature: 90.0,
        return_temperature: 70.0,
        room_temperature: room_temperature_c,
        reference_output_w,
        exponent,
        deduction_percent,
        mode,
        alternate_flag: false,
    });
    let mass = h1024_mass_flow_1001a760(90.0, 70.0, output, mode, false);
    (output, mass)
}

/// Pure representation of the post-state written by a successful
/// `hkLeistungRueckrechnen` run. It makes the original side effects explicit
/// without mutating a tagHK struct: flow/return are permanently set to90/70,
/// the old flow is only retained as a local, and the scan results overwrite
/// the output/mass/optimized-return fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct H1024BackcalcPostState {
    pub saved_old_flow_temperature_c: f64,
    pub flow_temperature_c_after: f64,
    pub return_temperature_c_after: f64,
    pub design_output_w: f64,
    pub design_mass_flow_threshold_kg_h: f64,
    pub output_w: f64,
    pub evaluated_return_temperature_c: f64,
    pub return_temperature_next_c: f64,
    pub mass_flow_kg_h: f64,
    pub iterations: usize,
    pub stopped_on_mass_threshold: bool,
}

/// Composes the recovered 90/70 design pass with the scan and returns the
/// resulting side-effect state for the normal pure model. The original's
/// getHK/hkNachrechnen tagHK orchestration is represented only through the
/// already-ported design helper; no DB8 caller or stored oracle exists.
pub fn h1024_backcalc_run(
    old_flow_temperature_c: f64,
    room_temperature_c: f64,
    reference_output_w: f64,
    exponent: f64,
    mode: char,
    deduction_percent: f64,
) -> Option<H1024BackcalcPostState> {
    let (design_output_w, design_mass_flow_threshold_kg_h) = h1024_backcalc_design_90_70(
        room_temperature_c,
        reference_output_w,
        exponent,
        mode,
        deduction_percent,
    );
    let scan = h1024_backcalc_scan(H1024BackcalcInput {
        old_flow_temperature_c,
        room_temperature_c,
        reference_output_w,
        exponent,
        mode,
        design_mass_flow_kg_h: design_mass_flow_threshold_kg_h,
    })?;
    Some(H1024BackcalcPostState {
        saved_old_flow_temperature_c: old_flow_temperature_c,
        flow_temperature_c_after: 90.0,
        return_temperature_c_after: 70.0,
        design_output_w,
        design_mass_flow_threshold_kg_h,
        output_w: scan.output_w,
        evaluated_return_temperature_c: scan.evaluated_return_temperature_c,
        return_temperature_next_c: scan.return_temperature_next_c,
        mass_flow_kg_h: scan.mass_flow_kg_h,
        iterations: scan.iterations,
        stopped_on_mass_threshold: scan.stopped_on_mass_threshold,
    })
}

/// Shared result of recomputing a radiator's FB7-gated optimized return/mass
/// from catalog and room data. Used by `optimized-returns` and radiator detail
/// in the GUI; only valid when the room's optimization gate is enabled.
#[derive(Clone, Copy, Debug)]
pub struct OptimizedReturnRecompute {
    pub reference_output_w: f64,
    pub base_output_w: f64,
    pub target_output_w: f64,
    pub computed_return_temperature_c: f64,
    pub computed_mass_flow_kg_h: f64,
    pub base_output_exact: bool,
    pub return_temperature_exact: bool,
    pub mass_flow_exact: bool,
}

/// Recompute optimized return temperature and mass flow for one radiator
/// using the selected catalog row, actual base a520 output, allocated load
/// share and the recovered a940/a760 path.
pub fn recompute_optimized_return(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    total_radiator_output_w: f64,
) -> Option<OptimizedReturnRecompute> {
    let reference_output_w = h1024_helper_1001a350(H1024FlowInput {
        p1: radiator.length_mm,
        p2: row.norm_heat_output_w,
        p3: row.mode,
        p4: row.section_length_mm,
        p5: row.differential_length_mm,
        p6: row.blind_length_mm,
        p7: row.blind_output_reduction_percent,
    });
    let base_output_w = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
        mode: row.mode,
        norm_heat_output_w: row.norm_heat_output_w,
        heating_exponent: row.heating_exponent,
        length_mm: radiator.length_mm,
        section_length_mm: row.section_length_mm,
        differential_length_mm: row.differential_length_mm,
        blind_length_mm: row.blind_length_mm,
        blind_output_reduction_percent: row.blind_output_reduction_percent,
        flow_temperature_c: room.supply_temperature_c,
        return_temperature_c: room.return_temperature_c,
        room_temperature_c: room.indoor_temperature_c,
        deduction_percent: 0.0,
    })?;
    if total_radiator_output_w == 0.0 {
        return None;
    }
    let target_output_w = room.radiator_load_w() * radiator.output_w / total_radiator_output_w;
    let computed_return_temperature_c =
        h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
            target_output_w,
            base_output_w,
            flow_temperature_c: room.supply_temperature_c,
            start_return_temperature_c: room.return_temperature_c,
            room_temperature_c: room.indoor_temperature_c,
            reference_output_w,
            exponent: row.heating_exponent,
            mode: row.mode,
            deduction_percent: 0.0,
            cooling_branch: false,
            alternate_reference: false,
        });
    let computed_mass_flow_kg_h = h1024_mass_flow_1001a760(
        room.supply_temperature_c,
        computed_return_temperature_c,
        target_output_w,
        row.mode,
        false,
    );
    Some(OptimizedReturnRecompute {
        reference_output_w,
        base_output_w,
        target_output_w,
        computed_return_temperature_c,
        computed_mass_flow_kg_h,
        base_output_exact: base_output_w == radiator.output_w,
        return_temperature_exact: computed_return_temperature_c
            == radiator.return_temperature_optimized_c,
        mass_flow_exact: computed_mass_flow_kg_h == radiator.mass_flow_optimized_kg_h,
    })
}

/// Fully recomputed base/optimized hydraulic values for one radiator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiatorChainResult {
    pub density_kg_per_m3: f64,
    pub reference_output_w: f64,
    pub base_output_w: f64,
    pub base_mass_flow_kg_h: f64,
    pub base_volume_flow_l_per_h: f64,
    pub optimized: Option<RadiatorOptimizedChain>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiatorOptimizedChain {
    pub compared_return_temperature_c: f64,
    pub mass_flow_kg_h: f64,
    pub volume_flow_l_per_h: f64,
}

/// Stillstand ist ein gültiger Zustand (Last null oder Spreizung unter 1,9 K).
fn chain_volume_l_per_h(mass_flow_kg_h: f64, density_kg_per_m3: f64) -> Option<f64> {
    if mass_flow_kg_h == 0.0 {
        return Some(0.0);
    }
    volume_flow_from_mass_l_per_h(mass_flow_kg_h, density_kg_per_m3)
}

/// Forward chain for one catalog-selected radiator: M21D density → a350
/// reference → a520/a440 base output → a760 base mass → volume; and, only
/// when the FB7 gate is enabled, a940 optimized return → a760 optimized mass
/// → volume. Sizing target is the current room-load share weighted by the
/// stored nominal output. Returns `None` if a non-finite/invalid intermediate
/// prevents the chain (normal fixtures always succeed).
pub fn recompute_radiator_chain(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    total_radiator_output_w: f64,
) -> Option<RadiatorChainResult> {
    let density_kg_per_m3 = water_density_kg_per_m3(room.supply_temperature_c);
    let reference_output_w = h1024_helper_1001a350(H1024FlowInput {
        p1: radiator.length_mm,
        p2: row.norm_heat_output_w,
        p3: row.mode,
        p4: row.section_length_mm,
        p5: row.differential_length_mm,
        p6: row.blind_length_mm,
        p7: row.blind_output_reduction_percent,
    });
    let base_output_w = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
        mode: row.mode,
        norm_heat_output_w: row.norm_heat_output_w,
        heating_exponent: row.heating_exponent,
        length_mm: radiator.length_mm,
        section_length_mm: row.section_length_mm,
        differential_length_mm: row.differential_length_mm,
        blind_length_mm: row.blind_length_mm,
        blind_output_reduction_percent: row.blind_output_reduction_percent,
        flow_temperature_c: room.supply_temperature_c,
        return_temperature_c: room.return_temperature_c,
        room_temperature_c: room.indoor_temperature_c,
        deduction_percent: 0.0,
    })?;
    let base_mass_flow_kg_h = h1024_mass_flow_1001a760(
        room.supply_temperature_c,
        room.return_temperature_c,
        base_output_w,
        row.mode,
        false,
    );
    let base_volume_flow_l_per_h = chain_volume_l_per_h(base_mass_flow_kg_h, density_kg_per_m3)?;
    let optimized = if room.radiator_optimization_enabled {
        if total_radiator_output_w <= 0.0 {
            return None;
        }
        let target_output_w = room.radiator_load_w() * radiator.output_w / total_radiator_output_w;
        let compared_return_temperature_c =
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w,
                base_output_w,
                flow_temperature_c: room.supply_temperature_c,
                start_return_temperature_c: room.return_temperature_c,
                room_temperature_c: room.indoor_temperature_c,
                reference_output_w,
                exponent: row.heating_exponent,
                mode: row.mode,
                deduction_percent: 0.0,
                cooling_branch: false,
                alternate_reference: false,
            });
        let mass_flow_kg_h = h1024_mass_flow_1001a760(
            room.supply_temperature_c,
            compared_return_temperature_c,
            target_output_w,
            row.mode,
            false,
        );
        let volume_flow_l_per_h = chain_volume_l_per_h(mass_flow_kg_h, density_kg_per_m3)?;
        Some(RadiatorOptimizedChain {
            compared_return_temperature_c,
            mass_flow_kg_h,
            volume_flow_l_per_h,
        })
    } else {
        None
    };
    Some(RadiatorChainResult {
        density_kg_per_m3,
        reference_output_w,
        base_output_w,
        base_mass_flow_kg_h,
        base_volume_flow_l_per_h,
        optimized,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_project;
    use std::path::PathBuf;

    #[test]
    fn factor_is_output_sum_over_room_load_on_all_samples() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let mut checked = 0usize;
        let mut optimized_checked = 0usize;
        for sample in 1..=5 {
            let project =
                load_project(root.join(format!("sample{sample}")).join("ddb8.db3")).unwrap();
            let mismatches = oversizing_mismatches(&project);
            assert!(mismatches.is_empty(), "sample {sample}: {mismatches:?}");
            let flow_mismatches = volume_flow_mismatches(&project);
            assert!(
                flow_mismatches.is_empty(),
                "sample {sample}: {flow_mismatches:?}"
            );
            assert!(volume_flow_model_is_exact(&project));
            let mass_mismatches = base_mass_flow_mismatches(&project);
            assert!(
                mass_mismatches.is_empty(),
                "sample {sample}: {mass_mismatches:?}"
            );
            assert!(base_mass_flow_model_is_exact(&project));
            let optimized_mismatches = optimized_mass_flow_mismatches(&project);
            assert!(
                optimized_mismatches.is_empty(),
                "sample {sample}: {optimized_mismatches:?}"
            );
            assert!(optimized_mass_flow_model_is_exact(&project));
            optimized_checked += project
                .radiators
                .iter()
                .filter(|radiator| radiator.mass_flow_optimized_kg_h > 0.0)
                .count();
            checked += project.radiators.len();
        }
        assert_eq!(checked, 64, "14+14+14+14+8 stored HKD records");
        assert_eq!(
            optimized_checked, 60,
            "four stored optimized values are zero"
        );
    }

    #[test]
    fn mean_temperature_difference_matches_log_mean_and_fallback() {
        let value = h1024_mean_temperature_difference_k(56.0, 37.8, 20.0).unwrap();
        assert_eq!(value, 25.841);
        // Equal absolute differences: the pseudocode takes the arithmetic mean.
        assert_eq!(
            h1024_mean_temperature_difference_k(50.0, 10.0, 30.0),
            Some(20.0)
        );
        // Zero distance on one side: also arithmetic mean rather than log(0).
        assert_eq!(
            h1024_mean_temperature_difference_k(20.0, 30.0, 20.0),
            Some(5.0)
        );
        assert!(
            h1024_mean_temperature_difference_k(f64::NAN, 30.0, 20.0)
                .is_some_and(|value| value.is_nan())
        );
        assert_eq!(ffcc_round(1.23456, 3), 1.235);
        assert_eq!(ffcc_round(1.2344, 3), 1.234);
        assert_eq!(ffcc_round(1.5, 0), 2.0);
        assert_eq!(ffcc_round(-1.5, 0), -1.0);
        assert_eq!(ffcc_round(-1.23456, 3), -1.235);
    }

    #[test]
    fn scaled_output_uses_recovered_reference_constants() {
        let same = h1024_scaled_radiator_output_w(
            1000.0,
            H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K,
            1.3,
            false,
        )
        .unwrap();
        assert!((same - 1000.0).abs() < 1e-12, "{same}");
        let alternate = h1024_scaled_radiator_output_w(1000.0, 49.833, 1.0, true).unwrap();
        assert_eq!(alternate, 5000.0);
        let corrected =
            h1024_scaled_radiator_output_w(1000.0, 25.84050938015442, 1.3, false).unwrap();
        assert_eq!(corrected, 426.0);
        // Negative base with fractional exponent: original pow yields NaN.
        assert!(
            h1024_scaled_radiator_output_w(1000.0, -1.0, 1.3, false)
                .is_some_and(|value| value.is_nan())
        );
        assert_eq!(
            h1024_scaled_radiator_output_w(1000.0, -1.0, 1.0, false),
            Some(-20.0)
        );
        assert_eq!(
            h1024_scaled_radiator_output_w(1000.0, -1.0, 2.0, false),
            Some(0.0)
        );
        assert!(
            h1024_scaled_radiator_output_w(1000.0, f64::NAN, 1.3, false)
                .is_some_and(|value| value.is_nan())
        );
    }

    #[test]
    fn output_after_deduction_rounds_the_post_percentage_value() {
        let full = h1024_output_after_deduction_w(
            1000.0,
            H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K,
            1.3,
            0.0,
            false,
        )
        .unwrap();
        assert_eq!(full, 1000.0);
        let reduced = h1024_output_after_deduction_w(
            1000.0,
            H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K,
            1.3,
            10.0,
            false,
        )
        .unwrap();
        assert_eq!(reduced, 900.0);
        let reduced_after_scaling =
            h1024_output_after_deduction_w(1000.0, 25.84050938015442, 1.3, 10.0, false).unwrap();
        assert_eq!(reduced_after_scaling, 383.0);
        assert!(
            h1024_output_after_deduction_w(1000.0, 49.833, 1.3, f64::NAN, false)
                .is_some_and(|value| value.is_nan())
        );
    }

    #[test]
    fn temperature_guard_matches_both_decompiled_branches() {
        assert!(h1024_temperature_guard_passes(56.0, 37.8, 20.0, false));
        assert!(h1024_temperature_guard_passes(70.0, 29.4, 20.0, false));
        assert!(!h1024_temperature_guard_passes(39.5, 37.8, 20.0, false));
        assert!(!h1024_temperature_guard_passes(40.0, 20.3, 20.0, false));
        assert!(h1024_temperature_guard_passes(29.4, 70.0, 20.0, true));
        assert!(!h1024_temperature_guard_passes(70.0, 29.4, 20.0, true));
        assert!(!h1024_temperature_guard_passes(0.0, 29.4, 20.0, true));
        // x86 `comisd` followed by `jbe` takes the failing branch for unordered.
        assert!(!h1024_temperature_guard_passes(f64::NAN, 29.4, 20.0, false));
        assert!(!h1024_temperature_guard_passes(29.4, f64::NAN, 20.0, true));
    }

    #[test]
    fn linear_difference_helper_uses_recovered_factor_and_rounding() {
        assert_eq!(h1024_linear_difference_1001a6d0(10.0, 30.0, 20.0), 13.0);
        assert_eq!(h1024_linear_difference_1001a6d0(1.234, 10.0, 0.0), 1.604);
        assert_eq!(h1024_linear_difference_1001a6d0(0.0, 100.0, 20.0), 0.0);
    }

    #[test]
    fn gleich_uses_absolute_tolerance_one_e_minus_eight() {
        assert!(h1024_gleich(1.0, 1.0 + 5e-9));
        assert!(!h1024_gleich(1.0, 1.0 + 5e-8));
        assert!(h1024_gleich(f64::NAN, 1.0));
        // Equal within tolerance triggers the arithmetic-mean fallback.
        assert_eq!(
            h1024_mean_temperature_difference_k(50.0, 50.0 + 5e-9, 10.0),
            Some(40.0)
        );
    }

    #[test]
    fn percentage_limit_helper_matches_decompiled_short_circuits() {
        assert_eq!(
            h1024_limit_check_1001b030(false, 50.0, 60.9, 102.0),
            (false, 0.0)
        );
        let (passes, out) = h1024_limit_check_1001b030(true, 50.0, 60.9, 102.0);
        assert!(passes);
        assert!((out - 121.8).abs() < 1e-12);
        let (passes, out) = h1024_limit_check_1001b030(true, 50.0, 40.0, 102.0);
        assert!(!passes);
        assert!((out - 80.0).abs() < 1e-12);
        assert_eq!(
            h1024_limit_check_1001b030(true, 50.0, 60.9, 1e-9),
            (false, 0.0)
        );
        // With a==0 the decompiled code skips the out assignment but still
        // evaluates 0*0.9 <= b; b==40 makes that true.
        assert_eq!(
            h1024_limit_check_1001b030(true, 0.0, 40.0, 102.0),
            (true, 0.0)
        );
    }

    #[test]
    fn output_ratio_check_helper_matches_final_guard() {
        let base = H1024RatioCheckInput {
            p1: 1.0,
            p2: 56.0,
            p3: 37.8,
            p4: 20.0,
            p5: 1000.0,
            p6: 2000.0,
            p7: 40.0,
            enabled: true,
        };
        assert_eq!(
            h1024_output_ratio_check_1001aef0(H1024RatioCheckInput {
                enabled: false,
                ..base
            }),
            (false, 0.0)
        );
        assert_eq!(
            h1024_output_ratio_check_1001aef0(H1024RatioCheckInput { p1: 0.0, ..base }),
            (false, 0.0)
        );
        let (ok, out) = h1024_output_ratio_check_1001aef0(base);
        assert!(ok);
        assert!((out - 51.682 * 100.0 / 40.0).abs() < 1e-9, "{out}");
        let (ok, out) =
            h1024_output_ratio_check_1001aef0(H1024RatioCheckInput { p7: 60.0, ..base });
        assert!(!ok);
        assert!((out - 51.682 * 100.0 / 60.0).abs() < 1e-9, "{out}");
        // Equal within the 1e-8 tolerance passes the final guard.
        let (ok, _) =
            h1024_output_ratio_check_1001aef0(H1024RatioCheckInput { p7: 51.682, ..base });
        assert!(ok);
    }

    #[test]
    fn sc_durch_protected_division_uses_gleich_zero_tolerance() {
        assert_eq!(h1024_sc_durch(10.0, 2.0), 5.0);
        assert_eq!(h1024_sc_durch(10.0, 0.0), 0.0);
        assert_eq!(h1024_sc_durch(10.0, 5e-9), 0.0);
        assert_eq!(h1024_sc_durch(10.0, 5e-8), 200_000_000.0);
    }

    #[test]
    fn helper_1001a890_matches_recovered_protected_division_formula() {
        assert_eq!(h1024_helper_1001a890(0.1, 1.0, 2.0), 0.5);
        assert_eq!(h1024_helper_1001a890(0.1, 1.0, 0.0), 0.0);
        // A zero p1 makes the second protected division zero.
        assert_eq!(h1024_helper_1001a890(0.0, 1.0, 2.0), 0.0);
    }

    #[test]
    fn helper_1001a350_matches_all_mode_branches() {
        let base = H1024FlowInput {
            p1: 100.0,
            p2: 1000.0,
            p3: 'M',
            p4: 2.0,
            p5: 50.0,
            p6: 10.0,
            p7: 20.0,
        };
        assert_eq!(h1024_helper_1001a350(base), 48.0);
        assert_eq!(
            h1024_helper_1001a350(H1024FlowInput { p3: 'S', ..base }),
            24000.0
        );
        assert_eq!(
            h1024_helper_1001a350(H1024FlowInput { p3: 'E', ..base }),
            1000.0
        );
        assert_eq!(
            h1024_helper_1001a350(H1024FlowInput {
                p3: 'S',
                p4: 0.0,
                ..base
            }),
            0.0
        );
        assert_eq!(
            h1024_helper_1001a350(H1024FlowInput {
                p3: 'X',
                p2: 123.6,
                ..base
            }),
            124.0
        );
        assert_eq!(
            h1024_helper_1001a350(H1024FlowInput {
                p3: 'E',
                p2: 123.6,
                ..base
            }),
            123.6
        );
    }

    #[test]
    fn effective_output_composes_a520_success_path() {
        let base = H1024EffectiveOutputInput {
            flow_temperature: 56.0,
            return_temperature: 37.8,
            room_temperature: 20.0,
            reference_output_w: 1000.0,
            exponent: 1.3,
            deduction_percent: 10.0,
            mode: 'M',
            alternate_flag: false,
        };
        // LMTD 25.841 → scaled 426 → after 10% deduction 383.
        assert_eq!(h1024_effective_radiator_output_w(base), Some(383.0));
        assert_eq!(
            h1024_effective_radiator_output_w(H1024EffectiveOutputInput { mode: 'E', ..base }),
            Some(1000.0)
        );
        assert_eq!(
            h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
                return_temperature: 20.3,
                ..base
            }),
            Some(0.0)
        );
        assert_eq!(
            h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
                alternate_flag: true,
                ..base
            }),
            Some(0.0)
        );
        // Reversed temperatures pass the alternate guard, but yield a negative
        // LMTD; pow then produces NaN, propagated inside Some.
        assert!(
            h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
                flow_temperature: 29.4,
                return_temperature: 70.0,
                alternate_flag: true,
                ..base
            })
            .is_some_and(|value| value.is_nan())
        );
        assert_eq!(
            h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
                flow_temperature: f64::NAN,
                ..base
            }),
            Some(0.0)
        );
    }

    #[derive(serde::Deserialize)]
    struct VdiHeatingGolden {
        sample: usize,
        radiator_key: String,
        thickness_mm: f64,
        height_mm: f64,
        length_mm: f64,
        catalog_body_key: String,
        catalog_performance_key: String,
        construction_group_code: String,
        construction_type_code: String,
        mode: String,
        norm_heat_output_w: f64,
        heating_exponent: f64,
        section_length_mm: f64,
        differential_length_mm: f64,
        blind_length_mm: f64,
        blind_output_reduction_percent: f64,
        flow_temperature_c: f64,
        return_temperature_c: f64,
        room_temperature_c: f64,
        stored_output_w: f64,
    }

    #[test]
    fn catalog_backed_vdi_heating_output_matches_all_64_stored_hkd_outputs() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: Vec<VdiHeatingGolden> = serde_json::from_reader(
            std::fs::File::open(root.join("vdi-radiator-heating-golden.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(golden.len(), 64);
        let projects: Vec<Project> = (1..=5)
            .map(|sample| load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap())
            .collect();
        let mut per_sample = [0usize; 5];
        for row in &golden {
            let project = &projects[row.sample - 1];
            let radiator = project
                .radiators
                .iter()
                .find(|radiator| radiator.key == row.radiator_key)
                .unwrap_or_else(|| panic!("missing radiator {}", row.radiator_key));
            assert_eq!(radiator.thickness_mm, row.thickness_mm);
            assert_eq!(radiator.height_mm, row.height_mm);
            assert_eq!(radiator.length_mm, row.length_mm);
            assert_eq!(radiator.output_w, row.stored_output_w);
            assert_eq!(
                radiator.construction_group_code,
                row.construction_group_code
            );
            assert_eq!(radiator.construction_type_code, row.construction_type_code);
            assert!(row.catalog_body_key.starts_with("7000"));
            assert!(row.catalog_performance_key.starts_with("7102"));
            assert_eq!(row.catalog_body_key.len(), 18);
            assert_eq!(row.catalog_performance_key.len(), 23);
            let mode = row.mode.chars().next().expect("mode character");
            assert!(matches!(mode, 'M' | 'S' | 'A' | 'E'));
            let actual = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                mode,
                norm_heat_output_w: row.norm_heat_output_w,
                heating_exponent: row.heating_exponent,
                length_mm: row.length_mm,
                section_length_mm: row.section_length_mm,
                differential_length_mm: row.differential_length_mm,
                blind_length_mm: row.blind_length_mm,
                blind_output_reduction_percent: row.blind_output_reduction_percent,
                flow_temperature_c: row.flow_temperature_c,
                return_temperature_c: row.return_temperature_c,
                room_temperature_c: row.room_temperature_c,
                deduction_percent: 0.0,
            });
            assert_eq!(
                actual,
                Some(row.stored_output_w),
                "sample {} radiator {}",
                row.sample,
                row.radiator_key
            );
            per_sample[row.sample - 1] += 1;
        }
        assert_eq!(per_sample, [14, 14, 14, 14, 8]);

        // Unconditional catalog binding: the committed 29-row fixture contains
        // all five selected bodies plus every duplicate alternative and M/S/A
        // mode examples, so these checks also run without the installed DB.
        let catalog_rows =
            crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3"))
                .expect("committed catalog fixture");
        assert_eq!(catalog_rows.len(), 29);
        assert_eq!(
            catalog_rows.iter().filter(|row| row.mode == 'M').count(),
            26
        );
        assert_eq!(catalog_rows.iter().filter(|row| row.mode == 'S').count(), 2);
        assert_eq!(catalog_rows.iter().filter(|row| row.mode == 'A').count(), 1);
        assert_eq!(
            catalog_rows
                .iter()
                .filter(|row| row.height_mm == 900.0 && row.thickness_mm == 72.0)
                .count(),
            5
        );
        assert_eq!(
            catalog_rows
                .iter()
                .filter(|row| row.height_mm == 600.0 && row.thickness_mm == 72.0)
                .count(),
            5
        );
        for row in &golden {
            let selected: Vec<_> = catalog_rows
                .iter()
                .filter(|candidate| {
                    candidate.construction_group_code == row.construction_group_code
                        && candidate.construction_type_code == row.construction_type_code
                        && candidate.height_mm == row.height_mm
                        && candidate.thickness_mm == row.thickness_mm
                })
                .collect();
            assert_eq!(selected.len(), 1, "{}", row.radiator_key);
            let catalog = selected[0];
            assert_eq!(catalog.body_key, row.catalog_body_key);
            assert_eq!(catalog.performance_key, row.catalog_performance_key);
            assert_eq!(catalog.mode.to_string(), row.mode);
            assert_eq!(catalog.norm_heat_output_w, row.norm_heat_output_w);
            assert_eq!(catalog.heating_exponent, row.heating_exponent);
            assert_eq!(catalog.section_length_mm, row.section_length_mm);
            assert_eq!(catalog.differential_length_mm, row.differential_length_mm);
            assert_eq!(catalog.blind_length_mm, row.blind_length_mm);
            assert_eq!(
                catalog.blind_output_reduction_percent,
                row.blind_output_reduction_percent
            );
        }
    }

    #[test]
    fn installed_catalog_rows_recompute_all_64_stored_outputs() {
        let vdi = crate::stamm("DB8vdi.db3");
        let Some(catalog) = vdi else { return };
        let rows = crate::catalog::load_vdi_radiator_rows(&catalog).unwrap();
        assert_eq!(rows.len(), 1940);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let mut checked = 0usize;
        for sample in 1..=5 {
            let project = load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let room = &project.rooms[radiator.room_index.expect("room assignment")];
                let row = rows
                    .iter()
                    .find(|row| {
                        row.construction_group_code == radiator.construction_group_code
                            && row.construction_type_code == radiator.construction_type_code
                            && row.height_mm == radiator.height_mm
                            && row.thickness_mm == radiator.thickness_mm
                    })
                    .expect("matching catalog body");
                assert_eq!(
                    rows.iter()
                        .filter(|candidate| {
                            candidate.construction_group_code == radiator.construction_group_code
                                && candidate.construction_type_code
                                    == radiator.construction_type_code
                                && candidate.height_mm == radiator.height_mm
                                && candidate.thickness_mm == radiator.thickness_mm
                        })
                        .count(),
                    1
                );
                let actual = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                    mode: row.mode,
                    norm_heat_output_w: row.norm_heat_output_w,
                    heating_exponent: row.heating_exponent,
                    length_mm: radiator.length_mm,
                    section_length_mm: row.section_length_mm,
                    differential_length_mm: row.differential_length_mm,
                    blind_length_mm: row.blind_length_mm,
                    blind_output_reduction_percent: row.blind_output_reduction_percent,
                    flow_temperature_c: room.supply_temperature_c,
                    return_temperature_c: room.return_temperature_c,
                    room_temperature_c: room.indoor_temperature_c,
                    deduction_percent: 0.0,
                });
                assert_eq!(actual, Some(radiator.output_w), "{}", radiator.key);
                checked += 1;
            }
        }
        assert_eq!(checked, 64);
    }

    #[test]
    fn catalog_heating_entry_applies_guard_mode_and_deduction() {
        let base = VdiRadiatorHeatingInput {
            mode: 'M',
            norm_heat_output_w: 1713.0,
            heating_exponent: 1.327,
            length_mm: 1800.0,
            section_length_mm: 0.0,
            differential_length_mm: 0.0,
            blind_length_mm: 0.0,
            blind_output_reduction_percent: 0.0,
            flow_temperature_c: 56.0,
            return_temperature_c: 48.0,
            room_temperature_c: 20.0,
            deduction_percent: 0.0,
        };
        assert_eq!(vdi_radiator_heating_output_w(base), Some(1701.0));
        assert_eq!(
            vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                deduction_percent: 10.0,
                ..base
            }),
            Some(1531.0)
        );
        assert_eq!(
            vdi_radiator_heating_output_w(VdiRadiatorHeatingInput { mode: 'E', ..base }),
            Some(1713.0)
        );
        assert_eq!(
            vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                return_temperature_c: 20.3,
                ..base
            }),
            Some(0.0)
        );
        assert_eq!(
            vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                flow_temperature_c: 29.4,
                return_temperature_c: 70.0,
                ..base
            }),
            Some(0.0)
        );
        assert_eq!(
            vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                flow_temperature_c: f64::NAN,
                ..base
            }),
            Some(0.0)
        );
    }

    #[test]
    fn a760_mass_flow_helper_matches_rounding_equal_t_and_e_semantics() {
        assert_eq!(
            h1024_mass_flow_1001a760(56.0, 37.8, 1290.705, 'M', false),
            60.9
        );
        assert_eq!(
            h1024_mass_flow_1001a760(56.0, 56.0, 100.0, 'M', false),
            429.6
        );
        assert_eq!(
            h1024_mass_flow_1001a760(56.0, 56.0, 100.0, 'M', true),
            429.6
        );
        assert_eq!(
            h1024_mass_flow_1001a760(56.0, 56.0 + 5.0e-10, 100.0, 'A', false),
            429.6
        );
        assert_eq!(
            h1024_mass_flow_1001a760(56.0, 56.1, 100.0, 'M', false),
            859.1
        );
        assert_eq!(h1024_mass_flow_1001a760(56.0, 56.0, 100.0, 'E', false), 0.0);
    }

    #[test]
    fn optimized_return_search_reproduces_all_60_positive_stored_values() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let catalog_rows =
            crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let mut checked = 0usize;
        let mut skipped_zero = 0usize;
        let mut total = 0usize;
        for sample in 1..=5 {
            let project = load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let room_index = radiator.room_index.expect("room");
                let room = &project.rooms[room_index];
                total += 1;
                if !room.radiator_optimization_enabled {
                    assert_eq!(radiator.return_temperature_optimized_c, 0.0);
                    assert_eq!(radiator.mass_flow_optimized_kg_h, 0.0);
                    assert_eq!(radiator.volume_flow_optimized_l_per_h, 0.0);
                    assert_eq!(radiator.kv_optimized, 0.0);
                    assert_eq!(radiator.control_deviation_optimized_k, 0.0);
                    assert!(radiator.preset_with_heating_load.is_none());
                    skipped_zero += 1;
                    continue;
                }
                assert!(radiator.mass_flow_optimized_kg_h > 0.0);
                let row = catalog_rows
                    .iter()
                    .find(|row| {
                        row.construction_group_code == radiator.construction_group_code
                            && row.construction_type_code == radiator.construction_type_code
                            && row.height_mm == radiator.height_mm
                            && row.thickness_mm == radiator.thickness_mm
                    })
                    .expect("catalog row");
                let reference_output_w = h1024_helper_1001a350(H1024FlowInput {
                    p1: radiator.length_mm,
                    p2: row.norm_heat_output_w,
                    p3: row.mode,
                    p4: row.section_length_mm,
                    p5: row.differential_length_mm,
                    p6: row.blind_length_mm,
                    p7: row.blind_output_reduction_percent,
                });
                let base_output_w = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
                    mode: row.mode,
                    norm_heat_output_w: row.norm_heat_output_w,
                    heating_exponent: row.heating_exponent,
                    length_mm: radiator.length_mm,
                    section_length_mm: row.section_length_mm,
                    differential_length_mm: row.differential_length_mm,
                    blind_length_mm: row.blind_length_mm,
                    blind_output_reduction_percent: row.blind_output_reduction_percent,
                    flow_temperature_c: room.supply_temperature_c,
                    return_temperature_c: room.return_temperature_c,
                    room_temperature_c: room.indoor_temperature_c,
                    deduction_percent: 0.0,
                })
                .expect("computed base output");
                assert_eq!(base_output_w, radiator.output_w);
                let total_output = radiator_output_sum_w(&project, room_index);
                let actual = h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                    target_output_w: room.heating_load_w * radiator.output_w / total_output,
                    base_output_w,
                    flow_temperature_c: room.supply_temperature_c,
                    start_return_temperature_c: room.return_temperature_c,
                    room_temperature_c: room.indoor_temperature_c,
                    reference_output_w,
                    exponent: row.heating_exponent,
                    mode: row.mode,
                    deduction_percent: 0.0,
                    cooling_branch: false,
                    alternate_reference: false,
                });
                assert_eq!(
                    actual, radiator.return_temperature_optimized_c,
                    "sample {sample} {}",
                    radiator.key
                );
                if sample == 4 && radiator.key == "HKD01000001101" {
                    assert_eq!(actual, 22.0);
                }
                checked += 1;
            }
        }
        assert_eq!(total, 64);
        assert_eq!(checked, 60);
        assert_eq!(skipped_zero, 4);
    }

    #[test]
    fn optimized_return_early_exits_and_branch_b_match_static_vectors() {
        let core = |target: f64, base: f64, exponent: f64| {
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w: target,
                base_output_w: base,
                flow_temperature_c: 70.0,
                start_return_temperature_c: 55.0,
                room_temperature_c: 20.0,
                reference_output_w: 2000.0,
                exponent,
                mode: 'M',
                deduction_percent: 0.0,
                cooling_branch: false,
                alternate_reference: false,
            })
        };
        let base_output = h1024_effective_output_core(H1024EffectiveOutputInput {
            flow_temperature: 70.0,
            return_temperature: 55.0,
            room_temperature: 20.0,
            reference_output_w: 2000.0,
            exponent: 1.3,
            deduction_percent: 0.0,
            mode: 'M',
            alternate_flag: false,
        });
        assert_eq!(base_output, 1604.0);
        // Early exits are unrounded and use recovered gleich tolerance.
        assert_eq!(core(0.0, base_output, 1.3), 22.0);
        assert_eq!(core(base_output, base_output, 1.3), 55.0);
        assert_eq!(core(1684.2, base_output, 0.0), 55.0);
        assert_eq!(core(5.0e-9, base_output, 1.3), 22.0);
        assert_eq!(core(base_output + 5.0e-9, base_output, 1.3), 55.0);
        assert_eq!(core(1684.2, base_output, 5.0e-9), 55.0);
        // Branch-B vectors independently recomputed from the disassembly
        // rules and a520's rounded outputs for p6=2000. The task-4 research
        // note listed 58.1/61.0 for these derived inputs; direct evaluation
        // of the recovered algorithm gives 57.9/60.8 (closest rounded outputs
        // 1685 vs target1684.2, and1764 vs1764.4). These are static-only
        // checks, not stored original-application observations.
        assert_eq!(core(1684.2, base_output, 1.3), 57.9);
        assert_eq!(core(1764.4, base_output, 1.3), 60.8);

        // The opposing pre-adjustments are not always bit-neutral. The
        // original assembly performs them before the first candidate; with
        // this start the unadjusted port returned15.9 instead of15.8.
        let preadjust = h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
            target_output_w: 100.0,
            base_output_w: 368.0,
            flow_temperature_c: 80.0,
            start_return_temperature_c: 15.91,
            room_temperature_c: 13.91,
            reference_output_w: 1000.0,
            exponent: 1.0,
            mode: 'M',
            deduction_percent: 0.0,
            cooling_branch: false,
            alternate_reference: false,
        });
        assert_eq!(preadjust, 15.8);
    }

    #[test]
    fn optimized_return_cooling_alternate_boundaries_and_plateau() {
        let base_output =
            |flow: f64, start: f64, room: f64, reference: f64, exponent: f64, alt: bool| {
                h1024_effective_output_core(H1024EffectiveOutputInput {
                    flow_temperature: flow,
                    return_temperature: start,
                    room_temperature: room,
                    reference_output_w: reference,
                    exponent,
                    deduction_percent: 0.0,
                    mode: 'M',
                    alternate_flag: alt,
                })
            };
        // Cooling-direction branch B: decreasing candidates below flow+1.9;
        // all a520 evaluations fail the normal guard and return0, so errors
        // plateau at100 until the boundary ends at71.8.
        let cooling_base = base_output(70.0, 75.0, 20.0, 2000.0, 1.3, false);
        assert_eq!(cooling_base, 0.0);
        assert_eq!(
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w: 100.0,
                base_output_w: cooling_base,
                flow_temperature_c: 70.0,
                start_return_temperature_c: 75.0,
                room_temperature_c: 20.0,
                reference_output_w: 2000.0,
                exponent: 1.3,
                mode: 'M',
                deduction_percent: 0.0,
                cooling_branch: true,
                alternate_reference: false,
            }),
            71.8
        );
        // Alternate reference flag: a520 uses its cooling guard and a
        // negative LMTD with integer exponent and the alternate 9.967 K
        // reference gives negative rounded output.
        // The p10=1 search descends from20 to the flow+1.9 boundary.
        let alternate_base = base_output(10.0, 20.0, 5.0, 100.0, 1.0, true);
        assert_eq!(alternate_base, -91.0);
        assert_eq!(
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w: 50.0,
                base_output_w: alternate_base,
                flow_temperature_c: 10.0,
                start_return_temperature_c: 20.0,
                room_temperature_c: 5.0,
                reference_output_w: 100.0,
                exponent: 1.0,
                mode: 'M',
                deduction_percent: 0.0,
                cooling_branch: true,
                alternate_reference: true,
            }),
            11.9
        );
        // Branch-B boundary without a worsening step: target far above the
        // available output keeps improving error until x<flow-2.1 is false.
        let branch_b_base = base_output(70.0, 55.0, 20.0, 2000.0, 1.3, false);
        assert_eq!(branch_b_base, 1604.0);
        let branch_b = H1024OptimizedReturnInput {
            target_output_w: 5000.0,
            base_output_w: branch_b_base,
            flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            room_temperature_c: 20.0,
            reference_output_w: 2000.0,
            exponent: 1.3,
            mode: 'M',
            deduction_percent: 0.0,
            cooling_branch: false,
            alternate_reference: false,
        };
        assert_eq!(h1024_optimized_return_temperature_c(branch_b), 68.0);
        // Strict comparison on a plateau: eight equal-error candidates are
        // scanned before the output drops from84 to83. Early break on equal
        // would leave55.0; the original continues to50.8.
        let plateau_base = base_output(70.0, 55.0, 20.0, 100.0, 1.0, false);
        assert_eq!(plateau_base, 84.0);
        assert_eq!(
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w: 80.0,
                base_output_w: plateau_base,
                flow_temperature_c: 70.0,
                start_return_temperature_c: 55.0,
                room_temperature_c: 20.0,
                reference_output_w: 100.0,
                exponent: 1.0,
                mode: 'M',
                deduction_percent: 0.0,
                cooling_branch: false,
                alternate_reference: false,
            }),
            50.8
        );
    }

    #[test]
    fn backcalc_scan_matches_derived_vectors_and_boundaries() {
        // All vectors are derived from the recovered scan rules and the
        // already-ported helpers; they are not original-runtime observations.
        let cases = [
            (
                56.0,
                20.0,
                3083.0,
                1.327,
                3896.0,
                167.4,
                255,
                47.40000000000036,
                47.50000000000036,
                1678.0,
                167.6,
            ),
            (
                56.0,
                20.0,
                1915.0,
                1.344,
                2427.0,
                104.3,
                256,
                47.50000000000036,
                47.600000000000364,
                1036.0,
                104.7,
            ),
            (
                70.0,
                20.0,
                3083.0,
                1.327,
                3896.0,
                167.4,
                351,
                57.0000000000005,
                57.1000000000005,
                2549.0,
                168.5,
            ),
            (
                70.0,
                24.0,
                2155.0,
                1.344,
                2485.0,
                106.7,
                315,
                57.400000000000446,
                57.50000000000045,
                1570.0,
                107.0,
            ),
            (
                70.0,
                20.0,
                2398.0,
                1.327,
                3030.0,
                130.2,
                351,
                57.0000000000005,
                57.1000000000005,
                1982.0,
                131.0,
            ),
        ];
        for (
            old_flow,
            room,
            reference,
            exponent,
            design_output,
            design_mass,
            iterations,
            tested,
            next,
            output,
            mass,
        ) in cases
        {
            let (b, threshold) = h1024_backcalc_design_90_70(room, reference, exponent, 'M', 0.0);
            assert_eq!(b, design_output);
            assert_eq!(threshold, design_mass);
            let result = h1024_backcalc_scan(H1024BackcalcInput {
                old_flow_temperature_c: old_flow,
                room_temperature_c: room,
                reference_output_w: reference,
                exponent,
                mode: 'M',
                design_mass_flow_kg_h: threshold,
            })
            .unwrap();
            assert_eq!(result.iterations, iterations);
            assert_eq!(result.evaluated_return_temperature_c, tested);
            assert_eq!(result.return_temperature_next_c, next);
            assert_eq!(result.output_w, output);
            assert_eq!(result.mass_flow_kg_h, mass);
            assert!(result.stopped_on_mass_threshold);
            assert_eq!(result.return_temperature_next_c, tested + 0.1);
        }

        // Outer range check: equality old_flow=room+4 is allowed and evaluates
        // exactly one candidate; just below it is rejected with None.
        let boundary = h1024_backcalc_scan(H1024BackcalcInput {
            old_flow_temperature_c: 24.0,
            room_temperature_c: 20.0,
            reference_output_w: 1000.0,
            exponent: 1.3,
            mode: 'M',
            design_mass_flow_kg_h: 0.0,
        })
        .unwrap();
        assert_eq!(boundary.iterations, 1);
        assert_eq!(boundary.evaluated_return_temperature_c, 22.0);
        assert_eq!(boundary.return_temperature_next_c, 22.1);
        assert!(
            h1024_backcalc_scan(H1024BackcalcInput {
                old_flow_temperature_c: 23.999999,
                room_temperature_c: 20.0,
                reference_output_w: 1000.0,
                exponent: 1.3,
                mode: 'M',
                design_mass_flow_kg_h: 0.0,
            })
            .is_none()
        );

        // Unreachable threshold: natural exhaustion is still Some (success),
        // evaluates just above nominal old_flow-2 within gleich tolerance,
        // and returns post-increment value different from the tested one.
        let exhausted = h1024_backcalc_scan(H1024BackcalcInput {
            old_flow_temperature_c: 56.0,
            room_temperature_c: 20.0,
            reference_output_w: 3083.0,
            exponent: 1.327,
            mode: 'M',
            design_mass_flow_kg_h: 999999.0,
        })
        .unwrap();
        assert_eq!(exhausted.iterations, 321);
        assert_eq!(exhausted.evaluated_return_temperature_c, 54.000000000000455);
        assert_eq!(exhausted.return_temperature_next_c, 54.100000000000456);
        assert_eq!(exhausted.output_w, 1928.0);
        assert_eq!(exhausted.mass_flow_kg_h, 828.2);
        assert!(!exhausted.stopped_on_mass_threshold);

        // Mode E still evaluates a440, while a760 returns zero and threshold0
        // stops after the first candidate.
        let mode_e = h1024_backcalc_scan(H1024BackcalcInput {
            old_flow_temperature_c: 56.0,
            room_temperature_c: 20.0,
            reference_output_w: 3083.0,
            exponent: 1.327,
            mode: 'E',
            design_mass_flow_kg_h: 0.0,
        })
        .unwrap();
        assert_eq!(mode_e.iterations, 1);
        assert_eq!(mode_e.evaluated_return_temperature_c, 22.0);
        assert_eq!(mode_e.return_temperature_next_c, 22.1);
        assert_eq!(mode_e.output_w, 454.0);
        assert_eq!(mode_e.mass_flow_kg_h, 0.0);
        assert!(mode_e.stopped_on_mass_threshold);
        // Non-finite direct inputs are rejected instead of risking an
        // unbounded scan (the CLI also rejects them before reaching here).
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                h1024_backcalc_scan(H1024BackcalcInput {
                    old_flow_temperature_c: bad,
                    ..H1024BackcalcInput {
                        old_flow_temperature_c: 56.0,
                        room_temperature_c: 20.0,
                        reference_output_w: 3083.0,
                        exponent: 1.327,
                        mode: 'M',
                        design_mass_flow_kg_h: 167.4,
                    }
                })
                .is_none()
            );
        }
        // Composed post-state: old flow saved, flow/return permanently90/70,
        // design output/mass plus the winning scan values.
        let state = h1024_backcalc_run(56.0, 20.0, 3083.0, 1.327, 'M', 0.0).unwrap();
        assert_eq!(state.saved_old_flow_temperature_c, 56.0);
        assert_eq!(state.flow_temperature_c_after, 90.0);
        assert_eq!(state.return_temperature_c_after, 70.0);
        assert_eq!(state.design_output_w, 3896.0);
        assert_eq!(state.design_mass_flow_threshold_kg_h, 167.4);
        assert_eq!(state.evaluated_return_temperature_c, 47.40000000000036);
        assert_eq!(state.return_temperature_next_c, 47.50000000000036);
        assert_eq!(state.output_w, 1678.0);
        assert_eq!(state.mass_flow_kg_h, 167.6);
        assert_eq!(state.iterations, 255);
        assert!(state.stopped_on_mass_threshold);
        assert!(h1024_backcalc_run(23.999999, 20.0, 3083.0, 1.327, 'M', 0.0).is_none());
        let mode_e = h1024_backcalc_run(56.0, 20.0, 3083.0, 1.327, 'E', 0.0).unwrap();
        assert_eq!(mode_e.flow_temperature_c_after, 90.0);
        assert_eq!(mode_e.return_temperature_c_after, 70.0);
        assert_eq!(mode_e.iterations, 1);
        assert_eq!(mode_e.evaluated_return_temperature_c, 22.0);
        assert_eq!(mode_e.output_w, 454.0);
        assert_eq!(mode_e.mass_flow_kg_h, 0.0);
    }

    #[test]
    fn full_forward_chain_reproduces_all_hydraulic_fields() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let rows =
            crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let mut radios = 0usize;
        let mut optimizations = 0usize;
        for sample in 1..=5 {
            let project = load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let room_index = radiator.room_index.expect("room");
                let room = &project.rooms[room_index];
                let row = rows
                    .iter()
                    .find(|row| {
                        row.construction_group_code == radiator.construction_group_code
                            && row.construction_type_code == radiator.construction_type_code
                            && row.height_mm == radiator.height_mm
                            && row.thickness_mm == radiator.thickness_mm
                    })
                    .expect("catalog row");
                let chain = recompute_radiator_chain(
                    row,
                    radiator,
                    room,
                    radiator_output_sum_w(&project, room_index),
                )
                .expect("forward chain");
                assert_eq!(
                    chain.density_kg_per_m3.to_bits(),
                    radiator.density_kg_per_m3.to_bits()
                );
                assert_eq!(chain.base_output_w, radiator.output_w);
                assert_eq!(chain.base_mass_flow_kg_h, radiator.mass_flow_kg_h);
                assert!(
                    (chain.base_volume_flow_l_per_h - radiator.volume_flow_l_per_h).abs() < 1.0e-9
                );
                if room.radiator_optimization_enabled {
                    let optimized = chain.optimized.expect("optimized chain");
                    assert_eq!(
                        optimized.compared_return_temperature_c,
                        radiator.return_temperature_optimized_c
                    );
                    assert_eq!(optimized.mass_flow_kg_h, radiator.mass_flow_optimized_kg_h);
                    assert!(
                        (optimized.volume_flow_l_per_h - radiator.volume_flow_optimized_l_per_h)
                            .abs()
                            < 1.0e-9
                    );
                    optimizations += 1;
                } else {
                    assert!(chain.optimized.is_none());
                }
                radios += 1;
            }
        }
        assert_eq!(radios, 64);
        assert_eq!(optimizations, 60);
    }

    #[test]
    fn shared_optimized_return_recompute_matches_all_60_enabled_radiators() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let rows = crate::catalog::load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3"))
            .expect("catalog fixture");
        let mut checked = 0usize;
        for sample in 1..=5 {
            let project =
                crate::load_project(root.join(format!("sample{sample}/ddb8.db3"))).expect("sample");
            for radiator in &project.radiators {
                let room_index = radiator.room_index.expect("room index");
                let room = &project.rooms[room_index];
                if !room.radiator_optimization_enabled {
                    continue;
                }
                let row = rows
                    .iter()
                    .find(|row| {
                        row.construction_group_code == radiator.construction_group_code
                            && row.construction_type_code == radiator.construction_type_code
                            && row.height_mm == radiator.height_mm
                            && row.thickness_mm == radiator.thickness_mm
                    })
                    .expect("catalog row");
                let recomputed = recompute_optimized_return(
                    row,
                    radiator,
                    room,
                    radiator_output_sum_w(&project, room_index),
                )
                .expect("optimized return recompute");
                assert!(recomputed.base_output_exact);
                assert!(recomputed.return_temperature_exact);
                assert!(recomputed.mass_flow_exact);
                checked += 1;
            }
        }
        assert_eq!(checked, 60);
    }
}
