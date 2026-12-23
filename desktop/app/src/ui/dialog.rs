//! Öffnen- und Speichern-Dialog von Windows (`comdlg32`), ohne eigene Crate.
//!
//! Nur dieses Modul enthält `unsafe`. Die Oberfläche kennt lediglich
//! [`FileQuestion`] und bekommt die Antwort über eine austauschbare Funktion,
//! deshalb laufen ihre Tests ohne Dialog.

use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Vorhandene Datei wählen.
    Open,
    /// Neue Datei benennen, vorhandene Namen lehnt der Aufrufer ab.
    SaveNew,
    /// Datei benennen, Windows fragt vor dem Ersetzen.
    SaveOrReplace,
}

#[derive(Clone, Debug)]
pub struct FileQuestion {
    pub purpose: Purpose,
    pub title: &'static str,
    /// Beschriftung des Dateityps und Muster, etwa `*.db3`.
    pub filter: (&'static str, &'static str),
    /// Endung ohne Punkt für Namen ohne Endung.
    pub extension: &'static str,
    pub folder: Option<PathBuf>,
    pub name: String,
}

/// `Ok(None)` heißt abgebrochen, `Err` nennt den Grund aus Windows.
pub type Answer = Result<Option<PathBuf>, String>;
pub type Ask = Box<dyn Fn(&FileQuestion) -> Answer>;

/// Längster Pfad unter Windows samt Nullzeichen.
const BUFFER: usize = 32_768;

const HIDE_READ_ONLY: u32 = 0x4;
const OVERWRITE_PROMPT: u32 = 0x2;
const NO_CHANGE_DIR: u32 = 0x8;
const PATH_MUST_EXIST: u32 = 0x800;
const FILE_MUST_EXIST: u32 = 0x1000;
const EXPLORER: u32 = 0x8_0000;

/// `OPENFILENAMEW` aus `commdlg.h`.
#[repr(C)]
struct OpenFileName {
    struct_size: u32,
    owner: *mut c_void,
    instance: *mut c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: *mut c_void,
    template_name: *const u16,
    reserved: *mut c_void,
    reserved_number: u32,
    flags_ex: u32,
}

/// Windows erkennt die Fassung an der Größe. Weicht sie ab, stimmt ein Feld nicht.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<OpenFileName>() == 152);

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(question: *mut OpenFileName) -> i32;
    fn GetSaveFileNameW(question: *mut OpenFileName) -> i32;
    fn CommDlgExtendedError() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetActiveWindow() -> *mut c_void;
}

/// UTF-16 mit Nullzeichen am Ende, ohne Nullzeichen mittendrin.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide()
        .filter(|unit| *unit != 0)
        .chain([0])
        .collect()
}

/// Beschriftung und Muster, jeweils mit Nullzeichen, am Ende ein zweites.
fn wide_filter((label, pattern): (&str, &str)) -> Vec<u16> {
    let shown = format!("{label} ({pattern})");
    let mut filter = wide(OsStr::new(&shown));
    filter.extend(wide(OsStr::new(pattern)));
    filter.push(0);
    filter
}

/// Puffer für Vorschlag und Antwort. `None`, wenn der Vorschlag nicht passt.
fn name_buffer(name: &str) -> Option<Vec<u16>> {
    let mut buffer = wide(OsStr::new(name));
    (buffer.len() <= BUFFER).then(|| {
        buffer.resize(BUFFER, 0);
        buffer
    })
}

fn flags(purpose: Purpose) -> u32 {
    let common = EXPLORER | HIDE_READ_ONLY | NO_CHANGE_DIR | PATH_MUST_EXIST;
    common
        | match purpose {
            Purpose::Open => FILE_MUST_EXIST,
            Purpose::SaveNew => 0,
            Purpose::SaveOrReplace => OVERWRITE_PROMPT,
        }
}

/// Rückgabe 0 mit Fehlernummer 0 ist ein Abbruch, sonst ein Fehler.
fn answer(accepted: bool, error: u32, buffer: &[u16]) -> Answer {
    if accepted {
        let end = buffer.iter().position(|unit| *unit == 0);
        let path = OsString::from_wide(&buffer[..end.unwrap_or(buffer.len())]);
        Ok(Some(PathBuf::from(path)))
    } else if error == 0 {
        Ok(None)
    } else {
        Err(format!("CommDlgExtendedError 0x{error:04X}"))
    }
}

