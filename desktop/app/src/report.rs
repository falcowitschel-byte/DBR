//! Stable text, JSON, CSV and HTML projections of a decoded project.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::calc::{standard_model_is_exact, standard_model_mismatches};
use crate::floor::pressure_loss_mismatches as floor_pressure_loss_mismatches;
use crate::model::{Project, Room};
use crate::radiator::{
    base_mass_flow_mismatches, density_mismatches, optimized_mass_flow_mismatches,
    oversizing_mismatches, unchecked_radiators, volume_flow_mismatches,
};

pub fn room_mass_flow_kg_h(project: &Project, room_index: usize) -> f64 {
    let mut total = 0.0;
    for radiator in &project.radiators {
        if radiator.room_index == Some(room_index) {
            total += radiator.effective_mass_flow_kg_h();
        }
    }
    total
}

/// Human-readable values in the same column order as the original room grid.
/// German thousands separators are intentionally not used: the original grid
/// shows plain integers as well.
pub fn room_row_fields(project: &Project, room_index: usize) -> Vec<String> {
    let room = &project.rooms[room_index];
    vec![
        room.level_no.clone(),
        room.room_no.clone(),
        room.name.clone(),
        format!("{:.1}", room.indoor_temperature_c),
        format!("{:.2}", room.length_m),
        format!("{:.2}", room.width_m),
        format!("{:.2}", room.area_m2),
        format!("{:.2}", room.height_m),
        format!("{:.2}", room.volume_m3),
        format!("{:.2}", room.air_change_rate_per_h),
        format!("{:.0}", room.transmission_loss_w),
        format!("{:.0}", room.ventilation_loss_w),
        format!("{:.0}", room.heating_load_w),
        format!("{:.1}", room.specific_load_w_per_m2),
        format!("{:.1}", room_mass_flow_kg_h(project, room_index)),
        room.radiator_count.to_string(),
    ]
}

pub fn room_row_joined(project: &Project, room_index: usize) -> String {
    room_row_fields(project, room_index).join(", ")
}

pub const ROOM_TSV_HEADER: &str = "Ebene\tNr. Raum\tBezeichnung\tRaumtemperatur °C\tLänge m\tBreite m\tFläche m²\tHöhe m\tVolumen m³\tLuftwechsel 1/h\tTransmission W\tLüftung W\tHeizlast W\tHeizlast/m² W\tMassenstrom kg/h\tAnzahl Heizkörper";

pub fn rooms_tsv(project: &Project) -> String {
    let mut out = String::new();
    out.push_str(ROOM_TSV_HEADER);
    out.push('\n');
    for room_index in 0..project.rooms.len() {
        out.push_str(&room_row_fields(project, room_index).join("\t"));
        out.push('\n');
    }
    out
}

pub fn home_summary(project: &Project) -> String {
    let mut out = String::new();
    out.push_str("DBR · DanBasic Rust\n");
    out.push_str(&format!("Projekt: {}\n", project.name));
    out.push_str(&format!(
        "Standort: {} {}\n",
        project.meta.postal_code, project.meta.location
    ));
    out.push_str(&format!(
        "Norm-Außentemperatur: {:.1} °C\n",
        project.meta.outdoor_temperature_c
    ));
    out.push_str(&format!("Räume: {}\n", project.rooms.len()));
    out.push_str(&format!("Heizkörper: {}\n", project.radiators.len()));
    out.push_str(&format!(
        "Fußbodenheizkreise: {}\n",
        project.floor_circuits.len()
    ));
    out.push_str(&format!(
        "Gesamtheizlast: {:.3} W\n",
        project.total_heating_load_w()
    ));
    out.push_str(&format!(
        "Transmission gesamt: {:.3} W\n",
        project.total_transmission_w()
    ));
    out.push_str(&format!(
        "Lüftung gesamt: {:.3} W\n",
        project.total_ventilation_w()
    ));
    out.push_str(&format!(
        "Standard-Nachrechnung deckt alle Räume: {}\n",
        if standard_model_is_exact(project) {
            "ja"
        } else {
            "nein"
        }
    ));
    for warning in &project.warnings {
        out.push_str(&format!("Hinweis: {warning}\n"));
    }
    out
}

