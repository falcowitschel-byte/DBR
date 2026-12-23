#![recursion_limit = "256"]

mod mcp;

use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use danbasic8::calc::{apply_recalculated, standard_model_is_exact, standard_model_mismatches};
use danbasic8::catalog::{inspect_catalog, inspect_catalog_with_labels, load_vdi_radiator_rows};
use danbasic8::einrohr::{
    einrohr_pump_head_m_460cc0, pressure_loss_460720, pressure_loss_from_volume_m3h_mbar,
    spread_factor_489380,
};
use danbasic8::fachpruefung::{ValveFamilies, brauchbar, project_findings, zeile};
use danbasic8::floor::pressure_loss_mismatches as floor_pressure_loss_mismatches;
use danbasic8::flow_controller::{
    FlowControllerBranchResult, FlowControllerEvaluation, FlowSettingBranchAInput,
    FlowSettingBranchSInput, evaluate_flow_controller_45e220, evaluate_flow_controller_by_v31d_key,
    flow_setting_branch_a_45e220, flow_setting_branch_s_45e220, holevent_tag_keys,
    load_v31d_kvs_for_key, load_v44d_family_rows,
};
use danbasic8::hk_collection::{
    H1024HkCatalogEntry, H1024HkCollectionInput, H1024HkNachrechnenInput, h1024_get_hk_collection,
    h1024_hk_nachrechnen,
};
use danbasic8::kataloge::default_folder;
use danbasic8::model::{Project, Room};
use danbasic8::qt_setting::qt_setting_460890;
use danbasic8::radiator::{
    H1024BackcalcInput, VdiRadiatorHeatingInput, base_mass_flow_mismatches, density_mismatches,
    h1024_backcalc_design_90_70, h1024_backcalc_run, h1024_backcalc_scan,
    optimized_mass_flow_mismatches, oversizing_mismatches, radiator_output_sum_w,
    recompute_optimized_return, stale_optimization_fields, unchecked_radiators,
    vdi_radiator_heating_output_w, volume_flow_mismatches,
};
use danbasic8::report::{
    home_summary, rooms_csv, rooms_tsv, summary_json, write_csv, write_html_report,
};
use danbasic8::storage::validate_for_save;
use danbasic8::strand::{load_pressure_weighting_factor, load_strand_records};
use danbasic8::temperature::{evaluate_temperature_project, load_temperature_settings};
use danbasic8::v31x::{V31xTagSelection, load_v31d_rows_for_head, select_v31d_row_for_tag};
use danbasic8::valve::{
    AltValveError, REPRESENTATIVE_V41D_PREFIX, load_v41d_family, recompute_forward_valve,
    select_valve_alt,
};
use danbasic8::vdi_part06::{vdi3805_part06_air, vdi3805_part06_cooling, vdi3805_part06_heating};
use danbasic8::{load_project, save_project_copy};

#[derive(Parser, Debug)]
#[command(
    name = "dbr",
    version,
    about = "DBR (DanBasic Rust): Projektdateien aus DanBasic 8 lesen, prüfen und im Fenster öffnen. Unabhängiger Nachbau, kein Produkt von Danfoss."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Runs the optional read-only MCP adapter (newline-delimited JSON-RPC over stdio).
    Mcp,
    /// Opens the reconstructed desktop workspace.
    Gui {
        /// Path to an original DanBasic 8 ddb8.db3 project database.
        project: Option<PathBuf>,
    },
    /// Prints a compact project overview.
    Summary(SummaryArgs),
    /// Prints the decoded room list.
    Rooms(RoomsArgs),
    /// Checks the recovered standard heating-load model against stored values.
    Verify(VerifyArgs),
    /// Exports the project as an offline HTML and/or CSV report.
    Export(ExportArgs),
    /// Recalculates an edited room and writes a new database copy (source is never modified).
    SetRoom(SetRoomArgs),
    /// Recalculates every room at a new outdoor temperature and writes a new copy.
    SetOutdoor(SetOutdoorArgs),
    /// Edits project metadata text fields and writes a new validated database copy.
    SetMeta(SetMetaArgs),
    /// Audits all recovered calculation invariants for a project.
    Audit(AuditArgs),
    /// Beurteilt, ob die Ergebnisse fachlich brauchbar sind: erreichbare Last,
    /// Ventilgröße, Katalogzuordnung, Handvorgaben und Flächenkreise.
    Pruefen(PruefenArgs),
    /// Prints a read-only structural inventory of an installed VDI radiator catalog.
    Catalog(CatalogArgs),
    /// Recomputes radiator heating outputs from the VDI 710.02 catalog fields.
    HeatingOutputs(HeatingOutputsArgs),
    /// Recomputes optimized return temperatures and mass flows using a940.
    OptimizedReturns(OptimizedReturnsArgs),
    /// Recomputes valve kv, control deviation and preset using V41D rows.
    ValveResults(ValveResultsArgs),
    /// Research probe for the derived type-L alternative valve branch.
    ///
    /// No stored project enables HKD[0x163]!=0; this command exposes only
    /// statically derived vectors from a real V41D family and never claims
    /// a stored runtime oracle or modifies project data.
    AltValveProbe(AltValveProbeArgs),
    /// Research probe for the derived H1024 hkLeistungRueckrechnen scan.
    ///
    /// No DB8 caller or stored oracle exists; this exposes pure derived
    /// scan/design arithmetic only.
    BackcalcProbe(BackcalcProbeArgs),
    /// Research probe for pure Einrohr/QT formula helpers (no EID project data).
    EinrohrProbe(EinrohrProbeArgs),
    /// Research probe for the VDI 3805 Part 6 (2022-01) reference example bodies.
    ///
    /// These are standard example equations, not recovered proprietary
    /// DanBasic script bodies; no project/tagHK wiring is implied.
    /// `viskw` uses the printed table scale (numeric 0.538/1.090, i.e. the
    /// body's 10^-6 m²/s factor is applied internally). As in the printed
    /// heating body, declared Phi/RhoL/RhoW are unconsumed and not arguments.
    VdiPart06Probe(VdiPart06ProbeArgs),
    /// Research probe for pure FUN_00460890 QT sensor-setting interpolation (EID+0xd8).
    ///
    /// Derived from raw DB8.EXE tables; no EID project rows or runtime oracle exist.
    QtSettingProbe(QtSettingProbeArgs),
    /// Research probe for the pure Branch-A/S flow-controller cores (FUN_0045e220/0045fa30).
    ///
    /// Derived vectors only; no EID project rows or runtime oracle exist.
    FlowControllerProbe(FlowControllerProbeArgs),
    /// Read one V44D family read-only and run the composed pure q evaluation.
    ///
    /// Includes V44D search, Branch A/S dispatch and fallback/above-first
    /// outcomes. No EID project data or runtime oracle; library/research only.
    FlowControllerEvaluateProbe(FlowControllerEvaluateProbeArgs),
    /// Parse a tagKATREIB6 header and print holeVent key candidates.
    ///
    /// Pure task-38 key construction. With --sta the task-40 V31X list is
    /// rebuilt read-only from the V31D head rows and the strict holeVent first
    /// V31D row is selected; without --sta no selection is attempted.
    #[command(name = "holevent-tag-probe")]
    HoleVentTagProbe(HoleVentTagProbeArgs),
    /// Recomputes the H1024 tagHK collection (n=1 DB8vdi path) and pure
    /// hkNachrechnen values, comparing them with stored base/optimized fields.
    HkResults(HkResultsArgs),
    /// Verifies recovered SAD/STD strand pressure identities from a project DB.
    StrandResults(StrandResultsArgs),
    /// Recomputes room-level temperature optimization and compares stored pairs.
    TemperatureResults(TemperatureResultsArgs),
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum RoomOutput {
    Tsv,
    Csv,
    Json,
}

/// Eine Datei allein, etwa auf das Programmsymbol gezogen, öffnet das Fenster.
fn arguments(mut given: Vec<OsString>) -> Vec<OsString> {
    if given.len() == 2 && Path::new(&given[1]).is_file() {
        given.insert(1, "gui".into());
    }
    given
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Fehler: {error:#}");
        std::process::exit(1);
    }
}

fn vdi_result_is_finite(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(number) => number.as_f64().is_some_and(f64::is_finite),
        serde_json::Value::Array(items) => items.iter().all(vdi_result_is_finite),
        serde_json::Value::Object(fields) => fields.values().all(vdi_result_is_finite),
        _ => false,
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse_from(arguments(std::env::args_os().collect()));
    match cli.command.unwrap_or(Command::Gui { project: None }) {
        Command::Mcp => mcp::run_stdio(),
        Command::Gui { project } => run_gui(project),
        Command::Summary(args) => run_summary(args),
        Command::Rooms(args) => run_rooms(args),
        Command::Verify(args) => run_verify(args),
        Command::Export(args) => run_export(args),
        Command::SetRoom(args) => run_set_room(args),
        Command::SetOutdoor(args) => run_set_outdoor(args),
        Command::SetMeta(args) => run_set_meta(args),
        Command::Audit(args) => run_audit(args),
        Command::Pruefen(args) => run_pruefen(args),
        Command::Catalog(args) => run_catalog(args),
        Command::HeatingOutputs(args) => run_heating_outputs(args),
        Command::OptimizedReturns(args) => run_optimized_returns(args),
        Command::ValveResults(args) => run_valve_results(args),
        Command::AltValveProbe(args) => run_alt_valve_probe(args),
        Command::FlowControllerEvaluateProbe(args) => run_flow_controller_evaluate_probe(args),
        Command::HoleVentTagProbe(args) => run_hole_vent_tag_probe(args),
        Command::HkResults(args) => run_hk_results(args),
        Command::BackcalcProbe(args) => run_backcalc_probe(args),
        Command::EinrohrProbe(args) => run_einrohr_probe(args),
        Command::VdiPart06Probe(args) => run_vdi_part06_probe(args),
        Command::QtSettingProbe(args) => run_qt_setting_probe(args),
        Command::FlowControllerProbe(args) => run_flow_controller_probe(args),
        Command::StrandResults(args) => run_strand_results(args),
        Command::TemperatureResults(args) => run_temperature_results(args),
    }
}

#[derive(clap::Args, Debug)]
struct SummaryArgs {
    project: PathBuf,
    #[arg(long)]
    json: bool,
}