/// Zeigt den Dialog über dem aktiven Fenster und wartet auf die Antwort.
pub fn ask_windows(question: &FileQuestion) -> Answer {
    let mut file = name_buffer(&question.name).ok_or("Der vorgeschlagene Name ist zu lang.")?;
    let filter = wide_filter(question.filter);
    let title = wide(OsStr::new(question.title));
    let extension = wide(OsStr::new(question.extension));
    // Der Dialog versteht nur vollständige Pfade mit Rückstrichen.
    let folder = question
        .folder
        .as_deref()
        .and_then(|folder| std::path::absolute(folder).ok())
        .map(|folder| wide(Path::as_os_str(&folder)));
    let mut request = OpenFileName {
        struct_size: size_of::<OpenFileName>() as u32,
        owner: std::ptr::null_mut(),
        instance: std::ptr::null_mut(),
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: BUFFER as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: folder
            .as_ref()
            .map_or(std::ptr::null(), |text| text.as_ptr()),
        title: title.as_ptr(),
        flags: flags(question.purpose),
        file_offset: 0,
        file_extension: 0,
        default_extension: extension.as_ptr(),
        custom_data: 0,
        hook: std::ptr::null_mut(),
        template_name: std::ptr::null(),
        reserved: std::ptr::null_mut(),
        reserved_number: 0,
        flags_ex: 0,
    };
    // SAFETY: Aufbau und Größe von `request` entsprechen OPENFILENAMEW (oben
    // geprüft). Alle Zeiger sind null oder zeigen auf nullterminierte Puffer,
    // die bis zum Ende dieser Funktion leben. `file` ist genau `max_file`
    // Zeichen lang, Windows schreibt nie darüber hinaus. Der Aufruf kehrt erst
    // nach dem Schließen zurück, danach hält Windows keinen Zeiger mehr.
    let (accepted, error) = unsafe {
        request.owner = GetActiveWindow();
        let accepted = match question.purpose {
            Purpose::Open => GetOpenFileNameW(&mut request),
            Purpose::SaveNew | Purpose::SaveOrReplace => GetSaveFileNameW(&mut request),
        };
        (accepted != 0, CommDlgExtendedError())
    };
    answer(accepted, error, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_terminated_and_filters_end_with_two_zeros() {
        assert_eq!(wide(OsStr::new("a\0b")), [97, 98, 0]);
        let filter = wide_filter(("DanBasic-Projekt", "*.db3"));
        let text = String::from_utf16(&filter).unwrap();
        assert_eq!(text, "DanBasic-Projekt (*.db3)\0*.db3\0\0");
    }

    #[test]
    fn long_paths_fit_and_longer_ones_are_refused_before_the_call() {
        let buffer = name_buffer("bericht.html").unwrap();
        assert_eq!(buffer.len(), BUFFER);
        assert_eq!(
            name_buffer(&"x".repeat(BUFFER - 1)).unwrap().last(),
            Some(&0)
        );
        assert!(name_buffer(&"x".repeat(BUFFER)).is_none());
        let question = FileQuestion {
            purpose: Purpose::SaveNew,
            title: "Test",
            filter: ("Test", "*.db3"),
            extension: "db3",
            folder: None,
            name: "x".repeat(BUFFER),
        };
        assert!(ask_windows(&question).unwrap_err().contains("zu lang"));
    }

    #[test]
    fn cancelling_is_no_error() {
        let long = format!(r"C:\{}\ddb8.db3", "ä".repeat(400));
        let mut buffer = wide(OsStr::new(&long));
        buffer.extend([120, 0]);
        assert_eq!(answer(true, 0, &buffer), Ok(Some(PathBuf::from(&long))));
        assert_eq!(answer(true, 0, &[97, 98]), Ok(Some(PathBuf::from("ab"))));
        assert_eq!(answer(false, 0, &buffer), Ok(None));
        let error = answer(false, 0x3003, &buffer).unwrap_err();
        assert_eq!(error, "CommDlgExtendedError 0x3003");
    }

    #[test]
    fn only_reports_may_replace_a_file() {
        let has = |purpose, flag| flags(purpose) & flag != 0;
        assert!(has(Purpose::Open, FILE_MUST_EXIST));
        assert!(!has(Purpose::SaveNew, OVERWRITE_PROMPT | FILE_MUST_EXIST));
        assert!(has(Purpose::SaveOrReplace, OVERWRITE_PROMPT));
        for purpose in [Purpose::Open, Purpose::SaveNew, Purpose::SaveOrReplace] {
            assert!(has(purpose, NO_CHANGE_DIR));
        }
    }
}
