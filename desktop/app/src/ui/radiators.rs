//! Reiter Heizkörper: Befunde in Sätzen, Tabelle, Nachrechnung zum Aufklappen.

use eframe::egui::Ui;

use super::DbrApp;
use super::status::{Assessment, Message, Place, Status, explain};
use super::theme::colors;
use super::widgets::{
    Cell, Column, Pairs, decimal_commas, detail_pairs, heading, load_bars, number, number_column,
    pair, quiet, table, technical_details, text_column,
};
use crate::catalog::VdiRadiatorRow;
use crate::fachpruefung::{
    Stufe, catalog_row_problem, load_findings, thermal_limit_w, valve_findings, zeile,
};
use crate::hk_collection::{
    H1024HkCatalogEntry, H1024HkCollection, H1024HkCollectionInput, H1024HkNachrechnenInput,
    H1024HkNachrechnenResult, h1024_get_hk_collection, h1024_hk_nachrechnen,
};
use crate::model::{Project, Radiator, Room};
use crate::radiator::{
    OptimizedReturnRecompute, base_mass_flow_mismatches, h1024_mean_temperature_difference_k,
    optimized_mass_flow_mismatches, radiator_output_sum_w, recompute_optimized_return,
    recovered_base_mass_flow_kg_h, recovered_optimized_mass_flow_kg_h, volume_flow_mismatches,
};
use crate::valve::{ValveForwardResult, ValveRow, ValveSelection, recompute_forward_valve};

/// Voreinstellung in deutscher Schreibweise, maßgebend ist der optimierte Wert.
pub fn preset(radiator: &Radiator) -> String {
    decimal_commas(
        radiator
            .preset_with_heating_load
            .as_deref()
            .unwrap_or_else(|| radiator.preset_without_heating_load_suffix()),
    )
}

pub fn dimensions(radiator: &Radiator) -> String {
    format!(
        "{:.0} × {:.0} × {:.0} mm",
        radiator.height_mm, radiator.thickness_mm, radiator.length_mm
    )
}

impl DbrApp {
    pub(super) fn radiators_tab(&self, ui: &mut Ui, project: &Project, room: &Room) {
        let index = self.selected_room;
        let radiators = project.radiators_for_room(index);
        let total = radiator_output_sum_w(project, index);
        let circuits = project.floor_circuits_for_room(index).len();
        if radiators.is_empty() {
            no_radiators(ui, circuits);
            return;
        }
        let checks: Vec<RadiatorCheck<'_>> = radiators
            .iter()
            .map(|radiator| self.check_radiator(room, radiator, total))
            .collect();
        self.overall_message(project, room)
            .into_iter()
            .for_each(|m| m.show(ui));
        if let Some(manual) = room.manual_radiator_load_w {
            manual_message(manual, room.heating_load_w).show(ui);
        }
        let mut blocked = vec![false; radiators.len()];
        for finding in self.assessment().for_reader(project, index) {
            let position = radiators.iter().position(|r| r.key == finding.ort);
            let place = Place {
                room,
                radiator: position.map(|position| radiators[position]),
                load: position.and_then(|position| checks[position].load(room)),
                circuits,
                numbered: position.filter(|_| radiators.len() > 1).map(|p| p + 1),
            };
            explain(finding, &place).show(ui);
            if finding.code == "LAST_UNERREICHBAR"
                && let Some((required, possible)) = place.load
            {
                load_bars(ui, required, possible);
            }
            if let Some(position) = position {
                blocked[position] |= finding.stufe == Stufe::Sperre;
            }
        }
        radiator_table(ui, room, &radiators, &blocked);
        technical_details(ui, "heizkoerper-technik", |ui| {
            for finding in self.assessment().of_room(project, index) {
                quiet(ui, decimal_commas(&zeile(finding)));
            }
            for (position, (radiator, check)) in radiators.iter().zip(&checks).enumerate() {
                heading(
                    ui,
                    &format!("Heizkörper {} · {}", position + 1, radiator.key),
                );
                self.radiator_details(ui, room, radiator, total, check);
            }
        });
    }

