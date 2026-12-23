use super::{
    model::*,
    number,
    produkte::{self, Connection},
    technik::{Circuit, Network, friction},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pipe {
    pub from: u16,
    pub to: u16,
    pub side: u8,
    pub meters: f64,
    pub bore: f64,
    pub rough: f64,
    pub zeta: f64,
    pub kv: f64,
}
pub const SIDES: [&str; 3] = ["VL und RL", "Nur VL", "Nur RL"];
impl Default for Pipe {
    fn default() -> Self {
        Self {
            from: 0,
            to: 1,
            side: 0,
            meters: 1.,
            bore: 20.,
            rough: 0.01,
            zeta: 0.,
            kv: 0.,
        }
    }
}
impl Pipe {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.side.into(), 0., 2.)?;
        valid(self.meters, 0., 1e5)?;
        valid(self.bore, 1., 1000.)?;
        valid(self.rough, 0., 1.)?;
        valid(self.zeta, 0., 1e5)?;
        valid(self.kv, 0., 1e5)
    }
    pub(super) fn pressure(&self, q: f64) -> f64 {
        if q == 0. {
            return 0.;
        }
        let d = self.bore / 1000.;
        let v = velocity(q, d);
        let re = v.abs() * d / 0.000000658;
        let extra = if self.kv > 0. {
            100. * (q / 1000. / self.kv).powi(2)
        } else {
            0.
        };
        q.signum()
            * (extra
                + (friction(re, self.rough / self.bore) * self.meters / d + self.zeta)
                    * 992.
                    * v
                    * v
                    / 2000.)
    }
    pub fn description(&self) -> String {
        format!(
            "{} · {} → {} · {} m · innen {} mm · Rauheit {} mm · ζ {} · kv {}",
            SIDES[self.side as usize],
            self.from,
            self.to,
            number(self.meters, 2),
            number(self.bore, 2),
            number(self.rough, 3),
            number(self.zeta, 2),
            number(self.kv, 3)
        )
    }
}
fn velocity(q: f64, d: f64) -> f64 {
    q / 3.6e6 / (std::f64::consts::PI * d * d / 4.)
}
pub(super) type Path = Vec<(usize, f64)>;
type Demand = BTreeMap<u16, f64>;
type Answer<T> = Result<T, &'static str>;