pub fn summary_json(project: &Project) -> Value {
    let rooms: Vec<Value> = project
        .rooms
        .iter()
        .enumerate()
        .map(|(index, room)| {
            json!({
                "index": index,
                "key": room.key,
                "code": room.code,
                "level": room.level_no,
                "level_name": room.level_label(&project.levels),
                "building_unit": room.building_unit_no,
                "room": room.room_no,
                "name": room.name,
                "indoor_temperature_c": room.indoor_temperature_c,
                "air_change_rate_per_h": room.air_change_rate_per_h,
                "width_m": room.width_m,
                "length_m": room.length_m,
                "area_m2": room.area_m2,
                "height_m": room.height_m,
                "volume_m3": room.volume_m3,
                "u_values": room.u_values,
                "component_areas_m2": room.component_areas_m2,
                "component_losses_w": room.component_losses_w,
                "transmission_loss_w": room.transmission_loss_w,
                "ventilation_loss_w": room.ventilation_loss_w,
                "heating_load_w": room.heating_load_w,
                "radiator_load_w": room.radiator_load_w(),
                "manual_radiator_load_w": room.manual_radiator_load_w,
                "radiator_optimization_enabled": room.radiator_optimization_enabled,
                "component_present": room.component_present,
                "insulation_classes": room.insulation_classes,
                "effective_component_areas_m2": crate::calc::effective_component_areas(room),
                "specific_load_w_per_m2": room.specific_load_w_per_m2,
                "specific_load_w_per_m3": room.specific_load_w_per_m3,
                "supply_temperature_c": room.supply_temperature_c,
                "return_temperature_c": room.return_temperature_c,
                "max_supply_temperature_c": room.max_supply_temperature_c,
                "max_return_temperature_c": room.max_return_temperature_c,
                "radiator_count": room.radiator_count,
                "room_mass_flow_kg_h": room_mass_flow_kg_h(project, index),
                "display_row": room_row_joined(project, index),
            })
        })
        .collect();
    let room_issues = standard_model_mismatches(project);
    let oversizing_issues = oversizing_mismatches(project);
    let volume_flow_issues = volume_flow_mismatches(project);
    let base_mass_flow_issues = base_mass_flow_mismatches(project);
    let optimized_mass_flow_issues = optimized_mass_flow_mismatches(project);
    let floor_pressure_loss_issues = floor_pressure_loss_mismatches(project);
    let density_issues = density_mismatches(project);
    let invariants_exact = room_issues.is_empty()
        && oversizing_issues.is_empty()
        && volume_flow_issues.is_empty()
        && base_mass_flow_issues.is_empty()
        && optimized_mass_flow_issues.is_empty()
        && floor_pressure_loss_issues.is_empty()
        && density_issues.is_empty();
    json!({
        "schema": "danbasic8.rebuild.summary.v1",
        "project": project.name,
        "source_database": "ddb8.db3",
        "metadata": project.meta,
        "levels": project.levels,
        "rooms": rooms,
        "totals": {
            "rooms": project.rooms.len(),
            "radiators": project.radiators.len(),
            "floor_circuits": project.floor_circuits.len(),
            "heating_load_w": project.total_heating_load_w(),
            "transmission_w": project.total_transmission_w(),
            "ventilation_w": project.total_ventilation_w(),
        },
        "radiators": project.radiators,
        "floor_circuits": project.floor_circuits,
        "table_counts": project.table_counts,
        "calculation_status": {
            "standard_model_exact": room_issues.is_empty(),
            "mismatched_room_keys": room_issues,
        },
        "invariant_status": {
            "all_exact": invariants_exact,
            "oversizing_factor_exact": oversizing_issues.is_empty(),
            "oversizing_factor_mismatches": oversizing_issues,
            "volume_flow_exact": volume_flow_issues.is_empty(),
            "volume_flow_mismatches": volume_flow_issues,
            "base_mass_flow_exact": base_mass_flow_issues.is_empty(),
            "base_mass_flow_mismatches": base_mass_flow_issues,
            "optimized_mass_flow_exact": optimized_mass_flow_issues.is_empty(),
            "optimized_mass_flow_mismatches": optimized_mass_flow_issues,
            "floor_pressure_loss_exact": floor_pressure_loss_issues.is_empty(),
            "floor_pressure_loss_mismatches": floor_pressure_loss_issues,
            "density_exact": density_issues.is_empty(),
            "density_mismatches": density_issues,
        },
        "warnings": project.warnings,
    })
}

