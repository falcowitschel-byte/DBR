//! Pure core of DB8 temperature optimization (`FUN_00458040`).
//!
//! The full UI/AGD/HK7/OB7/OKD orchestration is not wired. This module ports
//! the three phases, rollback flags, ±1e-8 `vergleiche` tolerance and the
//! phase-3 correction/stop state machine of `FUN_00458040`. It also models
//! the original's running HKD-output aggregate (`local_6fc`): all-HKD
//! recomputes add `new-old` for each radiator, the phase-2 `VL<=RL` exit can
//! therefore leave a stale sum, and one phase-3 correction branch recomputes
//! only the last HKD. The only stored scenario available is sample1
//! (`spread=8`, max on). A synthetic stale-sum vector follows the review's
//! derived path and ends54/54; the last-only update is unit-tested too.
//! Task-15 (`SUBAGENT_SMALL_DELTA_TRACE.md`) resolved `spread<=0`: the shipped
//! DB8 has no PART06_HEIZUNG script override, so FUN457320 uses normal a520
//! output (guard returns0W for flow-return<=1.9K) and additionally zeroes at
//! VL<=RL. With the real guard the kitchen/1200W/spread0 vector ends57/55,
//! not the review's unguarded54/54. Enabled spread0 is therefore evaluated
//! with the guarded model, not special-cased or rejected.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::catalog::VdiRadiatorRow;
use crate::model::{Project, Radiator};
use crate::radiator::{VdiRadiatorHeatingInput, vdi_radiator_heating_output_w};

/// AGD temperature-optimization controls: RL_min, spread, enabled, generator
/// kind and maximum-optimization flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemperatureSettings {
    pub min_return_temperature_c: f64,
    pub spread_k: f64,
    pub enabled: bool,
    pub generator_kind: u8,
    pub max_optimization: bool,
}

fn agd_f64(blob: &[u8], offset: usize) -> Result<f64> {
    let bytes: [u8; 8] = blob
        .get(offset..offset + 8)
        .with_context(|| format!("AGD record too short for double at {offset}"))?
        .try_into()
        .expect("slice length checked");
    Ok(f64::from_le_bytes(bytes))
}

/// Read AGD settings from a project database read-only.
pub fn load_temperature_settings(project_path: &Path) -> Result<TemperatureSettings> {
    if !project_path.is_file() {
        bail!("project database not found: {}", project_path.display());
    }
    let connection = crate::db::open_readonly(project_path)
        .with_context(|| format!("cannot open project read-only: {}", project_path.display()))?;
    let blob: Vec<u8> = connection
        .query_row(
            "SELECT DATEN FROM \"AGD\" ORDER BY KEY LIMIT 1",
            [],
            |row| row.get(0),
        )
        .context("AGD record missing")?;
    let enabled = *blob.get(0x17e).context("AGD too short for 0x17e")? != 0;
    let generator_kind = *blob.get(0x17f).context("AGD too short for 0x17f")?;
    let max_optimization = *blob.get(0x180).context("AGD too short for 0x180")? != 0;
    Ok(TemperatureSettings {
        min_return_temperature_c: agd_f64(&blob, 0xc0)?,
        spread_k: agd_f64(&blob, 0xc8)?,
        enabled,
        generator_kind,
        max_optimization,
    })
}

/// Sum of radiator heating outputs for a room at candidate temperatures,
/// using the actual selected catalog row and each radiator's real mode,
/// norm output, exponent and a350 correction fields. Missing catalog rows
/// produce `None`.
fn radiator_output_at(
    project: &Project,
    rows: &[VdiRadiatorRow],
    room_index: usize,
    radiator: &Radiator,
    flow_temperature_c: f64,
    return_temperature_c: f64,
) -> Option<f64> {
    let room = project.rooms.get(room_index)?;
    let mut matching = rows.iter().filter(|row| row.matches_radiator(radiator));
    let row = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
        mode: row.mode,
        norm_heat_output_w: row.norm_heat_output_w,
        heating_exponent: row.heating_exponent,
        length_mm: radiator.length_mm,
        section_length_mm: row.section_length_mm,
        differential_length_mm: row.differential_length_mm,
        blind_length_mm: row.blind_length_mm,
        blind_output_reduction_percent: row.blind_output_reduction_percent,
        flow_temperature_c,
        return_temperature_c,
        room_temperature_c: room.indoor_temperature_c,
        deduction_percent: 0.0,
    })
}