    /// Satz zum ganzen Raum, wenn er versorgt oder gar nicht beurteilt ist.
    fn overall_message(&self, project: &Project, room: &Room) -> Option<Message> {
        let assessment = self.assessment();
        match assessment {
            Assessment::Outdated => Some(Message::new(
                Some(Status::Open),
                "Auslegung veraltet.",
                "Leistung, Massenstrom und Einstellung gehören zur früheren Heizlast. Neu auslegen lässt sich das Projekt in DanBasic.",
            )),
            Assessment::NoCatalog => Some(Message::new(
                Some(Status::Open),
                "Nicht beurteilt.",
                "Ohne die Kataloge zeigt DBR nur die gespeicherten Werte.",
            )),
            Assessment::Current(_) => {
                let covered =
                    assessment.room_status(project, self.selected_room) == Status::Covered;
                let (title, text) = if room.manual_radiator_load_w.is_some() {
                    (
                        "Heizkörper für die Vorgabe ausreichend.",
                        "Leistung und Ventileinstellung decken die vorgegebene Last.",
                    )
                } else {
                    (
                        "Heizkörper ausreichend.",
                        "Leistung und Ventileinstellung decken die Raumheizlast.",
                    )
                };
                covered.then(|| Message::new(Some(Status::Covered), title, text))
            }
        }
    }

    fn check_radiator(
        &self,
        room: &Room,
        radiator: &Radiator,
        total_output: f64,
    ) -> RadiatorCheck<'_> {
        let row = self
            .catalogs
            .as_ref()
            .and_then(|catalogs| unique_catalog_row(&catalogs.rows, radiator));
        let family = radiator
            .valve_family_prefix()
            .and_then(|prefix| self.valve_families.get(&prefix));
        RadiatorCheck {
            row,
            optimized: row
                .filter(|_| room.radiator_optimization_enabled)
                .and_then(|row| recompute_optimized_return(row, radiator, room, total_output)),
            valves: row.zip(family).map(|(row, family)| {
                let rows = family.as_deref().map_err(Clone::clone)?;
                ValvePasses::compute(row, radiator, room, total_output, rows)
            }),
            hk: row.and_then(|row| recompute_hk(row, radiator, room, total_output)),
        }
    }

    fn radiator_details(
        &self,
        ui: &mut Ui,
        room: &Room,
        radiator: &Radiator,
        total: f64,
        check: &RadiatorCheck<'_>,
    ) {
        // Unveraltete Befunde stehen schon oben, hier zählt nur der neue Stand.
        if self.recalculated {
            for finding in check.findings(radiator, room) {
                quiet(ui, decimal_commas(&finding));
            }
        }
        let mut values = stored_values(radiator);
        values.extend(hydraulic_values(room, radiator, total));
        if room.radiator_optimization_enabled {
            values.extend(optimized_return_values(check.optimized.as_ref()));
        }
        match &check.valves {
            Some(Ok(passes)) => values.extend(passes.values(radiator)),
            _ => values.push(pair(
                "Ventil nachgerechnet",
                self.valve_gap(radiator, check),
            )),
        }
        if let Some((collection, hk)) = &check.hk {
            values.extend(hk_values(room, radiator, collection, hk));
        }
        detail_pairs(ui, values);
        if !room.radiator_optimization_enabled {
            quiet(
                ui,
                "Die Optimierung ist im Raum abgeschaltet (FB7[1056] = 0). Optimierter Rücklauf, Massenstrom, kv, Regelabweichung und Einstellung müssen dann null sein und werden nicht nachgerechnet.",
            );
        }
    }

    /// Warum es keine Ventilrechnung gibt.
    fn valve_gap(&self, radiator: &Radiator, check: &RadiatorCheck<'_>) -> String {
        match &check.valves {
            Some(Err(error)) => format!("nicht berechenbar: {error}"),
            _ if self.catalogs.is_none() => "nicht berechenbar, Kataloge fehlen".to_owned(),
            _ if check.row.is_none() => NO_CATALOG_ROW.to_owned(),
            _ => format!("Ventiltyp {:?} nicht lesbar", radiator.valve_key),
        }
    }
}