pub fn rooms_csv(project: &Project) -> String {
    let header = "Ebene;Nr. Raum;Bezeichnung;Raumtemperatur [C];Laenge [m];Breite [m];Flaeche [m2];Hoehe [m];Volumen [m3];Luftwechsel [1/h];Transmission [W];Lueftung [W];Heizlast [W];Heizlast/m2 [W/m2];Massenstrom [kg/h];Anzahl Heizkoerper";
    let mut out = String::from("\u{feff}");
    out.push_str(header);
    out.push_str("\r\n");
    for index in 0..project.rooms.len() {
        let room = &project.rooms[index];
        let cells = [
            room.level_no.clone(),
            room.room_no.clone(),
            csv_quote(&room.name),
            csv_num(room.indoor_temperature_c, 1),
            csv_num(room.length_m, 2),
            csv_num(room.width_m, 2),
            csv_num(room.area_m2, 2),
            csv_num(room.height_m, 2),
            csv_num(room.volume_m3, 2),
            csv_num(room.air_change_rate_per_h, 2),
            csv_num(room.transmission_loss_w, 3),
            csv_num(room.ventilation_loss_w, 3),
            csv_num(room.heating_load_w, 3),
            csv_num(room.specific_load_w_per_m2, 3),
            csv_num(room_mass_flow_kg_h(project, index), 3),
            room.radiator_count.to_string(),
        ];
        out.push_str(&cells.join(";"));
        out.push_str("\r\n");
    }
    out
}

/// Ausgabedateien dürfen nie eine Datenbank ersetzen, auch nicht über einen anderen Pfad.
fn write_output(path: &std::path::Path, content: String) -> Result<()> {
    use std::io::Read;
    let mut head = [0u8; 16];
    let database = std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok_and(|()| &head == b"SQLite format 3\0");
    if database {
        bail!(
            "{} ist eine Datenbank und wird nicht überschrieben",
            path.display()
        );
    }
    std::fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))
}

