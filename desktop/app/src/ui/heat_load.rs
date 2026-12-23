//! Reiter Heizlast mit der Raumbearbeitung.

use eframe::egui::{self, RichText, Ui};

use super::DbrApp;
use super::icons::{BEARBEITEN, SPEICHERN};
use super::status::{Message, Status};
use super::theme::{SMALL, TEXT, bold, colors, regular};
use super::widgets::{
    ButtonKind, button, detail_pairs, number, number_column, number_field, pair, pairs, quiet,
    side_by_side, table, technical_details, text_column,
};
use crate::calc::{
    COMPARE_TOLERANCE_W, RecalculatedLoad, apply_recalculated, recalculate_standard,
    standard_model_matches_room,
};
use crate::model::{COMPONENT_NAMES_DE, Project, Room};

fn watts(value: f64) -> String {
    format!("{} W", number(value, 0))
}

impl DbrApp {
    pub(super) fn heat_load_tab(&mut self, ui: &mut Ui, project: &Project, room: &Room) {
        if let Some(edit) = self.edit_buffer.take() {
            self.edit_panel(ui, project, room, edit);
            return;
        }
        let outdoor = project.meta.outdoor_temperature_c;
        let recalculated = recalculate_standard(room, outdoor);
        self.comparison(room, outdoor, &recalculated).show(ui);
        side_by_side(
            ui,
            |ui, draft| {
                room_values(ui, room, outdoor);
                if button(ui, Some(BEARBEITEN), "Raum bearbeiten", ButtonKind::Plain).clicked() {
                    *draft = Some(room.clone());
                }
            },
            |ui, _| components(ui, room),
            &mut self.edit_buffer,
        );
        technical_details(ui, "heizlast-technik", |ui| {
            heat_load_details(ui, project, room, &recalculated);
        });
    }

    fn comparison(&self, room: &Room, outdoor: f64, recalculated: &RecalculatedLoad) -> Message {
        if self.recalculated {
            Message::new(
                Some(Status::Open),
                "Heizlast neu berechnet.",
                "Mit DanBasic lässt sie sich erst wieder vergleichen, wenn die Datei neu geöffnet ist.",
            )
        } else if standard_model_matches_room(room, outdoor) {
            Message::new(
                Some(Status::Covered),
                "Heizlast nachgerechnet.",
                "Sie stimmt mit dem Wert aus DanBasic überein.",
            )
        } else {
            Message::new(
                Some(Status::Open),
                "Heizlast weicht ab.",
                format!(
                    "Nachgerechnet sind es {} W, gespeichert {} W. Es gilt der gespeicherte Wert.",
                    number(recalculated.heating_load_w, 1),
                    number(room.heating_load_w, 1)
                ),
            )
        }
    }

    /// Zeigt den Entwurf `edit` zum gewählten Raum `original` und legt ihn
    /// zurück, solange er weder übernommen noch verworfen ist.
    fn edit_panel(&mut self, ui: &mut Ui, project: &Project, original: &Room, mut edit: Room) {
        let outdoor = project.meta.outdoor_temperature_c;
        quiet(
            ui,
            "Geändert wird nur eine Kopie, die Projektdatei bleibt wie sie ist. Heizkörper und Ventile werden nicht neu ausgelegt.",
        );
        side_by_side(
            ui,
            edit_room_fields,
            |ui, edit| edit_components(ui, edit, outdoor),
            &mut edit,
        );
        let preview = recalculate_standard(&edit, outdoor);
        ui.label(
            RichText::new(format!(
                "Neue Raumheizlast {}, bisher {}",
                watts(preview.heating_load_w),
                watts(original.heating_load_w)
            ))
            .font(bold(TEXT)),
        );
        quiet(
            ui,
            format!(
                "Transmission {}, Lüftung {}",
                watts(preview.transmission_loss_w),
                watts(preview.ventilation_loss_w)
            ),
        );
        let (mut apply, mut save, mut cancel) = (false, false, false);
        ui.horizontal_wrapped(|ui| {
            apply = button(ui, None, "Übernehmen", ButtonKind::Primary)
                .on_hover_text("Gilt bis zum Schließen, gespeichert wird noch nichts.")
                .clicked();
            save = button(
                ui,
                Some(SPEICHERN),
                "Als Kopie speichern",
                ButtonKind::Plain,
            )
            .on_hover_text("Legt eine neue Datei an. Vorhandene Dateien bleiben unberührt.")
            .clicked();
            cancel = button(ui, None, "Abbrechen", ButtonKind::Plain).clicked();
        });
        if cancel {
            self.report_success("Bearbeitung verworfen. Die Werte sind unverändert.".to_owned());
        } else if apply || save {
            self.finish_edit(project, edit, save);
        } else {
            self.edit_buffer = Some(edit);
        }
    }

