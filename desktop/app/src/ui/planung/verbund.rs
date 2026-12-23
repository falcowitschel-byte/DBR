use super::{
    ausgabe::{table, title},
    dynamik::{Run, simulate},
    masche::{Edge, Graph, Grid},
    views::{field, numeric},
    *,
};
use crate::report::html_escape as esc;
fn value(ui: &mut Ui, name: &str, v: &mut f64, lo: f64, hi: f64, unit: &str) {
    numeric(ui, name, v, lo, hi, 2, unit);
}
fn pipe(ui: &mut Ui, e: &mut Edge) {
    let p = &mut e.pipe;
    ui.horizontal_wrapped(|ui| {
        ui.label("Von");
        ui.add(egui::DragValue::new(&mut p.from).range(0..=63));
        ui.label("Nach");
        ui.add(egui::DragValue::new(&mut p.to).range(0..=63));
        value(ui, "Länge", &mut p.meters, 0.01, 1e5, " m");
        value(ui, "Innen-Ø", &mut p.bore, 1., 1000., " mm");
        value(ui, "Rauheit", &mut p.rough, 0., 1., " mm");
        value(ui, "Σζ", &mut p.zeta, 0., 1e5, "");
        value(ui, "Zusatz-kv", &mut p.kv, 0., 1e5, " m³/h");
        value(ui, "Zusatzspeicher", &mut e.storage, 0., 1e7, " l");
        value(ui, "Verlust", &mut e.loss, 0., 1e7, " W/K");
    });
}
fn pump(ui: &mut Ui, e: &mut Edge) {
    if !e.pump {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        value(ui, "Druck bei Nullstrom", &mut e.head, 0.01, 1e4, " kPa");
        value(ui, "Strom bei Nulldruck", &mut e.end, 1., 1e7, " l/h");
        value(ui, "Drehzahl", &mut e.speed, 0., 100., " %");
        ui.checkbox(&mut e.check, "Rückschlagventil");
        value(ui, "Pause ab", &mut e.stop, 0., 24., " h");
        value(ui, "Bis", &mut e.restart, 0., 24., " h");
    });
}
fn boiler(ui: &mut Ui, e: &mut Edge) {
    if !e.boiler {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        value(ui, "Sollwert", &mut e.target, 10., 95., " °C");
        value(ui, "Schaltband", &mut e.dead, 0.01, 40., " K");
        value(ui, "Minimum", &mut e.floor, 0., 1e7, " W");
        value(ui, "Maximum", &mut e.ceiling, 1., 1e7, " W");
        value(ui, "Rampe", &mut e.ramp, 1., 1e7, " W/min");
        value(ui, "Mindeststrom", &mut e.threshold, 0., 1e7, " l/h");
        value(ui, "Laufzeit min.", &mut e.min_on, 0., 1440., " min");
        value(ui, "Sperrzeit", &mut e.min_off, 0., 1440., " min");
    });
}
fn curve(ui: &mut Ui, e: &mut Edge) {
    if !e.boiler {
        return;
    }
    ui.checkbox(
        &mut e.performance,
        "Kennwerte bei −7 und +7 °C · Sollwert und Maximum oben gelten bei −7 °C",
    );
    if e.performance {
        ui.horizontal_wrapped(|ui| {
            value(ui, "Soll bei +7 °C", &mut e.warm_target, 10., 95., " °C");
            value(ui, "Maximum bei +7 °C", &mut e.warm_limit, 1., 1e7, " W");
            value(
                ui,
                "COP oder η bei −7 °C",
                &mut e.cold_factor,
                0.01,
                20.,
                "",
            );
            value(ui, "Bei +7 °C", &mut e.warm_factor, 0.01, 20., "");
            value(ui, "Bereitschaft", &mut e.standby, 0., 1e6, " W");
        });
    }
}
fn station(ui: &mut Ui, e: &mut Edge) {
    ui.checkbox(&mut e.mix, "Einspritzventil mit Messknoten");
    if e.mix {
        ui.horizontal_wrapped(|ui| {
            ui.label("Messknoten");
            ui.add(egui::DragValue::new(&mut e.sensor).range(0..=63));
            value(ui, "Solltemperatur", &mut e.mix_set, 5., 95., " °C");
            value(ui, "Stellbereich kv", &mut e.valve, 0.01, 100., " m³/h");
            value(ui, "Restöffnung kv", &mut e.bypass, 0.01, 100., " m³/h");
            value(ui, "Stellzeit", &mut e.travel, 1., 1440., " min");
            value(ui, "Regelband", &mut e.band, 0.01, 50., " K");
            ui.checkbox(&mut e.equal, "Gleichprozentig");
        });
    }
    field(
        ui,
        "Raumnummer der Station · leer für reine Leitung",
        &mut e.room,
        230.,
    );
    if !e.station() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        value(ui, "Heizkörperpfad kv", &mut e.valve, 0.01, 100., " m³/h");
        value(ui, "Bypass kv", &mut e.bypass, 0.01, 100., " m³/h");
        value(ui, "Stellzeit", &mut e.travel, 1., 1440., " min");
        value(ui, "P-Band", &mut e.band, 0.01, 50., " K");
        value(ui, "Wasseräquivalent", &mut e.radiator, 0.01, 1e5, " l");
        ui.checkbox(&mut e.equal, "Gleichprozentig");
    });
}
fn inputs(ui: &mut Ui, e: &mut Edge) {
    pipe(ui, e);
    ui.horizontal(|ui| {
        ui.checkbox(&mut e.pump, "Pumpe");
        ui.checkbox(&mut e.boiler, "Wärmeerzeuger");
    });
    pump(ui, e);
    boiler(ui, e);
    curve(ui, e);
    station(ui, e);
}
fn edit_edges(ui: &mut Ui, m: &mut Grid) {
    let mut remove = None;
    for (i, e) in m.edges.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            egui::CollapsingHeader::new(format!("Abschnitt {}", id(i, e)))
                .id_salt("section")
                .show(ui, |ui| {
                    inputs(ui, e);
                    if plain(ui, "Abschnitt entfernen") {
                        remove = Some(i);
                    }
                });
        });
    }
    if let Some(i) = remove {
        m.edges.remove(i);
    }
    if m.edges.len() < 96 && plain(ui, "Abschnitt ergänzen") {
        m.edges.push(Edge::default());
    }
}
pub fn edit(ui: &mut Ui, b: &mut Building) {
    quiet(
        ui,
        "Alle Leitungen einschließlich Rückweg ab Knoten 0 erfassen. Jede Raumnummer einmal zuordnen. Pumpen fördern in Pfeilrichtung. Gleiche Pausenzeiten bedeuten Dauerbetrieb.",
    );
    ui.horizontal_wrapped(|ui| {
        value(ui, "Start Wasser", &mut b.mesh.initial, 2., 95., " °C");
        value(
            ui,
            "Rohrumgebung",
            &mut b.mesh.surroundings,
            -50.,
            80.,
            " °C",
        );
        value(ui, "Tag außen", &mut b.plant.day, -60., 50., " °C");
        value(ui, "Nacht außen", &mut b.plant.night, -60., 50., " °C");
        value(
            ui,
            "Absenkung 22–6 Uhr",
            &mut b.plant.setback,
            0.,
            10.,
            " K",
        );
    });
    edit_edges(ui, &mut b.mesh);
    quiet(ui, summary(b));
}
pub fn summary(b: &Building) -> String {
    Graph::new(b).map_or_else(
        |m| format!("Verbund offen · {m}"),
        |g| {
            format!(
                "{} Abschnitte · {} Maschen · Strg+E berechnet 24 Stunden und prüft die Bilanzen.",
                g.edges.len(),
                g.loops.len()
            )
        },
    )
}
pub fn space(ui: &mut Ui, b: &mut Building, i: usize) {
    let r = &mut b.rooms[i];
    ui.horizontal_wrapped(|ui| {
        value(
            ui,
            "Heizkörperexponent",
            &mut r.station.exponent,
            1.,
            2.,
            "",
        );
        value(
            ui,
            "Speichervermögen",
            &mut r.station.mass,
            5.,
            1000.,
            " Wh/(m²·K)",
        );
    });
    quiet(
        ui,
        "Rohr und Armatur unter Projekt und Gebäude im Verbund einstellen. Je Raum genau einen Heizkörper erfassen.",
    );
    quiet(ui, summary(b));
}
fn id(i: usize, e: &Edge) -> String {
    let mut name = format!("{} · {} → {}", i + 1, e.pipe.from, e.pipe.to);
    for (active, label) in [
        (e.pump, "Pumpe"),
        (e.boiler, "Erzeuger"),
        (e.mix, "Einspritzung"),
    ] {
        if active {
            name += &format!(" · {label}");
        }
    }
    if e.station() {
        name += &format!(" · Raum {}", e.room.trim());
    }
    name
}
fn totals(g: &Graph<'_>, r: &Run) -> String {
    let generated: f64 = r.totals.iter().map(|x| x.power).sum();
    let heat: f64 = r.totals.iter().map(|x| x.heat).sum();
    let mut out = title("Gekoppeltes Einrohrnetz", g.b);
    out += &format!(
        "<p>24 h · {} Maschen · Erzeuger {} kWh · Heizkörper {} kWh · Rohrverluste {} kWh · Speicheränderung {} kWh</p>",
        g.loops.len(),
        number(generated / 1000., 3),
        number(heat / 1000., 3),
        number(r.losses / 1000., 3),
        number(r.store / 1000., 3)
    );
    out += &format!(
        "<p>Maximale Bilanzfehler · Wärme {} Wh je Minute · Druck {} Pa · Knoten {} l/h</p>",
        number(r.error, 6),
        number(r.pressure * 1000., 5),
        number(r.mass, 6)
    );
    out += &format!(
        "<p>Wasser zu Beginn {} °C · Rohrumgebung {} °C · Tag/Nacht außen {} / {} °C · Absenkung 22–6 Uhr {} K. Alle Temperaturen der Abschnitte als Zeitmittel. Bei Stillstand kennzeichnet der Ausgabewert den Speicherzustand.</p>",
        number(g.b.mesh.initial, 1),
        number(g.b.mesh.surroundings, 1),
        number(g.b.plant.day, 1),
        number(g.b.plant.night, 1),
        number(g.b.plant.setback, 1)
    );
    out += &table(
        "Abschnitte · positive Richtung gemäß Pfeil",
        &[
            "Nr. · Weg · Raum",
            "Min. l/h",
            "Max. l/h",
            "Rückfluss min",
            "Starts",
            "Gesperrt min",
            "Erzeuger Wh",
            "Heizkörper Wh",
        ],
        g.edges
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let v = &r.totals[i];
                let c = &r.cells[i];
                vec![
                    id(i, e),
                    number(v.min, 2),
                    number(v.max, 2),
                    v.reverse.to_string(),
                    c.starts.to_string(),
                    c.blocked.to_string(),
                    number(v.power, 1),
                    number(v.heat, 1),
                ]
            })
            .collect(),
    );
    out += "<p>Minutenschritte mit hydraulischem Gleichgewicht, vollständiger Knotenvermischung und je einem Wasserspeicher pro Abschnitt und Heizkörper. Pumpenkennlinie aus zwei Punkten. Rückströmung ohne Rückschlagventil ist ein Prüfhinweis. Pumpenarbeit ist hydraulisch und vorzeichenbehaftet. Stillstand und Rückwärtsbetrieb sind vereinfacht modelliert.</p>";
    out += "<p>Modulierender Wärmeerzeuger mit Schaltband, Rampe ab Mindestleistung, Laufzeit und Sperrzeit. Gesperrt zählt Minuten mit zu wenig Durchfluss oder Übertemperatur. Thermostat mit begrenzter Stellgeschwindigkeit. Keine herstellerspezifische Regelung, Verbrennungs- oder Kältekreissimulation. Keine Anlagenfreigabe.</p></div>";
    out
}
fn settings(e: &Edge) -> String {
    let mut s = format!(
        "{} m · innen {} mm · ζ {} · Zusatz-kᵥ {} · Wasser {} l · {} W/K",
        number(e.pipe.meters, 2),
        number(e.pipe.bore, 2),
        number(e.pipe.zeta, 2),
        number(e.pipe.kv, 2),
        number(e.volume(), 2),
        number(e.loss, 2)
    );
    if e.pump {
        s += &format!(
            " · Pumpe {} kPa / {} l/h · {} % · Pause {}–{} h · Rückschlagventil {}",
            number(e.head, 2),
            number(e.end, 1),
            number(e.speed, 1),
            number(e.stop, 2),
            number(e.restart, 2),
            if e.check { "ja" } else { "nein" }
        );
    }
    if e.boiler {
        s += &format!(
            " · Erzeuger {}–{} W · {} °C · Band {} K · Rampe {} W/min · Mindeststrom {} l/h · Lauf/Sperre {} / {} min",
            number(e.floor, 0),
            number(e.ceiling, 0),
            number(e.target, 1),
            number(e.dead, 1),
            number(e.ramp, 0),
            number(e.threshold, 1),
            number(e.min_on, 1),
            number(e.min_off, 1)
        );
    }
    if e.mix {
        s += &format!(
            " · Einspritzung an Messknoten {} · {} °C · kᵥ Rest + Hub {} + {} · {} min · {} K",
            e.sensor,
            number(e.mix_set, 1),
            number(e.bypass, 2),
            number(e.valve, 2),
            number(e.travel, 1),
            number(e.band, 1)
        );
    }
    if e.boiler && e.performance {
        s += &format!(
            " · Kennlinie −7 bis +7 °C · warm {} °C / {} W · COP oder η {} bis {} · Bereitschaft {} W",
            number(e.warm_target, 1),
            number(e.warm_limit, 0),
            number(e.cold_factor, 2),
            number(e.warm_factor, 2),
            number(e.standby, 1)
        );
    }
    if e.station() {
        s += &format!(
            " · kᵥ Heizkörper/Bypass {} / {} · {} · Stellzeit {} min · Band {} K · {} l",
            number(e.valve, 2),
            number(e.bypass, 2),
            if e.equal { "gleichprozentig" } else { "linear" },
            number(e.travel, 1),
            number(e.band, 1),
            number(e.radiator, 1)
        );
    }
    s
}
fn history(g: &Graph<'_>, r: &Run, i: usize, e: &Edge) -> String {
    let mut s = title(&format!("Abschnitt {}", id(i, e)), g.b);
    s += &format!("<p>{}</p>", esc(&settings(e)));
    if e.boiler && e.performance {
        s += &format!(
            "<p>Wärme {} kWh · Energieeinsatz inklusive Bereitschaft {} kWh · ohne Pumpenstrom</p>",
            number(r.totals[i].power / 1000., 3),
            number(r.totals[i].input / 1000., 3)
        );
    }
    if let Some(room) = g.rooms[i] {
        s += &format!(
            "<p>Exponent {} · Speichervermögen {} Wh/(m²·K) · Referenzleistung {} W</p>",
            number(room.station.exponent, 2),
            number(room.station.mass, 1),
            number(room.emitters[0].watts, 1)
        );
    }
    let rows = r
        .hours
        .iter()
        .enumerate()
        .map(|(h, v)| {
            let x = &v[i];
            let room = |n| {
                if e.station() {
                    number(n, 2)
                } else {
                    "–".into()
                }
            };
            vec![
                format!("{h:02}–{:02}", h + 1),
                number(x.flow, 2),
                number(x.outlet, 2),
                number(x.pump, 2),
                number(x.power, 1),
                if e.boiler && e.performance {
                    number(x.input, 1)
                } else {
                    "–".into()
                },
                if e.mix {
                    number(x.position, 2)
                } else {
                    room(x.position)
                },
                room(x.branch),
                room(x.heat),
                room(x.room),
            ]
        })
        .collect();
    s += &table(
        "Stundenmittel · Raumtemperatur am Stundenende",
        &[
            "Uhr",
            "Strom l/h",
            "Aus °C",
            "Pumpe Wh",
            "Quelle Wh",
            "Einsatz Wh",
            "Hub %",
            "HK l/h",
            "HK Wh",
            "Raum °C",
        ],
        rows,
    );
    s += "<details><summary>Minutenwerte anzeigen</summary><p>Nur Spalten vorhandener Bauteile auswerten. Einsatz gilt nur bei aktiver Kennlinie. Pumpendruck gemäß Kennlinie vor der Rückschlagklappe.</p><pre>Uhr    Strom l/h  Pumpe kPa   Aus °C   Quelle W  Einsatz W    Hub %    HK l/h    HK °C  Raum °C&#10;";
    s += &r.traces[i];
    s += "</pre></details></div>";
    s
}
pub fn report(b: &Building) -> String {
    let calc = Graph::new(b).and_then(|g| simulate(&g).map(|r| (g, r)));
    match calc {
        Err(m) => format!(
            "{}<p>Simulation offen · {}</p></div>",
            title("Verbund", b),
            esc(m)
        ),
        Ok((g, r)) => {
            let mut s = totals(&g, &r);
            for (i, e) in g.edges.iter().enumerate() {
                s += &history(&g, &r, i, e);
            }
            s
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::{masche::linear, netz::Pipe, report, theme};
    use super::*;
    fn link(from: u16, to: u16) -> Edge {
        Edge {
            pipe: Pipe {
                from,
                to,
                meters: 10.,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn example() -> Building {
        let mut b = Building::new(1);
        b.mesh.active = true;
        let mut r = Space::new("A".into());
        r.width = 5.;
        r.length = 4.;
        r.manual = Some(600.);
        let mut e = Emitter::new("Heizkörper");
        e.flow = 55.;
        e.back = 45.;
        e.watts = 750.;
        r.emitters.push(e);
        b.rooms.push(r);
        let mut pump = link(0, 1);
        pump.pump = true;
        pump.end = 600.;
        let mut source = link(1, 2);
        source.boiler = true;
        source.storage = 60.;
        source.loss = 1.;
        let mut v = link(2, 0);
        v.room = "A".into();
        b.mesh.edges = vec![pump.clone(), pump, source, v];
        b
    }
    fn distribution(b: &Building, h: f64) -> Vec<f64> {
        let g = Graph::new(b).unwrap();
        let mut q = vec![0.; g.edges.len()];
        g.solve(&mut q, &vec![1.; g.edges.len()], h).unwrap();
        q
    }
    #[test]
    fn pumps_share_and_reverse() {
        let mut b = example();
        let q = distribution(&b, 0.);
        assert!(q[0] > 0. && (q[0] - q[1]).abs() < 1e-6);
        assert!((q[0] + q[1] - q[3]).abs() < 1e-6);
        let dp: f64 = [0, 2, 3]
            .iter()
            .map(|&i| b.mesh.edges[i].delta(q[i], 1., 0.))
            .sum();
        assert!(dp.abs() < 1e-5);
        b.mesh.edges[1].stop = 8.;
        b.mesh.edges[1].restart = 16.;
        let shut = distribution(&b, 8.);
        assert!(shut[1].abs() < 1e-6 && shut[0] > q[0] && shut[2] < q[2]);
        b.mesh.edges[1].check = false;
        let reverse = distribution(&b, 8.);
        assert!(reverse[1] < 0. && reverse[2] < shut[2]);
        let run = simulate(&Graph::new(&b).unwrap()).unwrap();
        assert_eq!(run.totals[1].reverse, 480);
        assert!(run.hours[16][1].flow > 0.);
    }
    #[test]
    fn bridge_heat_and_valves() {
        let mut b = example();
        b.mesh.edges[1].restart = 12.;
        b.mesh.edges[3].equal = true;
        b.mesh.edges.extend([link(2, 3), link(3, 0), link(1, 3)]);
        let run = simulate(&Graph::new(&b).unwrap()).unwrap();
        let total: f64 = run.totals.iter().map(|v| v.power - v.heat).sum();
        assert!((total - run.store - run.losses).abs() < 0.001);
        assert!(run.mass < 1e-6 && run.error < 1e-6 && run.cells[2].starts > 0);
        assert!(run.hours[0][1].flow.abs() < 1e-5 && run.hours[12][1].flow > 0.);
        assert!(run.hours[0][3].position < run.hours[6][3].position);
        let (shut, _) = b.mesh.edges[3].fraction(0.);
        assert_eq!(shut, 0.);
        assert!((b.mesh.edges[3].fraction(1.).0 - 0.45 / 1.45).abs() < 1e-9);
        let mut p = Plan::new();
        p.buildings[0] = b;
        p.validate().unwrap();
        let encoded = serde_json::to_string(&p).unwrap();
        let again: Plan = serde_json::from_str(&encoded).unwrap();
        assert!(again == p);
        let html = report::render(&again);
        assert!(html.contains("Gekoppeltes Einrohrnetz") && html.contains("Stundenmittel"));
    }
    #[test]
    fn weather_and_injection() {
        let mut b = example();
        let e = &mut b.mesh.edges[2];
        e.performance = true;
        e.cold_factor = 2.;
        e.warm_factor = 4.;
        e.warm_target = 42.;
        e.warm_limit = 7000.;
        assert_eq!(e.output(0.).unwrap(), (50., 6000., 3.));
        assert!(e.output(8.).is_err());
        b.plant.day = 0.;
        b.plant.night = 0.;
        let mut v = link(2, 0);
        v.mix = true;
        v.sensor = 1;
        v.mix_set = 45.;
        v.bypass = 0.1;
        b.mesh.edges.push(v);
        let run = simulate(&Graph::new(&b).unwrap()).unwrap();
        assert!((run.totals[2].power - 3. * run.totals[2].input).abs() < 1e-6);
        assert_eq!(run.traces[2].lines().count(), 1440);
        assert!(report(&b).contains("Messknoten"));
        b.mesh.edges[4].sensor = 55;
        assert!(Graph::new(&b).is_err());
    }
    #[test]
    fn invalid_net_and_stopped() {
        let mut b = example();
        b.mesh.edges[0].speed = 0.;
        b.mesh.edges[1].speed = 0.;
        let run = simulate(&Graph::new(&b).unwrap()).unwrap();
        assert_eq!(run.cells[2].blocked, 1440);
        assert_eq!(run.totals[2].power, 0.);
        b.mesh.edges.push(link(0, 4));
        assert!(Graph::new(&b).is_err());
        b.mesh.edges.pop();
        b.mesh.edges[3].room = "X".into();
        assert!(summary(&b).contains("offen"));
        b.mesh.edges[3].room.clear();
        assert!(report(&b).contains("offen"));
        b.mesh.edges[2].boiler = false;
        assert!(Graph::new(&b).is_err());
        assert!(linear(vec![vec![0.]], vec![1.]).is_err());
        assert!(linear(vec![vec![1.]], vec![f64::INFINITY]).is_err());
        b = example();
        b.mesh.edges[2].storage = 0.;
        b.mesh.edges[2].floor = 1e6;
        b.mesh.edges[2].ceiling = 1e6;
        assert!(report(&b).contains("Wassertemperatur"));
    }
    #[test]
    fn edit_and_errors() {
        let mut b = example();
        b.mesh.edges[2].performance = true;
        b.mesh.edges[0].mix = true;
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::super::eingabe::building(ui, &mut b);
                super::super::views::water(ui, &mut b, 0);
                for (i, e) in b.mesh.edges.iter_mut().enumerate() {
                    ui.push_id(i, |ui| inputs(ui, e));
                }
            });
        });
        b.mesh.edges[0].stop = 10.;
        assert!(Graph::new(&b).is_err());
        b.mesh.edges[0].stop = 0.;
        b.mesh.edges[0].pipe.to = 64;
        assert!(Graph::new(&b).is_err());
        b.mesh.edges[0].pipe.to = 1;
        b.rooms[0].width = 0.;
        assert!(Graph::new(&b).is_err());
        b.rooms[0].emitters.clear();
        assert!(Graph::new(&b).is_err());
        assert!(b.calculate().is_err());
    }
}
