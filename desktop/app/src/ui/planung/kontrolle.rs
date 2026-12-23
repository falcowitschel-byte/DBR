use super::{
    views::{field, numeric},
    *,
};
use crate::report::html_escape as esc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audit {
    pub derive: bool,
    pub gross: f64,
    pub capacity: f64,
    pub ht: f64,
    pub hv: f64,
    pub area: f64,
    pub volume: f64,
    pub hull: f64,
    pub rooms: u16,
    pub basis: String,
    pub bridges: String,
    pub boundary: String,
    pub climate: String,
}
impl Audit {
    pub fn tau(&self) -> Option<f64> {
        let h = self.ht + self.hv;
        (self.gross > 0. && self.capacity > 0. && self.ht > 0. && self.hv > 0.)
            .then(|| self.capacity * self.gross / h)
            .filter(|v| *v <= 1e5)
    }
    fn formula(&self) -> String {
        format!(
            "Zeitkonstante · {} Wh/(m³·K) × {} m³ / ({} + {} W/K) · {}",
            number(self.capacity, 2),
            number(self.gross, 2),
            number(self.ht, 2),
            number(self.hv, 2),
            self.tau().map_or_else(
                || "Eingaben offen".into(),
                |v| format!("{} h", number(v, 2))
            )
        )
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        for v in [
            self.area,
            self.volume,
            self.hull,
            self.ht,
            self.hv,
            self.capacity,
            self.gross,
        ] {
            valid(v, 0., 1e10)?;
        }
        Ok(())
    }
    fn totals(&self, b: &Building) -> [(&'static str, f64, f64); 4] {
        [
            ("Räume", self.rooms.into(), b.rooms.len() as f64),
            (
                "Beheizte Fläche in m²",
                self.area,
                b.rooms.iter().map(Space::area).sum(),
            ),
            (
                "Luftvolumen in m³",
                self.volume,
                b.rooms.iter().map(|r| r.area() * r.height).sum(),
            ),
            (
                "Hüllfläche der Lüftungszonen in m²",
                self.hull,
                b.rooms.iter().map(|r| r.air_data.surface).sum(),
            ),
        ]
    }
    fn notes(&self) -> [(&'static str, &str); 4] {
        [
            ("Planstand und Aufmaß", &self.basis),
            ("Wärmebrückenansatz", &self.bridges),
            ("Abgleich der Grenzflächen", &self.boundary),
            ("Standort und Klimareferenz", &self.climate),
        ]
    }
    pub fn issues(&self, b: &Building) -> Vec<String> {
        let mut out = vec![];
        if self.derive && self.tau().is_none() {
            out.push("Zeitkonstante · Volumen, Kapazität und Verlustkoeffizienten ergänzen".into());
        }
        for r in &b.rooms {
            let mut names = BTreeSet::new();
            for p in &r.parts {
                if !names.insert((
                    p.detail.kind,
                    p.name.trim(),
                    p.area.to_bits(),
                    p.u.to_bits(),
                    p.adjacent.map(f64::to_bits),
                )) {
                    out.push(format!(
                        "Raum {} · mögliche Doppelfläche {}. Eindeutige Bezeichnung ergänzen.",
                        r.no, p.name
                    ));
                }
            }
            if r.air_data.surface <= 0. && r.parts.iter().any(|p| p.detail.kind == 1) {
                out.push(format!("Raum {} · Außenbauteil ohne Zonenhüllfläche", r.no));
            }
            if r.design.transfer > 0. && r.note.trim().is_empty() {
                out.push(format!(
                    "Raum {} · Herkunft der Überströmluft belegen",
                    r.no
                ));
            }
        }
        out
    }
    pub fn pending(&self, b: &Building) -> Vec<String> {
        let mut out = vec![];
        for (label, v, x) in self.totals(b) {
            if v <= 0. || (x - v).abs() > 0.0050001 {
                out.push(format!("{label} · Aufmaß offen oder abweichend"));
            }
        }
        for (label, s) in self.notes() {
            if s.trim().is_empty() {
                out.push(format!("{label} · Beleg fehlt"));
            }
        }
        for id in b.zones.keys() {
            if !b.rooms.iter().any(|r| r.air_data.zone == *id) {
                out.push(format!("Zone {id} ohne Raum prüfen"));
            }
        }
        out.extend(unmatched(b));
        out
    }
}
fn pair(r: &Space, p: &Part, other: &Space, o: &Part) -> bool {
    !std::ptr::eq(r, other)
        && (r.unit.trim() == other.unit.trim()) == (p.detail.kind == 3)
        && p.adjacent == Some(other.inside)
        && o.detail.kind == p.detail.kind
        && o.adjacent == Some(r.inside)
        && (o.area - p.area).abs() < 0.005
        && (o.u - p.u).abs() < 0.0005
}
fn unmatched(b: &Building) -> Vec<String> {
    let mut left: Vec<(&Space, &Part)> = vec![];
    for r in &b.rooms {
        for p in r.parts.iter().filter(|v| matches!(v.detail.kind, 3 | 4)) {
            if let Some(i) = left.iter().position(|(other, o)| pair(r, p, other, o)) {
                left.swap_remove(i);
            } else {
                left.push((r, p));
            }
        }
    }
    left.into_iter()
        .map(|(r, p)| {
            format!(
                "{} · {} · Gegenfläche bzw. externe Nachbareinheit belegen",
                r.no, p.name
            )
        })
        .collect()
}
pub fn edit(ui: &mut Ui, b: &mut Building) {
    ui.strong("Gegenprüfung mit Aufmaß und Belegen");
    let a = &mut b.audit;
    ui.checkbox(
        &mut a.derive,
        "Zeitkonstante aus dokumentierten Gebäudewerten berechnen",
    );
    if a.derive {
        ui.horizontal_wrapped(|ui| {
            numeric(ui, "Bruttovolumen", &mut a.gross, 0., 1e10, 2, " m³");
            numeric(ui, "Kapazität", &mut a.capacity, 0., 1e4, 2, " Wh/(m³·K)");
            numeric(ui, "Transmission HT", &mut a.ht, 0., 1e10, 2, " W/K");
            numeric(ui, "Lüftung HV", &mut a.hv, 0., 1e10, 2, " W/K");
        });
        quiet(ui, a.formula());
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Räume");
        ui.add(egui::DragValue::new(&mut a.rooms));
        numeric(ui, "Beheizt", &mut a.area, 0., 1e10, 2, " m²");
        numeric(ui, "Luftvolumen", &mut a.volume, 0., 1e10, 2, " m³");
        numeric(ui, "Zonenhülle", &mut a.hull, 0., 1e10, 2, " m²");
    });
    for (label, v) in [
        ("Aufmaß", &mut a.basis),
        ("Wärmebrücken", &mut a.bridges),
        ("Grenzflächen", &mut a.boundary),
        ("Klimaprüfung", &mut a.climate),
    ] {
        field(ui, label, v, 520.);
    }
    for item in b.audit.pending(b) {
        ui.label(item);
    }
}
pub fn report(b: &Building) -> String {
    let a = &b.audit;
    let mut s = ausgabe::title("Gegenprüfung der Heizlast", b);
    if a.derive {
        s += &format!(
            "<p>{} · DIN/TS 12831-1 Abschnitt 4.6 · H-Werte aus dem angegebenen Beleg.</p>",
            a.formula()
        );
    }
    let rows = a
        .totals(b)
        .into_iter()
        .map(|(label, v, x)| {
            vec![
                label.into(),
                if v > 0. { number(v, 2) } else { "offen".into() },
                number(x, 2),
                if v > 0. {
                    number(x - v, 2)
                } else {
                    "–".into()
                },
            ]
        })
        .collect();
    s += &ausgabe::table(
        "Kontrollsummen",
        &["Größe", "Aufmaß", "Erfasst", "Differenz"],
        rows,
    );
    for (label, value) in a.notes() {
        s += &format!("<p>{label} · {}</p>", esc(value));
    }
    for msg in a.pending(b) {
        s += &format!("<p>{}</p>", esc(&msg));
    }
    s += "<p>Abgleich auf zwei Nachkommastellen als Eingabekontrolle. Gegenflächen anhand von Einheit, Temperatur, Fläche und U-Wert auf Plausibilität geprüft. Lage, Vollständigkeit und eindeutige Paarung anhand der Pläne prüfen. Klimawerte und Belege sind Nutzereingaben. Fachliche Freigabe offen.</p></div>";
    s
}