fn run_summary(args: SummaryArgs) -> Result<()> {
    let SummaryArgs { project, json } = args;

    let project = load_project(&project)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&summary_json(&project))?);
    } else {
        print!("{}", home_summary(&project));
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct RoomsArgs {
    project: PathBuf,
    #[arg(long, value_enum, default_value_t = RoomOutput::Tsv)]
    format: RoomOutput,
}

fn run_rooms(args: RoomsArgs) -> Result<()> {
    let RoomsArgs { project, format } = args;

    let project = load_project(&project)?;
    match format {
        RoomOutput::Tsv => print!("{}", rooms_tsv(&project)),
        RoomOutput::Csv => print!("{}", rooms_csv(&project)),
        RoomOutput::Json => {
            println!("{}", serde_json::to_string_pretty(&project.rooms)?);
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct VerifyArgs {
    project: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if the standard model does not reproduce every stored room.
    #[arg(long)]
    require_exact: bool,
}

fn run_verify(args: VerifyArgs) -> Result<()> {
    let VerifyArgs {
        project,
        json,
        require_exact,
    } = args;

    let project = load_project(&project)?;
    let mismatches = standard_model_mismatches(&project);
    let exact = standard_model_is_exact(&project);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.verify.v1",
                "project": project.name,
                "standard_model_exact": exact,
                "rooms": project.rooms.len(),
                "mismatched_room_keys": mismatches,
                "checked_against": "stored FB7 transmission, ventilation and heating-load values",
                "tolerance_w": danbasic8::calc::COMPARE_TOLERANCE_W,
            }))?
        );
    } else {
        println!("Projekt: {}", project.name);
        println!("Räume: {}", project.rooms.len());
        println!(
            "Standardverfahren exakt: {}",
            if exact { "ja" } else { "nein" }
        );
        if mismatches.is_empty() {
            println!(
                "Alle gespeicherten Raumheizlasten stimmen mit der Rust-Nachrechnung überein."
            );
        } else {
            println!(
                "Abweichende Datensätze (z. B. Dämmvariante): {}",
                mismatches.join(", ")
            );
        }
    }
    if require_exact && !exact {
        bail!("standard model mismatch in {} room(s)", mismatches.len());
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct ExportArgs {
    project: PathBuf,
    #[arg(long)]
    html: Option<PathBuf>,
    #[arg(long)]
    csv: Option<PathBuf>,
}

fn run_export(args: ExportArgs) -> Result<()> {
    let ExportArgs { project, html, csv } = args;

    if html.is_none() && csv.is_none() {
        bail!("bitte mindestens --html <datei> oder --csv <datei> angeben");
    }
    if html.is_some() && html == csv {
        bail!("--html und --csv brauchen verschiedene Dateien");
    }
    let project = load_project(&project)?;
    if let Some(path) = html {
        write_html_report(&project, &path)?;
        println!("HTML-Bericht: {}", path.display());
    }
    if let Some(path) = csv {
        write_csv(&project, &path)?;
        println!("CSV-Bericht: {}", path.display());
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct SetRoomArgs {
    project: PathBuf,
    /// New ddb8.db3 path. Must not exist.
    #[arg(long)]
    out: PathBuf,
    /// Room number (for example 101), full FB7 key, or room code.
    #[arg(long)]
    room: String,
    /// New indoor temperature in °C.
    #[arg(long)]
    indoor_temperature: Option<f64>,
    /// New air-change rate in 1/h.
    #[arg(long)]
    air_change: Option<f64>,
    /// Replace U-value at component index 0..=9: INDEX=VALUE. May be repeated.
    #[arg(long = "u", value_name = "INDEX=VALUE")]
    u_values: Vec<String>,
    /// Replace component area at index 0..=9: INDEX=VALUE. May be repeated.
    #[arg(long = "area", value_name = "INDEX=VALUE")]
    areas: Vec<String>,
    /// Replace insulation class for component slot 3..=9: SLOT=VALUE (0..=8). May be repeated.
    #[arg(long = "insulation", value_name = "SLOT=VALUE")]
    insulation: Vec<String>,
    /// Compute and print the change without writing a database.
    #[arg(long)]
    dry_run: bool,
}

fn run_set_room(args: SetRoomArgs) -> Result<()> {
    let SetRoomArgs {
        project,
        out,
        room,
        indoor_temperature,
        air_change,
        u_values,
        areas,
        insulation,
        dry_run,
    } = args;

    let mut loaded = load_project(&project)?;
    let matching: Vec<usize> = loaded
        .rooms
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            candidate.room_no == room || candidate.key == room || candidate.code == room
        })
        .map(|(index, _)| index)
        .collect();
    let index = match matching.as_slice() {
        [] => bail!("Raum {room:?} wurde nicht gefunden"),
        [index] => *index,
        _ => bail!(
            "Raumbezeichnung {room:?} ist mehrdeutig: {}",
            matching.len()
        ),
    };
    let before = standard_model_mismatches(&loaded);
    let old_load = loaded.rooms[index].heating_load_w;
    let mut changed = false;
    if let Some(value) = indoor_temperature {
        loaded.rooms[index].indoor_temperature_c = value;
        changed = true;
    }
    if let Some(value) = air_change {
        loaded.rooms[index].air_change_rate_per_h = value;
        changed = true;
    }
    for item in &u_values {
        let (slot, value) = parse_indexed(item, "--u", 0, 9)?;
        warn_missing_component(&loaded.rooms[index], slot, item);
        loaded.rooms[index].u_values[slot] = value;
        changed = true;
    }
    for item in &areas {
        let (slot, value) = parse_indexed(item, "--area", 0, 9)?;
        warn_missing_component(&loaded.rooms[index], slot, item);
        loaded.rooms[index].component_areas_m2[slot] = value;
        changed = true;
    }
    for item in &insulation {
        let (slot, value) = parse_indexed(item, "--insulation", 3, 9)?;
        warn_missing_component(&loaded.rooms[index], slot, item);
        if value.fract() != 0.0 || !(0.0..=8.0).contains(&value) {
            bail!("--insulation: Wert muss ganzzahlig 0..=8 sein: {item:?}");
        }
        loaded.rooms[index].insulation_classes[slot - 3] = value as u8;
        changed = true;
    }
    if !changed {
        bail!("keine Bearbeitung angegeben (z. B. --indoor-temperature 21.0)");
    }
    let recalculated =
        apply_recalculated(&mut loaded.rooms[index], loaded.meta.outdoor_temperature_c);
    validate_for_save(&loaded)?;
    let headline = if dry_run {
        "Vorschau (nicht gespeichert)".to_string()
    } else {
        save_project_copy(&loaded, &out)?;
        format!("Bearbeitete Kopie gespeichert: {}", out.display())
    };
    println!(
        "{}\nRaum: {} {}\nHeizlast: {:.3} W -> {:.3} W\nQuelle unverändert: {}",
        headline,
        loaded.rooms[index].room_no,
        loaded.rooms[index].name,
        old_load,
        recalculated.heating_load_w,
        project.display()
    );
    print_stale_notes(&loaded, &before, Some(index));
    Ok(())
}

#[derive(clap::Args, Debug)]
struct SetOutdoorArgs {
    project: PathBuf,
    /// New ddb8.db3 path. Must not exist.
    #[arg(long)]
    out: PathBuf,
    /// New outdoor design temperature in °C (normal range -30..=20).
    #[arg(long, allow_hyphen_values = true)]
    outdoor_temperature: f64,
    /// Compute and print the change without writing a database.
    #[arg(long)]
    dry_run: bool,
}

fn run_set_outdoor(args: SetOutdoorArgs) -> Result<()> {
    let SetOutdoorArgs {
        project,
        out,
        outdoor_temperature,
        dry_run,
    } = args;

    if !outdoor_temperature.is_finite() || !(-50.0..=50.0).contains(&outdoor_temperature) {
        bail!("--outdoor-temperature muss eine endliche Temperatur zwischen -50 und 50 °C sein");
    }
    let mut loaded = load_project(&project)?;
    let old_outdoor = loaded.meta.outdoor_temperature_c;
    let before = standard_model_mismatches(&loaded);
    let old_total = loaded.total_heating_load_w();
    loaded.meta.outdoor_temperature_c = outdoor_temperature;
    for room in &mut loaded.rooms {
        apply_recalculated(room, outdoor_temperature);
    }
    validate_for_save(&loaded)?;
    let new_total = loaded.total_heating_load_w();
    let headline = if dry_run {
        "Vorschau (nicht gespeichert)".to_string()
    } else {
        save_project_copy(&loaded, &out)?;
        format!("Bearbeitete Kopie gespeichert: {}", out.display())
    };
    println!(
        "{}\nNorm-Außentemperatur: {:.1} °C -> {:.1} °C\nGebäude-Heizlast: {:.1} W -> {:.1} W\nQuelle unverändert: {}",
        headline,
        old_outdoor,
        outdoor_temperature,
        old_total,
        new_total,
        project.display()
    );
    print_stale_notes(&loaded, &before, None);
    Ok(())
}

#[derive(clap::Args, Debug)]
struct SetMetaArgs {
    project: PathBuf,
    /// New ddb8.db3 path. Must not exist.
    #[arg(long)]
    out: PathBuf,
    /// New building name (Windows-1252, at most 59 bytes).
    #[arg(long)]
    building_name: Option<String>,
    /// New project date text (Windows-1252, at most 13 bytes).
    #[arg(long)]
    date: Option<String>,
    /// New postal code (Windows-1252, at most 7 bytes).
    #[arg(long)]
    postal_code: Option<String>,
    /// New location (Windows-1252, at most 39 bytes).
    #[arg(long)]
    location: Option<String>,
    /// Compute and print the metadata change without writing a database.
    #[arg(long)]
    dry_run: bool,
}

fn run_set_meta(args: SetMetaArgs) -> Result<()> {
    let SetMetaArgs {
        project,
        out,
        building_name,
        date,
        postal_code,
        location,
        dry_run,
    } = args;

    let mut loaded = load_project(&project)?;
    let mut changed = false;
    if let Some(value) = building_name {
        loaded.meta.building_name = value;
        changed = true;
    }
    if let Some(value) = date {
        loaded.meta.date = value;
        changed = true;
    }
    if let Some(value) = postal_code {
        loaded.meta.postal_code = value;
        changed = true;
    }
    if let Some(value) = location {
        loaded.meta.location = value;
        changed = true;
    }
    if !changed {
        bail!(
            "keine Metadaten angegeben (z. B. --building-name, --date, --postal-code, --location)"
        );
    }
    validate_for_save(&loaded)?;
    let headline = if dry_run {
        "Vorschau (nicht gespeichert)".to_string()
    } else {
        save_project_copy(&loaded, &out)?;
        format!("Bearbeitete Kopie gespeichert: {}", out.display())
    };
    println!(
        "{}\nGebäude: {}\nDatum: {}\nPLZ/Ort: {} {}\nQuelle unverändert: {}",
        headline,
        loaded.meta.building_name,
        loaded.meta.date,
        loaded.meta.postal_code,
        loaded.meta.location,
        project.display()
    );
    Ok(())
}

#[derive(clap::Args, Debug)]
struct AuditArgs {
    project: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if any recovered invariant differs.
    #[arg(long)]
    require_exact: bool,
}

fn run_audit(args: AuditArgs) -> Result<()> {
    let AuditArgs {
        project,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let room_mismatches = standard_model_mismatches(&loaded);
    let oversizing = oversizing_mismatches(&loaded);
    let volume_flow = volume_flow_mismatches(&loaded);
    let base_mass_flow = base_mass_flow_mismatches(&loaded);
    let optimized_mass_flow = optimized_mass_flow_mismatches(&loaded);
    let floor_pressure_loss = floor_pressure_loss_mismatches(&loaded);
    let density = density_mismatches(&loaded);
    let unchecked = unchecked_radiators(&loaded);
    let density_exact = density.is_empty();
    let room_exact = room_mismatches.is_empty();
    let oversizing_exact = oversizing.is_empty();
    let volume_flow_exact = volume_flow.is_empty();
    let base_mass_flow_exact = base_mass_flow.is_empty();
    let optimized_mass_flow_exact = optimized_mass_flow.is_empty();
    let floor_pressure_loss_exact = floor_pressure_loss.is_empty();
    let exact = room_exact
        && oversizing_exact
        && volume_flow_exact
        && base_mass_flow_exact
        && optimized_mass_flow_exact
        && floor_pressure_loss_exact
        && density_exact;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.audit.v1",
                "project": loaded.name,
                "rooms": loaded.rooms.len(),
                "radiators": loaded.radiators.len(),
                "room_load": { "exact": room_exact, "mismatches": room_mismatches },
                "oversizing_factor": { "exact": oversizing_exact, "mismatches": oversizing },
                "volume_flow": { "exact": volume_flow_exact, "mismatches": volume_flow },
                "base_mass_flow": { "exact": base_mass_flow_exact, "mismatches": base_mass_flow },
                "optimized_mass_flow": { "exact": optimized_mass_flow_exact, "mismatches": optimized_mass_flow },
                "floor_pressure_loss": { "exact": floor_pressure_loss_exact, "records": loaded.floor_circuits.len(), "mismatches": floor_pressure_loss },
                "density": { "exact": density_exact, "mismatches": density },
                "unchecked_radiators": unchecked,
                "scope": "interne Stimmigkeit der gespeicherten Werte; Katalogleistung, erreichbare Last und Ventilgröße prüft der Befehl pruefen",
                "all_exact": exact,
            }))?
        );
    } else {
        let mark = audit_mark;
        let hkd = |okay: bool| {
            if loaded.radiators.is_empty() {
                "nicht geprüft"
            } else {
                mark(okay)
            }
        };
        println!("Projekt: {}", loaded.name);
        println!(
            "Heizlast-Nachrechnung ({} Räume): {}",
            loaded.rooms.len(),
            mark(room_exact)
        );
        println!(
            "Überdimensionierungsfaktor ({} HKD-Records): {}",
            loaded.radiators.len(),
            hkd(oversizing_exact)
        );
        println!(
            "Volumenstrom ({} HKD-Records, Basis und optimiert): {}",
            loaded.radiators.len(),
            hkd(volume_flow_exact)
        );
        println!(
            "Basis-Massenstrom ({} HKD-Records): {}",
            loaded.radiators.len(),
            hkd(base_mass_flow_exact)
        );
        println!(
            "Optimierter Massenstrom ({} positive von {} HKD-Records): {}",
            loaded
                .radiators
                .iter()
                .filter(|radiator| radiator.mass_flow_optimized_kg_h > 0.0)
                .count(),
            loaded.radiators.len(),
            hkd(optimized_mass_flow_exact)
        );
        println!(
            "Dichte bei Vorlauftemperatur ({} HKD-Records): {}",
            loaded.radiators.len(),
            hkd(density_exact)
        );
        if !loaded.floor_circuits.is_empty() {
            println!(
                "Fußbodenheizung Druckverlust ({} FHK-Records): {}",
                loaded.floor_circuits.len(),
                mark(floor_pressure_loss_exact)
            );
        }
        println!(
            "Alle Prüfungen exakt: {}",
            if exact { "ja" } else { "nein" }
        );
        println!(
            "Geprüft ist die Stimmigkeit der gespeicherten Werte. Erreichbare Last und Ventilgröße: Befehl pruefen."
        );
        for item in &unchecked {
            println!("Nicht vollständig prüfbar: {item}");
        }
        print_audit_details(
            room_mismatches,
            oversizing,
            volume_flow,
            base_mass_flow,
            optimized_mass_flow,
            floor_pressure_loss,
            density,
        );
    }
    if require_exact && !exact {
        bail!("mindestens eine wiederhergestellte Invariante weicht ab");
    }
    Ok(())
}

fn audit_mark(okay: bool) -> &'static str {
    if okay { "exakt" } else { "abweichend" }
}

fn print_audit_details(
    room_mismatches: Vec<String>,
    oversizing: Vec<String>,
    volume_flow: Vec<String>,
    base_mass_flow: Vec<String>,
    optimized_mass_flow: Vec<String>,
    floor_pressure_loss: Vec<String>,
    density: Vec<String>,
) {
    for (label, mismatches) in [
        ("Heizlast", &room_mismatches),
        ("Überdimensionierung", &oversizing),
        ("Volumenstrom", &volume_flow),
        ("Basis-Massenstrom", &base_mass_flow),
        ("Optimierter Massenstrom", &optimized_mass_flow),
        ("Fußbodenheizung Druckverlust", &floor_pressure_loss),
        ("Dichte", &density),
    ] {
        if !mismatches.is_empty() {
            println!("{label}: {}", mismatches.join("; "));
        }
    }
}

#[derive(clap::Args, Debug)]
struct PruefenArgs {
    /// Path to a DanBasic 8 ddb8.db3 file (opened read-only).
    project: PathBuf,
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    #[arg(long, default_value_os_t = default_folder().sta())]
    sta: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 on blocked or unchecked results.
    #[arg(long)]
    require_valid: bool,
}

