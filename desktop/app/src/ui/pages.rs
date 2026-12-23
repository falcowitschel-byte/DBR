//! Seiten neben den Räumen: Projektangaben, Alle Räume, Nicht enthalten.

use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui, vec2};

use super::floor::{all_circuits, circuit_rule};
use super::icons::{BEARBEITEN, DRUCK, EINROHR, SPEICHERN, TEMPERATUR, VENTIL};
use super::radiators::{dimensions, preset, radiator_rules};
use super::rooms::{display_order, short_name};
use super::status::{Assessment, radiator_data_consistent};
use super::theme::{CLICK_HEIGHT, TEXT, bold, colors};
use super::widgets::{
    ButtonKind, Cell, Column, button, content, decimal_commas, fold, heading, link_table, notice,
    number, number_column, number_field, pair, pairs, quiet, table, technical_details, text_column,
};
use super::{CHOOSE_CATALOGS, DbrApp};
use crate::calc::{apply_recalculated, recalculate_standard, standard_model_is_exact};
use crate::fachpruefung::zeile;
use crate::model::{Project, ProjectMeta};
use crate::report::room_mass_flow_kg_h;

/// Was der Anwender mit einem Entwurf tun will.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Decision {
    Pending,
    Apply,
    Save,
    Cancel,
}

fn decide(ui: &mut Ui, apply: &str) -> Decision {
    let mut decision = Decision::Pending;
    ui.horizontal_wrapped(|ui| {
        for (icon, text, kind, choice) in [
            (None, apply, ButtonKind::Primary, Decision::Apply),
            (
                Some(SPEICHERN),
                "Als Kopie speichern",
                ButtonKind::Plain,
                Decision::Save,
            ),
            (None, "Abbrechen", ButtonKind::Plain, Decision::Cancel),
        ] {
            if button(ui, icon, text, kind).clicked() {
                decision = choice;
            }
        }
    });
    decision
}

impl DbrApp {
    pub(super) fn project_page(&mut self, ui: &mut Ui, project: &Project) {
        content(ui, |ui| {
            self.catalog_line(ui);
            if let Some(draft) = self.meta_draft.take() {
                self.meta_form(ui, project, draft);
            } else if let Some(draft) = self.outdoor_draft.take() {
                self.outdoor_form(ui, project, draft);
            } else {
                project_values(ui, project);
                ui.horizontal_wrapped(|ui| {
                    if button(ui, Some(BEARBEITEN), "Angaben ändern", ButtonKind::Plain).clicked()
                    {
                        self.meta_draft = Some(project.meta.clone());
                    }
                    if button(
                        ui,
                        Some(TEMPERATUR),
                        "Außentemperatur ändern",
                        ButtonKind::Plain,
                    )
                    .clicked()
                    {
                        self.outdoor_draft = Some(project.meta.outdoor_temperature_c);
                    }
                });
            }
            technical_details(ui, "projekt-technik", |ui| self.project_checks(ui, project));
        });
    }

