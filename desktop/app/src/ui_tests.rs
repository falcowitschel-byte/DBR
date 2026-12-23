//! Bedienung der Oberfläche ohne Fenster: egui rechnet das Bild, die Tests
//! klicken, tippen und lesen die ausgegebenen Texte. Sollwerte stammen aus den
//! gespeicherten Originalwerten der Beispiele oder sind von Hand gerechnet.
//! Das echte Fenster (`run`) startet und schließt `abdeckung/ui.sh`, denn winit
//! verlangt den Hauptfaden und den belegt hier das Testprogramm.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::OnceLock;

use eframe::egui::{
    Color32, Event, Modifiers, PointerButton, Pos2, Rect, Shape, Theme, ThemePreference, vec2,
};
use rusqlite::{Connection, params};

use super::status::{Assessment, Place, explain, radiator_data_consistent};
use super::theme::{DARK, LIGHT};
use super::widgets::{decimal_commas, number, parse_number};
use super::*;
use crate::calc::recalculate_standard;
use crate::fachpruefung::{Stufe, brauchbar};
use crate::kataloge;
use crate::model::Level;

const USABLE: &str = "Auslegung verwendbar";
const UNUSABLE: &str = "Auslegung nicht verwendbar";
const INCOMPLETE: &str = "Auslegung nicht vollständig beurteilt";
const OUTDATED: &str = "Auslegung veraltet";
const TECHNICAL: &str = "Technische Einzelheiten";
const EDIT_ROOM: &str = "Raum bearbeiten";
const SAVE_COPY: &str = "Als Kopie speichern";
const CANCEL: &str = "Abbrechen";
const APPLY: &str = "Übernehmen";
const APPLY_OUTDOOR: &str = "Alle Räume neu berechnen";
const EDIT_OUTDOOR: &str = "Außentemperatur ändern";
const EDIT_META: &str = "Angaben ändern";
const MATCHES: &str = "Sie stimmt mit dem Wert aus DanBasic überein.";
const NOT_SAVED: &str = "Die Kopie wurde nicht gespeichert.";
const NO_ROW: &str = "nicht berechenbar (Katalogzeile fehlt oder mehrdeutig)";

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

fn sample(number: usize) -> Project {
    load_project(data(&format!("sample{number}/ddb8.db3"))).unwrap()
}

/// Ordner mit den Katalogauszügen unter ihren richtigen Namen.
fn catalog_folder() -> CatalogFolder {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    let folder = FOLDER.get_or_init(|| {
        let folder = std::env::temp_dir().join(format!("dbr-ui-kataloge-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (sample, name) in [
            ("vdi-catalog-sample.db3", VDI_FILE),
            ("db8sta-v41d-sample.db3", STA_FILE),
        ] {
            std::fs::copy(data(sample), folder.join(name)).unwrap();
        }
        folder
    });
    CatalogFolder::new(folder)
}

/// Beantwortet Dateidialoge der Reihe nach und merkt sich die Fragen.
#[derive(Clone, Default)]
struct Dialogs {
    answers: Rc<RefCell<VecDeque<Answer>>>,
    questions: Rc<RefCell<Vec<FileQuestion>>>,
}

impl Dialogs {
    fn ask(&self) -> Ask {
        let Self { answers, questions } = self.clone();
        Box::new(move |question| {
            questions.borrow_mut().push(question.clone());
            let answer = answers.borrow_mut().pop_front();
            answer.unwrap_or_else(|| panic!("unerwarteter Dialog: {question:?}"))
        })
    }

    fn choose(&self, path: impl Into<PathBuf>) {
        self.answers.borrow_mut().push_back(Ok(Some(path.into())));
    }

    fn cancel(&self) {
        self.answers.borrow_mut().push_back(Ok(None));
    }

    fn last(&self) -> FileQuestion {
        self.questions.borrow().last().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.questions.borrow().len()
    }
}

fn sample_sources() -> Sources {
    Sources {
        catalog_folders: vec![catalog_folder()],
        default_project: || None,
        settings: Settings::default(),
        ask: Dialogs::default().ask(),
    }
}

fn no_catalogs() -> Sources {
    Sources {
        catalog_folders: vec![CatalogFolder::new("gibt-es-nicht")],
        ..sample_sources()
    }
}

/// Projektkopie in eigenem Ordner. Der Ordnername ist zugleich Projektname und
/// damit Teil der vorgeschlagenen Dateinamen.
struct Copy {
    directory: PathBuf,
    name: String,
}

impl Copy {
    fn new(name: &str, number: usize) -> Self {
        let name = format!("dbr-ui-{}-{name}", std::process::id());
        let directory = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&directory).unwrap();
        let source = data(&format!("sample{number}/ddb8.db3"));
        std::fs::copy(source, directory.join("ddb8.db3")).unwrap();
        Self { directory, name }
    }

    fn path(&self) -> PathBuf {
        self.directory.join("ddb8.db3")
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }

    fn load(&self) -> Project {
        load_project(self.path()).unwrap()
    }

    fn output(&self, suffix: &str) -> PathBuf {
        self.directory
            .join(format!("dbr-bearbeitet-{}{suffix}.db3", self.name))
    }

    fn report(&self) -> PathBuf {
        self.directory
            .join(format!("dbr-bericht-{}.html", self.name))
    }

    /// Schreibt Bytes in den ersten Datensatz der Tabelle.
    fn patch(&self, table: &str, offset: usize, bytes: &[u8]) {
        let db = Connection::open(self.path()).unwrap();
        let (key, mut blob): (String, Vec<u8>) = db
            .query_row(
                &format!("SELECT KEY, DATEN FROM {table} ORDER BY KEY LIMIT 1"),
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        blob[offset..offset + bytes.len()].copy_from_slice(bytes);
        db.execute(
            &format!("UPDATE {table} SET DATEN=? WHERE KEY=?"),
            params![blob, key],
        )
        .unwrap();
    }

    /// Offene Transaktion neben der Quelle: Speichern muss scheitern.
    fn block_saving(&self) {
        std::fs::write(self.directory.join("ddb8.db3-wal"), b"offen").unwrap();
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

struct Picture {
    texts: Vec<(String, Rect)>,
    boxes: Vec<(Rect, Color32, Color32)>,
}

impl Picture {
    fn collect(&mut self, shape: &Shape) {
        match shape {
            Shape::Text(text) if !text.galley.text().is_empty() => self
                .texts
                .push((text.galley.text().to_owned(), text.visual_bounding_rect())),
            Shape::Rect(rect) => self.boxes.push((rect.rect, rect.fill, rect.stroke.color)),
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| self.collect(shape)),
            _ => {}
        }
    }
}

/// Oberfläche mit fester Bildfläche, groß genug für alle Texte.
struct Bench {
    app: DbrApp,
    ctx: egui::Context,
    dialogs: Dialogs,
    frame: eframe::Frame,
    time: f64,
    size: egui::Vec2,
    system: Option<Theme>,
    picture: Picture,
    titles: Vec<String>,
    /// Wann egui von sich aus das nächste Bild verlangt.
    repaint: std::time::Duration,
}

impl Bench {
    fn new(mut sources: Sources) -> Self {
        let ctx = egui::Context::default();
        let dialogs = Dialogs::default();
        sources.ask = dialogs.ask();
        let mut bench = Self {
            app: DbrApp::with_sources(&ctx, sources),
            ctx,
            dialogs,
            frame: eframe::Frame::_new_kittest(),
            time: 0.0,
            size: vec2(1600.0, 6000.0),
            system: None,
            picture: Picture {
                texts: Vec::new(),
                boxes: Vec::new(),
            },
            titles: Vec::new(),
            repaint: std::time::Duration::MAX,
        };
        bench.settle();
        bench
    }

    fn with(sources: Sources, project: Project, tab: Tab) -> Self {
        let mut bench = Self::new(sources);
        bench.app.show_project(project);
        bench.app.active_tab = tab;
        bench.settle();
        bench
    }

    fn project(project: Project, tab: Tab) -> Self {
        Self::with(sample_sources(), project, tab)
    }

    fn run(&mut self, seconds: f64, mut input: egui::RawInput) {
        self.time += seconds;
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, self.size));
        input.time = Some(self.time);
        input.system_theme = self.system;
        let output = self.ctx.run(input, |ctx| {
            eframe::App::update(&mut self.app, ctx, &mut self.frame);
        });
        self.picture.texts.clear();
        self.picture.boxes.clear();
        for clipped in &output.shapes {
            self.picture.collect(&clipped.shape);
        }
        for viewport in output.viewport_output.values() {
            self.repaint = viewport.repaint_delay;
            for command in &viewport.commands {
                if let ViewportCommand::Title(title) = command {
                    self.titles.push(title.clone());
                }
            }
        }
    }

    fn frame(&mut self, seconds: f64, events: Vec<Event>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        self.run(seconds, input);
    }

    /// Tabellen brauchen zwei Bilder für ihre Breiten.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(1.0, Vec::new());
        }
    }

    fn click_at(&mut self, pos: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(1.0, vec![Event::PointerMoved(pos)]);
        self.frame(0.1, vec![button(true)]);
        self.frame(0.1, vec![button(false)]);
        self.frame(0.1, vec![Event::PointerGone]);
        self.settle();
    }

    fn positions(&self, text: &str) -> Vec<Rect> {
        let texts = self.picture.texts.iter();
        texts
            .filter(|(found, _)| found == text)
            .map(|(_, rect)| *rect)
            .collect()
    }

    fn position(&self, text: &str) -> Rect {
        *self
            .positions(text)
            .first()
            .unwrap_or_else(|| panic!("{text:?} fehlt in {:#?}", self.picture.texts))
    }

    fn click(&mut self, text: &str) {
        self.click_at(self.position(text).center());
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.run(
            0.1,
            egui::RawInput {
                events: vec![event],
                modifiers,
                ..Default::default()
            },
        );
        self.settle();
    }

    /// Feld anklicken, Inhalt ersetzen, mit Enter abschließen.
    fn enter_at(&mut self, pos: Pos2, text: &str) {
        self.click_at(pos);
        self.key(Key::A, Modifiers::COMMAND);
        self.frame(0.1, vec![Event::Text(text.to_owned())]);
        self.key(Key::Enter, Modifiers::NONE);
    }

    /// Texte rechts neben der Beschriftung in derselben Zeile.
    fn right_of(&self, anchor: Rect) -> Vec<(String, Rect)> {
        let mut row: Vec<_> = self
            .picture
            .texts
            .iter()
            .filter(|(_, rect)| {
                let level = (rect.center().y - anchor.center().y)
                    .abs()
                    .min((rect.top() - anchor.top()).abs());
                level < 8.0 && rect.left() > anchor.right()
            })
            .cloned()
            .collect();
        row.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        row
    }

    /// Zeile zum letzten Vorkommen (die Raumliste steht links davon).
    fn row(&self, label: &str) -> Vec<String> {
        self.position(label);
        let anchor = *self.positions(label).last().unwrap();
        self.right_of(anchor)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    /// Zeilen zu jedem Vorkommen der Beschriftung.
    fn rows(&self, label: &str) -> Vec<Vec<String>> {
        let texts = |anchor| self.right_of(anchor).into_iter().map(|(text, _)| text);
        self.positions(label)
            .into_iter()
            .map(|anchor| texts(anchor).collect())
            .collect()
    }

    fn value(&self, label: &str) -> String {
        self.row(label)[0].clone()
    }

    fn enter_beside(&mut self, label: &str, column: usize, text: &str) {
        let anchor = *self.positions(label).last().unwrap();
        let pos = self.right_of(anchor)[column].1.center();
        self.enter_at(pos, text);
    }

    fn has(&self, text: &str) -> bool {
        !self.positions(text).is_empty()
    }

    fn contains(&self, part: &str) -> bool {
        let mut texts = self.picture.texts.iter();
        texts.any(|(found, _)| found.contains(part))
    }

    fn line(&self, part: &str) -> String {
        let mut texts = self.picture.texts.iter();
        texts
            .find(|(found, _)| found.contains(part))
            .map(|(text, _)| text.clone())
            .unwrap_or_else(|| panic!("{part:?} fehlt in {:#?}", self.picture.texts))
    }

    fn open_details(&mut self) {
        self.click(TECHNICAL);
    }

    fn dark(&self) -> bool {
        self.ctx.style().visuals.dark_mode
    }

    fn status(&self, index: usize) -> Status {
        let project = self.app.project.as_ref().unwrap();
        self.app.assessment().room_status(project, index)
    }

    /// Nach einer eigenen Rechnung gilt kein früheres Urteil mehr.
    fn assert_outdated(&self) {
        assert!(self.has(OUTDATED));
        assert!(!self.has(USABLE) && !self.has(UNUSABLE) && !self.contains(MATCHES));
        assert_eq!(self.status(0), Status::Open);
    }
}

// --- Zahlen, Dateinamen, Theme -------------------------------------------------

