use super::{
    betrieb::{Check, WATER},
    masche::{Edge, Graph, boost, linear},
    model::Space,
};
const STEPS: usize = 60;
const INV: f64 = STEPS as f64;
#[derive(Clone, Default)]
pub struct Cell {
    pub water: f64,
    pub rad: f64,
    pub room: f64,
    pub open: f64,
    pub power: f64,
    pub input: f64,
    pub on: bool,
    pub ticks: usize,
    pub starts: usize,
    pub blocked: usize,
}
fn control(s: &mut Cell, e: &Edge, t: f64) {
    let goal = ((t - s.room) / e.band + 0.5).clamp(0., 1.);
    let move_by = 1. / e.travel.max(1.);
    s.open += (goal - s.open).clamp(-move_by, move_by);
}
fn burner(s: &mut Cell, e: &Edge, q: f64, ambient: f64) -> Check<()> {
    let (target, ceiling, factor) = e.output(ambient)?;
    let blocked = q < e.threshold || q <= 1e-8 || s.water >= 98.;
    let was = s.on;
    let age = s.ticks as f64;
    if blocked {
        s.on = false;
        s.blocked += 1;
    } else if s.on && age >= e.min_on && s.water >= target + e.dead * 0.5 {
        s.on = false;
    } else if !s.on && age >= e.min_off && s.water <= target - e.dead * 0.5 {
        s.on = true;
        s.starts += 1;
    }
    s.ticks = if was == s.on { s.ticks + 1 } else { 1 };
    if !s.on {
        s.power = 0.;
        s.input = if e.performance { e.standby } else { 0. };
        return Ok(());
    }
    let demand =
        (e.floor + (ceiling - e.floor) * (target - s.water) / e.dead).clamp(e.floor, ceiling);
    s.power = (s.power + (demand - s.power).clamp(-e.ramp, e.ramp)).clamp(e.floor, ceiling);
    s.input = if e.performance { s.power / factor } else { 0. };
    Ok(())
}
#[derive(Clone, Copy, Default)]
struct Map {
    gain: f64,
    fixed: f64,
}
impl Map {
    fn at(self, x: f64) -> f64 {
        self.gain * x + self.fixed
    }
    fn then(self, next: Self) -> Self {
        Self {
            gain: self.gain * next.gain,
            fixed: next.at(self.fixed),
        }
    }
}
struct Transfer {
    from: usize,
    to: usize,
    cap: f64,
    water: Map,
    rad: Map,
    room: Map,
    out: Map,
    k: f64,
    load: f64,
    part: f64,
}
impl Transfer {
    fn new(e: &Edge, s: &Cell, q: f64, env: f64) -> Self {
        let (a, b) = (e.pipe.from as usize, e.pipe.to as usize);
        let (from, to) = if q >= 0. { (a, b) } else { (b, a) };
        let cap = q.abs() * WATER;
        let storage = e.volume() * WATER * INV;
        let den = storage + cap + e.loss;
        let water = Map {
            gain: cap / den,
            fixed: (storage * s.water + s.power + e.loss * env) / den,
        };
        Self {
            from,
            to,
            cap,
            water,
            rad: Map::default(),
            room: Map::default(),
            out: water,
            k: 0.,
            load: 0.,
            part: 0.,
        }
    }
    fn attach(&mut self, e: &Edge, s: &Cell, r: &Space, outside: f64, ambient: f64) {
        let em = &r.emitters[0];
        self.part = e.fraction(s.open).0;
        let branch = self.part * self.cap;
        self.load = (r.demand(outside).unwrap_or_default() - boost(r)) / (r.inside - outside);
        // Wirksamer, vollständig durchmischter Heizkörper. Referenz am Rücklauf kalibriert.
        let diff = em.back - r.inside;
        self.k = em.watts / diff
            * ((s.rad - s.room).abs().max(0.01) / diff).powf(r.station.exponent - 1.);
        let cr = r.area() * r.station.mass * INV;
        let den = cr + self.load + self.k;
        self.room = Map {
            gain: self.k / den,
            fixed: (cr * s.room + self.load * ambient) / den,
        };
        let ch = e.radiator * WATER * INV;
        let div = ch + branch + self.k * (1. - self.room.gain);
        self.rad = Map {
            gain: branch / div,
            fixed: (ch * s.rad + self.k * self.room.fixed) / div,
        };
        self.out = self.water.then(Map {
            gain: 1. - self.part + self.part * self.rad.gain,
            fixed: self.part * self.rad.fixed,
        });
    }
}
fn mix(links: &[Transfer], n: usize) -> Check<Vec<f64>> {
    let mut a = vec![vec![0.; n]; n];
    let mut rhs = vec![0.; n];
    for t in links {
        a[t.to][t.to] += t.cap;
        a[t.to][t.from] -= t.cap * t.out.gain;
        rhs[t.to] += t.cap * t.out.fixed;
    }
    for (i, row) in a.iter_mut().enumerate() {
        if row[i] == 0. {
            row[i] = 1.;
        }
    }
    linear(a, rhs)
}
#[derive(Default, Clone)]
pub struct Reading {
    pub flow: f64,
    pub min: f64,
    pub max: f64,
    pub reverse: usize,
    pub water: f64,
    pub outlet: f64,
    pub power: f64,
    pub input: f64,
    pub heat: f64,
    pub position: f64,
    pub room: f64,
    pub pump: f64,
    pub branch: f64,
}
impl Reading {
    fn sample(&mut self, q: f64, s: &Cell, t: &Transfer, head: f64, first: bool) {
        self.flow += q / INV;
        self.min = if first { q } else { q.min(self.min) };
        self.max = if first { q } else { q.max(self.max) };
        self.reverse += usize::from(q < -1e-5);
        self.water += s.water / INV;
        self.outlet += ((1. - t.part) * s.water + t.part * s.rad) / INV;
        self.power += s.power / INV;
        self.input += s.input / INV;
        self.heat += t.k * (s.rad - s.room) / INV;
        self.position += s.open * 100. / INV;
        self.room = s.room;
        self.pump += q * head / 3600. / INV;
        self.branch += t.part * q.abs() / INV;
    }
}
pub struct Run {
    pub hours: Vec<Vec<Reading>>,
    pub traces: Vec<String>,
    pub sensor: Vec<f64>,
    pub totals: Vec<Reading>,
    pub cells: Vec<Cell>,
    pub error: f64,
    pub pressure: f64,
    pub mass: f64,
    pub losses: f64,
    pub store: f64,
}
struct Step {
    q: Vec<f64>,
    ambient: f64,
    h: f64,
    links: Vec<Transfer>,
    hour: Vec<Reading>,
}
fn mass_error(g: &Graph<'_>, q: &[f64]) -> f64 {
    let mut v = vec![0.; g.nodes];
    for (e, x) in g.edges.iter().zip(q) {
        v[e.pipe.from as usize] -= x;
        v[e.pipe.to as usize] += x;
    }
    v.iter().map(|x| x.abs()).fold(0., f64::max)
}
fn pump_head(e: &Edge, q: f64, h: f64) -> f64 {
    if e.pump {
        e.head_at(h) - e.head * q * q.abs() / e.end.powi(2)
    } else {
        0.
    }
}
fn trace(out: &mut String, index: usize, q: f64, s: &Cell, t: &Transfer, head: f64, e: &Edge) {
    use std::fmt::Write;
    let show = |yes: bool, x: f64| {
        if yes {
            format!("{x:.3}")
        } else {
            "–".to_owned()
        }
    };
    let line = format!(
        "{:02}:{:02}  {:9.3}  {:>9}  {:7.3}  {:>9}  {:>9}  {:>7}  {:>8}  {:>7}  {:>7}",
        index / 60,
        index % 60,
        q,
        show(e.pump, head),
        (1. - t.part) * s.water + t.part * s.rad,
        show(e.boiler, s.power),
        show(e.boiler && e.performance, s.input),
        show(e.station() || e.mix, s.open * 100.),
        show(e.station(), q.abs() * t.part),
        show(e.station(), s.rad),
        show(e.station(), s.room)
    );
    let _ = writeln!(out, "{}", line.replace('.', ","));
}
impl Run {
    fn start(g: &Graph<'_>) -> Self {
        let cells = g
            .rooms
            .iter()
            .map(|r| Cell {
                water: g.b.mesh.initial,
                rad: g.b.mesh.initial,
                room: r.map_or(0., |v| v.inside),
                open: 0.5,
                ticks: 10000000,
                ..Cell::default()
            })
            .collect();
        Self {
            hours: vec![],
            traces: vec![String::new(); g.edges.len()],
            sensor: vec![g.b.mesh.initial; g.nodes],
            totals: vec![Reading::default(); g.edges.len()],
            cells,
            error: 0.,
            pressure: 0.,
            mass: 0.,
            losses: 0.,
            store: 0.,
        }
    }
    fn prepare(&mut self, g: &Graph<'_>, st: &mut Step, night: bool) -> Check<()> {
        let setback = if night { g.b.plant.setback } else { 0. };
        for (i, s) in self.cells.iter_mut().enumerate() {
            if let Some(r) = g.rooms[i] {
                control(s, &g.edges[i], r.inside - setback);
            } else if g.edges[i].mix {
                let e = &g.edges[i];
                let d = (e.mix_set - self.sensor[e.sensor as usize]) / e.band;
                s.open = (s.open + d.clamp(-1., 1.) / e.travel).clamp(0., 1.);
            }
        }
        let open: Vec<_> = self.cells.iter().map(|s| s.open).collect();
        self.pressure = self.pressure.max(g.solve(&mut st.q, &open, st.h)?);
        self.mass = self.mass.max(mass_error(g, &st.q));
        if self.mass > 1e-5 {
            return Err("Knotensumme verletzt.");
        }
        st.links.clear();
        for (i, e) in g.edges.iter().enumerate() {
            let s = &mut self.cells[i];
            if e.boiler {
                burner(s, e, st.q[i], st.ambient)?;
            }
            let mut t = Transfer::new(e, s, st.q[i], g.b.mesh.surroundings);
            if let Some(r) = g.rooms[i] {
                t.attach(e, s, r, g.b.outside, st.ambient);
            }
            st.links.push(t);
        }
        Ok(())
    }
    fn advance(&mut self, g: &Graph<'_>, st: &mut Step, index: usize) -> Check<()> {
        let nodes = mix(&st.links, g.nodes)?;
        for t in &st.links {
            if t.cap > 1e-8 {
                self.sensor[t.to] = nodes[t.to];
            }
        }
        let mut residual = 0.;
        for (i, t) in st.links.iter().enumerate() {
            let e = &g.edges[i];
            let s = &mut self.cells[i];
            let water = t.water.at(nodes[t.from]);
            let mut stored = e.volume() * WATER * (water - s.water);
            s.water = water;
            if !(0. ..=100.).contains(&s.water) {
                return Err(
                    "Wassertemperatur außerhalb 0 bis 100 °C. Leistung, Speicher oder Frostgefahr prüfen.",
                );
            }
            if g.rooms[i].is_some() {
                let rad = t.rad.at(water);
                stored += e.radiator * WATER * (rad - s.rad);
                s.rad = rad;
                s.room = t.room.at(rad);
            }
            let loss = e.loss * (water - g.b.mesh.surroundings) / INV;
            self.losses += loss;
            self.store += stored;
            residual += s.power / INV - loss - stored - t.k * (s.rad - s.room) / INV;
            let q = st.q[i];
            let head = pump_head(e, q, st.h);
            trace(&mut self.traces[i], index, q, s, t, head, e);
            st.hour[i].sample(q, s, t, head, index.is_multiple_of(STEPS));
            self.totals[i].sample(q, s, t, head, index == 0);
        }
        self.error = self.error.max(residual.abs());
        if !residual.is_finite() || self.error > 0.001 {
            return Err("Wärmebilanz nicht geschlossen.");
        }
        Ok(())
    }
}
pub fn simulate(g: &Graph<'_>) -> Check<Run> {
    let mut out = Run::start(g);
    let mut st = Step {
        q: vec![0.; g.edges.len()],
        ambient: 0.,
        h: 0.,
        links: vec![],
        hour: vec![],
    };
    for h in 0..24 {
        let night = !(6..22).contains(&h);
        st.ambient = if night {
            g.b.plant.night
        } else {
            g.b.plant.day
        };
        st.hour = vec![Reading::default(); g.edges.len()];
        for minute in 0..STEPS {
            let index = h * STEPS + minute;
            st.h = index as f64 / INV;
            out.prepare(g, &mut st, night)?;
            out.advance(g, &mut st, index)?;
        }
        out.hours.push(std::mem::take(&mut st.hour));
    }
    Ok(out)
}