fn run_pruefen(args: PruefenArgs) -> Result<()> {
    let PruefenArgs {
        project,
        catalog,
        sta,
        json,
        require_valid,
    } = args;

    let loaded = load_project(&project)?;
    let rows = load_vdi_radiator_rows(&catalog)?;
    let findings = project_findings(&loaded, &rows, Some(&sta));
    let valid = brauchbar(&findings);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.pruefen.v1",
                "project": loaded.name,
                "rooms": loaded.rooms.len(),
                "radiators": loaded.radiators.len(),
                "floor_circuits": loaded.floor_circuits.len(),
                "valid": valid,
                "findings": findings,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!(
            "Beurteilt: {} Räume, {} Heizkörper, {} Fußbodenkreise",
            loaded.rooms.len(),
            loaded.radiators.len(),
            loaded.floor_circuits.len()
        );
        for finding in &findings {
            println!("{}", zeile(finding));
        }
        println!(
            "Für eine Auslegung brauchbar: {}",
            if valid {
                "ja, Hinweise beachten"
            } else {
                "nein"
            }
        );
    }
    if require_valid && !valid {
        bail!("Ergebnisse sind gesperrt oder nicht vollständig geprüft");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct CatalogArgs {
    path: PathBuf,
    #[arg(long)]
    json: bool,
    /// Also decode the readable category/construction labels from tables 1000 and 1100.
    #[arg(long)]
    labels: bool,
}

fn run_catalog(args: CatalogArgs) -> Result<()> {
    let CatalogArgs { path, json, labels } = args;

    let inventory = if labels {
        inspect_catalog_with_labels(&path)?
    } else {
        inspect_catalog(&path)?
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&inventory)?);
    } else {
        println!("Katalog: {}", inventory.path);
        println!("Tabellen: {}", inventory.total_tables);
        println!("Zeilen gesamt: {}", inventory.total_rows);
        println!("Name   Zeilen   Blob-Bytes min..max");
        for table in &inventory.tables {
            println!(
                "{:<6} {:>7} {:>5}..{:<5}",
                table.name, table.rows, table.min_blob_bytes, table.max_blob_bytes
            );
        }
        if labels {
            println!();
            println!("Beschriftungen: {}", inventory.labels.len());
            for label in &inventory.labels {
                println!("{}: {}", label.key, label.strings.join(" | "));
            }
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct HeatingOutputsArgs {
    project: PathBuf,
    /// Installed DB8vdi catalog database (opened read-only).
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    #[arg(long)]
    json: bool,
    /// Optional a520 deduction percent applied after exponent scaling.
    #[arg(long, default_value_t = 0.0)]
    deduction_percent: f64,
    /// Exit with status 1 if a recomputed output differs from stored output_w.
    #[arg(long)]
    require_exact: bool,
}

fn run_heating_outputs(args: HeatingOutputsArgs) -> Result<()> {
    let HeatingOutputsArgs {
        project,
        catalog,
        json,
        deduction_percent,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let catalog_rows = load_vdi_radiator_rows(&catalog)?;
    let mut diagnostics = Vec::with_capacity(loaded.radiators.len());
    let mut mismatches = Vec::new();
    for radiator in &loaded.radiators {
        let (room_index, room) = loaded.room_of(radiator)?;
        let matching_body_rows = catalog_rows
            .iter()
            .filter(|row| row.matches_radiator(radiator))
            .count();
        let row = catalog_rows
                    .iter()
                    .find(|row| {
                        row.matches_radiator(radiator)
                    })
                    .with_context(|| {
                        format!(
                            "{}: keine eindeutige Katalogzeile für Gruppe {} / Typ {} / Höhe {} mm / Dicke {} mm",
                            radiator.key,
                            radiator.construction_group_code,
                            radiator.construction_type_code,
                            radiator.height_mm,
                            radiator.thickness_mm
                        )
                    })?;
        if matching_body_rows != 1 {
            bail!(
                "{}: Katalogschlüssel Gruppe/Typ/Höhe/Dicke/Baulänge ist nicht eindeutig ({} Treffer)",
                radiator.key,
                matching_body_rows
            );
        }
        let computed = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
            mode: row.mode,
            norm_heat_output_w: row.norm_heat_output_w,
            heating_exponent: row.heating_exponent,
            length_mm: radiator.length_mm,
            section_length_mm: row.section_length_mm,
            differential_length_mm: row.differential_length_mm,
            blind_length_mm: row.blind_length_mm,
            blind_output_reduction_percent: row.blind_output_reduction_percent,
            flow_temperature_c: room.supply_temperature_c,
            return_temperature_c: room.return_temperature_c,
            room_temperature_c: room.indoor_temperature_c,
            deduction_percent,
        })
        .with_context(|| format!("{}: keine berechnete Heizleistung", radiator.key))?;
        let exact = computed == radiator.output_w;
        if !exact {
            mismatches.push(format!(
                "{} gespeichert {:.3} W, berechnet {:.3} W",
                radiator.key, radiator.output_w, computed
            ));
        }
        diagnostics.push(serde_json::json!({
            "radiator_key": radiator.key,
            "sequence": radiator.sequence,
            "room_index": room_index,
            "thickness_mm": radiator.thickness_mm,
            "height_mm": radiator.height_mm,
            "length_mm": radiator.length_mm,
            "catalog_body_key": row.body_key,
            "catalog_performance_key": row.performance_key,
            "matching_body_rows": matching_body_rows,
            "construction_group_code": radiator.construction_group_code,
            "construction_type_code": radiator.construction_type_code,
            "performance_mode": row.mode.to_string(),
            "norm_heat_output_w_catalog": row.norm_heat_output_w,
            "heating_exponent": row.heating_exponent,
            "section_length_mm": row.section_length_mm,
            "differential_length_mm": row.differential_length_mm,
            "blind_length_mm": row.blind_length_mm,
            "blind_output_reduction_percent": row.blind_output_reduction_percent,
            "flow_temperature_c": room.supply_temperature_c,
            "return_temperature_c": room.return_temperature_c,
            "room_temperature_c": room.indoor_temperature_c,
            "computed_output_w": computed,
            "stored_output_w": radiator.output_w,
            "exact": exact,
        }));
    }
    let all_exact = mismatches.is_empty();
    print_heating_outputs(
        catalog,
        json,
        deduction_percent,
        loaded,
        &diagnostics,
        mismatches,
        all_exact,
    )?;
    require_records(require_exact, diagnostics.len())?;
    if require_exact && !all_exact {
        bail!("mindestens eine kataloggestützte Heizleistung weicht ab");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct OptimizedReturnsArgs {
    project: PathBuf,
    /// Installed DB8vdi catalog database (opened read-only).
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if a positive stored optimization differs.
    #[arg(long)]
    require_exact: bool,
}

fn run_optimized_returns(args: OptimizedReturnsArgs) -> Result<()> {
    let OptimizedReturnsArgs {
        project,
        catalog,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let catalog_rows = load_vdi_radiator_rows(&catalog)?;
    let mut diagnostics = Vec::new();
    let mut skipped_zero = Vec::new();
    let mut skipped_diagnostics = Vec::new();
    let mut mismatches = Vec::new();
    for radiator in &loaded.radiators {
        let (room_index, room) = loaded.room_of(radiator)?;
        if let ControlFlow::Break(_) = compute_optimized_return(
            &mut skipped_zero,
            &mut skipped_diagnostics,
            &mut mismatches,
            radiator,
            room,
        ) {
            continue;
        }
        let row = catalog_rows
            .iter()
            .find(|row| row.matches_radiator(radiator))
            .with_context(|| {
                format!(
                    "{}: keine Katalogzeile für Gruppe {} / Typ {} / Höhe {} / Dicke {}",
                    radiator.key,
                    radiator.construction_group_code,
                    radiator.construction_type_code,
                    radiator.height_mm,
                    radiator.thickness_mm
                )
            })?;
        let matching_rows = catalog_rows
            .iter()
            .filter(|candidate| candidate.matches_radiator(radiator))
            .count();
        if matching_rows != 1 {
            bail!(
                "{}: Katalogschlüssel liefert {} statt einer Zeile",
                radiator.key,
                matching_rows
            );
        }
        let recomputed = recompute_optimized_return(
            row,
            radiator,
            room,
            radiator_output_sum_w(&loaded, room_index),
        )
        .with_context(|| format!("{}: optimierter Rücklauf nicht berechenbar", radiator.key))?;
        let reference_output_w = recomputed.reference_output_w;
        let base_output_w = recomputed.base_output_w;
        let target_output_w = recomputed.target_output_w;
        let computed_return = recomputed.computed_return_temperature_c;
        let computed_mass = recomputed.computed_mass_flow_kg_h;
        let base_output_exact = recomputed.base_output_exact;
        let return_exact = recomputed.return_temperature_exact;
        let mass_exact = recomputed.mass_flow_exact;
        if !base_output_exact || !return_exact || !mass_exact {
            mismatches.push(format!(
                        "{} Basis gespeichert {} W, berechnet {} W; Rücklauf gespeichert {:.3} °C, berechnet {:.3} °C; Masse gespeichert {:.3} kg/h, berechnet {:.3} kg/h",
                        radiator.key,
                        radiator.output_w,
                        base_output_w,
                        radiator.return_temperature_optimized_c,
                        computed_return,
                        radiator.mass_flow_optimized_kg_h,
                        computed_mass
                    ));
        }
        diagnostics.push(serde_json::json!({
            "radiator_key": radiator.key,
            "sequence": radiator.sequence,
            "room_index": room_index,
            "allocated_target_output_w": target_output_w,
            "base_output_w": base_output_w,
            "stored_base_output_w": radiator.output_w,
            "base_output_exact": base_output_exact,
            "flow_temperature_c": room.supply_temperature_c,
            "start_return_temperature_c": room.return_temperature_c,
            "room_temperature_c": room.indoor_temperature_c,
            "reference_output_w": reference_output_w,
            "heating_exponent": row.heating_exponent,
            "performance_mode": row.mode.to_string(),
            "computed_return_temperature_optimized_c": computed_return,
            "stored_return_temperature_optimized_c": radiator.return_temperature_optimized_c,
            "return_exact": return_exact,
            "computed_mass_flow_optimized_kg_h": computed_mass,
            "stored_mass_flow_optimized_kg_h": radiator.mass_flow_optimized_kg_h,
            "mass_flow_exact": mass_exact,
        }));
    }
    let all_exact = mismatches.is_empty();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.optimized-returns.v1",
                "project": loaded.name,
                "catalog": catalog.display().to_string(),
                "radiators": loaded.radiators.len(),
                "positive_optimized_records": diagnostics.len(),
                "skipped_zero_optimized_keys": skipped_zero,
                "skipped_zero_optimized_records": skipped_diagnostics,
                "all_exact": all_exact,
                "mismatches": mismatches,
                "records": diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!("Katalog: {}", catalog.display());
        print_optimized_rows(&diagnostics);
        println!(
            "Optimierte Rücklauftemperatur/Masse ({} positive HKD-Records, {} übersprungen): {}",
            diagnostics.len(),
            skipped_zero.len(),
            if all_exact { "exakt" } else { "abweichend" }
        );
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
    }
    require_records(require_exact, diagnostics.len())?;
    if require_exact && !all_exact {
        bail!("mindestens eine optimierte Rücklauftemperatur oder Masse weicht ab");
    }
    Ok(())
}

fn print_optimized_rows(diagnostics: &[serde_json::Value]) {
    for record in diagnostics {
        let exact = record["return_exact"].as_bool().unwrap_or(false)
            && record["mass_flow_exact"].as_bool().unwrap_or(false)
            && record["base_output_exact"].as_bool().unwrap_or(false);
        println!(
            "{}: Rücklauf gespeichert {} °C, berechnet {} °C; Masse gespeichert {} kg/h, berechnet {} kg/h ({})",
            record["radiator_key"].as_str().unwrap_or("?"),
            record["stored_return_temperature_optimized_c"],
            record["computed_return_temperature_optimized_c"],
            record["stored_mass_flow_optimized_kg_h"],
            record["computed_mass_flow_optimized_kg_h"],
            if exact { "exakt" } else { "abweichend" }
        );
    }
}

#[derive(clap::Args, Debug)]
struct ValveResultsArgs {
    project: PathBuf,
    /// DB8vdi radiator catalog (opened read-only) for the forward chain.
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    /// DB8STA database containing V41D (opened read-only).
    #[arg(long, default_value_os_t = default_folder().sta())]
    sta: PathBuf,
    /// Representative V41D family prefix (22 numerically identical).
    #[arg(long, default_value = "V41DDAN11A001000015001")]
    v41d_prefix: String,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if a stored base/optimized valve tuple differs.
    #[arg(long)]
    require_exact: bool,
}

#[derive(Default)]
struct ValveReport {
    diagnostics: Vec<serde_json::Value>,
    mismatches: Vec<String>,
    base_cases: usize,
    optimized_cases: usize,
    skipped_optimized_keys: Vec<String>,
}
impl ValveReport {
    fn add_radiator(
        &mut self,
        row: &danbasic8::catalog::VdiRadiatorRow,
        radiator: &danbasic8::model::Radiator,
        room: &Room,
        room_index: usize,
        total_output: f64,
        valve_rows: &[danbasic8::valve::ValveRow],
    ) -> Result<()> {
        let Self {
            diagnostics,
            mismatches,
            base_cases,
            optimized_cases,
            skipped_optimized_keys,
        } = self;
        let volume_close = |computed: f64, stored: f64| {
            (computed - stored).abs() <= 1.0e-9 * computed.abs().max(stored.abs()).max(1.0)
        };

        for optimized in [false, true] {
            if let ControlFlow::Break(_) = compute_valve_return(
                mismatches,
                skipped_optimized_keys,
                radiator,
                room,
                optimized,
            ) {
                continue;
            }
            let result =
                recompute_forward_valve(row, radiator, room, total_output, valve_rows, optimized)
                    .map_err(|error| anyhow::anyhow!(error))?;
            let mode = result.mode;
            let density = result.density_kg_per_m3;
            let base_output_w = result.base_output_w;
            let base_mass = result.base_mass_flow_kg_h;
            let base_volume = result.base_volume_flow_l_per_h;
            let density_exact = density.to_bits() == radiator.density_kg_per_m3.to_bits();
            let base_output_exact = base_output_w == radiator.output_w;
            let base_mass_exact = base_mass == radiator.mass_flow_kg_h;
            let base_volume_exact = volume_close(base_volume, radiator.volume_flow_l_per_h);
            let volume = result.volume_flow_l_per_h;
            let mass_flow = result.mass_flow_kg_h;
            let computed_return = result.compared_return_temperature_c;
            let pressure_drop = result.pressure_drop_kpa;
            let limit = result.search_limit;
            let effective_limit = result.effective_search_limit;
            let (
                stored_volume,
                stored_mass,
                stored_return,
                stored_kv,
                stored_control,
                stored_preset,
            ) = if optimized {
                (
                    radiator.volume_flow_optimized_l_per_h,
                    radiator.mass_flow_optimized_kg_h,
                    Some(radiator.return_temperature_optimized_c),
                    radiator.kv_optimized,
                    radiator.control_deviation_optimized_k,
                    radiator
                        .preset_with_heating_load
                        .clone()
                        .unwrap_or_default(),
                )
            } else {
                (
                    radiator.volume_flow_l_per_h,
                    radiator.mass_flow_kg_h,
                    None,
                    radiator.kv_without_heating_load,
                    radiator.control_deviation_without_heating_load_k,
                    radiator.preset_without_heating_load_suffix().to_string(),
                )
            };
            let volume_exact = volume_close(volume, stored_volume);
            let mass_exact = mass_flow == stored_mass;
            let return_exact = computed_return == stored_return;
            let required = result.kv_required;
            let selection = result.selection;
            let kv_exact = selection.kv == stored_kv;
            let control_exact = selection.control_deviation == stored_control;
            let preset_exact = selection.preset_suffix == stored_preset;
            let chain_exact = density_exact
                && base_output_exact
                && base_mass_exact
                && base_volume_exact
                && volume_exact
                && mass_exact
                && return_exact;
            if !chain_exact || !kv_exact || !control_exact || !preset_exact {
                let computed_kv = selection.kv;
                let computed_control = selection.control_deviation;
                let computed_preset = &selection.preset_suffix;
                mismatches.push(format!(
                            "{} {mode}: Kette={chain_exact} (Dichte gespeichert {} berechnet {density}; Basisleistung gespeichert {} berechnet {base_output_w}; Basismasse gespeichert {} berechnet {base_mass}; Basisvolumen gespeichert {} berechnet {base_volume}; Masse gespeichert {stored_mass} berechnet {mass_flow}; Volumen gespeichert {stored_volume} berechnet {volume}; Rücklauf gespeichert {stored_return:?} berechnet {computed_return:?}; kv gespeichert {stored_kv} berechnet {computed_kv}; Regelabweichung gespeichert {stored_control} berechnet {computed_control}; Preset gespeichert {stored_preset:?} berechnet {computed_preset:?})",
                            radiator.key, radiator.density_kg_per_m3, radiator.output_w, radiator.mass_flow_kg_h, radiator.volume_flow_l_per_h
                        ));
            }
            diagnostics.push(serde_json::json!({
                "radiator_key": radiator.key,
                "sequence": radiator.sequence,
                "room_index": room_index,
                "mode": mode,
                "mass_flow_l_per_h": mass_flow,
                "stored_mass_flow_l_per_h": stored_mass,
                "mass_flow_kg_h": mass_flow,
                "stored_mass_flow_kg_h": stored_mass,
                "mass_flow_exact": mass_exact,
                "volume_flow_l_per_h": volume,
                "stored_volume_flow_l_per_h": stored_volume,
                "volume_flow_exact": volume_exact,
                "computed_return_temperature_c": computed_return,
                "stored_return_temperature_c": stored_return,
                "return_temperature_exact": return_exact,
                "density_kg_per_m3": density,
                "stored_density_kg_per_m3": radiator.density_kg_per_m3,
                "density_exact": density_exact,
                "base_output_w": base_output_w,
                "stored_base_output_w": radiator.output_w,
                "base_output_exact": base_output_exact,
                "base_mass_flow_kg_h": base_mass,
                "base_mass_flow_exact": base_mass_exact,
                "base_volume_flow_l_per_h": base_volume,
                "base_volume_flow_exact": base_volume_exact,
                "chain_exact": chain_exact,
                "design_pressure_drop_kpa": pressure_drop,
                "limit_k": limit,
                "effective_limit_k": effective_limit,
                "kv_required": required,
                "computed_kv": selection.kv,
                "stored_kv": stored_kv,
                "kv_exact": kv_exact,
                "computed_control_deviation_k": selection.control_deviation,
                "stored_control_deviation_k": stored_control,
                "control_deviation_exact": control_exact,
                "computed_preset_suffix": selection.preset_suffix,
                "stored_preset_suffix": stored_preset,
                "preset_exact": preset_exact,
                "error_code": selection.error_code,
                "branch": selection.branch,
                "best_d": selection.best_d,
                "next_d": selection.next_d,
                "step": selection.step,
                "floor": selection.floor,
            }));
            if optimized {
                *optimized_cases += 1;
            } else {
                *base_cases += 1;
            }
        }

        Ok(())
    }
}
fn run_valve_results(args: ValveResultsArgs) -> Result<()> {
    let ValveResultsArgs {
        project,
        catalog,
        sta,
        v41d_prefix,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let catalog_rows = load_vdi_radiator_rows(&catalog)?;
    let rows = load_v41d_family(&sta, &v41d_prefix)?;
    // Ohne ausdrückliche Vorgabe gilt der im Projekt gespeicherte Ventiltyp.
    let stored_type = v41d_prefix == REPRESENTATIVE_V41D_PREFIX;
    let mut families = ValveFamilies::default();
    let mut report = ValveReport::default();
    for radiator in &loaded.radiators {
        if radiator.valve_alternative_branch {
            bail!(
                "{}: alternativer Ventilzweig HKD[0x163]!=0 ist nicht portiert",
                radiator.key
            );
        }
        let (room_index, room) = loaded.room_of(radiator)?;
        let total_output = radiator_output_sum_w(&loaded, room_index);
        let row = valve_catalog_row(&catalog_rows, radiator)?;
        let valve_rows = if stored_type {
            match families.rows(&sta, radiator) {
                Ok(rows) => rows,
                Err(reason) => {
                    report
                        .mismatches
                        .push(format!("{}: nicht prüfbar, {reason}", radiator.key));
                    continue;
                }
            }
        } else {
            &rows
        };
        report.add_radiator(row, radiator, room, room_index, total_output, valve_rows)?;
    }
    let ValveReport {
        diagnostics,
        mismatches,
        base_cases,
        optimized_cases,
        skipped_optimized_keys,
    } = report;
    let all_exact = mismatches.is_empty();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.valve-results.v1",
                "legacy_units": {
                    "design_pressure_drop_kpa": "mbar",
                    "mass_flow_l_per_h": "kg/h",
                    "stored_mass_flow_l_per_h": "kg/h",
                },
                "project": loaded.name,
                "catalog": sta.display().to_string(),
                "radiator_catalog": catalog.display().to_string(),
                "v41d_prefix": v41d_prefix,
                "v41d_rows": rows.len(),
                "base_cases": base_cases,
                "optimized_cases": optimized_cases,
                "skipped_optimized_records": skipped_optimized_keys.len(),
                "skipped_optimized_keys": skipped_optimized_keys,
                "all_exact": all_exact,
                "mismatches": mismatches,
                "records": diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!(
            "Katalog: {} (V41D {}, {} Zeilen)",
            sta.display(),
            v41d_prefix,
            rows.len()
        );
        print_valve_rows(&diagnostics);
        println!(
            "Ventilauswahl ({} Basis, {} optimiert): {}",
            base_cases,
            optimized_cases,
            if all_exact { "exakt" } else { "abweichend" }
        );
        println!(
            "Übersprungene optimierte Pässe (FB7-Gate aus): {}",
            skipped_optimized_keys.len()
        );
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
    }
    require_records(require_exact, diagnostics.len())?;
    if require_exact && !all_exact {
        bail!("mindestens ein Ventil-Auslegungstupel weicht ab");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct AltValveProbeArgs {
    /// DB8STA database containing type-L V41D rows (opened read-only).
    #[arg(long, default_value_os_t = default_folder().sta())]
    sta: PathBuf,
    /// Type-L V41D family prefix (22 characters).
    #[arg(long, default_value = "V41DDAN11L001000010001")]
    v41d_prefix: String,
    /// Volumenstrom in l/h fed directly into FUN_0045b720.
    #[arg(long, default_value_t = 61.84)]
    volume_l_h: f64,
    #[arg(long)]
    json: bool,
}

fn run_alt_valve_probe(args: AltValveProbeArgs) -> Result<()> {
    let AltValveProbeArgs {
        sta,
        v41d_prefix,
        volume_l_h,
        json,
    } = args;

    let rows = load_v41d_family(&sta, &v41d_prefix)?;
    let outcome = select_valve_alt(&rows, volume_l_h, 2.0);
    let payload = match outcome {
        Ok(result) => serde_json::json!({
            "ok": true,
            "error_code": result.error_code,
            "error_code_hex": format!("0x{:x}", result.error_code),
            "preset_suffix": result.preset_suffix,
            "control_deviation": result.control_deviation,
            "pressure_out_kpa": result.pressure_out_kpa,
            "best_d": result.best_d,
            "next_d": result.next_d,
            "branch": result.branch,
            "floor": result.floor,
        }),
        Err(error) => {
            let message = error.to_string();
            let code = match error {
                AltValveError::OriginalCode(code) => Some(code),
                AltValveError::LegacyOrUnsupported => None,
            };
            serde_json::json!({
                "ok": false,
                "error_code": code,
                "error_code_hex": code.map(|code| format!("0x{code:x}")),
                "message": message,
            })
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.alt-valve-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "legacy_units": { "pressure_out_kpa": "mbar" },
                "v41d_prefix": v41d_prefix,
                "v41d_rows": rows.len(),
                "volume_l_h": volume_l_h,
                "limit_k": 2.0,
                "result": payload,
            }))?
        );
    } else {
        println!("Alt-Ventil-Probe (statisch abgeleitet, kein gespeichertes Orakel)");
        println!(
            "DB8STA: {} · V41D {} · {} Zeilen",
            sta.display(),
            v41d_prefix,
            rows.len()
        );
        println!("Volumenstrom: {volume_l_h:.2} l/h · Limit: 2.0");
        if payload["ok"] == true {
            println!(
                "err={} Preset={} ctrl={} Druck={} mbar bestD={} nextD={} Branch={} floor={}",
                payload["error_code_hex"],
                payload["preset_suffix"],
                payload["control_deviation"],
                payload["pressure_out_kpa"],
                payload["best_d"],
                payload["next_d"],
                payload["branch"],
                payload["floor"]
            );
        } else {
            println!(
                "nicht berechenbar: {} ({})",
                payload["message"], payload["error_code_hex"]
            );
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct FlowControllerEvaluateProbeArgs {
    /// 22-byte V44D family prefix (DATEN[0..22]); or use --v31d-key/--tag-hex.
    #[arg(
            long,
            required_unless_present_any = ["v31d_key", "tag_hex"],
            conflicts_with = "tag_hex"
        )]
    family: Option<String>,
    /// V31D valve key/prefix; derives V44D family and reads Kvs from DB8STA.
    #[arg(long, conflicts_with_all = ["family", "tag_hex"])]
    v31d_key: Option<String>,
    /// tagKATREIB6 header hex; resolves the first V31D row via task-40 model.
    #[arg(long, conflicts_with_all = ["family", "v31d_key"])]
    tag_hex: Option<String>,
    /// Internal flow q = V_lh * 0.001 in m³/h.
    #[arg(long, allow_hyphen_values = true)]
    q_m3h: f64,
    /// Kvs for Branch-S dp; only with --family (--v31d-key/--tag-hex read Kvs from V31D+0x38).
    #[arg(
            long,
            allow_hyphen_values = true,
            required_unless_present_any = ["v31d_key", "tag_hex"],
            conflicts_with_all = ["v31d_key", "tag_hex"]
        )]
    kvs: Option<f64>,
    /// Water density for dp.
    #[arg(long, allow_hyphen_values = true)]
    rho: f64,
    /// DB8STA database (opened read-only).
    #[arg(long, default_value_os_t = default_folder().sta())]
    sta: PathBuf,
    #[arg(long)]
    json: bool,
}

fn run_flow_controller_evaluate_probe(args: FlowControllerEvaluateProbeArgs) -> Result<()> {
    let FlowControllerEvaluateProbeArgs {
        family,
        v31d_key,
        tag_hex,
        q_m3h,
        kvs,
        rho,
        sta,
        json,
    } = args;

    if !q_m3h.is_finite() || !rho.is_finite() {
        bail!("alle Zahlenwerte müssen endlich sein (kein NaN/inf)");
    }
    let selector = if v31d_key.is_some() {
        "v31d_key"
    } else if tag_hex.is_some() {
        "tag_hex"
    } else {
        "family"
    };
    let mut resolved_v31d_key = v31d_key.as_deref().map(|key| {
        key.trim_end_matches('\0')
            .chars()
            .take(22)
            .collect::<String>()
    });
    let tag_bytes = tag_hex.as_deref().map(parse_tag_hex_bytes).transpose()?;
    let tag_hex_normalized = tag_bytes.as_ref().map(|bytes| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    });
    let (family, kvs, evaluation, rows_count) = evaluate_controller(
        family,
        v31d_key,
        (q_m3h, rho),
        kvs,
        &sta,
        &mut resolved_v31d_key,
        &tag_bytes,
    )?;
    if !evaluation.is_finite() {
        bail!("nicht-endliche Ergebnisse (Einstellungen/dp/p6 außerhalb des gültigen Bereichs)");
    }
    let (kind, result_json, text) = evaluation_parts(evaluation);
    if json {
        let mut evaluation_json = result_json;
        evaluation_json["kind"] = serde_json::json!(kind);
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.flow-controller-evaluate-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "project_data": false,
                "family": family,
                "selector": selector,
                "v31d_key": resolved_v31d_key,
                "tag_hex": tag_hex_normalized,
                "tag_bytes": tag_bytes.as_ref().map(Vec::len),
                "rows_count": rows_count,
                "inputs": {
                    "q_m3h": q_m3h,
                    "kvs": kvs,
                    "rho": rho,
                    "sta": sta,
                },
                "evaluation": evaluation_json,
            }))?
        );
    } else {
        if let Some(v31d_key) = resolved_v31d_key.as_deref() {
            println!(
                "V44D-Evaluierung {family} aus V31D {v31d_key} (Kvs {kvs}; statisch/DB-Stammdaten, kein EID-Orakel): {text}"
            );
        } else {
            println!("V44D-Evaluierung {family} (statisch/DB-Stammdaten, kein EID-Orakel): {text}");
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct HoleVentTagProbeArgs {
    /// Hex bytes of at least the 48-byte tag header (whitespace ignored).
    #[arg(long)]
    tag_hex: String,
    /// DB8STA database for the task-40 V31X list rebuild and selection.
    #[arg(long)]
    sta: Option<PathBuf>,
    #[arg(long)]
    json: bool,
}

fn run_hole_vent_tag_probe(args: HoleVentTagProbeArgs) -> Result<()> {
    let HoleVentTagProbeArgs { tag_hex, sta, json } = args;

    let bytes = parse_tag_hex_bytes(&tag_hex)?;
    let keys = holevent_tag_keys(&bytes).ok_or_else(|| {
        anyhow::anyhow!(
            "Tag-Kopf ungültig: mindestens 48 Bytes, ASCII/alphanumerische Felder erwartet"
        )
    })?;
    let header_hex: String = bytes[..48]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let (selection_json, selection_text) = select_tag(sta, &bytes)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.holevent-tag-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "project_data": false,
                "tag_bytes": bytes.len(),
                "header_hex": header_hex,
                "keys": {
                    "v11d_key": keys.v11d_key,
                    "v21d_key": keys.v21d_key,
                    "v31d_filter_prefix": keys.v31d_filter_prefix,
                    "v31d_key": keys.v31d_key,
                    "v31x_key": keys.v31x_key,
                },
                "selection": selection_json,
            }))?
        );
    } else {
        println!(
            "holeVent-Tag-Schlüsselkandidaten:\n\
                     V11D: {}\nV21D: {}\nV31D-Filterpräfix: {}\nV31D exakt: {}\nV31X: {}",
            keys.v11d_key, keys.v21d_key, keys.v31d_filter_prefix, keys.v31d_key, keys.v31x_key
        );
        if let Some(text) = selection_text {
            println!("{text}");
        } else {
            println!("KEINE Tag-Auswahl (--sta nicht angegeben)");
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct HkResultsArgs {
    project: PathBuf,
    /// DB8vdi radiator catalog (opened read-only) for the heating chain.
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if a stored base/optimized field differs.
    #[arg(long)]
    require_exact: bool,
}

fn run_hk_results(args: HkResultsArgs) -> Result<()> {
    let HkResultsArgs {
        project,
        catalog,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let catalog_rows = load_vdi_radiator_rows(&catalog)?;
    let mut diagnostics = Vec::new();
    let mut mismatches = Vec::new();
    let mut optimized_cases = 0usize;
    collect_hk_results(
        &loaded,
        catalog_rows,
        &mut diagnostics,
        &mut mismatches,
        &mut optimized_cases,
    )?;
    let all_exact = mismatches.is_empty();
    let skipped_comparisons = diagnostics.len().saturating_sub(optimized_cases);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.hk-results.v1",
                "project": loaded.name,
                "catalog": catalog.display().to_string(),
                "radiators": diagnostics.len(),
                "optimized_cases": optimized_cases,
                "skipped_optimized_comparisons": skipped_comparisons,
                "all_exact_scope": "all applicable comparisons; gate-disabled optimized passes are skipped",
                "all_exact": all_exact,
                "mismatches": mismatches,
                "records": diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!("Katalog: {}", catalog.display());
        for record in &diagnostics {
            if record["optimization_enabled"] == false {
                println!(
                    "{}: Basis {} W, FB7-Gate aus (kein zweiter Pass; gespeicherte Optimierungswerte null: {}), Skalar-Exponent {} ({})",
                    record["radiator_key"].as_str().unwrap_or("?"),
                    record["base_output_w"],
                    record["stored_optimized_fields_zero"],
                    record["scalar_heating_exponent_last"],
                    if record["record_exact"].as_bool().unwrap_or(false) {
                        "exakt (Basis/Kollektion; Opt übersprungen)"
                    } else {
                        "abweichend"
                    }
                );
                continue;
            }
            println!(
                "{}: Basis {} W, optimierter Rücklauf {} °C, Masse {} kg/h, LMTD {} K, Skalar-Exponent {} ({})",
                record["radiator_key"].as_str().unwrap_or("?"),
                record["base_output_w"],
                record["optimized_return_c"],
                record["optimized_mass_flow_kg_h"],
                record["mean_temperature_difference_k"],
                record["scalar_heating_exponent_last"],
                if record["record_exact"].as_bool().unwrap_or(false) {
                    "exakt"
                } else {
                    "abweichend"
                }
            );
        }
        println!(
            "H1024-Kollektion/hkNachrechnen ({} HKD, {} aktiv): {}",
            diagnostics.len(),
            optimized_cases,
            if all_exact { "exakt" } else { "abweichend" }
        );
        println!(
            "Übersprungene optimierte Vergleiche (FB7-Gate aus): {}",
            skipped_comparisons
        );
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
    }
    require_records(require_exact, diagnostics.len())?;
    if require_exact && !all_exact {
        bail!("mindestens ein H1024-Kollektion/hkNachrechnen-Wert weicht ab");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct BackcalcProbeArgs {
    #[arg(long, default_value_t = 56.0, allow_hyphen_values = true)]
    old_flow_c: f64,
    #[arg(long, default_value_t = 20.0, allow_hyphen_values = true)]
    room_c: f64,
    #[arg(long, default_value_t = 3083.0, allow_hyphen_values = true)]
    reference_output_w: f64,
    #[arg(long, default_value_t = 1.327, allow_hyphen_values = true)]
    exponent: f64,
    #[arg(long, default_value = "M")]
    mode: String,
    /// Override the 90/70 design mass threshold for direct scan vectors.
    #[arg(long, allow_hyphen_values = true)]
    design_mass_kg_h: Option<f64>,
    #[arg(long)]
    json: bool,
}

fn run_backcalc_probe(args: BackcalcProbeArgs) -> Result<()> {
    let BackcalcProbeArgs {
        old_flow_c,
        room_c,
        reference_output_w,
        exponent,
        mode,
        design_mass_kg_h,
        json,
    } = args;

    if !old_flow_c.is_finite()
        || !room_c.is_finite()
        || !reference_output_w.is_finite()
        || !exponent.is_finite()
        || design_mass_kg_h.is_some_and(|value| !value.is_finite())
    {
        bail!("alle Zahlenwerte müssen endlich sein (kein NaN/inf)");
    }
    let mut chars = mode.chars();
    let mode_char = chars.next().with_context(|| "Modus darf nicht leer sein")?;
    if chars.next().is_some() || !matches!(mode_char, 'M' | 'S' | 'A' | 'E') {
        bail!("Modus muss genau einer von M, S, A, E sein");
    }
    let (design_output_w, design_mass_w) =
        h1024_backcalc_design_90_70(room_c, reference_output_w, exponent, mode_char, 0.0);
    let threshold = design_mass_kg_h.unwrap_or(design_mass_w);
    let result = h1024_backcalc_scan(H1024BackcalcInput {
        old_flow_temperature_c: old_flow_c,
        room_temperature_c: room_c,
        reference_output_w,
        exponent,
        mode: mode_char,
        design_mass_flow_kg_h: threshold,
    });
    let result_json = result.map(|scan| {
        serde_json::json!({
            "output_w": scan.output_w,
            "evaluated_return_temperature_c": scan.evaluated_return_temperature_c,
            "return_temperature_next_c": scan.return_temperature_next_c,
            "mass_flow_kg_h": scan.mass_flow_kg_h,
            "iterations": scan.iterations,
            "stopped_on_mass_threshold": scan.stopped_on_mass_threshold,
        })
    });
    let state_after = if design_mass_kg_h.is_none() {
        h1024_backcalc_run(
            old_flow_c,
            room_c,
            reference_output_w,
            exponent,
            mode_char,
            0.0,
        )
        .map(|state| {
            serde_json::json!({
                "saved_old_flow_temperature_c": state.saved_old_flow_temperature_c,
                "flow_temperature_c_after": state.flow_temperature_c_after,
                "return_temperature_c_after": state.return_temperature_c_after,
                "design_output_w": state.design_output_w,
                "design_mass_flow_threshold_kg_h": state.design_mass_flow_threshold_kg_h,
                "output_w": state.output_w,
                "evaluated_return_temperature_c": state.evaluated_return_temperature_c,
                "return_temperature_next_c": state.return_temperature_next_c,
                "mass_flow_kg_h": state.mass_flow_kg_h,
                "iterations": state.iterations,
                "stopped_on_mass_threshold": state.stopped_on_mass_threshold,
            })
        })
    } else {
        None
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.backcalc-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "inputs": {
                    "old_flow_c": old_flow_c,
                    "room_c": room_c,
                    "reference_output_w": reference_output_w,
                    "exponent": exponent,
                    "mode": mode,
                },
                "design_90_70": {
                    "output_w": design_output_w,
                    "mass_flow_kg_h": design_mass_w,
                },
                "threshold_overridden": design_mass_kg_h.is_some(),
                "threshold_kg_h": threshold,
                "result": result_json,
                "state_after": state_after,
            }))?
        );
    } else {
        println!("Backcalc-Probe (statisch abgeleitet, kein gespeichertes Orakel)");
        println!(
            "90/70-Design: {} W, Masse {} kg/h · Schwelle {} kg/h{}",
            design_output_w,
            design_mass_w,
            threshold,
            if design_mass_kg_h.is_some() {
                " (Override)"
            } else {
                ""
            }
        );
        match result {
            Some(scan) => println!(
                "evaluiert {} °C, next {} °C, {} W, {} kg/h, {} Iterationen, Schwelle erreicht: {}",
                scan.evaluated_return_temperature_c,
                scan.return_temperature_next_c,
                scan.output_w,
                scan.mass_flow_kg_h,
                scan.iterations,
                scan.stopped_on_mass_threshold
            ),
            None => println!("äußere Bereichsprüfung fehlgeschlagen (kein Scan)"),
        }
        if let Some(state) = state_after {
            println!(
                "Zustand danach: VL {} °C, RL {} °C, Ausgabe {} W, Masse {} kg/h",
                state["flow_temperature_c_after"],
                state["return_temperature_c_after"],
                state["output_w"],
                state["mass_flow_kg_h"]
            );
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct EinrohrProbeArgs {
    /// spread | pump-head | pressure-loss | pressure-loss-corrected
    #[arg(long, default_value = "pump-head")]
    formula: String,
    /// Comma-separated numeric arguments in recovered function order.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    values: Vec<f64>,
    #[arg(long)]
    json: bool,
}

fn run_einrohr_probe(args: EinrohrProbeArgs) -> Result<()> {
    let EinrohrProbeArgs {
        formula,
        values,
        json,
    } = args;

    if values.iter().any(|value| !value.is_finite()) {
        bail!("alle Werte müssen endlich sein (kein NaN/inf)");
    }
    let result = match formula.as_str() {
        "spread" => {
            if values.len() != 1 {
                bail!("spread erwartet genau einen Wert (Spreizung K)");
            }
            spread_factor_489380(values[0])
        }
        "pump-head" => {
            if values.len() != 6 {
                bail!("pump-head erwartet p1..p6 (6 Werte)");
            }
            einrohr_pump_head_m_460cc0(
                values[0], values[1], values[2], values[3], values[4], values[5],
            )
        }
        "pressure-loss" => {
            if values.len() != 7 {
                bail!("pressure-loss erwartet p1,p2,p3,mode,p5,p6,p7 (7 Werte)");
            }
            let mode_number = values[3];
            if !mode_number.is_finite()
                || mode_number.fract() != 0.0
                || !(0.0..=255.0).contains(&mode_number)
            {
                bail!("pressure-loss Modus muss ganzzahlig 0..255 sein");
            }
            pressure_loss_460720(
                values[0],
                values[1],
                values[2],
                mode_number as u8,
                values[4],
                values[5],
                values[6],
            )
        }
        "pressure-loss-corrected" => {
            if values.len() != 3 {
                bail!("pressure-loss-corrected erwartet q_m3h,kvs,rho (3 Werte)");
            }
            pressure_loss_from_volume_m3h_mbar(values[0], values[1], values[2])
        }
        other => {
            bail!(
                "unbekannte Formel {other:?}; erlaubt: spread, pump-head, pressure-loss, pressure-loss-corrected"
            )
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.einrohr-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "project_data": false,
                "formula": formula,
                "values": values,
                "result": result,
            }))?
        );
    } else {
        println!("Einrohr/QT-Probe (statisch abgeleitet, keine EID-Projektdaten)");
        println!("Formel: {formula} · Werte: {values:?}");
        println!("Ergebnis: {result}");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct VdiPart06ProbeArgs {
    /// air | heating | cooling
    #[arg(long, default_value = "heating")]
    formula: String,
    /// air: t_c,phi_percent (2); heating: tv,tr,te,viskw (4);
    /// cooling: tv,tr,te,phi_percent,viskw (5)
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    values: Vec<f64>,
    #[arg(long)]
    json: bool,
}

fn run_vdi_part06_probe(args: VdiPart06ProbeArgs) -> Result<()> {
    let VdiPart06ProbeArgs {
        formula,
        values,
        json,
    } = args;

    if values.iter().any(|value| !value.is_finite()) {
        bail!("alle Werte müssen endlich sein (kein NaN/inf)");
    }
    let result = match formula.as_str() {
        "air" => {
            if values.len() != 2 {
                bail!("air erwartet t_c,phi_percent (2 Werte)");
            }
            let air = vdi3805_part06_air(values[0], values[1]);
            serde_json::json!({
                "humidity_ratio": air.humidity_ratio,
                "moist_air_density_kg_per_m3": air.moist_air_density_kg_per_m3,
            })
        }
        "heating" => {
            if values.len() != 4 {
                bail!("heating erwartet tv_c,tr_c,te_c,viskw (4 Werte)");
            }
            let stages = vdi3805_part06_heating(values[0], values[1], values[2], values[3]);
            serde_json::Value::Array(
                stages
                    .iter()
                    .map(|stage| {
                        serde_json::json!({
                            "stage": stage.stage,
                            "rel_n_percent": stage.rel_n_percent,
                            "lw_db": stage.lw_db,
                            "lp_db": stage.lp_db,
                            "vpl_m3_per_h": stage.vpl_m3_per_h,
                            "ta_c": stage.ta_c,
                            "mpw_kg_per_h": stage.mpw_kg_per_h,
                            "re": stage.re,
                            "qpg_w": stage.qpg_w,
                        })
                    })
                    .collect(),
            )
        }
        "cooling" => {
            if values.len() != 5 {
                bail!("cooling erwartet tv_c,tr_c,te_c,phi_percent,viskw (5 Werte)");
            }
            let stages =
                vdi3805_part06_cooling(values[0], values[1], values[2], values[3], values[4]);
            serde_json::Value::Array(
                stages
                    .iter()
                    .map(|stage| {
                        serde_json::json!({
                            "stage": stage.stage,
                            "rel_n_percent": stage.rel_n_percent,
                            "lw_db": stage.lw_db,
                            "lp_db": stage.lp_db,
                            "vpl_m3_per_h": stage.vpl_m3_per_h,
                            "ta_c": stage.ta_c,
                            "mpk_kg_per_h": stage.mpk_kg_per_h,
                            "mpw_kg_per_h": stage.mpw_kg_per_h,
                            "re": stage.re,
                            "qps_w": stage.qps_w,
                            "qpl_w": stage.qpl_w,
                            "qpg_w": stage.qpg_w,
                        })
                    })
                    .collect(),
            )
        }
        other => {
            bail!("unbekannte Formel {other:?}; erlaubt: air, heating, cooling")
        }
    };
    if !vdi_result_is_finite(&result) {
        bail!(
            "nicht-endliche Ergebnisse (Eingaben außerhalb des gültigen Bereichs, z. B. Null-Nenner oder negative Thermodynamik)"
        );
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.vdi-part06-probe.v1",
                "reference_only": true,
                "stored_oracle": false,
                "proprietary_danbasic_script": false,
                "formula": formula,
                "values": values,
                "result": result,
            }))?
        );
    } else {
        println!(
            "VDI 3805 Blatt 6 (2022-01) Referenzbeispiel (keine proprietären DanBasic-Skripte)"
        );
        println!("Formel: {formula} · Werte: {values:?}");
        if result.is_object() {
            println!(
                "Feuchtegrad: {} · feuchte Luftdichte: {} kg/m³",
                result["humidity_ratio"], result["moist_air_density_kg_per_m3"]
            );
        }
        for stage in result.as_array().into_iter().flatten() {
            println!(
                "Stufe {}: {}% · qpg {} W · ta {} °C",
                stage["stage"], stage["rel_n_percent"], stage["qpg_w"], stage["ta_c"]
            );
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct QtSettingProbeArgs {
    /// TR_nach in °C (EID+0xd0).
    #[arg(long, allow_hyphen_values = true)]
    tr_c: f64,
    /// Temperature range selector 0/1 (EID+0x10e).
    #[arg(long)]
    bereich_index: u8,
    /// Flow-controller setting percent (EID+0x10f).
    #[arg(long, allow_hyphen_values = true)]
    regler_percent: f64,
    /// Nominal diameter DN (V21D+0x38).
    #[arg(long, allow_hyphen_values = true)]
    dn: f64,
    #[arg(long)]
    json: bool,
}

fn run_qt_setting_probe(args: QtSettingProbeArgs) -> Result<()> {
    let QtSettingProbeArgs {
        tr_c,
        bereich_index,
        regler_percent,
        dn,
        json,
    } = args;

    if !tr_c.is_finite() || !regler_percent.is_finite() || !dn.is_finite() {
        bail!("alle Zahlenwerte müssen endlich sein (kein NaN/inf)");
    }
    if bereich_index > 1 {
        bail!("bereich_index muss 0 oder 1 sein");
    }
    let result = qt_setting_460890(tr_c, bereich_index, regler_percent, dn);
    let domain_note = "null where original would read before table bounds (regler<20 or tr below row minimum); regler>100 extrapolates as original";
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.qt-setting-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "project_data": false,
                "inputs": {
                    "tr_c": tr_c,
                    "bereich_index": bereich_index,
                    "regler_percent": regler_percent,
                    "dn": dn,
                },
                "domain_guard": domain_note,
                "result": result,
            }))?
        );
    } else {
        println!(
            "QT-Fühlereinstellung (FUN_00460890, statisch aus DB8.EXE-Tabellen abgeleitet; kein EID-Orakel)"
        );
        println!(
            "TR_nach: {tr_c} °C · Bereich: {bereich_index} · Regler: {regler_percent} % · DN: {dn}"
        );
        match result {
            Some(value) => println!("QT-Fühlereinstellung: {value} Umdrehungen"),
            None => println!(
                "außerhalb der tabellenbasierten Domäne (Original würde vor Tabellengrenzen lesen)"
            ),
        }
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct FlowControllerProbeArgs {
    /// Internal flow q = V_lh * 0.001 in m³/h.
    #[arg(long, allow_hyphen_values = true)]
    q_m3h: f64,
    /// Higher-q V44D row fields (cur): q, x, A, y.
    #[arg(long, allow_hyphen_values = true)]
    q_hi: f64,
    #[arg(long, allow_hyphen_values = true)]
    x_hi: f64,
    #[arg(long, allow_hyphen_values = true)]
    a_hi: f64,
    #[arg(long, allow_hyphen_values = true)]
    y_hi: f64,
    /// Lower-q V44D row fields (next): q, x, y.
    #[arg(long, allow_hyphen_values = true)]
    q_lo: f64,
    #[arg(long, allow_hyphen_values = true)]
    x_lo: f64,
    #[arg(long, allow_hyphen_values = true)]
    y_lo: f64,
    /// a (default, AB-QM/AB-PM A_hi!=0 core) | s (in-bracket A_hi≈0/x=-1 core)
    #[arg(long, default_value = "a")]
    branch: String,
    /// Kvs for branch s (also 0.0; not used by branch a).
    #[arg(long, allow_hyphen_values = true)]
    kvs: Option<f64>,
    /// Water density for branch s dp (not used by branch a).
    #[arg(long, allow_hyphen_values = true)]
    rho: Option<f64>,
    #[arg(long)]
    json: bool,
}

fn run_flow_controller_probe(args: FlowControllerProbeArgs) -> Result<()> {
    let FlowControllerProbeArgs {
        q_m3h,
        q_hi,
        x_hi,
        a_hi,
        y_hi,
        q_lo,
        x_lo,
        y_lo,
        branch,
        kvs,
        rho,
        json,
    } = args;

    if [q_m3h, q_hi, x_hi, a_hi, y_hi, q_lo, x_lo, y_lo]
        .iter()
        .any(|value| !value.is_finite())
    {
        bail!("alle Zahlenwerte müssen endlich sein (kein NaN/inf)");
    }
    if kvs.is_some_and(|value| !value.is_finite()) || rho.is_some_and(|value| !value.is_finite()) {
        bail!("--kvs und --rho müssen endlich sein");
    }
    let branch_key = branch.to_ascii_lowercase();
    let (result_json, text) = match branch_key.as_str() {
        "a" => {
            let result = flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                q_m3h,
                q_hi,
                x_hi,
                a_hi,
                y_hi,
                q_lo,
                x_lo,
                y_lo,
            });
            if result.as_ref().is_some_and(|value| !value.is_finite()) {
                bail!("nicht-endliche Ergebnisse (Eingaben außerhalb des gültigen Bereichs)");
            }
            let value = result.as_ref().map(|value| {
                serde_json::json!({
                    "setting": value.setting,
                    "formatted_setting": value.formatted_setting,
                    "step": value.step,
                    "setpoint_m3h": value.setpoint_m3h,
                    "local_71c": value.local_71c,
                    "dp": value.dp,
                    "p6": value.p6,
                })
            });
            let text = match result {
                        Some(value) => format!(
                            "Einstellung: {} % (\"{}\") · Stufe: {} · Sollstrom: {} m³/h · p6: {}",
                            value.setting,
                            value.formatted_setting,
                            value.step,
                            value.setpoint_m3h,
                            value.p6
                        ),
                        None => "außerhalb der Branch-A-Vorbedingungen (a_hi≈0, x beide≈0, q außerhalb Bracket oder nicht endlich)".to_string(),
                    };
            (value, text)
        }
        "s" => {
            let kvs = kvs.ok_or_else(|| {
                anyhow::anyhow!("--branch s erfordert --kvs und --rho (--kvs fehlt)")
            })?;
            let rho = rho.ok_or_else(|| {
                anyhow::anyhow!("--branch s erfordert --kvs und --rho (--rho fehlt)")
            })?;
            let result = flow_setting_branch_s_45e220(FlowSettingBranchSInput {
                q_m3h,
                q_hi,
                x_hi,
                a_hi,
                y_hi,
                q_lo,
                x_lo,
                y_lo,
                kvs,
                rho,
            });
            if result.as_ref().is_some_and(|value| !value.is_finite()) {
                bail!("nicht-endliche Ergebnisse (Eingaben außerhalb des gültigen Bereichs)");
            }
            let value = result.as_ref().map(|value| {
                serde_json::json!({
                    "setting": value.setting,
                    "numeric_text": value.numeric_text,
                    "step": value.step,
                    "setpoint_m3h": value.setpoint_m3h,
                    "local_71c": value.local_71c,
                    "dp": value.dp,
                    "p6": value.p6,
                })
            });
            let text = match result {
                        Some(value) => format!(
                            "Einstellung: {} % ({}) · Stufe: {} · Sollstrom: {} m³/h · dp: {} · p6: {}",
                            value.setting,
                            value.numeric_text.as_deref().unwrap_or("<Label-Text nicht portiert>"),
                            value.step,
                            value.setpoint_m3h,
                            value.dp,
                            value.p6
                        ),
                        None => "außerhalb der Branch-S-In-Bracket-Vorbedingungen (weder a≈0 noch beide x≈0, q außerhalb Bracket oder nicht endlich)".to_string(),
                    };
            (value, text)
        }
        _ => bail!("--branch muss a oder s sein"),
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.flow-controller-probe.v1",
                "derived_static_only": true,
                "stored_oracle": false,
                "project_data": false,
                "branch": branch_key,
                "inputs": {
                    "q_m3h": q_m3h,
                    "q_hi": q_hi,
                    "x_hi": x_hi,
                    "a_hi": a_hi,
                    "y_hi": y_hi,
                    "q_lo": q_lo,
                    "x_lo": x_lo,
                    "y_lo": y_lo,
                    "kvs": kvs,
                    "rho": rho,
                },
                "result": result_json,
            }))?
        );
    } else {
        println!(
            "Durchflussregler Branch {} (FUN_0045e220/0045fa30, statisch abgeleitet; kein EID-Orakel)",
            branch_key.to_ascii_uppercase()
        );
        println!("{text}");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct StrandResultsArgs {
    project: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if a stored strand pressure identity differs.
    #[arg(long)]
    require_exact: bool,
}

fn run_strand_results(args: StrandResultsArgs) -> Result<()> {
    let StrandResultsArgs {
        project,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let factor = load_pressure_weighting_factor(&project)?;
    let mut diagnostics = Vec::new();
    let mut mismatches = Vec::new();
    let mut absent = Vec::new();
    for table in ["SAD", "STD"] {
        if !loaded.table_counts.contains_key(table) {
            absent.push(table);
            continue;
        }
        for record in load_strand_records(&project, table)? {
            let checks = record.checks(factor);
            let all_exact = checks.pressure_match
                && checks.loss_match
                && checks.pump_head_match
                && checks.volume_flow_match;
            if !all_exact {
                mismatches.push(format!(
                            "{} {}: Druck {:.12}→{:.12}, Verlust {:.12}→{:.12}, Förderhöhe {:.12}→{:.12}, Volumen {:.12}→{:?}",
                            record.table,
                            record.key,
                            record.stored_pressure_mbar,
                            checks.expected_pressure_mbar,
                            record.loss_mbar,
                            checks.expected_loss_mbar,
                            record.stored_pump_head_m,
                            checks.expected_pump_head_m,
                            record.volume_flow_l_per_h,
                            checks.expected_volume_flow_l_per_h
                        ));
            }
            diagnostics.push(serde_json::json!({
                "table": record.table,
                "key": record.key,
                "descriptor": record.descriptor,
                "flow_temperature_c": record.flow_temperature_c,
                "return_temperature_c": record.return_temperature_c,
                "load_w": record.load_w,
                "mass_flow_kg_h": record.mass_flow_kg_h,
                "length_m": record.length_m,
                "base_pressure_mbar": record.base_pressure_mbar,
                "offset_pressure_mbar": record.offset_pressure_mbar,
                "density_kg_per_m3": record.density_kg_per_m3,
                "heat_capacity_kj_per_kg_k": record.heat_capacity_kj_per_kg_k,
                "stored_pressure_mbar": record.stored_pressure_mbar,
                "expected_pressure_mbar": checks.expected_pressure_mbar,
                "pressure_match": checks.pressure_match,
                "stored_loss_mbar": record.loss_mbar,
                "expected_loss_mbar": checks.expected_loss_mbar,
                "loss_match": checks.loss_match,
                "setpoint_mbar": record.setpoint_mbar,
                "setpoint_label": record.setpoint_label,
                "stored_pump_head_m": record.stored_pump_head_m,
                "expected_pump_head_m": checks.expected_pump_head_m,
                "pump_head_match": checks.pump_head_match,
                "stored_volume_flow_l_per_h": record.volume_flow_l_per_h,
                "expected_volume_flow_l_per_h": checks.expected_volume_flow_l_per_h,
                "volume_flow_match": checks.volume_flow_match,
                "all_exact": all_exact,
            }));
        }
    }
    if diagnostics.is_empty() {
        bail!("Keine Strangdatensätze vorhanden");
    }
    let all_exact = mismatches.is_empty();
    print_strand_results(
        json,
        loaded,
        factor,
        diagnostics,
        mismatches,
        absent,
        all_exact,
    )?;
    if require_exact && !all_exact {
        bail!("mindestens eine Strang-/Druckidentität weicht ab");
    }
    Ok(())
}

#[derive(clap::Args, Debug)]
struct TemperatureResultsArgs {
    project: PathBuf,
    /// DB8vdi radiator catalog (opened read-only) for candidate outputs.
    #[arg(long, default_value_os_t = default_folder().vdi())]
    catalog: PathBuf,
    #[arg(long)]
    json: bool,
    /// Exit with status 1 if the stored active pairs are not explained by
    /// the optimizer (uniform plus a matching room when enabled, or the
    /// unchanged prior pair for every room when disabled).
    #[arg(long)]
    require_exact: bool,
}

fn run_temperature_results(args: TemperatureResultsArgs) -> Result<()> {
    let TemperatureResultsArgs {
        project,
        catalog,
        json,
        require_exact,
    } = args;

    let loaded = load_project(&project)?;
    let settings = load_temperature_settings(&project)?;
    let catalog_rows = load_vdi_radiator_rows(&catalog)?;
    let batch = evaluate_temperature_project(&loaded, &catalog_rows, settings)?;
    let diagnostics: Vec<_> = batch
                .rooms
                .iter()
                .map(|room| {
                    serde_json::json!({
                        "room_index": room.room_index,
                        "room_key": room.room_key,
                        "room_code": room.room_code,
                        "room_name": room.room_name,
                        "heating_load_w": room.heating_load_w,
                        "starting_prior_flow_temperature_c": room.starting_prior_flow_temperature_c,
                        "starting_prior_return_temperature_c": room.starting_prior_return_temperature_c,
                        "computed_individual_flow_temperature_c": room.computed_individual_flow_temperature_c,
                        "computed_individual_return_temperature_c": room.computed_individual_return_temperature_c,
                        "stored_active_flow_temperature_c": room.stored_active_flow_temperature_c,
                        "stored_active_return_temperature_c": room.stored_active_return_temperature_c,
                        "matches_stored_active": room.matches_stored_active,
                        "matches_prior": room.matches_prior,
                        "output_evaluations": room.output_evaluations,
                        "ratio_at_stored_active": room.ratio_at_stored_active,
                    })
                })
                .collect();
    let all_exact = batch.globally_applicable;
    let mismatches = &batch.mismatches;
    let stored_pair = batch.stored_active_pair.map(
                |(flow, ret)| serde_json::json!({ "flow_temperature_c": flow, "return_temperature_c": ret }),
            );
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.temperature-results.v1",
                "project": loaded.name,
                "catalog": catalog.display().to_string(),
                "settings": {
                    "enabled": settings.enabled,
                    "min_return_temperature_c": settings.min_return_temperature_c,
                    "spread_k": settings.spread_k,
                    "generator_kind": settings.generator_kind,
                    "max_optimization": settings.max_optimization,
                },
                "stored_active_pair_uniform": batch.stored_active_pair_uniform,
                "stored_active_pair": stored_pair,
                "matching_individual_room_count": batch.matching_individual_room_count,
                "all_individual_match_stored": batch.all_individual_match_stored,
                "globally_applicable": all_exact,
                "verification_passed": all_exact,
                "mismatches": mismatches,
                "rooms": diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!(
            "Temperaturoptimierung {} (RL_min {}, Spread {}, Erzeuger {}, max {})",
            if settings.enabled { "aktiv" } else { "aus" },
            settings.min_return_temperature_c,
            settings.spread_k,
            settings.generator_kind,
            settings.max_optimization
        );
        for record in &diagnostics {
            println!(
                "{} {}: vorher {}/{} → Einzelraum {}/{}; gespeichert aktiv {}/{} ({})",
                record["room_code"].as_str().unwrap_or("?"),
                record["room_name"].as_str().unwrap_or("?"),
                record["starting_prior_flow_temperature_c"],
                record["starting_prior_return_temperature_c"],
                record["computed_individual_flow_temperature_c"],
                record["computed_individual_return_temperature_c"],
                record["stored_active_flow_temperature_c"],
                record["stored_active_return_temperature_c"],
                if record["matches_stored_active"] == true {
                    "global angewandt"
                } else {
                    "Einzelraumoptimum"
                }
            );
        }
        println!(
            "Temperaturpaare: {} passende Einzelraum-Optima für das gespeicherte aktive Paar",
            batch.matching_individual_room_count
        );
        for mismatch in mismatches {
            println!("{mismatch}");
        }
        println!(
            "Prüfung bestanden: {}",
            if all_exact { "ja" } else { "nein" }
        );
    }
    if require_exact && !all_exact {
        bail!("mindestens eine Temperaturoptimierung weicht ab");
    }
    Ok(())
}

fn print_heating_outputs(
    catalog: PathBuf,
    json: bool,
    deduction_percent: f64,
    loaded: Project,
    diagnostics: &[serde_json::Value],
    mismatches: Vec<String>,
    all_exact: bool,
) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.heating-outputs.v1",
                "project": loaded.name,
                "catalog": catalog.display().to_string(),
                "radiators": loaded.radiators.len(),
                "deduction_percent": deduction_percent,
                "all_exact": all_exact,
                "mismatches": mismatches,
                "records": *diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!("Katalog: {}", catalog.display());
        for record in diagnostics {
            let exact = record["exact"].as_bool().unwrap_or(false);
            println!(
                "{}: gespeichert {} W, berechnet {} W ({})",
                record["radiator_key"].as_str().unwrap_or("?"),
                record["stored_output_w"],
                record["computed_output_w"],
                if exact { "exakt" } else { "abweichend" }
            );
        }
        println!(
            "Heizleistung aus VDI 710.02 ({} HKD-Records): {}",
            loaded.radiators.len(),
            if all_exact { "exakt" } else { "abweichend" }
        );
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
    }
    Ok(())
}