/// Sum of radiator heating outputs for a room at candidate temperatures,
/// using the actual selected catalog row and each radiator's real mode,
/// norm output, exponent and a350 correction fields. Missing catalog rows
/// produce `None`.
pub fn room_radiator_output_sum_at(
    project: &Project,
    rows: &[VdiRadiatorRow],
    room_index: usize,
    flow_temperature_c: f64,
    return_temperature_c: f64,
) -> Option<f64> {
    let mut sum = 0.0;
    for radiator in project.radiators_for_room(room_index) {
        sum += radiator_output_at(
            project,
            rows,
            room_index,
            radiator,
            flow_temperature_c,
            return_temperature_c,
        )?;
    }
    Some(sum)
}

/// Stateful candidate-output model matching `local_6fc` and the per-HKD
/// storage used by `FUN_00459370`/`FUN_00458040`.
pub trait TemperatureOutputModel {
    /// Recompute every HKD of the room at the candidate pair, adding each
    /// `new-old` delta to the running sum.
    fn recompute_all(&mut self, flow_temperature_c: f64, return_temperature_c: f64);
    /// Recompute only the last HKD in iteration order (phase-3 correction
    /// branch at0x458d68), adding its delta to the running sum.
    fn recompute_last(&mut self, flow_temperature_c: f64, return_temperature_c: f64);
    /// Current running aggregate (`local_6fc`), not a fresh stateless sum.
    fn running_sum(&self) -> f64;
}

/// Room-backed stateful model. `current_outputs` starts from stored HKD
/// `output_w` (as the original initializes its running sum from DB records);
/// the first all-HKD recompute applies per-radiator deltas to that sum.
pub struct RoomOutputModel<'a> {
    project: &'a Project,
    rows: &'a [VdiRadiatorRow],
    room_index: usize,
    radiators: Vec<&'a Radiator>,
    current_outputs: Vec<f64>,
    running_sum: f64,
}

impl<'a> RoomOutputModel<'a> {
    pub fn new(
        project: &'a Project,
        rows: &'a [VdiRadiatorRow],
        room_index: usize,
    ) -> Option<Self> {
        project.rooms.get(room_index)?;
        let radiators = project.radiators_for_room(room_index);
        let current_outputs: Vec<f64> = radiators.iter().map(|r| r.output_w).collect();
        let running_sum = current_outputs.iter().sum();
        Some(Self {
            project,
            rows,
            room_index,
            radiators,
            current_outputs,
            running_sum,
        })
    }

    fn recompute_one(&mut self, index: usize, flow: f64, return_temperature: f64) {
        let Some(new_output) = radiator_output_at(
            self.project,
            self.rows,
            self.room_index,
            self.radiators[index],
            flow,
            return_temperature,
        ) else {
            return;
        };
        self.running_sum += new_output - self.current_outputs[index];
        self.current_outputs[index] = new_output;
    }
}

impl TemperatureOutputModel for RoomOutputModel<'_> {
    fn recompute_all(&mut self, flow_temperature_c: f64, return_temperature_c: f64) {
        for index in 0..self.current_outputs.len() {
            self.recompute_one(index, flow_temperature_c, return_temperature_c);
        }
    }

    fn recompute_last(&mut self, flow_temperature_c: f64, return_temperature_c: f64) {
        if let Some(last) = self.current_outputs.len().checked_sub(1) {
            self.recompute_one(last, flow_temperature_c, return_temperature_c);
        }
    }

    fn running_sum(&self) -> f64 {
        self.running_sum
    }
}

