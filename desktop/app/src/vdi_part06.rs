//! Reference equations from the application example in **VDI 3805 Blatt 6
//! (2022-01)**, pages 31–35: `PART06_Kuehlung`, `PART06_Heizung`, and their
//! local `Luft` helper.
//!
//! These are the standard's example script bodies recovered from the user's
//! supplied VDI PDF. They are not bytes recovered from a DanBasic
//! `h10vdi`/`H61vdi` database. The standard also declares `_A`, Technik and
//! Druckdifferenz functions but does not print bodies for those variants in
//! the supplied Part 6. Results here are raw floating-point values, not the
//! formatted record arrays of the original application.

const D1: [f64; 5] = [30.0, 45.0, 55.0, 75.0, 100.0];
const NN: [f64; 5] = [413.0, 606.0, 893.0, 1188.0, 1545.0];

/// Outputs of the VDI part's local moist-air helper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part06Air {
    /// Water-vapour mass divided by dry-air mass (the function result).
    pub humidity_ratio: f64,
    /// Moist-air density written through the third argument.
    pub moist_air_density_kg_per_m3: f64,
}

/// VDI 3805 Part 6 example helper `Luft(t, RelFeuchte, DichteFeuchteLuft)`.
/// `relative_humidity_percent` is the VDI `Phi` input interpreted as a
/// percentage.
pub fn vdi3805_part06_air(t_c: f64, relative_humidity_percent: f64) -> Part06Air {
    let tk = 273.15;
    let pressure = 101_325.0;
    let relative_fraction = relative_humidity_percent / 100.0;
    let saturation_pressure = 611.2 * (17.62 * t_c / (243.12 + t_c)).exp();
    let vapour_pressure = relative_fraction * saturation_pressure;
    let vapour_density = vapour_pressure / 461.51 / (tk + t_c);
    let dry_air_density = (pressure - vapour_pressure) / 287.058 / (tk + t_c);
    let mixture_gas_constant = 287.058
        / (1.0 - (relative_fraction * saturation_pressure / pressure) * (1.0 - 287.058 / 461.51));
    let moist_air_density = pressure / mixture_gas_constant / (tk + t_c);
    Part06Air {
        humidity_ratio: vapour_density / dry_air_density,
        moist_air_density_kg_per_m3: moist_air_density,
    }
}

fn stage_common(stage: usize) -> (f64, f64, f64) {
    let rel_n = D1[stage];
    let vpl = -0.0200382 * rel_n.powi(2) + 8.2620712 * rel_n - 86.106;
    let n = NN[stage];
    let lw = -4.58e-8 * n.powi(3) + 0.000130367 * n.powi(2) - 0.081503336 * n + 38.69868277;
    (rel_n, vpl, lw)
}

/// One output stage of the VDI 3805 Part 6 example `PART06_Heizung`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part06HeatingStage {
    pub stage: u8,
    pub rel_n_percent: f64,
    pub lw_db: f64,
    pub lp_db: f64,
    pub vpl_m3_per_h: f64,
    pub ta_c: f64,
    pub mpw_kg_per_h: f64,
    pub re: f64,
    pub qpg_w: f64,
}

/// Execute the five-stage `PART06_Heizung` example from VDI 3805 Part 6.
/// No clamping or rounding is applied; the output is the raw model arithmetic.
pub fn vdi3805_part06_heating(
    tv_c: f64,
    tr_c: f64,
    te_c: f64,
    viskw: f64,
) -> [Part06HeatingStage; 5] {
    let c1 = [34.82, 70.14, 94.42, 126.60, 115.45];
    let n1 = [1.06, 0.96, 0.97, 0.96, 1.04];
    let diameter_m = 18.0 / 1000.0;
    let dtm = (tv_c + tr_c) / 2.0 - te_c;
    std::array::from_fn(|index| {
        let (rel_n, vpl, lw) = stage_common(index);
        let qpg = c1[index] * dtm.powf(n1[index]);
        let mpw = qpg / ((tv_c - tr_c) * 4.2 / 3.6);
        let ta = te_c + qpg / vpl / 0.335;
        let x = mpw / 1000.0 / 3600.0 / (diameter_m * diameter_m * std::f64::consts::PI / 4.0);
        let re = x * diameter_m / (viskw * 0.000001);
        Part06HeatingStage {
            stage: index as u8 + 1,
            rel_n_percent: rel_n,
            lw_db: lw,
            lp_db: lw - 7.0,
            vpl_m3_per_h: vpl,
            ta_c: ta,
            mpw_kg_per_h: mpw,
            re,
            qpg_w: qpg,
        }
    })
}

/// One output stage of the VDI 3805 Part 6 example `PART06_Kuehlung`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part06CoolingStage {
    pub stage: u8,
    pub rel_n_percent: f64,
    pub lw_db: f64,
    pub lp_db: f64,
    pub vpl_m3_per_h: f64,
    pub ta_c: f64,
    pub mpk_kg_per_h: f64,
    pub mpw_kg_per_h: f64,
    pub re: f64,
    pub qps_w: f64,
    pub qpl_w: f64,
    pub qpg_w: f64,
}

