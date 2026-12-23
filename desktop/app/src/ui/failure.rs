//! Fehler für Anwender: ein deutscher Satz mit nächstem Schritt. Der Text des
//! Rechenkerns, teils englisch, steht in den technischen Einzelheiten.

use std::io::ErrorKind;
use std::path::Path;

use rusqlite::ErrorCode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub text: String,
    /// Originalmeldung, leer, wenn es nichts zu ergänzen gibt.
    pub detail: String,
}

impl Failure {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            detail: String::new(),
        }
    }

    fn with_reason(what: &str, error: &anyhow::Error, otherwise: &str) -> Self {
        Self {
            text: format!("{what} {}", reason(error).unwrap_or(otherwise)),
            detail: format!("{error:#}"),
        }
    }

    pub fn opening(path: &Path, error: &anyhow::Error) -> Self {
        Self::with_reason(
            &format!("{} wurde nicht geöffnet.", path.display()),
            error,
            "Sie enthält kein vollständiges Projekt aus DanBasic 8.",
        )
    }

    pub fn saving_copy(error: &anyhow::Error) -> Self {
        Self::with_reason(
            "Die Kopie wurde nicht gespeichert.",
            error,
            "Die Prüfung nach dem Schreiben ist fehlgeschlagen, es wurde nichts angelegt.",
        )
    }

    pub fn saving_report(error: &anyhow::Error) -> Self {
        Self::with_reason(
            "Der Bericht wurde nicht gespeichert.",
            error,
            "Bitte einen anderen Ort wählen.",
        )
    }

    pub fn catalog(file: &str, error: &anyhow::Error) -> Self {
        Self::with_reason(
            &format!("{file} ist nicht lesbar."),
            error,
            "Sie ist beschädigt oder stammt nicht aus DanBasic 8.",
        )
    }

    pub fn dialog(detail: String) -> Self {
        Self {
            text: "Der Dateidialog von Windows ließ sich nicht öffnen. Ein Projekt lässt sich auch ins Fenster ziehen.".to_owned(),
            detail,
        }
    }
}

fn reason(error: &anyhow::Error) -> Option<&'static str> {
    error
        .chain()
        .find_map(|cause| {
            let io = cause.downcast_ref::<std::io::Error>();
            let sql = cause.downcast_ref::<rusqlite::Error>();
            io.and_then(|io| io_reason(io.kind()))
                .or_else(|| sql?.sqlite_error_code().and_then(sql_reason))
        })
        .or_else(|| core_reason(&format!("{error:#}")))
}

fn io_reason(kind: ErrorKind) -> Option<&'static str> {
    Some(match kind {
        ErrorKind::NotFound => "Die Datei oder ihr Ordner fehlt.",
        ErrorKind::PermissionDenied => "Windows verweigert den Zugriff.",
        ErrorKind::StorageFull => "Der Datenträger ist voll.",
        _ => return None,
    })
}

fn sql_reason(code: ErrorCode) -> Option<&'static str> {
    Some(match code {
        ErrorCode::NotADatabase => "Es ist keine Datenbank.",
        ErrorCode::DatabaseCorrupt => "Die Datenbank ist beschädigt.",
        ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => {
            "Ein anderes Programm hält die Datei gesperrt."
        }
        _ => return None,
    })
}

/// Der Kern meldet Text. Erkannt wird, was der Anwender selbst beheben kann.
fn core_reason(text: &str) -> Option<&'static str> {
    [
        (
            "Projekt in DanBasic schließen",
            "Das Projekt ist noch in DanBasic geöffnet. Dort schließen und erneut versuchen.",
        ),
        (
            "Trigger oder Sichten",
            "Die Datei enthält fremde Automatik und wird deshalb nicht bearbeitet.",
        ),
        ("maximum is", "Eine Angabe ist zu lang für DanBasic."),
        (
            "cannot encode",
            "Eine Angabe enthält Zeichen, die DanBasic nicht speichern kann.",
        ),
        (
            "start or end with blanks",
            "Eine Angabe beginnt oder endet mit einem Leerzeichen.",
        ),
        (
            "must be 0..=8",
            "Eine Dämmklasse liegt nicht zwischen 0 und 8.",
        ),
        (
            "must not be negative",
            "Ein Wert ist negativ. Bitte korrigieren.",
        ),
        (
            "ist eine Datenbank",
            "Unter diesem Namen liegt eine Datenbank. Bitte anders benennen.",
        ),
        (
            "refusing to overwrite",
            "Diese Datei gibt es schon. Bitte anders benennen.",
        ),
    ]
    .into_iter()
    .find(|(part, _)| text.contains(part))
    .map(|(_, sentence)| sentence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn causes_become_german_sentences_and_keep_the_original() {
        let io = |kind| anyhow::Error::from(std::io::Error::from(kind)).context("cannot open");
        let sql = |code| {
            let error = rusqlite::ffi::Error {
                code,
                extended_code: std::num::NonZero::new(1).unwrap(),
            };
            anyhow::Error::from(rusqlite::Error::SqliteFailure(error, None))
        };
        for (error, sentence) in [
            (io(ErrorKind::NotFound), "Ordner fehlt."),
            (io(ErrorKind::PermissionDenied), "verweigert den Zugriff."),
            (io(ErrorKind::StorageFull), "Datenträger ist voll."),
            (io(ErrorKind::TimedOut), "nichts angelegt."),
            (sql(ErrorCode::NotADatabase), "keine Datenbank."),
            (sql(ErrorCode::DatabaseCorrupt), "ist beschädigt."),
            (sql(ErrorCode::DatabaseBusy), "Datei gesperrt."),
            (sql(ErrorCode::SchemaChanged), "nichts angelegt."),
            (anyhow!("x: date is 20 bytes; maximum is 13"), "zu lang"),
            (anyhow!("refusing to overwrite the source"), "gibt es schon"),
            (anyhow!("validation failed: x"), "nichts angelegt."),
        ] {
            let failure = Failure::saving_copy(&error);
            assert!(failure.text.contains(sentence), "{failure:?}");
            assert_eq!(failure.detail, format!("{error:#}"));
        }
    }
}