    /// Welcher Ordner benutzt wird und wie er sich ändern lässt.
    fn catalog_line(&mut self, ui: &mut Ui) {
        let Some(catalogs) = &self.catalogs else {
            // Der Knopf dazu steht im Urteil darüber.
            quiet(ui, self.catalog_reason());
            return;
        };
        let text = format!("Kataloge aus {}", catalogs.folder.path().display());
        // Zeile so hoch wie der Knopf, sonst sitzt der Text darüber.
        let row = vec2(ui.available_width(), CLICK_HEIGHT);
        let middle = egui::Layout::left_to_right(egui::Align::Center);
        let clicked = ui
            .allocate_ui_with_layout(row, middle, |ui| {
                // Platz für den Knopf lassen, ein langer Pfad steht ganz im Tooltip.
                let room = ui.available_width() - 110.0;
                ui.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(text).truncate());
                });
                button(ui, None, "Ändern", ButtonKind::Plain)
                    .on_hover_text(CHOOSE_CATALOGS)
                    .clicked()
            })
            .inner;
        if clicked {
            self.choose_catalogs();
        }
    }

    fn project_checks(&self, ui: &mut Ui, project: &Project) {
        quiet(ui, format!("Quelle: {}", project.source_path));
        quiet(
            ui,
            if standard_model_is_exact(project) {
                "Heizlast: Die Nachrechnung trifft die gespeicherten Werte aller Räume."
            } else {
                "Heizlast: Die Nachrechnung trifft nicht alle gespeicherten Werte."
            },
        );
        quiet(
            ui,
            if radiator_data_consistent(project) {
                "Heizflächen: Die gespeicherten Daten sind in sich stimmig."
            } else {
                "Heizflächen: Die gespeicherten Daten sind veraltet oder nicht prüfbar."
            },
        );
        radiator_rules(ui, project);
        circuit_rule(ui, project);
        match self.assessment() {
            Assessment::Current(findings) => {
                heading(ui, "Befunde des Rechenkerns");
                if findings.is_empty() {
                    quiet(ui, "Keine.");
                }
                for finding in findings {
                    quiet(ui, decimal_commas(&zeile(finding)));
                }
            }
            Assessment::Outdated => quiet(ui, "Befunde: veraltet, Projekt neu öffnen."),
            Assessment::NoCatalog => quiet(
                ui,
                format!("Befunde: keine, ohne Kataloge. {}", self.catalog_detail()),
            ),
        }
    }

    /// Der Entwurf liegt nur zurück, solange nichts entschieden ist.
    fn outdoor_form(&mut self, ui: &mut Ui, project: &Project, mut draft: f64) {
        ui.horizontal(|ui| {
            ui.label("Norm-Außentemperatur");
            number_field(ui, &mut draft, -50.0..=50.0, 1, " °C");
        });
        let new_total: f64 = project
            .rooms
            .iter()
            .map(|room| recalculate_standard(room, draft).heating_load_w)
            .sum();
        ui.label(
            RichText::new(format!(
                "Gesamtheizlast neu {} W, bisher {} W bei {} °C",
                number(new_total, 0),
                number(project.total_heating_load_w(), 0),
                number(project.meta.outdoor_temperature_c, 1)
            ))
            .font(bold(TEXT)),
        );
        quiet(
            ui,
            "Neu berechnet wird nur die Heizlast aller Räume. Heizkörper, Ventile und Temperaturen bleiben, wie sie sind.",
        );
        match decide(ui, "Alle Räume neu berechnen") {
            Decision::Pending => self.outdoor_draft = Some(draft),
            Decision::Cancel => {
                self.report_success("Die Außentemperatur ist unverändert.".to_owned());
            }
            decision => self.finish_outdoor(project, draft, decision == Decision::Save),
        }
    }

    fn finish_outdoor(&mut self, project: &Project, outdoor: f64, save: bool) {
        let mut updated = project.clone();
        updated.meta.outdoor_temperature_c = outdoor;
        for room in &mut updated.rooms {
            apply_recalculated(room, outdoor);
        }
        let summary = format!(
            "Außentemperatur {} °C, Gesamtheizlast {} W.",
            number(outdoor, 1),
            number(updated.total_heating_load_w(), 0)
        );
        if !save {
            self.report_success(format!("{summary} Noch nicht gespeichert."));
        } else if !self.save_copy(&mut updated, &summary) {
            self.outdoor_draft = Some(outdoor);
            return;
        }
        self.project = Some(updated);
        // Ein offener Raumentwurf rechnete noch mit der alten Außentemperatur.
        self.edit_buffer = None;
        self.recalculated = true;
    }

    fn meta_form(&mut self, ui: &mut Ui, project: &Project, mut draft: ProjectMeta) {
        // Die Außentemperatur hat ein eigenes Formular. Ein alter Entwurf darf
        // einen neueren Wert nicht zurücksetzen.
        draft.outdoor_temperature_c = project.meta.outdoor_temperature_c;
        let width = (ui.available_width() - 120.0).min(460.0);
        egui::Grid::new("angaben")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                for (label, value) in [
                    ("Gebäude", &mut draft.building_name),
                    ("Datum", &mut draft.date),
                    ("Postleitzahl", &mut draft.postal_code),
                    ("Ort", &mut draft.location),
                ] {
                    ui.label(label);
                    ui.add(
                        TextEdit::singleline(value)
                            .margin(vec2(10.0, 8.0))
                            .desired_width(width),
                    );
                    ui.end_row();
                }
            });
        quiet(
            ui,
            "DanBasic fasst höchstens 59 Zeichen für das Gebäude, 13 für das Datum, 7 für die Postleitzahl und 39 für den Ort.",
        );
        match decide(ui, "Übernehmen") {
            Decision::Pending => self.meta_draft = Some(draft),
            Decision::Cancel => {
                self.report_success("Die Projektangaben sind unverändert.".to_owned());
            }
            decision => {
                let mut updated = project.clone();
                updated.meta = draft.clone();
                let summary = format!("Projektangaben für {} geändert.", draft.building_name);
                if decision == Decision::Apply {
                    self.report_success(format!("{summary} Noch nicht gespeichert."));
                } else if !self.save_copy(&mut updated, &summary) {
                    self.meta_draft = Some(draft);
                    return;
                }
                self.project = Some(updated);
            }
        }
    }

    pub(super) fn all_rooms_page(&mut self, ui: &mut Ui, project: &Project) {
        content(ui, |ui| {
            quiet(ui, "Ein Klick auf eine Zeile öffnet den Raum.");
            ScrollArea::horizontal()
                .id_salt("raumtabelle")
                .auto_shrink([false, true])
                .show(ui, |ui| self.room_table(ui, project));
            if !project.radiators.is_empty() {
                fold(ui, "alle-heizkoerper", "Alle Heizkörper", |ui| {
                    all_radiators(ui, project);
                });
            }
            if !project.floor_circuits.is_empty() {
                fold(ui, "alle-kreise", "Alle Fußbodenkreise", |ui| {
                    all_circuits(ui, project);
                });
            }
        });
    }

    /// Alle Spalten der Raumliste aus DanBasic, Reihenfolge wie links.
    fn room_table(&mut self, ui: &mut Ui, project: &Project) {
        let order = display_order(project);
        let rows = order
            .iter()
            .map(|index| room_cells(project, *index))
            .collect();
        let width = ui.available_width().max(1060.0);
        if let Some(position) = link_table(ui, &ROOM_COLUMNS, width, rows) {
            self.select_room(order[position]);
        }
    }

    pub(super) fn not_included_page(&self, ui: &mut Ui) {
        content(ui, |ui| {
            quiet(
                ui,
                "Diese Seiten aus DanBasic 8 rechnet DBR nicht nach. Dafür weiter DanBasic verwenden.",
            );
            let ink = colors(ui).accent;
            for (icon, title, text) in [
                (
                    DRUCK,
                    "Druckoptimierung.",
                    "Differenzdrücke im Rohrnetz, Ventilautorität und Förderhöhe.",
                ),
                (
                    VENTIL,
                    "Armaturen und Pumpe.",
                    "Strangarmaturen, Differenzdruckregler und Pumpenauswahl. Die Heizkörperventile rechnet DBR nach.",
                ),
                (EINROHR, "Einrohrheizung.", "Anlagen mit Einrohrsträngen."),
            ] {
                notice(ui, icon, ink, title, text);
            }
            technical_details(ui, "nicht-enthalten-technik", |ui| {
                for text in [
                    "Druckoptimierung: Differenzdrücke, Ventilautoritäten und Pumpenförderhöhe entstehen im Original aus Stammdaten und Rohrnetzmodell. Gespeicherte SAD- und STD-Datensätze prüft der Befehl strand-results.",
                    "Armaturen: Die Typen 0 bis 8 brauchen die Herstellerkataloge nach VDI 3805 und die Zustände der DLL holeVent. Die Heizkörperventile prüft der Befehl valve-results.",
                    "Einrohr: Keines der Beispielprojekte enthält EID-Datensätze. Einzelne Formeln sind nachgebaut und über einrohr-probe, qt-setting-probe und flow-controller-probe erreichbar, der gesamte Ablauf nicht.",
                ] {
                    quiet(ui, text);
                }
            });
        });
    }
}