/// Execute the five-stage `PART06_Kuehlung` example from VDI 3805 Part 6.
/// The example body overwrites `RhoL` with 1.2 and does not consume `RhoW`;
/// those declared inputs therefore do not appear in this Rust signature.
pub fn vdi3805_part06_cooling(
    tv_c: f64,
    tr_c: f64,
    te_c: f64,
    phi_percent: f64,
    viskw: f64,
) -> [Part06CoolingStage; 5] {
    let c1 = [44.34, 82.59, 115.42, 161.31, 213.3];
    let n1 = [0.99, 0.95, 0.90, 0.86, 0.84];
    let diameter_m = 18.0 / 1000.0;
    let dtm = te_c - (tv_c + tr_c) / 2.0;
    let saturation_correction = -0.00141035999155174 * phi_percent + 1.07691819959879;
    let phiaus = 0.00029942 * phi_percent.powi(3) - 0.05812484 * phi_percent.powi(2)
        + 3.76611302 * phi_percent
        + 17.7198597;
    let incoming = vdi3805_part06_air(te_c, phi_percent);
    std::array::from_fn(|index| {
        let (rel_n, vpl, lw) = stage_common(index);
        let qps = c1[index] * dtm.powf(n1[index]) * saturation_correction;
        let ta = te_c - qps / vpl / 0.335;
        let outgoing = vdi3805_part06_air(ta, phiaus);
        let mpk = (incoming.humidity_ratio - outgoing.humidity_ratio)
            * vpl
            * outgoing.moist_air_density_kg_per_m3;
        let qpl = mpk * 2445.0 * 10.0 / 36.0;
        let qpg = qps + qpl;
        let mpw = qpg / ((tr_c - tv_c) * 4.2 / 3.6);
        let x = mpw / 1000.0 / 3600.0 / (diameter_m * diameter_m * std::f64::consts::PI / 4.0);
        let re = x * diameter_m / (viskw * 0.000001);
        Part06CoolingStage {
            stage: index as u8 + 1,
            rel_n_percent: rel_n,
            lw_db: lw,
            lp_db: lw - 7.0,
            vpl_m3_per_h: vpl,
            ta_c: ta,
            mpk_kg_per_h: mpk,
            mpw_kg_per_h: mpw,
            re,
            qps_w: qps,
            qpl_w: qpl,
            qpg_w: qpg,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, printed: f64, tolerance: f64) {
        assert!(
            (actual - printed).abs() <= tolerance,
            "actual {actual} vs published rounded value {printed} (tolerance {tolerance})"
        );
    }

    #[test]
    fn part06_heating_reproduces_vdi_table_9() {
        let rows = vdi3805_part06_heating(75.0, 69.0, 20.0, 0.538);
        let rel_n = [30.0, 45.0, 55.0, 75.0, 100.0];
        let lw = [24.0, 27.0, 37.0, 49.0, 55.0];
        let lp = [17.0, 20.0, 30.0, 42.0, 48.0];
        let vpl = [144.0, 245.0, 308.0, 421.0, 540.0];
        let ta = [67.7, 57.9, 62.3, 59.9, 58.9];
        let mpw = [327.86, 444.87, 623.00, 802.97, 1004.48];
        let re = [11974.0, 16247.0, 22753.0, 29326.0, 36685.0];
        let qpg = [2295.1, 3114.1, 4361.0, 5620.8, 7031.3];
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.stage, index as u8 + 1);
            close(row.rel_n_percent, rel_n[index], 0.0);
            close(row.lw_db, lw[index], 0.5);
            close(row.lp_db, lp[index], 0.5);
            close(row.vpl_m3_per_h, vpl[index], 0.5);
            close(row.ta_c, ta[index], 0.051);
            close(row.mpw_kg_per_h, mpw[index], 0.006);
            close(row.re, re[index], 0.51);
            close(row.qpg_w, qpg[index], 0.051);
        }
    }

    #[test]
    fn part06_cooling_reproduces_vdi_table_8_at_phi_70() {
        let rows = vdi3805_part06_cooling(16.0, 18.0, 27.0, 70.0, 1.090);
        let rel_n = [30.0, 45.0, 55.0, 75.0, 100.0];
        let lw = [24.0, 27.0, 37.0, 49.0, 55.0];
        let lp = [17.0, 20.0, 30.0, 42.0, 48.0];
        let vpl = [144.0, 245.0, 308.0, 421.0, 540.0];
        let ta = [18.2, 18.2, 18.3, 18.9, 19.0];
        let mpk = [0.467, 0.788, 0.968, 1.068, 1.299];
        let re = [5727.0, 9700.0, 12010.0, 14433.0, 17966.0];
        let qps = [423.9, 720.0, 896.8, 1143.1, 1443.5];
        let qpl = [317.4, 535.5, 657.7, 725.1, 882.0];
        let qpg = [741.3, 1255.5, 1554.6, 1868.2, 2325.5];
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.stage, index as u8 + 1);
            close(row.rel_n_percent, rel_n[index], 0.0);
            close(row.lw_db, lw[index], 0.5);
            close(row.lp_db, lp[index], 0.5);
            close(row.vpl_m3_per_h, vpl[index], 0.5);
            close(row.ta_c, ta[index], 0.051);
            close(row.mpk_kg_per_h, mpk[index], 0.00051);
            close(row.re, re[index], 0.51);
            close(row.qps_w, qps[index], 0.051);
            close(row.qpl_w, qpl[index], 0.051);
            close(row.qpg_w, qpg[index], 0.051);
        }
    }

    #[test]
    fn part06_air_helper_returns_ratio_and_moist_density() {
        let air = vdi3805_part06_air(27.0, 70.0);
        assert!(air.humidity_ratio > 0.0 && air.humidity_ratio.is_finite());
        assert!(air.moist_air_density_kg_per_m3 > 1.1);
        assert!(air.moist_air_density_kg_per_m3 < 1.2);
    }
}
