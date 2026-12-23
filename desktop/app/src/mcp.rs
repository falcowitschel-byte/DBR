//! Optional read-only MCP adapter over stdio.
//!
//! The adapter speaks newline-delimited JSON-RPC 2.0 and exposes a curated
//! set of read-only `danbasic8` CLI operations as MCP tools. It never exposes
//! the writers, export, or GUI commands. Every tool invokes the same binary's
//! CLI implementation, so results stay identical to the documented commands.

use anyhow::Result;
use serde_json::{Map, Value, json};
use std::ffi::OsString;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const LATEST_PROTOCOL: &str = "2025-11-25";
const SUPPORTED_PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_TOOL_TIMEOUT: Duration = Duration::from_secs(30);

struct CliOutput {
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
}

fn tool(name: &str, title: &str, description: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

fn project_schema(extra: Value) -> Value {
    let mut properties = Map::new();
    properties.insert(
        "project".to_string(),
        json!({"type": "string", "description": "Path to a DanBasic ddb8.db3 project (opened read-only)."}),
    );
    for (key, value) in extra.as_object().into_iter().flatten() {
        properties.insert(key.clone(), value.clone());
    }
    json!({
        "type": "object",
        "properties": Value::Object(properties),
        "required": ["project"],
        "additionalProperties": false,
    })
}

fn tool_definitions() -> Value {
    json!({"tools": [
        tool(
            "project_summary",
            "Project summary",
            "Compact project overview as JSON (rooms, levels, invariants, metadata).",
            project_schema(json!({})),
        ),
        tool(
            "project_rooms",
            "Project rooms",
            "Decoded room list. Format defaults to json; csv and tsv are also available.",
            project_schema(json!({
                "format": {"type": "string", "enum": ["json", "csv", "tsv"], "default": "json"}
            })),
        ),
        tool(
            "project_audit",
            "Audit invariants",
            "Audits recovered calculation invariants. With require_exact, a mismatch is returned with isError=true while the JSON report is preserved.",
            project_schema(json!({
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "heating_outputs",
            "Heating outputs",
            "Recomputes radiator heating outputs from VDI 710.02 catalog fields.",
            project_schema(json!({
                "catalog": {"type": "string", "description": "Optional DB8vdi catalog database path."},
                "deduction_percent": {"type": "number", "default": 0.0},
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "optimized_returns",
            "Optimized returns",
            "Recomputes a940 optimized return temperatures and a760 optimized mass flows.",
            project_schema(json!({
                "catalog": {"type": "string"},
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "valve_results",
            "Valve results",
            "Recomputes forward valve kv/control-deviation/preset tuples using V41D rows.",
            project_schema(json!({
                "catalog": {"type": "string"},
                "sta": {"type": "string", "description": "Optional DB8STA database path."},
                "v41d_prefix": {"type": "string"},
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "strand_results",
            "Strand results",
            "Verifies recovered SAD/STD strand pressure identities.",
            project_schema(json!({
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "temperature_results",
            "Temperature optimization",
            "Recomputes per-room/global temperature optimization pairs and compares stored values.",
            project_schema(json!({
                "catalog": {"type": "string"},
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "hk_results",
            "H1024 HK collection",
            "Recomputes the n=1 DB8vdi tagHK collection and pure hkNachrechnen values, including stored ground truth and gate-0 skip scope.",
            project_schema(json!({
                "catalog": {"type": "string"},
                "require_exact": {"type": "boolean", "default": false}
            })),
        ),
        tool(
            "catalog_inspect",
            "Catalog inventory",
            "Read-only structural inventory of an installed VDI radiator catalog DB.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Path to DB8vdi.db3."},
                    "labels": {"type": "boolean", "default": false}
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        tool(
            "alt_valve_probe",
            "Alternative valve probe",
            "Research-only derived type-L alternative-valve vectors; stored_oracle=false and not a DB8 project workflow.",
            json!({
                "type": "object",
                "properties": {
                    "sta": {"type": "string"},
                    "v41d_prefix": {"type": "string"},
                    "volume_l_h": {"type": "number", "default": 61.84}
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "backcalc_probe",
            "Back-calculation probe",
            "Research-only derived h1024 hkLeistungRueckrechnen design/scan vectors; no DB8 caller or stored oracle.",
            json!({
                "type": "object",
                "properties": {
                    "old_flow_c": {"type": "number", "default": 56.0},
                    "room_c": {"type": "number", "default": 20.0},
                    "reference_output_w": {"type": "number", "default": 3083.0},
                    "exponent": {"type": "number", "default": 1.327},
                    "mode": {"type": "string", "enum": ["M", "S", "A", "E"], "default": "M"},
                    "design_mass_kg_h": {"type": "number"}
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "einrohr_probe",
            "Einrohr/QT probe",
            "Research-only pure Einrohr/QT formula vectors; no EID project data. Values are in recovered function order: spread [K]; pump-head [p1..p6]; pressure-loss [p1,p2,p3,mode,p5,p6,p7]; pressure-loss-corrected [q_m3h,kvs,rho].",
            json!({
                "type": "object",
                "properties": {
                    "formula": {"type": "string", "enum": ["spread", "pump-head", "pressure-loss", "pressure-loss-corrected"], "default": "pump-head"},
                    "values": {"type": "array", "items": {"type": "number"}, "description": "Numeric arguments in recovered order."}
                },
                "required": ["values"],
                "additionalProperties": false
            }),
        ),
        tool(
            "vdi_part06_probe",
            "VDI Part 6 reference probe",
            "Research-only VDI 3805 Part 6 (2022-01) printed standard example equations (air/heating/cooling). Not recovered proprietary DanBasic scripts, not project/tagHK data. Values: air [t_c,phi_percent]; heating [tv,tr,te,viskw]; cooling [tv,tr,te,phi_percent,viskw]. viskw uses the printed table scale 0.538/1.090 (10^-6 m²/s applied internally).",
            json!({
                "type": "object",
                "properties": {
                    "formula": {"type": "string", "enum": ["air", "heating", "cooling"], "default": "heating"},
                    "values": {"type": "array", "items": {"type": "number"}, "description": "air: t_c,phi_percent; heating: tv,tr,te,viskw; cooling: tv,tr,te,phi_percent,viskw."}
                },
                "required": ["values"],
                "additionalProperties": false
            }),
        ),
        tool(
            "qt_setting_probe",
            "QT sensor setting probe",
            "Research-only pure FUN_00460890 QT sensor-setting table interpolation (EID+0xd8, revolutions) from raw DB8.EXE tables. Derived vectors only; no EID rows/runtime oracle. Inputs: TR_nach°C, temperature range 0/1, flow-controller percent, DN. Out-of-table memory-dependent paths return null.",
            json!({
                "type": "object",
                "properties": {
                    "tr_c": {"type": "number", "description": "TR_nach in °C (EID+0xd0)."},
                    "bereich_index": {"type": "integer", "enum": [0, 1], "description": "Temperature range selector (EID+0x10e)."},
                    "regler_percent": {"type": "number", "description": "Flow-controller setting percent (EID+0x10f)."},
                    "dn": {"type": "number", "description": "Nominal diameter DN (V21D+0x38)."}
                },
                "required": ["tr_c", "bereich_index", "regler_percent", "dn"],
                "additionalProperties": false
            }),
        ),
        tool(
            "flow_controller_probe",
            "Flow controller probe (Branch A/S)",
            "Research-only pure FUN_0045e220/FUN_0045fa30 flow-controller cores from derived vectors. No EID rows/runtime oracle; not pump sizing. Inputs are internal q_m3h plus higher V44D row q_hi,x_hi,a_hi,y_hi and lower row q_lo,x_lo,y_lo. branch defaults to a (A_hi!=0; x=-1 sentinel handled inside); branch=s is the in-bracket caller-S core (A_hi≈0 or both x≈0) and requires kvs,rho for its bug-faithful dp. Out-of-precondition inputs return null.",
            json!({
                "type": "object",
                "properties": {
                    "q_m3h": {"type": "number"},
                    "q_hi": {"type": "number"},
                    "x_hi": {"type": "number"},
                    "a_hi": {"type": "number"},
                    "y_hi": {"type": "number"},
                    "q_lo": {"type": "number"},
                    "x_lo": {"type": "number"},
                    "y_lo": {"type": "number"},
                    "branch": {"type": "string", "enum": ["a", "s"], "default": "a"},
                    "kvs": {"type": "number", "description": "Required for branch s; ignored by a."},
                    "rho": {"type": "number", "description": "Required for branch s; ignored by a."}
                },
                "required": ["q_m3h", "q_hi", "x_hi", "a_hi", "y_hi", "q_lo", "x_lo", "y_lo"],
                "additionalProperties": false
            }),
        ),
        tool(
            "flow_controller_evaluate_probe",
            "Composed V44D flow evaluation probe",
            "Research-only composed pure FUN_0045e220 q step: reads one V44D family from DB8STA read-only, runs bracket search in KEY order, Branch-A/S dispatch and fallback/above-first outcome. Select exactly one of family+Kvs, a V31D key (family derived as V44D+key[4:22], Kvs read from V31D+0x38), or a tagKATREIB6 header hex (task-40 V31X list rebuild + strict holeVent first V31D row, then evaluate). No EID project data/runtime oracle; not pump sizing. Returns evaluation kind/indices/result or above_first.",
            json!({
                "type": "object",
                "properties": {
                    "family": {"type": "string", "description": "22-byte V44D DATEN prefix."},
                    "v31d_key": {"type": "string", "description": "V31D key/prefix; derives V44D family and Kvs. Mutually exclusive with family/kvs."},
                    "tag_hex": {"type": "string", "description": "tagKATREIB6 header hex; selects V31D via task-40 model. Mutually exclusive with family/v31d_key/kvs."},
                    "q_m3h": {"type": "number", "description": "Internal q = V_lh * 0.001."},
                    "kvs": {"type": "number", "description": "Required with family; must be omitted (or null) with v31d_key/tag_hex."},
                    "rho": {"type": "number"},
                    "sta": {"type": "string", "description": "Optional DB8STA path; defaults to db8sta.db3 in the folder Stamm beside the program, the program folder or C:\\Danfoss\\DanBasic8\\Stamm."}
                },
                "required": ["q_m3h", "rho"],
                "additionalProperties": false
            }),
        ),
        tool(
            "holevent_tag_probe",
            "Pure holeVent tag→key candidates",
            "Research-only parser for a tagKATREIB6 header (hex, at least48 bytes; trailing doubles ignored). Returns V11D/V21D/V31D-filter/V31D-exact/V31X key candidates. Without sta, no selection is attempted. With sta, rebuilds the task-40 V31X list read-only from V31D head rows and returns the strict holeVent first-row outcome (selected/missing_v31x_key/no_strict_match) with V31D key, V44D family and Kvs. No EID project data/runtime oracle.",
            json!({
                "type": "object",
                "properties": {
                    "tag_hex": {"type": "string", "description": "Hex bytes of at least the 48-byte tag header; whitespace ignored."},
                    "sta": {"type": "string", "description": "Optional DB8STA path; enables V31X list rebuild and row selection."}
                },
                "required": ["tag_hex"],
                "additionalProperties": false
            }),
        ),
    ]})
}

fn ensure_allowed(args: &Map<String, Value>, allowed: &[&str]) -> std::result::Result<(), String> {
    if let Some(key) = args.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("unknown argument {key:?}"));
    }
    Ok(())
}

/// Eine Werkzeuganfrage ist wenige hundert Bytes lang.
const MAX_MESSAGE_BYTES: u64 = 1024 * 1024;

/// Werte landen auf der Kommandozeile. Ein führender Bindestrich würde dort
/// als Option gelesen statt als Pfad.
fn plain_value(key: &str, value: &str) -> std::result::Result<String, String> {
    if value.starts_with('-') || value.contains('\0') {
        return Err(format!("{key} must not start with '-' or contain NUL"));
    }
    Ok(value.to_owned())
}

fn required_string(args: &Map<String, Value>, key: &str) -> std::result::Result<String, String> {
    match args.get(key) {
        Some(Value::String(value)) if !value.is_empty() => plain_value(key, value),
        Some(Value::String(_)) => Err(format!("{key} must not be empty")),
        Some(_) => Err(format!("{key} must be a string")),
        None => Err(format!("missing required argument {key}")),
    }
}

fn optional_string(
    args: &Map<String, Value>,
    key: &str,
) -> std::result::Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.is_empty() => plain_value(key, value).map(Some),
        Some(Value::String(_)) => Err(format!("{key} must not be empty")),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

fn optional_bool(
    args: &Map<String, Value>,
    key: &str,
    default: bool,
) -> std::result::Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(format!("{key} must be a boolean")),
    }
}

fn optional_number(
    args: &Map<String, Value>,
    key: &str,
) -> std::result::Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(value)) => value
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a finite number")),
        Some(_) => Err(format!("{key} must be a number")),
    }
}

fn required_number(args: &Map<String, Value>, key: &str) -> std::result::Result<f64, String> {
    optional_number(args, key)?.ok_or_else(|| format!("missing required argument {key}"))
}

fn number_option(flag: &str, value: f64) -> OsString {
    format!("{flag}={value}").into()
}

fn add_optional_value(args: &mut Vec<OsString>, flag: &str, value: Option<String>) {
    if let Some(value) = value {
        args.push(flag.into());
        args.push(value.into());
    }
}

fn add_project_flags(
    args: &mut Vec<OsString>,
    source: &Map<String, Value>,
) -> std::result::Result<(), String> {
    add_optional_value(args, "--catalog", optional_string(source, "catalog")?);
    Ok(())
}

fn run_cli(exe: &Path, args: &[OsString]) -> std::result::Result<CliOutput, String> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let timeout = std::env::var("DANBASIC_MCP_TOOL_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|millis| *millis > 0)
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_TOOL_TIMEOUT);
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start danbasic8 CLI: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "could not capture danbasic8 stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "could not capture danbasic8 stderr".to_string())?;
    let stdout_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut stdout = stdout;
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut stderr = stderr;
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        let state = child
            .try_wait()
            .map_err(|e| format!("could not wait for danbasic8 CLI: {e}"))?;
        if let Some(status) = state {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(format!(
                "danbasic8 CLI exceeded tool timeout ({} ms)",
                timeout.as_millis()
            ));
        }
        thread::sleep(Duration::from_millis(5));
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| "stdout reader thread panicked".to_string())?
        .map_err(|error| format!("could not read danbasic8 stdout: {error}"))?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "stderr reader thread panicked".to_string())?
        .map_err(|error| format!("could not read danbasic8 stderr: {error}"))?;
    Ok(CliOutput {
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        exit_code: status.code(),
    })
}

fn tool_result(output: CliOutput) -> Value {
    let mut content = Vec::new();
    if !output.stdout.is_empty() {
        content.push(json!({"type": "text", "text": output.stdout}));
    }
    if !output.stderr.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!("stderr (exit {}): {}", output.exit_code.map_or_else(|| "unknown".to_string(), |code| code.to_string()), output.stderr)
        }));
    }
    if content.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!("danbasic8 exited with status {:?} and no output", output.exit_code)
        }));
    }
    json!({"content": content, "isError": output.exit_code != Some(0)})
}

fn call_tool(
    name: &str,
    args: &Map<String, Value>,
    exe: &Path,
) -> std::result::Result<Value, String> {
    let mut cli: Vec<OsString> = vec![name_to_cli(name).into()];
    let mut explicit_json_flag = false;
    match name {
        "project_summary" => {
            ensure_allowed(args, &["project"])?;
        }
        "project_rooms" => {
            ensure_allowed(args, &["project", "format"])?;
            let format = optional_string(args, "format")?.unwrap_or_else(|| "json".to_string());
            if !matches!(format.as_str(), "json" | "csv" | "tsv") {
                return Err("format must be json, csv or tsv".to_string());
            }
            cli.push("--format".into());
            cli.push(format.into());
            explicit_json_flag = true;
        }
        "project_audit" | "strand_results" => {
            ensure_allowed(args, &["project", "require_exact"])?;
            if optional_bool(args, "require_exact", false)? {
                cli.push("--require-exact".into());
            }
        }
        "heating_outputs" => {
            ensure_allowed(
                args,
                &["project", "catalog", "deduction_percent", "require_exact"],
            )?;
            add_project_flags(&mut cli, args)?;
            if let Some(value) = optional_number(args, "deduction_percent")? {
                cli.push(number_option("--deduction-percent", value));
            }
            if optional_bool(args, "require_exact", false)? {
                cli.push("--require-exact".into());
            }
        }
        "optimized_returns" | "temperature_results" | "hk_results" => {
            ensure_allowed(args, &["project", "catalog", "require_exact"])?;
            add_project_flags(&mut cli, args)?;
            if optional_bool(args, "require_exact", false)? {
                cli.push("--require-exact".into());
            }
        }
        "valve_results" => {
            ensure_allowed(
                args,
                &["project", "catalog", "sta", "v41d_prefix", "require_exact"],
            )?;
            add_project_flags(&mut cli, args)?;
            add_optional_value(&mut cli, "--sta", optional_string(args, "sta")?);
            add_optional_value(
                &mut cli,
                "--v41d-prefix",
                optional_string(args, "v41d_prefix")?,
            );
            if optional_bool(args, "require_exact", false)? {
                cli.push("--require-exact".into());
            }
        }
        "catalog_inspect" => return call_catalog_inspect(args, exe, cli),
        "alt_valve_probe" => return call_alt_valve_probe(args, exe, cli),
        "backcalc_probe" => return call_backcalc_probe(args, exe, cli),
        "einrohr_probe" => return call_einrohr_probe(args, exe, cli),
        "vdi_part06_probe" => return call_vdi_part06_probe(args, exe, cli),
        "qt_setting_probe" => return call_qt_setting_probe(args, exe, cli),
        "flow_controller_probe" => return call_flow_controller_probe(args, exe, cli),
        "flow_controller_evaluate_probe" => {
            return call_flow_controller_evaluate_probe(args, exe, cli);
        }
        "holevent_tag_probe" => return call_holevent_tag_probe(args, exe, cli),
        _ => return Err(format!("unknown tool {name:?}")),
    }

    let project = required_string(args, "project")?;
    if !explicit_json_flag {
        cli.push("--json".into());
    }
    cli.push("--".into());
    cli.push(project.into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_catalog_inspect(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["path", "labels"])?;
    let path = required_string(args, "path")?;
    if optional_bool(args, "labels", false)? {
        cli.push("--labels".into());
    }
    cli.push("--json".into());
    cli.push("--".into());
    cli.push(path.into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_alt_valve_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["sta", "v41d_prefix", "volume_l_h"])?;
    add_optional_value(&mut cli, "--sta", optional_string(args, "sta")?);
    add_optional_value(
        &mut cli,
        "--v41d-prefix",
        optional_string(args, "v41d_prefix")?,
    );
    if let Some(value) = optional_number(args, "volume_l_h")? {
        cli.push(number_option("--volume-l-h", value));
    }
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_backcalc_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(
        args,
        &[
            "old_flow_c",
            "room_c",
            "reference_output_w",
            "exponent",
            "mode",
            "design_mass_kg_h",
        ],
    )?;
    for (flag, key) in [
        ("--old-flow-c", "old_flow_c"),
        ("--room-c", "room_c"),
        ("--reference-output-w", "reference_output_w"),
        ("--exponent", "exponent"),
        ("--design-mass-kg-h", "design_mass_kg_h"),
    ] {
        if let Some(value) = optional_number(args, key)? {
            cli.push(number_option(flag, value));
        }
    }
    if let Some(mode) = optional_string(args, "mode")? {
        cli.push("--mode".into());
        cli.push(mode.into());
    }
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_einrohr_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["formula", "values"])?;
    let formula = optional_string(args, "formula")?.unwrap_or_else(|| "pump-head".to_string());
    if !matches!(
        formula.as_str(),
        "spread" | "pump-head" | "pressure-loss" | "pressure-loss-corrected"
    ) {
        return Err(
            "formula must be spread, pump-head, pressure-loss or pressure-loss-corrected"
                .to_string(),
        );
    }
    let values = args
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| "values must be an array of numbers".to_string())?;
    let mut rendered = Vec::with_capacity(values.len());
    for value in values {
        let number = value
            .as_f64()
            .ok_or_else(|| "values must contain only numbers".to_string())?;
        rendered.push(number.to_string());
    }
    cli.push("--formula".into());
    cli.push(formula.into());
    cli.push("--values".into());
    cli.push(rendered.join(",").into());
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_vdi_part06_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["formula", "values"])?;
    let formula = optional_string(args, "formula")?.unwrap_or_else(|| "heating".to_string());
    let expected = match formula.as_str() {
        "air" => 2,
        "heating" => 4,
        "cooling" => 5,
        _ => return Err("formula must be air, heating or cooling".to_string()),
    };
    let values = args
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| "values must be an array of numbers".to_string())?;
    let mut rendered = Vec::with_capacity(values.len());
    for value in values {
        let number = value
            .as_f64()
            .ok_or_else(|| "values must contain only numbers".to_string())?;
        rendered.push(number.to_string());
    }
    if rendered.len() != expected {
        return Err(format!(
            "{formula} expects exactly {expected} values, got {}",
            rendered.len()
        ));
    }
    cli.push("--formula".into());
    cli.push(formula.into());
    cli.push("--values".into());
    cli.push(rendered.join(",").into());
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_qt_setting_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["tr_c", "bereich_index", "regler_percent", "dn"])?;
    let tr_c = required_number(args, "tr_c")?;
    let bereich = required_number(args, "bereich_index")?;
    if !bereich.is_finite() || bereich.fract() != 0.0 || !matches!(bereich, 0.0 | 1.0) {
        return Err("bereich_index must be integer 0 or 1".to_string());
    }
    let regler = required_number(args, "regler_percent")?;
    let dn = required_number(args, "dn")?;
    cli.push(number_option("--tr-c", tr_c));
    cli.push(format!("--bereich-index={}", bereich as u8).into());
    cli.push(number_option("--regler-percent", regler));
    cli.push(number_option("--dn", dn));
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_flow_controller_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(
        args,
        &[
            "q_m3h", "q_hi", "x_hi", "a_hi", "y_hi", "q_lo", "x_lo", "y_lo", "branch", "kvs", "rho",
        ],
    )?;
    let branch = optional_string(args, "branch")?
        .unwrap_or_else(|| "a".to_string())
        .to_ascii_lowercase();
    if !matches!(branch.as_str(), "a" | "s") {
        return Err("branch must be a or s".to_string());
    }
    let kvs = optional_number(args, "kvs")?;
    let rho = optional_number(args, "rho")?;
    if branch == "s" && (kvs.is_none() || rho.is_none()) {
        return Err("branch s requires kvs and rho".to_string());
    }
    let q_m3h = required_number(args, "q_m3h")?;
    let q_hi = required_number(args, "q_hi")?;
    let x_hi = required_number(args, "x_hi")?;
    let a_hi = required_number(args, "a_hi")?;
    let y_hi = required_number(args, "y_hi")?;
    let q_lo = required_number(args, "q_lo")?;
    let x_lo = required_number(args, "x_lo")?;
    let y_lo = required_number(args, "y_lo")?;
    cli.push(number_option("--q-m3h", q_m3h));
    cli.push(number_option("--q-hi", q_hi));
    cli.push(number_option("--x-hi", x_hi));
    cli.push(number_option("--a-hi", a_hi));
    cli.push(number_option("--y-hi", y_hi));
    cli.push(number_option("--q-lo", q_lo));
    cli.push(number_option("--x-lo", x_lo));
    cli.push(number_option("--y-lo", y_lo));
    cli.push(format!("--branch={branch}").into());
    if let Some(kvs) = kvs {
        cli.push(number_option("--kvs", kvs));
    }
    if let Some(rho) = rho {
        cli.push(number_option("--rho", rho));
    }
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_flow_controller_evaluate_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(
        args,
        &[
            "family", "v31d_key", "tag_hex", "q_m3h", "kvs", "rho", "sta",
        ],
    )?;
    let family = optional_string(args, "family")?;
    let v31d_key = optional_string(args, "v31d_key")?;
    let tag_hex = optional_string(args, "tag_hex")?;
    let selectors = [family.is_some(), v31d_key.is_some(), tag_hex.is_some()]
        .into_iter()
        .filter(|selected| *selected)
        .count();
    if selectors != 1 {
        return Err("exactly one of family, v31d_key or tag_hex is required".into());
    }
    let q_m3h = required_number(args, "q_m3h")?;
    let rho = required_number(args, "rho")?;
    let sta = optional_string(args, "sta")?;
    if let Some(family) = family {
        let kvs = required_number(args, "kvs")?;
        cli.push("--family".into());
        cli.push(family.into());
        cli.push(number_option("--kvs", kvs));
    } else if let Some(v31d_key) = v31d_key {
        if args.get("kvs").is_some_and(|value| !value.is_null()) {
            return Err("kvs is only valid with family; v31d_key reads Kvs from V31D".into());
        }
        cli.push("--v31d-key".into());
        cli.push(v31d_key.into());
    } else {
        if args.get("kvs").is_some_and(|value| !value.is_null()) {
            return Err("kvs is only valid with family; tag_hex resolves Kvs from V31D".into());
        }
        cli.push("--tag-hex".into());
        cli.push(tag_hex.unwrap().into());
    }
    cli.push(number_option("--q-m3h", q_m3h));
    cli.push(number_option("--rho", rho));
    if let Some(sta) = sta {
        cli.push("--sta".into());
        cli.push(sta.into());
    }
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn call_holevent_tag_probe(
    args: &Map<String, Value>,
    exe: &Path,
    mut cli: Vec<OsString>,
) -> std::result::Result<Value, String> {
    ensure_allowed(args, &["tag_hex", "sta"])?;
    let tag_hex = required_string(args, "tag_hex")?;
    let sta = optional_string(args, "sta")?;
    cli.push("--tag-hex".into());
    cli.push(tag_hex.into());
    if let Some(sta) = sta {
        cli.push("--sta".into());
        cli.push(sta.into());
    }
    cli.push("--json".into());
    run_cli(exe, &cli).map(tool_result)
}

fn name_to_cli(tool: &str) -> &'static str {
    match tool {
        "project_summary" => "summary",
        "project_rooms" => "rooms",
        "project_audit" => "audit",
        "heating_outputs" => "heating-outputs",
        "optimized_returns" => "optimized-returns",
        "valve_results" => "valve-results",
        "strand_results" => "strand-results",
        "temperature_results" => "temperature-results",
        "hk_results" => "hk-results",
        "catalog_inspect" => "catalog",
        "alt_valve_probe" => "alt-valve-probe",
        "backcalc_probe" => "backcalc-probe",
        "einrohr_probe" => "einrohr-probe",
        "vdi_part06_probe" => "vdi-part06-probe",
        "qt_setting_probe" => "qt-setting-probe",
        "flow_controller_probe" => "flow-controller-probe",
        "flow_controller_evaluate_probe" => "flow-controller-evaluate-probe",
        "holevent_tag_probe" => "holevent-tag-probe",
        _ => "",
    }
}

fn known_tool(name: &str) -> bool {
    !name_to_cli(name).is_empty()
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn handle_request(request: &Value, exe: &Path) -> Option<Value> {
    let Some(object) = request.as_object() else {
        return Some(error_response(
            Value::Null,
            -32600,
            "invalid request: expected an object",
        ));
    };
    let raw_id = object.get("id");
    if let Some(id) = raw_id
        && !matches!(id, Value::String(_) | Value::Number(_))
    {
        return Some(error_response(
            Value::Null,
            -32600,
            "invalid request: id must be a string or number",
        ));
    }
    let response_id = raw_id.cloned().unwrap_or(Value::Null);
    if object.get("jsonrpc") != Some(&Value::String("2.0".to_string())) {
        return Some(error_response(
            response_id,
            -32600,
            "invalid request: jsonrpc must be \"2.0\"",
        ));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(error_response(
            response_id,
            -32600,
            "invalid request: missing method",
        ));
    };
    // A syntactically valid message without an id is a notification.
    let id = raw_id.cloned()?;
    match method {
        "initialize" => handle_initialize(object, id),
        "ping" => Some(result_response(id, json!({}))),
        "tools/list" => Some(result_response(id, tool_definitions())),
        "tools/call" => handle_tool_call(object, id, exe),
        other => Some(error_response(
            id,
            -32601,
            &format!("method not found: {other}"),
        )),
    }
}

fn handle_initialize(object: &Map<String, Value>, id: Value) -> Option<Value> {
    let Some(params) = object.get("params").and_then(Value::as_object) else {
        return Some(error_response(
            id,
            -32602,
            "initialize requires an object params",
        ));
    };
    let Some(requested) = params.get("protocolVersion").and_then(Value::as_str) else {
        return Some(error_response(
            id,
            -32602,
            "initialize requires params.protocolVersion",
        ));
    };
    let capabilities_valid = params.get("capabilities").is_some_and(Value::is_object);
    let client_info_valid = params.get("clientInfo").is_some_and(|info| {
        info.get("name").is_some_and(Value::is_string)
            && info.get("version").is_some_and(Value::is_string)
    });
    if !capabilities_valid || !client_info_valid {
        return Some(error_response(
            id,
            -32602,
            "initialize requires object capabilities and clientInfo{name,version}",
        ));
    }
    let version = if SUPPORTED_PROTOCOLS.contains(&requested) {
        requested
    } else {
        LATEST_PROTOCOL
    };
    Some(result_response(
        id,
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {
                "name": "danbasic8-mcp-adapter",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": "Read-only DanBasic 8 reconstruction tools. Results and limitations match the danbasic8 CLI; no write/edit/export/gui operation is exposed. Research probes explicitly set stored_oracle=false."
        }),
    ))
}

fn handle_tool_call(object: &Map<String, Value>, id: Value, exe: &Path) -> Option<Value> {
    let Some(params) = object.get("params").and_then(Value::as_object) else {
        return Some(error_response(
            id,
            -32602,
            "tools/call requires an object params",
        ));
    };
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return Some(error_response(
            id,
            -32602,
            "tools/call requires params.name",
        ));
    };
    if !known_tool(name) {
        return Some(error_response(
            id,
            -32602,
            &format!("unknown tool {name:?}"),
        ));
    }
    let empty = Map::new();
    let args = match params.get("arguments") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(args)) => args,
        Some(_) => {
            return Some(error_response(
                id,
                -32602,
                "params.arguments must be an object",
            ));
        }
    };
    match call_tool(name, args, exe) {
        Ok(result) => Some(result_response(id, result)),
        Err(message) => Some(result_response(
            id,
            json!({
                "content": [{"type": "text", "text": format!("tool error: {message}")}],
                "isError": true,
            }),
        )),
    }
}

