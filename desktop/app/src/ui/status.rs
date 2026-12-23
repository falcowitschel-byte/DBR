//! Befunde des Rechenkerns für Anwender: Status je Raum, Gesamturteil und
//! ganze Sätze statt Codes. Beurteilt wird nur in `fachpruefung`.

use eframe::egui::Color32;

use super::icons::{GEDECKT, GESPERRT, HINWEIS, OFFEN, Zug};
use super::theme::Palette;
use super::widgets::{decimal_commas, number};
use crate::calc::standard_model_mismatches;
use crate::fachpruefung::{Befund, Stufe};
use crate::floor::pressure_loss_mismatches;
use crate::model::{Project, Radiator, Room};
use crate::radiator::{
    base_mass_flow_mismatches, density_mismatches, optimized_mass_flow_mismatches,
    oversizing_mismatches, unchecked_radiators, volume_flow_mismatches,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Blocked,
    Open,
    Covered,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Blocked => "beanstandet",
            Status::Open => "nicht beurteilt",
            Status::Covered => "ausreichend",
        }
    }

    pub fn icon(self) -> &'static [Zug] {
        match self {
            Status::Blocked => GESPERRT,
            Status::Open => OFFEN,
            Status::Covered => GEDECKT,
        }
    }

    pub fn ink(self, colors: &Palette) -> Color32 {
        match self {
            Status::Blocked => colors.blocked,
            Status::Open => colors.open,
            Status::Covered => colors.covered,
        }
    }
}

/// Was der Rechenkern gemeldet hat, mit dem Stand der Sitzung.
#[derive(Clone, Copy)]
pub enum Assessment<'a> {
    /// Befunde zum unveränderten Projekt.
    Current(&'a [Befund]),
    /// Heizlast seit dem Laden geändert, die Befunde gelten nicht mehr.
    Outdated,
    /// Ohne Heizkörperkatalog keine Beurteilung.
    NoCatalog,
}

/// Doppelt oder Folge der unerreichbaren Last: Ohne brauchbare Wassermenge sagt auch die
/// Ventilrechnung nichts, und mehr Wasser hilft nicht.
fn is_redundant(finding: &Befund, unreachable: &[&Befund]) -> bool {
    match finding.code {
        "VENTIL_ZU_KLEIN" | "KLEINSTE_VOREINSTELLUNG" | "WARNKENNZEICHEN" => {
            unreachable.iter().any(|cause| cause.ort == finding.ort)
        }
        "UNTERDECKUNG" => !unreachable.is_empty(),
        // Steht mit beiden Zahlen schon über den Befunden.
        "HANDVORGABE" => true,
        _ => false,
    }
}

impl<'a> Assessment<'a> {
    /// Was der Anwender im Raum lesen soll: Schwerstes zuerst, ohne Folgefehler.
    /// Vollständig stehen die Befunde in den technischen Einzelheiten.
    pub fn for_reader(self, project: &Project, index: usize) -> Vec<&'a Befund> {
        let mut findings = self.of_room(project, index);
        let unreachable: Vec<&Befund> = findings
            .iter()
            .copied()
            .filter(|finding| finding.code == "LAST_UNERREICHBAR")
            .collect();
        findings.retain(|finding| !is_redundant(finding, &unreachable));
        findings.sort_by_key(|finding| match finding.stufe {
            Stufe::Sperre => 0,
            Stufe::NichtGeprueft => 1,
            Stufe::Hinweis => 2,
        });
        findings
    }
    /// Befunde, die zum Raum oder zu einem seiner Heizkörper gehören.
    pub fn of_room(self, project: &Project, index: usize) -> Vec<&'a Befund> {
        let Assessment::Current(findings) = self else {
            return Vec::new();
        };
        let key = project.rooms.get(index).map(|room| room.key.as_str());
        let radiators = project.radiators_for_room(index);
        findings
            .iter()
            .filter(|finding| {
                Some(finding.ort.as_str()) == key
                    || radiators.iter().any(|radiator| radiator.key == finding.ort)
            })
            .collect()
    }

    pub fn room_status(self, project: &Project, index: usize) -> Status {
        if !matches!(self, Assessment::Current(_)) {
            return Status::Open;
        }
        let findings = self.of_room(project, index);
        if findings.iter().any(|f| f.stufe == Stufe::Sperre) {
            Status::Blocked
        } else if findings.iter().any(|f| leaves_open(f)) {
            Status::Open
        } else {
            Status::Covered
        }
    }
}