    fn finish_edit(&mut self, project: &Project, edit: Room, save: bool) {
        let mut room = edit.clone();
        let result = apply_recalculated(&mut room, project.meta.outdoor_temperature_c);
        let summary = format!(
            "{}: neue Heizlast {} W.",
            room.name,
            number(result.heating_load_w, 1)
        );
        let mut updated = project.clone();
        updated.rooms[self.selected_room] = room;
        if !save {
            self.report_success(format!("{summary} Noch nicht gespeichert."));
        } else if !self.save_copy(&mut updated, &summary) {
            // Der Entwurf bleibt offen.
            self.edit_buffer = Some(edit);
            return;
        }
        self.project = Some(updated);
        self.recalculated = true;
    }
}

fn room_values(ui: &mut Ui, room: &Room, outdoor: f64) {
    pairs(
        ui,
        vec![
            pair("Raumheizlast", watts(room.heating_load_w)),
            pair("Transmission", watts(room.transmission_loss_w)),
            pair("Lüftung", watts(room.ventilation_loss_w)),
            pair(
                "Je Quadratmeter",
                format!("{} W/m²", number(room.specific_load_w_per_m2, 0)),
            ),
            pair("Fläche", format!("{} m²", number(room.area_m2, 1))),
            pair(
                "Raumtemperatur",
                format!("{} °C", number(room.indoor_temperature_c, 0)),
            ),
            pair("Außentemperatur", format!("{} °C", number(outdoor, 1))),
            pair(
                "Luftwechsel",
                format!("{} je Stunde", number(room.air_change_rate_per_h, 2)),
            ),
        ],
    );
}

/// Nur Bauteile, die der Raum hat. Alle zehn stehen in den Einzelheiten.
fn components(ui: &mut Ui, room: &Room) {
    let rows = COMPONENT_NAMES_DE
        .iter()
        .enumerate()
        .filter(|(index, _)| room.component_present[*index])
        .map(|(index, name)| {
            vec![
                (*name).into(),
                number(room.u_values[index], 2).into(),
                format!("{} m²", number(room.component_areas_m2[index], 2)).into(),
                watts(room.component_losses_w[index]).into(),
            ]
        })
        .collect();
    let width = ui.available_width().min(720.0);
    table(
        ui,
        &[
            text_column("Bauteil", 1.6),
            number_column("U-Wert", 0.8),
            number_column("Fläche", 1.0),
            number_column("Verlust", 1.0),
        ],
        width,
        rows,
    );
}