/// Inputs recovered from AGD and the room's prior temperature pair.
#[derive(Clone, Copy, Debug)]
pub struct TemperatureOptimizationInput {
    pub enabled: bool,
    pub start_flow_temperature_c: f64,
    pub start_return_temperature_c: f64,
    pub min_return_temperature_c: f64,
    pub spread_k: f64,
    pub max_optimization: bool,
    pub heating_load_w: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemperatureOptimizationResult {
    pub flow_temperature_c: f64,
    pub return_temperature_c: f64,
    /// Number of candidate room-output callback evaluations made by this
    /// stateless port. It is not a promise of exact FUN_00459510 call counts
    /// (rollback recomputes can exist without a ratio call in the original).
    pub output_evaluations: usize,
}

/// DB8 `vergleiche`: equality band ±1e-8, otherwise sign of `a-b`.
fn db8_compare(a: f64, b: f64) -> i32 {
    if (a - b).abs() < 1.0e-8 {
        0
    } else if b > a {
        -1
    } else {
        1
    }
}

/// Recovered three-phase temperature search (`FUN_00458040`), including the
/// shared rollback flags, the correction/stop state machine of the
/// maximum-optimization phase and the running `local_6fc` HKD-output sum.
/// Candidate recomputes go through `model`: all radiators normally, or only
/// the last radiator in the one phase-3 correction branch that does so.
pub fn optimize_temperature<M: TemperatureOutputModel>(
    input: &TemperatureOptimizationInput,
    model: &mut M,
) -> TemperatureOptimizationResult {
    let flow = input.start_flow_temperature_c;
    let return_temperature = input.start_return_temperature_c;
    let recomputes = 0usize;
    if !input.enabled {
        return TemperatureOptimizationResult {
            flow_temperature_c: flow,
            return_temperature_c: return_temperature,
            output_evaluations: recomputes,
        };
    }
    let min_flow = input.min_return_temperature_c + input.spread_k;
    let ratio = |model: &M| {
        let outputs = model.running_sum();
        if input.heating_load_w.abs() < 1.0e-8 {
            0.0
        } else {
            outputs / input.heating_load_w
        }
    };

    // Phase 1 – lower RL. A failed candidate is rolled back and sets both
    // flags; the original then exits this phase rather than stopping the
    // whole search. On entry to phase2 bVar5 may therefore already be true.
    let phase1_failed = false;
    let phase_failed = false;
    let mut state = TemperatureSearch {
        flow,
        return_temperature,
        recomputes,
        phase1_failed,
        phase_failed,
    };
    state.search_return_bound(model, &ratio, input);

    // Phase 2 – lower VL toward RL_min+spread. It runs even after a phase1
    // rollback; only bVar6 is reset here, bVar5 is retained.
    state.phase_failed = false;
    state.search_flow_bound(model, &ratio, min_flow);

    // Phase 3 – "maximale Optimierung": max100 iterations unless disabled.
    // This mirrors the decompiled correction machine, including its
    // up/down probes after seeing a ratio below1 and the VL>=90, RL<=30 and
    // VL<=RL stop conditions.
    let max_iterations = if input.max_optimization { 100 } else { 0 };
    state.refine(model, &ratio, max_iterations);
    TemperatureOptimizationResult {
        flow_temperature_c: state.flow,
        return_temperature_c: state.return_temperature,
        output_evaluations: state.recomputes,
    }
}

struct TemperatureSearch {
    flow: f64,
    return_temperature: f64,
    recomputes: usize,
    phase1_failed: bool,
    phase_failed: bool,
}
impl TemperatureSearch {
    fn search_return_bound<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        input: &TemperatureOptimizationInput,
    ) {
        loop {
            if !self.adjust_return(model, ratio, input) {
                break;
            }
            if db8_compare(self.return_temperature, input.min_return_temperature_c) <= 0 {
                break;
            }
        }
    }
    fn adjust_return<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        input: &TemperatureOptimizationInput,
    ) -> bool {
        loop {
            // Beide Merker werden in dieser Phase nur gemeinsam gesetzt. Die
            // Abfrage des Originals auf „nur bVar5" greift deshalb hier nie.
            if !self.phase_failed {
                if db8_compare(
                    self.return_temperature - 1.0,
                    input.min_return_temperature_c,
                ) < 0
                {
                    return false;
                }
                self.return_temperature -= 1.0;
            }
            model.recompute_all(self.flow, self.return_temperature);
            self.recomputes += 1;
            let current_ratio = ratio(model);
            if self.phase_failed {
                return false;
            }
            if db8_compare(current_ratio, 1.0) >= 0 {
                break;
            }
            self.return_temperature += 1.0;
            self.phase_failed = true;
            self.phase1_failed = true;
        }
        true
    }
    fn search_flow_bound<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        min_flow: f64,
    ) {
        loop {
            if !self.adjust_flow(model, ratio, min_flow) {
                break;
            }
            if db8_compare(self.flow, min_flow) <= 0 {
                break;
            }
        }
    }
    fn adjust_flow<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        min_flow: f64,
    ) -> bool {
        loop {
            if !self.phase_failed {
                if db8_compare(self.flow - 1.0, min_flow) < 0 {
                    return false;
                }
                self.flow -= 1.0;
                if self.flow <= self.return_temperature {
                    return false;
                }
            }
            model.recompute_all(self.flow, self.return_temperature);
            self.recomputes += 1;
            let current_ratio = ratio(model);
            if self.phase_failed {
                return false;
            }
            if db8_compare(current_ratio, 1.0) >= 0 {
                break;
            }
            self.flow += 1.0;
            self.phase_failed = true;
            self.phase1_failed = true;
        }
        true
    }
    fn refine<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        max_iterations: usize,
    ) {
        self.phase_failed = false;
        let mut iteration = 0usize;
        while iteration < max_iterations && (!self.phase1_failed || self.phase_failed) {
            let previous_cmp = db8_compare(ratio(model), 1.0);
            if !self.advance(previous_cmp) {
                break;
            }
            model.recompute_all(self.flow, self.return_temperature);
            self.recomputes += 1;
            if self.phase_failed {
                break;
            }
            let current_cmp = db8_compare(ratio(model), 1.0);
            if !self.adjust(model, ratio, previous_cmp, current_cmp) {
                break;
            }
            iteration += 1;
        }
    }
    fn advance(&mut self, previous_cmp: i32) -> bool {
        if !self.phase_failed {
            if previous_cmp < 0 {
                self.flow += 1.0;
                self.return_temperature += 1.0;
            } else {
                self.flow -= 1.0;
                self.return_temperature -= 1.0;
            }
            if self.return_temperature <= 0.0 || self.flow <= self.return_temperature {
                return false;
            }
        }
        true
    }
    fn adjust<M: TemperatureOutputModel>(
        &mut self,
        model: &mut M,
        ratio: &impl Fn(&M) -> f64,
        previous_cmp: i32,
        current_cmp: i32,
    ) -> bool {
        if previous_cmp < 0 {
            if current_cmp < 0 {
                if db8_compare(self.flow, 90.0) >= 0 {
                    return false;
                }
            } else {
                self.flow += 1.0;
                self.return_temperature += 1.0;
                model.recompute_last(self.flow, self.return_temperature);
                self.recomputes += 1;
                let after_increase = db8_compare(ratio(model), 1.0);
                if after_increase >= 0 {
                    return false;
                }
                self.flow -= 1.0;
                self.return_temperature -= 1.0;
            }
        } else if current_cmp < 0 {
            self.flow += 1.0;
            self.return_temperature += 1.0;
            self.phase_failed = true;
            self.phase1_failed = true;
        } else if db8_compare(self.return_temperature, 30.0) <= 0 {
            return false;
        }
        true
    }
}
fn record_active_pair(
    stored: &mut Option<(f64, f64)>,
    active_pair: (f64, f64),
    uniform: &mut bool,
) {
    match *stored {
        None => *stored = Some(active_pair),
        Some(pair) if pair != active_pair => *uniform = false,
        _ => {}
    }
}
/// Per-room result of evaluating the temperature optimizer against stored
/// prior/active FB7 pairs. Shared by the CLI report and the GUI section.
#[derive(Clone, Debug, PartialEq)]
pub struct TemperatureRoomEvaluation {
    pub room_index: usize,
    pub room_key: String,
    pub room_code: String,
    pub room_name: String,
    pub heating_load_w: f64,
    pub starting_prior_flow_temperature_c: f64,
    pub starting_prior_return_temperature_c: f64,
    pub computed_individual_flow_temperature_c: f64,
    pub computed_individual_return_temperature_c: f64,
    pub stored_active_flow_temperature_c: f64,
    pub stored_active_return_temperature_c: f64,
    pub matches_stored_active: bool,
    pub matches_prior: bool,
    pub output_evaluations: usize,
    pub ratio_at_stored_active: Option<f64>,
}

