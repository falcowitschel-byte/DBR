//! Heating-load calculations recovered from DanBasic 8 (`DB8.EXE`).
//!
//! REA/Ghidra decompilation of `FUN_004549c0` (0x4549c0) calls the small
//! helper `FUN_00456450` (0x456450):
//!
//! ```text
//! return param_1 * param_2 * 0.34 * (param_3 - param_4);
//! ```
//!
//! The component loop adds 0.1 W/(m²K) to every present component's U-value,
//! deducts selected window/door areas, applies the recovered temperature
//! factors, and optionally substitutes an adjusted U-value from the original
//! 9-by-9 insulation table at `0x518818` using thresholds at `0x5187e0`.
//! The Rust implementation reproduces every stored room value in all five
//! bundled example projects.

use crate::model::{COMPONENT_TEMPERATURE_FACTORS, Project, Room};

/// Thermal-bridge surcharge added to every U-value by the original.
pub const U_VALUE_SURCHARGE: f64 = 0.1;
/// Volumetric heat capacity of air (Wh/(m³K)) used in `FUN_00456450`.
pub const AIR_HEAT_CAPACITY_WH_PER_M3K: f64 = 0.34;
/// Tolerance used when comparing stored results with a recalculation.
pub const COMPARE_TOLERANCE_W: f64 = 0.01;

/// Original U-value thresholds at VA `0x5187e0` (descending).
pub const INSULATION_U_THRESHOLDS: [f64; 6] = [2.5, 2.0, 1.5, 1.0, 0.7, 0.5];

/// Original nine-by-nine table at VA `0x518818`, read from the shipped
/// `DB8.EXE`.  Rows select the U-value band (row 6 = no threshold matched,
/// rows 7 and 8 are unused zero rows in the shipped table); columns are the
/// insulation-class byte from the room record (0 means no substitution).
pub const INSULATION_U_TABLE: [[f64; 9]; 9] = [
    [0.0, 1.2, 0.63, 0.53, 0.3, 0.23, 0.19, 0.13, 0.1],
    [0.0, 1.11, 0.61, 0.42, 0.29, 0.23, 0.19, 0.13, 0.1],
    [0.0, 1.0, 0.57, 0.4, 0.29, 0.22, 0.18, 0.13, 0.1],
    [0.0, 0.86, 0.52, 0.38, 0.27, 0.21, 0.18, 0.12, 0.09],
    [0.0, 0.67, 0.44, 0.33, 0.25, 0.2, 0.17, 0.12, 0.09],
    [0.0, 0.52, 0.37, 0.29, 0.23, 0.18, 0.16, 0.11, 0.09],
    [0.0, 0.4, 0.31, 0.25, 0.2, 0.17, 0.14, 0.11, 0.08],
    [0.0; 9],
    [0.0; 9],
];

#[derive(Clone, Debug, PartialEq)]
pub struct RecalculatedLoad {
    pub component_losses_w: [f64; 10],
    pub transmission_loss_w: f64,
    pub ventilation_loss_w: f64,
    pub heating_load_w: f64,
    pub specific_load_w_per_m2: f64,
    pub specific_load_w_per_m3: f64,
}

fn insulation_row(u_value: f64) -> usize {
    INSULATION_U_THRESHOLDS
        .iter()
        .position(|threshold| u_value > *threshold)
        .unwrap_or(6)
}

/// Reimplementation of `FUN_00455f90` (0x455f90).  A class byte of zero means
/// "keine Dämmung" in the original; the caller does not invoke the helper in
/// that case.
pub fn insulation_adjusted_u(u_value: f64, insulation_class: u8) -> f64 {
    if insulation_class == 0 {
        return u_value;
    }
    let row = insulation_row(u_value);
    let column = usize::from(insulation_class.min(8));
    INSULATION_U_TABLE[row][column]
}

/// Effective component areas after applying the original deduction logic in
/// `FUN_004549c0`: exterior windows and exterior doors are deducted from the
/// exterior wall when their flags are set, and roof windows from the roof.
pub fn effective_component_areas(room: &Room) -> [f64; 10] {
    let mut areas = [0.0; 10];
    for (index, area) in areas.iter_mut().enumerate() {
        *area = if room.component_present[index] {
            room.component_areas_m2[index].max(0.0)
        } else {
            0.0
        };
    }
    if room.component_present[0] && room.deduct_outer_window_from_wall {
        areas[3] -= room.component_areas_m2[0];
    }
    if room.component_present[2] && room.deduct_outer_door_from_wall {
        areas[3] -= room.component_areas_m2[2];
    }
    if room.component_present[1] && room.deduct_roof_window_from_roof {
        areas[6] -= room.component_areas_m2[1];
    }
    for area in &mut areas {
        if *area < 0.0 {
            *area = 0.0;
        }
    }
    areas
}