#[test]
fn numbers_are_written_and_read_in_german() {
    assert_eq!(number(1290.705, 0), "1.291");
    assert_eq!(number(-10.0, 1), "-10,0");
    assert_eq!(number(-0.04, 1), "0,0", "kein Minus vor null");
    assert_eq!(
        decimal_commas("60.9 kg/h. DB8.EXE 1.5"),
        "60,9 kg/h. DB8.EXE 1,5"
    );
    assert_eq!(decimal_commas(".5 und 5."), ".5 und 5.");
    for (text, value) in [("1.290,5", 1290.5), (" 21,5 ", 21.5), ("21.5", 21.5)] {
        assert_eq!(parse_number(text), Some(value));
    }
    for text in ["", "zwanzig", "NaN", "inf"] {
        assert_eq!(parse_number(text), None, "{text}");
    }
}

#[test]
fn file_names_keep_ascii_and_count_up_to_the_first_free_one() {
    assert_eq!(safe_file_name("Haus-1_a.b Größe/3"), "Haus-1_a.b_Gr__e_3");
    let directory = Path::new("ordner");
    let free = |taken: usize| {
        let used = std::cell::Cell::new(0);
        free_copy_path(directory, "P", |_| {
            used.set(used.get() + 1);
            used.get() <= taken
        })
    };
    assert_eq!(free(0), directory.join("dbr-bearbeitet-P.db3"));
    assert_eq!(free(2), directory.join("dbr-bearbeitet-P-3.db3"));
    // Alle 9.999 Namen vergeben: fester Name, das Speichern lehnt ihn ab, falls belegt.
    assert_eq!(free(usize::MAX), directory.join("dbr-bearbeitet.db3"));
}

/// Kontrastverhältnis nach WCAG 2.
fn contrast(a: Color32, b: Color32) -> f64 {
    let luminance = |color: Color32| {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn every_text_reaches_a_contrast_of_four_and_a_half() {
    assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 1e-9);
    assert_eq!(theme::rgb(0x123456), Color32::from_rgb(0x12, 0x34, 0x56));
    for colors in [&LIGHT, &DARK] {
        let mut pairs = vec![
            (colors.on_accent, colors.accent),
            (colors.on_accent, colors.accent_hover),
        ];
        for back in [colors.ground, colors.side, colors.hover] {
            let inks = [
                colors.text,
                colors.quiet,
                colors.accent,
                colors.blocked,
                colors.open,
                colors.covered,
            ];
            pairs.extend(inks.map(|ink| (ink, back)));
        }
        for (ink, back) in pairs {
            assert!(contrast(ink, back) >= 4.5, "{ink:?} auf {back:?}");
        }
    }
}

/// WCAG 1.4.11: Zeichen und Rahmen von Bedienelementen, Auswahl und Fokus.
#[test]
fn controls_and_selection_reach_a_contrast_of_three() {
    for dark in [false, true] {
        let colors = theme::palette(dark);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let theme = if dark { Theme::Dark } else { Theme::Light };
        let widgets = ctx.style_of(theme).visuals.widgets.clone();
        let mut pairs = vec![("Hauptknopf", colors.accent, colors.ground)];
        for back in [colors.ground, colors.side, colors.hover] {
            pairs.extend([
                ("Fokus, Auswahlmarke und Reiter", colors.accent, back),
                ("Feldrahmen", widgets.inactive.bg_stroke.color, back),
                (
                    "Feldrahmen beim Zeigen",
                    widgets.hovered.bg_stroke.color,
                    back,
                ),
                ("Feldrahmen mit Fokus", widgets.active.bg_stroke.color, back),
                ("Häkchen", widgets.inactive.fg_stroke.color, back),
                ("Sperre", colors.blocked, back),
                ("Offen", colors.open, back),
                ("Ausreichend", colors.covered, back),
            ]);
        }
        for (what, ink, back) in pairs {
            let ratio = contrast(ink, back);
            assert!(ratio >= 3.0, "{what}, dunkel {dark}: {ratio:.2}");
        }
    }
}

#[test]
fn theme_follows_the_system_until_the_user_chooses() {
    let copy = Copy::new("thema", 1);
    let folder = copy.directory.join("DBR");
    let file = folder.join(settings::THEME);
    let remembered = Settings::in_folder(folder);
    let sources = || Sources {
        settings: remembered.clone(),
        ..sample_sources()
    };
    let mut bench = Bench::new(sources());
    assert!(!bench.dark(), "ohne Systemangabe hell");
    for (system, dark) in [(Theme::Dark, true), (Theme::Light, false)] {
        bench.system = Some(system);
        bench.settle();
        assert_eq!(bench.dark(), dark);
    }
    let header = |bench: &Bench, color: Color32| {
        bench
            .picture
            .boxes
            .iter()
            .any(|(_, fill, _)| *fill == color)
    };
    assert!(header(&bench, LIGHT.ground) && !header(&bench, DARK.ground));
    bench.click("Dunkel");
    assert!(bench.dark() && header(&bench, DARK.ground));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "dunkel");

    // Nächster Start auf einem hellen System: Die Wahl gilt weiter.
    let mut bench = Bench::new(sources());
    bench.system = Some(Theme::Light);
    bench.settle();
    assert!(bench.dark());
    bench.click("Hell");
    assert!(!bench.dark());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hell");
    assert_eq!(theme::load_choice(&remembered), ThemePreference::Light);
    assert_eq!(
        theme::load_choice(&Settings::default()),
        ThemePreference::System
    );

    // Ohne Ablageort gilt die Wahl bis zum Schließen.
    let mut bench = Bench::new(sample_sources());
    bench.click("Dunkel");
    assert!(bench.dark() && bench.app.error.is_none());
}

#[test]
fn house_fonts_come_first_and_keep_the_standard_fonts_as_fallback() {
    let bench = Bench::new(sample_sources());
    bench.ctx.fonts(|fonts| {
        let families = fonts.lock().fonts.definitions().families.clone();
        for (family, first) in [
            (egui::FontFamily::Proportional, "dbr-text"),
            (theme::bold(15.0).family, "dbr-fett"),
        ] {
            assert_eq!(families[&family][0], first);
            assert!(families[&family].len() > 1);
        }
    });
    let digit = |digit| {
        bench
            .ctx
            .fonts(|fonts| fonts.glyph_width(&theme::regular(15.0), digit))
    };
    assert!(
        ('0'..='9').all(|other| digit(other) == digit('0')),
        "gleich breite Ziffern"
    );
}

// --- Start, Öffnen, Ziehen ------------------------------------------------------

#[test]
fn start_shows_the_given_project_or_the_welcome_page() {
    let options = window_options().viewport;
    assert_eq!(options.min_inner_size, Some(vec2(1000.0, 680.0)));
    let icon = options.icon.unwrap();
    assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    assert!(
        icon.rgba
            .chunks(4)
            .any(|pixel| pixel == [0x46, 0x31, 0x8f, 255])
    );

    let context = eframe::CreationContext::_new_kittest(egui::Context::default());
    let given = DbrApp::new(&context, Some(data("sample5/ddb8.db3")));
    assert_eq!(given.project.unwrap().floor_circuits.len(), 6);
    let empty = DbrApp::new(&context, None);
    assert!(empty.project.is_none());
    // Ohne installiertes DanBasic fehlt der Katalog und damit das Urteil.
    let installed = kataloge::default_folder().missing().is_empty();
    assert_eq!(empty.catalogs.is_some(), installed);
}

#[test]
fn welcome_page_leads_to_a_project() {
    let mut bench = Bench::new(no_catalogs());
    assert_eq!(bench.titles, ["DBR"]);
    assert!(bench.has("DanBasic Rust") && bench.has(frame::DISCLAIMER));
    assert!(bench.has("Keine Projektdatei geöffnet") && !bench.has("Bericht"));
    assert!(bench.contains("Die Kataloge fehlen. DB8vdi.db3 und db8sta.db3 aus DanBasic 8"));
    bench.click("Beispielprojekt");
    assert!(bench.contains("Vorgang nicht ausgeführt. Es wurde kein Beispielprojekt gefunden."));
    assert!(!bench.has(TECHNICAL), "nichts zu ergänzen");

    // Die Kataloge liegen inzwischen da: Das Öffnen findet sie ohne Neustart.
    bench.app.sources.catalog_folders = vec![catalog_folder()];
    bench.dialogs.choose(data("sample1/ddb8.db3"));
    bench.click("Projekt öffnen");
    assert_eq!(bench.titles, ["DBR", "DBR · sample1"]);
    assert!(bench.has(USABLE) && !bench.contains("Vorgang nicht ausgeführt."));
    let facts = "ddb8.db3 · nur gelesen, nie überschrieben · 11 Räume · 14 Heizkörper · 11.681 W";
    assert!(bench.has(facts));

    bench.app.sources.default_project = || Some(data("sample5/ddb8.db3"));
    bench.app.project = None;
    bench.settle();
    bench.click("Beispielprojekt");
    assert_eq!(bench.titles.last().unwrap(), "DBR · sample5");
}

#[test]
fn opening_asks_windows_and_keeps_the_project_on_errors() {
    let copy = Copy::new("oeffnen", 2);
    let remembered = Settings::in_folder(copy.directory.join("DBR"));
    let sources = Sources {
        settings: remembered.clone(),
        ..sample_sources()
    };
    let mut bench = Bench::with(sources, sample(1), Tab::HeatLoad);
    bench.dialogs.cancel();
    bench.click("Öffnen");
    let question = bench.dialogs.last();
    assert_eq!(
        (question.purpose, question.title),
        (Purpose::Open, "Projekt öffnen")
    );
    assert_eq!(question.filter, ("DanBasic-Projekt", "*.db3"));
    assert_eq!(
        question.folder,
        Some(data("sample1")),
        "Ordner des offenen Projekts"
    );
    assert!(
        bench.app.error.is_none() && bench.app.info.is_none(),
        "Abbruch ist kein Fehler"
    );

    bench.dialogs.choose(copy.path());
    bench.key(Key::O, Modifiers::COMMAND);
    assert_eq!(bench.app.project.as_ref().unwrap().name, copy.name);
    // Ab jetzt beginnt der Dialog dort, auch nach einem Neustart.
    let mut next = Bench::new(Sources {
        settings: remembered,
        ..sample_sources()
    });
    next.dialogs.cancel();
    next.key(Key::O, Modifiers::COMMAND);
    assert_eq!(next.dialogs.last().folder, Some(copy.directory.clone()));

    bench.dialogs.choose("weg.db3");
    bench.click("Öffnen");
    assert!(bench.has("Vorgang nicht ausgeführt. Die Datei weg.db3 gibt es nicht."));
    assert_eq!(bench.app.project.as_ref().unwrap().name, copy.name);

    let broken = "CommDlgExtendedError 0x0002".to_owned();
    bench.dialogs.answers.borrow_mut().push_back(Err(broken));
    bench.click("Öffnen");
    assert!(bench.contains("Der Dateidialog von Windows ließ sich nicht öffnen."));
    assert!(!bench.contains("0x0002"));
    bench.click(TECHNICAL);
    assert!(bench.has("CommDlgExtendedError 0x0002"));
}

/// Ordner mit frei gewähltem Inhalt der beiden Katalogdateien.
fn write_catalogs(folder: &Path, vdi: Option<&Path>, sta: Option<&Path>) {
    std::fs::create_dir_all(folder).unwrap();
    for (source, name) in [(vdi, VDI_FILE), (sta, STA_FILE)] {
        if let Some(source) = source {
            std::fs::copy(source, folder.join(name)).unwrap();
        }
    }
}

#[test]
fn a_chosen_catalog_folder_is_used_at_once_and_remembered() {
    let copy = Copy::new("kataloge", 1);
    let good = copy.directory.join("Gewählt");
    let sample_folder = catalog_folder();
    write_catalogs(
        &good,
        Some(&sample_folder.vdi()),
        Some(&sample_folder.sta()),
    );
    let remembered = Settings::in_folder(copy.directory.join("DBR"));
    let sources = |folders| Sources {
        catalog_folders: folders,
        settings: remembered.clone(),
        ..sample_sources()
    };
    let mut bench = Bench::with(sources(Vec::new()), sample(1), Tab::Radiators);
    assert!(bench.has("Auslegung nicht beurteilt"));
    bench.dialogs.cancel();
    bench.click(CHOOSE_CATALOGS);
    let question = bench.dialogs.last();
    assert_eq!(question.purpose, Purpose::Open);
    assert_eq!(question.filter.1, "DB8vdi.db3;db8sta.db3");
    assert!(bench.has("Auslegung nicht beurteilt") && bench.app.error.is_none());

    bench.dialogs.choose(good.join(STA_FILE));
    bench.click(CHOOSE_CATALOGS);
    assert!(bench.has(USABLE) && !bench.has(CHOOSE_CATALOGS));
    let done = format!("Erledigt. Kataloge aus {} geladen.", good.display());
    assert!(bench.has(&done));

    // Nächster Start: Der gewählte Ordner geht der üblichen Suche vor.
    let mut bench = Bench::with(sources(vec![catalog_folder()]), sample(1), Tab::Radiators);
    bench.click("Projektangaben");
    assert!(bench.has(&format!("Kataloge aus {}", good.display())));

    // Ändern beginnt im benutzten Ordner. Ein untauglicher ändert nichts.
    let half = copy.directory.join("halb");
    write_catalogs(&half, Some(&sample_folder.vdi()), None);
    bench.dialogs.choose(half.join(VDI_FILE));
    bench.click("Ändern");
    assert_eq!(bench.dialogs.last().folder.as_deref(), Some(good.as_path()));
    assert!(
        bench.contains("fehlt db8sta.db3. DB8vdi.db3 und db8sta.db3 müssen nebeneinander liegen.")
    );
    assert!(bench.has(USABLE) && bench.has(&format!("Kataloge aus {}", good.display())));

    // Ist er verschwunden, gilt wieder die übliche Suche.
    std::fs::remove_dir_all(&good).unwrap();
    let mut bench = Bench::with(sources(vec![catalog_folder()]), sample(1), Tab::Radiators);
    bench.click("Projektangaben");
    let usual = format!("Kataloge aus {}", sample_folder.path().display());
    assert!(bench.has(&usual) && bench.has(USABLE));
}

