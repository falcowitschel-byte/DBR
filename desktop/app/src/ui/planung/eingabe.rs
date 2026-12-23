use super::{
    views::{field, numeric},
    *,
};
use widgets::heading;

pub(super) fn dropdown(ui: &mut Ui, id: &str, index: &mut u8, names: &[&str]) {
    egui::ComboBox::from_id_salt(id)
        .height(350.)
        .selected_text(names[*index as usize])
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                ui.selectable_value(index, i as u8, *name);
            }
        });
}
pub fn part(ui: &mut Ui, p: &mut Part) {
    let d = &mut p.detail;
    dropdown(ui, "art", &mut d.kind, &nachweis::KINDS);
    if d.kind == 0 {
        return;
    }
    numeric(ui, "Temperaturkorrektur", &mut d.offset, -50., 50., 2, " K");
    match d.kind {
        1 => numeric(
            ui,
            "U-Korrekturfaktor",
            &mut p.boundary.correction,
            0.,
            5.,
            3,
            "",
        ),
        2..=4 => {
            numeric(
                ui,
                "Angrenzend",
                p.adjacent.get_or_insert(15.),
                -100.,
                100.,
                1,
                " °C",
            );
            ui.label("Ohne Wärmebrückenzuschlag");
        }
        _ => {
            if d.kind == 5 {
                numeric(ui, "Grundfläche", &mut d.ground_area, 0., 1e7, 2, " m²");
                numeric(ui, "Exponierter Umfang", &mut d.perimeter, 0., 1e6, 2, " m");
            }
            numeric(ui, "Plattentiefe", &mut d.depth, 0., 100., 2, " m");
            ui.checkbox(&mut d.water, "Grundwasser bis 1 m");
            ui.label(p.description());
        }
    }
}
pub fn link(ui: &mut Ui, e: &mut Emitter) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Knoten VL");
        ui.add(egui::DragValue::new(&mut e.link.supply));
        ui.label("RL");
        ui.add(egui::DragValue::new(&mut e.link.back));
        if e.kind == "Heizkörper" {
            dropdown(ui, "armatur", &mut e.link.valve, &produkte::TYPES);
            if (1..=3).contains(&e.link.valve) {
                ui.selectable_value(&mut e.link.two_k, false, "Xp 1 K");
                ui.selectable_value(&mut e.link.two_k, true, "Xp 2 K");
            }
        }
    });
}
pub fn building(ui: &mut Ui, b: &mut Building) {
    quiet(ui, "Vorgabewerte für den Standort und die Räume prüfen.");
    ui.collapsing("Heizlastnachweis", |ui| proof(ui, b));
    ui.checkbox(
        &mut b.mesh.active,
        "Verbund · vermaschte Einrohrnetze und Erzeuger",
    );
    if b.mesh.active {
        verbund::edit(ui, b);
        return;
    }
    ui.checkbox(
        &mut b.go,
        "Grundfos ALPHA2 GO · DACH 180 mm (sonst ALPHA2 Bestand)",
    );
    ui.collapsing("Einrohr, Mischkreise und Teillast", |ui| {
        kreise::edit(ui, b)
    });
    if !b.plant.active {
        ui.collapsing("Netz und Pumpe", |ui| grid(ui, b));
    }
}
fn proof(ui: &mut Ui, b: &mut Building) {
    let c = &mut b.proof;
    ui.horizontal_wrapped(|ui| {
        field(ui, "Bearbeitung", &mut c.author, 204.);
        field(ui, "Datum / Stand", &mut c.date, 140.);
    });
    ui.checkbox(
        &mut c.climate,
        "Außentemperatur aus Standort und Referenz berechnen",
    );
    if c.climate {
        ui.horizontal_wrapped(|ui| {
            numeric(ui, "Referenz", &mut c.reference, -100., 60., 2, " °C");
            numeric(ui, "Höhe Referenz", &mut c.altitude, -500., 5000., 1, " m");
            numeric(ui, "Höhe Standort", &mut c.site, -500., 5000., 1, " m");
            numeric(ui, "Jahresmittel", &mut c.mean, -50., 50., 2, " °C");
            if !b.audit.derive {
                numeric(ui, "Zeitkonstante", &mut c.tau, 0., 1e5, 1, " h");
            }
        });
        quiet(ui, c.text());
    }
    for (label, v) in [
        ("Nutzung und Vereinbarungen", &mut c.agreement),
        ("Klimaquelle und Stand", &mut c.climate_source),
        (
            "Planstand, Flächen, U-Werte und Wärmebrücken",
            &mut c.geometry,
        ),
        ("Lüftung und Luftdichtheit", &mut c.ventilation),
        ("Aufheizung und Gleichzeitigkeit", &mut c.reheating),
    ] {
        field(ui, label, v, 520.);
    }
    kontrolle::edit(ui, b);
    heading(ui, "Prüfung der Eingaben");
    let issues = b.issues();
    if issues.is_empty() && b.audit.pending(b).is_empty() {
        ui.label("Rechenblätter verfügbar. Fachliche Prüfung ausstehend.");
    }
    for item in issues {
        ui.label(item);
    }
    quiet(
        ui,
        "„Bericht“ enthält Rechenweg und Prüfliste. Raumdaten, Nutzungseinheit, Zonen und Bauteile je Raum ergänzen.",
    );
}
fn grid(ui: &mut Ui, b: &mut Building) {
    quiet(
        ui,
        "Knoten 0 ist die Pumpe. Pro Strecke die einfache Länge eintragen. Rückläufe vom Pumpenanschluss aus nummerieren. Die Fließrichtung ergibt sich aus dem Vorzeichen.",
    );
    let mut recorded = b.inlet.is_some();
    if ui.checkbox(&mut recorded, "Zulaufdruck bekannt").changed() {
        b.inlet = recorded.then_some(0.);
    }
    if let Some(value) = &mut b.inlet {
        numeric(ui, "Druck am Saugstutzen", value, 0., 20., 2, " bar");
    }
    if b.pipes.len() < 256 && plain(ui, "Teilstrecke hinzufügen") {
        let mut p = netz::Pipe::default();
        if let Some(last) = b.pipes.last() {
            p.from = last.to;
            p.to = p.from.saturating_add(1);
        }
        b.pipes.push(p);
    }
    let mut remove = None;
    for (i, p) in b.pipes.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            if pipe(ui, i, p) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        b.pipes.remove(i);
    }
    match b.calculate() {
        Ok(n) => {
            ui.label(n.text());
            ui.label(n.selection());
            for (i, p) in b.pipes.iter().enumerate() {
                ui.label(n.pipe_text(i, p));
            }
        }
        Err(err) => {
            ui.label(err);
        }
    }
    quiet(
        ui,
        "ALPHA2 GO 09/2025 oder ALPHA2 08/2017 · G 1½, 180 mm. Vor Bestellung Anschlüsse, Zulaufdruck, Temperatur und aktuelle Baureihe prüfen.",
    );
}
fn pipe(ui: &mut Ui, i: usize, p: &mut netz::Pipe) -> bool {
    ui.separator();
    let remove = ui
        .horizontal_wrapped(|ui| {
            ui.label(format!("{} · Von", i + 1));
            ui.add(egui::DragValue::new(&mut p.from));
            ui.label("nach");
            ui.add(egui::DragValue::new(&mut p.to));
            dropdown(ui, "seite", &mut p.side, &netz::SIDES);
            plain(ui, "Strecke entfernen")
        })
        .inner;
    ui.horizontal_wrapped(|ui| {
        numeric(ui, "Länge", &mut p.meters, 0., 1e5, 2, " m");
        numeric(ui, "Innen-Ø", &mut p.bore, 1., 1000., 2, " mm");
        numeric(ui, "Rauheit", &mut p.rough, 0., 1., 3, " mm");
        numeric(ui, "Summe ζ", &mut p.zeta, 0., 1e5, 2, "");
        numeric(ui, "kv (0 = ohne)", &mut p.kv, 0., 1e5, 3, " m³/h");
    });
    remove
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commissioned_grid_and_report() {
        let mut p = Plan::new();
        let b = &mut p.buildings[0];
        b.town = "Ort".into();
        b.street = "Str".into();
        b.postal = "01067".into();
        b.inlet = Some(1.);
        b.proof = nachweis::Proof {
            author: "F".into(),
            date: "D".into(),
            agreement: "N".into(),
            climate: true,
            reference: -10.,
            mean: 10.,
            climate_source: "K".into(),
            geometry: "G".into(),
            ventilation: "L".into(),
            reheating: "A".into(),
            ..Default::default()
        };
        b.zones.insert(
            1,
            zonen::Zone {
                permeability: 2.,
                coefficient: 0.05,
                ..Default::default()
            },
        );
        b.zones.insert(7, Default::default());
        b.pipes.push(netz::Pipe::default());
        let mut r = Space::new("10".into());
        r.design.method = 2;
        r.design.checked = true;
        r.air_data.zone = 1;
        r.air_data.surface = 20.;
        r.unit = "A".into();
        r.width = 4.;
        r.length = 4.;
        r.air_data.simultaneous = true;
        for kind in [1, 2, 5, 6] {
            r.parts.push(Part {
                internal: false,
                name: format!("Fläche {kind}"),
                area: 2.,
                u: 0.35,
                adjacent: Some(15.),
                boundary: Default::default(),
                detail: nachweis::Detail {
                    kind,
                    depth: 2.,
                    ground_area: 40.,
                    perimeter: 20.,
                    ..Default::default()
                },
            });
        }
        for (valve, kind) in [(2, "Heizkörper"), (0, "Fußboden")] {
            let mut e = Emitter::new(kind);
            e.watts = 500.;
            e.link = produkte::Connection {
                valve,
                supply: 1,
                back: 1,
                two_k: false,
            };
            e.branch.pipe = 5.;
            r.emitters.push(e);
        }
        b.rooms.push(r);
        p.validate().unwrap();
        p.distribute();
        let html = report::render(&p);
        assert!(
            html.contains("Entwurf · Nachweis unvollständig")
                && html.contains("N1 / N2")
                && html.contains("VL und RL")
                && html.contains("ALPHA2")
        );
        let b = &mut p.buildings[0];
        b.audit.rooms = 1;
        b.audit.area = 16.;
        b.audit.hull = 20.;
        b.audit.volume = b.rooms[0].area() * b.rooms[0].height;
        b.audit.basis = "Grundriss".into();
        b.audit.climate = "Ort".into();
        b.audit.boundary = "Plan".into();
        b.audit.bridges = "Details".into();
        b.zones.remove(&7);
        assert!(report::render(&p).contains("Rechenblätter erstellt"));
        let b = &mut p.buildings[0];
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                proof(ui, b);
                grid(ui, b);
                for (i, p) in b.rooms[0].parts.iter_mut().enumerate() {
                    ui.push_id(i, |ui| part(ui, p));
                }
                for (i, e) in b.rooms[0].emitters.iter_mut().enumerate() {
                    ui.push_id(i + 10, |ui| link(ui, e));
                }
            });
        });
        b.inlet = Some(0.1);
        assert!(b.calculate().unwrap().selection().contains("0,50"));
        b.go = false;
        for (t, label) in [(80., "0,28"), (95., "1,08"), (115., "Temperatur")] {
            b.rooms[0].emitters[0].flow = t;
            let n = b.calculate().unwrap();
            assert!(n.pump.is_none() && n.selection().contains(label));
        }
    }
}