fn compute_optimized_return(
    skipped_zero: &mut Vec<String>,
    skipped_diagnostics: &mut Vec<serde_json::Value>,
    mismatches: &mut Vec<String>,
    radiator: &danbasic8::model::Radiator,
    room: &Room,
) -> ControlFlow<()> {
    if !room.radiator_optimization_enabled {
        let stored_fields_zero = radiator.return_temperature_optimized_c == 0.0
            && radiator.mass_flow_optimized_kg_h == 0.0
            && radiator.volume_flow_optimized_l_per_h == 0.0
            && radiator.kv_optimized == 0.0
            && radiator.control_deviation_optimized_k == 0.0
            && radiator.preset_with_heating_load.is_none();
        if !stored_fields_zero {
            mismatches.push(format!(
                "{}: FB7-Optimierungsgate ist aus, aber gespeicherte Optimierungsfelder sind nicht null (Rücklauf {}, Masse {}, Volumen {}, kv {}, Abweichung {}, Preset {:?})",
                radiator.key,
                radiator.return_temperature_optimized_c,
                radiator.mass_flow_optimized_kg_h,
                radiator.volume_flow_optimized_l_per_h,
                radiator.kv_optimized,
                radiator.control_deviation_optimized_k,
                radiator.preset_with_heating_load
            ));
        }
        skipped_zero.push(radiator.key.clone());
        skipped_diagnostics.push(serde_json::json!({
            "radiator_key": radiator.key,
            "stored_fields_zero": stored_fields_zero,
            "return_temperature_optimized_c": radiator.return_temperature_optimized_c,
            "mass_flow_optimized_kg_h": radiator.mass_flow_optimized_kg_h,
            "volume_flow_optimized_l_per_h": radiator.volume_flow_optimized_l_per_h,
            "kv_optimized": radiator.kv_optimized,
            "control_deviation_optimized_k": radiator.control_deviation_optimized_k,
            "preset_with_heating_load": radiator.preset_with_heating_load,
        }));
        return ControlFlow::Break(());
    }
    ControlFlow::Continue(())
}