/// Whole-project temperature evaluation and its found/verified semantics.
#[derive(Clone, Debug, PartialEq)]
pub struct TemperatureProjectEvaluation {
    pub rooms: Vec<TemperatureRoomEvaluation>,
    pub stored_active_pair: Option<(f64, f64)>,
    pub stored_active_pair_uniform: bool,
    pub matching_individual_room_count: usize,
    pub all_individual_match_stored: bool,
    pub globally_applicable: bool,
    pub mismatches: Vec<String>,
}

/// Evaluate every room's individual optimizer result, compare with stored
/// active/prior pairs and apply the documented verification semantics.
///
/// Enabled `spread<=0` is evaluated with the same guarded a520 output path:
/// task-15 showed the shipped DB8 has no `PART06_HEIZUNG` script override and
/// `FUN_00457320` additionally zeroes output when `VL<=RL`. Thus the derived
/// kitchen/1200W/spread0 vector ends57/55 (not an unguarded54/54). When
/// enabled, `globally_applicable` means stored active pairs are uniform and at
/// least one room's optimum equals that pair (the original globalizes one
/// critical room). With optimization disabled it means every room's computed
/// prior pair equals the stored active pair.
pub fn evaluate_temperature_project(
    project: &Project,
    rows: &[VdiRadiatorRow],
    settings: TemperatureSettings,
) -> Result<TemperatureProjectEvaluation> {
    let mut rooms = Vec::new();
    let mut mismatches = Vec::new();
    let mut stored_active_pair: Option<(f64, f64)> = None;
    let mut stored_active_pair_uniform = true;
    let mut matching_individual_room_count = 0usize;
    let mut critical_flow = f64::NEG_INFINITY;
    let mut critical_room = String::new();
    for (room_index, room) in project.rooms.iter().enumerate() {
        let start_flow = room.max_supply_temperature_c;
        let start_return = room.max_return_temperature_c;
        let Some(_) =
            room_radiator_output_sum_at(project, rows, room_index, start_flow, start_return)
        else {
            bail!(
                "{}: Katalogzeile für mindestens einen Heizkörper fehlt; Temperaturoptimierung nicht berechenbar",
                room.key
            );
        };
        let mut model = RoomOutputModel::new(project, rows, room_index)
            .ok_or_else(|| anyhow::anyhow!("{}: Raum nicht auflösbar", room.key))?;
        let input = TemperatureOptimizationInput {
            enabled: settings.enabled,
            start_flow_temperature_c: start_flow,
            start_return_temperature_c: start_return,
            min_return_temperature_c: settings.min_return_temperature_c,
            spread_k: settings.spread_k,
            max_optimization: settings.max_optimization,
            heating_load_w: room.radiator_load_w(),
        };
        let result = optimize_temperature(&input, &mut model);
        let stored_active = (room.supply_temperature_c, room.return_temperature_c);
        record_active_pair(
            &mut stored_active_pair,
            stored_active,
            &mut stored_active_pair_uniform,
        );
        let prior = (start_flow, start_return);
        // Räume ohne Heizkörper liefern immer das Vorher-Paar und belegen nichts.
        let has_radiators = !project.radiators_for_room(room_index).is_empty();
        if has_radiators && result.flow_temperature_c > critical_flow + 1.0e-8 {
            critical_flow = result.flow_temperature_c;
            critical_room = room.key.clone();
        }
        let matches_prior = (result.flow_temperature_c, result.return_temperature_c) == prior;
        let matches_stored_active =
            (result.flow_temperature_c, result.return_temperature_c) == stored_active;
        if matches_stored_active && (has_radiators || !settings.enabled) {
            matching_individual_room_count += 1;
        }
        let ratio_at_stored_active = room_radiator_output_sum_at(
            project,
            rows,
            room_index,
            stored_active.0,
            stored_active.1,
        )
        .filter(|_| room.radiator_load_w() > 0.0)
        .map(|outputs| outputs / room.radiator_load_w());
        if !settings.enabled && (!matches_prior || stored_active != prior) {
            mismatches.push(format!(
                "{}: deaktiviert, gespeichert aktiv {}/{} statt vorher {}/{}",
                room.key, stored_active.0, stored_active.1, prior.0, prior.1
            ));
        }
        rooms.push(TemperatureRoomEvaluation {
            room_index,
            room_key: room.key.clone(),
            room_code: room.code.clone(),
            room_name: room.name.clone(),
            heating_load_w: room.radiator_load_w(),
            starting_prior_flow_temperature_c: start_flow,
            starting_prior_return_temperature_c: start_return,
            computed_individual_flow_temperature_c: result.flow_temperature_c,
            computed_individual_return_temperature_c: result.return_temperature_c,
            stored_active_flow_temperature_c: stored_active.0,
            stored_active_return_temperature_c: stored_active.1,
            matches_stored_active,
            matches_prior,
            output_evaluations: result.output_evaluations,
            ratio_at_stored_active,
        });
    }
    check_individual_matches(
        settings,
        &mut mismatches,
        stored_active_pair_uniform,
        matching_individual_room_count,
    );
    if settings.enabled
        && let Some((flow, _)) = stored_active_pair
        && critical_flow > flow + 1.0e-8
    {
        mismatches.push(format!(
            "{critical_room}: benötigt {critical_flow} °C Vorlauf, gespeichert sind {flow} °C für alle Räume"
        ));
    }
    let globally_applicable = mismatches.is_empty();
    let all_individual_match_stored = matching_individual_room_count == rooms.len();
    Ok(TemperatureProjectEvaluation {
        rooms,
        stored_active_pair,
        stored_active_pair_uniform,
        matching_individual_room_count,
        all_individual_match_stored,
        globally_applicable,
        mismatches,
    })
}

