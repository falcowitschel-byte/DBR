//! Reiter Temperaturen: Temperaturpaar des Raums und Vergleich aller Räume.

use std::path::Path;

use eframe::egui::Ui;

use super::DbrApp;
use super::rooms::short_name;
use super::status::{Message, Status};
use super::widgets::{
    Pairs, decimal_commas, heading, number, number_column, pair, pairs, quiet, table,
    technical_details, text_column,
};
use crate::model::{Project, Room};
use crate::radiator::{oversizing_mismatches, recomputed_oversizing_factor};
use crate::temperature::{
    TemperatureProjectEvaluation, TemperatureRoomEvaluation, TemperatureSettings,
    evaluate_temperature_project, load_temperature_settings,
};

fn celsius(value: f64) -> String {
    format!("{} °C", number(value, 1))
}

fn both(flow: f64, back: f64) -> String {
    format!("{} / {}", number(flow, 1), number(back, 1))
}

/// Raum mit Heizkörpern, der den höchsten Vorlauf braucht.
fn critical<'a>(
    project: &Project,
    batch: &'a TemperatureProjectEvaluation,
) -> Option<&'a TemperatureRoomEvaluation> {
    batch
        .rooms
        .iter()
        .filter(|room| !project.radiators_for_room(room.room_index).is_empty())
        .max_by(|a, b| {
            a.computed_individual_flow_temperature_c
                .total_cmp(&b.computed_individual_flow_temperature_c)
        })
}

type Evaluation = (TemperatureSettings, TemperatureProjectEvaluation);

impl DbrApp {
    pub(super) fn temperature_tab(&self, ui: &mut Ui, project: &Project, room: &Room) {
        let result = self.evaluate_temperatures(project);
        match &result {
            Ok(evaluation) => temperature_message(project, evaluation),
            Err(message) => Message::new(
                Some(Status::Open),
                "Temperaturen nicht geprüft.",
                message.clone(),
            ),
        }
        .show(ui);
        let mut values = vec![
            pair("Vorlauf", celsius(room.supply_temperature_c)),
            pair("Rücklauf im Projekt", celsius(room.return_temperature_c)),
        ];
        values.extend(optimized_returns(project, self.selected_room));
        if let Some(factor) = recomputed_oversizing_factor(project, self.selected_room) {
            values.push(pair("Heizkörperleistung zu Raumlast", number(factor, 2)));
        }
        let own = result
            .as_ref()
            .ok()
            .filter(|(settings, _)| settings.enabled)
            .and_then(|(_, batch)| batch.rooms.get(self.selected_room))
            .filter(|_| !project.radiators_for_room(self.selected_room).is_empty());
        if let Some(own) = own {
            values.push(pair(
                "Dieser Raum allein käme aus mit",
                format!(
                    "{} °C",
                    both(
                        own.computed_individual_flow_temperature_c,
                        own.computed_individual_return_temperature_c
                    )
                ),
            ));
        }
        pairs(ui, values);
        technical_details(ui, "temperatur-technik", |ui| {
            factors(ui, project);
            if let Ok(evaluation) = &result {
                all_optima(ui, evaluation);
            }
        });
    }

    fn evaluate_temperatures(&self, project: &Project) -> Result<Evaluation, String> {
        let catalogs = self
            .catalogs
            .as_ref()
            .ok_or("Dafür fehlen die Kataloge von DanBasic 8.")?;
        let settings = load_temperature_settings(Path::new(&project.source_path))
            .map_err(|_| "Die Projektdatei ist nicht mehr lesbar. Bitte neu öffnen.")?;
        let batch = evaluate_temperature_project(project, &catalogs.rows, settings)
            .map_err(|_| "Für mindestens einen Heizkörper fehlt ein eindeutiger Katalogeintrag.")?;
        Ok((settings, batch))
    }
}

fn optimized_returns(project: &Project, index: usize) -> Pairs {
    let radiators = project.radiators_for_room(index);
    let several = radiators.len() > 1;
    radiators
        .iter()
        .enumerate()
        .filter(|(_, radiator)| radiator.return_temperature_optimized_c > 0.0)
        .map(|(position, radiator)| {
            let key = if several {
                format!("Rücklauf optimiert, Heizkörper {}", position + 1)
            } else {
                "Rücklauf optimiert".to_owned()
            };
            (key, celsius(radiator.return_temperature_optimized_c))
        })
        .collect()
}