fn manual_message(manual: f64, load: f64) -> Message {
    let mut text = format!(
        "Gerechnet wird mit {} W, die Raumheizlast beträgt {} W.",
        number(manual, 0),
        number(load, 0)
    );
    if manual < load - 0.5 {
        text.push_str(" Das ist weniger als nötig.");
    }
    Message::new(None, "Heizkörperlast von Hand vorgegeben.", text)
}

const NO_CATALOG_ROW: &str = "nicht berechenbar (Katalogzeile fehlt oder mehrdeutig)";

fn no_radiators(ui: &mut Ui, circuits: usize) {
    if circuits > 0 {
        quiet(
            ui,
            "Kein Heizkörper. Dieser Raum wird über den Fußboden beheizt, siehe Reiter Fußbodenheizung.",
        );
    } else {
        quiet(
            ui,
            "Kein Heizkörper und kein Fußbodenkreis. Heizflächen lassen sich in DanBasic anlegen, danach die Datei hier neu öffnen.",
        );
    }
}

/// Optimierter Rücklauf, ohne Optimierung der des Raums.
fn return_temperature(room: &Room, radiator: &Radiator) -> f64 {
    let optimized = radiator.return_temperature_optimized_c;
    if optimized > 0.0 {
        optimized
    } else {
        room.return_temperature_c
    }
}

fn radiator_table(ui: &mut Ui, room: &Room, radiators: &[&Radiator], blocked: &[bool]) {
    let several = radiators.len() > 1;
    let alarm = colors(ui).blocked;
    let mut columns: Vec<Column<'_>> = vec![
        text_column("Typ", 1.0),
        text_column("Höhe × Tiefe × Länge", 1.8),
        number_column("Leistung", 1.0),
        number_column("Massenstrom", 1.1),
        number_column("Rücklauf", 1.0),
        number_column("Einstellung", 1.1),
    ];
    if several {
        columns.insert(0, text_column("Nr.", 0.4));
    }
    let rows = radiators
        .iter()
        .zip(blocked)
        .enumerate()
        .map(|(position, (radiator, blocked))| {
            let mut row: Vec<Cell> = vec![
                radiator.construction_type_code.clone().into(),
                dimensions(radiator).into(),
                format!("{} W", number(radiator.output_w, 0)).into(),
                Cell {
                    text: format!("{} kg/h", number(radiator.effective_mass_flow_kg_h(), 1)),
                    color: blocked.then_some(alarm),
                },
                format!("{} °C", number(return_temperature(room, radiator), 1)).into(),
                preset(radiator).into(),
            ];
            if several {
                row.insert(0, (position + 1).to_string().into());
            }
            row
        })
        .collect();
    let width = ui.available_width();
    table(ui, &columns, width, rows);
}

/// Nachrechnung eines Heizkörpers mit den geladenen Katalogen.
struct RadiatorCheck<'a> {
    /// Nur bei genau einer passenden Katalogzeile.
    row: Option<&'a VdiRadiatorRow>,
    optimized: Option<OptimizedReturnRecompute>,
    valves: Option<Result<ValvePasses, String>>,
    hk: Option<(H1024HkCollection, H1024HkNachrechnenResult)>,
}

impl RadiatorCheck<'_> {
    /// Erforderliche Leistung und Grenze bei beliebigem Massenstrom.
    fn load(&self, room: &Room) -> Option<(f64, f64)> {
        let result = self.optimized?;
        let limit = thermal_limit_w(self.row?, room, result.reference_output_w);
        Some((result.target_output_w, limit))
    }

    fn findings(&self, radiator: &Radiator, room: &Room) -> Vec<String> {
        let mut findings = Vec::new();
        if let Some(row) = self.row {
            findings.extend(catalog_row_problem(row));
            if let Some(result) = &self.optimized {
                findings.extend(load_findings(row, radiator, room, result).iter().map(zeile));
            }
        }
        if let Some(Ok(passes)) = &self.valves {
            for pass in std::iter::once(&passes.base).chain(&passes.optimized) {
                findings.extend(valve_findings(radiator, room, pass).iter().map(zeile));
            }
        }
        findings
    }
}

