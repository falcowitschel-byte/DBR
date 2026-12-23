use super::{model::*, netz::Pipe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
pub const WATER: f64 = 4179. * 0.992 / 3600.;
pub type Check<T> = Result<T, &'static str>;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plant {
    pub active: bool,
    pub source: f64,
    pub day: f64,
    pub night: f64,
    pub setback: f64,
    pub groups: Vec<Group>,
}
impl Default for Plant {
    fn default() -> Self {
        Self {
            active: false,
            source: 65.,
            day: 5.,
            night: 0.,
            setback: 2.,
            groups: vec![Group::default()],
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Group {
    pub ring: bool,
    pub mixed: bool,
    pub target: f64,
    pub flow: f64,
    pub mixer: f64,
    pub extra: f64,
}
impl Default for Group {
    fn default() -> Self {
        Self {
            ring: true,
            mixed: false,
            target: 45.,
            flow: 200.,
            mixer: 2.5,
            extra: 3.,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Station {
    pub group: u16,
    pub pos: u16,
    pub rake: bool,
    pub percent: f64,
    pub kv: f64,
    pub exponent: f64,
    pub mass: f64,
}
impl Default for Station {
    fn default() -> Self {
        Self {
            group: 1,
            pos: 1,
            rake: false,
            percent: 30.,
            kv: 2.5,
            exponent: 1.3,
            mass: 50.,
        }
    }
}
impl Plant {
    pub fn validate(&self, b: &Building) -> anyhow::Result<()> {
        valid(self.source, 5., 110.)?;
        valid(self.day, -60., 50.)?;
        valid(self.night, -60., 50.)?;
        valid(self.setback, 0., 10.)?;
        valid(self.groups.len() as f64, 1., 32.)?;
        for g in &self.groups {
            valid(g.target, 5., 110.)?;
            valid(g.flow, 1., 50000.)?;
            valid(g.mixer, 0.01, 1000.)?;
            valid(g.extra, 0., 1e4)?;
        }
        for r in &b.rooms {
            let s = &r.station;
            valid(s.percent, 0.1, 100.)?;
            valid(s.kv, 0.01, 1000.)?;
            valid(s.exponent, 1., 2.)?;
            valid(s.mass, 5., 1000.)?;
        }
        Ok(())
    }
}
pub struct Terminal<'a> {
    pub r: &'a Space,
    pub e: &'a Emitter,
    pub load: f64,
    pub conduct: f64,
    pub nominal: f64,
    pub max_flow: f64,
}
pub struct Loop<'a> {
    pub group: &'a Group,
    pub supply: f64,
    pub stations: Vec<Terminal<'a>>,
}
pub struct Point {
    pub tin: f64,
    pub back: f64,
    pub flow: f64,
    pub heat: f64,
    pub dp: f64,
    pub room: f64,
}
pub struct State {
    pub points: Vec<Point>,
    pub heat: f64,
    pub back: f64,
    pub flow: f64,
    pub fresh: f64,
    pub dp: f64,
    pub valve: f64,
}
fn lmtd(a: f64, b: f64) -> f64 {
    if b <= 0. {
        return 0.;
    }
    if (a - b).abs() < 1e-7 {
        return b;
    }
    (a - b) / (a / b).ln()
}
impl<'a> Terminal<'a> {
    fn new(b: &Building, r: &'a Space, g: &Group) -> Check<Self> {
        let [e] = r.emitters.as_slice() else {
            return Err("Je Raum genau eine Heizflächenposition anlegen.");
        };
        let s = &r.station;
        let load = r.demand(b.outside).ok_or("Raumheizlast fehlt.")?;
        let base = if r.manual.is_some() || r.design.method == 0 {
            load
        } else {
            load - r.design.boost
        };
        if base <= 0.
            || r.inside <= b.outside
            || r.area() <= 0.
            || e.power() <= 0.
            || !e.usable(r.inside)
            || e.branch.pipe + e.length <= 0.
        {
            return Err("Raumfläche, Grundlast, Leistung, Temperaturen und Rohrlänge prüfen.");
        }
        if g.ring && (e.quantity != 1 || e.kind != "Heizkörper" || s.percent >= 100. || s.pos == 0)
        {
            return Err(
                "Ring braucht je Raum einen Heizkörper, positive Position und freien Bypass.",
            );
        }
        if g.ring && s.rake && (s.percent > 35. || g.flow > 2500. * 0.6_f64.sqrt()) {
            return Err("RA-KE · höchstens 35 % und 60 kPa über der Armatur.");
        }
        let max_flow = if g.ring {
            g.flow * s.percent / 100.
        } else {
            e.power() / WATER / (e.flow - e.back)
        };
        Ok(Self {
            r,
            e,
            load,
            conduct: base / (r.inside - b.outside),
            nominal: lmtd(e.flow - r.inside, e.back - r.inside),
            max_flow,
        })
    }
    fn heat(&self, tin: f64, room: f64, q: f64) -> f64 {
        let h = tin - room;
        if h <= 0. || q <= 0. {
            return 0.;
        }
        let (mut lo, mut hi) = (0., h);
        for _ in 0..32 {
            let d = (lo + hi) * 0.5;
            let q_rad =
                self.e.power() * (lmtd(h, h - d) / self.nominal).powf(self.r.station.exponent);
            if q * WATER * d > q_rad {
                hi = d;
            } else {
                lo = d;
            }
        }
        q * WATER * (lo + hi) * 0.5
    }
    fn pressure(&self, g: &Group, q: f64) -> f64 {
        let s = &self.r.station;
        let b = &self.e.branch;
        let p = Pipe {
            meters: b.pipe + self.e.length,
            bore: b.bore,
            zeta: b.zeta,
            rough: b.rough,
            kv: if g.ring {
                if s.rake { 2.5 } else { s.kv }
            } else {
                0.
            },
            ..Default::default()
        };
        if g.ring {
            return p.pressure(g.flow) + b.fixed;
        }
        if q == 0. {
            return 0.;
        }
        p.pressure(q / f64::from(self.e.quantity))
            + (b.fixed + b.valve) * (q / self.max_flow).powi(2)
    }
    fn point(&self, g: &Group, tin: f64, room: f64, opening: f64) -> Point {
        let flow = self.max_flow * opening;
        let heat = self.heat(tin, room, flow);
        let back = if flow > 0. {
            tin - heat / WATER / flow
        } else {
            tin
        };
        Point {
            tin,
            back,
            heat,
            flow,
            dp: self.pressure(g, flow),
            room,
        }
    }
}
pub fn build(b: &Building) -> Check<Vec<Loop<'_>>> {
    if b.plant.validate(b).is_err() || b.rooms.is_empty() || b.rooms.len() > 256 {
        return Err("Eingaben prüfen. 1 bis 256 Räume möglich.");
    }
    let mut list = vec![];
    for g in &b.plant.groups {
        if g.mixed && g.target >= b.plant.source {
            return Err("Mischtemperatur muss unter dem Primärvorlauf liegen.");
        }
        list.push(Loop {
            group: g,
            supply: if g.mixed { g.target } else { b.plant.source },
            stations: vec![],
        });
    }
    for r in &b.rooms {
        let idx = usize::from(r.station.group).wrapping_sub(1);
        let l = list.get_mut(idx).ok_or("Kreisnummer prüfen.")?;
        if l.supply <= r.inside {
            return Err("Kreisvorlauf zu niedrig.");
        }
        l.stations.push(Terminal::new(b, r, l.group)?);
    }
    for l in &mut list {
        l.order()?;
    }
    Ok(list)
}
impl Loop<'_> {
    fn order(&mut self) -> Check<()> {
        if self.stations.is_empty() {
            return Err("Jedem Kreis Räume zuordnen.");
        }
        if self.group.ring {
            self.stations.sort_by_key(|t| t.r.station.pos);
            let mut ids = BTreeSet::new();
            if !self.stations.iter().all(|t| ids.insert(t.r.station.pos)) {
                return Err("Doppelte Position im Einrohrring.");
            }
        }
        Ok(())
    }

    pub fn state(&self, source: f64, rooms: &[f64], open: &[f64]) -> State {
        let g = self.group;
        let mut st = State {
            points: vec![],
            heat: 0.,
            flow: if g.ring { g.flow } else { 0. },
            back: self.supply,
            fresh: 0.,
            dp: 0.,
            valve: 0.,
        };
        for ((t, &room), &v) in self.stations.iter().zip(rooms).zip(open) {
            let p = t.point(g, if g.ring { st.back } else { self.supply }, room, v);
            st.heat += p.heat;
            if g.ring {
                st.dp += p.dp;
                st.back -= p.heat / WATER / g.flow;
            } else {
                st.dp = st.dp.max(p.dp);
                st.flow += p.flow;
            }
            st.points.push(p);
        }
        if st.flow > 0. {
            st.back = self.supply - st.heat / WATER / st.flow;
            st.fresh = if g.mixed {
                st.heat / WATER / (source - st.back)
            } else {
                st.flow
            };
            st.dp += g.extra * (st.flow / self.full_flow()).powi(2);
            if g.mixed {
                st.valve = 100. * (st.fresh / 1000. / g.mixer).powi(2);
            }
        }
        st
    }
    fn full_flow(&self) -> f64 {
        if self.group.ring {
            self.group.flow
        } else {
            self.stations.iter().map(|t| t.max_flow).sum()
        }
    }
    pub fn full(&self, p: &Plant) -> State {
        self.state(
            p.source,
            &self.stations.iter().map(|t| t.r.inside).collect::<Vec<_>>(),
            &vec![1.; self.stations.len()],
        )
    }
    fn regulate(&self, temp: &[f64], opening: &mut [f64], ambient: f64, setback: f64) {
        for ((t, &room), v) in self.stations.iter().zip(temp).zip(opening) {
            let set = t.r.inside - setback;
            let goal =
                (t.conduct * (set - ambient) / t.e.power() + (set - room) * 2.).clamp(0., 1.);
            *v += (goal - *v) * 0.5;
        }
    }
    pub fn day(&self, p: &Plant) -> Vec<Hour> {
        let mut temp: Vec<_> = self.stations.iter().map(|t| t.r.inside).collect();
        let mut opening = vec![0.; temp.len()];
        let mut out = vec![];
        for h in 0..24 {
            let night = !(6..22).contains(&h);
            let setback = if night { p.setback } else { 0. };
            let ambient = if night { p.night } else { p.day };
            let mut row = Hour {
                ambient,
                ..Default::default()
            };
            for _ in 0..12 {
                self.regulate(&temp, &mut opening, ambient, setback);
                let st = self.state(p.source, &temp, &opening);
                row.add(&st);
                for ((room, t), v) in temp.iter_mut().zip(&self.stations).zip(st.points) {
                    let k = t.conduct;
                    let gain = (v.heat - k * (*room - ambient)) / k;
                    *room += gain * (-(-k / (12. * t.r.area() * t.r.station.mass)).exp_m1());
                }
            }
            row.low = temp.iter().copied().fold(f64::INFINITY, f64::min);
            row.high = temp.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            out.push(row);
        }
        out
    }
}
#[derive(Default)]
pub struct Hour {
    pub ambient: f64,
    pub heat: f64,
    pub flow: f64,
    pub fresh: f64,
    pub drop: f64,
    pub low: f64,
    pub high: f64,
    pub delta: f64,
    pub primary_return: f64,
}
impl Hour {
    fn add(&mut self, s: &State) {
        self.heat += s.heat / 12.;
        self.flow += s.flow / 12.;
        self.fresh += s.fresh / 12.;
        self.drop = self.drop.max(s.dp);
        self.delta += s.flow * s.back / 12.;
        self.primary_return += s.fresh * s.back / 12.;
    }
}
#[cfg(test)]
mod tests {
    use super::super::{egui, kontrolle, kreise, produkte, report, theme};
    use super::*;
    fn sample() -> Building {
        let mut b = Building::new(1);
        b.plant.active = true;
        for i in [2, 1] {
            let mut r = Space::new(i.to_string());
            r.station.pos = i;
            r.station.rake = i == 1;
            r.manual = Some(500.);
            r.width = 4.;
            r.length = 5.;
            r.inside = 20.;
            let mut e = Emitter::new("Heizkörper");
            e.flow = 55.;
            e.back = 45.;
            e.watts = 600.;
            e.branch.pipe = 10.;
            r.emitters.push(e);
            b.rooms.push(r);
        }
        b
    }
    #[test]
    fn ring_balance_and_mixing() {
        let mut b = sample();
        b.plant.groups[0].mixed = true;
        let ls = build(&b).unwrap();
        let l = &ls[0];
        let s = l.full(&b.plant);
        assert_eq!(l.stations[0].r.no, "1");
        assert!((s.points[1].tin - (0.3 * s.points[0].back + 0.7 * 45.)).abs() < 1e-8);
        assert!(s.points[0].heat > s.points[1].heat);
        assert!((s.fresh * WATER * (65. - s.back) - s.heat).abs() < 1e-8);
        assert!((s.fresh * 65. + (s.flow - s.fresh) * s.back - s.flow * 45.).abs() < 1e-8);
        assert!(s.dp > 3. && s.valve > 0.);
        let shut = l.state(65., &[20.; 2], &[0.; 2]);
        assert_eq!((shut.flow, shut.fresh, shut.heat), (200., 0., 0.));
        let h = l.day(&b.plant);
        assert_eq!(h.len(), 24);
        assert!(h[0].heat < h[6].heat && h[0].low < 20.);
        for v in h {
            assert!((v.heat - WATER * (v.fresh * 65. - v.primary_return)).abs() < 1e-7);
            assert!((v.heat - WATER * (v.flow * 45. - v.delta)).abs() < 1e-7);
        }
    }
    #[test]
    fn parallel_and_go() {
        let mut b = sample();
        b.plant.source = 55.;
        b.plant.groups[0].ring = false;
        let ls = build(&b).unwrap();
        let l = &ls[0];
        let s = l.full(&b.plant);
        assert!((s.heat - 1200.).abs() < 1e-5);
        assert!((s.back - 45.).abs() < 1e-6);
        let zero = l.state(55., &[20.; 2], &[0.; 2]);
        assert_eq!(zero.dp, 0.);
        assert_eq!(s.flow, s.fresh);
        assert_eq!(lmtd(20., 20.), 20.);
        assert_eq!(lmtd(20., 0.), 0.);
        assert_eq!(produkte::series(true, 100., 17.).unwrap().code, "93074249");
        assert!(produkte::series(true, 4001., 1.).is_none());
        assert_eq!(produkte::series(false, 100., 17.).unwrap().code, "99260497");
        assert!(kreise::report(&b).contains("Parallel"));
    }
    #[test]
    fn topology_guards() {
        let mut b = sample();
        b.rooms[0].width = 0.;
        assert!(build(&b).is_err());
        b.rooms[0].width = 4.;
        b.go = false;
        for temp in [70., 85., 100.] {
            b.plant.source = temp;
            assert!(kreise::report(&b).contains("Zulauf"));
        }
        let r = &mut b.rooms[0];
        r.manual = None;
        r.design.method = 1;
        r.design.checked = true;
        let wall = Part {
            name: "Trennwand".into(),
            area: 5.,
            u: 1.,
            adjacent: Some(20.),
            detail: super::super::nachweis::Detail {
                kind: 3,
                ..Default::default()
            },
            internal: false,
            boundary: Default::default(),
        };
        r.parts.push(wall.clone());
        r.design.transfer = 10.;
        r.air = 0.5;
        assert!(build(&b).is_ok());
        assert!(!b.audit.pending(&b).is_empty());
        b.rooms[1].parts.push(wall.clone());
        b.rooms[0].parts.push(wall.clone());
        let mut outside = wall;
        outside.detail.kind = 1;
        b.rooms[0].parts.push(outside);
        assert!(b.audit.issues(&b).len() >= 3);
        assert!(
            b.audit
                .pending(&b)
                .iter()
                .any(|m| m.contains("Gegenfläche"))
        );
    }
    #[test]
    fn invalid_topology() {
        let mut b = sample();
        b.rooms[0].station.pos = 1;
        assert!(build(&b).is_err());
        b.rooms[0].station.pos = 2;
        b.rooms[1].station.percent = 36.;
        assert!(build(&b).is_err());
        b.rooms[1].station.percent = 30.;
        b.rooms[0].station.group = 0;
        assert!(build(&b).is_err());
        b.rooms[0].station.group = 1;
        b.rooms[0].emitters[0].quantity = 2;
        assert!(build(&b).is_err());
        b.rooms[0].manual = Some(0.);
        assert!(build(&b).is_err());
        b.rooms[0].emitters.clear();
        assert!(kreise::report(&b).contains("genau eine"));
        b.plant.groups[0].mixed = true;
        b.plant.groups[0].target = 66.;
        assert!(build(&b).is_err());
        b.rooms.clear();
        assert!(build(&b).is_err());
    }
    #[test]
    fn capacity_and_checks() {
        let mut b = sample();
        b.audit.derive = true;
        assert!(!b.audit.issues(&b).is_empty());
        b.audit.gross = 200.;
        b.audit.capacity = 50.;
        b.audit.ht = 60.;
        b.audit.hv = 40.;
        b.proof.climate = true;
        b.proof.reference = -12.;
        b.climate();
        assert_eq!(b.proof.tau, 100.);
        assert!((b.outside + 11.2).abs() < 1e-8);
        assert!(kontrolle::report(&b).contains("100,00 h"));
        b.plant.source = 18.;
        assert!(build(&b).is_err());
        b.plant.source = 105.;
        assert!(kreise::report(&b).contains("Temperatur oder Zulaufdruck"));
        b.plant.source = 55.;
        b.inlet = Some(10.);
        assert!(kreise::report(&b).contains("Austritt"));
        b.plant.groups[0].extra = 200.;
        assert!(kreise::report(&b).contains("Außerhalb"));
    }
    #[test]
    fn proof_and_ui() {
        let mut b = sample();
        let a = &mut b.audit;
        a.area = 40.;
        a.volume = 100.;
        a.rooms = 2;
        a.hull = 100.;
        a.basis = "<Test>".into();
        a.bridges = "Beleg".into();
        a.boundary = "Plan".into();
        a.climate = "Ort".into();
        for r in &mut b.rooms {
            r.air_data.surface = 50.;
        }
        assert!(b.audit.pending(&b).is_empty());
        b.audit.area = 39.;
        assert_eq!(b.audit.pending(&b).len(), 1);
        b.plant.groups.push(Group {
            ring: false,
            mixed: true,
            ..Default::default()
        });
        assert!(build(&b).is_err());
        b.rooms[0].station.group = 2;
        let mut p = Plan::new();
        p.buildings[0] = b;
        p.validate().unwrap();
        p.buildings[0].inlet = Some(1.5);
        let html = report::render(&p);
        assert!(
            html.contains("&lt;Test&gt;")
                && html.contains("Tagesverlauf")
                && html.contains("Mischkreis")
        );
        let b = &mut p.buildings[0];
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                b.audit.derive = true;
                b.inlet = Some(1.);
                kreise::edit(ui, b);
                ui.push_id("water", |ui| super::super::views::water(ui, b, 0));
                kreise::station(ui, b, 0);
                kreise::station(ui, b, 1);
                b.rooms[1].station.rake = false;
                ui.push_id("own", |ui| kreise::station(ui, b, 1));
                kontrolle::edit(ui, b);
            });
        });
    }
}
