//! Fenster von DBR (DanBasic Rust). Gestaltung: 21_DBR-Gestaltung/GESTALTUNG.md.

mod dialog;
mod failure;
mod floor;
mod frame;
mod heat_load;
#[rustfmt::skip]
mod icons;
mod pages;
mod planung;
mod radiators;
mod rooms;
mod settings;
mod status;
mod temperature;
mod theme;
mod widgets;

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Frame, Key, Margin, Modifiers, ScrollArea, Ui, ViewportCommand};

use crate::catalog::{VdiRadiatorRow, load_vdi_radiator_rows};
use crate::fachpruefung::{Befund, project_findings};
use crate::kataloge::{CatalogFolder, STA_FILE, VDI_FILE, search_order};
use crate::model::{Project, ProjectMeta, Room};
use crate::report::write_html_report;
use crate::valve::{ValveRow, load_v41d_family};
use crate::{find_default_project, load_project, save_project_copy};

use dialog::{Answer, Ask, FileQuestion, Purpose};
use failure::Failure;
use settings::Settings;
use status::{Assessment, Message, Status, verdict};
use widgets::{content, number, page_head, quiet, tabs};

pub const CHOOSE_CATALOGS: &str = "Katalogordner wählen";
const PROJECT_FILTER: (&str, &str) = ("DanBasic-Projekt", "*.db3");
const ICON_SIZE: u32 = 256;

pub fn run(initial: Option<PathBuf>) -> anyhow::Result<()> {
    eframe::run_native(
        "DBR",
        window_options(),
        Box::new(move |cc| Ok(Box::new(DbrApp::new(cc, initial)))),
    )
    .map_err(|error| anyhow::anyhow!("Das Fenster lässt sich nicht öffnen. DBR braucht OpenGL 2.0 oder neuer, meist hilft ein aktueller Grafiktreiber. ({error})"))
}

fn window_options() -> eframe::NativeOptions {
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/dbr-256.rgba").to_vec(),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 880.0])
            .with_min_inner_size([1000.0, 680.0])
            .with_icon(icon),
        ..Default::default()
    }
}

