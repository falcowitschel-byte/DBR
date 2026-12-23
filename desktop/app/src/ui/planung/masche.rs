use super::{
    betrieb::Check,
    model::*,
    netz::{self, Pipe},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grid {
    pub active: bool,
    pub initial: f64,
    pub surroundings: f64,
    pub edges: Vec<Edge>,
}
impl Default for Grid {
    fn default() -> Self {
        Self {
            active: false,
            initial: 35.,
            surroundings: 18.,
            edges: vec![],
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edge {
    pub pipe: Pipe,
    pub room: String,
    pub valve: f64,
    pub bypass: f64,
    pub equal: bool,
    pub travel: f64,
    pub band: f64,
    pub radiator: f64,
    pub loss: f64,
    pub storage: f64,
    pub pump: bool,
    pub head: f64,
    pub end: f64,
    pub speed: f64,
    pub stop: f64,
    pub restart: f64,
    pub check: bool,
    pub boiler: bool,
    pub performance: bool,
    pub warm_limit: f64,
    pub warm_target: f64,
    pub cold_factor: f64,
    pub warm_factor: f64,
    pub standby: f64,
    pub mix: bool,
    pub sensor: u16,
    pub mix_set: f64,
    pub target: f64,
    pub ceiling: f64,
    pub floor: f64,
    pub ramp: f64,
    pub threshold: f64,
    pub dead: f64,
    pub min_on: f64,
    pub min_off: f64,
}
impl Default for Edge {
    fn default() -> Self {
        Self {
            pipe: Pipe::default(),
            room: String::new(),
            valve: 0.45,
            bypass: 1.,
            equal: false,
            travel: 3.,
            band: 1.5,
            radiator: 8.,
            loss: 0.,
            storage: 0.,
            pump: false,
            head: 24.,
            end: 1200.,
            speed: 100.,
            stop: 0.,
            restart: 0.,
            check: true,
            boiler: false,
            performance: false,
            warm_limit: 5000.,
            warm_target: 45.,
            cold_factor: 1.,
            warm_factor: 1.,
            standby: 0.,
            mix: false,
            sensor: 0,
            mix_set: 40.,
            target: 58.,
            ceiling: 5000.,
            floor: 1000.,
            ramp: 1000.,
            threshold: 30.,
            dead: 4.,
            min_on: 5.,
            min_off: 5.,
        }
    }
}
impl Edge {
    fn validate(&self) -> anyhow::Result<()> {
        self.pipe.validate()?;
        valid(self.warm_limit, 1., 1e7)?;
        valid(self.warm_target, 10., 95.)?;
        valid(self.mix_set, 5., 95.)?;
        valid(self.cold_factor, 0.01, 20.)?;
        valid(self.warm_factor, 0.01, 20.)?;
        valid(self.standby, 0., 1e6)?;
        for v in [
            self.valve,
            self.bypass,
            self.band,
            self.travel,
            self.radiator,
            self.head,
            self.end,
            self.ceiling,
            self.ramp,
            self.dead,
        ] {
            valid(v, 0.001, 1e7)?;
        }
        for v in [
            self.loss,
            self.storage,
            self.floor,
            self.threshold,
            self.min_on,
            self.min_off,
        ] {
            valid(v, 0., 1e7)?;
        }
        valid(self.speed, 0., 100.)?;
        valid(self.target, 10., 95.)?;
        valid(self.stop, 0., 24.)?;
        valid(self.restart, 0., 24.)
    }
    pub fn output(&self, t: f64) -> Check<(f64, f64, f64)> {
        if !self.performance {
            return Ok((self.target, self.ceiling, 1.));
        }
        if !(-7. ..=7.).contains(&t) || self.warm_limit < self.floor {
            return Err("Erzeugerkennwerte nur für −7 bis +7 °C und gültige Leistungsgrenzen.");
        }
        let lerp = |a: f64, b: f64| a + (b - a) * (t + 7.) / 14.;
        Ok((
            lerp(self.target, self.warm_target),
            lerp(self.ceiling, self.warm_limit),
            lerp(self.cold_factor, self.warm_factor),
        ))
    }
    pub fn station(&self) -> bool {
        !self.room.trim().is_empty()
    }
    pub fn head_at(&self, h: f64) -> f64 {
        if !self.pump || (h >= self.stop && h < self.restart) {
            return 0.;
        }
        self.head * (self.speed / 100.).powi(2)
    }
    pub fn fraction(&self, open: f64) -> (f64, f64) {
        if !self.station() && !self.mix {
            return (0., 0.);
        }
        let k = self.valve
            * if self.equal {
                (50_f64.powf(open) - 1.) / 49.
            } else {
                open
            };
        if self.mix {
            return (0., 0.0001 / (k + self.bypass).powi(2));
        }
        let sum = self.bypass + k;
        (k / sum, 0.0001 / sum.powi(2))
    }
    pub fn volume(&self) -> f64 {
        self.storage + std::f64::consts::PI * self.pipe.bore.powi(2) * self.pipe.meters / 4000.
    }
    fn k(&self, open: f64) -> f64 {
        self.fraction(open).1
            + if self.pump {
                self.head / self.end.powi(2)
            } else {
                0.
            }
    }
    pub fn delta(&self, q: f64, open: f64, h: f64) -> f64 {
        self.pipe.pressure(q) + self.k(open) * q * q.abs() - self.head_at(h)
    }
}
impl Grid {
    pub fn validate(&self) -> anyhow::Result<()> {
        valid(self.initial, 2., 95.)?;
        valid(self.surroundings, -50., 80.)?;
        valid(self.edges.len() as f64, 0., 96.)?;
        for e in &self.edges {
            e.validate()?;
        }
        Ok(())
    }
}
pub struct Graph<'a> {
    pub b: &'a Building,
    pub edges: &'a [Edge],
    pub rooms: Vec<Option<&'a Space>>,
    pub loops: Vec<netz::Path>,
    pub nodes: usize,
}
fn room<'a>(b: &'a Building, e: &Edge) -> Check<Option<&'a Space>> {
    if !e.station() {
        return Ok(None);
    }
    let r = b
        .rooms
        .iter()
        .find(|r| r.no.trim() == e.room.trim())
        .ok_or("Raumnummer einer Station fehlt im Gebäude.")?;
    let [em] = r.emitters.as_slice() else {
        return Err("Je Station genau eine Heizkörperposition anlegen.");
    };
    if em.kind != "Heizkörper"
        || em.quantity != 1
        || em.watts <= 0.
        || !em.usable(r.inside)
        || r.area() <= 0.
        || r.inside <= b.outside
    {
        return Err("Heizkörper, Referenztemperaturen und Raumfläche prüfen.");
    }
    let base = r.demand(b.outside).ok_or("Raumheizlast fehlt.")? - boost(r);
    if base <= 0. {
        return Err("Grundlast ohne Aufheizzuschlag muss positiv sein.");
    }
    Ok(Some(r))
}
pub fn boost(r: &Space) -> f64 {
    if r.manual.is_some() || r.design.method == 0 {
        0.
    } else {
        r.design.boost
    }
}
fn route(e: &Edge) -> Check<Pipe> {
    if e.stop > e.restart || e.floor > e.ceiling || e.dead >= e.target || e.volume() < 0.01 {
        return Err("Zeitfenster, Speicherinhalt oder Erzeugergrenzen prüfen.");
    }
    if e.pipe.from.max(e.pipe.to) > 63 {
        return Err("Knotennummern von 0 bis 63 verwenden.");
    }
    Ok(Pipe {
        side: 0,
        ..e.pipe.clone()
    })
}
impl<'a> Graph<'a> {
    pub fn new(b: &'a Building) -> Check<Self> {
        let edges = &b.mesh.edges;
        b.mesh
            .validate()
            .map_err(|_| "Maschendaten außerhalb des Eingabebereichs.")?;
        if !edges.iter().any(|e| e.pump) || !edges.iter().any(|e| e.boiler) {
            return Err("Pumpe und Wärmeerzeuger anlegen.");
        }
        let pipes = edges.iter().map(route).collect::<Check<Vec<_>>>()?;
        let tree = netz::build(&pipes, 1)?;
        for e in edges {
            if e.mix
                && (e.station() || !pipes.iter().any(|p| p.to == e.sensor || p.from == e.sensor))
            {
                return Err("Einspritzventil ohne Heizkörper eintragen und Messknoten prüfen.");
            }
        }
        let rooms = edges
            .iter()
            .map(|e| room(b, e))
            .collect::<Check<Vec<_>>>()?;
        let ids: BTreeSet<_> = rooms.iter().flatten().map(|r| r.no.trim()).collect();
        if ids.len() != b.rooms.len()
            || rooms.iter().flatten().count() != ids.len()
            || ids.is_empty()
        {
            return Err("Jede eindeutige Raumnummer genau einer Station zuordnen.");
        }
        let used: BTreeSet<_> = tree.rings.iter().flatten().map(|x| x.0).collect();
        if used.len() != edges.len() {
            return Err("Jeder Abschnitt muss in einer geschlossenen Masche liegen.");
        }
        let nodes = 1 + pipes
            .iter()
            .map(|p| p.from.max(p.to) as usize)
            .max()
            .unwrap_or_default();
        Ok(Self {
            b,
            edges,
            rooms,
            loops: tree.rings,
            nodes,
        })
    }
}
// Pivotierte Elimination für Maschendrücke und implizite Knotenbilanzen.
pub fn linear(mut a: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Check<Vec<f64>> {
    let n = rhs.len();
    for k in 0..n {
        let pivot = (k..n)
            .max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))
            .unwrap();
        a.swap(k, pivot);
        rhs.swap(k, pivot);
        if a[k][k].abs() < 1e-13 {
            return Err("Bilanz singulär. Hydraulische Verbindungen prüfen.");
        }
        let (prefix, tail) = a.split_at_mut(k + 1);
        for (i, row) in tail.iter_mut().enumerate() {
            let v = row[k] / prefix[k][k];
            for (x, y) in row[k..].iter_mut().zip(&prefix[k][k..]) {
                *x -= v * y;
            }
            rhs[i + k + 1] -= v * rhs[k];
        }
    }
    for k in (0..n).rev() {
        rhs[k] = (rhs[k]
            - a[k][k + 1..]
                .iter()
                .zip(&rhs[k + 1..])
                .map(|(x, y)| x * y)
                .sum::<f64>())
            / a[k][k];
    }
    if !rhs.iter().all(|v| v.is_finite()) {
        return Err("Keine endliche Bilanz.");
    }
    Ok(rhs)
}
type Row = Vec<(usize, f64)>;
struct Solver<'a> {
    edges: &'a [Edge],
    basis: Vec<Row>,
    closed: Vec<usize>,
    n: usize,
}
impl Solver<'_> {
    fn residual(&self, q: &[f64], open: &[f64], h: f64, x: &[f64]) -> f64 {
        let (_, mut err) = self.system(q, open, h);
        for (k, &i) in self.closed.iter().enumerate() {
            for &(j, s) in &self.basis[i] {
                err[j] += s * x[self.n + k];
            }
        }
        err.iter().map(|v| v.abs()).fold(0., f64::max)
    }
    fn system(&self, q: &[f64], open: &[f64], time: f64) -> (Vec<Vec<f64>>, Vec<f64>) {
        let n = self.n + self.closed.len();
        let mut a = vec![vec![0.; n]; n];
        let mut rhs = vec![0.; n];
        for (i, e) in self.edges.iter().enumerate() {
            let f = |v| e.delta(v, open[i], time);
            let d = f(q[i]);
            let slope = (f(q[i] + 0.001) - f(q[i] - 0.001)) / 0.002;
            for &(j, s) in &self.basis[i] {
                rhs[j] -= s * d;
                for &(k, t) in &self.basis[i] {
                    a[j][k] += s * t * slope;
                }
            }
        }
        for (k, &i) in self.closed.iter().enumerate() {
            let ix = self.n + k;
            for &(j, s) in &self.basis[i] {
                a[ix][j] = -s;
                a[j][ix] = -s;
            }
            rhs[ix] = q[i];
        }
        (a, rhs)
    }
    fn step(&mut self, q: &mut [f64], x: &[f64]) -> bool {
        let dq: Vec<f64> = self
            .basis
            .iter()
            .map(|row| row.iter().map(|&(i, s)| s * x[i]).sum())
            .collect();
        let mut scale = 1_f64;
        let mut stop = None;
        for (i, e) in self.edges.iter().enumerate() {
            if e.pump && e.check && !self.closed.contains(&i) && q[i] + scale * dq[i] < -1e-8 {
                scale = (-q[i] / dq[i]).max(0.);
                stop = Some(i);
            }
        }

        let limit = dq.iter().map(|v| v.abs()).fold(0., f64::max);
        if let Some(i) = stop {
            self.closed.push(i);
        } else {
            scale = scale.min(2000. / limit.max(1.));
        }
        for (v, d) in q.iter_mut().zip(dq) {
            *v += scale * d;
        }
        if stop.is_some() || limit > 1e-6 {
            return false;
        }
        if let Some(k) = x[self.n..].iter().position(|v| *v < -1e-7) {
            self.closed.remove(k);
            return false;
        }
        true
    }
}
impl Graph<'_> {
    pub fn solve(&self, q: &mut [f64], open: &[f64], h: f64) -> Check<f64> {
        let mut basis = vec![vec![]; q.len()];
        for (j, path) in self.loops.iter().enumerate() {
            for &(i, s) in path {
                basis[i].push((j, s));
            }
        }
        let mut solver = Solver {
            edges: self.edges,
            basis,
            closed: vec![],
            n: self.loops.len(),
        };
        for _ in 0..80 {
            let (a, rhs) = solver.system(q, open, h);
            let x = linear(a, rhs)?;
            if solver.step(q, &x) {
                let max = solver.residual(q, open, h, &x);
                if max < 0.0001 {
                    return Ok(max);
                }
            }
        }
        Err("Gekoppelte Druckbilanz nicht konvergiert. Keine Simulation ausgegeben.")
    }
}