/// Ohne Heizfläche ist die Last nicht gedeckt, auch wenn der Kern das nur als
/// Hinweis führt.
fn leaves_open(finding: &Befund) -> bool {
    finding.stufe == Stufe::NichtGeprueft || finding.code == "OHNE_HEIZFLAECHE"
}

pub struct Verdict {
    pub status: Status,
    pub title: &'static str,
    pub text: String,
}

pub fn counted(count: usize, one: &str, many: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {many}")),
    }
}

fn places(findings: &[Befund], matches: impl Fn(&Befund) -> bool) -> usize {
    let places: std::collections::BTreeSet<&str> = findings
        .iter()
        .filter(|finding| matches(finding))
        .map(|finding| finding.ort.as_str())
        .collect();
    places.len()
}

/// Sperren, bei denen Heizkörper oder Ventil zu klein ist. Die übrigen betreffen
/// die gespeicherten Daten.
const INSUFFICIENT: [&str; 3] = ["LAST_UNERREICHBAR", "SUCHGRENZE_OBEN", "VENTIL_ZU_KLEIN"];

/// Gesamturteil in Klartext, dazu Abweichungen in den gespeicherten Zahlen.
pub fn verdict(project: &Project, assessment: Assessment<'_>) -> Verdict {
    let mut verdict = match assessment {
        Assessment::Outdated => Verdict {
            status: Status::Open,
            title: "Auslegung veraltet",
            text: "Die Heizlast wurde in dieser Sitzung neu berechnet. Heizkörper und Ventile sind darauf nicht ausgelegt.".to_owned(),
        },
        Assessment::NoCatalog => Verdict {
            status: Status::Open,
            title: "Auslegung nicht beurteilt",
            text: "DB8vdi.db3 und db8sta.db3 aus DanBasic 8 wurden nicht gefunden. Bitte den Ordner mit diesen Dateien wählen.".to_owned(),
        },
        Assessment::Current(_)
            if project.radiators.is_empty() && project.floor_circuits.is_empty() =>
        {
            Verdict {
                status: Status::Open,
                title: "Keine Auslegung vorhanden",
                text: "Im Projekt stehen weder Heizkörper noch Fußbodenkreise.".to_owned(),
            }
        }
        Assessment::Current(findings) => assessed(findings),
    };
    if !matches!(assessment, Assessment::Outdated) {
        for remark in stored_value_remarks(project) {
            verdict.text.push(' ');
            verdict.text.push_str(&remark);
        }
    }
    verdict
}

