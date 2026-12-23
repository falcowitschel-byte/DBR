//! Gemeinsame Helfer der Testdateien. Alle Fälle entstehen aus Kopien der
//! mitgelieferten Beispiele, die Vorlagen bleiben unverändert.
#![allow(dead_code)] // Jede Testdatei nutzt nur einen Teil.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use danbasic8::catalog::{VdiRadiatorRow, load_vdi_radiator_rows};
use danbasic8::{Project, load_project};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

pub fn sample_path(number: u8) -> PathBuf {
    data(&format!("sample{number}/ddb8.db3"))
}

pub fn sample(number: u8) -> Project {
    load_project(sample_path(number)).unwrap()
}

pub fn catalog_path() -> PathBuf {
    data("vdi-catalog-sample.db3")
}

pub fn catalog() -> Vec<VdiRadiatorRow> {
    load_vdi_radiator_rows(&catalog_path()).unwrap()
}

/// Armaturenstamm mit der Familie `V41DDAN11A001000015001`.
pub fn sta_path() -> PathBuf {
    data("db8sta-v41d-sample.db3")
}

/// Synthetische V31D-/V44D-Zeilen der Durchflussregler.
pub fn regler_path() -> PathBuf {
    data("db8-v44d-loader-fixture.db3")
}

pub fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// Veränderbare Kopie einer Datenbank in einem eigenen Ordner.
pub struct Kopie {
    pub dir: PathBuf,
    pub path: PathBuf,
}

impl Kopie {
    pub fn of(source: &Path, name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dbr-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ddb8.db3");
        std::fs::copy(source, &path).unwrap();
        Self { dir, path }
    }

    pub fn sample(number: u8, name: &str) -> Self {
        Self::of(&sample_path(number), name)
    }

    pub fn text(&self) -> String {
        text(&self.path)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn sql(&self, sql: &str) {
        Connection::open(&self.path)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    pub fn blob(&self, table: &str, key: &str) -> Vec<u8> {
        Connection::open(&self.path)
            .unwrap()
            .query_row(
                &format!("SELECT DATEN FROM \"{table}\" WHERE KEY LIKE ?"),
                [format!("{key}%")],
                |row| row.get(0),
            )
            .unwrap()
    }

    pub fn set_blob(&self, table: &str, key: &str, blob: &[u8]) {
        let changed = Connection::open(&self.path)
            .unwrap()
            .execute(
                &format!("UPDATE \"{table}\" SET DATEN=? WHERE KEY LIKE ?"),
                params![blob, format!("{key}%")],
            )
            .unwrap();
        assert_eq!(changed, 1, "{table} {key}");
    }

    /// Überschreibt Bytes genau eines Datensatzes.
    pub fn patch(&self, table: &str, key: &str, offset: usize, bytes: &[u8]) -> &Self {
        let mut blob = self.blob(table, key);
        blob[offset..offset + bytes.len()].copy_from_slice(bytes);
        self.set_blob(table, key, &blob);
        self
    }

    pub fn zahl(&self, table: &str, key: &str, offset: usize, value: f64) -> &Self {
        self.patch(table, key, offset, &value.to_le_bytes())
    }

    /// Kürzt einen Datensatz auf `length` Bytes.
    pub fn kuerzen(&self, table: &str, key: &str, length: usize) -> &Self {
        let blob = self.blob(table, key);
        self.set_blob(table, key, &blob[..length]);
        self
    }

    pub fn load_error(&self) -> String {
        format!("{:#}", load_project(&self.path).unwrap_err())
    }
}

impl Drop for Kopie {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Ergebnis eines Programmlaufs.
#[derive(Debug)]
pub struct Lauf {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Lauf {
    fn of(output: Output) -> Self {
        Self {
            code: output.status.code(),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|error| panic!("{error}: {self:?}"))
    }

    /// Ausgabe eines erfolgreichen Laufs.
    #[track_caller]
    pub fn ok(self) -> String {
        assert_eq!(self.code, Some(0), "{self:?}");
        self.out
    }

    /// Fehlermeldung eines gescheiterten Laufs (Exitcode 1).
    #[track_caller]
    pub fn fehler(self) -> String {
        assert_eq!(self.code, Some(1), "{self:?}");
        self.err
    }
}

pub fn run(args: &[&str]) -> Lauf {
    run_in(&std::env::temp_dir(), args)
}

pub fn run_in(dir: &Path, args: &[&str]) -> Lauf {
    let output = Command::new(env!("CARGO_BIN_EXE_danbasic8"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    Lauf::of(output)
}

/// Derselbe Befehl als Text, als JSON und mit Pflicht zur Übereinstimmung.
pub struct Dreifach {
    pub text: String,
    pub json: Value,
    pub streng: Lauf,
}

/// Ohne `--require-…` meldet der Befehl nur, der Exitcode bleibt 0.
#[track_caller]
pub fn dreifach(args: &[&str], streng: &str) -> Dreifach {
    let with = |extra: &str| run(&[args, &[extra]].concat());
    let json = with("--json");
    assert_eq!(json.code, Some(0), "{json:?}");
    Dreifach {
        text: run(args).ok(),
        json: json.json(),
        streng: with(streng),
    }
}

#[track_caller]
pub fn enthaelt(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part:?} fehlt in:\n{text}");
    }
}

/// Rohdaten an den MCP-Server, Antworten zeilenweise zurück.
pub fn mcp_roh(input: &[u8]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_danbasic8"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    Lauf::of(child.wait_with_output().unwrap())
        .ok()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Werkzeugaufrufe in einer Sitzung. Liefert je Aufruf (isError, Text).
pub fn mcp_werkzeuge(calls: &[(&str, Value)]) -> Vec<(bool, String)> {
    let mut input = String::new();
    for (id, (name, arguments)) in calls.iter().enumerate() {
        let request = json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": name, "arguments": arguments},
        });
        input.push_str(&format!("{request}\n"));
    }
    let answers = mcp_roh(input.as_bytes());
    assert_eq!(answers.len(), calls.len());
    answers
        .iter()
        .map(|answer| {
            let result = &answer["result"];
            let content = result["content"].as_array().unwrap();
            let text: Vec<&str> = content.iter().filter_map(|c| c["text"].as_str()).collect();
            (result["isError"] == true, text.join("\n"))
        })
        .collect()
}