pub(super) struct Tree {
    paths: BTreeMap<u16, Path>,
    pub(super) rings: Vec<Path>,
}
pub(super) fn build(pipes: &[Pipe], side: u8) -> Answer<Tree> {
    let mut links = BTreeMap::<u16, Vec<(usize, u16, f64)>>::new();
    for (i, p) in pipes
        .iter()
        .enumerate()
        .filter(|(_, p)| p.side == 0 || p.side == side)
    {
        if p.from == p.to || p.meters <= 0. || p.rough >= p.bore {
            return Err(
                "Rohr prüfen. Unterschiedliche Knoten, positive Länge und passende Rauheit erforderlich.",
            );
        }
        links.entry(p.from).or_default().push((i, p.to, 1.));
        links.entry(p.to).or_default().push((i, p.from, -1.));
    }
    let mut paths = BTreeMap::from([(0, vec![])]);
    let mut used = BTreeSet::new();
    let mut todo = VecDeque::from([0]);
    while let Some(node) = todo.pop_front() {
        for &(id, next, sign) in links.get(&node).into_iter().flatten() {
            if paths.contains_key(&next) {
                continue;
            }
            let mut path = paths[&node].clone();
            path.push((id, sign));
            used.insert(id);
            paths.insert(next, path);
            todo.push_back(next);
        }
    }
    if links.keys().any(|key| !paths.contains_key(key)) {
        return Err("Rohrnetz unterbrochen. Verbindung zum Knoten 0 fehlt.");
    }
    let rings = loops(pipes, side, &paths, &used);
    if rings.len() > 64 {
        return Err("Mehr als 64 unabhängige Maschen je Netzseite.");
    }
    Ok(Tree { paths, rings })
}
fn loops(
    pipes: &[Pipe],
    side: u8,
    paths: &BTreeMap<u16, Path>,
    used: &BTreeSet<usize>,
) -> Vec<Path> {
    let mut out = vec![];
    for (i, p) in pipes.iter().enumerate() {
        if used.contains(&i) || (p.side != 0 && p.side != side) {
            continue;
        }
        let mut ring = BTreeMap::from([(i, 1.)]);
        for &(j, s) in &paths[&p.from] {
            *ring.entry(j).or_default() += s;
        }
        for &(j, s) in &paths[&p.to] {
            *ring.entry(j).or_default() -= s;
        }
        out.push(ring.into_iter().filter(|x| x.1 != 0.).collect());
    }
    out
}
fn residual(pipes: &[Pipe], q: &[f64], ring: &Path, change: f64) -> f64 {
    ring.iter()
        .map(|&(i, s)| s * pipes[i].pressure(q[i] + s * change))
        .sum()
}
// Zirkulationskorrekturen erhalten an jedem Knoten exakt die vorgegebenen Entnahmen.
fn correct(pipes: &[Pipe], q: &[f64], ring: &Path, limit: f64) -> f64 {
    let (mut low, mut high) = (-2. * limit, 2. * limit);
    for _ in 0..48 {
        let m = (low + high) / 2.;
        if residual(pipes, q, ring, m) > 0. {
            high = m;
        } else {
            low = m;
        }
    }
    (high + low) / 2.
}
fn balance(pipes: &[Pipe], q: &mut [f64], rings: &[Path], limit: f64) -> Answer<()> {
    for _ in 0..120 {
        if rings
            .iter()
            .all(|l| residual(pipes, q, l, 0.).abs() < 0.0001)
        {
            return Ok(());
        }
        for ring in rings {
            let change = correct(pipes, q, ring, limit);
            for &(i, s) in ring {
                q[i] += s * change;
            }
        }
    }
    Err("Druckbilanz der Maschen nicht konvergiert. Keine Produktauswahl.")
}
#[derive(Default)]
pub struct Side {
    pub flows: Vec<f64>,
    pub losses: Demand,
}
fn solve(pipes: &[Pipe], side: u8, loads: &Demand) -> Answer<Side> {
    let tree = build(pipes, side)?;
    let mut q = vec![0.; pipes.len()];
    for (node, take) in loads {
        let path = tree
            .paths
            .get(node)
            .ok_or("Anschlussknoten fehlt auf dieser Netzseite.")?;
        for &(i, s) in path {
            q[i] += s * take;
        }
    }
    balance(pipes, &mut q, &tree.rings, loads.values().sum())?;
    let losses = tree
        .paths
        .iter()
        .map(|(node, path)| (*node, residual(pipes, &q, path, 0.)))
        .collect();
    Ok(Side { flows: q, losses })
}
impl Network {
    pub fn line_loss(&self, link: &Connection) -> f64 {
        self.supply.losses[&link.supply] + self.back.losses[&link.back]
    }
    pub fn pipe_text(&self, i: usize, p: &Pipe) -> String {
        let mut line = p.description();
        for (side, label, q) in [
            (1, "VL", self.supply.flows[i]),
            (2, "RL", -self.back.flows[i]),
        ] {
            if p.side == 0 || p.side == side {
                line += &format!(
                    " · {label} {} l/h · {} m/s · {} kPa",
                    number(q, 2),
                    number(velocity(q.abs(), p.bore / 1000.), 3),
                    number(p.pressure(q).abs(), 3)
                );
            }
        }
        line
    }
    pub fn component(&self, e: &Emitter, c: &Circuit) -> String {
        let route = self.line_loss(&e.link);
        let available = self.operating() - self.common - route;
        let mut s = format!(
            "Knoten VL {} / RL {} · Netz {} kPa · {}",
            e.link.supply,
            e.link.back,
            number(route, 2),
            c.line(available)
        );
        if e.kind == "Heizkörper" {
            s += " · ";
            s += &e.link.result(c, available - c.pipe_kpa, e.flow);
        }
        s
    }
    pub fn operating(&self) -> f64 {
        self.pump
            .map_or(self.common + self.branch, |p| p.pressure())
    }
    pub fn selection(&self) -> String {
        let product = self.pump.map_or_else(
            || {
                "Keine passende Konstantdruckstufe. Ventilwerte beziehen sich auf den Mindestdruck."
                    .into()
            },
            |p| p.text(),
        );
        format!("{product} · {}", self.constraint)
    }
    fn select(&mut self, branches: &[(&Emitter, Circuit)], inlet: Option<f64>, go: bool) {
        let hottest = branches.iter().map(|(e, _)| e.flow).fold(0., f64::max);
        if hottest > if go { 95. } else { 110. } || branches.iter().any(|(e, _)| e.back < 2.) {
            self.constraint = "Temperatur außerhalb der Pumpengrenzen.".into();
            return;
        }
        let min = if go {
            0.5
        } else if hottest <= 75. {
            0.05
        } else if hottest <= 90. {
            0.28
        } else {
            1.08
        };
        let choice = produkte::series(go, self.flow, self.branch + self.common);
        let need = format!("Zulauf mindestens {} bar", number(min, 2));
        self.constraint = match inlet {
            None => format!("Vorauswahl · {need}. Zulaufdruck offen."),
            Some(x) if x < min => format!("{need}. Zulaufdruck zu niedrig."),
            Some(x)
                if x + choice.map_or(self.branch + self.common, |p| p.pressure()) / 100. > 10. =>
            {
                "Druck am Austritt über 10 bar.".into()
            }
            Some(x) => format!("{need} · angesetzt {} bar", number(x, 2)),
        };
        if inlet.is_none_or(|x| {
            x >= min && x + choice.map_or(self.branch + self.common, |p| p.pressure()) / 100. <= 10.
        }) {
            self.pump = choice;
        }
    }
}
impl Building {
    pub fn calculate(&self) -> Answer<Network> {
        if self.plant.active || self.mesh.active {
            return Err("Betriebsrechnung aktiv.");
        }
        if self.pipes.len() > 256 {
            return Err("Höchstens 256 Teilstrecken je Gebäude.");
        }
        let mut supply = Demand::new();
        let mut back = Demand::new();
        let mut circuits = vec![];
        for r in &self.rooms {
            let ratio = r
                .share(self.outside)
                .ok_or("Raumlast, Temperaturen oder Unterdeckung prüfen.")?;
            for e in &r.emitters {
                let c = e.circuit(ratio).ok_or("Anbindung oder Rohrlänge fehlt.")?;
                *supply.entry(e.link.supply).or_default() += c.liters * c.count;
                *back.entry(e.link.back).or_default() += c.liters * c.count;
                circuits.push((e, c));
            }
        }
        let flow = supply.values().sum();
        if flow <= 0. {
            return Err("Kein auslegbarer Kreis.");
        }
        let mut n = Network {
            flow,
            branch: 0.,
            common: self.common,
            supply: solve(&self.pipes, 1, &supply)?,
            back: solve(&self.pipes, 2, &back)?,
            constraint: String::new(),
            pump: None,
        };
        for (e, c) in &circuits {
            let min = if e.kind == "Heizkörper" {
                e.link.minimum(c)
            } else {
                c.valve
            };
            n.branch = n.branch.max(n.line_loss(&e.link) + c.pipe_kpa + min);
        }
        n.select(&circuits, self.inlet, self.go);
        Ok(n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pipe(from: u16, to: u16) -> Pipe {
        Pipe {
            from,
            to,
            meters: 20.,
            ..Pipe::default()
        }
    }
    #[test]
    fn split_and_rejoin() {
        let pipes = [pipe(0, 1), pipe(1, 2), pipe(0, 3), pipe(3, 2), pipe(2, 4)];
        let s = solve(&pipes, 1, &Demand::from([(4, 600.)])).unwrap();
        for q in &s.flows[..4] {
            assert!((q - 300.).abs() < 1e-5);
        }
        assert_eq!(s.flows[4], 600.);
        assert!(
            (s.losses[&4] - 2. * pipes[0].pressure(300.) - pipes[4].pressure(600.)).abs() < 0.0001
        );
        let mut parallel = [pipe(0, 1), pipe(1, 0)];
        parallel[0].kv = 1.;
        let s = solve(&parallel, 1, &Demand::from([(1, 600.)])).unwrap();
        assert!(s.flows[1] < -300. && (s.flows[0] - s.flows[1] - 600.).abs() < 1e-6);
        assert!(
            (parallel[0].pressure(s.flows[0]) + parallel[1].pressure(s.flows[1])).abs() < 0.0001
        );
        assert_eq!(parallel[0].pressure(0.), 0.);
    }
    #[test]
    fn disconnected_and_malformed() {
        assert!(build(&[pipe(2, 3)], 1).is_err());
        assert!(build(&[pipe(1, 1)], 1).is_err());
        assert!(build(&vec![pipe(0, 1); 66], 1).is_err());
        assert!(solve(&[pipe(0, 1)], 2, &Demand::from([(2, 1.)])).is_err());
        let mut b = Building::new(1);
        b.pipes = vec![pipe(0, 1); 257];
        assert!(b.calculate().is_err());
    }
    #[test]
    fn unequal_returns_and_valve() {
        let mut b = Building::new(1);
        b.pipes = vec![
            Pipe {
                side: 1,
                ..pipe(0, 1)
            },
            Pipe {
                side: 2,
                ..pipe(0, 2)
            },
        ];
        let mut r = Space::new("1".into());
        r.manual = Some(500.);
        let mut e = Emitter::new("Heizkörper");
        e.watts = 600.;
        e.branch.pipe = 10.;
        e.link = Connection {
            supply: 1,
            back: 2,
            valve: 4,
            two_k: false,
        };
        r.emitters.push(e);
        b.rooms.push(r);
        b.inlet = Some(0.01);
        assert!(b.calculate().unwrap().selection().contains("zu niedrig"));
        b.inlet = Some(10.);
        assert!(b.calculate().unwrap().selection().contains("Austritt"));
        b.inlet = Some(1.5);
        let n = b.calculate().unwrap();
        assert!((n.supply.flows[0] - n.back.flows[1]).abs() < 1e-9);
        assert!(n.pipe_text(0, &b.pipes[0]).contains("VL"));
        assert!(n.selection().contains("25-40"));
        let e = &b.rooms[0].emitters[0];
        assert!(
            n.component(e, &e.circuit(5. / 6.).unwrap())
                .contains("Eclipse")
        );
    }
}
#[cfg(test)]
mod convergence {
    use super::*;
    #[test]
    fn extreme_parallel_resistances_require_verified_balance() {
        let pipes = [
            Pipe {
                bore: 3.,
                meters: 100.,
                ..Pipe::default()
            },
            Pipe {
                bore: 20.,
                meters: 10.,
                ..Pipe::default()
            },
            Pipe {
                bore: 20.,
                meters: 10.,
                ..Pipe::default()
            },
        ];
        let result = solve(&pipes, 1, &Demand::from([(1, 600.)]));
        match result {
            Err(msg) => assert!(msg.contains("nicht konvergiert")),
            Ok(s) => {
                assert!((s.flows[1] - s.flows[2]).abs() < 0.1);
                assert!((s.flows.iter().sum::<f64>() - 600.).abs() < 1e-6);
            }
        }
    }
}