fn assessed(findings: &[Befund]) -> Verdict {
    let blocked = places(findings, |f| f.stufe == Stufe::Sperre);
    let insufficient = places(findings, |f| {
        f.stufe == Stufe::Sperre && INSUFFICIENT.contains(&f.code)
    });
    let floors = places(findings, |f| f.code == "FLAECHENLEISTUNG");
    let unchecked = places(findings, |f| f.stufe == Stufe::NichtGeprueft) - floors;
    let bare = places(findings, |f| f.code == "OHNE_HEIZFLAECHE");
    let parts: Vec<String> = [
        counted(
            insufficient,
            "Heizkörper nicht ausreichend",
            "Heizkörper nicht ausreichend",
        ),
        counted(
            blocked - insufficient,
            "Heizkörper beanstandet",
            "Heizkörper beanstandet",
        ),
        counted(floors, "Raum nicht beurteilt", "Räume nicht beurteilt"),
        counted(
            unchecked,
            "Heizkörper nicht beurteilt",
            "Heizkörper nicht beurteilt",
        ),
        counted(bare, "Raum ohne Heizfläche", "Räume ohne Heizfläche"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (status, title) = if blocked > 0 {
        (Status::Blocked, "Auslegung nicht verwendbar")
    } else if floors + unchecked > 0 {
        (Status::Open, "Auslegung nicht vollständig beurteilt")
    } else {
        (Status::Covered, "Auslegung verwendbar")
    };
    let text = if parts.is_empty() {
        "Alle Räume sind ausreichend versorgt.".to_owned()
    } else {
        format!("{}.", parts.join(", "))
    };
    Verdict {
        status,
        title,
        text,
    }
}

pub fn radiator_data_consistent(project: &Project) -> bool {
    [
        unchecked_radiators,
        density_mismatches,
        oversizing_mismatches,
        volume_flow_mismatches,
        base_mass_flow_mismatches,
        optimized_mass_flow_mismatches,
        pressure_loss_mismatches,
    ]
    .iter()
    .all(|check| check(project).is_empty())
}

fn stored_value_remarks(project: &Project) -> Vec<String> {
    let mut remarks = Vec::new();
    let deviating = standard_model_mismatches(project).len();
    remarks.extend(counted(
        deviating,
        "gespeicherte Raumheizlast weicht von der Nachrechnung ab.",
        "gespeicherte Raumheizlasten weichen von der Nachrechnung ab.",
    ));
    if !radiator_data_consistent(project) {
        remarks.push(
            "Die gespeicherten Heizflächendaten sind veraltet oder nicht prüfbar.".to_owned(),
        );
    }
    remarks
}

/// Ein Befund als Satz, mit Zeichen und Farbe.
pub struct Message {
    /// `None` steht für einen Hinweis ohne Einfluss auf den Status.
    pub status: Option<Status>,
    pub title: String,
    pub text: String,
}

impl Message {
    pub fn new(status: Option<Status>, title: &str, text: impl Into<String>) -> Self {
        Self {
            status,
            title: title.to_owned(),
            text: text.into(),
        }
    }

    pub fn show(&self, ui: &mut eframe::egui::Ui) {
        let colors = super::theme::colors(ui);
        let (icon, ink) = match self.status {
            Some(status) => (status.icon(), status.ink(colors)),
            None => (HINWEIS, colors.quiet),
        };
        super::widgets::notice(ui, icon, ink, &self.title, &self.text);
    }
}

/// Raum, Heizkörper und seine Grenzlast zu einem Befund.
pub struct Place<'a> {
    pub room: &'a Room,
    pub radiator: Option<&'a Radiator>,
    /// Erforderliche und höchstens mögliche Leistung in Watt.
    pub load: Option<(f64, f64)>,
    pub circuits: usize,
    /// Bei mehreren Heizkörpern im Raum: „Heizkörper 2“.
    pub numbered: Option<usize>,
}

impl Place<'_> {
    fn subject(&self) -> String {
        match self.numbered {
            Some(position) => format!("Heizkörper {position}"),
            None => "Der Heizkörper".to_owned(),
        }
    }

    fn valve(&self) -> String {
        match self.numbered {
            Some(position) => format!("Das Ventil an Heizkörper {position}"),
            None => "Das Ventil".to_owned(),
        }
    }

    fn water(&self) -> String {
        let water = self
            .radiator
            .map_or(0.0, Radiator::effective_mass_flow_kg_h);
        format!("{} kg/h", number(water, if water < 100.0 { 1 } else { 0 }))
    }
}

/// Übersetzt einen Befund. Unbekannte Codes zeigen den Text des Kerns.
pub fn explain(finding: &Befund, place: &Place<'_>) -> Message {
    let status = match finding.stufe {
        Stufe::Sperre => Some(Status::Blocked),
        Stufe::NichtGeprueft => Some(Status::Open),
        Stufe::Hinweis if leaves_open(finding) => Some(Status::Open),
        Stufe::Hinweis => None,
    };
    let (title, text) = sentence(finding, place)
        .unwrap_or_else(|| ("Befund.".to_owned(), decimal_commas(&finding.text)));
    Message {
        status,
        title,
        text,
    }
}