/// Basispass und, falls im Raum eingeschaltet, optimierter Pass.
struct ValvePasses {
    base: ValveForwardResult,
    optimized: Option<ValveForwardResult>,
}

impl ValvePasses {
    fn compute(
        row: &VdiRadiatorRow,
        radiator: &Radiator,
        room: &Room,
        total_output: f64,
        valve_rows: &[ValveRow],
    ) -> Result<Self, String> {
        let pass = |optimized| {
            recompute_forward_valve(row, radiator, room, total_output, valve_rows, optimized)
        };
        Ok(Self {
            base: pass(false)?,
            optimized: room
                .radiator_optimization_enabled
                .then(|| pass(true))
                .transpose()?,
        })
    }

    fn values(&self, radiator: &Radiator) -> Pairs {
        let base = &self.base.selection;
        let mut values = vec![valve_pass_value(
            "Ventil nachgerechnet, Basis",
            base,
            base.kv == radiator.kv_without_heating_load
                && base.control_deviation == radiator.control_deviation_without_heating_load_k
                && base.preset_suffix == radiator.preset_without_heating_load_suffix(),
        )];
        if let Some(pass) = &self.optimized {
            let optimized = &pass.selection;
            values.push(valve_pass_value(
                "Ventil nachgerechnet, optimiert",
                optimized,
                optimized.kv == radiator.kv_optimized
                    && optimized.control_deviation == radiator.control_deviation_optimized_k
                    && radiator.preset_with_heating_load.as_deref()
                        == Some(optimized.preset_suffix.as_str()),
            ));
        }
        values
    }
}

fn exact_word(exact: bool) -> &'static str {
    if exact { "exakt" } else { "weicht ab" }
}

fn valve_pass_value(key: &str, selection: &ValveSelection, exact: bool) -> (String, String) {
    pair(
        key,
        format!(
            "kv {} · {} K · {} · {}",
            number(selection.kv, 3),
            number(selection.control_deviation, 1),
            decimal_commas(&selection.preset_suffix),
            exact_word(exact)
        ),
    )
}

pub fn unique_catalog_row<'a>(
    rows: &'a [VdiRadiatorRow],
    radiator: &Radiator,
) -> Option<&'a VdiRadiatorRow> {
    let mut matching = rows.iter().filter(|row| row.matches_radiator(radiator));
    matching.next().filter(|_| matching.next().is_none())
}

fn recompute_hk(
    row: &VdiRadiatorRow,
    radiator: &Radiator,
    room: &Room,
    total_output: f64,
) -> Option<(H1024HkCollection, H1024HkNachrechnenResult)> {
    let target = if total_output > 0.0 {
        room.radiator_load_w() * radiator.output_w / total_output
    } else {
        0.0
    };
    let entry = H1024HkCatalogEntry {
        norm_heat_output_w: row.norm_heat_output_w,
        heating_exponent: row.heating_exponent,
        second_reference_w: 0.0,
        second_exponent_a520: 0.0,
        override_heating_w: 0.0,
        override_second_w: 0.0,
    };
    let collection = h1024_get_hk_collection(&H1024HkCollectionInput {
        mode: row.mode,
        radiator_length_mm: radiator.length_mm,
        section_length_mm: row.section_length_mm,
        differential_length_mm: row.differential_length_mm,
        blind_length_mm: row.blind_length_mm,
        blind_output_reduction_percent: row.blind_output_reduction_percent,
        flow_c: room.supply_temperature_c,
        return_c: room.return_temperature_c,
        room_c: room.indoor_temperature_c,
        second_flow_c: 0.0,
        second_return_c: 0.0,
        second_room_c: 0.0,
        target_heating_w: target,
        target_second_w: 0.0,
        deduction_percent: 0.0,
        alternate_reference: false,
        heating_count: 1,
        second_count: 1,
        first_valid_heating: 0,
        first_valid_second: 0,
        entries: &[entry],
        second_entries: None,
    })?;
    let hk = h1024_hk_nachrechnen(&H1024HkNachrechnenInput {
        collection: &collection,
        target_heating_w: target,
        flow_c: room.supply_temperature_c,
        return_c: room.return_temperature_c,
        room_c: room.indoor_temperature_c,
        mode: row.mode,
        deduction_percent: 0.0,
        alternate_flag: false,
        limit_flag_input: false,
        d0: 0.0,
        p160: radiator.length_mm,
        p158: radiator.height_mm,
        auxiliary_enabled: false,
        auxiliary_b8: 0.0,
        auxiliary_b0: 0.0,
        auxiliary_c0: 0.0,
    })?;
    Some((collection, hk))
}

