//! Einziger Zugang zu SQLite-Dateien. Projekte und Kataloge können von fremden
//! Rechnern stammen. Ihr Schema darf deshalb keine Funktionen auslösen.

use std::path::Path;

use anyhow::{Result, bail};
use rusqlite::{Connection, OpenFlags, config::DbConfig};

/// Größte bekannte Stammdatei 20 MB. Darüber liegt mit Sicherheit etwas anderes.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

fn harden(connection: &Connection) -> Result<()> {
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    connection.execute_batch("PRAGMA cell_size_check=ON;")?;
    Ok(())
}

fn check_size(path: &Path) -> Result<()> {
    let bytes = std::fs::metadata(path)?.len();
    if bytes > MAX_BYTES {
        bail!(
            "{} ist mit {bytes} Bytes zu groß für DanBasic-Daten",
            path.display()
        );
    }
    Ok(())
}

/// Nur lesend öffnen. Schreibversuche scheitern auch bei Programmfehlern.
pub fn open_readonly(path: impl AsRef<Path>) -> Result<Connection> {
    let path = path.as_ref();
    check_size(path)?;
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    harden(&connection)?;
    connection.execute_batch("PRAGMA query_only=ON;")?;
    Ok(connection)
}

/// Arbeitskopie zum Bearbeiten öffnen. DanBasic nutzt weder Trigger noch
/// Sichten. Sie würden beim Speichern unbemerkt mitlaufen.
pub fn open_copy(path: &Path) -> Result<Connection> {
    check_size(path)?;
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    harden(&connection)?;
    let foreign: i64 = connection.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type IN ('trigger','view')",
        [],
        |row| row.get(0),
    )?;
    if foreign != 0 {
        bail!("Projekt enthält {foreign} Trigger oder Sichten und wird nicht bearbeitet");
    }
    Ok(connection)
}
