//! Kopfzeile, Fußzeile, Meldungen und Startseite.

use eframe::egui::{self, Align, Frame, Label, Layout, Margin, RichText, Stroke, Ui};

use super::icons::{BERICHT, DUNKEL, GESPERRT, HELL, HINWEIS, OEFFNEN, OFFEN};
use super::status::counted;
use super::theme::{self, LINE, SMALL, TITLE, bold, colors, regular};
use super::widgets::{ButtonKind, button, card, logo, notice, number, quiet, technical_details};
use super::{CHOOSE_CATALOGS, DbrApp};
use crate::model::Project;

pub const DISCLAIMER: &str = "Unabhängiger Nachbau, kein Produkt von Danfoss";

impl DbrApp {
    pub(super) fn show_header(&mut self, ctx: &egui::Context) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        const MARGIN: i8 = 10;
        let frame = Frame::new()
            .fill(colors.ground)
            .inner_margin(Margin::symmetric(16, MARGIN));
        egui::TopBottomPanel::top("kopf")
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    logo(ui, 28.0);
                    ui.label(RichText::new("DBR").font(bold(16.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        self.header_buttons(ui);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space(4.0);
                            let name = self.project.as_ref().map_or("DanBasic Rust", |p| &p.name);
                            let name = RichText::new(name).color(colors.quiet);
                            ui.add(Label::new(name).truncate());
                        });
                    });
                });
                let bottom = ui.min_rect().bottom() + f32::from(MARGIN) - LINE / 2.0;
                edge(ctx, ui, bottom);
            });
    }

    fn planning_buttons(&mut self, ui: &mut Ui) {
        if let Some(project) = &self.project {
            if button(ui, None, "Als DBR übernehmen", ButtonKind::Plain).clicked() {
                self.convert_plan(&project.clone());
            }
            if button(ui, None, "Start", ButtonKind::Plain).clicked() {
                self.project = None;
                self.error = None;
                self.info = None;
            }
        }
    }

    /// Von rechts nach links.
    fn header_buttons(&mut self, ui: &mut Ui) {
        self.planning_buttons(ui);
        let dark = ui.visuals().dark_mode;
        let (icon, text) = if dark {
            (HELL, "Hell")
        } else {
            (DUNKEL, "Dunkel")
        };
        if button(ui, Some(icon), text, ButtonKind::Plain).clicked() {
            self.choose_theme(ui.ctx(), !dark);
        }
        if self.project.is_some()
            && button(ui, Some(BERICHT), "Bericht", ButtonKind::Plain)
                .on_hover_text("HTML-Bericht speichern (Strg+E)")
                .clicked()
        {
            self.save_report();
        }
        if button(ui, Some(OEFFNEN), "Öffnen", ButtonKind::Plain)
            .on_hover_text("Projekt öffnen (Strg+O)")
            .clicked()
        {
            self.choose_project();
        }
    }

    pub(super) fn show_footer(&self, ctx: &egui::Context) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        let margin = Margin::symmetric(16, 7);
        egui::TopBottomPanel::bottom("fuss")
            .frame(Frame::new().fill(colors.ground).inner_margin(margin))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let top = ui.max_rect().top() - 7.0 + LINE / 2.0;
                edge(ctx, ui, top);
                ui.spacing_mut().interact_size.y = 18.0;
                let text =
                    |text: String| RichText::new(text).font(regular(SMALL)).color(colors.quiet);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(text(DISCLAIMER.to_owned()));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let facts = self.project.as_ref().map_or_else(
                            || "Keine Projektdatei geöffnet".to_owned(),
                            project_facts,
                        );
                        ui.add(Label::new(text(facts)).truncate());
                    });
                });
            });
    }

    /// Erfolg oder Fehler der letzten Aktion.
    pub(super) fn show_messages(&self, ui: &mut Ui) {
        let colors = colors(ui);
        if let Some(failure) = &self.error {
            card(ui, |ui| {
                notice(
                    ui,
                    GESPERRT,
                    colors.blocked,
                    "Vorgang nicht ausgeführt.",
                    &failure.text,
                );
                if !failure.detail.is_empty() {
                    technical_details(ui, "fehler-technik", |ui| quiet(ui, &failure.detail));
                }
            });
        } else if let Some(info) = &self.info {
            card(ui, |ui| {
                notice(ui, HINWEIS, colors.quiet, "Erledigt.", info)
            });
        }
    }

    pub(super) fn show_welcome(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let width = ui.available_width().min(560.0);
            let side = (ui.available_width() - width) / 2.0;
            ui.add_space((ui.available_height() * 0.14).max(12.0));
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    card(ui, |ui| self.welcome_content(ui));
                    ui.add_space(12.0);
                    self.show_messages(ui);
                });
            });
        });
    }

    fn welcome_content(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            logo(ui, 56.0);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(4.0);
                ui.label(RichText::new("DBR").font(bold(TITLE)));
                quiet(ui, "DanBasic Rust");
            });
        });
        ui.label(
            "Gebäude, Räume und Heizflächen selbst planen oder ein vorhandenes Projekt öffnen.",
        );
        ui.horizontal(|ui| {
            if button(ui, None, "Neues Projekt", ButtonKind::Primary).clicked() {
                self.start_plan();
            }
            if button(ui, Some(OEFFNEN), "Projekt öffnen", ButtonKind::Plain).clicked() {
                self.choose_project();
            }
        });
        quiet(
            ui,
            "Eigene Projekte als .dbr speichern. Eine .db3-Datei öffnet die DanBasic-Prüfung.",
        );
        ui.separator();
        ui.horizontal(|ui| {
            if button(ui, None, "DanBasic importieren", ButtonKind::Plain).clicked() {
                self.import_plan();
            }
            if button(ui, None, "Beispielprojekt", ButtonKind::Plain).clicked() {
                self.load_default();
            }
        });
        quiet(
            ui,
            "Der Import erstellt eine bearbeitbare Kopie. Die Quelldatei bleibt erhalten.",
        );
        if self.catalogs.is_none() {
            self.catalog_hint(ui);
        }
    }

    /// Ohne Kataloge: was fehlt, welche Folge das hat, was zu tun ist.
    pub(super) fn catalog_hint(&mut self, ui: &mut Ui) {
        let ink = colors(ui).open;
        let reason = self.catalog_reason();
        let text = format!("{reason} Ohne sie zeigt DBR die Werte, beurteilt sie aber nicht.");
        notice(ui, OFFEN, ink, "Die Kataloge fehlen.", &text);
        if button(ui, Some(OEFFNEN), CHOOSE_CATALOGS, ButtonKind::Plain).clicked() {
            self.choose_catalogs();
        }
    }

    pub(super) fn catalog_reason(&self) -> &str {
        self.catalog_failure.as_ref().map_or(
            "DB8vdi.db3 und db8sta.db3 aus DanBasic 8 wurden nicht gefunden.",
            |failure| &failure.text,
        )
    }

    /// Originaltext zum letzten Fehlversuch.
    pub(super) fn catalog_detail(&self) -> &str {
        self.catalog_failure
            .as_ref()
            .map_or("", |failure| &failure.detail)
    }
}

/// Trennlinie über die ganze Fensterbreite.
fn edge(ctx: &egui::Context, ui: &Ui, y: f32) {
    let line = Stroke::new(LINE, colors(ui).divider);
    let painter = ui.painter().with_clip_rect(ctx.screen_rect());
    painter.hline(ctx.screen_rect().x_range(), y, line);
}

fn project_facts(project: &Project) -> String {
    let file = std::path::Path::new(&project.source_path)
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let mut facts = vec![file, "nur gelesen, nie überschrieben".to_owned()];
    facts.extend(counted(project.rooms.len(), "Raum", "Räume"));
    facts.extend(counted(project.radiators.len(), "Heizkörper", "Heizkörper"));
    facts.extend(counted(
        project.floor_circuits.len(),
        "Fußbodenkreis",
        "Fußbodenkreise",
    ));
    facts.push(format!("{} W", number(project.total_heating_load_w(), 0)));
    facts.join(" · ")
}
