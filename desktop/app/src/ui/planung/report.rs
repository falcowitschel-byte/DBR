use super::{model::*, number};
use crate::report::html_escape as esc;
use anyhow::{Result, ensure};
use std::{fs::File, io::Write, path::Path};
pub fn export(plan: &Plan, path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("html")),
        "Bitte einen neuen Dateinamen mit .html wählen."
    );
    let html = render(plan);
    File::create_new(path)?.write_all(html.as_bytes())?;
    Ok(())
}
const START: &str = r#"<!doctype html><html lang="de"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'"><title>DBR · Raumplanung</title><style>
body{max-width:1000px;margin:32px auto;padding:0 20px;font:14px/1.5 "Segoe UI",Arial,sans-serif;color:#1c1a22;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}
h1{font-size:23px;border-bottom:2px solid #46318f;padding-bottom:12px}h2{font-size:19px}h3{font-size:16px;margin:22px 0 4px}p{margin:5px 0 12px}div{overflow:auto}table{width:100%;border-collapse:collapse}
th,td{text-align:right;border-bottom:1px solid #d9d8de;padding:5px 6px}th{color:#5f5c68;font-weight:600}th:first-child,td:first-child{text-align:left}section+section{margin-top:32px}.sheet{margin:24px 0} .sheet h2{border-bottom:2px solid #46318f;padding-bottom:6px}.sheet td,.sheet th{vertical-align:top}.sheet td:first-child{text-align:left}.sheet li{margin:5px 0}
details{margin-top:12px;color:#312563}summary{cursor:pointer;font-weight:600}pre{max-height:420px;overflow:auto;background:#f6f6fb;padding:8px;font-size:12px}@page{size:A4 landscape;margin:12mm}@media print{details{display:none}.sheet h3{margin-top:10px}.sheet table{line-height:1.32}body{margin:0;padding:0;font-size:9pt}div{overflow:visible}section+section{break-before:page}tr,article{break-inside:avoid}.sheet{break-before:page}.sheet p{margin:4px 0}.sheet table{margin:8px 0}.sheet td,.sheet th{padding:2px 4px;font-size:8pt}h2,h3{break-after:avoid}}
</style></head><body>"#;
pub fn render(plan: &Plan) -> String {
    let mut s = format!(
        "{START}<h1>DBR · {}</h1><p>Vorplanung · Raumlasten nach Eingabe oder Raumverfahren. Gebäudelast nur bei vollständiger Zonenrechnung. Hydraulik für Heizkreise mit Wasser bei ca. 40 °C.</p>",
        esc(&plan.name)
    );
    for b in &plan.buildings {
        let address = [&b.street, &b.postal, &b.town]
            .into_iter()
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let address = if address.is_empty() {
            String::new()
        } else {
            format!("{} · ", esc(&address))
        };
        s += &format!(
            "<section><h2>{}</h2><p>{address}Außen {} °C · Summe der Raumlasten {}</p>",
            esc(&b.name),
            number(b.outside, 1),
            watts(b.demand())
        );
        if b.mesh.active {
            s += "<p>Leistungsbilanz bei Referenztemperaturen. Für den Tagesverlauf gilt die gesonderte Verbundrechnung.</p>";
        } else if b.plant.active {
            s += "<p>Leistung und Bilanz in der Übersicht gelten bei den eingetragenen Referenztemperaturen. Für den tatsächlichen Kreisvorlauf die Stationswerte unter Betriebsrechnung verwenden.</p>";
        }
        s += "<div><table><thead><tr><th>Raum</th><th>Fläche</th><th>Temperatur</th><th>Heizlast</th><th>Leistung</th><th>Bilanz</th></tr></thead><tbody>";
        for r in &b.rooms {
            s += &format!(
                "<tr><td>{}</td><td>{} m²</td><td>{} °C</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                room_name(r),
                number(r.area(), 2),
                number(r.inside, 1),
                watts(r.demand(b.outside)),
                watts(r.power()),
                r.balance(b.outside)
            );
        }
        s += "</tbody></table></div>";
        let net = b.network();
        s += &format!("<p>{}</p>", b.zone_text());
        for (id, z) in &b.zones {
            s += &format!("<p>{}</p>", z.text(*id));
        }
        s += &format!(
            "<p><strong>{}</strong></p><p>Pumpenkennlinie und Ventilwerte am Produkt prüfen.</p>",
            super::views::network_text(b)
        );
        for r in &b.rooms {
            s += &detail(r, b.outside, net.as_ref());
        }
        s += &super::ausgabe::all(b, net.as_ref());
        s += "</section>";
    }
    s + "</body></html>"
}
fn room_name(r: &Space) -> String {
    esc(&format!("{} · {} {}", r.level, r.no, r.name))
}
fn detail(r: &Space, outside: f64, net: Option<&super::technik::Network>) -> String {
    let basis = if r.manual.is_some() {
        "Vorgabe".to_string()
    } else {
        format!(
            "{} · Transmission {} W · Lüftung {} W",
            r.design.name(),
            number(r.transmission(outside), 0),
            number(r.ventilation(outside), 0)
        )
    };
    let mut s = format!(
        "<article><h3>{}</h3><p>{} · {} × {} × {} m · Luftwechsel {} 1/h</p>",
        room_name(r),
        basis,
        number(r.length, 2),
        number(r.width, 2),
        number(r.height, 2),
        number(r.air, 2)
    );
    if r.manual.is_none() && r.design.method > 0 {
        s += &format!(
            "<p>DIN EN 12831-1:2017-09 · DIN/TS 12831-1:2020-04 · Wiederaufheizung {} W</p>",
            number(r.design.boost, 1)
        );
        if r.design.method == 2 {
            s += &format!("<p>{}</p>", air_text(r));
        }
    }
    for p in &r.parts {
        let mode = r.design.method;
        let mut desc = if mode == 0 {
            String::new()
        } else {
            part_text(p, mode)
        };
        if mode == 0 || (mode == 1 && p.boundary.group == 3) {
            desc += &format!(
                " angrenzend {} °C",
                number(p.adjacent.unwrap_or(outside), 1)
            );
        }
        s += &format!(
            "<p>{} · {} m² · U {} W/(m²·K) · {desc} · {} W</p>",
            esc(&p.name),
            number(p.area, 2),
            number(p.u, 3),
            number(p.transfer(mode, r.inside, outside), 1)
        );
    }
    for e in &r.emitters {
        s += &format!(
            "<p>{}{} · {} × {} W · Vorlauf/Rücklauf {} / {} °C{}</p>",
            esc(&e.kind),
            if e.name.trim().is_empty() {
                String::new()
            } else {
                format!(" · {}", esc(&e.name))
            },
            e.quantity,
            number(e.watts, 1),
            number(e.flow, 1),
            number(e.back, 1),
            if e.kind == "Heizkörper" {
                String::new()
            } else {
                format!(" · {} m² · {} m", number(e.area, 2), number(e.length, 1))
            }
        );
        s += &branch(e, r, net, outside);
    }
    s + &format!("<p>{}</p></article>", esc(&r.note))
}

fn branch(e: &Emitter, r: &Space, net: Option<&super::technik::Network>, outside: f64) -> String {
    if !e.usable(r.inside) {
        return "<p>Temperaturen oder Katalogauswahl prüfen. Leistung offen.</p>".into();
    }
    if net.is_none() {
        return String::new();
    }
    let b = &e.branch;
    let mut s = format!(
        "<p>Anbindung {} m · Innen-Ø {} mm · Rauheit {} mm · ζ {} · zusätzlich {} kPa · Ventil mindestens {} kPa</p>",
        number(b.pipe, 2),
        number(b.bore, 2),
        number(b.rough, 3),
        number(b.zeta, 2),
        number(b.fixed, 2),
        number(b.valve, 2)
    );
    if let Some(n) = net
        && let Some(c) = r.share(outside).and_then(|share| e.circuit(share))
    {
        s += &format!("<p>{}</p>", n.component(e, &c));
    }
    s
}
fn air_text(r: &Space) -> String {
    let a = &r.air_data;
    let env = a.result.as_ref().map_or(r.design.envelope, |f| f.room);
    let mut s = r.design.air_text(env);
    if a.zone != 0 {
        s += " · ";
        s += &a.text();
    }
    s
}
fn part_text(p: &Part, mode: u8) -> String {
    if mode == 2 && p.detail.kind > 0 {
        return p.description();
    }
    let mut s = p.details(mode);
    if mode == 2 && p.internal {
        s += " · gebäudeintern";
    }
    s
}
