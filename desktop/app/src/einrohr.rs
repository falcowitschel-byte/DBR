//! Pure arithmetic blocks recovered from the one-pipe/QT path.
//!
//! These are deliberately only formula helpers. No EID project data or
//! runtime capture exists in the supplied examples, so they are not a
//! pump-sizing or pressure-optimization implementation.

use crate::radiator::h1024_sc_durch;

/// `FUN_00489380`: temperature-spread coefficient used by the one-pipe
/// calculation. Boundaries are inclusive on the lower side as recovered:
/// <=10 →1.0, <=15 →0.75, <=20 →0.6, otherwise0.45.
pub fn spread_factor_489380(spread_k: f64) -> f64 {
    // Original ordered compares fall through to the first return for NaN.
    if spread_k.is_nan() || spread_k <= 10.0 {
        1.0
    } else if spread_k <= 15.0 {
        0.75
    } else if spread_k <= 20.0 {
        0.6
    } else {
        0.45
    }
}

/// `FUN_00460cc0`: derived one-pipe pump-head expression. All nine call
/// sites pass p1=+0x68, p2=+0x60, p3=+0x78, p4=+0x80, p5=+0x70, p6=+0x88
/// in that order. Names in the report are inferred (not all UI labels are
/// proven); the arithmetic itself is fully recovered:
/// `d=scDurch(p2,p3*981.7); (d²*p1*981.7 + p4*p5 + p6)/100`.
pub fn einrohr_pump_head_m_460cc0(
    p1_armaturen: f64,
    p2_mass_flow_kg_h: f64,
    p3_kv: f64,
    p4_spread_factor: f64,
    p5_length_m: f64,
    p6_valve_loss_mbar: f64,
) -> f64 {
    let d = h1024_sc_durch(p2_mass_flow_kg_h, p3_kv * 981.7);
    (d * d * p1_armaturen * 981.7 + p4_spread_factor * p5_length_m + p6_valve_loss_mbar) / 100.0
}

/// `FUN_00460720`: pure pressure-loss mode switch. The recovered signature
/// order is `(p1,p2,p3,mode,p5,p6,p7)` (six doubles plus 4-byte mode).
/// Observed callers only use modes0/1 (`(p1*0.001/p5)^2*p3`); modes2/4 are
/// translated arithmetic without observed callers, mode3/default return0.
/// Task-24 statically supports that the armature type2/3 caller `0x45e220` passes q in
/// m³/h (after its V44D search) into mode0/1, which multiplies by 0.001 again.
/// This is a statically recovered original defect candidate (dp term 1e-6) for families with
/// Kvs!=0; Kvs=0 is masked by the scDurch guard. The function below remains
/// faithful to the callee, including that second conversion.
pub fn pressure_loss_460720(p1: f64, p2: f64, p3: f64, mode: u8, p5: f64, p6: f64, p7: f64) -> f64 {
    match mode {
        0 | 1 => {
            let ratio = h1024_sc_durch(p1 * 0.001, p5);
            ratio * ratio * p3
        }
        2 => p6 * p3 * 0.5 * p2 * p2 * 0.01,
        4 => p7,
        _ => 0.0,
    }
}