fn kelvin(value: f64) -> String {
    format!("{} K", number(value, 1))
}

fn water(value: f64) -> String {
    format!("{} kg/h", number(value, 1))
}

fn stored_values(radiator: &Radiator) -> Pairs {
    let kv = |value| format!("{} m³/h", number(value, 3));
    let volume = |value| format!("{} l/h", number(value, 2));
    vec![
        pair("Leistung", format!("{} W", number(radiator.output_w, 0))),
        pair(
            "Faktor Überdimensionierung",
            number(radiator.oversizing_factor, 3),
        ),
        pair("Ventiltyp", radiator.valve_key.clone()),
        pair("Massenstrom, Basis", water(radiator.mass_flow_kg_h)),
        pair(
            "Massenstrom, optimiert",
            water(radiator.mass_flow_optimized_kg_h),
        ),
        pair("Volumenstrom, Basis", volume(radiator.volume_flow_l_per_h)),
        pair(
            "Volumenstrom, optimiert",
            volume(radiator.volume_flow_optimized_l_per_h),
        ),
        pair(
            "Dichte (HKD[112])",
            format!("{} kg/m³", number(radiator.density_kg_per_m3, 1)),
        ),
        pair("kv, Basis", kv(radiator.kv_without_heating_load)),
        pair("kv, optimiert", kv(radiator.kv_optimized)),
        pair(
            "Regelabweichung, Basis",
            kelvin(radiator.control_deviation_without_heating_load_k),
        ),
        pair(
            "Regelabweichung, optimiert",
            kelvin(radiator.control_deviation_optimized_k),
        ),
        pair(
            "Einstellung, Basis",
            decimal_commas(radiator.preset_without_heating_load_suffix()),
        ),
        pair(
            "Einstellung, optimiert",
            decimal_commas(radiator.preset_with_heating_load.as_deref().unwrap_or("–")),
        ),
        pair(
            "Rücklauf, optimiert",
            format!("{} °C", number(radiator.return_temperature_optimized_c, 1)),
        ),
    ]
}

fn hydraulic_values(room: &Room, radiator: &Radiator, total_output: f64) -> Pairs {
    let spread = (room.supply_temperature_c - room.return_temperature_c).abs();
    let mut values = Pairs::new();
    if let Some(value) = recovered_base_mass_flow_kg_h(radiator.output_w, spread) {
        values.push(pair(
            "Massenstrom = Leistung / (Spreizung × 1,164)",
            water(value),
        ));
    }
    if radiator.mass_flow_optimized_kg_h <= 0.0 {
        return values;
    }
    let back = radiator.return_temperature_optimized_c;
    let optimized = recovered_optimized_mass_flow_kg_h(
        room.radiator_load_w(),
        radiator.output_w,
        total_output,
        room.supply_temperature_c,
        back,
    );
    if let Some(value) = optimized {
        values.push(pair(
            "Massenstrom = Lastanteil / (optimierte Spreizung × 1,164)",
            water(value),
        ));
    }
    let mean = h1024_mean_temperature_difference_k(
        room.supply_temperature_c,
        back,
        room.indoor_temperature_c,
    );
    if let Some(value) = mean {
        values.push(pair(
            "Mittlere logarithmische Übertemperatur",
            format!("{} K", number(value, 3)),
        ));
    }
    values
}