fn compute_valve_return(
    mismatches: &mut Vec<String>,
    skipped_optimized_keys: &mut Vec<String>,
    radiator: &danbasic8::model::Radiator,
    room: &Room,
    optimized: bool,
) -> ControlFlow<()> {
    if optimized && !room.radiator_optimization_enabled {
        let stored_fields_zero = radiator.return_temperature_optimized_c == 0.0
            && radiator.mass_flow_optimized_kg_h == 0.0
            && radiator.volume_flow_optimized_l_per_h == 0.0
            && radiator.kv_optimized == 0.0
            && radiator.control_deviation_optimized_k == 0.0
            && radiator.preset_with_heating_load.is_none();
        if !stored_fields_zero {
            mismatches.push(format!(
                "{}: FB7-Optimierungsgate ist aus, aber gespeicherte Optimierungswerte sind nicht null (Rücklauf {}, Masse {}, Volumen {}, kv {}, Regelabweichung {}, Preset {:?})",
                radiator.key,
                radiator.return_temperature_optimized_c,
                radiator.mass_flow_optimized_kg_h,
                radiator.volume_flow_optimized_l_per_h,
                radiator.kv_optimized,
                radiator.control_deviation_optimized_k,
                radiator.preset_with_heating_load
            ));
        }
        skipped_optimized_keys.push(radiator.key.clone());
        return ControlFlow::Break(());
    }
    ControlFlow::Continue(())
}

