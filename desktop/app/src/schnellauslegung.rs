//! Pure arithmetic helpers and state transitions recovered from the DB8.EXE
//! "Schnellauslegung" dialog (RT_DIALOG 206) and its field-change handler
//! `FUN_004b9ba0`.
//!
//! The handler's record field offsets and its pure value transitions are
//! modelled below. Record initialization, control wiring, the `weighting_factor`
//! source (`base+0xb0`), the downstream `FUN_004bc750` calculation and the full
//! valve/armature quick-sizing chain remain unported; no EID project with
//! stored results exists in the supplied examples, so this module does not
//! claim full quick-sizing parity.

use std::path::Path;

use crate::flow_controller::{
    FlowControllerBranchResult, FlowControllerEvaluation, evaluate_flow_controller_by_v31d_key,
    holevent_tag_keys,
};
use crate::radiator::h1024_gleich;
use crate::radiator::{ffcc_round, h1024_sc_durch};
use crate::strand::{pressure_460850, pump_head_4607f0};
use crate::v31x::{V31xTagSelection, load_v31d_rows_for_head, select_v31d_row_for_tag};
use crate::valve::{water_density_kg_per_m3, water_heat_capacity_kj_per_kg_k};

/// `FUN_00454960`: arithmetic mean of two temperatures.
///
/// The dialog handler passes the TV/TR pair here before calling
/// `FUN_004556c0` for the medium properties.
pub fn mean_temperature_454960(param_1: f64, param_2: f64) -> f64 {
    (param_1 + param_2) * 0.5
}

/// `FUN_004548a0`: mode-dependent temperature selection.
///
/// Ghidra shows: modes 0, 2 and 3 return `param_3`; mode 1 returns `param_2`;
/// every other mode returns `mean_temperature_454960(param_2, param_3)`.
/// The meaning of the mode byte (record offset +0x102 at the handler call)
/// is not yet proven; the parameter names are therefore kept neutral.
pub fn temperature_for_mode_4548a0(mode: u8, param_2: f64, param_3: f64) -> f64 {
    match mode {
        0 | 2 | 3 => param_3,
        1 => param_2,
        _ => mean_temperature_454960(param_2, param_3),
    }
}

/// `FUN_00454840`: mass-flow expression
///
/// ```text
/// value = scDurch(param_1 * 3.6, (param_2 - param_3) * param_4)
/// return ffcc(value, 1)
/// ```
///
/// In the handler call this corresponds to
/// `FUN_00454840(record+0x50, record+0x40, record+0x48, record+0x90)`;
/// the comments only name the roles suggested by the dialog labels (power,
/// TV, TR, medium specific heat). `scDurch` returns zero when the denominator
/// is approximately zero, after which `ffcc(0, 1)` stays zero. The result is
/// rounded to one decimal with the original `floor(value*10+0.5)/10`
/// behaviour (negative half-way values round toward positive infinity).
pub fn mass_flow_454840(
    param_1_power: f64,
    param_2_tv: f64,
    param_3_tr: f64,
    param_4_specific_heat: f64,
) -> f64 {
    let value = h1024_sc_durch(
        param_1_power * 3.6,
        (param_2_tv - param_3_tr) * param_4_specific_heat,
    );
    ffcc_round(value, 1)
}

/// `FUN_00454990`: volume-flow expression `scDurch(param_1 * 1000, param_2)`.
///
/// At the handler call `param_1` is the mass-flow candidate and `param_2` the
/// medium density returned at `record+0x88`. Unlike the HKD helper wrapper,
/// this function has no positivity guard; its only guard is `scDurch`'s
/// denominator check.
pub fn volume_flow_l_h_454990(param_1_mass_flow: f64, param_2_density: f64) -> f64 {
    h1024_sc_durch(param_1_mass_flow * 1000.0, param_2_density)
}

/// `FUN_004b5a90`: power expression used when the mass flow is edited:
///
/// ```text
/// (param_2 - param_3) * param_1 * param_4 / 3.6
/// ```
///
/// At the handler call: `param_1` = mass flow (record+0x58), `param_2` = TV
/// (+0x40), `param_3` = TR (+0x48), `param_4` = specific heat (+0x90). The
/// handler stores this into the power field (+0x50) after `ffcc(...,0)`
/// rounding; see [`SchnellauslegungState::update_mass_flow`].
pub fn power_from_mass_flow_4b5a90(
    param_1_mass_flow: f64,
    param_2_tv: f64,
    param_3_tr: f64,
    param_4_specific_heat: f64,
) -> f64 {
    ((param_2_tv - param_3_tr) * param_1_mass_flow * param_4_specific_heat) / 3.6
}