#[test]
fn a_new_catalog_does_not_revive_an_outdated_verdict() {
    let mut bench = Bench::with(no_catalogs(), sample(1), Tab::Radiators);
    bench.dialogs.choose(catalog_folder().vdi());
    bench.app.recalculated = true;
    bench.app.choose_catalogs();
    bench.settle();
    bench.assert_outdated();
}

#[test]
fn broken_catalogs_are_explained_and_the_next_folder_is_tried() {
    let copy = Copy::new("defekt", 1);
    let good = catalog_folder();
    let text = data("db8-einrohr-probe-golden.json");
    let empty = copy.directory.join("leer.db3");
    Connection::open(&empty)
        .unwrap()
        .execute_batch("CREATE TABLE \"V41D\" (KEY TEXT, DATEN BLOB)")
        .unwrap();
    let project = copy.path();
    for (name, vdi, sta, sentence) in [
        (
            "vdi",
            &text,
            &good.sta(),
            "DB8vdi.db3 ist nicht lesbar. Es ist keine Datenbank.",
        ),
        (
            "projekt",
            &project,
            &good.sta(),
            "DB8vdi.db3 ist nicht lesbar. Sie ist beschädigt oder stammt nicht aus DanBasic 8.",
        ),
        (
            "sta",
            &good.vdi(),
            &text,
            "db8sta.db3 ist nicht lesbar. Es ist keine Datenbank.",
        ),
        (
            "leer",
            &good.vdi(),
            &empty,
            "db8sta.db3 ist nicht lesbar. Sie ist beschädigt oder stammt nicht aus DanBasic 8.",
        ),
    ] {
        let folder = copy.directory.join(name);
        write_catalogs(&folder, Some(vdi), Some(sta));
        let mut bench = Bench::with(no_catalogs(), sample(1), Tab::Radiators);
        bench.dialogs.choose(folder.join(VDI_FILE));
        bench.click(CHOOSE_CATALOGS);
        let shown = format!("Vorgang nicht ausgeführt. {sentence}");
        assert!(
            bench.has(&shown),
            "{}",
            bench.line("Vorgang nicht ausgeführt.")
        );
        assert!(bench.has("Auslegung nicht beurteilt"));

        // Beim Start zählt der erste brauchbare Ordner, sonst steht der Grund da.
        let broken = CatalogFolder::new(&folder);
        let sources = Sources {
            catalog_folders: vec![broken.clone(), good.clone()],
            ..sample_sources()
        };
        let next = Bench::with(sources, sample(1), Tab::Radiators);
        assert!(next.has(USABLE) && next.app.catalog_failure.is_none());
        let sources = Sources {
            catalog_folders: vec![broken],
            ..sample_sources()
        };
        let mut start = Bench::new(sources);
        assert!(start.contains(&format!("Die Kataloge fehlen. {sentence}")));
        start.dialogs.choose(good.vdi());
        start.click(CHOOSE_CATALOGS);
        assert!(!start.contains("Die Kataloge fehlen.") && start.contains("geladen."));
    }
}

#[test]
fn a_file_dragged_into_the_window_is_announced_and_opened() {
    let mut bench = Bench::new(sample_sources());
    let hover = egui::RawInput {
        hovered_files: vec![egui::HoveredFile::default()],
        ..Default::default()
    };
    bench.run(0.1, hover);
    assert!(bench.has("Projektdatei hier ablegen"));
    let drop = |path: PathBuf| egui::RawInput {
        dropped_files: vec![egui::DroppedFile {
            path: Some(path),
            ..Default::default()
        }],
        ..Default::default()
    };

    bench.run(0.1, drop(data("sample5/ddb8.db3")));
    bench.settle();
    assert!(!bench.has("Projektdatei hier ablegen"));
    assert_eq!(bench.titles.last().unwrap(), "DBR · sample5");

    bench.run(0.1, drop(data("db8-einrohr-probe-golden.json")));
    bench.settle();
    assert!(bench.contains("Vorgang nicht ausgeführt."));
    assert!(
        bench.contains(
            "db8-einrohr-probe-golden.json wurde nicht geöffnet. Es ist keine Datenbank."
        )
    );
    bench.click(TECHNICAL);
    assert!(
        bench.contains("file is not a database"),
        "Originaltext bleibt erreichbar"
    );
    assert_eq!(bench.app.project.as_ref().unwrap().name, "sample5");
}

#[test]
fn opening_a_project_discards_drafts_and_the_old_verdict() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click("Projektangaben");
    bench.click(EDIT_OUTDOOR);
    bench.enter_beside("Norm-Außentemperatur", 0, "-14");
    bench.click(APPLY_OUTDOOR);
    bench.assert_outdated();
    bench.click(EDIT_META);
    bench.app.open_file(&data("sample1/ddb8.db3"));
    bench.settle();
    assert!(
        bench.has(USABLE)
            && bench.has(
                "Heizkörper ausreichend. Leistung und Ventileinstellung decken die Raumheizlast."
            )
    );
    assert_eq!((bench.app.view, bench.app.selected_room), (View::Room, 0));
    bench.click("Projektangaben");
    assert!(bench.has(EDIT_META), "kein offener Entwurf");
}

// --- Urteil und Status ------------------------------------------------------------

#[test]
fn verdict_and_room_signs_follow_the_findings() {
    let bench = Bench::project(sample(1), Tab::Radiators);
    assert!(bench.has(USABLE) && bench.has("Alle Räume sind ausreichend versorgt."));
    assert!((0..11).all(|index| bench.status(index) == Status::Covered));

    // Vier Räume haben Fußbodenkreise ohne Leistungsangabe, nichts ist gesperrt.
    let bench = Bench::project(sample(5), Tab::Radiators);
    assert!(bench.has(INCOMPLETE) && !bench.has(USABLE));
    assert!(bench.has("4 Räume nicht beurteilt."));
    assert_eq!(bench.status(0), Status::Covered);
    assert_eq!(bench.status(2), Status::Open);

    // 40 °C Vorlauf bei 20 °C Raum: Die Last ist auch mit viel Wasser nicht zu decken.
    let mut project = sample(1);
    project.rooms[0].supply_temperature_c = 40.0;
    project.rooms[0].return_temperature_c = 35.0;
    let bench = Bench::project(project, Tab::Radiators);
    assert!(bench.has(UNUSABLE));
    assert!(bench.contains("1 Heizkörper nicht ausreichend."));
    assert_eq!(
        (bench.status(0), bench.status(1)),
        (Status::Blocked, Status::Covered)
    );

    let bench = Bench::with(no_catalogs(), sample(1), Tab::Radiators);
    assert!(bench.has("Auslegung nicht beurteilt"));
    assert!(bench.contains("DB8vdi.db3 und db8sta.db3 aus DanBasic 8 wurden nicht gefunden."));
    assert!(bench.has("Nicht beurteilt. Ohne die Kataloge zeigt DBR nur die gespeicherten Werte."));
    assert_eq!(bench.status(0), Status::Open);
}

#[test]
fn signs_have_words_and_different_colors() {
    let words = [Status::Blocked, Status::Open, Status::Covered].map(Status::word);
    assert_eq!(words, ["beanstandet", "nicht beurteilt", "ausreichend"]);
    let mut bench = Bench::project(sample(5), Tab::Radiators);
    bench.frame(
        1.0,
        vec![Event::PointerMoved(bench.position("Küche").center())],
    );
    for _ in 0..5 {
        bench.frame(1.0, Vec::new());
    }
    assert!(
        bench.has("203 Küche: nicht beurteilt"),
        "Tooltip nennt das Zeichen"
    );
}

#[test]
fn verdict_names_missing_surfaces_and_stored_deviations() {
    let mut project = sample(1);
    project.radiators.clear();
    let bench = Bench::project(project.clone(), Tab::Radiators);
    assert!(bench.has("Keine Auslegung vorhanden"));
    assert_eq!(bench.status(0), Status::Open);
    assert!(bench.contains(
        "Kein Heizkörper und kein Fußbodenkreis. Heizflächen lassen sich in DanBasic anlegen"
    ));

    // Ein Raum verliert seinen Heizkörper, alle anderen bleiben gedeckt.
    let mut project = sample(1);
    project
        .radiators
        .retain(|radiator| radiator.room_index != Some(1));
    let bench = Bench::project(project, Tab::Radiators);
    assert!(bench.has("1 Raum ohne Heizfläche."));
    assert_eq!(bench.status(1), Status::Open);

    let mut project = sample(1);
    project.rooms[0].heating_load_w += 50.0;
    project.radiators[3].density_kg_per_m3 += 1.0;
    assert!(!radiator_data_consistent(&project) && radiator_data_consistent(&sample(1)));
    let bench = Bench::project(project, Tab::HeatLoad);
    assert!(bench.contains("1 gespeicherte Raumheizlast weicht von der Nachrechnung ab."));
    assert!(bench.contains("Die gespeicherten Heizflächendaten sind veraltet oder nicht prüfbar."));
    assert!(bench.has("Heizlast weicht ab. Nachgerechnet sind es 1.290,7 W, gespeichert 1.340,7 W. Es gilt der gespeicherte Wert."));
}

#[test]
fn the_window_never_calls_usable_what_the_core_rejects() {
    for number in 1..=5 {
        let bench = Bench::project(sample(number), Tab::Radiators);
        let core = brauchbar(bench.app.findings.as_ref().unwrap());
        assert_eq!(bench.has(USABLE), core, "sample{number}");
    }
}

#[test]
fn reader_warnings_are_shown() {
    let mut project = sample(1);
    project.warnings = vec!["Erstens.".into(), "Zweitens.".into()];
    let bench = Bench::project(project, Tab::Radiators);
    assert!(bench.has("Hinweise beim Lesen. Erstens. Zweitens."));
}

#[test]
fn every_core_finding_becomes_a_sentence_without_codes() {
    let project = sample(1);
    let radiator = &project.radiators[0];
    let single = Place {
        room: &project.rooms[0],
        radiator: Some(radiator),
        load: Some((1290.7, 502.4)),
        circuits: 1,
        numbered: None,
    };
    let finding = |code, stufe, text: &str| Befund {
        stufe,
        code,
        ort: "HKD01000000101".into(),
        text: text.into(),
    };
    let (block, note, open) = (Stufe::Sperre, Stufe::Hinweis, Stufe::NichtGeprueft);
    let cases = [
        (
            "LAST_UNERREICHBAR",
            block,
            "",
            "höchstens 502 W ab, unabhängig vom Massenstrom. Der gespeicherte Massenstrom von 60,9 kg/h",
        ),
        (
            "SUCHGRENZE_OBEN",
            block,
            "",
            "Der Heizkörper ist zu knapp bemessen.",
        ),
        (
            "SUCHGRENZE_UNTEN",
            note,
            "",
            "weniger als der gespeicherte Massenstrom von 60,9 kg/h",
        ),
        ("VENTIL_ZU_KLEIN", block, "", "Das Ventil ist zu klein."),
        (
            "VENTIL_ZU_KLEIN",
            note,
            "",
            "Das Ventil ist ohne Optimierung zu klein.",
        ),
        (
            "KLEINSTE_VOREINSTELLUNG",
            note,
            "",
            "Der Massenstrom liegt über dem Bedarf.",
        ),
        (
            "VENTIL_DRUCKGRENZE",
            block,
            "",
            "Das Ventil liegt über der Druckgrenze.",
        ),
        (
            "WARNKENNZEICHEN",
            note,
            "",
            "Das Warnzeichen im Projekt passt nicht.",
        ),
        (
            "FLAECHENLEISTUNG",
            open,
            "",
            "keine Leistung für den Kreis.",
        ),
        ("OHNE_HEIZFLAECHE", note, "", "Der Raum braucht 1.291 W"),
        ("UNTERDECKUNG", note, "", "Beim Temperaturpaar 56/48 °C"),
        ("VERALTET", block, "", "Veraltete Werte im Projekt."),
        ("KATALOG_DEFEKT", block, "", "Fehler im Heizkörperkatalog."),
        ("ABWEICHUNG", block, "", "Gespeicherte Werte passen nicht."),
        (
            "OFFEN",
            open,
            "Heizkörper im Katalog nicht gefunden.",
            "keinen Eintrag",
        ),
        (
            "OFFEN",
            open,
            "Mehrere Katalogzeilen passen",
            "mehrere Einträge",
        ),
        (
            "OFFEN",
            open,
            "Ventil nicht geprüft. X.",
            "Zum Ventiltyp DAN11A001000015001 fehlen",
        ),
        (
            "OFFEN",
            open,
            "Rücklauf ist nicht berechenbar.",
            "weil die Leistung fehlt",
        ),
        (
            "OFFEN",
            open,
            "HKD[0x163]!=0 nicht portiert",
            "Diese Ventilbauart rechnet DBR nicht nach.",
        ),
        ("NEUER_CODE", note, "Wert 1.5 K", "Befund. Wert 1,5 K"),
    ];
    for (code, stufe, text, expected) in cases {
        let message = explain(&finding(code, stufe, text), &single);
        let sentence = format!("{} {}", message.title, message.text);
        assert!(sentence.contains(expected), "{code}: {sentence}");
        assert!(
            !sentence.contains(code) && !sentence.contains("HKD"),
            "{sentence}"
        );
        let expected_status = match (stufe, code) {
            (Stufe::Sperre, _) => Some(Status::Blocked),
            (Stufe::NichtGeprueft, _) | (_, "OHNE_HEIZFLAECHE") => Some(Status::Open),
            _ => None,
        };
        assert_eq!(message.status, expected_status, "{code}");
    }

    let second = Place {
        numbered: Some(2),
        circuits: 3,
        ..single
    };
    let title = |code| explain(&finding(code, block, ""), &second).title;
    assert_eq!(
        title("LAST_UNERREICHBAR"),
        "Heizkörper 2 nicht ausreichend."
    );
    assert_eq!(
        title("VENTIL_ZU_KLEIN"),
        "Das Ventil an Heizkörper 2 ist zu klein."
    );
    let floor = explain(&finding("FLAECHENLEISTUNG", open, ""), &second).text;
    assert!(floor.contains("keine Leistung für die 3 Kreise"));
}