fn check_individual_matches(
    settings: TemperatureSettings,
    mismatches: &mut Vec<String>,
    stored_active_pair_uniform: bool,
    matching_individual_room_count: usize,
) {
    if settings.enabled && (!stored_active_pair_uniform || matching_individual_room_count == 0) {
        mismatches.push(format!(
            "Temperaturoptimierung aktiv: aktive Paare einheitlich={stored_active_pair_uniform}, passende Einzelraum-Optima={matching_individual_room_count}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_vdi_radiator_rows;
    use crate::load_project;
    use std::path::PathBuf;

    fn room_outputs(
        project: &crate::model::Project,
        rows: &[crate::catalog::VdiRadiatorRow],
        room_index: usize,
        flow: f64,
        return_temperature: f64,
    ) -> f64 {
        room_radiator_output_sum_at(project, rows, room_index, flow, return_temperature)
            .expect("room outputs")
    }

    struct FormulaModel<F: FnMut(f64, f64) -> f64> {
        evaluate: F,
        current: f64,
        sum: f64,
        all_recomputes: usize,
        last_recomputes: usize,
    }

    impl<F: FnMut(f64, f64) -> f64> FormulaModel<F> {
        fn new(start_flow: f64, start_return: f64, mut evaluate: F) -> Self {
            let current = evaluate(start_flow, start_return);
            Self {
                evaluate,
                current,
                sum: current,
                all_recomputes: 0,
                last_recomputes: 0,
            }
        }
    }

    impl<F: FnMut(f64, f64) -> f64> TemperatureOutputModel for FormulaModel<F> {
        fn recompute_all(&mut self, flow_temperature_c: f64, return_temperature_c: f64) {
            let new_output = (self.evaluate)(flow_temperature_c, return_temperature_c);
            self.sum += new_output - self.current;
            self.current = new_output;
            self.all_recomputes += 1;
        }

        fn recompute_last(&mut self, flow_temperature_c: f64, return_temperature_c: f64) {
            // One-output synthetic model: updating the last HKD is the same
            // as updating all, but counted separately.
            let new_output = (self.evaluate)(flow_temperature_c, return_temperature_c);
            self.sum += new_output - self.current;
            self.current = new_output;
            self.last_recomputes += 1;
        }

        fn running_sum(&self) -> f64 {
            self.sum
        }
    }

    #[test]
    fn temperature_optimization_reproduces_sample1_global_scenario() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let project = load_project(root.join("sample1/ddb8.db3")).unwrap();
        let rows = load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let kitchen_index = project
            .rooms
            .iter()
            .position(|room| room.name == "Küche")
            .expect("kitchen room");
        let kitchen = &project.rooms[kitchen_index];
        let input = TemperatureOptimizationInput {
            enabled: true,
            start_flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            min_return_temperature_c: 55.0,
            spread_k: 8.0,
            max_optimization: true,
            heating_load_w: kitchen.heating_load_w,
        };
        let mut model = RoomOutputModel::new(&project, &rows, kitchen_index).unwrap();
        let result = optimize_temperature(&input, &mut model);
        assert_eq!(result.flow_temperature_c, 56.0);
        assert_eq!(result.return_temperature_c, 48.0);
        // At 56/48 stored heating outputs sum to the HKD sum; the next joint
        // step55/47 must fail for the tightest room.
        let good = room_outputs(&project, &rows, kitchen_index, 56.0, 48.0);
        let bad = room_outputs(&project, &rows, kitchen_index, 55.0, 47.0);
        assert!(good >= kitchen.heating_load_w);
        assert!(bad / kitchen.heating_load_w < 1.0);
        assert!((bad / kitchen.heating_load_w - 0.9839).abs() < 1.0e-4);
        // Report's other derived single-room optima confirm phase-3 bounds.
        for (name, expected_flow, expected_return) in [
            ("Hobbyraum", 51.0, 43.0),
            ("Flur (innerhalb Nutzungseinheit)", 46.0, 38.0),
        ] {
            let index = project
                .rooms
                .iter()
                .position(|room| room.name == name)
                .expect("room");
            let room = &project.rooms[index];
            let mut model = RoomOutputModel::new(&project, &rows, index).unwrap();
            let result = optimize_temperature(
                &TemperatureOptimizationInput {
                    heating_load_w: room.heating_load_w,
                    ..input
                },
                &mut model,
            );
            assert_eq!(result.flow_temperature_c, expected_flow, "{name}");
            assert_eq!(result.return_temperature_c, expected_return, "{name}");
        }
        // All sample1 rooms' stored active pair is the globally applied56/48.
        assert!(project.rooms.iter().all(|room| {
            room.supply_temperature_c == 56.0 && room.return_temperature_c == 48.0
        }));
    }

    #[test]
    fn load_temperature_settings_matches_all_five_samples() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let expected = [
            (1, true, 4u8, 8.0, true),
            (2, false, 0, 15.0, false),
            (3, false, 0, 15.0, false),
            (4, false, 0, 15.0, false),
            (5, false, 0, 15.0, false),
        ];
        for (sample, enabled, generator, spread, max) in expected {
            let path = root.join(format!("sample{sample}/ddb8.db3"));
            let settings = load_temperature_settings(&path).unwrap();
            assert_eq!(settings.min_return_temperature_c, 55.0);
            assert_eq!(settings.spread_k, spread);
            assert_eq!(settings.enabled, enabled);
            assert_eq!(settings.generator_kind, generator);
            assert_eq!(settings.max_optimization, max);
            let project = load_project(&path).unwrap();
            if sample == 1 {
                assert!(project.rooms.iter().all(|room| {
                    room.supply_temperature_c == 56.0
                        && room.return_temperature_c == 48.0
                        && room.max_supply_temperature_c == 70.0
                        && room.max_return_temperature_c == 55.0
                }));
            } else {
                assert!(project.rooms.iter().all(|room| {
                    room.supply_temperature_c == 70.0
                        && room.return_temperature_c == 55.0
                        && room.max_supply_temperature_c == 70.0
                        && room.max_return_temperature_c == 55.0
                }));
            }
        }
    }

    #[test]
    fn disabled_temperature_optimization_leaves_start_pair_untouched() {
        let input = TemperatureOptimizationInput {
            enabled: false,
            start_flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            min_return_temperature_c: 55.0,
            spread_k: 8.0,
            max_optimization: false,
            heating_load_w: 1000.0,
        };
        // AGD[0x17e]==0 returns the start pair immediately; FUN_00459060 keeps
        // the stored active pair equal to the prior pair.
        let mut model = FormulaModel::new(70.0, 55.0, |_, _| 1000.0);
        let result = optimize_temperature(&input, &mut model);
        assert_eq!(result.flow_temperature_c, 70.0);
        assert_eq!(result.return_temperature_c, 55.0);
        assert_eq!(result.output_evaluations, 0);
        assert_eq!(model.all_recomputes + model.last_recomputes, 0);
    }

    #[test]
    fn phase1_rollback_does_not_skip_phase2_but_suppresses_max_phase() {
        let input = TemperatureOptimizationInput {
            enabled: true,
            start_flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            min_return_temperature_c: 55.0,
            spread_k: 8.0,
            max_optimization: true,
            heating_load_w: 900.0,
        };
        let mut model = FormulaModel::new(70.0, 55.0, |flow, return_temperature| {
            1000.0 + 100.0 * (flow - 70.0) - 1000.0 * (55.0 - return_temperature)
        });
        let result = optimize_temperature(&input, &mut model);
        // RL54 fails and rolls back to55. Phase2 still lowers VL to69; VL68
        // fails. bVar5 stays true, so the maximum phase is skipped even
        // though max_optimization is requested.
        assert_eq!(result.flow_temperature_c, 69.0);
        assert_eq!(result.return_temperature_c, 55.0);
    }

    #[test]
    fn spread_zero_stale_running_sum_returns_54_54_in_synthetic_model() {
        let input = TemperatureOptimizationInput {
            enabled: true,
            start_flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            min_return_temperature_c: 55.0,
            spread_k: 0.0,
            max_optimization: true,
            heating_load_w: 1200.0,
        };
        // Synthetic stale-sum vector with the same path as review F1:
        // at56/55 output is exactly load1200; phase2 then decrements VL to55
        // with RL55 and exits without recompute; local_6fc still1200, ratio1.
        // Phase3 decrements to54/54 and stops at VL<=RL.
        let mut model = FormulaModel::new(70.0, 55.0, |flow, return_temperature| {
            1200.0 + 10.0 * (flow - 56.0) + 20.0 * (return_temperature - 55.0)
        });
        let result = optimize_temperature(&input, &mut model);
        assert_eq!(result.flow_temperature_c, 54.0);
        assert_eq!(result.return_temperature_c, 54.0);
        assert_eq!(model.running_sum(), 1200.0);
    }

    #[test]
    fn real_small_delta_uses_a520_guard_and_returns_57_55() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let project = load_project(root.join("sample1/ddb8.db3")).unwrap();
        let rows = load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let kitchen_index = project
            .rooms
            .iter()
            .position(|room| room.name == "Küche")
            .expect("kitchen room");
        let input = TemperatureOptimizationInput {
            enabled: true,
            start_flow_temperature_c: 70.0,
            start_return_temperature_c: 55.0,
            min_return_temperature_c: 55.0,
            spread_k: 0.0,
            max_optimization: true,
            heating_load_w: 1200.0,
        };
        let mut model = RoomOutputModel::new(&project, &rows, kitchen_index).unwrap();
        let result = optimize_temperature(&input, &mut model);
        assert_eq!(result.flow_temperature_c, 57.0);
        assert_eq!(result.return_temperature_c, 55.0);
        assert_eq!(model.running_sum(), 1237.0);
        assert_eq!(
            room_outputs(&project, &rows, kitchen_index, 56.0, 55.0),
            0.0
        );
        assert_eq!(
            room_outputs(&project, &rows, kitchen_index, 55.0, 55.0),
            0.0
        );
    }

    #[test]
    fn recompute_last_updates_only_the_last_hkd_delta() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let project = load_project(root.join("sample1/ddb8.db3")).unwrap();
        let rows = load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let multi_room = project
            .rooms
            .iter()
            .enumerate()
            .find_map(|(index, _)| (project.radiators_for_room(index).len() > 1).then_some(index))
            .expect("multi-radiator room");
        let radiators = project.radiators_for_room(multi_room);
        let last_radiator = radiators[radiators.len() - 1];
        let mut model = RoomOutputModel::new(&project, &rows, multi_room).unwrap();
        model.recompute_all(70.0, 55.0);
        let sum_before = model.running_sum();
        let last_before = *model.current_outputs.last().unwrap();
        let new_last =
            radiator_output_at(&project, &rows, multi_room, last_radiator, 70.0, 56.0).unwrap();
        model.recompute_last(70.0, 56.0);
        let total_at_70_56 =
            room_radiator_output_sum_at(&project, &rows, multi_room, 70.0, 56.0).unwrap();
        let expected_sum = sum_before + new_last - last_before;
        assert!((model.running_sum() - expected_sum).abs() < 1.0e-9);
        assert_ne!(model.running_sum(), total_at_70_56);
    }

    #[test]
    fn shared_project_evaluation_covers_all_samples_and_rejects_spread_zero() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let rows = load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let sample1_path = root.join("sample1/ddb8.db3");
        let project1 = load_project(&sample1_path).unwrap();
        let settings1 = load_temperature_settings(&sample1_path).unwrap();
        let batch1 = evaluate_temperature_project(&project1, &rows, settings1).unwrap();
        assert_eq!(batch1.rooms.len(), 11);
        assert_eq!(batch1.matching_individual_room_count, 1);
        assert!(!batch1.all_individual_match_stored);
        assert!(batch1.globally_applicable);
        assert!(batch1.stored_active_pair_uniform);
        assert_eq!(batch1.stored_active_pair, Some((56.0, 48.0)));
        assert!(batch1.mismatches.is_empty());
        let kitchen = batch1
            .rooms
            .iter()
            .find(|room| room.room_name == "Küche")
            .unwrap();
        assert_eq!(kitchen.computed_individual_flow_temperature_c, 56.0);
        assert_eq!(kitchen.computed_individual_return_temperature_c, 48.0);
        assert!(kitchen.matches_stored_active);
        assert!((kitchen.ratio_at_stored_active.unwrap() - 1.0280383).abs() < 1.0e-6);
        let hobby = batch1
            .rooms
            .iter()
            .find(|room| room.room_name == "Hobbyraum")
            .unwrap();
        assert_eq!(hobby.computed_individual_flow_temperature_c, 51.0);
        assert_eq!(hobby.computed_individual_return_temperature_c, 43.0);
        for sample in 2..=5 {
            let path = root.join(format!("sample{sample}/ddb8.db3"));
            let project = load_project(&path).unwrap();
            let settings = load_temperature_settings(&path).unwrap();
            let batch = evaluate_temperature_project(&project, &rows, settings).unwrap();
            assert_eq!(batch.rooms.len(), 11);
            assert_eq!(batch.matching_individual_room_count, 11);
            assert!(batch.all_individual_match_stored);
            assert!(batch.globally_applicable);
            assert!(batch.mismatches.is_empty());
            assert!(batch.rooms.iter().all(|room| {
                room.computed_individual_flow_temperature_c == 70.0
                    && room.computed_individual_return_temperature_c == 55.0
                    && room.matches_prior
            }));
        }
        let zero_spread = TemperatureSettings {
            spread_k: 0.0,
            ..settings1
        };
        // Task-15 derivation with the real guard: phase2 fails at56/55 (0W),
        // rolls back to57/55, and persistent flags suppress phase3.
        let zero_batch = evaluate_temperature_project(&project1, &rows, zero_spread).unwrap();
        let kitchen_zero = zero_batch
            .rooms
            .iter()
            .find(|room| room.room_name == "Küche")
            .unwrap();
        assert_eq!(kitchen_zero.computed_individual_flow_temperature_c, 57.0);
        assert_eq!(kitchen_zero.computed_individual_return_temperature_c, 55.0);
        assert!(!kitchen_zero.matches_stored_active);
        assert!(!zero_batch.globally_applicable);
        assert!(!zero_batch.mismatches.is_empty());
    }

    #[test]
    fn covered_load_after_heating_up_recomputes_only_the_last_radiator() {
        // 10 W je Grad Vorlauf, 450 W Last: gedeckt ab 45 °C, danach ein Zusatzschritt.
        let input = TemperatureOptimizationInput {
            enabled: true,
            start_flow_temperature_c: 40.0,
            start_return_temperature_c: 30.0,
            min_return_temperature_c: 30.0,
            spread_k: 10.0,
            max_optimization: true,
            heating_load_w: 450.0,
        };
        let mut model = FormulaModel::new(40.0, 30.0, |flow, _| flow * 10.0);
        let result = optimize_temperature(&input, &mut model);
        assert_eq!(result.flow_temperature_c, 46.0);
        assert_eq!(result.return_temperature_c, 36.0);
        assert_eq!((model.all_recomputes, model.last_recomputes), (5, 1));
        assert_eq!(result.output_evaluations, 6);
        assert_eq!(model.running_sum(), 460.0);
    }
}