/// Corrected physical pressure-loss core derived in task-24, for comparison
/// only: `q` is already m³/h, so no second 0.001 conversion is applied.
/// This is NOT the recovered original behavior of the type2/3 path; use
/// [`pressure_loss_460720`] for bug-faithful original arithmetic.
pub fn pressure_loss_from_volume_m3h_mbar(q_m3h: f64, kvs: f64, rho: f64) -> f64 {
    let ratio = h1024_sc_durch(q_m3h, kvs);
    ratio * ratio * rho
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_factor_boundaries_match_recovered_489380_switch() {
        assert_eq!(spread_factor_489380(5.0), 1.0);
        assert_eq!(spread_factor_489380(10.0), 1.0);
        assert_eq!(spread_factor_489380(10.0001), 0.75);
        assert_eq!(spread_factor_489380(15.0), 0.75);
        assert_eq!(spread_factor_489380(15.0001), 0.6);
        assert_eq!(spread_factor_489380(20.0), 0.6);
        assert_eq!(spread_factor_489380(20.0001), 0.45);
        assert_eq!(spread_factor_489380(f64::NAN), 1.0);
    }

    #[test]
    fn einrohr_pump_head_and_pressure_loss_match_derived_task23_vectors() {
        let pump_cases = [
            ((2.0, 300.0, 1.2, 0.75, 20.0, 20.0), 1.62330141591),
            ((1.0, 600.0, 1.8, 0.6, 15.0, 25.0), 1.47182348081),
            ((3.0, 0.0, 1.2, 0.75, 20.0, 30.0), 0.45),
            ((2.0, 300.0, 0.0, 0.75, 20.0, 30.0), 0.45),
            ((0.0, 300.0, 1.2, 0.75, 20.0, 20.0), 0.35),
            (
                (1.0, 551.7241379310345, 1.5, 0.75, 20.0, 25.0),
                1.77810611694,
            ),
        ];
        for ((p1, p2, p3, p4, p5, p6), expected) in pump_cases {
            let actual = einrohr_pump_head_m_460cc0(p1, p2, p3, p4, p5, p6);
            assert!(
                (actual - expected).abs() < 5.0e-12,
                "pump {p1}/{p2}/{p3}: {actual} vs {expected}"
            );
        }
        let loss = pressure_loss_460720(600.0, 0.0, 985.29, 1, 1.5, 0.0, 0.0);
        assert!((loss - 157.6464).abs() < 1.0e-12);
        let loss = pressure_loss_460720(300.0, 0.0, 981.7, 0, 1.2, 0.0, 0.0);
        assert!((loss - 61.35625).abs() < 1.0e-12);
        assert_eq!(
            pressure_loss_460720(300.0, 0.0, 981.7, 0, 0.0, 0.0, 0.0),
            0.0
        );
        assert!((pressure_loss_460720(1.0, 0.6, 980.0, 2, 1.0, 10.0, 0.0) - 17.64).abs() < 1.0e-12);
        assert_eq!(pressure_loss_460720(0.0, 0.0, 0.0, 4, 0.0, 0.0, 42.5), 42.5);
        assert_eq!(pressure_loss_460720(1.0, 1.0, 1.0, 3, 1.0, 1.0, 1.0), 0.0);
    }

    #[test]
    fn pressure_loss_460720_documents_task24_type23_double_scaling_boundary() {
        // 0x45e220 passes q=20 m³/h while mode0/1 internally applies 0.001
        // as if q were l/h: the recovered original dp term is 1e-6 of the
        // correctly unit-converted term. Base valve loss stays unchanged.
        let q_m3h = 20.0;
        let q_lh = 20_000.0;
        let kvs = 60.0;
        let rho = 985.29;
        let buggy_dp = pressure_loss_460720(q_m3h, 0.0, rho, 0, kvs, 0.0, 0.0);
        let correct_dp = pressure_loss_460720(q_lh, 0.0, rho, 0, kvs, 0.0, 0.0);
        assert!((buggy_dp - 0.00010947666666666666).abs() < 1.0e-15);
        assert!((correct_dp - 109.47666666666666).abs() < 1.0e-11);
        assert!((buggy_dp * 1.0e6 - correct_dp).abs() < 1.0e-8);
        assert_eq!(
            pressure_loss_from_volume_m3h_mbar(q_m3h, kvs, rho),
            correct_dp
        );
        assert_eq!(pressure_loss_from_volume_m3h_mbar(0.6, 0.0, rho), 0.0);
        // AB-QM/Durchflussregler families with Kvs=0 are masked by scDurch.
        assert_eq!(pressure_loss_460720(q_m3h, 0.0, rho, 0, 0.0, 0.0, 0.0), 0.0);
    }
}
