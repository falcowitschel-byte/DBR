use super::{model::*, number};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub permeability: f64,
    pub coefficient: f64,
    pub single_face: bool,
    pub vent50: f64,
}
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Air {
    pub zone: u16,
    pub surface: f64,
    pub vent: f64,
    pub simultaneous: bool,
    #[serde(skip)]
    pub result: Option<Flows>,
}
#[derive(Clone, PartialEq)]
pub struct Flows {
    pub room: f64,
    pub zone: f64,
    pub fraction: f64,
}
#[derive(Default)]
struct Totals {
    area: f64,
    vent: f64,
    net: f64,
    count: usize,
}
impl Totals {
    fn include(&mut self, r: &Space) {
        self.area += r.air_data.surface;
        self.vent += r.air_data.vent;
        self.net += r.design.exhaust + r.design.combustion - r.design.supply;
        self.count += 1;
    }
    fn solve(&self, z: &Zone, a: &Air) -> Option<Flows> {
        let leakage = z.permeability * self.area;
        let total50 = leakage + z.vent50;
        let f = z.coefficient;
        if self.area <= 0. || total50 <= 0. || f <= 0. || (z.vent50 > 0.) != (self.vent > 0.) {
            return None;
        }
        let faces = if z.single_face { 12. } else { 8. };
        let adjustment = 1. / (1. + faces / f * (self.net / total50).powi(2));
        let extra = total50 * f * adjustment;
        let total = extra + self.net.max(0.);
        let through_vents = if self.vent > 0. {
            z.vent50 * a.vent / self.vent
        } else {
            0.
        };
        let zone = total * (leakage * a.surface / self.area + through_vents) / total50;
        let room = zone + extra / total * ((2. * zone).min(total) - zone);
        Some(Flows {
            room,
            zone,
            fraction: if self.count > 1 { 0.5 } else { 1. },
        })
    }
}
impl Building {
    pub fn distribute(&mut self) {
        self.climate();
        let mut groups = BTreeMap::<u16, Totals>::new();
        for r in &self.rooms {
            if r.air_data.zone != 0 {
                groups.entry(r.air_data.zone).or_default().include(r);
            }
        }
        for r in &mut self.rooms {
            let a = &mut r.air_data;
            a.result = groups
                .get(&a.zone)
                .and_then(|g| g.solve(self.zones.get(&a.zone)?, a));
        }
    }
    pub fn building_load(&self) -> Option<f64> {
        if self.rooms.is_empty() {
            return None;
        }
        let mut sum = 0.;
        for r in &self.rooms {
            if r.manual.is_some() || r.design.method != 2 {
                return None;
            }
            r.demand(self.outside)?;
            let flows = r.air_data.result.as_ref()?;
            let min = flows.fraction * r.air * r.area() * r.height;
            let vent = r.design.air_at(min, r.inside, self.outside, flows.zone);
            let walls: f64 = r
                .parts
                .iter()
                .filter(|p| !p.is_internal())
                .map(|p| p.transfer(2, r.inside, self.outside))
                .sum();
            sum += vent + walls;
            if r.air_data.simultaneous {
                sum += r.design.boost;
            }
        }
        Some(sum.max(0.))
    }
    pub fn zone_text(&self) -> String {
        format!(
            "Gebäudeheizlast {} · Nur detaillierte Räume mit berechneter Lüftungszone. Interne Bauteile bleiben in der Gebäudesumme außen vor.",
            watts(self.building_load())
        )
    }
}
impl Zone {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.permeability, 0., 1000.)?;
        valid(self.vent50, 0., 1e6)?;
        valid(self.coefficient, 0., 1.)
    }
    pub fn text(&self, key: u16) -> String {
        format!(
            "Zone {key} · q50 {} m³/(h·m²) · Volumenstromfaktor {} · ALD bei 50 Pa {} m³/h · Fassadenfaktor {}",
            number(self.permeability, 3),
            number(self.coefficient, 3),
            number(self.vent50, 2),
            if self.single_face { 12 } else { 8 }
        )
    }
}
impl Air {
    pub fn text(&self) -> String {
        let Some(f) = &self.result else {
            return "Zonendaten offen. Unter „Projekt und Gebäude“ ergänzen.".into();
        };
        format!(
            "Zone {} · Hüllfläche {} m² · ALD {} m³/h · Hüllstrom Raum {} m³/h · Anteil Zone {} m³/h · Aufheizung gleichzeitig {}",
            self.zone,
            number(self.surface, 2),
            number(self.vent, 2),
            number(f.room, 2),
            number(f.zone, 2),
            if self.simultaneous { "ja" } else { "nein" }
        )
    }
}
impl Plan {
    pub fn distribute(&mut self) {
        for b in &mut self.buildings {
            b.distribute();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::report;
    use super::*;
    #[test]
    fn room_and_building_diversity() {
        let mut p = Plan::new();
        assert!(p.buildings[0].building_load().is_none());
        let mut r = Space::new("1".into());
        r.air_data = Air {
            zone: 1,
            surface: 50.,
            ..Default::default()
        };
        r.design.method = 2;
        r.design.checked = true;
        r.design.boost = 100.;
        r.width = 5.;
        r.length = 4.;
        r.parts.push(Part {
            detail: Default::default(),
            name: "Wand".into(),
            area: 10.,
            u: 0.4,
            adjacent: None,
            boundary: Default::default(),
            internal: false,
        });
        let mut r2 = r.clone();
        r2.parts[0].internal = true;
        r2.air_data.simultaneous = true;
        let b = &mut p.buildings[0];
        b.rooms = vec![r, r2];
        b.distribute();
        assert!(b.building_load().is_none());
        assert!(b.rooms[0].air_data.text().contains("offen"));
        let z = Zone {
            permeability: 2.,
            coefficient: 0.05,
            single_face: false,
            vent50: 0.,
        };
        b.zones.insert(1, z);
        b.distribute();
        // Net flow 10 m³/h, 5 per zone share, 10 per exposed room. Minimum 25 and 12.5.
        assert_eq!(b.rooms[0].air_data.result.as_ref().unwrap().room, 10.);
        assert!((b.demand().unwrap() - 1010.).abs() < 1e-8);
        assert!((b.building_load().unwrap() - 505.).abs() < 1e-8);
        p.validate().unwrap();
        let s = report::render(&p);
        assert!(s.contains("gebäudeintern") && s.contains("505 W"));
        let b = &mut p.buildings[0];
        b.zones.get_mut(&1).unwrap().vent50 = 100.;
        b.distribute();
        assert!(b.building_load().is_none());
        b.rooms[0].air_data.vent = 25.;
        b.distribute();
        let f = b.rooms[0].air_data.result.as_ref().unwrap();
        assert!((f.zone - 10.).abs() < 1e-9 && (f.room - 15.).abs() < 1e-9);
        let z = Zone {
            permeability: 2.,
            coefficient: 0.05,
            single_face: true,
            vent50: 0.,
        };
        assert!(z.text(2).contains("12"));
        b.zones.insert(2, z);
        b.rooms[1].air_data.zone = 2;
        b.distribute();
        assert_eq!(b.rooms[1].air_data.result.as_ref().unwrap().fraction, 1.);
        assert!(b.building_load().is_some());
    }
}
#[cfg(test)]
mod references {
    use super::*;
    #[test]
    fn infiltration_residential_example() {
        let totals = Totals {
            area: 416.,
            vent: 0.,
            net: 0.,
            count: 6,
        };
        let z = Zone {
            permeability: 2.,
            coefficient: 0.05,
            ..Default::default()
        };
        let a = Air {
            surface: 28.5,
            ..Default::default()
        };
        let f = totals.solve(&z, &a).unwrap();
        assert!((f.zone - 2.85).abs() < 1e-10);
        assert!((f.room - 5.7).abs() < 1e-10);
    }
}
