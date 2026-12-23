//! Eigenständige Raumplanung. Das DBR-Format und die Berechnung sind vom DB3-Prüfer getrennt.
mod ausgabe;
mod betrieb;
mod dynamik;
mod eingabe;
pub(super) mod file;
mod kontrolle;
mod kreise;
mod masche;
mod model;
mod nachweis;
mod netz;
mod produkte;
mod report;
mod technik;
mod verbund;
mod views;
mod zonen;
use super::{
    DbrApp, Failure, FileQuestion, PROJECT_FILTER, Purpose, safe_file_name, settings, theme,
    widgets::{self, ButtonKind, button, number, quiet},
};
use crate::catalog::VdiRadiatorRow;
use eframe::egui::{self, Key, Modifiers, RichText, Ui, ViewportCommand};
use file::Saved;
use model::*;
use std::path::{Path, PathBuf};
pub(super) const OPEN_FILTER: (&str, &str) = ("DBR und DanBasic", "*.dbr;*.db3");
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Room,
    Parts,
    Heat,
    Load,
    Select,
    Water,
}
#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Home,
    Window,
}
pub(super) struct Editor {
    plan: Plan,
    saved: Option<Saved>,
    building: usize,
    room: Option<usize>,
    page: Page,
    exit: Option<Exit>,
    undo: Option<(Plan, Plan)>,
    message: String,
}
impl Editor {
    fn new(plan: Plan) -> Self {
        Self {
            plan,
            saved: None,
            building: 0,
            room: None,
            page: Page::Room,
            exit: None,
            undo: None,
            message: String::new(),
        }
    }
    fn dirty(&self) -> bool {
        self.saved.as_ref().is_none_or(|s| s.plan != self.plan)
    }
    fn folder(&self, app: &DbrApp) -> Option<PathBuf> {
        self.saved
            .as_ref()
            .and_then(|s| s.path.parent().map(PathBuf::from))
            .or_else(|| last_folder(app))
    }
    fn save(&mut self, app: &mut DbrApp, copy: bool) -> bool {
        let old = self.saved.as_ref().filter(|_| !copy);
        let path = match old {
            Some(s) => s.path.clone(),
            None => {
                let q = FileQuestion {
                    purpose: Purpose::SaveNew,
                    title: "DBR-Projekt speichern",
                    filter: ("DBR-Projekt", "*.dbr"),
                    extension: "dbr",
                    folder: self.folder(app),
                    name: format!("{}.dbr", safe_file_name(&self.plan.name)),
                };
                let Some(path) = app.ask(&q) else {
                    return false;
                };
                path
            }
        };
        match Saved::save(&self.plan, &path, old) {
            Ok(saved) => {
                remember(app, &path);
                self.saved = Some(saved);
                self.message.clear();
                true
            }
            Err(e) => {
                self.message = format!("Speichern fehlgeschlagen. {e:#}");
                false
            }
        }
    }
    fn export(&mut self, app: &mut DbrApp) {
        let q = FileQuestion {
            purpose: Purpose::SaveNew,
            title: "Planungsbericht speichern",
            filter: ("HTML-Bericht", "*.html"),
            extension: "html",
            folder: self.folder(app),
            name: format!("{}-Planung.html", safe_file_name(&self.plan.name)),
        };
        if let Some(path) = app.ask(&q) {
            self.message = match report::export(&self.plan, &path) {
                Ok(()) => format!("Bericht gespeichert · {}", path.display()),
                Err(e) => format!("Bericht nicht gespeichert. {e:#}"),
            };
        }
    }
    fn shortcuts(&mut self, app: &mut DbrApp, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.exit = Some(Exit::Window);
        }
        if self.exit.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.save(app, false);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::E)) {
            self.export(app);
        }
    }
    fn confirm(&mut self, app: &mut DbrApp, ctx: &egui::Context) -> bool {
        let Some(exit) = self.exit else { return false };
        let mut leave = !self.dirty();
        if !leave {
            egui::Modal::new("dbr-close".into()).show(ctx, |ui| {
                widgets::heading(ui, "Änderungen speichern?");
                ui.label("Ohne Speichern gehen die letzten Änderungen verloren.");
                ui.horizontal(|ui| {
                    if primary(ui, "Speichern") {
                        leave = self.save(app, false);
                        self.exit = None;
                    }
                    if plain(ui, "Verwerfen") {
                        leave = true;
                    }
                    if plain(ui, "Abbrechen") {
                        self.exit = None;
                    }
                });
            });
        }
        if leave && exit == Exit::Window {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        leave
    }
    fn show(&mut self, app: &mut DbrApp, ctx: &egui::Context) -> bool {
        if self
            .undo
            .as_ref()
            .is_some_and(|(_, after)| after != &self.plan)
        {
            self.undo = None;
        }
        self.plan.distribute();
        self.shortcuts(app, ctx);
        let title = format!(
            "DBR · {}{}",
            self.plan.name,
            if self.dirty() { " *" } else { "" }
        );
        if title != app.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            app.title = title;
        }
        self.header(app, ctx);
        self.footer(ctx);
        self.sidebar(ctx);
        self.workspace(
            ctx,
            app.catalogs.as_ref().map_or(&[], |c| c.rows.as_slice()),
        );
        self.plan.distribute();
        self.confirm(app, ctx)
    }
}
fn plain(ui: &mut Ui, name: &str) -> bool {
    button(ui, None, name, ButtonKind::Plain).clicked()
}
fn primary(ui: &mut Ui, name: &str) -> bool {
    button(ui, None, name, ButtonKind::Primary).clicked()
}
fn last_folder(app: &DbrApp) -> Option<PathBuf> {
    app.sources
        .settings
        .read(settings::PROJECTS)
        .map(PathBuf::from)
}
fn remember(app: &DbrApp, path: &Path) {
    if let Some(folder) = path.parent() {
        app.sources
            .settings
            .write(settings::PROJECTS, &folder.to_string_lossy());
    }
}
impl DbrApp {
    pub(super) fn start_plan(&mut self) {
        self.activate(Editor::new(Plan::new()));
    }
    fn activate(&mut self, editor: Editor) {
        self.project = None;
        self.error = None;
        self.info = None;
        self.editor = Some(editor);
    }
    pub(super) fn open_plan(&mut self, path: &Path) {
        match Saved::open(path) {
            Ok(saved) => {
                remember(self, path);
                let mut editor = Editor::new(saved.plan.clone());
                editor.saved = Some(saved);
                self.activate(editor);
            }
            Err(e) => self.error = Some(Failure::plain(format!("Öffnen fehlgeschlagen. {e:#}"))),
        }
    }
    pub(super) fn import_plan(&mut self) {
        let q = FileQuestion {
            purpose: Purpose::Open,
            title: "DanBasic importieren",
            filter: PROJECT_FILTER,
            extension: "db3",
            folder: last_folder(self),
            name: String::new(),
        };
        if let Some(path) = self.ask(&q) {
            match crate::load_project(&path) {
                Ok(project) => self.convert_plan(&project),
                Err(e) => self.error = Some(Failure::opening(&path, &e)),
            }
        }
    }
    pub(super) fn convert_plan(&mut self, project: &crate::model::Project) {
        let plan = Plan::import(project);
        if let Err(e) = plan.validate() {
            self.error = Some(Failure::plain(format!("Import abgebrochen. {e}")));
            return;
        }
        let mut editor = Editor::new(plan);
        editor.message="Import als Entwurf · Raumlasten als Vorgabe. Bauteile und Leistungen prüfen. Das Original bleibt unverändert.".into();
        self.activate(editor);
    }
    pub(super) fn plan_frame(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut editor) = self.editor.take() else {
            return false;
        };
        if let Some(error) = self.error.take() {
            editor.message = format!("{} {}", error.text, error.detail);
        }
        if !editor.show(self, ctx) {
            self.editor = Some(editor);
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_load_and_surface_balance() {
        let mut r = Space::new("101".into());
        r.length = 5.;
        r.width = 4.;
        r.height = 2.5;
        r.parts.push(Part {
            detail: Default::default(),
            internal: false,
            name: "Wand".into(),
            area: 12.,
            u: 0.5,
            boundary: Default::default(),
            adjacent: None,
        });
        r.parts.push(Part {
            detail: Default::default(),
            internal: false,
            name: "Innen".into(),
            area: 10.,
            u: 0.8,
            boundary: Default::default(),
            adjacent: Some(15.),
        });
        assert_eq!(r.area(), 20.);
        assert_eq!(r.transmission(-10.), 220.);
        assert!((r.ventilation(-10.) - 255.).abs() < 1e-8);
        assert!((r.demand(-10.).unwrap() - 475.).abs() < 1e-8);
        assert_eq!(r.balance(-10.), "Leistung offen");
        r.emitters.push(Emitter::new("Heizkörper"));
        assert_eq!(r.power(), None);
        r.manual = Some(500.);
        r.emitters[0].watts = 220.;
        r.emitters[0].quantity = 2;
        assert_eq!(r.balance(-10.), "60 W fehlen");
        r.emitters[0].watts = 270.;
        assert_eq!(r.balance(-10.), "40 W Reserve");
        r.emitters[0].back = 60.;
        assert_eq!(r.power(), None);
    }
    #[test]
    fn import_and_roundtrip_all_samples() {
        for i in 1..=5 {
            let path =
                Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("testdata/sample{i}/ddb8.db3"));
            let source = crate::load_project(&path).unwrap();
            let p = Plan::import(&source);
            p.validate().unwrap();
            let b = &p.buildings[0];
            assert_eq!(b.rooms.len(), source.rooms.len());
            assert_eq!(
                b.rooms.iter().map(|r| r.emitters.len()).sum::<usize>(),
                source.radiators.len() + source.floor_circuits.len()
            );
            assert!(report::render(&p).contains("Vorplanung"));
        }
    }
    #[test]
    fn native_files_are_versioned_and_never_replace_foreign_files() {
        let mut plan = Plan::new();
        let mut room = Space::new("001".into());
        room.name = "<script>".into();
        room.parts.push(Part {
            detail: Default::default(),
            internal: false,
            name: "Dach".into(),
            area: 5.,
            u: 0.15,
            boundary: Default::default(),
            adjacent: None,
        });
        plan.buildings[0].rooms.push(room);
        let html = report::render(&plan);
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script>"));
        let file = std::env::temp_dir().join("plan-neu.dbr");
        assert!(Saved::save(&plan, Path::new("projekt.db3"), None).is_err());
        let saved = Saved::save(&plan, &file, None).unwrap();
        assert!(Saved::save(&plan, &file, None).is_err());
        assert!(Saved::open(&file).unwrap().plan == plan);
        assert!(report::export(&plan, &file).is_err());
        plan.format = "unbekannt".into();
        assert!(Saved::save(&plan, &file, Some(&saved)).is_err());
        plan.format = VERSION.into();
        plan.buildings.clear();
        assert!(plan.validate().is_err());
    }
}
