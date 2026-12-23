//! Linke Leiste: Räume nach Geschossen, darunter die Projektseiten.

use eframe::egui::{self, EventFilter, Id, Key, Modifiers, RichText, ScrollArea, Ui};

use super::status::Assessment;
use super::theme::{self, CLICK_HEIGHT, LINE, SMALL, bold, colors};
use super::widgets::{ListRow, SIDE_MARGIN, list_row, number};
use super::{DbrApp, View};
use crate::model::{Project, Room};

/// Geschosse in Projektreihenfolge, Räume ohne bekannte Ebene zuletzt.
fn groups(project: &Project) -> Vec<(String, Vec<usize>)> {
    let on_level = |number: &str| -> Vec<usize> {
        let rooms = project.rooms.iter().enumerate();
        rooms
            .filter(|(_, room)| room.level_no == number)
            .map(|(index, _)| index)
            .collect()
    };
    let known = |room: &Room| project.levels.iter().any(|l| l.number == room.level_no);
    let mut groups: Vec<(String, Vec<usize>)> = project
        .levels
        .iter()
        .map(|level| (full_level_name(&level.name), on_level(&level.number)))
        .collect();
    let orphans = project.rooms.iter().enumerate();
    groups.push((
        "Weitere Räume".to_owned(),
        orphans
            .filter(|(_, room)| !known(room))
            .map(|(index, _)| index)
            .collect(),
    ));
    groups.retain(|(_, rooms)| !rooms.is_empty());
    groups
}

/// Räume in der Reihenfolge der linken Leiste.
pub fn display_order(project: &Project) -> Vec<usize> {
    groups(project)
        .into_iter()
        .flat_map(|(_, rooms)| rooms)
        .collect()
}

fn full_level_name(name: &str) -> String {
    match name {
        "KG" => "Kellergeschoss",
        "EG" => "Erdgeschoss",
        "OG" => "Obergeschoss",
        "DG" => "Dachgeschoss",
        other => other,
    }
    .to_owned()
}

/// DanBasic hängt an Flure einen Zusatz, der jede Zeile verdoppelt.
pub fn short_name(room: &Room) -> &str {
    room.name
        .strip_suffix(" (innerhalb Nutzungseinheit)")
        .unwrap_or(&room.name)
}

/// Name in der Liste. Gleiche Namen im Geschoss bekommen ihre Raumnummer.
fn list_name(project: &Project, group: &[usize], index: usize) -> String {
    let room = &project.rooms[index];
    let name = short_name(room);
    let twins = group
        .iter()
        .filter(|other| short_name(&project.rooms[**other]) == name);
    if twins.count() > 1 {
        format!("{name} · {}", room.room_no)
    } else {
        name.to_owned()
    }
}

fn row_id(index: usize) -> Id {
    Id::new(("raum", index))
}

/// Trennlinie und drei Zeilen.
const PAGE_LINKS_HEIGHT: f32 = 6.0 + 3.0 * CLICK_HEIGHT + 6.0;

impl DbrApp {
    pub(super) fn show_side(&mut self, ctx: &egui::Context, project: &Project) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        egui::SidePanel::left("raeume")
            .resizable(false)
            .exact_width(264.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(colors.side))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let area = ui.max_rect();
                // Reihenfolge wie zu sehen, damit Tab erst durch die Räume geht.
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(ui.available_height() - PAGE_LINKS_HEIGHT)
                    .show(ui, |ui| self.room_list(ui, project));
                self.page_links(ui);
                let line = egui::Stroke::new(LINE, colors.divider);
                ui.painter()
                    .vline(area.right() - LINE / 2.0, area.y_range(), line);
            });
    }

    fn room_list(&mut self, ui: &mut Ui, project: &Project) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let groups = groups(project);
        self.keyboard_choice(ui, &display_order(project));
        for (position, (level, rooms)) in groups.iter().enumerate() {
            ui.add_space(if position == 0 { 16.0 } else { 14.0 });
            let title = RichText::new(level).font(bold(SMALL));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(SIDE_MARGIN);
                ui.label(title.color(colors(ui).quiet));
            });
            for index in rooms {
                self.room_row(ui, project, *index, &list_name(project, rooms, *index));
            }
        }
        self.reveal_room = false;
    }

    /// Pfeiltasten wählen den Nachbarn in der gezeigten Reihenfolge, wenn eine
    /// Raumzeile den Fokus hat oder nach einem Mausklick nichts anderes.
    fn keyboard_choice(&mut self, ui: &Ui, order: &[usize]) {
        let focused = ui.memory(|memory| memory.focused());
        let current = match focused {
            Some(id) => order.iter().position(|index| row_id(*index) == id),
            None if self.view == View::Room => {
                order.iter().position(|index| *index == self.selected_room)
            }
            None => None,
        };
        let Some(current) = current else { return };
        if let Some(id) = focused {
            let filter = EventFilter {
                vertical_arrows: true,
                ..Default::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let next = if pressed(Key::ArrowDown) {
            (current + 1).min(order.len() - 1)
        } else if pressed(Key::ArrowUp) {
            current.saturating_sub(1)
        } else {
            return;
        };
        self.select_room(order[next]);
        self.reveal_room = true;
        if focused.is_some() {
            ui.memory_mut(|memory| memory.request_focus(row_id(order[next])));
        }
    }

    fn room_row(&mut self, ui: &mut Ui, project: &Project, index: usize, name: &str) {
        let room = &project.rooms[index];
        let status = self.assessment().room_status(project, index);
        let response = list_row(
            ui,
            &ListRow {
                id: row_id(index),
                name,
                value: &format!("{} W", number(room.heating_load_w, 0)),
                icon: Some((status.icon(), status.ink(colors(ui)))),
                selected: self.view == View::Room && self.selected_room == index,
            },
        );
        if response.clicked() {
            self.select_room(index);
        }
        if response.gained_focus() || (self.reveal_room && index == self.selected_room) {
            response.scroll_to_me(None);
        }
        response.on_hover_text(format!("{} {}: {}", room.room_no, room.name, status.word()));
    }

    fn page_links(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let line = egui::Stroke::new(LINE, colors(ui).divider);
        let y = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), y, line);
        ui.add_space(6.0);
        for (view, name) in [
            (View::Project, "Projektangaben"),
            (View::AllRooms, "Alle Räume"),
            (View::NotIncluded, "Nicht enthalten"),
        ] {
            let row = ListRow {
                id: Id::new(("seite", name)),
                name,
                value: "",
                icon: None,
                selected: self.view == view,
            };
            if list_row(ui, &row).clicked() {
                self.show_view(view);
            }
        }
    }

    pub(super) fn assessment(&self) -> Assessment<'_> {
        match &self.findings {
            _ if self.recalculated => Assessment::Outdated,
            Some(findings) => Assessment::Current(findings),
            None => Assessment::NoCatalog,
        }
    }
}