const ROOM_COLUMNS: [Column<'static>; 15] = [
    text_column("Raum", 2.2),
    number_column("Nr.", 0.75),
    number_column("Innen\n°C", 0.9),
    number_column("Länge\nm", 0.9),
    number_column("Breite\nm", 0.95),
    number_column("Fläche\nm²", 0.95),
    number_column("Höhe\nm", 0.85),
    number_column("Volumen\nm³", 1.2),
    number_column("Luft\n1/h", 0.8),
    number_column("Trans-\nmission W", 1.4),
    number_column("Lüftung\nW", 1.1),
    number_column("Heizlast\nW", 1.15),
    number_column("je m²\nW", 0.85),
    number_column("Massen-\nstrom kg/h", 1.25),
    number_column("Heiz-\nkörper", 1.2),
];

fn room_cells(project: &Project, index: usize) -> Vec<Cell> {
    let room = &project.rooms[index];
    vec![
        short_name(room).into(),
        room.room_no.clone().into(),
        number(room.indoor_temperature_c, 1).into(),
        number(room.length_m, 2).into(),
        number(room.width_m, 2).into(),
        number(room.area_m2, 2).into(),
        number(room.height_m, 2).into(),
        number(room.volume_m3, 2).into(),
        number(room.air_change_rate_per_h, 2).into(),
        number(room.transmission_loss_w, 0).into(),
        number(room.ventilation_loss_w, 0).into(),
        number(room.heating_load_w, 0).into(),
        number(room.specific_load_w_per_m2, 1).into(),
        number(room_mass_flow_kg_h(project, index), 1).into(),
        room.radiator_count.to_string().into(),
    ]
}