// --- Raumliste und Tastatur ---------------------------------------------------------

#[test]
fn room_list_groups_by_storey_and_keeps_orphans_reachable() {
    let mut project = sample(1);
    project.levels.retain(|level| level.number != "03");
    project.levels.push(Level {
        number: "09".into(),
        name: "DG".into(),
    });
    for (level, name) in project.levels.iter_mut().zip(["KG", "EG"]) {
        level.name = name.into();
    }
    // Zwei gleiche Namen im Erdgeschoss.
    project.rooms[4].name = "Diele".into();
    let mut bench = Bench::project(project, Tab::HeatLoad);
    assert!(bench.has("Kellergeschoss") && bench.has("Erdgeschoss"));
    assert!(!bench.has("Dachgeschoss"), "Geschoss ohne Raum");
    assert!(bench.has("Weitere Räume"));
    assert!(bench.has("Flur") && bench.has("Diele · 202") && bench.has("Diele · 203"));
    assert_eq!(bench.row("Diele · 203")[0], "1.020 W");
    bench.click("Bad");
    assert_eq!(bench.value("Raumtemperatur"), "24 °C");
}

#[test]
fn german_storey_names_are_written_out() {
    let mut project = sample(1);
    for (level, name) in project.levels.iter_mut().zip(["OG", "DG", "Anbau"]) {
        level.name = name.into();
    }
    let bench = Bench::project(project, Tab::HeatLoad);
    assert!(bench.has("Obergeschoss") && bench.has("Dachgeschoss") && bench.has("Anbau"));
}

#[test]
fn arrow_keys_walk_the_room_list_with_and_without_focus() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(bench.app.selected_room, 0, "oben ist Schluss");
    bench.key(Key::ArrowDown, Modifiers::NONE);
    bench.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(bench.app.selected_room, 2);
    bench.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(bench.app.selected_room, 1);

    // Mit Tab erreichbar: Der Fokus wandert mit, der Ring hat die Akzentfarbe.
    let ring = |bench: &Bench| {
        let mut boxes = bench.picture.boxes.iter();
        boxes.any(|(rect, _, stroke)| *stroke == LIGHT.accent && rect.left() < 60.0)
    };
    bench.system = Some(Theme::Light);
    assert!(!ring(&bench));
    let row = |index: usize| egui::Id::new(("raum", index));
    let mut steps = 0;
    while bench.ctx.memory(|memory| memory.focused()) != Some(row(0)) {
        bench.key(Key::Tab, Modifiers::NONE);
        steps += 1;
        assert!(steps < 40, "Raumliste nicht mit Tab erreichbar");
    }
    assert!(ring(&bench));
    bench.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(bench.app.selected_room, 1);
    assert_eq!(bench.ctx.memory(|memory| memory.focused()), Some(row(1)));
    for _ in 0..20 {
        bench.key(Key::ArrowDown, Modifiers::NONE);
    }
    assert_eq!(bench.app.selected_room, 10, "unten ist Schluss");
    bench.key(Key::Tab, Modifiers::NONE);
    bench.key(Key::Enter, Modifiers::NONE);
    assert_eq!(bench.app.view, View::Project, "Enter löst aus");

    // Auf den Projektseiten gehören die Pfeile nicht der Raumliste.
    bench.click("Nicht enthalten");
    bench.key(Key::Escape, Modifiers::NONE);
    bench.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(bench.app.view, View::NotIncluded);
}

#[test]
fn an_idle_window_requests_no_further_frame() {
    let mut bench = Bench::project(sample(5), Tab::HeatLoad);
    let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = requests.clone();
    bench.ctx.set_request_repaint_callback(move |_| {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    // Nach dem letzten Ereignis: kein geplantes Bild, kein request_repaint.
    let check = |bench: &mut Bench, place: &str| {
        for _ in 0..4 {
            bench.frame(1.0, Vec::new());
        }
        requests.store(0, std::sync::atomic::Ordering::SeqCst);
        for _ in 0..3 {
            bench.frame(1.0, Vec::new());
            let causes = bench.ctx.repaint_causes();
            assert!(
                bench.repaint == std::time::Duration::MAX,
                "{place}: {causes:?}"
            );
        }
        assert_eq!(
            requests.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "{place}"
        );
    };
    for (tab, title) in TABS {
        bench.app.active_tab = tab;
        check(&mut bench, title);
    }
    for page in ["Projektangaben", "Alle Räume", "Nicht enthalten"] {
        bench.click(page);
        check(&mut bench, page);
    }
    let over = bench.position("Küche").center();
    // egui erkennt eine Bewegung erst an drei Punkten kurz nacheinander, vorher
    // hält es den letzten Klick für jünger und zeigt keinen Tooltip.
    for step in 0..4u8 {
        let pos = over + vec2(f32::from(step), 0.0);
        bench.frame(0.02, vec![Event::PointerMoved(pos)]);
    }
    check(&mut bench, "offener Tooltip");
    assert!(bench.has("203 Küche: nicht beurteilt"), "Tooltip ist offen");
    for theme in ["Dunkel", "Hell"] {
        bench.click(theme);
        check(&mut bench, theme);
    }
    bench.size = vec2(1000.0, 680.0);
    check(&mut bench, "kleines Fenster");
    bench.app.project = None;
    check(&mut bench, "Startseite");
}

#[test]
fn choosing_a_room_shows_its_heating_surface() {
    let mut bench = Bench::project(sample(5), Tab::Radiators);
    bench.click("Küche");
    assert_eq!(bench.app.active_tab, Tab::Floor);
    bench.click("Bad");
    assert_eq!(bench.app.active_tab, Tab::Radiators);
    bench.click("Heizlast");
    bench.click("Küche");
    assert_eq!(
        bench.app.active_tab,
        Tab::HeatLoad,
        "gewählter Reiter bleibt"
    );
}

#[test]
fn a_selection_outside_the_project_shows_no_foreign_values() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.app.selected_room = 99;
    bench.settle();
    assert!(bench.has("Kein Raum ausgewählt"));
    assert!(!bench.has(EDIT_ROOM));
    let project = sample(1);
    let findings = bench.app.findings.clone().unwrap();
    assert!(
        Assessment::Current(&findings)
            .of_room(&project, 99)
            .is_empty()
    );
}

#[test]
fn click_targets_are_tall_enough_and_nothing_is_cut_at_the_smallest_size() {
    let mut bench = Bench::project(sample(5), Tab::Radiators);
    bench.size = vec2(1000.0, 680.0);
    for tab in TABS {
        bench.app.active_tab = tab.0;
        bench.settle();
        for (text, rect) in &bench.picture.texts {
            assert!(
                rect.left() >= 0.0 && rect.right() <= 1000.0,
                "{text} {rect:?}"
            );
            assert!(!text.contains('…'), "{text}");
        }
        for name in ["Öffnen", "Bericht", "Dunkel", "Flur", "Alle Räume"] {
            let center = bench.position(name).center();
            let hit = bench.picture.boxes.iter();
            let height = hit
                .filter(|(rect, _, _)| rect.contains(center) && rect.height() < 80.0)
                .map(|(rect, _, _)| rect.height())
                .fold(0.0, f32::max);
            assert!(height >= 32.0, "{name}: {height}");
        }
    }
    // Reiter reagieren auf ihrer ganzen Höhe, nicht nur auf der Schrift.
    for ((tab, name), side) in TABS.into_iter().zip([-1.0, 1.0, -1.0, 1.0]) {
        let edge = vec2(0.0, side * (widgets::TAB_HEIGHT / 2.0 - 3.0));
        bench.click_at(bench.positions(name).last().unwrap().center() + edge);
        assert_eq!(bench.app.active_tab, tab);
    }
}

// --- Heizlast ------------------------------------------------------------------------

#[test]
fn heat_load_tab_shows_values_components_and_the_recalculation() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    assert!(bench.has(&format!("Heizlast nachgerechnet. {MATCHES}")));
    for (label, value) in [
        ("Raumheizlast", "1.291 W"),
        ("Transmission", "966 W"),
        ("Lüftung", "325 W"),
        ("Je Quadratmeter", "47 W/m²"),
        ("Fläche", "27,7 m²"),
        ("Außentemperatur", "-10,0 °C"),
        ("Luftwechsel", "0,50 je Stunde"),
    ] {
        assert!(
            bench.positions(label).iter().any(|anchor| {
                let row = bench.right_of(*anchor);
                row.first().is_some_and(|(text, _)| text == value)
            }),
            "{label}"
        );
    }
    assert_eq!(bench.row("Außenfenster"), ["3,00", "1,49 m²", "139 W"]);
    assert!(!bench.has("Dachfenster"), "nur vorhandene Bauteile");
    bench.open_details();
    assert_eq!(bench.row("Dachfenster"), ["0,00", "0,00", "0,00", "0,000"]);
    // (3,0 + 0,1) * 1,49 m² * 30 K
    assert_eq!(
        bench.row("Außenfenster"),
        ["3,00", "1,49", "138,57", "138,570"]
    );
    assert_eq!(
        bench.value("Raumheizlast nachgerechnet"),
        "1.290,705 W (Toleranz 0,01 W)"
    );
    assert_eq!(bench.value("Länge × Breite × Höhe"), "6,46 × 4,29 × 2,30 m");
    assert_eq!(bench.value("Datensatz"), "FB7010000001 (01001101)");
}

#[test]
fn narrow_windows_stack_values_and_components() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    let beside = |bench: &Bench| {
        let left = bench.position("Transmission").top();
        (bench.position("Bauteil").top() - left).abs() < 80.0
    };
    assert!(beside(&bench));
    bench.size.x = 1000.0;
    bench.settle();
    assert!(!beside(&bench) && bench.has("Außenfenster"));
}

#[test]
fn edited_room_temperature_scales_the_load_and_ends_the_comparison() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23,0");
    // Alle Verluste sind proportional zu ti - ta: 1290,705 W * 33 / 30.
    assert!(bench.has("Neue Raumheizlast 1.420 W, bisher 1.291 W"));
    assert!(bench.has(USABLE), "Entwurf ändert noch nichts");
    bench.click(APPLY);
    assert!(bench.has("Erledigt. Hobbyraum: neue Heizlast 1.419,8 W. Noch nicht gespeichert."));
    bench.assert_outdated();
    assert!(
        bench.contains(
            "Heizlast neu berechnet. Mit DanBasic lässt sie sich erst wieder vergleichen"
        )
    );
    let project = bench.app.project.as_ref().unwrap();
    assert_eq!(project.rooms[1..], sample(1).rooms[1..]);

    // Die Werte der Heizkörper stammen aus der alten Rechnung.
    bench.click("Heizkörper");
    assert!(bench.contains(
        "Auslegung veraltet. Leistung, Massenstrom und Einstellung gehören zur früheren Heizlast."
    ));
    assert!(!bench.contains("Heizkörper ausreichend."));
    // Der gespeicherte Faktor 1,318 passt nicht mehr: 1701 / 1419,776 = 1,198.
    bench.click("Temperaturen");
    assert_eq!(bench.value("Heizkörperleistung zu Raumlast"), "1,20");
    bench.open_details();
    let row = ["1", "1,318", "1,198"].map(str::to_owned);
    assert!(bench.rows("Hobbyraum").contains(&row.to_vec()));
    assert!(bench.contains("1 Faktoren sind veraltet"));
}

