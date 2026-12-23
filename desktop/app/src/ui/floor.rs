//! Reiter Fußbodenheizung und die Übersicht aller Kreise.

use eframe::egui::Ui;

use super::DbrApp;
use super::radiators::rule;
use super::rooms::short_name;
use super::status::{Assessment, Message, Place, Status, explain};
use super::widgets::{Cell, Column, number, number_column, quiet, table, text_column};
use crate::floor::pressure_loss_mismatches;
use crate::model::{FloorCircuit, Project, Room};

const COLUMNS: [Column<'static>; 5] = [
    text_column("Kreis", 0.8),
    number_column("Fläche", 1.0),
    number_column("Rohrlänge", 1.0),
    number_column("Durchfluss", 1.1),
    number_column("Druckverlust", 1.1),
];

fn circuit_cells(name: String, circuit: &FloorCircuit) -> Vec<Cell> {
    vec![
        name.into(),
        format!("{} m²", number(circuit.area_m2, 1)).into(),
        format!("{} m", number(circuit.length_m, 1)).into(),
        format!("{} l/min", number(circuit.water_flow_l_per_min, 2)).into(),
        format!("{} mbar", number(circuit.pressure_loss_mbar, 0)).into(),
    ]
}

impl DbrApp {
    pub(super) fn floor_tab(&self, ui: &mut Ui, project: &Project, room: &Room) {
        let circuits = project.floor_circuits_for_room(self.selected_room);
        if circuits.is_empty() {
            quiet(
                ui,
                "In diesem Raum liegt kein Fußbodenkreis. Heizkörper stehen im Reiter Heizkörper.",
            );
            return;
        }
        let assessment = self.assessment();
        for finding in assessment.of_room(project, self.selected_room) {
            if finding.code == "FLAECHENLEISTUNG" {
                let place = Place {
                    room,
                    radiator: None,
                    load: None,
                    circuits: circuits.len(),
                    numbered: None,
                };
                explain(finding, &place).show(ui);
            }
        }
        if !matches!(assessment, Assessment::Current(_)) {
            Message::new(
                Some(Status::Open),
                "Nicht beurteilt.",
                "Im Projekt steht keine Leistung der Kreise. Mit dem Heizungsprüfer nachrechnen.",
            )
            .show(ui);
        }
        let rows = circuits
            .iter()
            .enumerate()
            .map(|(position, circuit)| circuit_cells((position + 1).to_string(), circuit))
            .collect();
        let width = ui.available_width();
        table(ui, &COLUMNS, width, rows);
        let sum = |value: fn(&FloorCircuit) -> f64| circuits.iter().map(|c| value(c)).sum::<f64>();
        quiet(
            ui,
            format!(
                "Zusammen {} m² und {} l/min.",
                number(sum(|c| c.area_m2), 1),
                number(sum(|c| c.water_flow_l_per_min), 2)
            ),
        );
    }
}

/// Alle Kreise des Projekts mit Raum und Kennung.
pub fn all_circuits(ui: &mut Ui, project: &Project) {
    let rows = project
        .floor_circuits
        .iter()
        .map(|circuit| {
            let room = circuit.room_index.and_then(|i| project.rooms.get(i));
            let room = room.map_or("ohne Raum", short_name);
            let mut cells = circuit_cells(circuit.descriptor.clone(), circuit);
            cells.insert(0, room.into());
            cells
        })
        .collect();
    let mut columns = vec![text_column("Raum", 1.8)];
    columns.extend(COLUMNS);
    let width = ui.available_width().min(1040.0);
    table(ui, &columns, width, rows);
}

pub fn circuit_rule(ui: &mut Ui, project: &Project) {
    let count = project.floor_circuits.len();
    rule(
        ui,
        &pressure_loss_mismatches(project),
        "Druckverlust",
        format!("Druckverlust = 1,5 mbar je Meter Rohr gilt bei allen {count} Fußbodenkreisen."),
    );
}