fn evaluate_controller(
    family: Option<String>,
    v31d_key: Option<String>,
    (q_m3h, rho): (f64, f64),
    kvs: Option<f64>,
    sta: &Path,
    resolved_v31d_key: &mut Option<String>,
    tag_bytes: &Option<Vec<u8>>,
) -> Result<(String, f64, FlowControllerEvaluation, usize), anyhow::Error> {
    let (family, kvs, evaluation, rows_count) = if let Some(v31d_key) = v31d_key.as_deref() {
        let value = evaluate_flow_controller_by_v31d_key(sta, v31d_key, q_m3h, rho)?;
        let rows_count = load_v44d_family_rows(sta, &value.family)?.len();
        (value.family, value.kvs, value.evaluation, rows_count)
    } else if let Some(tag) = tag_bytes.as_deref() {
        if holevent_tag_keys(tag).is_none() {
            bail!("Tag-Kopf ungültig: mindestens 48 Bytes, ASCII/alphanumerische Felder erwartet");
        }
        let head11 = std::str::from_utf8(&tag[2..13])
            .map_err(|_| anyhow::anyhow!("Tag-Kopf enthält kein ASCII-head11"))?;
        let v31d_rows = load_v31d_rows_for_head(sta, head11)?;
        match select_v31d_row_for_tag(tag, &v31d_rows)
            .ok_or_else(|| anyhow::anyhow!("Tag-Kopf für holeVent-Auswahl ungültig"))?
        {
            V31xTagSelection::Selected { row, .. } => {
                *resolved_v31d_key = Some(row.key.clone());
                let value = evaluate_flow_controller_by_v31d_key(sta, &row.key, q_m3h, rho)?;
                let rows_count = load_v44d_family_rows(sta, &value.family)?.len();
                (value.family, value.kvs, value.evaluation, rows_count)
            }
            V31xTagSelection::MissingV31xKey { v31x_key } => {
                bail!("holeVent: V31X-Key {v31x_key} fehlt in der aus DB8STA neu gebauten Liste")
            }
            V31xTagSelection::NoStrictMatch { v31x_key, .. } => bail!(
                "holeVent: kein strikt passender V31D-Eintrag unter dem 19-Byte-Präfix (V31X-Key {v31x_key})"
            ),
        }
    } else {
        let family =
            family.ok_or_else(|| anyhow::anyhow!("--family oder --v31d-key erforderlich"))?;
        let kvs = kvs.ok_or_else(|| anyhow::anyhow!("--kvs ist für --family erforderlich"))?;
        if !kvs.is_finite() {
            bail!("--kvs und --rho müssen endlich sein");
        }
        let rows = load_v44d_family_rows(sta, &family)?;
        if rows.is_empty() {
            bail!(
                "keine V44D-Zeilen für Familie {family} in {} gefunden",
                sta.display()
            );
        }
        let rows_count = rows.len();
        let evaluation = evaluate_flow_controller_45e220(&rows, q_m3h, kvs, rho)
            .context("q/rows außerhalb der endlichen Vorbedingungen")?;
        (family, kvs, evaluation, rows_count)
    };
    Ok((family, kvs, evaluation, rows_count))
}