fn temperature_message(project: &Project, (settings, batch): &Evaluation) -> Message {
    if !settings.enabled {
        return if batch.globally_applicable {
            Message::new(
                None,
                "Temperaturoptimierung ist ausgeschaltet.",
                "Alle Räume behalten das Temperaturpaar aus DanBasic.",
            )
        } else {
            Message::new(
                Some(Status::Open),
                "Temperaturen passen nicht zusammen.",
                "Die Temperaturoptimierung ist ausgeschaltet, trotzdem weicht mindestens ein Raum von seinem Ausgangspaar ab.",
            )
        };
    }
    let Some(critical) = critical(project, batch) else {
        return Message::new(
            None,
            "Keine Heizkörper im Projekt.",
            "Für Fußbodenkreise optimiert DanBasic die Temperaturen nicht.",
        );
    };
    let name = &project.rooms[critical.room_index];
    let need = format!(
        "Den höchsten Vorlauf braucht „{}“ mit {} °C.",
        short_name(name),
        number(critical.computed_individual_flow_temperature_c, 1)
    );
    if batch.globally_applicable {
        Message::new(
            Some(Status::Covered),
            "Temperaturen reichen für alle Räume.",
            need,
        )
    } else if batch.stored_active_pair_uniform {
        Message::new(
            Some(Status::Open),
            "Vorlauf passt nicht.",
            format!(
                "{need} Gespeichert sind {} °C für alle Räume.",
                number(critical.stored_active_flow_temperature_c, 1)
            ),
        )
    } else {
        Message::new(
            Some(Status::Open),
            "Räume haben verschiedene Temperaturpaare.",
            need,
        )
    }
}

fn factors(ui: &mut Ui, project: &Project) {
    heading(ui, "Faktor Überdimensionierung");
    quiet(
        ui,
        "Summe der Heizkörperleistungen geteilt durch die maßgebende Heizkörperlast (Vorgabe von Hand oder Raumheizlast).",
    );
    let rows = project
        .radiators
        .iter()
        .filter_map(|radiator| radiator.room_index.map(|index| (radiator, index)))
        .filter_map(|(radiator, index)| {
            project.rooms.get(index).map(|room| (radiator, index, room))
        })
        .map(|(radiator, index, room)| {
            let factor = recomputed_oversizing_factor(project, index);
            vec![
                room.room_no.clone().into(),
                room.name.clone().into(),
                radiator.sequence.to_string().into(),
                number(radiator.oversizing_factor, 3).into(),
                factor
                    .map_or_else(|| "–".to_owned(), |f| number(f, 3))
                    .into(),
            ]
        })
        .collect();
    let columns = [
        text_column("Raum", 0.7),
        text_column("Bezeichnung", 2.4),
        number_column("Nr.", 0.5),
        number_column("Gespeichert", 1.1),
        number_column("Nachgerechnet", 1.2),
    ];
    let width = ui.available_width().min(820.0);
    table(ui, &columns, width, rows);
    let mismatches = oversizing_mismatches(project);
    if !mismatches.is_empty() {
        quiet(
            ui,
            format!(
                "{} Faktoren sind veraltet, zum Beispiel nach einer Heizlaständerung: {}",
                mismatches.len(),
                decimal_commas(&mismatches.join("; "))
            ),
        );
    }
}

fn all_optima(ui: &mut Ui, (settings, batch): &Evaluation) {
    heading(ui, "Temperaturpaare aller Räume");
    quiet(
        ui,
        format!(
            "Einstellung im Projekt (AGD): kleinster Rücklauf {} °C, Spreizung {} K, Erzeuger {}, maximale Optimierung {}, Temperaturoptimierung {}.",
            number(settings.min_return_temperature_c, 1),
            number(settings.spread_k, 1),
            settings.generator_kind,
            if settings.max_optimization {
                "an"
            } else {
                "aus"
            },
            if settings.enabled { "an" } else { "aus" }
        ),
    );
    if settings.enabled && settings.spread_k <= 0.0 {
        quiet(
            ui,
            "Spreizung null: Dafür gibt es keine gespeicherte Vergleichsrechnung aus DanBasic, der Rechenweg ist abgeleitet.",
        );
    }
    let rows = batch
        .rooms
        .iter()
        .map(|room| {
            vec![
                room.room_name.clone().into(),
                number(room.heating_load_w, 0).into(),
                both(
                    room.starting_prior_flow_temperature_c,
                    room.starting_prior_return_temperature_c,
                )
                .into(),
                both(
                    room.computed_individual_flow_temperature_c,
                    room.computed_individual_return_temperature_c,
                )
                .into(),
                both(
                    room.stored_active_flow_temperature_c,
                    room.stored_active_return_temperature_c,
                )
                .into(),
                if room.matches_stored_active {
                    "ja"
                } else {
                    "nein"
                }
                .into(),
                room.output_evaluations.to_string().into(),
            ]
        })
        .collect();
    let columns = [
        text_column("Raum", 1.8),
        number_column("Last W", 0.8),
        number_column("Vorher °C", 1.2),
        number_column("Eigenes Optimum °C", 1.2),
        number_column("Gespeichert °C", 1.2),
        number_column("Gleich", 0.8),
        number_column("Schritte", 0.8),
    ];
    let width = ui.available_width().min(1040.0);
    table(ui, &columns, width, rows);
    quiet(
        ui,
        format!(
            "{} von {} Räumen treffen das gespeicherte Paar. {}",
            batch.matching_individual_room_count,
            batch.rooms.len(),
            decimal_commas(&batch.mismatches.join("; "))
        ),
    );
}