fn heat_load_details(ui: &mut Ui, project: &Project, room: &Room, recalculated: &RecalculatedLoad) {
    let kelvin_pair = |flow, back| format!("{} / {} °C", number(flow, 1), number(back, 1));
    detail_pairs(
        ui,
        vec![
            pair("Datensatz", format!("{} ({})", room.key, room.code)),
            pair(
                "Ebene",
                format!("{} {}", room.level_no, room.level_label(&project.levels)),
            ),
            pair("Raum", format!("{} {}", room.room_no, room.name)),
            pair(
                "Länge × Breite × Höhe",
                format!(
                    "{} × {} × {} m",
                    number(room.length_m, 2),
                    number(room.width_m, 2),
                    number(room.height_m, 2)
                ),
            ),
            pair("Volumen", format!("{} m³", number(room.volume_m3, 2))),
            pair(
                "Je Kubikmeter",
                format!("{} W/m³", number(room.specific_load_w_per_m3, 1)),
            ),
            pair(
                "Vorlauf / Rücklauf",
                kelvin_pair(room.supply_temperature_c, room.return_temperature_c),
            ),
            pair(
                "Vorlauf / Rücklauf vor der Optimierung",
                kelvin_pair(room.max_supply_temperature_c, room.max_return_temperature_c),
            ),
            pair(
                "Transmission nachgerechnet",
                format!("{} W", number(recalculated.transmission_loss_w, 3)),
            ),
            pair(
                "Lüftung nachgerechnet",
                format!("{} W", number(recalculated.ventilation_loss_w, 3)),
            ),
            pair(
                "Raumheizlast nachgerechnet",
                format!(
                    "{} W (Toleranz {} W)",
                    number(recalculated.heating_load_w, 3),
                    number(COMPARE_TOLERANCE_W, 2)
                ),
            ),
        ],
    );
    let rows = (0..COMPONENT_NAMES_DE.len())
        .map(|index| {
            vec![
                COMPONENT_NAMES_DE[index].into(),
                number(room.u_values[index], 2).into(),
                number(room.component_areas_m2[index], 2).into(),
                number(room.component_losses_w[index], 2).into(),
                number(recalculated.component_losses_w[index], 3).into(),
            ]
        })
        .collect();
    let width = ui.available_width().min(820.0);
    table(
        ui,
        &[
            text_column("Bauteil", 1.4),
            number_column("U-Wert W/(m²K)", 1.0),
            number_column("Fläche m²", 0.8),
            number_column("Gespeichert W", 1.0),
            number_column("Nachgerechnet W", 1.1),
        ],
        width,
        rows,
    );
    quiet(
        ui,
        "Rechenweg nach FUN_004549c0: Außenfenster und Außentüren mit Abzug mindern die Außenwand, Dachfenster das Dach. Jeder U-Wert erhält 0,1 W/(m²K) Zuschlag. Temperaturfaktoren 1,0 (außen), 0,5 (unbeheizt, Dachraum) und 0,3 (Erdreich), bei Dämmung die 9×9-Tabelle aus DB8.EXE.",
    );
}

fn edit_room_fields(ui: &mut Ui, edit: &mut Room) {
    egui::Grid::new("raumwerte")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label("Raumtemperatur");
            number_field(ui, &mut edit.indoor_temperature_c, 5.0..=35.0, 1, " °C");
            ui.end_row();
            ui.label("Luftwechsel je Stunde");
            number_field(ui, &mut edit.air_change_rate_per_h, 0.0..=5.0, 2, "");
            ui.end_row();
        });
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (value, text) in [
            (
                &mut edit.deduct_outer_window_from_wall,
                "Außenfenster von der Außenwand abziehen",
            ),
            (
                &mut edit.deduct_outer_door_from_wall,
                "Außentür von der Außenwand abziehen",
            ),
            (
                &mut edit.deduct_roof_window_from_roof,
                "Dachfenster vom Dach abziehen",
            ),
        ] {
            ui.checkbox(value, text);
        }
    });
}

fn edit_components(ui: &mut Ui, edit: &mut Room, outdoor: f64) {
    let preview = recalculate_standard(edit, outdoor);
    let quiet_color = colors(ui).quiet;
    egui::Grid::new("bauteile")
        .num_columns(5)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            for title in ["Bauteil", "U-Wert", "Fläche m²", "Dämmklasse", "Verlust"] {
                ui.label(RichText::new(title).font(regular(SMALL)).color(quiet_color));
            }
            ui.end_row();
            for (index, name) in COMPONENT_NAMES_DE.iter().enumerate() {
                if !edit.component_present[index] {
                    continue;
                }
                ui.label(*name);
                number_field(ui, &mut edit.u_values[index], 0.0..=20.0, 2, "");
                number_field(
                    ui,
                    &mut edit.component_areas_m2[index],
                    0.0..=100_000.0,
                    2,
                    "",
                );
                // Fenster und Türen kennt die Dämmtabelle nicht.
                if let Some(slot) = index.checked_sub(3) {
                    ui.add(
                        egui::DragValue::new(&mut edit.insulation_classes[slot])
                            .speed(0.1)
                            .range(0..=8)
                            .clamp_existing_to_range(false),
                    )
                    .on_hover_text("0 = keine Dämmung, 1 bis 8 = Dämmklasse aus DanBasic");
                } else {
                    ui.label(RichText::new("entfällt").color(quiet_color));
                }
                ui.label(format!(
                    "{} W",
                    number(preview.component_losses_w[index], 1)
                ));
                ui.end_row();
            }
        });
}
