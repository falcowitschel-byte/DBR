use super::{
    ausgabe::{table, title},
    betrieb::*,
    views::numeric,
    *,
};
use crate::report::html_escape as esc;

fn selection(b: &Building, l: &Loop<'_>, s: &State) -> String {
    let min = if b.go {
        0.5
    } else if l.supply <= 75. {
        0.05
    } else if l.supply <= 90. {
        0.28
    } else {
        1.08
    };
    if (b.go && l.supply > 95.) || s.back < 2. || b.inlet.is_some_and(|x| x < min) {
        return "Keine Vorauswahl. Temperatur oder Zulaufdruck prüfen.".into();
    }
    let Some(p) = produkte::series(b.go, s.flow, s.dp) else {
        return "Außerhalb der hinterlegten Pumpenbereiche.".into();
    };
    if b.inlet.is_some_and(|x| x + p.pressure() / 100. > 10.) {
        return "Keine Vorauswahl. Druck am Austritt über 10 bar.".into();
    }
    format!(
        "Separate Kreispumpe · {} · Zulauf mindestens {} bar · {}. Überschussdruck abgleichen.",
        p.text(),
        number(min, 2),
        b.inlet.map_or_else(
            || "Zulauf offen".to_owned(),
            |v| format!("angesetzt {} bar", number(v, 2))
        )
    )
}
pub fn edit(ui: &mut Ui, b: &mut Building) {
    ui.checkbox(&mut b.plant.active, "Kreisrechnung verwenden");
    if !b.plant.active {
        return;
    }
    quiet(
        ui,
        "Eigene Kreisrechnung ab Verteiler. Das freie Zweirohrnetz und dessen Ventile bleiben gespeichert und sind hier inaktiv. Unter Hydraulik jedem Raum einen Kreis zuweisen.",
    );
    let mut known = b.inlet.is_some();
    if ui
        .checkbox(
            &mut known,
            "Gleicher Zulaufdruck an allen Kreispumpen bekannt",
        )
        .changed()
    {
        b.inlet = known.then_some(0.);
    }
    if let Some(v) = &mut b.inlet {
        numeric(ui, "Zulauf", &mut *v, 0., 20., 2, " bar");
    }
    let p = &mut b.plant;
    ui.horizontal_wrapped(|ui| {
        numeric(ui, "Primärvorlauf", &mut p.source, 5., 110., 1, " °C");
        numeric(ui, "Außen Tag", &mut p.day, -60., 50., 1, " °C");
        numeric(ui, "Außen Nacht", &mut p.night, -60., 50., 1, " °C");
        numeric(ui, "Absenkung 22–6 Uhr", &mut p.setback, 0., 10., 1, " K");
    });
    for (i, g) in p.groups.iter_mut().enumerate() {
        ui.push_id(i, |ui| group(ui, i, g));
    }
    if p.groups.len() < 32 && plain(ui, "Kreis ergänzen") {
        p.groups.push(Group::default());
    }
    if p.groups.len() > 1 && plain(ui, "Letzten Kreis entfernen") {
        p.groups.pop();
    }
    quiet(ui, summary(b));
}
fn group(ui: &mut Ui, i: usize, g: &mut Group) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Kreis {}", i + 1));
        ui.selectable_value(&mut g.ring, true, "Einrohr");
        ui.selectable_value(&mut g.ring, false, "Parallel");
        ui.checkbox(&mut g.mixed, "Mischer");
        if g.ring {
            numeric(ui, "Ringstrom", &mut g.flow, 1., 50000., 1, " l/h");
        }
        if g.mixed {
            numeric(ui, "Sollvorlauf", &mut g.target, 5., 110., 1, " °C");
            numeric(
                ui,
                "Einspritzventil kv",
                &mut g.mixer,
                0.01,
                1000.,
                2,
                " m³/h",
            );
        }
        numeric(ui, "Gemeinsamer Verlust", &mut g.extra, 0., 1e4, 2, " kPa");
    });
}
pub fn station(ui: &mut Ui, b: &mut Building, i: usize) {
    let r = &mut b.rooms[i];
    let s = &mut r.station;
    ui.horizontal_wrapped(|ui| {
        ui.label("Kreis");
        ui.add(egui::DragValue::new(&mut s.group).range(1..=32));
        numeric(ui, "Heizflächenexponent", &mut s.exponent, 1., 2., 2, "");
        numeric(
            ui,
            "Speichervermögen",
            &mut s.mass,
            5.,
            1000.,
            1,
            " Wh/(m²·K)",
        );
    });
    let ring = b
        .plant
        .groups
        .get(usize::from(s.group).wrapping_sub(1))
        .is_some_and(|g| g.ring);
    if ring {
        ui.horizontal_wrapped(|ui| {
            ui.label("Position");
            ui.add(egui::DragValue::new(&mut s.pos).range(1..=65535));
            ui.checkbox(&mut s.rake, "Danfoss RA-KE / KEW");
            numeric(
                ui,
                "Anteil bei Vollöffnung",
                &mut s.percent,
                0.1,
                100.,
                1,
                " %",
            );
            if s.rake {
                ui.label("kvs 2,5 m³/h · max. 35 %");
            } else {
                numeric(ui, "Gesamtarmatur kv", &mut s.kv, 0.01, 1000., 2, " m³/h");
            }
        });
    }
    quiet(
        ui,
        if ring {
            "Ringabschnitt je Station einschließlich Rückweg am Ende. Der kv-Wert gilt für die gesamte Anschlussarmatur."
        } else {
            "Anbindung je parallelem Zweig. Bei mehreren gleichen Heizflächen pro Raum Werte je Stück angeben."
        },
    );
    if let [e] = r.emitters.as_mut_slice() {
        let a = &mut e.branch;
        ui.horizontal_wrapped(|ui| {
            numeric(ui, "Rohrlänge", &mut a.pipe, 0., 1e5, 2, " m");
            numeric(ui, "Innen-Ø", &mut a.bore, 1., 1000., 2, " mm");
            numeric(ui, "Rauheit", &mut a.rough, 0., 1., 3, " mm");
            numeric(ui, "Σζ", &mut a.zeta, 0., 1e5, 2, "");
            numeric(ui, "Zusätzlich", &mut a.fixed, 0., 1e5, 2, " kPa");
            if !ring {
                numeric(ui, "Ventil", &mut a.valve, 0.1, 1000., 2, " kPa");
            }
        });
    }
    ui.label(summary(b));
}
fn kind(g: &Group) -> String {
    format!(
        "{} · {}",
        if g.ring { "Einrohr" } else { "Parallel" },
        if g.mixed { "Mischkreis" } else { "direkt" }
    )
}
fn text(l: &Loop<'_>, s: &State) -> String {
    let short = s
        .points
        .iter()
        .zip(&l.stations)
        .filter(|(p, t)| p.heat + 0.01 < t.load)
        .count();
    format!(
        "{} · Vollöffnung {} W · {} l/h · VL/RL {} / {} °C · primär {} l/h · {} kPa · Räume mit Unterdeckung {}",
        kind(l.group),
        number(s.heat, 0),
        number(s.flow, 1),
        number(l.supply, 1),
        number(s.back, 1),
        number(s.fresh, 1),
        number(s.dp, 2),
        short
    )
}
pub fn summary(b: &Building) -> String {
    match build(b) {
        Err(msg) => format!("Kreisrechnung offen · {msg}"),
        Ok(ls) => ls
            .iter()
            .enumerate()
            .map(|(i, l)| format!("Kreis {} · {}", i + 1, text(l, &l.full(&b.plant))))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
fn stations(l: &Loop<'_>, s: &State) -> String {
    let mut rows = vec![];
    for (t, p) in l.stations.iter().zip(&s.points) {
        let x = &t.r.station;
        let (position, bypass, arm) = if l.group.ring {
            (
                x.pos.to_string(),
                number(s.flow - p.flow, 1),
                if x.rake {
                    "RA-KE/KEW".into()
                } else {
                    format!("kᵥ {}", number(x.kv, 2))
                },
            )
        } else {
            ("–".into(), "–".into(), "Parallel".into())
        };
        rows.push(vec![
            position,
            format!("{} {}", t.r.no, t.r.name),
            arm,
            number(p.tin, 2),
            number(p.back, 2),
            number(p.flow, 1),
            bypass,
            number(p.dp, 2),
            number(t.load, 0),
            number(p.heat, 0),
            number(p.heat - t.load, 0),
        ]);
    }
    table(
        "Vollöffnung bei Raum-Solltemperatur",
        &[
            "Pos.",
            "Raum",
            "Anschluss",
            "Ein °C",
            "Aus °C",
            "HK l/h",
            "Bypass l/h",
            "kPa",
            "Last W",
            "Leistung W",
            "Reserve W",
        ],
        rows,
    )
}
fn hours(l: &Loop<'_>, p: &Plant) -> String {
    let mut rows = vec![];
    let mut total = 0.;
    for (i, h) in l.day(p).into_iter().enumerate() {
        total += h.heat;
        rows.push(vec![
            format!("{i:02}–{:02}", i + 1),
            number(h.ambient, 1),
            number(h.low, 2),
            number(h.high, 2),
            number(h.flow, 2),
            number(h.fresh, 2),
            if h.flow > 0. {
                number(h.delta / h.flow, 2)
            } else {
                "–".into()
            },
            if h.fresh > 0. {
                number(h.primary_return / h.fresh, 2)
            } else {
                "–".into()
            },
            number(h.drop, 2),
            number(h.heat, 0),
        ]);
    }
    table(
        &format!(
            "Teillast · Wärmeabgabe {} kWh in 24 h",
            number(total / 1000., 2)
        ),
        &[
            "Uhr",
            "Außen °C",
            "Raum min °C",
            "max °C",
            "Kreis l/h",
            "Primär l/h",
            "RL Kreis °C",
            "RL primär °C",
            "Spitze kPa",
            "Wh",
        ],
        rows,
    )
}
pub fn report(b: &Building) -> String {
    let mut out = title("Betriebsrechnung", b);
    let Ok(ls) = build(b) else {
        return format!("{out}<p>{}</p></div>", esc(&summary(b)));
    };
    let p = &b.plant;
    out += &format!(
        "<p>Primär {} °C · Nachtabsenkung {} K von 22 bis 6 Uhr · Wasserwerte bei 40 °C. Getrennte Kreise am Verteiler, ideal geregelte Ströme. Ohne das freie Zweirohrnetz.</p>",
        number(p.source, 1),
        number(p.setback, 1)
    );
    out += "<p>Fünf-Minuten-Schritte ab Raum-Sollwert. Ein Speicherknoten je Raum, aus der Grundlast abgeleiteter Wärmeverlust, keine Gewinne. Thermostat mit proportionaler Rückführung und träger Durchflussregelung. Heizflächen über logarithmische Übertemperatur. Raumextreme zum Stundenende, Ströme im Mittel, Rückläufe mit dem jeweiligen Volumenstrom gewichtet.</p>";
    out += "<p>Ringe mit konstantem Umlauf und angenähert konstantem Widerstand der Anschlussarmatur. Danfoss AF179586475449de-DE0101, S. 64. Einspritzung mit idealer Mischung. Druckbedarf am Verteiler ohne Primärleitungen. Grundfos DACH 180 mm, Datenhefte 93491781 und 98297243. Modellrechnung ohne Pumpenwechselwirkungen, Rohrwärme und Regelungsnachweis.</p></div>";
    for (i, l) in ls.iter().enumerate() {
        let s = l.full(p);
        out += &title(&format!("Kreis {} · {}", i + 1, kind(l.group)), b);
        out += &format!("<p>{}</p>", esc(&text(l, &s)));
        if l.group.mixed {
            out += &format!(
                "<p>Beimischung aus Rücklauf {} l/h · Einspritzventil kᵥ {} m³/h · primär mindestens {} kPa am Ventil.</p>",
                number(s.flow - s.fresh, 2),
                number(l.group.mixer, 2),
                number(s.valve, 2)
            );
        }
        out += &format!("<p>{}</p>", esc(&selection(b, l, &s)));
        out += &stations(l, &s);
        out += &table(
            "Rohrwege und Armaturen",
            &[
                "Raum",
                "Länge m",
                "Innen-Ø mm",
                "Rauheit mm",
                "Σζ",
                "Zusatz kPa",
                "Anteil %",
                "Ventil kPa",
            ],
            l.stations
                .iter()
                .map(|t| {
                    let a = &t.e.branch;
                    let (portion, valve) = if l.group.ring {
                        (number(t.r.station.percent, 2), "–".into())
                    } else {
                        ("–".into(), number(a.valve, 2))
                    };
                    vec![
                        t.r.no.clone(),
                        number(a.pipe + t.e.length, 2),
                        number(a.bore, 2),
                        number(a.rough, 3),
                        number(a.zeta, 2),
                        number(a.fixed, 2),
                        portion,
                        valve,
                    ]
                })
                .collect(),
        );
        out += &format!(
            "<p>Gemeinsamer Druckverlust bei Vollöffnung {} kPa. Bei parallelen Zweigen Rohrwerte je Stück.</p>",
            number(l.group.extra, 2)
        );
        out += &table(
            "Modellwerte",
            &["Raum", "Soll °C", "Wh/(m²·K)", "Exponent", "Verlust W/K"],
            l.stations
                .iter()
                .zip(&s.points)
                .map(|(t, v)| {
                    vec![
                        t.r.no.clone(),
                        number(v.room, 1),
                        number(t.r.station.mass, 1),
                        number(t.r.station.exponent, 2),
                        number(t.conduct, 2),
                    ]
                })
                .collect(),
        );
        out += "</div>";
        out += &title(&format!("Kreis {} · Tagesverlauf", i + 1), b);
        out += &hours(l, p);
        out += "</div>";
    }
    out
}