#[test]
fn component_editor_uses_u_value_area_and_insulation_class() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    assert_eq!(
        bench.row("Außenfenster"),
        ["3,00", "1,49", "entfällt", "138,6 W"]
    );
    bench.enter_beside("Außenfenster", 0, "1,3");
    bench.enter_beside("Außenfenster", 1, "2");
    // (1,3 + 0,1) * 2 m² * 30 K
    assert_eq!(bench.row("Außenfenster")[3], "84,0 W");
    bench.enter_beside("Boden an Erdreich", 2, "4");
    // Klasse 4 ersetzt U = 1,0 durch 0,25: (0,25 + 0,1) * 28,7 m² * 30 K * 0,3
    assert_eq!(bench.row("Boden an Erdreich")[3], "90,4 W");
    bench.enter_beside("Luftwechsel je Stunde", 0, "1");
    // 84 + 244,332 + 298,65 + 90,405 und 1,0 1/h * 63,73 m³ * 0,34 * 30 K
    assert!(bench.has("Transmission 717 W, Lüftung 650 W"));
    bench.click(APPLY);
    let room = &bench.app.project.as_ref().unwrap().rooms[0];
    assert_eq!(room.insulation_classes[6], 4);
    assert!((room.transmission_loss_w - 717.387).abs() < 0.001);
}

#[test]
fn deduction_switches_change_the_wall_area() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click("Wohn- und Esszimmer");
    bench.click(EDIT_ROOM);
    let load = |bench: &Bench| {
        let edit = bench.app.edit_buffer.as_ref().unwrap();
        recalculate_standard(edit, -10.0).heating_load_w
    };
    assert!((load(&bench) - 2891.703).abs() < 0.001);
    // Wand U 1,0 + 0,1, 30 K. Ohne Abzug kommen 5,91 m² Fenster und 2,22 m² Tür dazu.
    bench.click("Außenfenster von der Außenwand abziehen");
    assert!((load(&bench) - 3086.733).abs() < 0.001);
    bench.click("Außentür von der Außenwand abziehen");
    assert!((load(&bench) - 3159.993).abs() < 0.001);
    // Der Raum hat weder Dach noch Dachfenster.
    bench.click("Dachfenster vom Dach abziehen");
    assert!((load(&bench) - 3159.993).abs() < 0.001);
    assert!(bench.has("Neue Raumheizlast 3.160 W, bisher 2.892 W"));
}

#[test]
fn values_outside_the_slider_range_survive_opening_the_editors() {
    let mut project = sample(1);
    project.meta.outdoor_temperature_c = -60.0;
    let room = &mut project.rooms[0];
    room.indoor_temperature_c = 40.0;
    room.air_change_rate_per_h = 7.5;
    room.u_values[0] = 25.0;
    room.component_areas_m2[0] = 200_000.0;
    room.insulation_classes[6] = 9;
    let mut bench = Bench::project(project.clone(), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    assert_eq!(bench.value("Raumtemperatur"), "40,0 °C");
    assert_eq!(bench.value("Luftwechsel je Stunde"), "7,50");
    assert_eq!(bench.row("Boden an Erdreich")[2], "9");
    assert_eq!(bench.row("Außenfenster")[1], "200.000,00");
    assert_eq!(bench.app.edit_buffer.as_ref(), Some(&project.rooms[0]));
    bench.click(CANCEL);
    bench.click("Projektangaben");
    bench.click(EDIT_OUTDOOR);
    assert_eq!(bench.value("Norm-Außentemperatur"), "-60,0 °C");
    assert_eq!(bench.app.outdoor_draft, Some(-60.0));
}

#[test]
fn leaving_or_cancelling_discards_the_room_draft() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23");
    bench.click("Flur");
    assert!(bench.has(EDIT_ROOM));
    bench.click("Hobbyraum");
    bench.click(EDIT_ROOM);
    assert_eq!(bench.value("Raumtemperatur"), "20,0 °C");
    bench.enter_beside("Raumtemperatur", 0, "23");
    bench.click(CANCEL);
    assert!(bench.has("Erledigt. Bearbeitung verworfen. Die Werte sind unverändert."));
    assert!(bench.has(USABLE) && bench.contains(MATCHES));
    assert_eq!(bench.app.project, Some(sample(1)));
    bench.click("Flur");
    assert!(
        !bench.contains("Erledigt."),
        "Meldung gilt nur für die letzte Aktion"
    );
}