/// Result fields written by the Schnellauslegung mode 2/3 path
/// (`FUN_00459b40` -> `FUN_0045e220`).
///
/// `FUN_0045e220` receives the record's volume flow at `rec+0x60` and density
/// at `rec+0x88` (it converts volume to internal `q_m3h` by `*0.001`), writes
/// the formatted setting into `rec+0x104` (control 0x554), `p6` into `rec+0xa8`
/// (control 0x556), the setpoint into `rec+0xb8` (control 0x559), and an error
/// code (`0x5a0` for above-first) through its last argument. On success the
/// dispatcher computes the pump-head terms `(rec+0xa8 + rec+0x80 + global
/// offset) * 0.01`; the global offset (`*(base_object+0xa8)`) is not recovered
/// here, so [`Dialog206FlowResult::pump_head_terms_mbar`] contains only
/// `rec+0xa8 + rec+0x80` and the caller must add that offset before `*0.01`.
///
/// The row label for Branch S / fallback with `numeric_text == None` lives in
/// the V44D row and is not part of the pure evaluator; `setting_text` stays
/// `None` in that case (no label is invented).
#[derive(Clone, Debug, PartialEq)]
pub struct Dialog206FlowResult {
    pub success: bool,
    pub error_code: Option<u32>,
    pub setting_text: Option<String>,
    pub dp_regler_mbar: f64,
    pub setpoint_m3h: f64,
    pub pump_head_terms_mbar: f64,
}

/// Translate the pure flow-controller evaluation into the dialog-206 mode
/// 2/3 result fields (see [`Dialog206FlowResult`]). This is an adapter, not a
/// new flow-controller calculation: all numbers come from the existing
/// `evaluate_flow_controller_45e220` / Branch A/S pure ports.
pub fn dialog206_mode23_result(
    evaluation: &FlowControllerEvaluation,
    combined_pressure_mbar: f64,
) -> Dialog206FlowResult {
    let mut out = Dialog206FlowResult {
        success: false,
        error_code: None,
        setting_text: None,
        dp_regler_mbar: 0.0,
        setpoint_m3h: 0.0,
        pump_head_terms_mbar: 0.0,
    };
    match evaluation {
        FlowControllerEvaluation::AboveFirst => {
            out.error_code = Some(0x5a0);
            return out;
        }
        FlowControllerEvaluation::UnchangedAboveLast => {
            // Dead assembly branch (`FUN_0045e220` never reaches it in the
            // observed path); no success/error claim is made.
            return out;
        }
        FlowControllerEvaluation::Bracket { result, .. } => match result {
            FlowControllerBranchResult::BranchA(value) => {
                out.success = true;
                out.setting_text = Some(value.formatted_setting.clone());
                out.dp_regler_mbar = value.p6;
                out.setpoint_m3h = value.setpoint_m3h;
            }
            FlowControllerBranchResult::BranchS(value) => {
                out.success = true;
                out.setting_text = value.numeric_text.clone();
                out.dp_regler_mbar = value.p6;
                out.setpoint_m3h = value.setpoint_m3h;
            }
        },
        FlowControllerEvaluation::Fallback { result, .. } => {
            out.success = true;
            out.setting_text = result.numeric_text.clone();
            out.dp_regler_mbar = result.p6;
            out.setpoint_m3h = result.setpoint_m3h;
        }
    }
    if out.success {
        out.pump_head_terms_mbar = out.dp_regler_mbar + combined_pressure_mbar;
    }
    out
}

/// Error code used by `FUN_0045e220` / `holeVent` when the tag cannot be
/// resolved to a V31D/V44D family (or the read-only catalog load fails).
pub const DIALOG206_ERR_HOLEVENT: u32 = 0x596;

