use super::{model::*, number};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: [&str; 7] = [
    "Faktoren vorgegeben",
    "Außenluft",
    "Unbeheizter Bereich",
    "Gleiche Einheit",
    "Andere Einheit",
    "Bodenplatte",
    "Kellerwand",
];
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    pub kind: u8,
    pub depth: f64,
    pub ground_area: f64,
    pub perimeter: f64,
    pub water: bool,
    pub offset: f64,
    #[serde(skip)]
    pub mean: f64,
}
impl Detail {
    pub fn ground(&self) -> bool {
        matches!(self.kind, 5 | 6)
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.kind.into(), 0., 6.)?;
        valid(self.ground_area, 0., 1e7)?;
        valid(self.perimeter, 0., 1e6)?;
        valid(self.depth, 0., 100.)?;
        valid(self.offset, -50., 50.)
    }
}
impl Part {
    pub fn is_internal(&self) -> bool {
        matches!(self.detail.kind, 3 | 4) || (self.detail.kind == 0 && self.internal)
    }
    pub fn equivalent(&self) -> Option<f64> {
        let d = &self.detail;
        let u = self.u + self.boundary.bridge;
        if d.depth > 5. || u <= 0. {
            return None;
        }
        let q = if d.kind == 5 {
            let width = 2. * d.ground_area / d.perimeter;
            if !(2. ..=50.).contains(&width) || self.u > 4. {
                return None;
            }
            0.9671
                / (-7.455
                    + (10.76 + width).powf(0.5532)
                    + (9.773 + d.depth).powf(0.6027)
                    + (0.0265 + u).powf(-0.9296))
                - 0.0203
        } else {
            if self.u > 3. || d.depth <= 0. {
                return None;
            }
            0.93328 / (-2.1552 + 1. + (1.466 + d.depth).powf(0.45325) + (0.1006 + u).powf(-1.0068))
                - 0.0692
        };
        (q > 0. && q.is_finite()).then_some(q)
    }
    pub fn specific(&self, inside: f64, outside: f64) -> f64 {
        let x = &self.detail;
        let t = inside + x.offset;
        let per_m2 = match x.kind {
            1 => (self.u + self.boundary.bridge) * self.boundary.correction * (t - outside),
            2..=4 => self.u * (t - self.adjacent.unwrap_or(inside)),
            _ => {
                1.45 * self.equivalent().unwrap_or_default()
                    * (t - x.mean)
                    * if x.water { 1.15 } else { 1. }
            }
        };
        per_m2 * self.area
    }
    pub fn description(&self) -> String {
        let x = &self.detail;
        let s = match x.kind {
            1 => format!(
                "U-Korrektur {} · ΔU {} W/(m²·K)",
                number(self.boundary.correction, 3),
                number(self.boundary.bridge, 3)
            ),
            2..=4 => format!(
                "angrenzend {}",
                self.adjacent
                    .map_or("offen".into(), |v| format!("{} °C", number(v, 1)))
            ),
            _ => format!(
                "A {} m² · P {} m · Tiefe {} m · Grundwasserfaktor {} · ΔU {} W/(m²·K) · U-Äquivalent {} W/(m²·K)",
                number(x.ground_area, 2),
                number(x.perimeter, 2),
                number(x.depth, 2),
                if x.water { "1,15" } else { "1,00" },
                number(self.boundary.bridge, 3),
                self.equivalent().map_or("offen".into(), |v| number(v, 4))
            ),
        };
        format!(
            "{} · {s} · Temperaturkorrektur {} K",
            KINDS[x.kind as usize],
            number(x.offset, 2)
        )
    }
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub climate: bool,
    pub reference: f64,
    pub mean: f64,
    pub site: f64,
    pub altitude: f64,
    pub tau: f64,
    pub climate_source: String,
    pub geometry: String,
    pub ventilation: String,
    pub author: String,
    pub date: String,
    pub agreement: String,
    pub reheating: String,
}
impl Proof {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.reference, -100., 60.)?;
        valid(self.mean, -50., 50.)?;
        for v in [self.site, self.altitude] {
            valid(v, -500., 5000.)?;
        }
        valid(self.tau, 0., 1e5)
    }
    pub fn corrections(&self) -> (f64, f64) {
        let delta = self.site - self.altitude;
        (
            if delta.abs() >= 200. {
                -0.01 * delta
            } else {
                0.
            },
            (0.016 * self.tau - 0.8).clamp(0., 4.),
        )
    }
    pub fn text(&self) -> String {
        let (h, m) = self.corrections();
        format!(
            "Referenz {} °C bei {} m · Standort {} m · Höhenkorrektur {} K · Zeitkonstante {} h · Korrektur {} K · Jahresmittel {} °C",
            number(self.reference, 2),
            number(self.altitude, 1),
            number(self.site, 1),
            number(h, 2),
            number(self.tau, 1),
            number(m, 2),
            number(self.mean, 2)
        )
    }
}
fn require(list: &mut Vec<String>, ok: bool, name: &str) {
    if !ok {
        list.push(name.to_string());
    }
}
impl Building {
    pub fn climate(&mut self) {
        if self.audit.derive {
            self.proof.tau = self.audit.tau().unwrap_or_default();
        }
        let proof = &self.proof;
        if proof.climate {
            let (h, m) = proof.corrections();
            self.outside = proof.reference + h + m;
        }
        for r in &mut self.rooms {
            for p in &mut r.parts {
                p.detail.mean = proof.mean;
            }
        }
    }
    pub fn issues(&self) -> Vec<String> {
        let mut out = vec![];
        let c = &self.proof;
        for (field, label) in [
            (&self.name, "Gebäude"),
            (&self.street, "Straße"),
            (&self.town, "Ort"),
            (&c.author, "Bearbeitung"),
            (&c.date, "Datum"),
            (&c.agreement, "Vereinbarung und Nutzung"),
            (&c.climate_source, "Klimabeleg"),
            (&c.geometry, "Bauteil- und Flächenbeleg"),
            (&c.ventilation, "Lüftungsbeleg"),
            (&c.reheating, "Aufheizkonzept"),
        ] {
            require(&mut out, !field.trim().is_empty(), label);
        }
        require(
            &mut out,
            self.postal.len() == 5 && self.postal.bytes().all(|v| v.is_ascii_digit()),
            "Postleitzahl",
        );
        require(
            &mut out,
            c.climate && c.reference < c.mean && self.outside < c.mean,
            "Standortklima prüfen",
        );
        require(&mut out, !self.rooms.is_empty(), "Räume fehlen");
        let mut ids = BTreeSet::new();
        let mut units = BTreeMap::new();
        for r in &self.rooms {
            let key = (r.unit.trim(), r.level.trim(), r.no.trim());
            require(&mut out, ids.insert(key), &format!("Raum {} doppelt", r.no));
            let unit = units.entry(r.air_data.zone).or_insert(r.unit.trim());
            require(
                &mut out,
                *unit == r.unit.trim(),
                &format!("Zone {} mehreren Einheiten zugewiesen", r.air_data.zone),
            );
            r.check(&mut out, self.outside);
        }
        out.extend(self.audit.issues(self));
        out
    }
}
impl Space {
    fn check(&self, list: &mut Vec<String>, outside: f64) {
        let tag = format!("{} {}", self.no, self.name);
        for (ok, msg) in [
            (
                !self.unit.trim().is_empty()
                    && !self.no.trim().is_empty()
                    && !self.name.trim().is_empty(),
                "Einheit oder Raumkennung fehlt",
            ),
            (
                self.design.method == 2 && self.manual.is_none() && self.demand(outside).is_some(),
                "detaillierte Berechnung offen",
            ),
            (self.air_data.result.is_some(), "Lüftungszone offen"),
            (
                self.air > 0. || self.design.supply > 0. || self.design.transfer > 0.,
                "Luftwechsel prüfen",
            ),
            (
                self.height < 4. || !self.note.trim().is_empty(),
                "Temperaturverlauf hoher Räume belegen",
            ),
        ] {
            require(list, ok, &format!("{tag} · {msg}"));
        }
        for p in &self.parts {
            let d = &p.detail;
            let valid = match d.kind {
                0 => false,
                1 => p.boundary.correction > 0.,
                2..=4 => p.adjacent.is_some(),
                _ => p.equivalent().is_some(),
            };
            require(
                list,
                valid && !p.name.trim().is_empty(),
                &format!(
                    "{tag} · {} · Bauteilart, Randbedingungen oder Erdreichwerte prüfen",
                    p.name
                ),
            );
        }
    }
    pub fn zone_losses(&self, outside: f64) -> Option<[f64; 5]> {
        self.demand(outside)?;
        let f = self.air_data.result.as_ref()?;
        let mut losses = [0.; 5];
        for p in &self.parts {
            let index = match p.detail.kind {
                3 => 1,
                4 => 2,
                5 | 6 => 3,
                _ => 0,
            };
            losses[index] += p.transfer(2, self.inside, outside);
        }
        losses[4] = self.design.air_at(
            f.fraction * self.air * self.area() * self.height,
            self.inside,
            outside,
            f.zone,
        );
        Some(losses)
    }
}
#[cfg(test)]
mod tests {
    use super::super::{report, zonen::Zone};
    use super::*;
    fn wall() -> Part {
        Part {
            detail: Detail {
                kind: 1,
                ..Default::default()
            },
            internal: false,
            boundary: Default::default(),
            name: "Wand".into(),
            area: 10.,
            u: 0.4,
            adjacent: None,
        }
    }
    #[test]
    fn climate_and_ground_reference() {
        let mut p = Proof {
            site: 312.,
            altitude: 112.,
            tau: 100.,
            ..Default::default()
        };
        assert_eq!(p.corrections(), (-2., 0.8));
        p.site = 311.;
        p.tau = 400.;
        assert_eq!(p.corrections(), (0., 4.));
        let mut part = wall();
        part.u = 0.58;
        part.boundary.bridge = 0.05;
        part.detail = Detail {
            kind: 5,
            ground_area: 49.6,
            perimeter: 20.,
            mean: 9.6,
            ..Default::default()
        };
        assert!((part.equivalent().unwrap() - 0.356694119).abs() < 1e-8);
        assert!(part.description().contains("0,3567"));
        let q = part.transfer(2, 20., -10.9);
        part.detail.water = true;
        assert!((part.transfer(2, 20., -10.9) / q - 1.15).abs() < 1e-7);
        part.detail.perimeter = 0.;
        assert!(part.equivalent().is_none());
        part.detail.kind = 6;
        assert!(part.equivalent().is_none());
        part.detail.depth = 2.;
        assert!(part.equivalent().is_some());
        part.detail.depth = 6.;
        assert!(part.equivalent().is_none());
    }
    #[test]
    fn complete_unit_and_report() {
        let mut plan = Plan::new();
        let b = &mut plan.buildings[0];
        b.town = "Ort".into();
        b.street = "Str".into();
        b.postal = "01067".into();
        b.proof = Proof {
            author: "<Name>".into(),
            date: "2026".into(),
            agreement: "V".into(),
            climate: true,
            reference: -12.,
            mean: 10.,
            climate_source: "K".into(),
            geometry: "G".into(),
            ventilation: "L".into(),
            reheating: "A".into(),
            ..Default::default()
        };
        b.zones.insert(
            1,
            Zone {
                permeability: 2.,
                coefficient: 0.05,
                ..Default::default()
            },
        );
        let mut r = Space::new("001".into());
        r.width = 4.;
        r.length = 5.;
        r.design.method = 2;
        r.design.checked = true;
        r.unit = "Wohnung".into();
        r.air_data.zone = 1;
        r.air_data.surface = 50.;
        r.parts.push(wall());
        let mut other = wall();
        other.detail.kind = 4;
        other.adjacent = Some(15.);
        r.parts.push(other);
        b.rooms.push(r);
        plan.distribute();
        plan.validate().unwrap();
        let b = &plan.buildings[0];
        assert!(b.issues().is_empty());
        assert_eq!(b.building_load(), Some(432.));
        assert_eq!(b.demand(), Some(452.));
        let html = report::render(&plan);
        assert!(
            html.contains("N1 / N2") && html.contains("Z2 / Z3") && html.contains("&lt;Name&gt;")
        );
        let b = &mut plan.buildings[0];
        b.rooms[0].parts[1].detail.kind = 3;
        assert_eq!(b.rooms[0].zone_losses(-12.).unwrap()[1], 20.);
        b.rooms[0].parts[1].adjacent = None;
        assert!(!b.issues().is_empty());
        b.rooms[0].parts[1].detail.kind = 5;
        assert_eq!(b.demand(), None);
        let mut r = b.rooms[0].clone();
        r.unit = "Andere".into();
        b.rooms.push(r);
        assert!(b.issues().iter().any(|s| s.contains("mehreren")));
    }
}