/// Loss for each of the ten building-component slots, reproducing the
/// component loop in `FUN_004549c0`.
pub fn standard_component_losses(room: &Room, outdoor_temperature_c: f64) -> [f64; 10] {
    let delta_t = room.indoor_temperature_c - outdoor_temperature_c;
    let areas = effective_component_areas(room);
    let mut losses = [0.0; 10];
    for index in 0..10 {
        if !room.component_present[index] {
            continue;
        }
        let mut u_value = room.u_values[index];
        if index >= 3 {
            u_value = insulation_adjusted_u(u_value, room.insulation_classes[index - 3]);
        }
        losses[index] = (u_value + U_VALUE_SURCHARGE)
            * areas[index]
            * delta_t
            * COMPONENT_TEMPERATURE_FACTORS[index];
    }
    losses
}

/// Reimplementation of `FUN_00456450` (0x456450): air-change rate × volume ×
/// 0.34 × indoor/outdoor temperature difference.
pub fn standard_ventilation_loss(room: &Room, outdoor_temperature_c: f64) -> f64 {
    room.air_change_rate_per_h
        * room.volume_m3
        * AIR_HEAT_CAPACITY_WH_PER_M3K
        * (room.indoor_temperature_c - outdoor_temperature_c)
}

pub fn recalculate_standard(room: &Room, outdoor_temperature_c: f64) -> RecalculatedLoad {
    let component_losses_w = standard_component_losses(room, outdoor_temperature_c);
    let transmission_loss_w = component_losses_w.iter().sum();
    let ventilation_loss_w = standard_ventilation_loss(room, outdoor_temperature_c);
    let heating_load_w = transmission_loss_w + ventilation_loss_w;
    let specific_load_w_per_m2 = if room.area_m2.abs() > f64::EPSILON {
        heating_load_w / room.area_m2
    } else {
        0.0
    };
    let specific_load_w_per_m3 = if room.volume_m3.abs() > f64::EPSILON {
        heating_load_w / room.volume_m3
    } else {
        0.0
    };
    RecalculatedLoad {
        component_losses_w,
        transmission_loss_w,
        ventilation_loss_w,
        heating_load_w,
        specific_load_w_per_m2,
        specific_load_w_per_m3,
    }
}

/// Recompute and store the derived heating-load fields on an edited room.
///
/// Only fields recovered from the original FB7 layout are changed.  Heating
/// system/radiator optimization fields elsewhere in the database are left
/// untouched and must not be treated as recalculated.
pub fn apply_recalculated(room: &mut Room, outdoor_temperature_c: f64) -> RecalculatedLoad {
    let recalculated = recalculate_standard(room, outdoor_temperature_c);
    room.component_losses_w = recalculated.component_losses_w;
    room.transmission_loss_w = recalculated.transmission_loss_w;
    room.ventilation_loss_w = recalculated.ventilation_loss_w;
    room.heating_load_w = recalculated.heating_load_w;
    room.specific_load_w_per_m2 = recalculated.specific_load_w_per_m2;
    room.specific_load_w_per_m3 = recalculated.specific_load_w_per_m3;
    recalculated
}

pub fn standard_model_matches_room(room: &Room, outdoor_temperature_c: f64) -> bool {
    let recalculated = recalculate_standard(room, outdoor_temperature_c);
    recalculated
        .component_losses_w
        .iter()
        .zip(room.component_losses_w)
        .all(|(expected, stored)| (expected - stored).abs() <= COMPARE_TOLERANCE_W)
        && (recalculated.transmission_loss_w - room.transmission_loss_w).abs()
            <= COMPARE_TOLERANCE_W
        && (recalculated.ventilation_loss_w - room.ventilation_loss_w).abs() <= COMPARE_TOLERANCE_W
        && (recalculated.heating_load_w - room.heating_load_w).abs() <= COMPARE_TOLERANCE_W
        && (room.area_m2 <= 0.0
            || (recalculated.specific_load_w_per_m2 - room.specific_load_w_per_m2).abs()
                <= COMPARE_TOLERANCE_W)
        && (room.volume_m3 <= 0.0
            || (recalculated.specific_load_w_per_m3 - room.specific_load_w_per_m3).abs()
                <= COMPARE_TOLERANCE_W)
}

pub fn standard_model_mismatches(project: &Project) -> Vec<String> {
    project
        .rooms
        .iter()
        .filter(|room| !standard_model_matches_room(room, project.meta.outdoor_temperature_c))
        .map(|room| room.key.clone())
        .collect()
}

pub fn standard_model_is_exact(project: &Project) -> bool {
    standard_model_mismatches(project).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insulation_lookup_matches_recovered_table_points() {
        assert_eq!(insulation_adjusted_u(1.0, 4), 0.25);
        assert_eq!(insulation_adjusted_u(1.0, 2), 0.44);
        assert_eq!(insulation_adjusted_u(0.6, 5), 0.18);
        assert_eq!(insulation_adjusted_u(1.0, 1), 0.67);
        assert_eq!(insulation_adjusted_u(1.0, 0), 1.0);
    }
}
