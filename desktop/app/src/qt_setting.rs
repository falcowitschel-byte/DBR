//! Pure port of `FUN_00460890` (`0x460890`–`0x460c5a`), the QT sensor-setting
//! table interpolation used by the Einrohrheizung record: result is written to
//! `EID+0xd8` ("QT-Fühlereinstellung", revolutions).
//!
//! Inputs recovered from the caller at `0x45a548`–`0x45a591`:
//! `tr_c = *(double*)(EID+0xd0)` (TR_nach), `bereich_index = byte EID+0x10e`
//! (0/1 temperature range), `regler_percent = atof(EID+0x10f)` (flow-controller
//! setting percent), `dn = *(double*)(V21D+0x38)`.
//!
//! The 4×9×7 double table comes verbatim from `DB8.EXE` at `0x4dbc90`,
//! including the documented class-2 row7/8 column0 raw anomalies
//! (`39.0`/`37.5`); it is intentionally not corrected.
//!
//! No EID project rows or runtime oracle exist in the supplied examples.
//! All test vectors are derived from the raw table and exact operation order.

/// Raw `T[klasse][zeile][spalte]` from DB8.EXE `0x4dbc90` (4×9×7 doubles).
const QT_TABLE: [[[f64; 7]; 9]; 4] = include!("qt_table.inc");

/// Column/y support points X `0x4dc470`: 0..=6.
const QT_X: [f64; 7] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
/// Row support points TH `0x4dc4a8`: 20,30,...,100.
const QT_TH: [f64; 9] = [20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0];

/// SCVAQP24 `vergleiche(a,b)`: equality when `|a-b| < 1e-8` (strict), else
/// ordering sign. Only called here with finite validated inputs.
fn qt_compare(a: f64, b: f64) -> i8 {
    if (a - b).abs() < 1.0e-8 {
        0
    } else if a < b {
        -1
    } else {
        1
    }
}

/// SCVAQF24 `scInterpolWert(x,xlo,ylo,xhi,yhi)` in recovered operation order.
/// Der Mittelwertzweig des Originals für `xhi ≈ xlo` entfällt, weil die festen
/// Tabellen keine gleichen Nachbarwerte enthalten.
fn qt_interpol(x: f64, xlo: f64, ylo: f64, xhi: f64, yhi: f64) -> f64 {
    ylo + (x - xlo) * (yhi - ylo) / (xhi - xlo)
}

/// Recovered clamp branch: if lo<=x { if hi<x {hi} else {x} } else {lo}.
/// Note the original's `lo>hi` behavior returns lo; the untouched table
/// anomaly makes this observable in out-of-domain paths.
fn qt_clamp(x: f64, lo: f64, hi: f64) -> f64 {
    if lo <= x {
        if hi < x { hi } else { x }
    } else {
        lo
    }
}