/// Dezimalkomma, damit ein deutsches Excel 60.900 nicht als Tausenderzahl liest.
fn csv_num(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

fn csv_quote(text: &str) -> String {
    let formula = text.trim_start().starts_with(['=', '+', '-', '@']);
    let text = &if formula {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

pub fn write_csv(project: &Project, path: &std::path::Path) -> Result<()> {
    write_output(path, rooms_csv(project))
}

pub fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn de_num(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    let bytes = integer.as_bytes();
    let negative = bytes.first() == Some(&b'-');
    let digits = if negative { &integer[1..] } else { integer };
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped);
    if decimals > 0 {
        out.push(',');
        out.push_str(fraction);
    }
    out
}

/// Self-contained printable report.  It deliberately has no external assets
/// or network links, so it can be opened next to the offline project files.
pub fn html_report(project: &Project) -> String {
    let exact = standard_model_is_exact(project);
    let oversizing_issues = oversizing_mismatches(project);
    let volume_flow_issues = volume_flow_mismatches(project);
    let base_mass_flow_issues = base_mass_flow_mismatches(project);
    let optimized_mass_flow_issues = optimized_mass_flow_mismatches(project);
    let floor_pressure_loss_issues = floor_pressure_loss_mismatches(project);
    let density_issues = density_mismatches(project);
    let unchecked = unchecked_radiators(project);
    let invariant_note = if project.radiators.is_empty() {
        "<div class=\"notice warning\"><strong>Heizkörper:</strong> Keine Datensätze vorhanden, nichts geprüft.</div>".to_string()
    } else if oversizing_issues.is_empty()
        && density_issues.is_empty()
        && unchecked.is_empty()
        && volume_flow_issues.is_empty()
        && base_mass_flow_issues.is_empty()
        && optimized_mass_flow_issues.is_empty()
        && floor_pressure_loss_issues.is_empty()
    {
        "<div class=\"notice ok\"><strong>HKD-Invarianten (innere Stimmigkeit):</strong> Überdimensionierungsfaktor, Volumenströme und Massenströme passen in allen Datensätzen zusammen. Bei vorhandenen Fußbodenheizkreisen entspricht der Druckverlust 1,5&nbsp;mbar/m. Für Katalogleistung, erreichbare Last und Ventilgröße ist eine separate Prüfung mit dem Befehl&nbsp;<code>pruefen</code> erforderlich.</div>".to_string()
    } else {
        format!(
            "<div class=\"notice warning\"><strong>HKD-Ergebnisse veraltet/abweichend:</strong> {} Überdimensionierungs-Abweichung(en), {} Volumenstrom-Abweichung(en), {} Basis-Massenstrom-Abweichung(en), {} optimierte Massenstrom-Abweichung(en), {} FHK-Druckverlust-Abweichung(en), {} Dichte-Abweichung(en), {} nicht prüfbare Heizkörper. Die gespeicherten HKD-Werte werden nicht als neu berechnet ausgegeben.</div>",
            oversizing_issues.len(),
            volume_flow_issues.len(),
            base_mass_flow_issues.len(),
            optimized_mass_flow_issues.len(),
            floor_pressure_loss_issues.len(),
            density_issues.len(),
            unchecked.len()
        )
    };
    let warnings = if project.warnings.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"notice warning\"><strong>Hinweise:</strong><ul>{}</ul></div>",
            project
                .warnings
                .iter()
                .map(|warning| format!("<li>{}</li>", html_escape(warning)))
                .collect::<Vec<_>>()
                .join("")
        )
    };
    let levels = project
        .levels
        .iter()
        .map(|level| {
            format!(
                "<span class=\"chip\">{}&nbsp;{}</span>",
                html_escape(&level.number),
                html_escape(&level.name)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let row_html = project
        .rooms
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let fields = room_row_fields(project, index);
            let room = &project.rooms[index];
            format!(
                "<tr>{}</tr>",
                fields
                    .iter()
                    .enumerate()
                    .map(|(column, value)| {
                        let text = match column {
                            0..=2 => value.clone(),
                            10 => de_num(room.transmission_loss_w, 0),
                            11 => de_num(room.ventilation_loss_w, 0),
                            12 => de_num(room.heating_load_w, 0),
                            _ => value.replace('.', ","),
                        };
                        format!("<td>{}</td>", html_escape(&text))
                    })
                    .collect::<Vec<_>>()
                    .join("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let radiator_html = if project.radiators.is_empty() {
        "<p class=\"muted\">Keine Heizkörper-Datensätze im Projekt.</p>".to_string()
    } else {
        let rows = project
            .radiators
            .iter()
            .map(|radiator| {
                let room = radiator
                    .room_index
                    .and_then(|index| project.rooms.get(index))
                    .map(|room| room.display_name())
                    .unwrap_or_else(|| "–".to_string());
                let dimensions = format!(
                    "{:.0}&nbsp;×&nbsp;{:.0}&nbsp;×&nbsp;{:.0}",
                    radiator.thickness_mm, radiator.height_mm, radiator.length_mm
                );
                format!(
                    "<tr><td>{}</td><td>{dimensions}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    html_escape(&room),
                    de_num(radiator.output_w, 0),
                    de_num(radiator.mass_flow_kg_h, 1),
                    de_num(radiator.kv_without_heating_load, 3),
                    html_escape(radiator.preset_without_heating_load_suffix()),
                    de_num(radiator.kv_optimized, 3),
                    radiator.preset_with_heating_load.as_deref().map(html_escape).unwrap_or_else(|| "–".to_string()),
                    de_num(radiator.mass_flow_optimized_kg_h, 1),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "<table><thead><tr><th>Raum</th><th>Tiefe&nbsp;×&nbsp;Höhe&nbsp;×&nbsp;Länge<br>mm</th><th>Leistung<br>W</th><th>Massenstrom<br>kg/h</th><th>k<sub>v</sub>&nbsp;ohne&nbsp;Last<br>m³/h</th><th>Voreinstellung<br>ohne&nbsp;Last</th><th>k<sub>v</sub>&nbsp;mit&nbsp;Last<br>m³/h</th><th>Voreinstellung<br>mit&nbsp;Last</th><th>Optimierter Massenstrom<br>kg/h</th></tr></thead><tbody>{rows}</tbody></table>"
        )
    };
    let floor_html = if project.floor_circuits.is_empty() {
        String::new()
    } else {
        let rows = project
            .floor_circuits
            .iter()
            .map(|circuit| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    circuit.sequence,
                    html_escape(&circuit.descriptor),
                    de_num(circuit.area_m2, 2),
                    de_num(circuit.water_flow_l_per_min, 3),
                    de_num(circuit.length_m, 2),
                    de_num(circuit.pressure_loss_mbar, 2),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "<h2>Fußbodenheizkreise</h2><div class=\"scroll floors\" tabindex=\"0\" role=\"region\" aria-label=\"Fußbodenheizkreise\"><table><thead><tr><th>Nr.</th><th>Kennung</th><th>Fläche<br>m²</th><th>Wassermenge<br>l/min</th><th>Länge<br>m</th><th>Druckverlust<br>mbar</th></tr></thead><tbody>{rows}</tbody></table></div>"
        )
    };
    let standards_note = if exact {
        "<div class=\"notice ok\"><strong>Heizlast-Nachrechnung:</strong> Für alle Räume stimmt die nachgerechnete Heizlast mit dem gespeicherten Wert überein.</div>"
    } else {
        "<div class=\"notice warning\"><strong>Abweichung erkannt:</strong> Die Nachrechnung weicht in mindestens einem Raum vom gespeicherten Wert ab. Die Tabelle zeigt die gespeicherten Werte. Details stehen in der Prüfausgabe.</div>"
    };
    let project_name = html_escape(&project.name);
    let outdoor = de_num(project.meta.outdoor_temperature_c, 1);
    let n_rooms = project.rooms.len();
    let total_q = de_num(project.total_heating_load_w(), 0);
    let total_tr = de_num(project.total_transmission_w(), 0);
    let total_v = de_num(project.total_ventilation_w(), 0);
    let n_rad = project.radiators.len();
    let n_floor = project.floor_circuits.len();
    let building = html_escape(&project.meta.building_name);
    let date = html_escape(&project.meta.date);
    let postal = html_escape(&project.meta.postal_code);
    let location = html_escape(&project.meta.location);
    format!(
        r#"<!doctype html>
<html lang="de"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>DBR · {project_name}</title>
<style>
:root{{--ink:#1c1a22;--muted:#5f5c68;--line:#d9d8de;--bg:#f6f6f8}}
*{{box-sizing:border-box}}body{{margin:0;background:white;color:var(--ink);font:14px/1.45 "Segoe UI",Arial,sans-serif;font-variant-numeric:tabular-nums}}
header{{max-width:1500px;margin:0 auto;padding:28px 24px 0}}header h1{{margin:0;font-size:22px;font-weight:600}}header p{{margin:2px 0 0;color:var(--muted)}}
main{{max-width:1500px;margin:0 auto;padding:16px 24px 48px}}.cards{{display:flex;flex-wrap:wrap;border-top:2px solid #46318f;border-bottom:1px solid var(--line);margin-bottom:18px}}
.card{{padding:10px 24px 10px 0;min-width:155px;flex:1;color:var(--muted)}}
.card b{{display:block;font-size:17px;font-weight:600;color:var(--ink)}}.muted{{color:var(--muted)}}h2{{font-size:16px;font-weight:600;margin:28px 0 8px}}
table{{border-collapse:collapse;width:100%;font-size:12.5px}}
th{{color:var(--muted);font-weight:400;text-align:left;padding:6px 8px 6px 0;border-bottom:1px solid var(--muted);white-space:normal;vertical-align:bottom}}
td{{padding:6px 8px 6px 0;border-bottom:1px solid var(--line);white-space:nowrap}}tbody tr:hover{{background:var(--bg)}}
.scroll{{overflow-x:auto}}.notice{{margin:10px 0;max-width:110ch}}.ok strong{{color:#1f6540}}.warning strong{{color:#7a5200}}.chip{{margin-right:18px}}
footer{{margin-top:28px;border-top:1px solid var(--line);padding-top:12px;color:var(--muted);font-size:12px}}

.meta{{display:flex;flex-wrap:wrap;gap:4px 24px}}.chip{{display:inline-block;max-width:100%}}
header p,.meta span,.notice,.chip{{overflow-wrap:anywhere}}
.card{{padding-right:8px}}.card b{{white-space:nowrap}}
.scroll:focus-visible{{outline:2px solid #46318f;outline-offset:2px}}
th,td{{text-align:right;font-size:13px;font-variant-numeric:tabular-nums}}
.rooms :is(th,td):nth-child(-n+3),.radiators :is(th,td):first-child,.floors :is(th,td):nth-child(-n+2){{text-align:left}}
.rooms td:nth-child(3),.radiators td:first-child,.floors td:nth-child(2){{white-space:normal;overflow-wrap:anywhere;min-width:12em}}
th{{font-weight:600}}th:last-child,td:last-child{{padding-right:0}}
@media(max-width:680px){{
 header,main{{padding-inline:14px}}.cards{{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}}
 .card{{min-width:0;font-size:13px;overflow-wrap:anywhere}}.card b{{font-size:15px}}
 .scroll{{border-right:1px solid var(--line)}}
}}
@page{{size:A4 landscape;margin:10mm}}
@media print{{
 body{{font-size:9pt}}header,main{{padding:0}}header h1{{font-size:15pt}}
 .cards{{margin:8pt 0;flex-wrap:nowrap}}.card{{min-width:0;padding:5pt 3pt 5pt 0;font-size:8pt}}
 .card b{{font-size:11pt}}p,.notice{{margin:5pt 0;max-width:none}}
 .ventile{{break-before:page}}
 h2{{margin:12pt 0 4pt;font-size:11pt;break-after:avoid}}
 .scroll{{overflow:visible;border:0}}thead{{display:table-header-group}}
 tr,.notice,.cards{{break-inside:avoid}}
 th,td{{font-size:8pt;line-height:1.28;padding:3pt 3pt 3pt 0}}
 .rooms td:nth-child(3),.radiators td:first-child,.floors td:nth-child(2){{min-width:8em}}
 footer{{margin-top:12pt;padding-top:6pt;font-size:8pt}}
}}
</style></head><body>
<header><h1>DBR · Projektbericht</h1><p>{project_name}</p></header>
<main>
<div class="cards">
<div class="card">Norm-Außentemperatur<b>{outdoor}&nbsp;°C</b></div>
<div class="card">Räume<b>{n_rooms}</b></div>
<div class="card">Gesamtheizlast<b>{total_q}&nbsp;W</b></div>
<div class="card">Transmission<b>{total_tr}&nbsp;W</b></div>
<div class="card">Lüftung<b>{total_v}&nbsp;W</b></div>
<div class="card">Heizkörper / FBH‑Kreise<b>{n_rad}&nbsp;/&nbsp;{n_floor}</b></div>
</div>
<p class="meta"><span><strong>Gebäude:</strong>&nbsp;{building}</span><span><strong>Datum:</strong>&nbsp;{date}</span><span><strong>Ort:</strong>&nbsp;{postal} {location}</span></p>
<p>{levels}</p>
{standards_note}{invariant_note}{warnings}
<h2>Raumliste und Heizlast</h2>
<div class="scroll rooms" tabindex="0" role="region" aria-label="Raumliste und Heizlast"><table><thead><tr><th>Ebene</th><th>Raum‑Nr.</th><th>Raumbezeichnung</th><th>Temperatur<br>°C</th><th>Länge<br>m</th><th>Breite<br>m</th><th>Fläche<br>m²</th><th>Höhe<br>m</th><th>Volumen<br>m³</th><th>Luftwechsel<br>1/h</th><th>Transmission<br>W</th><th>Lüftung<br>W</th><th>Heizlast<br>W</th><th>Heizlast<br>W/m²</th><th>Massenstrom<br>kg/h</th><th>Heizkörper<br>Anzahl</th></tr></thead><tbody>{row_html}</tbody></table></div>
<h2 class="ventile">Heizkörper und Ventilauslegung</h2>
<div class="scroll radiators" tabindex="0" role="region" aria-label="Heizkörper und Ventilauslegung">{radiator_html}</div>
{floor_html}
<footer>Erstellt mit DBR (DanBasic Rust). Unabhängiger Nachbau, kein Produkt von Danfoss. Die Projektdatei wurde nur gelesen.</footer>
</main></body></html>"#,
        project_name = project_name,
        outdoor = outdoor,
        n_rooms = n_rooms,
        total_q = total_q,
        total_tr = total_tr,
        total_v = total_v,
        n_rad = n_rad,
        n_floor = n_floor,
        building = building,
        date = date,
        postal = postal,
        location = location,
        levels = levels,
        invariant_note = invariant_note,
        warnings = warnings,
        radiator_html = radiator_html,
        floor_html = floor_html,
    )
}

pub fn write_html_report(project: &Project, path: &std::path::Path) -> Result<()> {
    write_output(path, html_report(project))
}

pub fn room_component_rows(room: &Room) -> Vec<Vec<String>> {
    (0..10)
        .map(|index| {
            vec![
                crate::model::COMPONENT_NAMES_DE[index].to_string(),
                format!("{:.2}", room.u_values[index]),
                format!("{:.2}", room.component_areas_m2[index]),
                format!("{:.2}", room.component_losses_w[index]),
            ]
        })
        .collect()
}