fn optimized_return_values(result: Option<&OptimizedReturnRecompute>) -> Pairs {
    let key = "Rücklauf nachgerechnet";
    let Some(result) = result else {
        return vec![pair(key, NO_CATALOG_ROW)];
    };
    vec![
        pair(
            key,
            format!(
                "{} °C · {}",
                number(result.computed_return_temperature_c, 3),
                exact_word(result.return_temperature_exact)
            ),
        ),
        pair(
            "Optimierter Massenstrom nachgerechnet",
            format!(
                "{} · {}",
                water(result.computed_mass_flow_kg_h),
                exact_word(result.mass_flow_exact)
            ),
        ),
    ]
}

fn hk_values(
    room: &Room,
    radiator: &Radiator,
    collection: &H1024HkCollection,
    hk: &H1024HkNachrechnenResult,
) -> Pairs {
    let optimized = if room.radiator_optimization_enabled {
        format!(
            "{} °C · {} · {}",
            number(hk.optimized_return_c, 1),
            water(hk.optimized_mass_flow_kg_h),
            exact_word(
                hk.optimized_return_c == radiator.return_temperature_optimized_c
                    && hk.optimized_mass_flow_kg_h == radiator.mass_flow_optimized_kg_h
            )
        )
    } else {
        "kein zweiter Durchgang gespeichert".to_owned()
    };
    vec![
        pair(
            "Katalogrechnung H1024, Basis",
            format!(
                "{} W · {} K · {}",
                number(hk.base_output_w, 0),
                number(hk.mean_temperature_difference_k, 3),
                exact_word(hk.base_output_w == radiator.output_w)
            ),
        ),
        pair("Katalogrechnung H1024, optimiert", optimized),
        pair(
            "Katalogeinträge H1024",
            format!(
                "{} · Exponent {} · zweiter {}",
                collection.heating_count,
                number(collection.scalar_heating_exponent_last, 3),
                number(collection.scalar_second_exponent_last, 1)
            ),
        ),
    ]
}

/// Eine Zeile je Rechenregel: gilt überall oder Liste der Ausreißer.
pub fn rule(ui: &mut Ui, mismatches: &[String], name: &str, exact: String) {
    if mismatches.is_empty() {
        quiet(ui, exact);
    } else {
        Message::new(
            Some(Status::Open),
            &format!("{name}: {} Abweichungen.", mismatches.len()),
            decimal_commas(&mismatches.join("; ")),
        )
        .show(ui);
    }
}

/// Rechenregeln, die über alle Heizkörper des Projekts gelten müssen.
pub fn radiator_rules(ui: &mut Ui, project: &Project) {
    let count = project.radiators.len();
    rule(
        ui,
        &volume_flow_mismatches(project),
        "Volumenstrom",
        format!("Volumenstrom = Massenstrom × 1000 / Dichte gilt bei allen {count} Heizkörpern."),
    );
    rule(
        ui,
        &base_mass_flow_mismatches(project),
        "Massenstrom, Basis",
        format!("Massenstrom = Leistung / (Spreizung × 1,164) gilt bei allen {count} Heizkörpern."),
    );
    let positive = project
        .radiators
        .iter()
        .filter(|radiator| radiator.mass_flow_optimized_kg_h > 0.0)
        .count();
    rule(
        ui,
        &optimized_mass_flow_mismatches(project),
        "Massenstrom, optimiert",
        format!(
            "Optimierter Massenstrom = Lastanteil / (optimierte Spreizung × 1,164) gilt bei {positive} Heizkörpern, {} haben keinen optimierten Wert.",
            count - positive
        ),
    );
}
