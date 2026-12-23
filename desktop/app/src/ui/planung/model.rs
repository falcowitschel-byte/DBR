use super::super::widgets::number;
use super::technik::*;
use crate::model::{COMPONENT_NAMES_DE, Project, Room};
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "dbr.plan/5";
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub format: String,
    pub name: String,
    pub buildings: Vec<Building>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    #[serde(default)]
    pub mesh: super::masche::Grid,
    #[serde(default)]
    pub go: bool,
    #[serde(default)]
    pub plant: super::betrieb::Plant,
    #[serde(default)]
    pub audit: super::kontrolle::Audit,
    #[serde(default)]
    pub inlet: Option<f64>,
    #[serde(default)]
    pub pipes: Vec<super::netz::Pipe>,
    #[serde(default)]
    pub proof: super::nachweis::Proof,
    #[serde(default)]
    pub zones: std::collections::BTreeMap<u16, super::zonen::Zone>,
    #[serde(default)]
    pub common: f64,
    pub name: String,
    pub street: String,
    pub postal: String,
    pub town: String,
    pub outside: f64,
    pub rooms: Vec<Space>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    #[serde(default)]
    pub station: super::betrieb::Station,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub air_data: super::zonen::Air,
    #[serde(default)]
    pub design: Design,
    #[serde(default)]
    pub search: Search,
    pub level: String,
    pub no: String,
    pub name: String,
    pub width: f64,
    pub length: f64,
    pub height: f64,
    pub inside: f64,
    pub air: f64,
    pub manual: Option<f64>,
    pub parts: Vec<Part>,
    pub emitters: Vec<Emitter>,
    pub note: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(default)]
    pub detail: super::nachweis::Detail,
    #[serde(default)]
    pub internal: bool,
    #[serde(default)]
    pub boundary: Boundary,
    pub name: String,
    pub area: f64,
    pub u: f64,
    pub adjacent: Option<f64>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emitter {
    #[serde(default)]
    pub link: super::produkte::Connection,
    #[serde(default)]
    pub branch: Branch,
    #[serde(default)]
    pub design_inside: Option<f64>,
    pub flow: f64,
    pub back: f64,
    pub kind: String,
    pub name: String,
    pub quantity: u16,
    pub watts: f64,
    pub area: f64,
    pub length: f64,
}
impl Plan {
    pub fn new() -> Self {
        Self {
            format: VERSION.into(),
            name: "Neues Projekt".into(),
            buildings: vec![Building::new(1)],
        }
    }
    pub fn import(p: &Project) -> Self {
        let mut b = Building::new(1);
        b.name = p.meta.building_name.clone();
        b.postal = p.meta.postal_code.clone();
        b.town = p.meta.location.clone();
        b.outside = p.meta.outdoor_temperature_c;
        b.rooms = p
            .rooms
            .iter()
            .enumerate()
            .map(|(i, r)| Space::import(p, i, r))
            .collect();
        Self {
            format: VERSION.into(),
            name: p.name.clone(),
            buildings: vec![b],
        }
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.format == VERSION, "Unbekannte DBR-Dateiversion.");
        anyhow::ensure!(
            !self.buildings.is_empty(),
            "Das Projekt enthält kein Gebäude."
        );
        for b in &self.buildings {
            for z in b.zones.values() {
                z.validate()?;
            }
            b.proof.validate()?;
            b.plant.validate(b)?;
            b.mesh.validate()?;
            b.audit.validate()?;
            valid(b.inlet.unwrap_or_default(), 0., 20.)?;
            for pipe in &b.pipes {
                pipe.validate()?;
            }
            valid(b.common, 0., 1e5)?;
            valid(b.outside, -100., 60.)?;
            for r in &b.rooms {
                r.validate()?;
            }
        }
        Ok(())
    }
}
pub(super) fn valid(x: f64, min: f64, max: f64) -> anyhow::Result<()> {
    anyhow::ensure!(
        (min..=max).contains(&x),
        "Eingabewert außerhalb des Bereichs {min} bis {max}."
    );
    Ok(())
}
impl Building {
    pub fn new(i: usize) -> Self {
        Self {
            mesh: Default::default(),
            go: true,
            plant: Default::default(),
            audit: Default::default(),
            inlet: None,
            pipes: vec![],
            proof: Default::default(),
            zones: Default::default(),
            common: 0.,
            name: format!("Gebäude {i}"),
            street: String::new(),
            postal: String::new(),
            town: String::new(),
            outside: -10.,
            rooms: vec![],
        }
    }
    pub fn free_no(&self) -> String {
        let used: std::collections::HashSet<_> = self.rooms.iter().map(|r| r.no.as_str()).collect();
        (1..=used.len() + 1)
            .map(|i| format!("{i:03}"))
            .find(|s| !used.contains(s.as_str()))
            .unwrap_or_default()
    }
    pub fn demand(&self) -> Option<f64> {
        if self.rooms.is_empty() {
            return None;
        }
        self.rooms.iter().map(|r| r.demand(self.outside)).sum()
    }
}
impl Space {
    pub fn new(no: String) -> Self {
        Self {
            station: Default::default(),
            unit: String::new(),
            air_data: Default::default(),
            design: Design::default(),
            search: Search::default(),
            level: "EG".into(),
            no,
            name: "Neuer Raum".into(),
            width: 0.,
            length: 0.,
            height: 2.5,
            inside: 20.,
            air: 0.5,
            manual: None,
            parts: vec![],
            emitters: vec![],
            note: String::new(),
        }
    }
    fn import(p: &Project, i: usize, r: &Room) -> Self {
        let mut room = Self::new(r.room_no.clone());
        room.level = p
            .levels
            .iter()
            .find(|l| l.number == r.level_no)
            .map_or_else(|| r.level_no.clone(), |l| l.name.clone());
        room.name = r.name.clone();
        room.inside = r.indoor_temperature_c;
        room.air = r.air_change_rate_per_h;
        room.width = r.width_m;
        room.length = r.length_m;
        room.height = r.height_m;
        room.manual = Some(r.heating_load_w);
        room.note="DanBasic-Import. Gespeicherte Raumlast als Vorgabe. Nettoflächen, U-Werte, Nachbartemperaturen und Leistungen vor Verwendung prüfen. Keine Ventil- oder Katalogübernahme.".into();
        for (idx, name) in COMPONENT_NAMES_DE.iter().enumerate() {
            if r.component_present[idx] {
                room.parts.push(Part {
                    detail: Default::default(),
                    internal: false,
                    name: name.to_string(),
                    area: net_area(r, idx),
                    u: r.u_values[idx],
                    boundary: Default::default(),
                    adjacent: None,
                });
            }
        }
        for h in p.radiators_for_room(i) {
            room.emitters.push(Emitter {
                flow: r.supply_temperature_c,
                back: r.return_temperature_c,
                name: format!(
                    "Typ {} · {:.0} × {:.0} × {:.0} mm",
                    h.construction_type_code, h.thickness_mm, h.height_mm, h.length_mm
                ),
                watts: h.output_w,
                ..Emitter::new("Heizkörper")
            });
        }
        for c in p.floor_circuits_for_room(i) {
            room.emitters.push(Emitter {
                flow: 0.,
                back: 0.,
                name: c.descriptor.clone(),
                area: c.area_m2,
                length: c.length_m,
                ..Emitter::new("Fußboden")
            });
        }
        room
    }
    fn validate(&self) -> anyhow::Result<()> {
        self.search.validate()?;
        self.design.validate()?;
        valid(self.air_data.surface, 0., 1e7)?;
        valid(self.air_data.vent, 0., 1e6)?;
        for v in [self.width, self.length, self.height, self.air] {
            valid(v, 0., 10000.)?;
        }
        valid(self.inside, -100., 100.)?;
        valid(self.manual.unwrap_or_default(), 0., 1e9)?;
        for p in &self.parts {
            p.boundary.validate()?;
            p.detail.validate()?;
            valid(p.area, 0., 1e7)?;
            valid(p.u, 0., 100.)?;
            valid(p.adjacent.unwrap_or_default(), -100., 100.)?;
        }
        for h in &self.emitters {
            h.branch.validate()?;
            valid(h.link.valve.into(), 0., 5.)?;
            valid(h.design_inside.unwrap_or_default(), -100., 100.)?;
            valid(h.flow, 0., 150.)?;
            valid(h.back, 0., 150.)?;
            valid(h.watts, 0., 1e9)?;
            valid(h.area, 0., 1e7)?;
            valid(h.length, 0., 1e6)?;
            valid(h.quantity.into(), 1., 1000.)?;
        }
        Ok(())
    }
    pub fn area(&self) -> f64 {
        self.width * self.length
    }
    pub fn transmission(&self, outside: f64) -> f64 {
        self.parts
            .iter()
            .map(|p| p.transfer(self.design.method, self.inside, outside))
            .sum()
    }
    pub fn ventilation(&self, outside: f64) -> f64 {
        let min = self.air * self.area() * self.height;
        if self.design.method == 2 {
            let env = self
                .air_data
                .result
                .as_ref()
                .map_or(self.design.envelope, |f| f.room);
            return self.design.air_at(min, self.inside, outside, env);
        }
        0.34 * min * (self.inside - outside).max(0.)
    }
    pub fn demand(&self, outside: f64) -> Option<f64> {
        if let Some(q) = self.manual {
            return (q > 0.).then_some(q);
        }
        if self.area() <= 0.
            || self.height <= 0.
            || self.parts.is_empty()
            || self.parts.iter().any(|p| p.area <= 0. || p.u <= 0.)
        {
            return None;
        }
        if self.design.method == 2
            && self
                .parts
                .iter()
                .any(|p| p.detail.ground() && p.equivalent().is_none())
        {
            return None;
        }
        if self.design.method == 2 && self.air_data.zone != 0 && self.air_data.result.is_none() {
            return None;
        }
        if self.design.method > 0 && (!self.design.checked || self.inside <= outside) {
            return None;
        }
        let boost = if self.design.method == 0 {
            0.
        } else {
            self.design.boost
        };
        Some((self.transmission(outside) + self.ventilation(outside) + boost).max(0.))
    }
    pub fn power(&self) -> Option<f64> {
        if self.emitters.is_empty()
            || self
                .emitters
                .iter()
                .any(|e| e.watts <= 0. || !e.usable(self.inside))
        {
            return None;
        }
        Some(self.emitters.iter().map(Emitter::power).sum())
    }
    pub fn balance(&self, outside: f64) -> String {
        match (self.demand(outside), self.power()) {
            (None, _) => "Heizlast offen".into(),
            (_, None) => "Leistung offen".into(),
            (Some(q), Some(p)) if p < q => format!("{} W fehlen", number((q - p).ceil(), 0)),
            (Some(q), Some(p)) => format!("{} W Reserve", number((p - q).floor(), 0)),
        }
    }
}
fn net_area(r: &Room, idx: usize) -> f64 {
    let mut a = r.component_areas_m2[idx];
    for (parent, opening, deduct) in [
        (3, 0, r.deduct_outer_window_from_wall),
        (3, 2, r.deduct_outer_door_from_wall),
        (6, 1, r.deduct_roof_window_from_roof),
    ] {
        if idx == parent && deduct && r.component_present[opening] {
            a -= r.component_areas_m2[opening];
        }
    }
    a.max(0.)
}
impl Part {
    pub fn loss(&self, inside: f64, outside: f64) -> f64 {
        self.u * self.area * (inside - self.adjacent.unwrap_or(outside)).max(0.)
    }
}
impl Emitter {
    pub fn new(kind: &str) -> Self {
        let (flow, back) = if kind == "Heizkörper" {
            (55., 45.)
        } else {
            (35., 30.)
        };
        Self {
            link: Default::default(),
            branch: Branch::default(),
            design_inside: None,
            flow,
            back,
            kind: kind.into(),
            name: String::new(),
            quantity: 1,
            watts: 0.,
            area: 0.,
            length: 0.,
        }
    }
    pub fn usable(&self, inside: f64) -> bool {
        self.flow > self.back
            && self.back > inside
            && self.design_inside.is_none_or(|t| t == inside)
    }
    pub fn power(&self) -> f64 {
        self.watts * f64::from(self.quantity)
    }
}
pub fn watts(q: Option<f64>) -> String {
    q.map_or_else(|| "offen".into(), |x| format!("{} W", number(x, 0)))
}