/// Pure QT sensor-setting interpolation `FUN_00460890`.
///
/// Returns `None` for non-finite inputs, or where the original would read
/// before its table bounds (negative row index for `regler < 20`, or negative
/// column index for `tr` below the selected row's first support point). Those
/// memory-dependent paths are deliberately rejected rather than silently
/// clamped or corrected. `regler > 100` extrapolates over TH\[90,100\] exactly
/// as the original formula does; the recommended engineering domain is
/// `regler ∈ [20,100]`, `bereich_index ∈ {0,1}`, `dn > 0`.
pub fn qt_setting_460890(
    tr_c: f64,
    bereich_index: u8,
    regler_percent: f64,
    dn: f64,
) -> Option<f64> {
    if !tr_c.is_finite() || !regler_percent.is_finite() || !dn.is_finite() {
        return None;
    }
    let bereich = u8::from(bereich_index != 0);
    let klasse = usize::from(dn > 20.0) * 2 + usize::from(bereich);

    let mut row: i32 = 8;
    while row >= 0 && qt_compare(regler_percent, QT_TH[row as usize]) < 0 {
        row -= 1;
    }
    if row < 0 {
        return None;
    }
    if row > 7 {
        row = 7;
    }
    let row = row as usize;

    let mut c0: i32 = 6;
    while c0 >= 0 && qt_compare(tr_c, QT_TABLE[klasse][row][c0 as usize]) < 0 {
        c0 -= 1;
    }
    if c0 < 0 {
        return None;
    }
    if c0 > 5 {
        c0 = 5;
    }
    let c0 = c0 as usize;

    let mut c1: i32 = 6;
    while c1 >= 0 && qt_compare(tr_c, QT_TABLE[klasse][row + 1][c1 as usize]) < 0 {
        c1 -= 1;
    }
    if c1 < 0 {
        return None;
    }
    if c1 > 5 {
        c1 = 5;
    }
    let c1 = c1 as usize;

    let t0 = qt_clamp(
        tr_c,
        QT_TABLE[klasse][row][c0],
        QT_TABLE[klasse][row][c0 + 1],
    );
    let f0 = qt_interpol(
        t0,
        QT_TABLE[klasse][row][c0],
        QT_X[c0],
        QT_TABLE[klasse][row][c0 + 1],
        QT_X[c0 + 1],
    );
    let t1 = qt_clamp(
        tr_c,
        QT_TABLE[klasse][row + 1][c1],
        QT_TABLE[klasse][row + 1][c1 + 1],
    );
    let f1 = qt_interpol(
        t1,
        QT_TABLE[klasse][row + 1][c1],
        QT_X[c1],
        QT_TABLE[klasse][row + 1][c1 + 1],
        QT_X[c1 + 1],
    );
    Some(qt_interpol(
        regler_percent,
        QT_TH[row],
        f0,
        QT_TH[row + 1],
        f1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_setting_matches_all_derived_task30_vectors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-qt-setting-golden.json")).unwrap(),
        )
        .expect("QT golden JSON");
        assert_eq!(golden["schema"], "danbasic8.rebuild.qt-setting-golden.v1");
        assert_eq!(golden["derived_static_only"], true);
        assert_eq!(golden["stored_oracle"], false);
        let cases = golden["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 30);
        let mut valid = 0;
        for case in cases {
            let actual = qt_setting_460890(
                case["tr_c"].as_f64().unwrap(),
                case["bereich_index"].as_u64().unwrap() as u8,
                case["regler_percent"].as_f64().unwrap(),
                case["dn"].as_f64().unwrap(),
            );
            if case["expected_result"].is_null() {
                assert!(actual.is_none(), "{case}: unexpected {actual:?}");
            } else {
                let expected = case["expected_result"].as_f64().unwrap();
                let actual = actual.unwrap_or_else(|| panic!("{case}: expected {expected}"));
                // The derived model and operation order are bit-exact.
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{case}: {actual} vs {expected}"
                );
                valid += 1;
            }
        }
        assert_eq!(valid, 22);
        assert_eq!(QT_TABLE[2][7][0], 39.0);
        assert_eq!(QT_TABLE[2][8][0], 37.5);
    }

    #[test]
    fn qt_setting_tolerance_and_anomaly_boundaries_are_explicit() {
        // DN>20 is strict, as is the 1e-8 equality tolerance.
        assert!(qt_setting_460890(42.0, 0, 20.0, 20.0).is_some());
        assert!(qt_setting_460890(42.0, 0, 20.0, 20.0000001).is_some());
        assert!(
            qt_setting_460890(42.0, 0, 20.0, 20.0) != qt_setting_460890(42.0, 0, 20.0, 20.0000001)
        );
        // Memory-before-table paths are rejected rather than emulated.
        assert!(qt_setting_460890(40.0, 0, 19.9, 15.0).is_none());
        assert!(qt_setting_460890(25.0, 0, 20.0, 15.0).is_none());
        assert!(qt_setting_460890(30.0, 0, 95.0, 25.0).is_none());
        assert!(qt_setting_460890(f64::NAN, 0, 20.0, 15.0).is_none());
        // Raw anomaly is preserved for a valid in-table path at 31.5.
        let valid_after_anomaly = qt_setting_460890(31.5, 0, 95.0, 25.0).unwrap();
        assert!((valid_after_anomaly - 1.3).abs() < 1.0e-12);
    }
}