#[test]
fn saving_a_room_writes_a_new_file_and_leaves_the_source_alone() {
    let copy = Copy::new("raum", 1);
    let before = copy.bytes();
    let mut bench = Bench::project(copy.load(), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23");
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    let output = copy.output("");
    let info = bench.line("Hobbyraum: neue Heizlast 1.419,8 W. Gespeichert als");
    assert!(info.contains(&output.display().to_string()), "{info}");
    assert!(
        info.ends_with("Die bisherige Datei ist unverändert."),
        "{info}"
    );
    assert_eq!(copy.bytes(), before);
    let saved = load_project(&output).unwrap();
    assert_eq!(saved.rooms[0].indoor_temperature_c, 23.0);
    assert!((saved.rooms[0].heating_load_w - 1419.7755).abs() < 0.001);
    assert_eq!(saved.radiators, copy.load().radiators);
    bench.assert_outdated();

    // Nächstes Speichern: neuer Name, die erste Kopie bleibt stehen.
    let first = std::fs::read(&output).unwrap();
    bench.click(EDIT_ROOM);
    bench.dialogs.choose(copy.output("-2"));
    bench.click(SAVE_COPY);
    let question = bench.dialogs.last();
    assert_eq!(question.purpose, Purpose::SaveNew);
    assert_eq!(question.folder.as_deref(), Some(copy.directory.as_path()));
    let suggested = copy.output("-2");
    assert_eq!(
        question.name,
        suggested.file_name().unwrap().to_str().unwrap()
    );
    let current = &bench.app.project.as_ref().unwrap().source_path;
    assert_eq!(*current, suggested.display().to_string());
    assert_eq!(std::fs::read(&output).unwrap(), first);

    // Erst nach dem Öffnen der Kopie wird neu verglichen und geurteilt.
    bench.dialogs.choose(copy.output("-2"));
    bench.key(Key::O, Modifiers::COMMAND);
    bench.click("Heizlast");
    assert!(bench.contains(MATCHES) && !bench.has(OUTDATED));
}

#[test]
fn a_copy_never_replaces_the_source_or_another_file() {
    let copy = Copy::new("ziel", 1);
    let before = copy.bytes();
    let mut bench = Bench::project(copy.load(), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23");
    let other = copy.directory.join("andere.db3");
    std::fs::write(&other, b"bleibt").unwrap();
    // Dieselbe Datei in anderer Schreibweise.
    let disguised = copy.directory.join(".").join("DDB8.DB3");
    for (target, sentence) in [
        (
            copy.path(),
            "Die geöffnete Projektdatei wird nie überschrieben.",
        ),
        (
            disguised,
            "Die geöffnete Projektdatei wird nie überschrieben.",
        ),
        (
            other.clone(),
            "andere.db3 gibt es schon. Bitte einen anderen Namen wählen.",
        ),
    ] {
        bench.dialogs.choose(target);
        bench.click(SAVE_COPY);
        assert!(
            bench.contains(sentence),
            "{}",
            bench.line("Vorgang nicht ausgeführt.")
        );
        assert_eq!(bench.value("Raumtemperatur"), "23,0 °C");
    }
    bench.dialogs.cancel();
    bench.click(SAVE_COPY);
    assert_eq!(
        bench.value("Raumtemperatur"),
        "23,0 °C",
        "Abbruch lässt den Entwurf offen"
    );
    assert_eq!(copy.bytes(), before);
    assert_eq!(std::fs::read(&other).unwrap(), b"bleibt");
    assert!(bench.has(USABLE));
}

#[test]
fn a_failed_room_save_keeps_the_draft_and_the_verdict() {
    let copy = Copy::new("raum-fehler", 1);
    let mut bench = Bench::project(copy.load(), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23");
    copy.block_saving();
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    assert!(bench.contains(NOT_SAVED));
    assert!(bench.contains("Das Projekt ist noch in DanBasic geöffnet."));
    assert_eq!(bench.value("Raumtemperatur"), "23,0 °C");
    assert!(bench.has(USABLE) && !copy.output("").exists());
    // Die Meldung zum Abbruch darf nicht hinter dem alten Fehler verschwinden.
    bench.click(CANCEL);
    assert!(bench.contains("Bearbeitung verworfen.") && !bench.contains(NOT_SAVED));
}

// --- Projektangaben und Außentemperatur --------------------------------------------------

#[test]
fn outdoor_temperature_scales_every_room_and_ends_the_comparison() {
    let mut bench = Bench::project(sample(1), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.click("Projektangaben");
    assert_eq!(bench.value("Gesamtheizlast"), "11.681 W");
    bench.click(EDIT_OUTDOOR);
    bench.enter_beside("Norm-Außentemperatur", 0, "-14");
    // Zehn Räume mit 20 °C: Faktor 34/30, das Bad mit 24 °C: 38/34.
    let old = sample(1);
    let expected: Vec<f64> = old
        .rooms
        .iter()
        .map(|room| {
            let difference = room.indoor_temperature_c + 10.0;
            room.heating_load_w * (difference + 4.0) / difference
        })
        .collect();
    let total = number(expected.iter().sum(), 0);
    let preview = format!("Gesamtheizlast neu {total} W, bisher 11.681 W bei -10,0 °C");
    assert!(bench.has(&preview), "{}", bench.line("Gesamtheizlast neu"));
    assert!(bench.has(USABLE), "Vorschau ändert noch nichts");
    bench.click(APPLY_OUTDOOR);
    bench.assert_outdated();
    let done = format!(
        "Erledigt. Außentemperatur -14,0 °C, Gesamtheizlast {total} W. Noch nicht gespeichert."
    );
    assert!(bench.has(&done));
    let project = bench.app.project.as_ref().unwrap();
    for (room, expected) in project.rooms.iter().zip(expected) {
        assert!(
            (room.heating_load_w - expected).abs() < 0.01,
            "{}",
            room.key
        );
    }
    assert_eq!(project.radiators, old.radiators);
    bench.click("Hobbyraum");
    assert!(
        bench.has(EDIT_ROOM),
        "Raumentwurf mit alter Außentemperatur verworfen"
    );
    // Der Basispass hängt nicht an der Heizlast, der Hinweis gilt weiter.
    bench.click("Heizkörper");
    bench.open_details();
    assert!(bench.contains("HKD01000000101 · VENTIL_ZU_KLEIN"));
}

#[test]
fn outdoor_draft_can_be_cancelled_saved_and_survives_a_failed_save() {
    let copy = Copy::new("aussen", 1);
    let before = copy.bytes();
    let mut bench = Bench::project(copy.load(), Tab::HeatLoad);
    bench.click(EDIT_ROOM);
    bench.enter_beside("Raumtemperatur", 0, "23");
    bench.click("Projektangaben");
    bench.click(EDIT_OUTDOOR);
    bench.enter_beside("Norm-Außentemperatur", 0, "-14");
    bench.click(CANCEL);
    assert!(bench.has("Erledigt. Die Außentemperatur ist unverändert."));
    assert_eq!(bench.app.project, Some(copy.load()));

    bench.click(EDIT_OUTDOOR);
    bench.enter_beside("Norm-Außentemperatur", 0, "-14");
    copy.block_saving();
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    assert!(bench.contains(NOT_SAVED) && !copy.output("").exists());
    // Am Projekt hat sich nichts geändert, also gelten Urteil und Entwürfe weiter.
    assert!(bench.has(USABLE) && !bench.has(OUTDATED));
    assert_eq!(bench.value("Norm-Außentemperatur"), "-14,0 °C");
    assert_eq!(
        bench.app.edit_buffer.as_ref().unwrap().indoor_temperature_c,
        23.0
    );

    std::fs::remove_file(copy.directory.join("ddb8.db3-wal")).unwrap();
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    assert!(bench.contains("Gespeichert als") && !bench.contains(NOT_SAVED));
    bench.assert_outdated();
    assert_eq!(copy.bytes(), before);
    let saved = load_project(copy.output("")).unwrap();
    assert_eq!(saved.meta.outdoor_temperature_c, -14.0);
    assert!((saved.rooms[0].heating_load_w - 1462.799).abs() < 0.001);
}

#[test]
fn project_details_are_applied_cancelled_and_saved() {
    let copy = Copy::new("angaben", 1);
    let before = copy.bytes();
    let mut bench = Bench::project(copy.load(), Tab::HeatLoad);
    bench.click("Projektangaben");
    bench.click(EDIT_META);
    bench.enter_beside("Gebäude", 0, "Prüfhaus");
    bench.click(CANCEL);
    assert_eq!(bench.value("Gebäude"), "Gebäude 1");

    bench.click(EDIT_META);
    for (label, text) in [
        ("Gebäude", "Prüfhaus"),
        ("Datum", "22.12.2026"),
        ("Postleitzahl", "01067"),
        ("Ort", "Dresden"),
    ] {
        bench.enter_beside(label, 0, text);
    }
    // Die Außentemperatur gehört nicht zum Entwurf, ein neuer Wert bleibt erhalten.
    bench
        .app
        .project
        .as_mut()
        .unwrap()
        .meta
        .outdoor_temperature_c = -12.0;
    bench.click(APPLY);
    assert!(bench.has("Erledigt. Projektangaben für Prüfhaus geändert. Noch nicht gespeichert."));
    assert_eq!(bench.value("Ort"), "01067 Dresden");
    assert_eq!(bench.value("Datum"), "22.12.2026");
    assert_eq!(bench.value("Norm-Außentemperatur"), "-12,0 °C");

    bench.click(EDIT_META);
    // Acht Zeichen, das Feld im Original fasst sieben.
    bench.enter_beside("Postleitzahl", 0, "01067123");
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    assert!(bench.contains(NOT_SAVED) && !copy.output("").exists());
    assert_eq!(bench.value("Postleitzahl"), "01067123");
    bench.enter_beside("Postleitzahl", 0, "01069");
    bench.dialogs.choose(copy.output(""));
    bench.click(SAVE_COPY);
    assert!(bench.contains("Projektangaben für Prüfhaus geändert. Gespeichert als"));
    assert_eq!(copy.bytes(), before);
    let saved = load_project(copy.output("")).unwrap().meta;
    assert_eq!(Some(&saved), bench.app.project.as_ref().map(|p| &p.meta));
    assert_eq!(saved.postal_code, "01069");
}

#[test]
fn project_page_lists_checks_and_all_findings() {
    let details = |sources, project| {
        let mut bench = Bench::with(sources, project, Tab::Radiators);
        bench.click("Projektangaben");
        bench.open_details();
        bench
    };
    let bench = details(sample_sources(), sample(1));
    assert!(bench.contains("Die Nachrechnung trifft die gespeicherten Werte aller Räume."));
    assert!(bench.contains("Die gespeicherten Daten sind in sich stimmig."));
    assert!(bench.contains("gilt bei 13 Heizkörpern, 1 haben keinen optimierten Wert."));
    assert!(
        bench.contains("Hinweis · HKD01000000101 · VENTIL_ZU_KLEIN · Basis: benötigt kv 0,823")
    );

    let bench = details(sample_sources(), sample(2));
    assert!(bench.has("Befunde des Rechenkerns") && bench.has("Keine."));

    let mut broken = sample(5);
    broken.rooms[0].heating_load_w += 50.0;
    broken.radiators[0].mass_flow_kg_h += 10.0;
    broken.floor_circuits[4].pressure_loss_mbar = 127.0;
    let bench = details(sample_sources(), broken);
    assert!(bench.contains("Die Nachrechnung trifft nicht alle gespeicherten Werte."));
    assert!(bench.contains("Die gespeicherten Daten sind veraltet oder nicht prüfbar."));
    assert!(bench.contains("Massenstrom, Basis: 1 Abweichungen. HKD01000000101"));
    // 78 m * 1,5 mbar/m = 117 mbar
    assert!(bench.contains("(stored 127,000 mbar, recomputed 117,000 mbar)"));

    let copy = Copy::new("pruefseite", 1);
    write_catalogs(
        &copy.directory,
        Some(&copy.path()),
        Some(&catalog_folder().sta()),
    );
    let broken = Sources {
        catalog_folders: vec![CatalogFolder::new(&copy.directory)],
        ..sample_sources()
    };
    let mut bench = details(broken, sample(1));
    assert!(bench.contains("DB8vdi.db3 ist nicht lesbar. Sie ist beschädigt"));
    assert!(bench.contains("Befunde: keine, ohne Kataloge. no such table: 7000"));
    bench.app.recalculated = true;
    bench.settle();
    assert!(bench.has("Befunde: veraltet, Projekt neu öffnen."));
}

// --- Bericht -------------------------------------------------------------------------------

#[test]
fn report_goes_where_the_user_wants_and_replaces_an_older_error() {
    let copy = Copy::new("bericht", 1);
    let before = copy.bytes();
    let mut bench = Bench::new(sample_sources());
    bench.key(Key::E, Modifiers::COMMAND);
    assert_eq!(bench.dialogs.count(), 0, "ohne Projekt keine Frage");
    bench.app.show_project(copy.load());
    bench.settle();
    bench.dialogs.cancel();
    bench.click("Bericht");
    let question = bench.dialogs.last();
    assert_eq!(question.purpose, Purpose::SaveOrReplace);
    assert_eq!(question.folder.as_deref(), Some(copy.directory.as_path()));
    assert_eq!(question.name, format!("dbr-bericht-{}.html", copy.name));
    assert!(bench.app.error.is_none() && bench.app.info.is_none());

    // Der Kern schützt Datenbanken, auch wenn Windows das Ersetzen erlaubt.
    bench.dialogs.choose(copy.path());
    bench.click("Bericht");
    assert!(bench.contains("Unter diesem Namen liegt eine Datenbank."));
    bench
        .dialogs
        .choose(copy.directory.join("fehlt").join("b.html"));
    bench.click("Bericht");
    assert!(
        bench.contains("Der Bericht wurde nicht gespeichert. Die Datei oder ihr Ordner fehlt.")
    );

    bench.dialogs.choose(copy.report());
    bench.key(Key::E, Modifiers::COMMAND);
    let done = format!("Erledigt. Bericht gespeichert: {}", copy.report().display());
    assert!(bench.has(&done) && !bench.contains("Vorgang nicht ausgeführt."));
    let html = std::fs::read_to_string(copy.report()).unwrap();
    assert!(html.contains("Hobbyraum") && html.contains(&copy.name));
    assert!(html.contains("DBR · Projektbericht") && html.contains(frame::DISCLAIMER));
    assert_eq!(copy.bytes(), before);
}

// --- Reiter und Seiten -----------------------------------------------------------------------

#[test]
fn tabs_and_pages_switch_the_content() {
    let mut bench = Bench::project(sample(1), Tab::Radiators);
    let contents = [
        "Heizlast nachgerechnet.",
        "Heizkörper ausreichend.",
        "In diesem Raum liegt kein Fußbodenkreis.",
        "Temperaturen reichen für alle Räume.",
    ];
    for ((tab, title), content) in TABS.into_iter().zip(contents) {
        bench.click(title);
        assert_eq!(bench.app.active_tab, tab);
        for other in contents {
            assert_eq!(bench.contains(other), other == content, "{title}: {other}");
        }
    }
    bench.click("Nicht enthalten");
    for part in [
        "Druckoptimierung.",
        "Armaturen und Pumpe.",
        "Einrohrheizung.",
    ] {
        assert!(bench.contains(part));
    }
    assert!(!bench.contains("strand-results"));
    bench.open_details();
    assert!(bench.contains("strand-results"));
    bench.open_details();
    assert!(!bench.contains("strand-results"), "wieder zugeklappt");
}

#[test]
fn all_rooms_page_keeps_every_column_and_opens_rooms() {
    let mut bench = Bench::project(sample(5), Tab::Radiators);
    bench.click("Alle Räume");
    let kitchen = [
        "203", "20,0", "3,34", "3,58", "11,96", "2,50", "29,90", "0,50", "868", "152", "1.020",
        "85,3", "0,0", "0",
    ];
    assert_eq!(bench.row("Küche"), kitchen);
    bench.click("Alle Fußbodenkreise");
    assert_eq!(
        bench.row("Küche"),
        ["000000501", "12,0 m²", "78,0 m", "2,81 l/min", "117 mbar"]
    );
    bench.click("Alle Heizkörper");
    let bath = bench.row("Bad");
    assert_eq!(bath[..2], ["22", "900 × 102 × 900 mm"], "{bath:?}");
    let table_row = bench.positions("Küche")[1];
    bench.frame(1.0, vec![Event::PointerMoved(table_row.center())]);
    bench.frame(0.1, Vec::new());
    let hovered = bench.picture.boxes.iter();
    let hovered = hovered.filter(|(rect, fill, _)| {
        rect.contains(table_row.center()) && [LIGHT.hover, DARK.hover].contains(fill)
    });
    assert_eq!(hovered.count(), 1, "Zeile hebt sich beim Zeigen ab");
    bench.click_at(table_row.center());
    assert_eq!((bench.app.view, bench.app.selected_room), (View::Room, 4));

    let mut orphan = sample(5);
    orphan.radiators[0].room_index = None;
    orphan.floor_circuits[0].room_index = None;
    let mut bench = Bench::project(orphan, Tab::Radiators);
    bench.click("Alle Räume");
    bench.click("Alle Heizkörper");
    bench.click("Alle Fußbodenkreise");
    assert_eq!(bench.positions("ohne Raum").len(), 2);

    // Nur Übersichten anbieten, zu denen es Daten gibt.
    let mut radiators_only = Bench::project(sample(1), Tab::Radiators);
    radiators_only.click("Alle Räume");
    assert!(radiators_only.has("Alle Heizkörper") && !radiators_only.has("Alle Fußbodenkreise"));
    let mut floors = sample(5);
    floors.radiators.clear();
    let mut floors_only = Bench::project(floors, Tab::Radiators);
    floors_only.click("Alle Räume");
    assert!(!floors_only.has("Alle Heizkörper") && floors_only.has("Alle Fußbodenkreise"));
}

#[test]
fn floor_tab_lists_the_circuits_of_the_room() {
    let mut bench = Bench::project(sample(5), Tab::Floor);
    bench.click("Wohn- und Esszimmer");
    assert!(bench.has("Fußbodenheizung nicht beurteilt. Im Projekt steht keine Leistung für die 3 Kreise. Mit dem Heizungsprüfer nachrechnen."));
    assert_eq!(
        bench.row("2"),
        ["14,0 m²", "91,0 m", "2,67 l/min", "136 mbar"]
    );
    // 9 + 14 + 14,1 m² und 1,975 + 2,672 + 2,692 l/min
    assert!(bench.has("Zusammen 37,1 m² und 7,34 l/min."));
    bench.click("Heizkörper");
    assert!(bench.contains("Kein Heizkörper. Dieser Raum wird über den Fußboden beheizt"));

    let mut bench = Bench::with(no_catalogs(), sample(5), Tab::Floor);
    bench.click("Küche");
    assert!(bench.contains("Nicht beurteilt. Im Projekt steht keine Leistung der Kreise."));
}

// --- Heizkörper ---------------------------------------------------------------------------------

#[test]
fn unreachable_load_is_drawn_with_two_bars_from_the_core() {
    let mut project = sample(1);
    project.rooms[0].supply_temperature_c = 40.0;
    project.rooms[0].return_temperature_c = 35.0;
    let mut bench = Bench::project(project, Tab::Radiators);
    // Normleistung bei 49,833 K, höchstens (40 - 20) K: 1701 W gehören zu
    // 56/48 °C, also 1701 / ln-Übertemperatur(56/48/20)^n * 20^n mit n = 1,327.
    let mean: f64 = 8.0 / (36.0f64 / 28.0).ln();
    let limit = 1701.0 * (20.0 / mean).powf(1.327);
    let sentence = bench.line("Heizkörper nicht ausreichend. Bei");
    let shown: f64 = parse_number(
        sentence
            .split("höchstens ")
            .nth(1)
            .unwrap()
            .split(" W")
            .next()
            .unwrap(),
    )
    .unwrap();
    assert!((shown - limit).abs() < 2.0, "{sentence} gegen {limit}");
    assert_eq!(bench.value("Erforderlich"), "1.291 W");
    assert_eq!(
        bench.value("Höchstens möglich"),
        format!("{} W", number(shown, 0))
    );
    let bar = |color| {
        let mut boxes = bench.picture.boxes.iter();
        boxes
            .find(|(rect, fill, _)| {
                *fill == color && (rect.height() - widgets::BAR_HEIGHT).abs() < 0.01
            })
            .map(|(rect, _, _)| rect.width())
            .unwrap()
    };
    let colors = theme::palette(bench.dark());
    let share = f64::from(bar(colors.blocked) / bar(colors.accent));
    assert!((share - shown / 1290.705).abs() < 0.002, "{share}");
    // Folgefehler nur in den Einzelheiten.
    assert!(!bench.contains("Höherer Massenstrom nötig.") && !bench.contains("Das Ventil"));
    assert!(!bench.contains("LAST_UNERREICHBAR"));
    bench.open_details();
    assert!(bench.contains("LAST_UNERREICHBAR") && bench.contains("VENTIL_ZU_KLEIN"));
}

#[test]
fn severe_findings_come_first_and_name_their_radiator() {
    let mut project = sample(1);
    // Wohnzimmer mit drei Heizkörpern: einer ohne Katalogeintrag, Raum knapp.
    project.radiators[3].construction_type_code = "99".into();
    project.radiators[4].kv_optimized += 0.1;
    project.radiators[4].output_w += 1.0;
    let mut bench = Bench::project(project, Tab::Radiators);
    bench.click("Wohn- und Esszimmer");
    let blocked = bench
        .position(&bench.line("Gespeicherte Werte passen nicht."))
        .top();
    let open = bench
        .position(&bench.line("Heizkörper 2 ist nicht beurteilt."))
        .top();
    assert!(blocked < open, "Sperre vor offen");
    assert!(bench.has("Nr."));
    let row = bench.row("3");
    assert_eq!(row[0], "22", "{row:?}");
}

#[test]
fn technical_details_reproduce_the_stored_values() {
    let mut bench = Bench::project(sample(1), Tab::Radiators);
    let row = [
        "600 × 102 × 1800 mm",
        "1.701 W",
        "60,9 kg/h",
        "37,8 °C",
        "4,50",
    ];
    assert_eq!(bench.row("22"), row);
    assert!(
        !bench.contains("HKD") && !bench.contains("FB7"),
        "keine Codes ohne Aufklappen"
    );
    bench.open_details();
    for (key, value) in [
        // 1701 W / (8 K * 1,164)
        ("Massenstrom = Leistung / (Spreizung × 1,164)", "182,7 kg/h"),
        // 1290,705 W / (18,2 K * 1,164)
        (
            "Massenstrom = Lastanteil / (optimierte Spreizung × 1,164)",
            "60,9 kg/h",
        ),
        // (56 - 37,8) / ln((56 - 20) / (37,8 - 20))
        ("Mittlere logarithmische Übertemperatur", "25,841 K"),
        ("Rücklauf nachgerechnet", "37,800 °C · exakt"),
        ("Optimierter Massenstrom nachgerechnet", "60,9 kg/h · exakt"),
        (
            "Ventil nachgerechnet, Basis",
            "kv 0,850 · 2,4 K · N · exakt",
        ),
        (
            "Ventil nachgerechnet, optimiert",
            "kv 0,277 · 1,5 K · 4,50 · exakt",
        ),
        ("Katalogrechnung H1024, Basis", "1.701 W · 25,841 K · exakt"),
        (
            "Katalogrechnung H1024, optimiert",
            "37,8 °C · 60,9 kg/h · exakt",
        ),
        ("Einstellung, Basis", "N"),
    ] {
        assert_eq!(bench.value(key), value, "{key}");
    }
}

#[test]
fn changed_radiator_values_are_marked() {
    let mut project = sample(1);
    let radiator = &mut project.radiators[0];
    radiator.volume_flow_l_per_h += 5.0;
    radiator.return_temperature_optimized_c += 1.0;
    radiator.mass_flow_optimized_kg_h += 1.0;
    radiator.kv_without_heating_load += 0.1;
    radiator.preset_with_heating_load = None;
    radiator.output_w -= 1.0;
    let mut bench = Bench::project(project, Tab::Radiators);
    assert!(bench.contains("Gespeicherte Werte passen nicht."));
    assert!(bench.contains("1 Heizkörper beanstandet") && !bench.contains("nicht ausreichend"));
    let alarm = theme::palette(bench.dark()).blocked;
    assert!(alarm != theme::palette(bench.dark()).text);
    bench.open_details();
    for key in [
        "Rücklauf nachgerechnet",
        "Optimierter Massenstrom nachgerechnet",
        "Ventil nachgerechnet, Basis",
        "Ventil nachgerechnet, optimiert",
        "Katalogrechnung H1024, Basis",
        "Katalogrechnung H1024, optimiert",
    ] {
        assert!(bench.value(key).ends_with("· weicht ab"), "{key}");
    }
    assert_eq!(bench.value("Einstellung, optimiert"), "–");
}

#[test]
fn manual_radiator_load_is_shown_and_used() {
    let copy = Copy::new("handvorgabe", 1);
    copy.patch("FB7", 1056, &[2]);
    for (manual, sentence, water) in [
        // 1500 W / (18,2 K * 1,164) statt 60,9 kg/h aus der Raumheizlast
        (
            1500.0f64,
            "Gerechnet wird mit 1.500 W, die Raumheizlast beträgt 1.291 W.",
            "70,8 kg/h",
        ),
        (
            926.0,
            "Gerechnet wird mit 926 W, die Raumheizlast beträgt 1.291 W. Das ist weniger als nötig.",
            "43,7 kg/h",
        ),
    ] {
        copy.patch("FB7", 960, &manual.to_le_bytes());
        let mut bench = Bench::project(copy.load(), Tab::Radiators);
        assert!(bench.has(&format!("Heizkörperlast von Hand vorgegeben. {sentence}")));
        bench.open_details();
        let key = "Massenstrom = Lastanteil / (optimierte Spreizung × 1,164)";
        assert_eq!(bench.value(key), water);
        bench.click("Temperaturen");
        assert_eq!(
            bench.value("Heizkörperleistung zu Raumlast"),
            number(1701.0 / manual, 2)
        );
        bench.click("Heizlast");
        assert!(bench.has("1.291 W"), "Raumheizlast bleibt berechnet");
    }
    // Passen die gespeicherten Werte zur Vorgabe, ist sie gedeckt, nicht der Raum.
    let mut project = sample(1);
    project.rooms[0].manual_radiator_load_w = Some(project.rooms[0].heating_load_w);
    let bench = Bench::project(project, Tab::Radiators);
    assert!(bench.has("Heizkörper für die Vorgabe ausreichend. Leistung und Ventileinstellung decken die vorgegebene Last."));
}

#[test]
fn unknown_or_unreadable_valve_types_are_not_computed() {
    for (key, reason) in [
        (
            "DAN99Z999000099999",
            "nicht berechenbar: no V41D rows for prefix",
        ),
        ("???", "Ventiltyp \"???\" nicht lesbar"),
    ] {
        let mut project = sample(1);
        project.radiators[0].valve_key = key.into();
        let mut bench = Bench::project(project, Tab::Radiators);
        assert!(bench.has(INCOMPLETE));
        let sentence = format!(
            "Der Heizkörper ist nicht beurteilt. Zum Ventiltyp {key} fehlen Daten im Armaturenstamm."
        );
        assert!(bench.has(&sentence));
        bench.open_details();
        assert!(bench.value("Ventil nachgerechnet").starts_with(reason));
        assert!(!bench.contains("Ventil nachgerechnet, "));
        // Der Heizkörper selbst bleibt nachrechenbar.
        assert_eq!(bench.value("Rücklauf nachgerechnet"), "37,800 °C · exakt");
    }
}

#[test]
fn ambiguous_or_missing_catalog_row_is_never_guessed() {
    let mut bench = Bench::new(sample_sources());
    let rows = &mut bench.app.catalogs.as_mut().unwrap().rows;
    let twin = radiators::unique_catalog_row(rows, &sample(1).radiators[0])
        .unwrap()
        .clone();
    rows.push(twin);
    bench.app.show_project(sample(1));
    bench.settle();
    assert!(bench.contains("Im Katalog passen mehrere Einträge zu Typ und Maßen."));

    let mut foreign = sample(1);
    foreign.radiators[0].construction_type_code = "99".into();
    let other = Bench::project(foreign, Tab::Radiators);
    assert!(other.contains("Im Katalog gibt es keinen Eintrag zu Typ und Maßen."));
    for mut bench in [bench, other] {
        assert!(!bench.has(USABLE));
        bench.open_details();
        assert_eq!(bench.value("Rücklauf nachgerechnet"), NO_ROW);
        assert_eq!(bench.value("Ventil nachgerechnet"), NO_ROW);
        assert!(!bench.contains("Katalogrechnung H1024"));
    }
}

#[test]
fn missing_catalogs_and_unported_branches_are_named() {
    let mut bench = Bench::with(no_catalogs(), sample(1), Tab::Radiators);
    bench.open_details();
    let reason = bench.value("Ventil nachgerechnet");
    assert_eq!(reason, "nicht berechenbar, Kataloge fehlen");
    bench.app.recalculated = true;
    bench.settle();
    assert!(
        !bench.contains("SPERRE") && !bench.contains("Hinweis ·"),
        "ohne Katalog kein Befund"
    );

    let mut project = sample(1);
    project.radiators[0].valve_alternative_branch = true;
    let mut bench = Bench::project(project, Tab::Radiators);
    assert!(bench.contains("Diese Ventilbauart rechnet DBR nicht nach."));
    bench.open_details();
    assert!(
        bench
            .value("Ventil nachgerechnet")
            .contains("alternativer Ventilzweig")
    );

    let mut bench = Bench::new(sample_sources());
    for row in &mut bench.app.catalogs.as_mut().unwrap().rows {
        row.mode = '?';
    }
    bench.app.show_project(sample(1));
    bench.app.recalculated = true;
    bench.settle();
    bench.open_details();
    assert!(bench.contains("Leistungsbezug '?'"));
}

#[test]
fn switched_off_optimization_is_explained() {
    // WC: FB7[1056] = 0, die optimierten Felder sind im Original null.
    let mut bench = Bench::project(sample(1), Tab::Radiators);
    bench.click("WC - Gäste");
    bench.open_details();
    let second = bench.value("Katalogrechnung H1024, optimiert");
    assert_eq!(second, "kein zweiter Durchgang gespeichert");
    assert!(bench.contains("Die Optimierung ist im Raum abgeschaltet (FB7[1056] = 0)."));
    assert!(!bench.has("Ventil nachgerechnet, optimiert") && !bench.has("Rücklauf nachgerechnet"));
    assert!(bench.has("Ventil nachgerechnet, Basis"));
    bench.click("Temperaturen");
    assert!(!bench.has("Rücklauf optimiert"), "null ist kein Rücklauf");
}

#[test]
fn a_radiator_without_output_gets_no_share_of_the_load() {
    let mut project = sample(1);
    project.radiators[0].output_w = 0.0;
    let mut bench = Bench::project(project, Tab::Radiators);
    assert!(bench.contains("Der Rücklauf lässt sich nicht berechnen, weil die Leistung fehlt."));
    bench.open_details();
    assert!(!bench.contains("Massenstrom = "));
    // Die Katalogleistung bleibt 1701 W und weicht damit von 0 W ab.
    let base = bench.value("Katalogrechnung H1024, Basis");
    assert!(base.starts_with("1.701 W") && base.ends_with("weicht ab"));
    bench.click("Temperaturen");
    assert!(!bench.has("Heizkörperleistung zu Raumlast"));
    bench.open_details();
    let row = ["1", "1,318", "–"].map(str::to_owned);
    assert!(bench.rows("Hobbyraum").contains(&row.to_vec()));
}

// --- Temperaturen ----------------------------------------------------------------------------------

#[test]
fn temperature_tab_finds_the_critical_room() {
    let mut bench = Bench::project(sample(1), Tab::Temperatures);
    // Die Küche bestimmt mit 56/48 °C das gespeicherte Paar aller Räume.
    assert!(bench.has(
        "Temperaturen reichen für alle Räume. Den höchsten Vorlauf braucht „Küche“ mit 56,0 °C."
    ));
    assert_eq!(bench.value("Vorlauf"), "56,0 °C");
    assert_eq!(bench.value("Rücklauf optimiert"), "37,8 °C");
    assert_eq!(
        bench.value("Dieser Raum allein käme aus mit"),
        "51,0 / 43,0 °C"
    );
    bench.open_details();
    let kitchen = [
        "1.020",
        "70,0 / 55,0",
        "56,0 / 48,0",
        "56,0 / 48,0",
        "ja",
        "16",
    ];
    assert_eq!(bench.row("Küche"), kitchen);
    assert!(bench.contains("kleinster Rücklauf 55,0 °C, Spreizung 8,0 K, Erzeuger 4, maximale Optimierung an, Temperaturoptimierung an."));
    assert!(bench.contains("1 von 11 Räumen treffen das gespeicherte Paar."));
    bench.click("Wohn- und Esszimmer");
    assert!(bench.has("Rücklauf optimiert, Heizkörper 3"));
}

#[test]
fn a_stored_pair_below_the_critical_room_is_named() {
    let mut project = sample(1);
    for room in &mut project.rooms {
        room.supply_temperature_c = 51.0;
        room.return_temperature_c = 43.0;
    }
    let bench = Bench::project(project.clone(), Tab::Temperatures);
    assert!(bench.has("Vorlauf passt nicht. Den höchsten Vorlauf braucht „Küche“ mit 56,0 °C. Gespeichert sind 51,0 °C für alle Räume."));
    project.rooms[1].supply_temperature_c = 50.0;
    let bench = Bench::project(project, Tab::Temperatures);
    assert!(bench.contains("Räume haben verschiedene Temperaturpaare."));
}

#[test]
fn switched_off_temperature_optimization_keeps_the_prior_pair() {
    let mut project = sample(2);
    let mut bench = Bench::project(project.clone(), Tab::Temperatures);
    assert!(bench.contains("Temperaturoptimierung ist ausgeschaltet. Alle Räume behalten"));
    assert!(!bench.has("Dieser Raum allein käme aus mit"));
    bench.open_details();
    assert!(bench.contains("maximale Optimierung aus, Temperaturoptimierung aus."));
    assert!(bench.contains("11 von 11 Räumen treffen das gespeicherte Paar."));
    project.rooms[0].supply_temperature_c = 60.0;
    let bench = Bench::project(project, Tab::Temperatures);
    assert!(bench.contains("trotzdem weicht mindestens ein Raum von seinem Ausgangspaar ab."));
}

#[test]
fn zero_spread_is_announced_as_a_derived_path() {
    let copy = Copy::new("spreizung", 1);
    copy.patch("AGD", 0xc8, &0.0f64.to_le_bytes());
    let mut bench = Bench::project(copy.load(), Tab::Temperatures);
    bench.open_details();
    assert!(bench.contains("Spreizung 0,0 K"));
    assert!(bench.contains("der Rechenweg ist abgeleitet."));
}

#[test]
fn temperature_tab_says_what_it_cannot_compute() {
    let mut none = sample(1);
    none.radiators.clear();
    let bench = Bench::project(none, Tab::Temperatures);
    assert!(bench.contains("Keine Heizkörper im Projekt."));

    let copy = Copy::new("quelle-weg", 1);
    let project = copy.load();
    std::fs::remove_file(copy.path()).unwrap();
    let bench = Bench::project(project, Tab::Temperatures);
    assert!(bench.contains("Die Projektdatei ist nicht mehr lesbar. Bitte neu öffnen."));

    let mut foreign = sample(1);
    foreign.radiators[0].construction_type_code = "99".into();
    let bench = Bench::project(foreign, Tab::Temperatures);
    assert!(
        bench.contains("Für mindestens einen Heizkörper fehlt ein eindeutiger Katalogeintrag.")
    );

    let bench = Bench::with(no_catalogs(), sample(1), Tab::Temperatures);
    assert!(bench.contains("Temperaturen nicht geprüft. Dafür fehlen die Kataloge"));
    assert_eq!(
        bench.value("Vorlauf"),
        "56,0 °C",
        "gespeicherte Werte bleiben sichtbar"
    );
}

#[test]
fn own_plan_can_be_created_edited_and_reopened() {
    let files = Copy::new("eigen", 1);
    let path = files.directory.join("Entwurf.dbr");
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    assert!(b.has("Raum anlegen"));
    b.click("Raum anlegen");
    assert!(b.has("Heizlast offen"));
    b.enter_at(b.position("Neuer Raum").center(), "Arbeitszimmer");
    b.click("Bauteile");
    b.click("Außenwand");
    assert!(b.has("Nettofläche"));
    b.click("Heizflächen");
    b.click("Heizkörper");
    assert!(b.has("Leistung je Stück"));
    b.dialogs.choose(&path);
    b.key(Key::S, Modifiers::COMMAND);
    assert!(path.exists(), "{}", b.line("speicher"));
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("Arbeitszimmer")
    );
    b.click("Start");
    b.dialogs.choose(&path);
    b.click("Projekt öffnen");
    assert!(b.contains("Arbeitszimmer"));
    b.click("001  Arbeitszimmer");
    b.click("Raum kopieren");
    b.click("Speichern");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Arbeitszimmer (Kopie)"));
    b.dialogs.choose(files.report());
    b.key(Key::E, Modifiers::COMMAND);
    assert!(
        std::fs::read_to_string(files.report())
            .unwrap()
            .contains("Arbeitszimmer")
    );
}
#[test]
fn dbr_import_keeps_original_and_saves_editable_rooms() {
    let files = Copy::new("import", 5);
    let path = files.directory.join("Import.dbr");
    let before = files.bytes();
    let mut b = Bench::new(sample_sources());
    b.dialogs.choose(files.path());
    b.click("DanBasic importieren");
    assert!(b.contains("Import als Entwurf"));
    b.dialogs.choose(&path);
    b.click("Speichern unter");
    let parsed: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        parsed["buildings"][0]["rooms"].as_array().unwrap().len(),
        11
    );
    assert!(parsed.to_string().contains("Fußboden"));
    assert_eq!(before, files.bytes());
    b.click("Start");
    b.dialogs.choose(files.path());
    b.click("Projekt öffnen");
    b.click("Als DBR übernehmen");
    assert!(b.contains("Import als Entwurf"));
    b.click("Start");
    b.click("Abbrechen");
    assert!(b.has("Speichern unter"));
    b.click("Start");
    b.click("Verwerfen");
    assert!(b.has("Neues Projekt"));
}
#[test]
fn plan_removal_and_conflicts() {
    let files = Copy::new("konflikt", 2);
    let path = files.directory.join("Projekt.dbr");
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("+ Gebäude");
    b.click("+ Raum");
    b.click("Heizlast vorgeben");
    assert!(b.contains("Vorgabe hat Vorrang"));
    b.click("Raum entfernen");
    b.click("Löschen rückgängig");
    assert!(b.has("Gebäudename"));
    b.click("Gebäude entfernen");
    b.dialogs.choose(&path);
    b.click("Speichern");
    std::fs::write(&path, "extern").unwrap();
    b.click("+ Raum");
    b.click("Speichern");
    assert!(b.contains("extern geändert"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "extern");
    b.click("Start");
    b.click("Verwerfen");
    b.dialogs.choose(path);
    b.click("Projekt öffnen");
    assert!(b.contains("Ungültige DBR-Projektdatei"));
}
#[test]
fn editor_tracks_real_geometry_power_and_removal() {
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("+ Raum");
    let input = |bench: &mut Bench, label: &str, value: &str| {
        let rect = bench.position(label);
        bench.enter_at(rect.left_bottom() + vec2(16., 28.), value);
    };
    input(&mut b, "Länge", "5");
    input(&mut b, "Breite", "4");
    assert!(b.has("20,00 m²"));
    b.click("Bauteile");
    b.click("Außenwand");
    input(&mut b, "Nettofläche", "12");
    input(&mut b, "U-Wert", "0,5");
    assert!(b.has("435 W"));
    b.click("Nebenraum");
    assert!(b.has("Angrenzend"));
    b.click("Entfernen");
    assert!(b.has("Heizlast offen"));
    b.click("Löschen rückgängig");
    b.click("001  Neuer Raum");
    b.click("Heizflächen");
    b.click("Fußboden");
    input(&mut b, "Leistung je Stück", "325");
    assert!(b.has("40 W Reserve"));
    b.click("Entfernen");
    assert!(b.has("Leistung offen"));
    b.click("Projekt und Gebäude");
    b.click("001 · Neuer Raum");
    assert!(b.has("Raum kopieren"));
}
#[test]
fn planning_save_dialogs_and_rejected_paths() {
    let mut b = Bench::new(no_catalogs());
    b.dialogs.choose("gibt-es-nicht.db3");
    b.click("DanBasic importieren");
    assert!(b.contains("Vorgang nicht ausgeführt"));
    b.click("Neues Projekt");
    b.dialogs.cancel();
    b.click("Speichern");
    assert!(b.has("Projekt und Gebäude"));
    b.dialogs.cancel();
    b.click("Bericht");
    assert!(b.has("Projekt und Gebäude"));
    b.dialogs.choose("geschuetzt.db3");
    b.click("Bericht");
    assert!(b.contains("Bericht nicht gespeichert"));
    b.dialogs.choose("geschuetzt.db3");
    b.click("Speichern");
    assert!(b.contains("Speichern fehlgeschlagen"));
    b.click("Dunkel");
    assert!(b.has("Hell"));
}

#[test]
fn closing_unsaved_plan_prompts_and_cancel_preserves_work() {
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("+ Raum");
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    b.run(0.1, input);
    b.settle();
    assert!(b.has("Änderungen speichern?"));
    b.click("Abbrechen");
    assert!(b.has("Raum kopieren"));
    b.click("Start");
    b.dialogs.cancel();
    let save = b.positions("Speichern").last().unwrap().center();
    b.click_at(save);
    assert!(b.has("Raum kopieren"));
    b.click("Start");
    b.click("Verwerfen");
    assert!(b.has("Neues Projekt"));
}
#[test]
fn plan_switches_building_and_warns_about_invalid_temperature() {
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("+ Gebäude");
    b.click("Gebäude 2");
    b.click("Gebäude 1");
    b.click("+ Raum");
    b.click("Heizlast vorgeben");
    b.click("Bauteile");
    assert!(b.has("Die manuelle Heizlast ist aktiv."));
    b.click("Heizflächen");
    b.click("Heizkörper");
    b.enter_at(b.position("Vorlauf").left_bottom() + vec2(16., 28.), "20");
    assert!(b.contains("Raumtemperatur erforderlich"));
    b.app.error = Some(Failure::plain("Speicherfehler"));
    b.settle();
    assert!(b.contains("Speicherfehler"));
}
#[test]
fn plan_drag_and_bad_import_preserve_source() {
    let files = Copy::new("ziehen", 1);
    let path = files.directory.join("Entwurf.dbr");
    let mut b = Bench::project(sample(1), Tab::HeatLoad);
    b.click("Start");
    let mut bad = sample(1);
    bad.meta.outdoor_temperature_c = -250.;
    b.app.convert_plan(&bad);
    b.settle();
    assert!(b.contains("Import abgebrochen"));
    b.dialogs.cancel();
    b.click("DanBasic importieren");
    b.click("Neues Projekt");
    b.dialogs.choose(&path);
    b.click("Speichern");
    b.click("Start");
    b.run(
        0.1,
        egui::RawInput {
            dropped_files: vec![egui::DroppedFile {
                path: Some(path),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    b.settle();
    assert!(b.has("Raum anlegen"));
    b.click("+ Raum");
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    b.run(0.1, input);
    b.settle();
    b.click("Verwerfen");
    assert!(b.app.editor.is_none());
}
#[test]
fn detailed_load_selection_and_hydraulics_tabs() {
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("+ Raum");
    b.click("Auswahl");
    assert!(b.contains("Zuerst die Raumheizlast"));
    b.click("Hydraulik");
    assert!(b.contains("Bei Unterdeckung"));
    b.click("Verfahren");
    b.click("Vereinfacht");
    b.click("Bauteile");
    b.click("Fenster");
    assert!(b.contains("Wärmebrücke"));
    b.click("Verfahren");
    b.click("Detailliert");
    assert!(b.has("Überströmung"));
    b.click("Bauteile");
    assert!(b.has("Temperaturfaktor"));
    b.click("Raum");
    b.click("Heizlast vorgeben");
    b.click("Verfahren");
    assert!(b.contains("vorgegebene Heizlast"));
}
#[test]
fn legacy_plan_select_save_and_balance() {
    let files = Copy::new("eigen-alt", 1);
    let path = files.directory.join("Alt.dbr");
    let old = r#"{"format":"dbr.plan/1","name":"Alt","buildings":[{"name":"Haus","street":"","postal":"","town":"","outside":-10,"rooms":[{"level":"EG","no":"001","name":"Büro","width":5,"length":4,"height":2.5,"inside":20,"air":0.5,"manual":100,"parts":[],"emitters":[],"note":""}]}]}"#;
    std::fs::write(&path, old).unwrap();
    let mut b = Bench::new(sample_sources());
    let rows = &mut b.app.catalogs.as_mut().unwrap().rows;
    rows.truncate(1);
    let row = &mut rows[0];
    row.mode = 'M';
    row.heating_exponent = 1.3;
    row.norm_heat_output_w = 1500.;
    row.lengths_mm = Some(vec![1000.]);
    row.thickness_mm = 90.;
    row.height_mm = 500.;
    row.blind_length_mm = 0.;
    row.differential_length_mm = 0.;
    b.dialogs.choose(&path);
    b.click("Projekt öffnen");
    b.click("001  Büro");
    b.click("Auswahl");
    b.click("Heizkörper übernehmen");
    assert!(b.contains("Raumlast ist gedeckt"));
    b.click("Heizflächen");
    assert!(b.contains("Auswahl bei"));
    b.click("Hydraulik");
    let pos = b.position("Anbindung VL + RL").left_bottom() + vec2(16., 28.);
    b.enter_at(pos, "20");
    assert!(b.contains("Pumpendruck"));
    b.dialogs.choose(files.directory.join("Neu.dbr"));
    b.click("Speichern unter");
    assert_eq!(std::fs::read_to_string(path).unwrap(), old);
    assert!(
        std::fs::read_to_string(files.directory.join("Neu.dbr"))
            .unwrap()
            .contains("dbr.plan/5")
    );
}
#[test]
fn fallback_and_boundary_options() {
    let mut b = Bench::new(sample_sources());
    b.click("Neues Projekt");
    b.click("+ Raum");
    b.click("Verfahren");
    b.click("Vereinfacht");
    b.click("Bauteile");
    b.click("Außenwand");
    b.click("Außenluft");
    b.click("Beheizt");
    assert!(b.has("Angrenzend"));
    b.click("Raum");
    b.click("Heizlast vorgeben");
    let rect = *b.positions("Heizlast").last().unwrap();
    b.enter_at(rect.left_bottom() + vec2(16., 28.), "550");
    b.click("Auswahl");
    let input = |b: &mut Bench, label: &str, value: &str| {
        let rect = b.position(label);
        b.enter_at(rect.left_bottom() + vec2(16., 28.), value);
    };
    input(&mut b, "Max. Länge", "2");
    assert!(b.contains("Kein passender Heizkörper"));
    input(&mut b, "Vorlauf", "20");
    assert!(b.contains("Vorlauf > Rücklauf"));
    b.click("Heizflächen");
    b.click("Heizkörper");
    b.click("Auswahl");
    assert!(b.contains("Offene Heizflächen"));
}
#[test]
fn planning_network_editor_add_remove_and_evidence() {
    let mut b = Bench::new(no_catalogs());
    b.click("Neues Projekt");
    b.click("Heizlastnachweis");
    assert!(b.has("Bearbeitung"));
    b.click("Außentemperatur aus Standort und Referenz berechnen");
    assert!(b.has("Jahresmittel"));
    b.click("Netz und Pumpe");
    b.click("Zulaufdruck bekannt");
    assert!(b.has("Druck am Saugstutzen"));
    b.click("Teilstrecke hinzufügen");
    b.click("Teilstrecke hinzufügen");
    assert_eq!(b.positions("Strecke entfernen").len(), 2);
    b.click("Strecke entfernen");
    assert_eq!(b.positions("Strecke entfernen").len(), 1);
    b.click("+ Raum");
    b.click("Verfahren");
    b.click("Detailliert");
    b.click("Bauteile");
    b.click("Boden");
    b.click("Faktoren vorgegeben");
    b.click("Bodenplatte");
    assert!(b.has("Plattentiefe"));
}
