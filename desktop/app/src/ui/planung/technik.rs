use super::model::*;
use super::number;
use crate::catalog::VdiRadiatorRow;
use crate::radiator::{VdiRadiatorHeatingInput, vdi_radiator_heating_output_w};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub method: u8,
    pub boost: f64,
    pub envelope: f64,
    pub openings: f64,
    pub supply: f64,
    pub supply_c: f64,
    pub transfer: f64,
    pub transfer_c: f64,
    pub exhaust: f64,
    pub combustion: f64,
    pub air_offset: f64,
    pub checked: bool,
}
impl Design {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.method <= 2, "Unbekanntes Heizlastverfahren.");
        for v in [
            self.boost,
            self.envelope,
            self.openings,
            self.supply,
            self.transfer,
            self.exhaust,
            self.combustion,
        ] {
            valid(v, 0., 1e6)?;
        }
        for t in [self.supply_c, self.transfer_c, self.air_offset] {
            valid(t, -100., 100.)?;
        }
        Ok(())
    }
    pub fn name(&self) -> &'static str {
        match self.method {
            1 => "Vereinfacht · Abschnitt 7",
            2 => "Raumbilanz · Abschnitt 6",
            _ => "Überschlag",
        }
    }
    pub fn air_at(&self, minimum: f64, inside: f64, outside: f64, envelope: f64) -> f64 {
        let tech = (self.supply + self.transfer).max(self.exhaust + self.combustion);
        let fresh = (envelope + self.openings).max(minimum - tech);
        let t = inside + self.air_offset;
        0.34 * (fresh * (t - outside)
            + self.supply * (t - self.supply_c)
            + self.transfer * (t - self.transfer_c))
    }
    pub fn air_text(&self, env: f64) -> String {
        format!(
            "Hülle {} · Öffnungen {} · Zuluft {} bei {} °C · Überströmung {} bei {} °C · Abluft {} · Verbrennung {} (jeweils m³/h) · Korrektur der Lufttemperatur {} K",
            number(env, 2),
            number(self.openings, 2),
            number(self.supply, 2),
            number(self.supply_c, 1),
            number(self.transfer, 2),
            number(self.transfer_c, 1),
            number(self.exhaust, 2),
            number(self.combustion, 2),
            number(self.air_offset, 1)
        )
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub bridge: f64,
    pub factor: f64,
    pub correction: f64,
    pub group: u8,
    pub interior: bool,
}
impl Default for Boundary {
    fn default() -> Self {
        Self {
            bridge: 0.1,
            factor: 1.,
            correction: 1.,
            group: 0,
            interior: false,
        }
    }
}
impl Part {
    pub fn transfer(&self, mode: u8, inside: f64, outside: f64) -> f64 {
        let b = &self.boundary;
        if mode == 0 {
            return self.loss(inside, outside);
        }
        if mode == 2 && self.detail.kind > 0 {
            return self.specific(inside, outside);
        }
        let dt = inside - outside;
        let scale = match mode {
            1 => {
                (match b.group {
                    1 => 0.5,
                    2 => 0.3,
                    3 if inside - self.adjacent.unwrap_or(inside) > 4. => 0.3,
                    3 => 0.,
                    _ => 1.,
                }) * if b.interior { 1.25 } else { 1. }
            }
            _ => b.factor * b.correction,
        };
        self.area * (self.u + b.bridge) * scale * dt
    }
    pub fn details(&self, mode: u8) -> String {
        let b = &self.boundary;
        let boundary = match mode {
            1 => format!(
                "{} · {}",
                [
                    "Außenluft",
                    "Unbeheizt / andere Einheit",
                    "Erdreich",
                    "Beheizt"
                ][b.group as usize],
                if b.interior {
                    "Innenmaß Außenwand × 1,25"
                } else {
                    "Außenmaß"
                }
            ),
            _ => format!(
                "Temperaturfaktor {} · U-Korrekturfaktor {}",
                number(b.factor, 3),
                number(b.correction, 3)
            ),
        };
        format!("{boundary} · ΔU {} W/(m²·K)", number(b.bridge, 3))
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub flow: f64,
    pub back: f64,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub count: u16,
    pub margin: f64,
    pub filter: String,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            flow: 55.,
            back: 45.,
            width: 2000.,
            height: 900.,
            depth: 200.,
            count: 1,
            margin: 0.,
            filter: String::new(),
        }
    }
}
impl Search {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.flow, 0., 150.)?;
        valid(self.back, 0., 150.)?;
        for v in [self.width, self.height, self.depth] {
            valid(v, 1., 10000.)?;
        }
        valid(self.margin, 0., 100.)?;
        valid(self.count.into(), 1., 1000.)
    }
    fn fits(&self, row: &VdiRadiatorRow) -> bool {
        matches!(row.mode, 'M' | 'S' | 'A')
            && row.height_mm > 0.
            && row.height_mm <= self.height
            && row.thickness_mm > 0.
            && row.thickness_mm <= self.depth
            && row.heating_exponent > 0.
            && row.norm_heat_output_w > 0.
            && (self.filter.trim().is_empty()
                || row.body_key.contains(self.filter.trim())
                || row.construction_type_code == self.filter.trim())
    }
    pub fn find(&self, rows: &[VdiRadiatorRow], inside: f64, target: f64) -> Option<Emitter> {
        if !(self.flow > self.back && self.back > inside && target > 0.) {
            return None;
        }
        let goal = target * (1. + self.margin / 100.) / f64::from(self.count);
        let mut best = None;
        let mut limit = f64::INFINITY;
        for row in rows.iter().filter(|row| self.fits(row)) {
            for &length in row
                .lengths_mm
                .as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|&&l| l > 0. && l <= self.width)
            {
                let Some(q) = self.output(row, length, inside) else {
                    continue;
                };
                if q >= goal && q < limit && q <= 1e9 {
                    limit = q;
                    best = Some((row, length));
                }
            }
        }
        best.map(|(row, l)| Emitter {
            name: format!(
                "{} · Typ {} · {:.0} × {:.0} × {:.0} mm",
                row.body_key, row.construction_type_code, l, row.height_mm, row.thickness_mm
            ),
            quantity: self.count,
            watts: limit,
            flow: self.flow,
            back: self.back,
            design_inside: Some(inside),
            ..Emitter::new("Heizkörper")
        })
    }
    fn output(&self, r: &VdiRadiatorRow, l: f64, inside: f64) -> Option<f64> {
        vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
            mode: r.mode,
            norm_heat_output_w: r.norm_heat_output_w,
            heating_exponent: r.heating_exponent,
            length_mm: l,
            section_length_mm: r.section_length_mm,
            differential_length_mm: r.differential_length_mm,
            blind_length_mm: r.blind_length_mm,
            blind_output_reduction_percent: r.blind_output_reduction_percent,
            flow_temperature_c: self.flow,
            return_temperature_c: self.back,
            room_temperature_c: inside,
            deduction_percent: 0.,
        })
        .filter(|w| w.is_finite() && *w > 0.)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub pipe: f64,
    pub bore: f64,
    pub zeta: f64,
    pub fixed: f64,
    pub valve: f64,
    pub rough: f64,
}
impl Default for Branch {
    fn default() -> Self {
        Self {
            pipe: 0.,
            bore: 12.,
            zeta: 0.,
            fixed: 0.,
            valve: 10.,
            rough: 0.01,
        }
    }
}
impl Branch {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.pipe, 0., 1e5)?;
        valid(self.bore, 1., 1000.)?;
        valid(self.zeta, 0., 1e5)?;
        valid(self.fixed, 0., 1e5)?;
        valid(self.valve, 0.1, 1000.)?;
        valid(self.rough, 0., 1.)?;
        anyhow::ensure!(self.rough < self.bore, "Rohrrauheit prüfen.");
        Ok(())
    }
}
pub struct Circuit {
    pub liters: f64,
    pub speed: f64,
    pub pipe_kpa: f64,
    pub valve: f64,
    pub count: f64,
}
impl Circuit {
    pub fn required(&self) -> f64 {
        self.pipe_kpa + self.valve
    }
    pub fn line(&self, head: f64) -> String {
        let dp = head - self.pipe_kpa;
        let kv = self.liters / 1000. / (dp / 100.).sqrt();
        format!(
            "{} l/h je Kreis · {} m/s · Strecke {} kPa · Ventil {} kPa · kv-Wert {} m³/h",
            number(self.liters, 2),
            number(self.speed, 3),
            number(self.pipe_kpa, 2),
            number(dp, 2),
            number(kv, 3)
        )
    }
}
pub(super) fn friction(re: f64, k: f64) -> f64 {
    let lam = 64. / re;
    if re <= 2300. {
        return lam;
    }
    let turbulent = 0.25 / (k / 3.7 + 5.74 / re.powf(0.9)).log10().powi(2);
    if re >= 4000. {
        return turbulent;
    }
    lam + (turbulent - lam) * (re - 2300.) / 1700.
}
impl Emitter {
    pub fn circuit(&self, share: f64) -> Option<Circuit> {
        let b = &self.branch;
        let length = b.pipe + self.length;
        if length <= 0. || self.flow <= self.back || share <= 0. || self.watts <= 0. {
            return None;
        }
        // Wasser bei rund 40 °C. Volumenstrom in l/h aus dem Leistungsanteil je Kreis.
        let liters = self.watts * share * 3600. / (4179. * 0.992 * (self.flow - self.back));
        let d = b.bore / 1000.;
        let speed = liters / 3.6e6 / (std::f64::consts::PI * d * d / 4.);
        let re = speed * d / 0.000000658;
        let pipe_kpa = b.fixed
            + (friction(re, b.rough / b.bore) * length / d + b.zeta) * 992. * speed * speed / 2000.;
        Some(Circuit {
            liters,
            speed,
            pipe_kpa,
            valve: b.valve,
            count: self.quantity.into(),
        })
    }
}
pub struct Network {
    pub constraint: String,
    pub supply: super::netz::Side,
    pub back: super::netz::Side,
    pub pump: Option<super::produkte::Pump>,
    pub flow: f64,
    pub branch: f64,
    pub common: f64,
}
impl Network {
    pub fn text(&self) -> String {
        format!(
            "{} l/h · Pumpendruck mindestens {} kPa (davon gemeinsam {} kPa) · Förderhöhe {} m",
            number(self.flow, 2),
            number(self.branch + self.common, 2),
            number(self.common, 2),
            number((self.branch + self.common) * 1000. / (992. * 9.81), 2)
        )
    }
}
impl Space {
    pub fn share(&self, outside: f64) -> Option<f64> {
        let load = self.demand(outside)?;
        let power = self.power()?;
        (load > 0. && power >= load).then_some(load / power)
    }
}
impl Building {
    pub fn network(&self) -> Option<Network> {
        self.calculate().ok()
    }
}
impl Boundary {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.group.into(), 0., 3.)?;
        valid(self.bridge, 0., 5.)?;
        valid(self.factor, -5., 5.)?;
        valid(self.correction, 0., 5.)
    }
}
#[cfg(test)]
mod tests {
    use super::super::report;
    use super::*;
    fn room() -> Space {
        let mut r = Space::new("1".into());
        r.width = 4.;
        r.length = 5.;
        r.parts.push(Part {
            detail: Default::default(),
            internal: false,
            name: "Wand".into(),
            area: 12.,
            u: 0.5,
            adjacent: None,
            boundary: Boundary::default(),
        });
        r
    }
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.00001, "{a} ≠ {b}");
    }
    #[test]
    fn boundaries_and_detailed_air() {
        let mut r = room();
        r.design.method = 1;
        assert_eq!(r.demand(-10.), None);
        r.design.checked = true;
        close(r.demand(-10.).unwrap(), 471.);
        r.parts[0].boundary.interior = true;
        close(r.transmission(-10.), 270.);
        assert!(r.parts[0].details(1).contains("Innenmaß"));
        r.parts[0].boundary.interior = false;
        for (group, adjacent, q) in [(1, 0., 108.), (2, 0., 64.8), (3, 16., 0.), (3, 15., 64.8)] {
            let p = &mut r.parts[0];
            p.boundary.group = group;
            p.adjacent = Some(adjacent);
            assert!(p.details(1).contains("ΔU"));
            close(r.transmission(-10.), q);
        }
        r.design = Design {
            method: 2,
            checked: true,
            boost: 100.,
            envelope: 8.,
            openings: 2.,
            supply: 10.,
            supply_c: 16.,
            transfer: 5.,
            transfer_c: 18.,
            exhaust: 12.,
            combustion: 1.,
            air_offset: 0.,
        };
        r.parts[0].boundary.factor = 0.5;
        close(r.ventilation(-10.), 119.);
        close(r.demand(-10.).unwrap(), 327.);
        r.air = 1.;
        close(r.ventilation(-10.), 374.);
        r.design.exhaust = 40.;
        close(r.ventilation(-10.), 119.);
        let mut plan = Plan::new();
        plan.buildings[0].rooms.push(r);
        plan.validate().unwrap();
        let s = report::render(&plan);
        assert!(s.contains("U-Korrekturfaktor") && s.contains("Überströmung"));
        plan.buildings[0].rooms[0].design.method = 1;
        assert!(report::render(&plan).contains("Beheizt"));
        plan.buildings[0].rooms[0].design.method = 3;
        assert!(plan.validate().is_err());
    }
    #[test]
    fn parallel_paths_and_valves() {
        let mut p = Plan::new();
        let b = &mut p.buildings[0];
        b.common = 4.;
        assert!(b.network().is_none());
        let mut r = room();
        r.manual = Some(1000.);
        let mut e = Emitter::new("Heizkörper");
        e.quantity = 2;
        e.watts = 600.;
        assert!(e.circuit(1.).is_none());
        e.branch.pipe = 20.;
        r.emitters.push(e);
        b.rooms.push(r.clone());
        let mut second = r.clone();
        second.emitters[0].branch.fixed = 5.;
        b.rooms.push(second);
        let n = b.network().unwrap();
        close(n.flow, 2000. * 3600. / (4179. * 0.992 * 10.));
        let c = r.emitters[0].circuit(r.share(-10.).unwrap()).unwrap();
        close(n.branch - c.pipe_kpa, 15.);
        assert!(c.line(n.branch).contains("0,112"));
        assert!(report::render(&p).contains("Pumpendruck"));
        p.buildings[0].rooms[0].manual = Some(1500.);
        assert!(p.buildings[0].network().is_none());
        close(friction(1000., 0.001), 0.064);
        assert!(friction(3500., 0.001) > 0.02 && friction(5000., 0.001) > 0.02);
    }
    #[test]
    fn smallest_valid_listed_size() {
        let mut row = VdiRadiatorRow {
            body_key: "Test".into(),
            lengths_mm: Some(vec![2000., 1000., 400.]),
            performance_key: String::new(),
            construction_group_code: String::new(),
            construction_type_code: "22".into(),
            mode: 'M',
            height_mm: 600.,
            thickness_mm: 100.,
            section_length_mm: 0.,
            differential_length_mm: 0.,
            blind_length_mm: 0.,
            blind_output_reduction_percent: 0.,
            norm_heat_output_w: 1000.,
            heating_exponent: 1.3,
        };
        let mut s = Search {
            flow: 75.,
            back: 65.,
            ..Search::default()
        };
        let e = s.find(std::slice::from_ref(&row), 20., 900.).unwrap();
        assert!(e.name.contains("1000 ×") && e.watts >= 900. && !e.usable(21.));
        s.margin = 25.;
        s.width = 1000.;
        assert!(s.find(std::slice::from_ref(&row), 20., 900.).is_none());
        s.count = 2;
        assert!(s.find(std::slice::from_ref(&row), 20., 900.).is_some());
        s.back = 75.;
        assert!(s.find(std::slice::from_ref(&row), 20., 900.).is_none());
        s.back = 65.;
        s.filter = "22".into();
        assert!(s.find(std::slice::from_ref(&row), 20., 500.).is_some());
        s.filter = "Test".into();
        assert!(s.find(std::slice::from_ref(&row), 20., 500.).is_some());
        row.norm_heat_output_w = f64::INFINITY;
        assert!(s.find(std::slice::from_ref(&row), 20., 500.).is_none());
        row.lengths_mm = None;
        assert!(Search::default().find(&[row], 20., 1.).is_none());
    }
}