fn project_values(ui: &mut Ui, project: &Project) {
    let meta = &project.meta;
    pairs(
        ui,
        vec![
            pair("Gebäude", meta.building_name.clone()),
            pair("Ort", format!("{} {}", meta.postal_code, meta.location)),
            pair("Datum", meta.date.clone()),
            pair(
                "Norm-Außentemperatur",
                format!("{} °C", number(meta.outdoor_temperature_c, 1)),
            ),
            pair(
                "Gesamtheizlast",
                format!("{} W", number(project.total_heating_load_w(), 0)),
            ),
            pair("Räume", project.rooms.len().to_string()),
            pair("Heizkörper", project.radiators.len().to_string()),
            pair("Fußbodenkreise", project.floor_circuits.len().to_string()),
        ],
    );
}

fn all_radiators(ui: &mut Ui, project: &Project) {
    let rows = project
        .radiators
        .iter()
        .map(|radiator| {
            let room = radiator.room_index.and_then(|i| project.rooms.get(i));
            let cells: Vec<Cell> = vec![
                room.map_or("ohne Raum", short_name).into(),
                radiator.construction_type_code.clone().into(),
                dimensions(radiator).into(),
                format!("{} W", number(radiator.output_w, 0)).into(),
                format!("{} kg/h", number(radiator.effective_mass_flow_kg_h(), 1)).into(),
                number(radiator.kv_optimized, 3).into(),
                number(radiator.oversizing_factor, 2).into(),
                preset(radiator).into(),
            ];
            cells
        })
        .collect();
    let columns = [
        text_column("Raum", 1.6),
        text_column("Typ", 0.9),
        text_column("Höhe × Tiefe × Länge", 1.7),
        number_column("Leistung", 1.0),
        number_column("Massenstrom", 1.2),
        number_column("kv optimiert", 0.9),
        number_column("Faktor", 0.8),
        number_column("Einstellung", 1.1),
    ];
    let width = ui.available_width().min(1040.0);
    table(ui, &columns, width, rows);
}