fn select_tag(
    sta: Option<PathBuf>,
    bytes: &[u8],
) -> Result<(serde_json::Value, Option<String>), anyhow::Error> {
    let (selection_json, selection_text) = if let Some(sta) = sta.as_deref() {
        let head11 = std::str::from_utf8(&bytes[2..13])
            .map_err(|_| anyhow::anyhow!("Tag-Kopf enthält kein ASCII-head11"))?;
        let rows = load_v31d_rows_for_head(sta, head11)?;
        let outcome = select_v31d_row_for_tag(bytes, &rows)
            .ok_or_else(|| anyhow::anyhow!("Tag-Kopf für holeVent-Auswahl ungültig"))?;
        match outcome {
            V31xTagSelection::Selected {
                v31x_key,
                filters,
                row,
            } => {
                let v31d_key = row.key.clone();
                let v44d_family = format!("V44D{}", &v31d_key[4..22]);
                let kvs = load_v31d_kvs_for_key(sta, &v31d_key)?;
                let filters_hex: Vec<String> = filters
                    .iter()
                    .map(|field| {
                        field
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>()
                    })
                    .collect();
                (
                    serde_json::json!({
                        "available": true,
                        "outcome": "selected",
                        "v31x_key": v31x_key,
                        "filters_hex": filters_hex,
                        "v31d_key": v31d_key,
                        "v44d_family": v44d_family,
                        "kvs": kvs,
                        "rows_in_head": rows.len(),
                    }),
                    Some(format!(
                        "holeVent wählt V31D {v31d_key} (V44D-Familie {v44d_family}, Kvs {kvs:?}; {} Zeilen im Kopf)",
                        rows.len()
                    )),
                )
            }
            V31xTagSelection::MissingV31xKey { v31x_key } => (
                serde_json::json!({
                    "available": true,
                    "outcome": "missing_v31x_key",
                    "v31x_key": v31x_key,
                    "rows_in_head": rows.len(),
                }),
                Some(format!(
                    "holeVent: V31X-Key fehlt in der neu gebauten Liste ({} Zeilen im Kopf)",
                    rows.len()
                )),
            ),
            V31xTagSelection::NoStrictMatch { v31x_key, filters } => {
                let filters_hex: Vec<String> = filters
                    .iter()
                    .map(|field| {
                        field
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>()
                    })
                    .collect();
                (
                    serde_json::json!({
                        "available": true,
                        "outcome": "no_strict_match",
                        "v31x_key": v31x_key,
                        "filters_hex": filters_hex,
                        "rows_in_head": rows.len(),
                    }),
                    Some(format!(
                        "holeVent: kein strikt passender V31D-Eintrag unter dem 19-Byte-Präfix ({} Zeilen im Kopf)",
                        rows.len()
                    )),
                )
            }
        }
    } else {
        (
            serde_json::json!({
                "available": false,
                "reason": "V31X runtime list and eight string filters are not persisted; key candidates only",
            }),
            None,
        )
    };
    Ok((selection_json, selection_text))
}

fn collect_hk_results(
    loaded: &Project,
    catalog_rows: Vec<danbasic8::catalog::VdiRadiatorRow>,
    diagnostics: &mut Vec<serde_json::Value>,
    mismatches: &mut Vec<String>,
    optimized_cases: &mut usize,
) -> Result<(), anyhow::Error> {
    let _: () = for radiator in &loaded.radiators {
        let (room_index, room) = loaded.room_of(radiator)?;
        let row = hk_catalog_row(&catalog_rows, radiator)?;
        let target = room_output_share(loaded, radiator, room_index, room);
        let entry = H1024HkCatalogEntry {
            norm_heat_output_w: row.norm_heat_output_w,
            heating_exponent: row.heating_exponent,
            second_reference_w: 0.0,
            second_exponent_a520: 0.0,
            override_heating_w: 0.0,
            override_second_w: 0.0,
        };
        let collection = h1024_get_hk_collection(&H1024HkCollectionInput {
            mode: row.mode,
            radiator_length_mm: radiator.length_mm,
            section_length_mm: row.section_length_mm,
            differential_length_mm: row.differential_length_mm,
            blind_length_mm: row.blind_length_mm,
            blind_output_reduction_percent: row.blind_output_reduction_percent,
            flow_c: room.supply_temperature_c,
            return_c: room.return_temperature_c,
            room_c: room.indoor_temperature_c,
            // DB8 zeroes the tagHK buffer and never writes +0x58/
            // +0x60/+0x68/+0xe0: the second row sees all-zero inputs.
            second_flow_c: 0.0,
            second_return_c: 0.0,
            second_room_c: 0.0,
            target_heating_w: target,
            target_second_w: 0.0,
            deduction_percent: 0.0,
            alternate_reference: false,
            heating_count: 1,
            second_count: 1,
            first_valid_heating: 0,
            first_valid_second: 0,
            entries: &[entry],
            second_entries: None,
        })
        .with_context(|| format!("{}: Kollektion unvollständig", radiator.key))?;
        let hk = h1024_hk_nachrechnen(&H1024HkNachrechnenInput {
            collection: &collection,
            target_heating_w: target,
            flow_c: room.supply_temperature_c,
            return_c: room.return_temperature_c,
            room_c: room.indoor_temperature_c,
            mode: row.mode,
            deduction_percent: 0.0,
            alternate_flag: false,
            limit_flag_input: false,
            d0: 0.0,
            p160: radiator.length_mm,
            p158: radiator.height_mm,
            auxiliary_enabled: false,
            auxiliary_b8: 0.0,
            auxiliary_b0: 0.0,
            auxiliary_c0: 0.0,
        })
        .with_context(|| format!("{}: hkNachrechnen ohne Eintrag", radiator.key))?;
        let item = collection.entries[0];
        let enabled = room.radiator_optimization_enabled;
        let base_exact = hk.base_output_w == radiator.output_w;
        let stored_optimized_fields_zero = !stale_optimization_fields(radiator);

        let optimized_return_exact = optimized_comparison(
            enabled,
            stored_optimized_fields_zero,
            hk.optimized_return_c == radiator.return_temperature_optimized_c,
        );
        let optimized_mass_exact = optimized_comparison(
            enabled,
            stored_optimized_fields_zero,
            hk.optimized_mass_flow_kg_h == radiator.mass_flow_optimized_kg_h,
        );
        let collection_exact = collection.entries.len() == 1
            && collection.heating_count == 1
            && collection.first_valid_heating == 0
            && collection.scalar_heating_exponent_last == row.heating_exponent
            && collection.scalar_second_exponent_last == 0.0
            && item.second_reference_output_w == 0.0
            && item.second_base_output_w == 0.0;
        let lmtd_exact = enabled.then(|| {
            hk.mean_temperature_difference_k.to_bits()
                == item.mean_temperature_difference_heating_k.to_bits()
        });
        let record_exact = base_exact
            && collection_exact
            && if enabled {
                optimized_return_exact == Some(true)
                    && optimized_mass_exact == Some(true)
                    && lmtd_exact == Some(true)
            } else {
                stored_optimized_fields_zero
            };
        if enabled {
            *optimized_cases += 1;
        }
        record_heating_differences(
            mismatches,
            radiator,
            hk,
            enabled,
            base_exact,
            optimized_return_exact,
            optimized_mass_exact,
        );
        let internal = [
            (collection_exact, "Kollektionsmetadaten weichen ab"),
            (lmtd_exact != Some(false), "LMTD weicht ab"),
        ];
        for (_, text) in internal.iter().filter(|(exact, _)| !exact) {
            mismatches.push(format!("{}: {text}", radiator.key));
        }
        if !enabled && !stored_optimized_fields_zero {
            mismatches.push(format!(
                "{}: FB7-Gate aus, aber gespeicherte Optimierungswerte sind nicht null",
                radiator.key
            ));
        }
        let optimized_return_value = enabled.then_some(hk.optimized_return_c);
        let optimized_mass_value = enabled.then_some(hk.optimized_mass_flow_kg_h);
        let optimized_lmtd_value = enabled.then_some(hk.mean_temperature_difference_k);
        diagnostics.push(serde_json::json!({
            "radiator_key": radiator.key,
            "room_index": room_index,
            "optimization_enabled": enabled,
            "optimized_comparison_skipped": !enabled,
            "stored_optimized_fields_zero": stored_optimized_fields_zero,
            "heating_count": collection.heating_count,
            "second_count": collection.second_count,
            "first_valid_heating": collection.first_valid_heating,
            "first_valid_second": collection.first_valid_second,
            "scalar_heating_exponent_last": collection.scalar_heating_exponent_last,
            "scalar_second_exponent_last": collection.scalar_second_exponent_last,
            "stored_output_w": radiator.output_w,
            "stored_optimized_return_c": radiator.return_temperature_optimized_c,
            "stored_optimized_mass_flow_kg_h": radiator.mass_flow_optimized_kg_h,
            "length_mm": radiator.length_mm,
            "height_mm": radiator.height_mm,
            "reference_output_w": item.reference_output_w,
            "second_reference_output_w": item.second_reference_output_w,
            "base_output_w": hk.base_output_w,
            "second_base_output_w": item.second_base_output_w,
            "optimized_return_c": optimized_return_value,
            "second_optimized_return_c": item.second_optimized_return_c,
            "mean_temperature_difference_k": optimized_lmtd_value,
            "optimized_mass_flow_kg_h": optimized_mass_value,
            "second_optimized_mass_flow_kg_h": item.second_optimized_mass_flow_kg_h,
            "second_lmtd_k": item.mean_temperature_difference_second_k,
            "limit_ok": hk.limit_ok,
            "limit_out_percent": hk.limit_out_percent,
            "linear_difference": hk.linear_difference,
            "ratio_ok": hk.ratio_ok,
            "ratio_out_percent": hk.ratio_out_percent,
            "base_exact": base_exact,
            "optimized_return_exact": optimized_return_exact,
            "optimized_mass_exact": optimized_mass_exact,
            "collection_exact": collection_exact,
            "lmtd_exact": lmtd_exact,
            "record_exact": record_exact,
        }));
    };
    Ok(())
}

