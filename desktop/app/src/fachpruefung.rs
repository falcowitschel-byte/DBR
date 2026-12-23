//! Fachliche Beurteilung neben dem Zahlenvergleich.
//!
//! „Exakt" heißt in diesem Programm nur, dass DanBasic 8 denselben Wert
//! gespeichert hat. Das Original rechnet aber auch dann weiter, wenn ein
//! Heizkörper seine Last bei der gewählten Vorlauftemperatur nie erreicht
//! (Massenstrom aus der Ziellast) oder das Ventil zu klein ist (kv über den
//! Tabellenrand hinaus). Diese Fälle werden hier benannt. Die nachgebauten
//! Zahlen bleiben unverändert.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::catalog::VdiRadiatorRow;
use crate::model::{Project, Radiator, Room};
use crate::radiator::{
    H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K, OptimizedReturnRecompute, radiator_output_sum_w,
    recompute_optimized_return, stale_optimization_fields,
};
use crate::valve::{
    ERR_BELOW_LAST_ROW, ERR_FIRST_ROW_KV_TOO_LARGE, ValveForwardResult, ValveRow, load_v41d_family,
    recompute_forward_valve,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stufe {
    /// Wert darf nicht für eine Auslegung verwendet werden.
    Sperre,
    /// Ergebnis ist verwendbar, die Randbedingung aber zu klären.
    Hinweis,
    /// Mangels Daten nicht beurteilt. Gilt nie als bestanden.
    NichtGeprueft,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Befund {
    pub stufe: Stufe,
    pub code: &'static str,
    pub ort: String,
    pub text: String,
}

fn befund(stufe: Stufe, code: &'static str, ort: &str, text: String) -> Befund {
    Befund {
        stufe,
        code,
        ort: ort.to_owned(),
        text,
    }
}

/// Brauchbar nur ohne Sperre und ohne ungeprüfte Datensätze.
pub fn brauchbar(befunde: &[Befund]) -> bool {
    befunde.iter().all(|b| b.stufe == Stufe::Hinweis)
}

pub fn zeile(b: &Befund) -> String {
    let stufe = match b.stufe {
        Stufe::Sperre => "SPERRE",
        Stufe::Hinweis => "Hinweis",
        Stufe::NichtGeprueft => "NICHT GEPRÜFT",
    };
    format!("{stufe} · {} · {} · {}", b.ort, b.code, b.text)
}

/// Leistung bei unendlichem Massenstrom, also Rücklauf gleich Vorlauf.
pub fn thermal_limit_w(row: &VdiRadiatorRow, room: &Room, reference_output_w: f64) -> f64 {
    let excess = room.supply_temperature_c - room.indoor_temperature_c;
    if excess <= 0.0 {
        return 0.0;
    }
    reference_output_w
        * (excess / H1024_REFERENCE_MEAN_TEMPERATURE_DIFF_K).powf(row.heating_exponent)
}

/// Katalogzeile mit bekanntem Leistungsbezug und plausiblen Feldern.
pub fn catalog_row_problem(row: &VdiRadiatorRow) -> Option<String> {
    if !matches!(row.mode, 'M' | 'S' | 'A' | 'E') {
        return Some(format!(
            "Leistungsbezug {:?} der Katalogzeile {} ist unbekannt. Feldversatz im Stamm möglich.",
            row.mode, row.body_key
        ));
    }
    let positive = [row.norm_heat_output_w, row.heating_exponent];
    let not_negative = [row.blind_length_mm, row.blind_output_reduction_percent];
    if row.mode != 'E' && positive.iter().any(|v| !v.is_finite() || *v <= 0.0)
        // Längenfelder zählen nur bei Angabe je Meter oder je Glied. Eine negative
        // Differenzlänge ist bei Gliederheizkörpern üblich (155 Zeilen im Stamm).
        || matches!(row.mode, 'M' | 'S')
            && not_negative.iter().any(|v| !v.is_finite() || *v < 0.0)
        || row.mode == 'S' && row.section_length_mm <= 0.0
    {
        return Some(format!(
            "Leistungsfelder der Katalogzeile {} sind unvollständig oder negativ.",
            row.body_key
        ));
    }
    None
}

/// Prüft das Ergebnis der Rücklaufsuche. Die Suche tastet 0,1 K ab und endet
/// spätestens bei VL − 2,1 K oder Raum + 2 K. An beiden Enden passt der daraus
/// berechnete Massenstrom nicht mehr zur Leistung.
pub fn load_findings(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    result: &OptimizedReturnRecompute,
) -> Vec<Befund> {
    let target = result.target_output_w;
    if row.mode == 'E' || target <= 0.0 {
        return Vec::new();
    }
    let limit = thermal_limit_w(row, room, result.reference_output_w);
    let ret = result.computed_return_temperature_c;
    let mass = result.computed_mass_flow_kg_h;
    if target >= limit {
        return vec![befund(
            Stufe::Sperre,
            "LAST_UNERREICHBAR",
            &radiator.key,
            format!(
                "Verlangt sind {target:.0} W. Bei {:.1} °C Vorlauf liefert der Heizkörper auch mit beliebig viel Wasser höchstens {limit:.0} W. Die {mass:.1} kg/h sind keine Auslegung.",
                room.supply_temperature_c
            ),
        )];
    }
    if ret >= room.supply_temperature_c - 2.2 && target > result.base_output_w {
        return vec![befund(
            Stufe::Sperre,
            "SUCHGRENZE_OBEN",
            &radiator.key,
            format!(
                "Die Rücklaufsuche endet bei {ret:.1} °C. Für {target:.0} W wäre eine Spreizung unter 2,1 K nötig, die {mass:.1} kg/h reichen dafür nicht."
            ),
        )];
    }
    if ret <= room.indoor_temperature_c + 2.05 {
        return vec![befund(
            Stufe::Hinweis,
            "SUCHGRENZE_UNTEN",
            &radiator.key,
            format!(
                "Die Rücklaufsuche endet bei Raumtemperatur + 2 K. Der wirkliche Rücklauf liegt unter {ret:.1} °C, der Bedarf unter {mass:.1} kg/h."
            ),
        )];
    }
    Vec::new()
}

/// Meldungen des Originals zur Ventilwahl und die eingestellte Suchgrenze.
pub fn valve_findings(radiator: &Radiator, room: &Room, pass: &ValveForwardResult) -> Vec<Befund> {
    let optimized = pass.compared_return_temperature_c.is_some();
    // Maßgebend ist der letzte Pass. Der Basispass vor einer Optimierung ist Zwischenergebnis.
    let decisive = optimized || !room.radiator_optimization_enabled;
    let name = if optimized { "optimiert" } else { "Basis" };
    let s = &pass.selection;
    let mut out = Vec::new();
    if s.error_code == ERR_FIRST_ROW_KV_TOO_LARGE
        || s.control_deviation > pass.effective_search_limit + 1.0e-8
    {
        out.push(befund(
            if decisive { Stufe::Sperre } else { Stufe::Hinweis },
            "VENTIL_ZU_KLEIN",
            &radiator.key,
            format!(
                "{name}: benötigt kv {:.3}, dafür reicht keine Stellung innerhalb von {:.1} K. DanBasic rechnet mit {:.1} K Regelabweichung weiter.",
                pass.kv_required, pass.effective_search_limit, s.control_deviation
            ),
        ));
    }
    if s.error_code == ERR_BELOW_LAST_ROW && decisive {
        out.push(befund(
            Stufe::Hinweis,
            "KLEINSTE_VOREINSTELLUNG",
            &radiator.key,
            format!(
                "{name}: benötigt kv {:.4}, die kleinste Stellung hat kv {:.4}. Es fließt mehr Wasser als nötig.",
                pass.kv_required, s.kv
            ),
        ));
    }
    if s.pressure_limit_exceeded {
        out.push(befund(
            Stufe::Sperre,
            "VENTIL_DRUCKGRENZE",
            &radiator.key,
            format!(
                "{name}: Auslegungsdruck {:.0} mbar über der Grenze der Ventiltabelle.",
                pass.pressure_drop_kpa
            ),
        ));
    }
    if decisive {
        let expected = s.error_code == ERR_FIRST_ROW_KV_TOO_LARGE;
        if expected != radiator.valve_warning {
            out.push(befund(
                Stufe::Hinweis,
                "WARNKENNZEICHEN",
                &radiator.key,
                format!(
                    "Warnkennzeichen im Projekt {}, nach der Nachrechnung {}.",
                    if radiator.valve_warning {
                        "gesetzt"
                    } else {
                        "nicht gesetzt"
                    },
                    if expected {
                        "zu erwarten"
                    } else {
                        "nicht zu erwarten"
                    }
                ),
            ));
        }
    }
    out
}

/// Ventilfamilien nach dem im Heizkörperdatensatz gespeicherten Typ.
#[derive(Default)]
pub struct ValveFamilies(BTreeMap<String, Result<Vec<ValveRow>, String>>);

impl ValveFamilies {
    pub fn rows(&mut self, sta: &Path, radiator: &Radiator) -> Result<&[ValveRow], String> {
        let prefix = radiator
            .valve_family_prefix()
            .ok_or_else(|| "Ventiltyp im Projekt nicht lesbar".to_string())?;
        self.0
            .entry(prefix.clone())
            .or_insert_with(|| load_v41d_family(sta, &prefix).map_err(|e| format!("{e:#}")))
            .as_deref()
            .map_err(Clone::clone)
    }
}

/// Raumdeckung beim gespeicherten Temperaturpaar, Handvorgaben und Flächenkreise.
fn room_findings(project: &Project, index: usize, output_w: f64) -> Vec<Befund> {
    let room = &project.rooms[index];
    let load = room.radiator_load_w();
    let radiators = project.radiators_for_room(index).len();
    let circuits = project
        .floor_circuits
        .iter()
        .filter(|c| c.room_index == Some(index))
        .count();
    let mut out = Vec::new();
    if circuits > 0 {
        out.push(befund(
            Stufe::NichtGeprueft,
            "FLAECHENLEISTUNG",
            &room.key,
            format!(
                "{} · {circuits} Fußbodenkreis(e) ohne Leistungsangabe im Projekt.",
                room.name
            ),
        ));
    }
    if radiators == 0 {
        if circuits == 0 && load > 0.0 {
            out.push(befund(
                Stufe::Hinweis,
                "OHNE_HEIZFLAECHE",
                &room.key,
                format!(
                    "{} · {load:.0} W Heizlast, aber keine Heizfläche.",
                    room.name
                ),
            ));
        }
        return out;
    }
    if let Some(manual) = room.manual_radiator_load_w
        && manual < room.heating_load_w - 0.5
    {
        out.push(befund(
            Stufe::Hinweis,
            "HANDVORGABE",
            &room.key,
            format!(
                "{} · Gerechnet wird mit {manual:.0} W von Hand, die Raumheizlast beträgt {:.0} W.",
                room.name, room.heating_load_w
            ),
        ));
    }
    if output_w < load - 0.5 {
        out.push(befund(
            Stufe::Hinweis,
            "UNTERDECKUNG",
            &room.key,
            format!(
                "{} · Bei {:.0}/{:.0} °C liefern die Heizkörper {output_w:.0} von {load:.0} W. Nötig ist ein höherer Rücklauf, also mehr Wasser.",
                room.name, room.supply_temperature_c, room.return_temperature_c
            ),
        ));
    }
    out
}

/// Vollständige Beurteilung aller Heizkörper. Ohne `sta` entfällt die
/// Ventilprüfung und wird als nicht geprüft ausgewiesen.
pub fn project_findings(
    project: &Project,
    rows: &[VdiRadiatorRow],
    sta: Option<&Path>,
) -> Vec<Befund> {
    let mut out = Vec::new();
    let mut families = ValveFamilies::default();
    for index in 0..project.rooms.len() {
        let total = radiator_output_sum_w(project, index);
        out.extend(room_findings(project, index, total));
        check_room_radiators(project, rows, sta, &mut out, &mut families, index, total);
    }
    out
}

fn check_room_radiators(
    project: &Project,
    rows: &[VdiRadiatorRow],
    sta: Option<&Path>,
    out: &mut Vec<Befund>,
    families: &mut ValveFamilies,
    index: usize,
    total: f64,
) {
    let room = &project.rooms[index];
    for radiator in project.radiators_for_room(index) {
        let open = |text: String| befund(Stufe::NichtGeprueft, "OFFEN", &radiator.key, text);
        if !room.radiator_optimization_enabled && stale_optimization_fields(radiator) {
            out.push(befund(
                    Stufe::Sperre,
                    "VERALTET",
                    &radiator.key,
                    "Optimierung ist im Raum abgeschaltet, im Datensatz stehen aber noch optimierte Werte.".into(),
                ));
        }
        let mut matching = rows.iter().filter(|row| row.matches_radiator(radiator));
        let Some(row) = matching.next() else {
            out.push(open("Heizkörper im Katalog nicht gefunden.".into()));
            continue;
        };
        if matching.next().is_some() {
            out.push(open(
                "Mehrere Katalogzeilen passen zu Typ und Maßen.".into(),
            ));
            continue;
        }
        if let Some(problem) = catalog_row_problem(row) {
            out.push(befund(
                Stufe::Sperre,
                "KATALOG_DEFEKT",
                &radiator.key,
                problem,
            ));
            continue;
        }
        check_radiator_output(out, room, total, radiator, open, row);
        let Some(sta) = sta else {
            out.push(open("Ventil nicht geprüft, Armaturenstamm fehlt.".into()));
            continue;
        };
        check_valve_family(out, families, room, total, radiator, row, sta);
    }
}

fn check_radiator_output(
    out: &mut Vec<Befund>,
    room: &Room,
    total: f64,
    radiator: &Radiator,
    open: impl Fn(String) -> Befund,
    row: &VdiRadiatorRow,
) {
    if room.radiator_optimization_enabled {
        match recompute_optimized_return(row, radiator, room, total) {
            Some(result) => {
                if !result.base_output_exact
                    || !result.return_temperature_exact
                    || !result.mass_flow_exact
                {
                    out.push(befund(
                        Stufe::Sperre,
                        "ABWEICHUNG",
                        &radiator.key,
                        format!(
                            "Gespeichert {:.0} W, {:.1} °C, {:.1} kg/h. Nachgerechnet {:.0} W, {:.1} °C, {:.1} kg/h.",
                            radiator.output_w,
                            radiator.return_temperature_optimized_c,
                            radiator.mass_flow_optimized_kg_h,
                            result.base_output_w,
                            result.computed_return_temperature_c,
                            result.computed_mass_flow_kg_h
                        ),
                    ));
                }
                out.extend(load_findings(row, radiator, room, &result));
            }
            None => out.push(open("Rücklauf ist nicht berechenbar.".into())),
        }
    }
}

fn check_valve_family(
    out: &mut Vec<Befund>,
    families: &mut ValveFamilies,
    room: &Room,
    total: f64,
    radiator: &Radiator,
    row: &VdiRadiatorRow,
    sta: &Path,
) {
    let open = |text: String| befund(Stufe::NichtGeprueft, "OFFEN", &radiator.key, text);
    match families.rows(sta, radiator) {
        Err(reason) => out.push(open(format!("Ventil nicht geprüft. {reason}."))),
        Ok(valve_rows) => {
            for optimized in [false, true] {
                if optimized && !room.radiator_optimization_enabled {
                    continue;
                }
                match recompute_forward_valve(row, radiator, room, total, valve_rows, optimized) {
                    Ok(pass) => out.extend(valve_findings(radiator, room, &pass)),
                    Err(reason) => out.push(open(reason)),
                }
            }
        }
    }
}