/// Full mode 2/3 bridge for the Dialog 206 path: a 48-byte `tagKATREIB6`
/// header and a read-only DB8STA path are resolved through the existing
/// task-40 V31X/V31D selection and V44D evaluation, then translated into the
/// dialog result fields.
///
/// Original call shape (`0x4bc750.c` -> `0x459b40.c` mode 2/3):
/// `FUN_0045e220(1, rec+0x10, rec+0x60, rec+0x88, rec+0x104, rec+0xa8,
/// rec+0xb8, &err)`. `rec+0x60` is converted from l/h to m³/h by `*0.001`
/// inside `FUN_0045e220`; this bridge performs the same conversion.
///
/// Error codes: `0x596` when the tag/V31X/V31D selection, catalog load, or
/// evaluation fails; `0x5a0` for the above-first result is carried inside
/// `Dialog206FlowResult::error_code`. The global pump-head offset
/// (`*(base+0xa8)`) remains outside this pure bridge.
pub fn dialog206_mode23_from_sta(
    tag: &[u8],
    sta_path: &Path,
    volume_flow_l_h: f64,
    rho: f64,
    combined_pressure_mbar: f64,
) -> Result<Dialog206FlowResult, u32> {
    if !volume_flow_l_h.is_finite() || !rho.is_finite() || !combined_pressure_mbar.is_finite() {
        return Err(DIALOG206_ERR_HOLEVENT);
    }
    holevent_tag_keys(tag).ok_or(DIALOG206_ERR_HOLEVENT)?;
    let head11 = tag
        .get(2..13)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .ok_or(DIALOG206_ERR_HOLEVENT)?;
    let v31d_rows =
        load_v31d_rows_for_head(sta_path, head11).map_err(|_| DIALOG206_ERR_HOLEVENT)?;
    let row_key = match select_v31d_row_for_tag(tag, &v31d_rows) {
        Some(V31xTagSelection::Selected { row, .. }) => row.key,
        _ => return Err(DIALOG206_ERR_HOLEVENT),
    };
    let evaluated =
        evaluate_flow_controller_by_v31d_key(sta_path, &row_key, volume_flow_l_h * 0.001, rho)
            .map_err(|_| DIALOG206_ERR_HOLEVENT)?;
    Ok(dialog206_mode23_result(
        &evaluated.evaluation,
        combined_pressure_mbar,
    ))
}

/// Pure state fields addressed by the Schnellauslegung handler `FUN_004b9ba0`
/// (record pointer `dialog+0x235e8`), plus the unproven `weighting_factor`
/// (original `base+0xb0`); `mode` is record byte `+0x102`.
///
/// Field offsets recovered from the handler (see
/// `rust/research/SCHNELLAUSLEGUNG_DIALOG206_TRACE.md`):
/// +0x40 TV, +0x48 TR, +0x50 power `[W]`, +0x58 mass flow `[kg/h]`, +0x60
/// volume flow `[l/h]`, +0x68 length `[m]`, +0x70/+0x78 two pressure shares
/// `[mbar]`, +0x80 combined pressure `[mbar]`, +0x88 density, +0x90 specific
/// heat, +0xc8 pump head `[m]`, +0x98 "Differenzdruck" field, +0x102 mode byte.
/// The names of +0x70/+0x78 follow the dialog controls that write them
/// (`dp HK-Ventil`/`dp Verbraucher`); no runtime oracle confirms them.
#[derive(Clone, Debug, PartialEq)]
pub struct SchnellauslegungState {
    pub tv_c: f64,
    pub tr_c: f64,
    pub power_w: f64,
    pub mass_flow_kg_h: f64,
    pub volume_flow_l_h: f64,
    pub length_m: f64,
    pub dp_a_mbar: f64,
    pub dp_b_mbar: f64,
    pub combined_pressure_mbar: f64,
    pub pump_head_m: f64,
    pub difference_pressure_mbar: f64,
    pub density_kg_per_m3: f64,
    pub heat_capacity_kj_per_kg_k: f64,
    pub weighting_factor: f64,
    pub mode: u8,
}

// The `bool` returned by the `update_*` methods means "record was recomputed"
// (the handler's `local_c`), not the handler's own `local_14` return value.
// The original returns 1 on equal input and 0 when TV/TR is clamped below 20.
// Keep this distinction in mind before wiring these methods into a GUI adapter.
impl SchnellauslegungState {
    fn recompute_temperature_dependent(&mut self) {
        let mean = mean_temperature_454960(self.tv_c, self.tr_c);
        self.heat_capacity_kj_per_kg_k = water_heat_capacity_kj_per_kg_k(mean);
        self.mass_flow_kg_h = mass_flow_454840(
            self.power_w,
            self.tv_c,
            self.tr_c,
            self.heat_capacity_kj_per_kg_k,
        );
        let selected = temperature_for_mode_4548a0(self.mode, self.tv_c, self.tr_c);
        self.density_kg_per_m3 = water_density_kg_per_m3(selected);
        self.volume_flow_l_h = volume_flow_l_h_454990(self.mass_flow_kg_h, self.density_kg_per_m3);
    }

