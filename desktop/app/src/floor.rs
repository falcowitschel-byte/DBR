//! Read-only invariants recovered from stored floor-heating circuit records.
//!
//! The FHK record stores area, water flow, pipe length and pressure loss.
//! All six records in sample 5 satisfy an exact pressure gradient of
//! 1.5 mbar per metre of circuit length. This is a data invariant, not the
//! complete floor-heating design or pipe-network calculation.

use crate::model::Project;

pub const FLOOR_PRESSURE_GRADIENT_MBAR_PER_M: f64 = 1.5;

pub fn pressure_loss_from_length_mbar(length_m: f64) -> Option<f64> {
    if !length_m.is_finite() || length_m < 0.0 {
        return None;
    }
    Some(length_m * FLOOR_PRESSURE_GRADIENT_MBAR_PER_M)
}

/// FHK records whose stored pressure loss differs from the recovered
/// length-based value.
pub fn pressure_loss_mismatches(project: &Project) -> Vec<String> {
    let mut mismatches = Vec::new();
    for circuit in &project.floor_circuits {
        let Some(expected) = pressure_loss_from_length_mbar(circuit.length_m) else {
            continue;
        };
        if (circuit.pressure_loss_mbar - expected).abs() > 1e-9 * expected.abs().max(1.0) {
            mismatches.push(format!(
                "{} {} (stored {:.3} mbar, recomputed {:.3} mbar)",
                circuit.key, circuit.sequence, circuit.pressure_loss_mbar, expected
            ));
        }
    }
    mismatches
}

pub fn pressure_loss_model_is_exact(project: &Project) -> bool {
    pressure_loss_mismatches(project).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_project;
    use std::path::PathBuf;

    #[test]
    fn fhk_pressure_loss_is_one_point_five_mbar_per_metre_on_sample5() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let project = load_project(root.join("sample5").join("ddb8.db3")).unwrap();
        assert_eq!(project.floor_circuits.len(), 6);
        assert_eq!(pressure_loss_mismatches(&project), Vec::<String>::new());
        for circuit in &project.floor_circuits {
            assert_eq!(
                circuit.pressure_loss_mbar,
                circuit.length_m * FLOOR_PRESSURE_GRADIENT_MBAR_PER_M
            );
        }
    }
}