fn sentence(finding: &Befund, place: &Place<'_>) -> Option<(String, String)> {
    let room = place.room;
    let flow = number(room.supply_temperature_c, 0);
    let subject = place.subject();
    let valve = place.valve();
    let water = place.water();
    Some(match finding.code {
        "LAST_UNERREICHBAR" => (
            match place.numbered {
                Some(position) => format!("Heizkörper {position} nicht ausreichend."),
                None => "Heizkörper nicht ausreichend.".to_owned(),
            },
            format!(
                "Bei {flow} °C Vorlauf gibt der Heizkörper höchstens {} W ab, unabhängig vom Massenstrom. Der gespeicherte Massenstrom von {water} und die Ventileinstellung sind nicht verwendbar.",
                number(place.load?.1, 0)
            ),
        ),
        "SUCHGRENZE_OBEN" => (
            format!("{subject} ist zu knapp bemessen."),
            format!(
                "Die Spreizung müsste unter 2,1 K liegen. Der gespeicherte Massenstrom von {water} reicht nicht aus und ist nicht verwendbar."
            ),
        ),
        "SUCHGRENZE_UNTEN" => (
            format!("{subject} ist sehr groß bemessen."),
            format!("Erforderlich ist weniger als der gespeicherte Massenstrom von {water}."),
        ),
        "VENTIL_ZU_KLEIN" if finding.stufe == Stufe::Sperre => (
            format!("{valve} ist zu klein."),
            "Auch voll geöffnet erreicht es innerhalb der zulässigen Regelabweichung nicht den erforderlichen Massenstrom.".to_owned(),
        ),
        "VENTIL_ZU_KLEIN" => (
            format!("{valve} ist ohne Optimierung zu klein."),
            "Maßgebend ist der optimierte Massenstrom.".to_owned(),
        ),
        "KLEINSTE_VOREINSTELLUNG" => (
            format!("{valve} steht auf der kleinsten Stufe."),
            "Der Massenstrom liegt über dem Bedarf.".to_owned(),
        ),
        "VENTIL_DRUCKGRENZE" => (
            format!("{valve} liegt über der Druckgrenze."),
            "Der Auslegungsdruck ist höher, als die Ventiltabelle zulässt.".to_owned(),
        ),
        "WARNKENNZEICHEN" => (
            "Das Warnzeichen im Projekt passt nicht.".to_owned(),
            format!("{valve} ist im Projekt anders gekennzeichnet, als die Nachrechnung ergibt."),
        ),
        "FLAECHENLEISTUNG" => (
            "Fußbodenheizung nicht beurteilt.".to_owned(),
            format!(
                "Im Projekt steht keine Leistung für {}. Mit dem Heizungsprüfer nachrechnen.",
                if place.circuits == 1 {
                    "den Kreis".to_owned()
                } else {
                    format!("die {} Kreise", place.circuits)
                }
            ),
        ),
        "OHNE_HEIZFLAECHE" => (
            "Keine Heizfläche.".to_owned(),
            format!(
                "Der Raum braucht {} W, im Projekt stehen aber weder Heizkörper noch Fußbodenkreis.",
                number(room.radiator_load_w(), 0)
            ),
        ),
        "UNTERDECKUNG" => (
            "Höherer Massenstrom nötig.".to_owned(),
            format!(
                "Beim Temperaturpaar {flow}/{} °C geben die Heizkörper weniger ab als die erforderlichen {} W. Der Rücklauf muss höher liegen.",
                number(room.return_temperature_c, 0),
                number(room.radiator_load_w(), 0)
            ),
        ),
        "VERALTET" => (
            "Veraltete Werte im Projekt.".to_owned(),
            "Die Optimierung ist im Raum abgeschaltet, gespeichert sind aber noch optimierte Werte.".to_owned(),
        ),
        "KATALOG_DEFEKT" => (
            "Fehler im Heizkörperkatalog.".to_owned(),
            format!("{subject} hat dort keine brauchbaren Leistungsangaben."),
        ),
        "ABWEICHUNG" => (
            "Gespeicherte Werte passen nicht.".to_owned(),
            format!("{subject} ergibt nachgerechnet andere Werte, als im Projekt stehen."),
        ),
        "OFFEN" => (
            format!("{subject} ist nicht beurteilt."),
            open_reason(&finding.text, place),
        ),
        _ => return None,
    })
}

/// Der Kern nennt offene Punkte nur als Text, teils mit Datensatzfeldern.
fn open_reason(text: &str, place: &Place<'_>) -> String {
    let valve = place
        .radiator
        .map_or("", |radiator| radiator.valve_key.as_str());
    if text.starts_with("Mehrere Katalogzeilen") {
        "Im Katalog passen mehrere Einträge zu Typ und Maßen.".to_owned()
    } else if text.starts_with("Heizkörper im Katalog") {
        "Im Katalog gibt es keinen Eintrag zu Typ und Maßen.".to_owned()
    } else if text.starts_with("Ventil nicht geprüft") {
        format!("Zum Ventiltyp {valve} fehlen Daten im Armaturenstamm.")
    } else if text.starts_with("Rücklauf") {
        "Der Rücklauf lässt sich nicht berechnen, weil die Leistung fehlt.".to_owned()
    } else {
        "Diese Ventilbauart rechnet DBR nicht nach.".to_owned()
    }
}