fn optimized_comparison(enabled: bool, zeroed: bool, matches: bool) -> Option<bool> {
    if enabled {
        Some(matches)
    } else if zeroed {
        None
    } else {
        Some(false)
    }
}

fn room_output_share(
    loaded: &Project,
    radiator: &danbasic8::model::Radiator,
    room_index: usize,
    room: &Room,
) -> f64 {
    let total_output = radiator_output_sum_w(loaded, room_index);

    if total_output > 0.0 {
        room.radiator_load_w() * radiator.output_w / total_output
    } else {
        0.0
    }
}

fn record_heating_differences(
    mismatches: &mut Vec<String>,
    radiator: &danbasic8::model::Radiator,
    hk: danbasic8::hk_collection::H1024HkNachrechnenResult,
    enabled: bool,
    base_exact: bool,
    optimized_return_exact: Option<bool>,
    optimized_mass_exact: Option<bool>,
) {
    if !base_exact {
        mismatches.push(format!(
            "{}: Basis gespeichert {} berechnet {}",
            radiator.key, radiator.output_w, hk.base_output_w
        ));
    }
    if enabled && optimized_return_exact == Some(false) {
        mismatches.push(format!(
            "{}: optimierter Rücklauf gespeichert {} berechnet {} (Gate {})",
            radiator.key, radiator.return_temperature_optimized_c, hk.optimized_return_c, enabled
        ));
    }
    if enabled && optimized_mass_exact == Some(false) {
        mismatches.push(format!(
            "{}: optimierte Masse gespeichert {} berechnet {} (Gate {})",
            radiator.key, radiator.mass_flow_optimized_kg_h, hk.optimized_mass_flow_kg_h, enabled
        ));
    }
}

fn print_strand_results(
    json: bool,
    loaded: Project,
    factor: f64,
    diagnostics: Vec<serde_json::Value>,
    mismatches: Vec<String>,
    absent: Vec<&str>,
    all_exact: bool,
) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema": "danbasic8.rebuild.strand-results.v1",
                "absent_tables": absent,
                "project": loaded.name,
                "weighting_factor": factor,
                "records": diagnostics.len(),
                "all_exact": all_exact,
                "mismatches": mismatches,
                "results": diagnostics,
            }))?
        );
    } else {
        println!("Projekt: {}", loaded.name);
        println!("Gewichtungsfaktor AGD[176]: {factor}");
        for table in &absent {
            println!("{table}: Tabelle fehlt, nicht geprüft");
        }
        for record in &diagnostics {
            println!(
                "{} {}: Druck {} / {} mbar; Verlust {} / {} mbar; Förderhöhe {} / {} m; Volumen {} / {} l/h ({})",
                record["table"].as_str().unwrap_or("?"),
                record["key"].as_str().unwrap_or("?"),
                record["stored_pressure_mbar"],
                record["expected_pressure_mbar"],
                record["stored_loss_mbar"],
                record["expected_loss_mbar"],
                record["stored_pump_head_m"],
                record["expected_pump_head_m"],
                record["stored_volume_flow_l_per_h"],
                record["expected_volume_flow_l_per_h"],
                if record["all_exact"] == true {
                    "exakt"
                } else {
                    "abweichend"
                }
            );
        }
        println!(
            "Strang-Identitäten ({} Records): {}",
            diagnostics.len(),
            if all_exact { "exakt" } else { "abweichend" }
        );
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
    }
    Ok(())
}

/// Kennung, JSON-Felder und Textzeile einer Durchflussregler-Auswertung.
fn evaluation_parts(
    evaluation: FlowControllerEvaluation,
) -> (&'static str, serde_json::Value, String) {
    match evaluation {
        FlowControllerEvaluation::AboveFirst => (
            "above_first",
            serde_json::json!({}),
            "AboveFirst (Originalfehler 0x5a0)".to_string(),
        ),
        FlowControllerEvaluation::UnchangedAboveLast => (
            "unchanged_above_last",
            serde_json::json!({}),
            "UnchangedAboveLast (toter Assembly-Zweig)".to_string(),
        ),
        FlowControllerEvaluation::Bracket { cur, next, result } => match result {
            FlowControllerBranchResult::BranchA(value) => {
                let text = format!(
                    "Bracket({cur},{next}) Branch A: Einstellung {} (\"{}\") · Stufe {} · Sollstrom {} m³/h · p6 {}",
                    value.setting,
                    value.formatted_setting,
                    value.step,
                    value.setpoint_m3h,
                    value.p6
                );
                (
                    "branch_a",
                    serde_json::json!({
                        "cur": cur,
                        "next": next,
                        "result": {
                            "setting": value.setting,
                            "formatted_setting": value.formatted_setting,
                            "step": value.step,
                            "setpoint_m3h": value.setpoint_m3h,
                            "local_71c": value.local_71c,
                            "dp": value.dp,
                            "p6": value.p6,
                        }
                    }),
                    text,
                )
            }
            FlowControllerBranchResult::BranchS(value) => {
                let text = format!(
                    "Bracket({cur},{next}) Branch S: Einstellung {} ({}) · Stufe {} · Sollstrom {} m³/h · dp {} · p6 {}",
                    value.setting,
                    value
                        .numeric_text
                        .as_deref()
                        .unwrap_or("<Label-Text nicht portiert>"),
                    value.step,
                    value.setpoint_m3h,
                    value.dp,
                    value.p6
                );
                (
                    "branch_s",
                    serde_json::json!({
                        "cur": cur,
                        "next": next,
                        "result": {
                            "setting": value.setting,
                            "numeric_text": value.numeric_text,
                            "step": value.step,
                            "setpoint_m3h": value.setpoint_m3h,
                            "local_71c": value.local_71c,
                            "dp": value.dp,
                            "p6": value.p6,
                        }
                    }),
                    text,
                )
            }
        },
        FlowControllerEvaluation::Fallback { last, result } => {
            let text = format!(
                "FallbackLastRow({last}): Einstellung {} ({}) · Sollstrom {} m³/h · dp {} · p6 {}",
                result.setting,
                result
                    .numeric_text
                    .as_deref()
                    .unwrap_or("<Label-Text nicht portiert>"),
                result.setpoint_m3h,
                result.dp,
                result.p6
            );
            (
                "fallback_last_row",
                serde_json::json!({
                    "last": last,
                    "result": {
                        "setting": result.setting,
                        "numeric_text": result.numeric_text,
                        "setpoint_m3h": result.setpoint_m3h,
                        "local_71c": result.local_71c,
                        "dp": result.dp,
                        "p6": result.p6,
                    }
                }),
                text,
            )
        }
    }
}

/// Bauteile, die im Raum nicht aktiv sind, gehen nicht in die Heizlast ein.
fn warn_missing_component(room: &Room, slot: usize, item: &str) {
    if !room.component_present[slot] {
        println!(
            "Achtung: {item} hat keine Wirkung. {} ist in Raum {} nicht vorhanden.",
            danbasic8::model::COMPONENT_NAMES_DE[slot],
            room.room_no
        );
    }
}

/// Heizkörper, Ventile und Stränge rechnet dieses Programm beim Bearbeiten nicht nach.
fn print_stale_notes(project: &Project, before: &[String], room: Option<usize>) {
    let count = project
        .radiators
        .iter()
        .filter(|r| room.is_none() || r.room_index == room)
        .count();
    if count > 0 {
        println!(
            "Achtung: Für {count} Heizkörper bleiben Faktor, optimierter Massenstrom, Rücklauf und Voreinstellung auf dem alten Stand. Projekt in DanBasic neu durchrechnen."
        );
    }
    let affected: Vec<_> = before
        .iter()
        .filter(|key| room.is_none_or(|i| project.rooms[i].key == **key))
        .cloned()
        .collect();
    if !affected.is_empty() {
        println!(
            "Achtung: Schon vor der Änderung wich die gespeicherte Heizlast ab bei {}. Die Differenz enthält diese Abweichung.",
            affected.join(", ")
        );
    }
}

/// Prüfungen ohne einen einzigen Vergleich dürfen nicht als bestanden gelten.
fn require_records(require_exact: bool, compared: usize) -> Result<()> {
    if require_exact && compared == 0 {
        bail!("kein Heizkörperdatensatz verglichen");
    }
    if compared == 0 {
        eprintln!("Hinweis: kein Heizkörperdatensatz verglichen, das Ergebnis belegt nichts.");
    }
    Ok(())
}

fn parse_indexed(text: &str, option: &str, minimum: usize, maximum: usize) -> Result<(usize, f64)> {
    let (index_text, value_text) = text
        .split_once('=')
        .with_context(|| format!("{option}: erwartet INDEX=VALUE, erhalten {text:?}"))?;
    let index: usize = index_text
        .parse()
        .with_context(|| format!("{option}: ungültiger Index in {text:?}"))?;
    if !(minimum..=maximum).contains(&index) {
        bail!("{option}: Index {index} liegt nicht in {minimum}..={maximum}");
    }
    let value: f64 = value_text
        .parse()
        .with_context(|| format!("{option}: ungültiger Wert in {text:?}"))?;
    Ok((index, value))
}

fn parse_tag_hex_bytes(tag_hex: &str) -> Result<Vec<u8>> {
    let cleaned: String = tag_hex
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if cleaned.len() < 96 || !cleaned.len().is_multiple_of(2) {
        bail!("--tag-hex braucht mindestens 48 Bytes (96 Hex-Zeichen) in gerader Anzahl");
    }
    if !cleaned
        .chars()
        .all(|character| character.is_ascii_hexdigit())
    {
        bail!("ungültiges Hex-Zeichen in --tag-hex");
    }
    let chars: Vec<char> = cleaned.chars().collect();
    let mut bytes = Vec::with_capacity(chars.len() / 2);
    for index in (0..chars.len()).step_by(2) {
        let text: String = chars[index..index + 2].iter().collect();
        let byte = u8::from_str_radix(&text, 16)
            .with_context(|| format!("ungültiges Hex-Byte {text:?}"))?;
        bytes.push(byte);
    }
    Ok(bytes)
}

#[cfg(feature = "desktop")]
fn run_gui(project: Option<PathBuf>) -> Result<()> {
    let result = danbasic8::ui::run(project);
    #[cfg(windows)]
    if let Err(error) = &result {
        show_start_error(&format!("{error:#}"));
    }
    result
}

/// Das Fensterprogramm hat keine Konsole. Ohne diese Meldung bliebe ein
/// misslungener Start, etwa ohne OpenGL, unsichtbar.
#[cfg(all(feature = "desktop", windows))]
fn show_start_error(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: isize, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleWindow() -> isize;
    }
    const ICON_ERROR: u32 = 0x10;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (text, title) = (wide(text), wide("DBR"));
    // SAFETY: Beide Zeiger zeigen auf nullterminierte Puffer, die den Aufruf überleben.
    unsafe {
        if GetConsoleWindow() == 0 {
            MessageBoxW(0, text.as_ptr(), title.as_ptr(), ICON_ERROR);
        }
    }
}

#[cfg(not(feature = "desktop"))]
fn run_gui(_project: Option<PathBuf>) -> Result<()> {
    Err(anyhow::anyhow!(
        "diese Binärdatei wurde ohne Desktop-Feature gebaut; verfügbar sind summary, rooms, verify und export"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_file_argument_opens_the_window() {
        let given = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/sample1/ddb8.db3");
        assert_eq!(
            arguments(given(&["dbr", file])),
            given(&["dbr", "gui", file])
        );
        for untouched in [
            given(&["dbr"]),
            given(&["dbr", "summary"]),
            given(&["dbr", "summary", file]),
        ] {
            assert_eq!(arguments(untouched.clone()), untouched);
        }
    }

    #[test]
    fn dead_assembly_branch_is_named_without_numbers() {
        let (kind, fields, text) = evaluation_parts(FlowControllerEvaluation::UnchangedAboveLast);
        assert_eq!(kind, "unchanged_above_last");
        assert_eq!(fields, serde_json::json!({}));
        assert!(text.contains("toter Assembly-Zweig"));
    }
}

fn print_valve_rows(diagnostics: &[serde_json::Value]) {
    for record in diagnostics {
        let exact = record["kv_exact"].as_bool().unwrap_or(false)
            && record["control_deviation_exact"].as_bool().unwrap_or(false)
            && record["preset_exact"].as_bool().unwrap_or(false)
            && record["chain_exact"].as_bool().unwrap_or(false);
        println!(
            "{} {}: kv gespeichert {} berechnet {}; Regelabweichung {} / {}; Preset {} / {} ({})",
            record["radiator_key"].as_str().unwrap_or("?"),
            record["mode"].as_str().unwrap_or("?"),
            record["stored_kv"],
            record["computed_kv"],
            record["stored_control_deviation_k"],
            record["computed_control_deviation_k"],
            record["stored_preset_suffix"],
            record["computed_preset_suffix"],
            if exact { "exakt" } else { "abweichend" }
        );
    }
}
fn hk_catalog_row<'a>(
    catalog_rows: &'a [danbasic8::catalog::VdiRadiatorRow],
    radiator: &danbasic8::model::Radiator,
) -> Result<&'a danbasic8::catalog::VdiRadiatorRow> {
    let mut matching = catalog_rows
        .iter()
        .filter(|row| row.matches_radiator(radiator));
    let row = matching
        .next()
        .with_context(|| format!("{}: keine eindeutige DB8vdi-Katalogzeile", radiator.key))?;
    if matching.next().is_some() {
        bail!("{}: mehrdeutige DB8vdi-Katalogzeile", radiator.key);
    }
    Ok(row)
}

fn valve_catalog_row<'a>(
    catalog_rows: &'a [danbasic8::catalog::VdiRadiatorRow],
    radiator: &danbasic8::model::Radiator,
) -> Result<&'a danbasic8::catalog::VdiRadiatorRow> {
    let row = catalog_rows
        .iter()
        .find(|row| row.matches_radiator(radiator))
        .with_context(|| {
            format!(
                "{}: keine Katalogzeile für Gruppe {} / Typ {} / Höhe {} / Dicke {}",
                radiator.key,
                radiator.construction_group_code,
                radiator.construction_type_code,
                radiator.height_mm,
                radiator.thickness_mm
            )
        })?;
    let matching_rows = catalog_rows
        .iter()
        .filter(|candidate| candidate.matches_radiator(radiator))
        .count();
    if matching_rows != 1 {
        bail!(
            "{}: Katalogschlüssel liefert {} statt einer Zeile",
            radiator.key,
            matching_rows
        );
    }
    Ok(row)
}
