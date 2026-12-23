use super::model::Plan;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
const MAX: u64 = 16 * 1024 * 1024;
pub struct Saved {
    pub path: PathBuf,
    pub plan: Plan,
    bytes: Vec<u8>,
}
pub fn is_dbr(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dbr"))
}
fn read(p: &Path) -> Result<Vec<u8>> {
    ensure!(is_dbr(p), "Dateiendung .dbr erforderlich.");
    let mut buf = Vec::new();
    fs::File::open(p)?.take(MAX + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() as u64 <= MAX, "DBR-Datei größer als 16 MB.");
    Ok(buf)
}
impl Saved {
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = read(path)?;
        let mut plan: Plan =
            serde_json::from_slice(&bytes).context("Ungültige DBR-Projektdatei")?;
        if matches!(
            plan.format.as_str(),
            "dbr.plan/1" | "dbr.plan/2" | "dbr.plan/3" | "dbr.plan/4"
        ) {
            plan.format = super::model::VERSION.into();
        }
        plan.validate()?;
        plan.distribute();
        Ok(Self {
            path: path.to_owned(),
            plan,
            bytes,
        })
    }
    pub fn save(plan: &Plan, path: &Path, previous: Option<&Self>) -> Result<Self> {
        ensure!(is_dbr(path), "Bitte mit der Endung .dbr speichern.");
        plan.validate()?;
        let bytes = serde_json::to_vec_pretty(plan)?;
        ensure!(bytes.len() as u64 <= MAX, "Projekt größer als 16 MB.");
        let mut temp = path.as_os_str().to_os_string();
        temp.push(format!(".{}.tmp", std::process::id()));
        let temp = PathBuf::from(temp);
        let mut file = fs::File::create_new(&temp)?;
        let result = (|| -> Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            if let Some(old) = previous {
                ensure!(
                    old.path == path && read(path)? == old.bytes,
                    "Datei wurde extern geändert. Bitte unter neuem Namen speichern."
                );
                fs::rename(&temp, path)?;
            } else {
                fs::hard_link(&temp,path).context("Neue Datei konnte nicht angelegt werden. Freien Namen auf einem lokalen Laufwerk wählen")?;
            }
            Ok(())
        })();
        let _ = fs::remove_file(&temp);
        result?;
        Ok(Self {
            path: path.to_owned(),
            plan: plan.clone(),
            bytes,
        })
    }
}
