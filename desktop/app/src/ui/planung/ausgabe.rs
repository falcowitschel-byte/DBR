use super::{technik::Network, *};
use crate::report::html_escape as esc;
use std::collections::BTreeMap;
pub(super) fn table(title: &str, labels: &[&str], rows: Vec<Vec<String>>) -> String {
    let mut s = format!("<h3>{}</h3><div><table><thead><tr>", esc(title));
    for k in labels {
        s += &format!("<th>{}</th>", esc(k));
    }
    s += "</tr></thead><tbody>";
    for row in rows {
        s += "<tr>";
        for val in row {
            s += &format!("<td>{}</td>", esc(&val));
        }
        s += "</tr>";
    }
    s + "</tbody></table></div>"
}
pub(super) fn title(name: &str, b: &Building) -> String {
    format!(
        "<div class=\"sheet\"><h2>{} · {}</h2>",
        esc(name),
        esc(&b.name)
    )
}
pub fn all(b: &Building, n: Option<&Network>) -> String {
    let mut s = cover(b);
    s += &kontrolle::report(b);
    if b.mesh.active {
        s += &verbund::report(b);
    } else if b.plant.active {
        s += &kreise::report(b);
    }
    if b.issues().is_empty() {
        s += &totals(b);
        s += &zones(b);
        s += &rooms(b);
    }
    if let Some(net) = n {
        s += &plant(b, net);
    }
    s
}
fn cover(b: &Building) -> String {
    let c = &b.proof;
    let mut s = title("V / G1 · Heizlastnachweis", b);
    s += &format!(
        "<p>{} · {} {}</p>",
        esc(&b.street),
        esc(&b.postal),
        esc(&b.town)
    );
    s += "<p>DIN EN 12831-1:2017-09 · Abschnitt 6 · DIN/TS 12831-1:2020-04 · Eingaben und Rechenweg zur fachlichen Prüfung</p>";
    let items = b.issues();
    if items.is_empty() && b.audit.pending(b).is_empty() {
        s += "<p><strong>Rechenblätter erstellt. Fachliche Freigabe offen.</strong></p>";
    } else {
        s += "<p><strong>Entwurf · Nachweis unvollständig. Folgende Angaben prüfen oder ergänzen.</strong></p><ul>";
        for item in items.into_iter().chain(b.audit.pending(b)) {
            s += &format!("<li>{}</li>", esc(&item));
        }
        s += "</ul>";
    }
    for (k, v) in [
        ("Bearbeitung", &c.author),
        ("Stand", &c.date),
        ("Vereinbarungen", &c.agreement),
        ("Klima", &c.climate_source),
        ("Bauteile", &c.geometry),
        ("Lüftung", &c.ventilation),
        ("Aufheizung", &c.reheating),
    ] {
        s += &format!("<p><strong>{}</strong> · {}</p>", k, esc(v));
    }
    if c.climate {
        s += &format!(
            "<p>{} · Auslegung {} °C</p>",
            c.text(),
            number(b.outside, 2)
        );
    }
    s += "<p>Gebäude und Einheiten verwenden den Zonenluftstrom sowie gleichzeitig wirksame Aufheizleistungen. Wärmegewinne sind nicht angesetzt. Außenmaße, Grenzflächen und angesetzte Faktoren mit der Planung abgleichen.</p></div>";
    s
}
#[derive(Default)]
struct Unit {
    area: f64,
    volume: f64,
    transmission: f64,
    air: f64,
    heat: f64,
}
impl Unit {
    fn row(&self, name: &str) -> Vec<String> {
        let q = self.transmission + self.air + self.heat;
        vec![
            name.into(),
            number(self.area, 2),
            number(self.volume, 2),
            number(self.transmission, 1),
            number(self.air, 1),
            number(self.heat, 1),
            number(q.max(0.), 1),
            number(q.max(0.) / self.area, 2),
        ]
    }
    fn add(&mut self, r: &Space, t: f64, v: f64) {
        self.area += r.area();
        self.volume += r.area() * r.height;
        self.transmission += t;
        self.air += v;
        if r.air_data.simultaneous {
            self.heat += r.design.boost;
        }
    }
}
fn totals(b: &Building) -> String {
    let mut units = BTreeMap::<&str, Unit>::new();
    let mut building = Unit::default();
    let mut map = vec![];
    for r in &b.rooms {
        let Some([e, _, u, g, v]) = r.zone_losses(b.outside) else {
            return "<p>Einheitensumme offen. Eingaben prüfen.</p>".into();
        };
        units.entry(r.unit.trim()).or_default().add(r, e + u + g, v);
        building.add(r, e + g, v);
        map.push(vec![
            r.unit.clone(),
            r.air_data.zone.to_string(),
            r.level.clone(),
            r.no.clone(),
            r.name.clone(),
            number(r.inside, 1),
            number(r.area(), 2),
        ]);
    }
    let mut s = title("N1 / N2 / G2 · Nutzungseinheiten und Gebäude", b);
    s += &table(
        "Zuordnung",
        &["Einheit", "Zone", "Geschoss", "Nr.", "Raum", "°C", "m²"],
        map,
    );
    let mut rows: Vec<_> = units.iter().map(|(key, u)| u.row(key)).collect();
    rows.push(building.row("Gesamtgebäude"));
    s += &table(
        "Auslegungsfall",
        &[
            "Einheit",
            "m²",
            "m³",
            "Transmission W",
            "Lüftung W",
            "Aufheizung W",
            "Last W",
            "W/m²",
        ],
        rows,
    );
    s += "<p>Übertragung an andere Einheiten zählt nur in der jeweiligen Einheit. Wärmeübertragung innerhalb einer Einheit zählt allein im Raum. Rundung erst für die Ausgabe.</p></div>";
    s
}
fn zones(b: &Building) -> String {
    let mut s = title("Z1 / Z2 / Z3 · Lüftungszonen", b);
    for (id, z) in &b.zones {
        let mut air = vec![];
        let mut heat = vec![];
        let mut total = 0.;
        for r in b.rooms.iter().filter(|r| r.air_data.zone == *id) {
            let Some(f) = &r.air_data.result else {
                return "<p>Zonenluftstrom offen. Eingaben prüfen.</p>".into();
            };
            let Some(q) = r.zone_losses(b.outside) else {
                return "<p>Zonenlast offen. Eingaben prüfen.</p>".into();
            };
            let d = &r.design;
            let mut row = vec![format!("{} {}", r.no, r.name)];
            for v in [
                r.air_data.surface,
                r.air_data.vent,
                f.zone,
                f.room,
                d.openings,
                r.area() * r.height * r.air,
                d.supply,
                d.transfer,
                d.exhaust,
                d.combustion,
            ] {
                row.push(number(v, 2));
            }
            air.push(row);
            let mut line = vec![format!("{} {}", r.no, r.name)];
            for v in q {
                line.push(number(v, 2));
            }
            heat.push(line);
            total += q[4];
        }
        if air.is_empty() {
            continue;
        }
        s += &format!("<p>{}</p>", z.text(*id));
        s += &table(
            "Volumenströme in m³/h, Hüllfläche in m²",
            &[
                "Raum",
                "Hülle",
                "ALD",
                "Anteil Zone",
                "Hüllstrom",
                "Öffnung",
                "Minimum",
                "Zuluft",
                "Überströmung",
                "Abluft",
                "Verbrennung",
            ],
            air,
        );
        s += &table(
            "Verluste in W",
            &[
                "Raum",
                "Außen / indirekt",
                "Innerhalb",
                "Andere Einheit",
                "Erdreich",
                "Lüftung Zone",
            ],
            heat,
        );
        s += &format!("<p>Lüftungsverlust der Zone {} W</p>", number(total, 1));
    }
    s + "</div>"
}
fn rooms(b: &Building) -> String {
    let mut s = title("R · Raumheizlasten", b);
    for r in &b.rooms {
        let mut parts = vec![];
        for p in &r.parts {
            let v = p.transfer(2, r.inside, b.outside);
            parts.push(vec![
                p.name.clone(),
                p.description(),
                number(p.area, 2),
                number(p.u, 3),
                number(v / (r.inside - b.outside), 3),
                number(v, 1),
            ]);
        }
        s += &table(
            &format!("{} · {} {} · {}", r.unit, r.level, r.no, r.name),
            &["Bauteil", "Ansatz", "m²", "U in W/(m²·K)", "H in W/K", "W"],
            parts,
        );
        s += &format!(
            "<p>Raum {} °C · außen {} °C · Volumen {} m³ · Luftwechsel {} 1/h · Transmission {} W + Lüftung {} W + Aufheizung {} W · <strong>{}</strong></p>",
            number(r.inside, 2),
            number(b.outside, 2),
            number(r.area() * r.height, 2),
            number(r.air, 2),
            number(r.transmission(b.outside), 2),
            number(r.ventilation(b.outside), 2),
            number(r.design.boost, 2),
            watts(r.demand(b.outside))
        );
    }
    s + "</div>"
}
fn plant(b: &Building, n: &Network) -> String {
    let mut s = title("Rohrnetz und Produktauswahl", b);
    s += &format!(
        "<p>Mindestbedarf · {}</p><p><strong>{}</strong></p>",
        n.text(),
        n.selection()
    );
    s += "<p>Positive Werte folgen dem angegebenen Pfeil. VL und RL stehen für Vor- und Rücklauf. Die Teilstrecken enthalten die einfache Rohrlänge. Die Ventilrechnung verwendet den Druck der gewählten Konstantdruckstufe, sonst den Mindestbedarf.</p>";
    for (i, p) in b.pipes.iter().enumerate() {
        s += &format!("<p>{}</p>", n.pipe_text(i, p));
    }
    for r in &b.rooms {
        let Some(share) = r.share(b.outside) else {
            return "<p>Ventilabgleich offen. Eingaben prüfen.</p>".into();
        };
        for e in &r.emitters {
            if let Some(c) = e.circuit(share) {
                s += &format!(
                    "<p><strong>{} · {} × {}</strong> · {}</p>",
                    esc(&r.no),
                    e.quantity,
                    esc(&e.name),
                    n.component(e, &c)
                );
            }
        }
    }
    s += "<p>Grundfos ALPHA2 GO 93491781, 09/2025, S. 21–27 und 31, manuelle Sollwerte für DACH bis 95 °C, konservativ ab 0,50 bar. Bestand Grundfos 98297243, 08/2017, S. 21, 23, 25 und 31–32 · ALPHA2, G 1½, 180 mm. Danfoss AF179586475449de-DE0101, S. 30 · RA-N mit RA 2000. IMI Eclipse, Datenblatt 609308, S. 2 und 5. Hydraulische Vorauswahl. Anschluss, Zulaufdruck, Betriebsgrenzen, Geräusch und Teillast am tatsächlichen Produkt prüfen.</p></div>";
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_records_do_not_produce_partial_sums() {
        let mut b = Building::new(1);
        b.zones.insert(1, Default::default());
        let mut r = Space::new("10".into());
        r.air_data.zone = 1;
        r.manual = Some(100.);
        let mut e = Emitter::new("Heizkörper");
        e.watts = 120.;
        e.branch.pipe = 1.;
        r.emitters.push(e);
        b.rooms.push(r);
        let n = b.calculate().unwrap();
        assert!(zones(&b).contains("Zonenluftstrom offen"));
        assert!(totals(&b).contains("Einheitensumme offen"));
        b.rooms[0].manual = None;
        b.rooms[0].air_data.result = Some(zonen::Flows {
            room: 1.,
            zone: 1.,
            fraction: 1.,
        });
        assert!(zones(&b).contains("Zonenlast offen"));
        assert!(plant(&b, &n).contains("Ventilabgleich offen"));
        assert!(!all(&b, None).contains("N1 / N2"));
    }
}