    fn recompute_pressure_and_pump(&mut self) {
        self.combined_pressure_mbar = pressure_460850(
            self.weighting_factor,
            self.length_m,
            self.dp_a_mbar,
            self.dp_b_mbar,
        );
        self.pump_head_m = pump_head_4607f0(
            self.pump_head_m,
            i32::from(self.mode),
            self.combined_pressure_mbar,
        );
    }

    /// Handler case 0x544 (TV changed). Values below 20 are clamped to 20
    /// (the handler still stores and recomputes the clamped value); equal
    /// values within the `gleich` tolerance leave the state untouched.
    /// Returns whether a recomputation happened.
    pub fn update_tv(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.tv_c) {
            return false;
        }
        self.tv_c = if value < 20.0 { 20.0 } else { value };
        self.recompute_temperature_dependent();
        true
    }

    /// Handler case 0x546 (TR changed), including the same `<20` clamp.
    pub fn update_tr(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.tr_c) {
            return false;
        }
        self.tr_c = if value < 20.0 { 20.0 } else { value };
        self.recompute_temperature_dependent();
        true
    }

    /// Handler case 0x548 (power changed): recompute mass and volume flow only.
    pub fn update_power(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.power_w) {
            return false;
        }
        self.power_w = value;
        self.mass_flow_kg_h = mass_flow_454840(
            self.power_w,
            self.tv_c,
            self.tr_c,
            self.heat_capacity_kj_per_kg_k,
        );
        self.volume_flow_l_h = volume_flow_l_h_454990(self.mass_flow_kg_h, self.density_kg_per_m3);
        true
    }

    /// Handler case 0x54a (mass flow changed): recompute volume flow, then
    /// power via `4b5a90` and round the power with `ffcc(...,0)`.
    pub fn update_mass_flow(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.mass_flow_kg_h) {
            return false;
        }
        self.mass_flow_kg_h = value;
        self.volume_flow_l_h = volume_flow_l_h_454990(self.mass_flow_kg_h, self.density_kg_per_m3);
        let raw = power_from_mass_flow_4b5a90(
            self.mass_flow_kg_h,
            self.tv_c,
            self.tr_c,
            self.heat_capacity_kj_per_kg_k,
        );
        self.power_w = ffcc_round(raw, 0);
        true
    }

    /// Handler case 0x54c (length changed): combined pressure and pump head.
    pub fn update_length(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.length_m) {
            return false;
        }
        self.length_m = value;
        self.recompute_pressure_and_pump();
        true
    }

    /// Handler case 0x54e: writes the +0x70 pressure share, then combined
    /// pressure and pump head.
    pub fn update_dp_a(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.dp_a_mbar) {
            return false;
        }
        self.dp_a_mbar = value;
        self.recompute_pressure_and_pump();
        true
    }

    /// Handler case 0x550: writes the +0x78 pressure share, then combined
    /// pressure and pump head.
    pub fn update_dp_b(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.dp_b_mbar) {
            return false;
        }
        self.dp_b_mbar = value;
        self.recompute_pressure_and_pump();
        true
    }

    /// Handler case 0x552: writes combined pressure (+0x80) directly and
    /// recomputes only the pump head.
    pub fn update_combined_pressure(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.combined_pressure_mbar) {
            return false;
        }
        self.combined_pressure_mbar = value;
        self.pump_head_m = pump_head_4607f0(self.pump_head_m, i32::from(self.mode), value);
        true
    }

    /// Handler cases 0x565 and 0x569 both write the same pump-head field
    /// (+0xc8); the other control is only synchronized by the UI.
    pub fn update_pump_head(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.pump_head_m) {
            return false;
        }
        self.pump_head_m = value;
        true
    }

    /// Handler case 0x600: stores the `Differenzdruck` field (+0x98) without
    /// recomputing the other fields.
    pub fn update_difference_pressure(&mut self, value: f64) -> bool {
        if h1024_gleich(value, self.difference_pressure_mbar) {
            return false;
        }
        self.difference_pressure_mbar = value;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog206_temperature_helpers_match_recovered_branches() {
        assert_eq!(mean_temperature_454960(70.0, 50.0), 60.0);
        assert_eq!(mean_temperature_454960(-5.0, 5.0), 0.0);
        for mode in [0, 2, 3] {
            assert_eq!(
                temperature_for_mode_4548a0(mode, 70.0, 50.0),
                50.0,
                "mode {mode}"
            );
        }
        assert_eq!(temperature_for_mode_4548a0(1, 70.0, 50.0), 70.0);
        for mode in [4, 8, 255] {
            assert_eq!(
                temperature_for_mode_4548a0(mode, 70.0, 50.0),
                60.0,
                "mode {mode}"
            );
        }
    }

    #[test]
    fn dialog206_mass_and_volume_helpers_match_synthetic_vectors() {
        // 10000 W, TV 70 C, TR 50 C, cp 4.1855 kJ/(kg K):
        // raw 10000*3.6/(20*4.1855) = 430.05614621908967 -> ffcc(...,1) = 430.1.
        let mass = mass_flow_454840(10_000.0, 70.0, 50.0, 4.1855);
        assert_eq!(mass, 430.1);
        assert_eq!(volume_flow_l_h_454990(mass, 981.7), 438.1175511867169);

        // 5000 W, TV 55 C, TR 45 C, cp 4.18 -> 430.6 kg/h after one-decimal round.
        let mass = mass_flow_454840(5_000.0, 55.0, 45.0, 4.18);
        assert_eq!(mass, 430.6);
        assert_eq!(volume_flow_l_h_454990(mass, 985.29), 437.02869206020563);

        // Negative delta T: floor rounding yields -86.0 (same as half-away here).
        assert_eq!(mass_flow_454840(1_000.0, 40.0, 50.0, 4.1855), -86.0);
        // Genuine asymmetric-ffcc witness: -1.25 -> -1.2, not -1.3.
        assert_eq!(ffcc_round(-1.25, 1), -1.2);

        // scDurch denominator guards: zero delta T / zero cp / zero density.
        assert_eq!(mass_flow_454840(10_000.0, 50.0, 50.0, 4.1855), 0.0);
        assert_eq!(mass_flow_454840(10_000.0, 70.0, 50.0, 0.0), 0.0);
        assert_eq!(volume_flow_l_h_454990(430.1, 0.0), 0.0);
        assert_eq!(volume_flow_l_h_454990(0.0, 981.7), 0.0);
    }

    fn initial_state() -> SchnellauslegungState {
        // weighting_factor 1.2 is a synthetic test input, not a claimed
        // dialog206 value (the SAD/STD fixture's base+0xb0 is 0.75, 10/10).
        SchnellauslegungState {
            tv_c: 70.0,
            tr_c: 50.0,
            power_w: 10_000.0,
            mass_flow_kg_h: 0.0,
            volume_flow_l_h: 0.0,
            length_m: 0.0,
            dp_a_mbar: 0.0,
            dp_b_mbar: 0.0,
            combined_pressure_mbar: 0.0,
            pump_head_m: 7.5,
            difference_pressure_mbar: 0.0,
            density_kg_per_m3: 981.7,
            heat_capacity_kj_per_kg_k: 4.1855,
            weighting_factor: 1.2,
            mode: 0,
        }
    }

    #[test]
    fn dialog206_state_updates_match_handler_case_order() {
        // case 0x544: TV edit -> mean-T cp, mass flow, mode-selected density, volume.
        let mut state = initial_state();
        assert!(state.update_tv(80.0));
        assert_eq!(state.tv_c, 80.0);
        let cp65 = water_heat_capacity_kj_per_kg_k(65.0);
        let rho50 = water_density_kg_per_m3(50.0); // mode 0 selects TR
        let mass = mass_flow_454840(10_000.0, 80.0, 50.0, cp65);
        assert_eq!(state.heat_capacity_kj_per_kg_k, cp65);
        assert_eq!(state.density_kg_per_m3, rho50);
        assert_eq!(state.mass_flow_kg_h, mass);
        assert_eq!(state.volume_flow_l_h, volume_flow_l_h_454990(mass, rho50));
        assert!(!state.update_tv(80.0));
        assert_eq!(state.heat_capacity_kj_per_kg_k, cp65); // equal input: no recompute
        // <20 C clamps to 20 and still stores/recomputes.
        assert!(state.update_tv(10.0));
        assert_eq!(state.tv_c, 20.0);
        assert_eq!(
            state.heat_capacity_kj_per_kg_k,
            water_heat_capacity_kj_per_kg_k(35.0)
        );
        // TR uses the same path and clamp.
        assert!(state.update_tr(10.0));
        assert_eq!(state.tr_c, 20.0);
        assert_eq!(
            state.heat_capacity_kj_per_kg_k,
            water_heat_capacity_kj_per_kg_k(20.0)
        );

        // case 0x548: power edit recomputes mass and volume only.
        let mut state = initial_state();
        assert!(state.update_power(5_000.0));
        assert_eq!(state.mass_flow_kg_h, 215.0);
        assert_eq!(state.volume_flow_l_h, 219.007843536722);
        assert_eq!(state.heat_capacity_kj_per_kg_k, 4.1855);
        assert_eq!(state.density_kg_per_m3, 981.7);
        assert!(!state.update_power(5_000.0));

        // case 0x54a: mass edit recomputes volume, then power via 4b5a90 + ffcc(...,0).
        let mut state = initial_state();
        assert!(state.update_mass_flow(430.1));
        assert_eq!(state.volume_flow_l_h, 438.1175511867169);
        assert_eq!(state.power_w, 10_001.0);
        assert!(!state.update_mass_flow(430.1));
    }

    #[test]
    fn dialog206_state_pressure_updates_follow_pump_head_modes() {
        // mode 4: pump head is replaced by ffcc1(combined*0.01).
        let mut state = initial_state();
        state.mode = 4;
        assert!(state.update_length(20.0));
        assert_eq!(state.combined_pressure_mbar, 24.0); // 1.2*20 + 0 + 0
        assert_eq!(state.pump_head_m, 0.2);
        assert!(state.update_dp_a(10.0));
        assert_eq!(state.combined_pressure_mbar, 34.0);
        assert_eq!(state.pump_head_m, 0.3);
        assert!(state.update_dp_b(5.0));
        assert_eq!(state.combined_pressure_mbar, 39.0);
        assert_eq!(state.pump_head_m, 0.4);
        assert!(state.update_combined_pressure(40.0));
        assert_eq!(state.pump_head_m, 0.4);
        assert!(state.update_pump_head(8.2));
        assert_eq!(state.pump_head_m, 8.2);
        assert!(state.update_difference_pressure(4.5));
        assert_eq!(state.difference_pressure_mbar, 4.5);
        assert_eq!(state.combined_pressure_mbar, 40.0);

        // modes 0/2/3 keep the current pump head; mode 1 replaces it (4607f0).
        let mut state = initial_state();
        assert!(state.update_length(20.0));
        assert_eq!(state.combined_pressure_mbar, 24.0);
        assert_eq!(state.pump_head_m, 7.5);
        assert!(!state.update_length(20.0));
        state.mode = 1;
        assert!(state.update_dp_b(1.0));
        assert_eq!(state.combined_pressure_mbar, 25.0);
        assert_eq!(state.pump_head_m, 0.3);
    }

    #[test]
    fn dialog206_mode23_adapter_maps_flow_results() {
        use crate::flow_controller::{FlowSettingBranchA, FlowSettingBranchS, FlowSettingFallback};

        let branch_a = FlowControllerEvaluation::Bracket {
            cur: 6,
            next: 7,
            result: FlowControllerBranchResult::BranchA(FlowSettingBranchA {
                setting: 37.5,
                formatted_setting: "37.50".to_string(),
                step: 1.0,
                setpoint_m3h: 0.6375,
                local_71c: 200.0,
                dp: 0.0,
                p6: 200.0,
            }),
        };
        let result = dialog206_mode23_result(&branch_a, 24.5);
        assert!(result.success);
        assert_eq!(result.error_code, None);
        assert_eq!(result.setting_text.as_deref(), Some("37.50"));
        assert_eq!(result.dp_regler_mbar, 200.0);
        assert_eq!(result.setpoint_m3h, 0.6375);
        assert_eq!(result.pump_head_terms_mbar, 224.5);

        let branch_s = FlowControllerEvaluation::Bracket {
            cur: 1,
            next: 2,
            result: FlowControllerBranchResult::BranchS(FlowSettingBranchS {
                setting: 4.0,
                numeric_text: Some("4.00".to_string()),
                step: 0.0,
                setpoint_m3h: 23.8,
                local_71c: 200.0,
                dp: 0.00010947666666666666,
                p6: 200.00010947666667,
            }),
        };
        let result = dialog206_mode23_result(&branch_s, 24.5);
        assert!(result.success);
        assert_eq!(result.setting_text.as_deref(), Some("4.00"));
        assert_eq!(result.dp_regler_mbar, 200.00010947666667);
        assert_eq!(result.setpoint_m3h, 23.8);
        assert_eq!(result.pump_head_terms_mbar, 224.50010947666667);

        // Branch S with x==0 has no numeric text in the pure evaluator; the
        // row label is not in the pure row struct, so the adapter leaves it none.
        let no_text = FlowControllerEvaluation::Bracket {
            cur: 0,
            next: 1,
            result: FlowControllerBranchResult::BranchS(FlowSettingBranchS {
                setting: 0.0,
                numeric_text: None,
                step: 0.0,
                setpoint_m3h: 1.0,
                local_71c: 200.0,
                dp: 0.0,
                p6: 200.0,
            }),
        };
        let result = dialog206_mode23_result(&no_text, 0.0);
        assert!(result.success);
        assert_eq!(result.setting_text, None);

        let fallback = FlowControllerEvaluation::Fallback {
            last: 4,
            result: FlowSettingFallback {
                setting: 12.0,
                numeric_text: Some("12.00".to_string()),
                setpoint_m3h: 0.2,
                local_71c: 150.0,
                dp: 1.5,
                p6: 151.5,
            },
        };
        let result = dialog206_mode23_result(&fallback, 10.0);
        assert!(result.success);
        assert_eq!(result.setting_text.as_deref(), Some("12.00"));
        assert_eq!(result.setpoint_m3h, 0.2);
        assert_eq!(result.pump_head_terms_mbar, 161.5);

        let above = dialog206_mode23_result(&FlowControllerEvaluation::AboveFirst, 99.0);
        assert!(!above.success);
        assert_eq!(above.error_code, Some(0x5a0));
        assert_eq!(above.setting_text, None);
        assert_eq!(above.pump_head_terms_mbar, 0.0);

        let dead = dialog206_mode23_result(&FlowControllerEvaluation::UnchangedAboveLast, 99.0);
        assert!(!dead.success);
        assert_eq!(dead.error_code, None);
        assert_eq!(dead.pump_head_terms_mbar, 0.0);
    }

    #[test]
    fn dialog206_mode23_sta_bridge_uses_committed_fixture_without_installed_db() {
        fn decode_hex(text: &str) -> Vec<u8> {
            (0..text.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
                .collect()
        }

        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/db8-v44d-loader-fixture.db3");
        let tag = decode_hex(
            "000153594e31324230303130303030313530303130303130303030303030303130303030303130303130303130303100",
        );
        let result = dialog206_mode23_from_sta(&tag, &fixture, 600.0, 985.29, 24.5).unwrap();
        assert!(result.success);
        assert_eq!(result.error_code, None);
        assert_eq!(result.setting_text.as_deref(), Some("37.50"));

        // Compare all numeric fields with the already-tested pure evaluation
        // of the same fixture family at q = 600 l/h * 0.001 = 0.6 m³/h.
        let evaluated =
            evaluate_flow_controller_by_v31d_key(&fixture, "V31DSYN12B001000015001", 0.6, 985.29)
                .unwrap();
        let expected = dialog206_mode23_result(&evaluated.evaluation, 24.5);
        assert_eq!(result, expected);

        // Unknown V31X group -> holeVent error 0x596 (no success result).
        let mut bad = tag.clone();
        bad[43] = b'9';
        assert_eq!(
            dialog206_mode23_from_sta(&bad, &fixture, 600.0, 985.29, 24.5),
            Err(DIALOG206_ERR_HOLEVENT)
        );
        // Malformed/short tag and non-finite input are rejected with 0x596.
        assert_eq!(
            dialog206_mode23_from_sta(&tag[..40], &fixture, 600.0, 985.29, 24.5),
            Err(DIALOG206_ERR_HOLEVENT)
        );
        assert_eq!(
            dialog206_mode23_from_sta(&tag, &fixture, f64::NAN, 985.29, 24.5),
            Err(DIALOG206_ERR_HOLEVENT)
        );
    }
}