/// Projektname als Dateinamensteil, nur ASCII.
fn safe_file_name(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

/// Erster freier Name `dbr-bearbeitet-<Projekt>[-n].db3` im Ordner.
fn free_copy_path(directory: &Path, project_name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let safe_name = safe_file_name(project_name);
    (1..10_000u32)
        .map(|counter| {
            let suffix = if counter == 1 {
                String::new()
            } else {
                format!("-{counter}")
            };
            directory.join(format!("dbr-bearbeitet-{safe_name}{suffix}.db3"))
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| directory.join("dbr-bearbeitet.db3"))
}

/// Ordner der Projektdatei, Vorschlag für Kopien und Bericht.
fn project_folder(project: &Project) -> PathBuf {
    let source = Path::new(&project.source_path);
    source.parent().unwrap_or(Path::new("")).to_path_buf()
}

fn suggested_copy_name(project: &Project) -> String {
    let path = free_copy_path(&project_folder(project), &project.name, |path| {
        path.exists()
    });
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn same_file(a: &Path, b: &Path) -> bool {
    let canonical = |path: &Path| std::fs::canonicalize(path).ok();
    canonical(a).is_some_and(|a| canonical(b) == Some(a))
}

/// Woher Kataloge, Beispielprojekt, gemerkte Angaben und Dateiwahl kommen.
struct Sources {
    /// Suchreihenfolge nach dem gewählten Ordner.
    catalog_folders: Vec<CatalogFolder>,
    default_project: fn() -> Option<PathBuf>,
    settings: Settings,
    ask: Ask,
}

impl Sources {
    fn installed() -> Self {
        Self {
            catalog_folders: search_order(std::env::current_exe().ok().as_deref()),
            default_project: find_default_project,
            settings: Settings::of_user(),
            ask: Box::new(dialog::ask_windows),
        }
    }
}

/// Heizkörperkatalog im Speicher und der Ordner, aus dem er stammt.
struct Catalogs {
    folder: CatalogFolder,
    rows: Vec<VdiRadiatorRow>,
}

/// Lädt nur vollständige Ordner. Beide Dateien müssen lesbar sein.
fn load_catalogs(folder: &CatalogFolder) -> Result<Catalogs, Failure> {
    let missing = folder.missing();
    if !missing.is_empty() {
        return Err(Failure::plain(format!(
            "In {} fehlt {}. {VDI_FILE} und {STA_FILE} müssen nebeneinander liegen.",
            folder.path().display(),
            missing.join(" und ")
        )));
    }
    let rows = load_vdi_radiator_rows(&folder.vdi())
        .map_err(|error| Failure::catalog(VDI_FILE, &error))?;
    check_valve_file(&folder.sta()).map_err(|error| Failure::catalog(STA_FILE, &error))?;
    Ok(Catalogs {
        folder: folder.clone(),
        rows,
    })
}

fn check_valve_file(path: &Path) -> anyhow::Result<()> {
    let valves: i64 =
        crate::db::open_readonly(path)?
            .query_row("SELECT COUNT(*) FROM \"V41D\"", [], |row| row.get(0))?;
    anyhow::ensure!(valves > 0, "V41D ist leer");
    Ok(())
}

/// Inhalt rechts neben der Raumliste.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Room,
    Project,
    AllRooms,
    NotIncluded,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    HeatLoad,
    Radiators,
    Floor,
    Temperatures,
}

const TABS: [(Tab, &str); 4] = [
    (Tab::HeatLoad, "Heizlast"),
    (Tab::Radiators, "Heizkörper"),
    (Tab::Floor, "Fußbodenheizung"),
    (Tab::Temperatures, "Temperaturen"),
];

struct DbrApp {
    editor: Option<planung::Editor>,
    sources: Sources,
    project: Option<Project>,
    /// Zuletzt gesetzter Fenstertitel.
    title: String,
    error: Option<Failure>,
    info: Option<String>,
    view: View,
    selected_room: usize,
    /// Nach einer Pfeiltaste in den sichtbaren Teil der Liste rollen.
    reveal_room: bool,
    active_tab: Tab,
    /// Entwurf zum gewählten Raum. Das Projekt ändert sich erst beim
    /// Übernehmen oder Speichern, ein Raumwechsel verwirft den Entwurf.
    edit_buffer: Option<Room>,
    outdoor_draft: Option<f64>,
    meta_draft: Option<ProjectMeta>,
    catalogs: Option<Catalogs>,
    /// Warum der zuletzt versuchte Ordner nicht taugte.
    catalog_failure: Option<Failure>,
    /// Ventilfamilien zu den Typen im Projekt.
    valve_families: BTreeMap<String, Result<Vec<ValveRow>, String>>,
    /// Seit dem Laden wurden Heizlastfelder durch eigene Rechenwerte ersetzt.
    recalculated: bool,
    /// Fachliche Beurteilung des geladenen Projekts. `None` ohne Katalog.
    findings: Option<Vec<Befund>>,
}

impl DbrApp {
    fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
        let mut app = Self::with_sources(&cc.egui_ctx, Sources::installed());
        if let Some(path) = initial {
            app.open_file(&path);
        }
        app
    }

    fn with_sources(ctx: &egui::Context, sources: Sources) -> Self {
        theme::install(ctx);
        ctx.set_theme(theme::load_choice(&sources.settings));
        let mut app = Self {
            sources,
            editor: None,
            project: None,
            title: String::new(),
            error: None,
            info: None,
            view: View::Room,
            selected_room: 0,
            reveal_room: false,
            active_tab: Tab::Radiators,
            edit_buffer: None,
            outdoor_draft: None,
            meta_draft: None,
            catalogs: None,
            catalog_failure: None,
            valve_families: BTreeMap::new(),
            recalculated: false,
            findings: None,
        };
        app.find_catalogs();
        app
    }

    /// Gewählter Ordner zuerst, dann die übliche Reihenfolge. Fehlt der Katalog,
    /// versucht es jedes Öffnen erneut.
    fn find_catalogs(&mut self) {
        if self.catalogs.is_some() {
            return;
        }
        let chosen = self.sources.settings.read(settings::CATALOGS);
        let order = chosen.map(CatalogFolder::new);
        let order = order.iter().chain(&self.sources.catalog_folders);
        self.catalog_failure = None;
        // Ordner ganz ohne Kataloge sind normal und keine Meldung wert.
        for folder in order.filter(|folder| folder.missing().len() < 2) {
            match load_catalogs(folder) {
                Ok(catalogs) => {
                    self.catalogs = Some(catalogs);
                    self.catalog_failure = None;
                    return;
                }
                Err(failure) => {
                    self.catalog_failure.get_or_insert(failure);
                }
            }
        }
    }

    /// Ordner über eine seiner Dateien wählen und sofort neu beurteilen. Taugt
    /// er nicht, bleibt der bisherige in Gebrauch.
    fn choose_catalogs(&mut self) {
        let used = self
            .catalogs
            .as_ref()
            .map(|c| c.folder.path().to_path_buf());
        let question = FileQuestion {
            purpose: Purpose::Open,
            title: CHOOSE_CATALOGS,
            filter: ("Kataloge aus DanBasic 8", "DB8vdi.db3;db8sta.db3"),
            extension: "db3",
            folder: used,
            name: String::new(),
        };
        let Some(file) = self.ask(&question) else {
            return;
        };
        let folder = file.parent().unwrap_or(Path::new(""));
        match load_catalogs(&CatalogFolder::new(folder)) {
            Ok(catalogs) => {
                self.sources
                    .settings
                    .write(settings::CATALOGS, &folder.to_string_lossy());
                self.catalogs = Some(catalogs);
                self.catalog_failure = None;
                self.assess();
                self.report_success(format!("Kataloge aus {} geladen.", folder.display()));
            }
            Err(failure) => self.error = Some(failure),
        }
    }

    /// `None` bei Abbruch und bei einem Fehler, den die Meldung nennt.
    fn ask(&mut self, question: &FileQuestion) -> Option<PathBuf> {
        let answer: Answer = (self.sources.ask)(question);
        answer.unwrap_or_else(|detail| {
            self.error = Some(Failure::dialog(detail));
            None
        })
    }

    fn choose_theme(&self, ctx: &egui::Context, dark: bool) {
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        theme::store_choice(&self.sources.settings, dark);
    }

    /// Erfolgsmeldung. Eine ältere Fehlermeldung würde sie verdecken.
    fn report_success(&mut self, info: String) {
        self.error = None;
        self.info = Some(info);
    }

    /// Fragt nach dem Ort und schreibt die Kopie. Danach arbeitet die Sitzung
    /// mit ihr weiter. `false` lässt den Entwurf des Aufrufers offen.
    fn save_copy(&mut self, updated: &mut Project, summary: &str) -> bool {
        let source = PathBuf::from(&updated.source_path);
        let question = FileQuestion {
            purpose: Purpose::SaveNew,
            title: "Als Kopie speichern",
            filter: PROJECT_FILTER,
            extension: "db3",
            folder: Some(project_folder(updated)),
            name: suggested_copy_name(updated),
        };
        let Some(destination) = self.ask(&question) else {
            return false;
        };
        let refusal = if same_file(&source, &destination) {
            Some("Die geöffnete Projektdatei wird nie überschrieben. Bitte einen anderen Namen wählen.".to_owned())
        } else if destination.exists() {
            Some(format!(
                "{} gibt es schon. Bitte einen anderen Namen wählen.",
                destination.display()
            ))
        } else {
            None
        };
        if let Some(text) = refusal {
            self.error = Some(Failure::plain(text));
            return false;
        }
        if let Err(error) = save_project_copy(updated, &destination) {
            self.error = Some(Failure::saving_copy(&error));
            return false;
        }
        updated.source_path = destination.display().to_string();
        self.report_success(format!(
            "{summary} Gespeichert als {}. Die bisherige Datei ist unverändert.",
            updated.source_path
        ));
        true
    }

    fn show_view(&mut self, view: View) {
        self.view = view;
        self.info = None;
    }

    /// Wechselt den Raum. Hat er nur Heizkörper oder nur Fußbodenkreise, folgt
    /// der Reiter der vorhandenen Heizfläche.
    fn select_room(&mut self, index: usize) {
        self.show_view(View::Room);
        self.selected_room = index;
        self.edit_buffer = None;
        let project = self.project.as_ref();
        let radiators = project.is_some_and(|p| !p.radiators_for_room(index).is_empty());
        let circuits = project.is_some_and(|p| !p.floor_circuits_for_room(index).is_empty());
        self.active_tab = match self.active_tab {
            Tab::Radiators if !radiators && circuits => Tab::Floor,
            Tab::Floor if !circuits && radiators => Tab::Radiators,
            tab => tab,
        };
    }

    /// Beginnt im zuletzt benutzten Ordner.
    fn choose_project(&mut self) {
        let last = self.sources.settings.read(settings::PROJECTS);
        let question = FileQuestion {
            purpose: Purpose::Open,
            title: "Projekt öffnen",
            filter: if self.project.is_none() {
                planung::OPEN_FILTER
            } else {
                PROJECT_FILTER
            },
            extension: if self.project.is_none() { "dbr" } else { "db3" },
            folder: last
                .map(PathBuf::from)
                .or_else(|| self.project.as_ref().map(project_folder)),
            name: String::new(),
        };
        if let Some(path) = self.ask(&question) {
            self.open_file(&path);
        }
    }

    /// Scheitert das Öffnen, bleibt das bisherige Projekt offen.
    fn open_file(&mut self, path: &Path) {
        if !path.is_file() {
            let text = format!("Die Datei {} gibt es nicht.", path.display());
            self.error = Some(Failure::plain(text));
            return;
        }
        if planung::file::is_dbr(path) {
            self.open_plan(path);
            return;
        }
        match load_project(path) {
            Ok(project) => {
                let folder = project_folder(&project);
                self.sources
                    .settings
                    .write(settings::PROJECTS, &folder.to_string_lossy());
                self.show_project(project);
            }
            Err(error) => self.error = Some(Failure::opening(path, &error)),
        }
    }

    fn load_default(&mut self) {
        match (self.sources.default_project)() {
            Some(path) => self.open_file(&path),
            None => {
                self.error = Some(Failure::plain(
                    "Es wurde kein Beispielprojekt gefunden. DanBasic 8 bringt welche mit, sonst eine eigene Projektdatei öffnen.",
                ));
            }
        }
    }

    fn show_project(&mut self, project: Project) {
        self.find_catalogs();
        self.recalculated = false;
        self.outdoor_draft = None;
        self.meta_draft = None;
        self.error = None;
        self.project = Some(project);
        self.assess();
        self.active_tab = Tab::Radiators;
        self.select_room(0);
    }

    /// Beurteilt das offene Projekt mit den geladenen Katalogen.
    fn assess(&mut self) {
        self.valve_families.clear();
        self.findings = None;
        let (Some(project), Some(catalogs)) = (&self.project, &self.catalogs) else {
            return;
        };
        let sta = catalogs.folder.sta();
        self.valve_families = project
            .radiators
            .iter()
            .filter_map(|radiator| radiator.valve_family_prefix())
            .map(|prefix| {
                let rows = load_v41d_family(&sta, &prefix);
                (prefix, rows.map_err(|error| format!("{error:#}")))
            })
            .collect();
        self.findings = Some(project_findings(project, &catalogs.rows, Some(&sta)));
    }

    fn save_report(&mut self) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let question = FileQuestion {
            purpose: Purpose::SaveOrReplace,
            title: "Bericht speichern",
            filter: ("HTML-Bericht", "*.html"),
            extension: "html",
            folder: Some(project_folder(&project)),
            name: format!("dbr-bericht-{}.html", safe_file_name(&project.name)),
        };
        let Some(path) = self.ask(&question) else {
            return;
        };
        match write_html_report(&project, &path) {
            Ok(()) => self.report_success(format!("Bericht gespeichert: {}", path.display())),
            Err(error) => self.error = Some(Failure::saving_report(&error)),
        }
    }

    /// Strg+O, Strg+E und Dateien, die ins Fenster gezogen werden.
    fn handle_input(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::O)) {
            self.choose_project();
        }
        if ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::E)) {
            self.save_report();
        }
        let dropped = ctx.input(|input| {
            let mut files = input.raw.dropped_files.iter();
            files.find_map(|file| file.path.clone())
        });
        if let Some(path) = dropped {
            self.open_file(&path);
        }
        if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
            widgets::drop_target(ctx);
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.project {
            Some(project) => format!("DBR · {}", project.name),
            None => "DBR".to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn show_workspace(&mut self, ctx: &egui::Context, project: &Project) {
        let ground = theme::palette(ctx.style().visuals.dark_mode).ground;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(ground))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt("inhalt")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let margin = Margin::symmetric(26, 20);
                        Frame::new().inner_margin(margin).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 16.0;
                            self.workspace_content(ui, project);
                        });
                    });
            });
    }

    fn workspace_content(&mut self, ui: &mut Ui, project: &Project) {
        self.show_messages(ui);
        let colors = theme::colors(ui);
        let assessment = self.assessment();
        let verdict = verdict(project, assessment);
        let action = matches!(assessment, Assessment::NoCatalog).then_some(CHOOSE_CATALOGS);
        let (title, facts) = self.page_title(project);
        let clicked = page_head(
            ui,
            (&title, &facts),
            (verdict.title, verdict.status.ink(colors), &verdict.text),
            action,
        );
        if clicked {
            self.choose_catalogs();
        }
        if !project.warnings.is_empty() {
            Message::new(
                Some(Status::Open),
                "Hinweise beim Lesen.",
                project.warnings.join(" "),
            )
            .show(ui);
        }
        match self.view {
            View::Room => self.room_page(ui, project),
            View::Project => self.project_page(ui, project),
            View::AllRooms => self.all_rooms_page(ui, project),
            View::NotIncluded => self.not_included_page(ui),
        }
    }

    /// Titel der Seite und eine Zeile Eckdaten.
    fn page_title(&self, project: &Project) -> (String, String) {
        let page = |title: &str| (title.to_owned(), format!("Projekt {}", project.name));
        match self.view {
            View::Project => page("Projektangaben"),
            View::AllRooms => page("Alle Räume"),
            View::NotIncluded => page("Nicht enthalten"),
            View::Room => project.rooms.get(self.selected_room).map_or_else(
                || page("Kein Raum ausgewählt"),
                |room| {
                    let facts = format!(
                        "Raum {}, {} m², Heizlast {} W",
                        room.room_no,
                        number(room.area_m2, 1),
                        number(room.heating_load_w, 0)
                    );
                    (rooms::short_name(room).to_owned(), facts)
                },
            ),
        }
    }

    fn room_page(&mut self, ui: &mut Ui, project: &Project) {
        let Some(room) = project.rooms.get(self.selected_room) else {
            quiet(ui, "Links einen Raum anklicken.");
            return;
        };
        let active = self.active_tab;
        let clicked = tabs(ui, &TABS, active);
        content(ui, |ui| match active {
            Tab::HeatLoad => self.heat_load_tab(ui, project, room),
            Tab::Radiators => self.radiators_tab(ui, project, room),
            Tab::Floor => self.floor_tab(ui, project, room),
            Tab::Temperatures => self.temperature_tab(ui, project, room),
        });
        if let Some(tab) = clicked {
            self.active_tab = tab;
        }
    }
}

impl eframe::App for DbrApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.plan_frame(ctx) {
            return;
        }
        self.handle_input(ctx);
        if self.plan_frame(ctx) {
            return;
        }
        self.update_title(ctx);
        self.show_header(ctx);
        self.show_footer(ctx);
        if let Some(project) = self.project.clone() {
            self.show_side(ctx, &project);
            self.show_workspace(ctx, &project);
        } else {
            self.show_welcome(ctx);
        }
    }
}