fn handle_message(message: &Value, exe: &Path) -> Option<Value> {
    match message {
        Value::Array(items) => {
            if items.is_empty() {
                return Some(error_response(
                    Value::Null,
                    -32600,
                    "invalid request: empty batch",
                ));
            }
            let responses: Vec<Value> = items
                .iter()
                .filter_map(|item| handle_request(item, exe))
                .collect();
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        }
        _ => handle_request(message, exe),
    }
}

/// Runs the adapter on stdin/stdout until EOF. Only protocol messages are
/// written to stdout; nothing is written to stderr during normal operation.
pub fn run_stdio() -> Result<()> {
    let exe = std::env::current_exe()?;
    let mut input = io::BufReader::new(io::stdin());
    let stdout = io::stdout();
    let mut output = io::BufWriter::new(stdout.lock());
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        if input
            .by_ref()
            .take(MAX_MESSAGE_BYTES)
            .read_until(b'\n', &mut buffer)?
            == 0
        {
            break;
        }
        if buffer.len() as u64 == MAX_MESSAGE_BYTES && buffer.last() != Some(&b'\n') {
            anyhow::bail!("MCP-Nachricht größer als {MAX_MESSAGE_BYTES} Bytes");
        }
        while matches!(buffer.last(), Some(b'\n' | b'\r')) {
            buffer.pop();
        }
        if buffer.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let response = parse_request_line(&exe, &buffer);
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn parse_request_line(exe: &Path, buffer: &[u8]) -> Option<Value> {
    match std::str::from_utf8(buffer) {
        Err(error) => Some(error_response(
            Value::Null,
            -32700,
            &format!("parse error: invalid UTF-8: {error}"),
        )),
        Ok(line) => match serde_json::from_str::<Value>(line) {
            Ok(request) => handle_message(&request, exe),
            Err(error) => Some(error_response(
                Value::Null,
                -32700,
                &format!("parse error: {error}"),
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)] // nur für den Test darunter
    fn summary(exe: &str) -> std::result::Result<Value, String> {
        let args = json!({"project": "x"});
        call_tool("project_summary", args.as_object().unwrap(), Path::new(exe))
    }

    #[cfg(unix)] // braucht /bin/true
    #[test]
    fn silent_or_missing_program_is_explained() {
        let silent = summary("/bin/true").unwrap();
        let text = silent["content"][0]["text"].as_str().unwrap();
        assert_eq!(text, "danbasic8 exited with status Some(0) and no output");
        assert_eq!(silent["isError"], false);
        assert_eq!(summary("/bin/false").unwrap()["isError"], true);
        let error = summary("/gibt/es/nicht").unwrap_err();
        assert!(error.starts_with("could not start danbasic8 CLI"));
    }

    #[test]
    fn unknown_names_never_reach_a_command() {
        let error = call_tool("set_room", &Map::new(), Path::new("/bin/true")).unwrap_err();
        assert_eq!(error, "unknown tool \"set_room\"");
    }
}
