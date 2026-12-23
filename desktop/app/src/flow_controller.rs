//! Pure Branch-A/Branch-S flow-controller cores from `FUN_0045e220` /
//! `FUN_0045fa30` (`0x45e220`, `0x45fa30`): AB-QM/AB-PM style families with
//! `A_hi != 0` (including the internal `x=-1` sentinel path), plus the
//! caller-level in-bracket Branch-S path when `A_hi≈0` or both x values≈0.
//!
//! Inputs come from the V44D bracket selected by `FUN_0045e220`: `cur` is the
//! higher-flow row `(q_hi,x_hi,a_hi,y_hi)`, `next` the lower row
//! `(q_lo,x_lo,y_lo)`. `q_m3h = V_lh * 0.001` is the internal flow already in
//! m³/h. `setting` is written as `"%.2f"` to `EID+0x10f` (flow-controller
//! setting percent, later read by `FUN_00460890`); `setpoint_m3h` goes to
//! `*param_7` and is discarded by the caller. Branch-A `p6` uses the observed
//! `Kvs≈0` data class (`dp=0`); Branch-S computes the bug-faithful original
//! `dp` from `Kvs`/`rho`.
//!
//! This is only the pure arithmetic core. `FUN_0045e220` itself is stateful
//! (`holeVent`, CDao V44D search, formatting, error codes) and is not ported.
//! No EID rows or runtime oracle exist; vectors in the golden fixture are
//! derived statically from the task-33 report. Not pump sizing.

use crate::einrohr::pressure_loss_460720;
use crate::radiator::{h1024_gleich, h1024_sc_durch};
use anyhow::{Context, Result, ensure};

use std::path::Path;

/// Result of the pure Branch-A flow-controller step.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowSettingBranchA {
    /// Setting percent whose `"%.2f"` representation is written to `EID+0x10f`.
    pub setting: f64,
    /// Original-boundary formatting (`"%.2f"`) of `setting`.
    pub formatted_setting: String,
    /// Quantization step `fl = scFloor(m,0)`.
    pub step: f64,
    /// Setpoint flow `q_hi - fl*dq` written to `*param_7` (caller discards it).
    pub setpoint_m3h: f64,
    /// Raw `local_71c` contribution; Branch A has `dp=0`, so `p6=local_71c`.
    pub local_71c: f64,
    /// `dp` under the observed data assumption: all 321 known Branch-A families
    /// have `Kvs≈0`, so protected division yields zero. This field is not
    /// computed for arbitrary `Kvs≠0` inputs (`Kvs`/`rho` are not inputs).
    pub dp: f64,
    /// Record value `EID+0x88` (`local_71c + dp`), valid for the observed
    /// `Kvs≈0` Branch-A families only.
    pub p6: f64,
}

impl FlowSettingBranchA {
    /// All numeric output fields must be finite; CLI probes reject otherwise.
    pub fn is_finite(&self) -> bool {
        [
            self.setting,
            self.step,
            self.setpoint_m3h,
            self.local_71c,
            self.dp,
            self.p6,
        ]
        .iter()
        .all(|value| value.is_finite())
    }
}

/// Recovered Branch-A inputs in original calling order: internal flow plus the
/// higher (`cur`) and lower (`next`) V44D bracket rows. `a_lo` is not read by
/// the original Branch-A arithmetic and therefore not part of this struct.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowSettingBranchAInput {
    pub q_m3h: f64,
    pub q_hi: f64,
    pub x_hi: f64,
    pub a_hi: f64,
    pub y_hi: f64,
    pub q_lo: f64,
    pub x_lo: f64,
    pub y_lo: f64,
}

/// SCVAQP24 `scFloor(x,0)` as recovered in task-33/task-34: six-decimal
/// rounding first (`floor(v*1e6 + 0.5)/1e6`), then floor, then the zero-digit
/// rounding step `floor(floored + 0.5)` (not a second `round6`, which would
/// lose precision above 2^52). This is deliberately not plain `f64::floor`:
/// for `m=0.9999999999999983` the original returns `1.0` (S5), while naive
/// floor would return `0.0`.
pub fn sc_floor_zero(value: f64) -> f64 {
    fn round_six(value: f64) -> f64 {
        (value * 1_000_000.0 + 0.5).floor() / 1_000_000.0
    }
    let rounded = round_six(value);
    (rounded.floor() + 0.5).floor()
}

fn sc_compare(a: f64, b: f64) -> i8 {
    if h1024_gleich(a, b) {
        0
    } else if a < b {
        -1
    } else {
        1
    }
}

/// `scInterpolWert` ab `xlo = 0`. Beide Aufrufer übergeben ein `xhi` ungleich
/// null, der Mittelwertzweig des Originals für `xhi ≈ xlo` kommt nicht vor.
fn sc_interpol(x: f64, ylo: f64, xhi: f64, yhi: f64) -> f64 {
    ylo + x * (yhi - ylo) / xhi
}

/// Pure Branch-A flow-controller setting step (`FUN_0045fa30` called from
/// `FUN_0045e220` with `mode=0`).
///
/// Preconditions checked: all inputs finite, `a_hi` non-zero, at least one of
/// `x_hi/x_lo` non-zero, and `q_lo <= q_m3h <= q_hi` under the recovered
/// `1e-8` comparison. If either `x` endpoint is the `-1.0` sentinel,
/// `FUN_0045fa30` itself switches to the sentinel arithmetic
/// (`A_eff=1,L=1,setting=fl`), which is modelled here inside Branch A; such
/// rows are not a caller-level Branch-S dispatch. Outside
/// these Branch-A conditions the caller searches,
/// falls back to the last row, or takes Branch S/error paths; this pure core
/// returns `None` instead of guessing. `dp`/`p6` are valid only under the
/// observed Branch-A family assumption `Kvs≈0`; no `Kvs`/`rho` inputs exist.
pub fn flow_setting_branch_a_45e220(input: FlowSettingBranchAInput) -> Option<FlowSettingBranchA> {
    let FlowSettingBranchAInput {
        q_m3h,
        q_hi,
        x_hi,
        a_hi,
        y_hi,
        q_lo,
        x_lo,
        y_lo,
    } = input;
    if [q_m3h, q_hi, x_hi, a_hi, y_hi, q_lo, x_lo, y_lo]
        .iter()
        .any(|value| !value.is_finite())
        || h1024_gleich(a_hi, 0.0)
        || (h1024_gleich(x_hi, 0.0) && h1024_gleich(x_lo, 0.0))
        || sc_compare(q_m3h, q_lo) < 0
        || sc_compare(q_hi, q_m3h) < 0
    {
        return None;
    }

    let sentinel = h1024_gleich(x_hi, -1.0) || h1024_gleich(x_lo, -1.0);
    let a_eff = if sentinel { 1.0 } else { a_hi };
    let dq = if sentinel {
        h1024_sc_durch(q_hi - q_lo, 1.0)
    } else {
        let length = h1024_sc_durch((x_hi - x_lo).abs(), a_hi);
        h1024_sc_durch(q_hi - q_lo, length)
    };
    let mut m = h1024_sc_durch(q_hi - q_m3h, dq);
    let clamp_limit = if sentinel {
        1.0
    } else {
        h1024_sc_durch((x_hi - x_lo).abs(), a_hi)
    };
    if sc_compare(clamp_limit, m) < 0 {
        m = clamp_limit;
    }
    let step = sc_floor_zero(m);
    let setting = interpolate_setting(x_hi, a_hi, x_lo, sentinel, step);
    let setpoint_m3h = q_hi - step * dq;
    let local_71c = if !h1024_gleich(y_hi, 0.0) && !h1024_gleich(y_lo, 0.0) {
        sc_interpol(step, y_hi, a_eff, y_lo)
    } else {
        y_hi
    };
    Some(FlowSettingBranchA {
        setting,
        formatted_setting: format!("{setting:.2}"),
        step,
        setpoint_m3h,
        local_71c,
        dp: 0.0,
        p6: local_71c,
    })
}

fn interpolate_setting(x_hi: f64, a_hi: f64, x_lo: f64, sentinel: bool, step: f64) -> f64 {
    if sentinel {
        step
    } else {
        let out_x = step * a_hi;
        if sc_compare(x_hi, x_lo) > 0 {
            x_hi - out_x
        } else {
            x_hi + out_x
        }
    }
}

/// Inputs for the pure Branch-S flow-controller bracket step (`FUN_0045e220`
/// caller dispatch when `A_hi≈0` or both row x values are≈0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowSettingBranchSInput {
    pub q_m3h: f64,
    pub q_hi: f64,
    pub x_hi: f64,
    pub a_hi: f64,
    pub y_hi: f64,
    pub q_lo: f64,
    pub x_lo: f64,
    pub y_lo: f64,
    pub kvs: f64,
    pub rho: f64,
}

/// Pure Branch-S bracket result. `numeric_text` is `None` when the selected
/// row's x is zero: the original then copies the row's text label at `+0x60`,
/// which is not part of this pure core. `dp` is the bug-faithful original
/// pressure loss (second 0.001 scaling for Kvs!=0) reused from
/// [`pressure_loss_460720`].
#[derive(Clone, Debug, PartialEq)]
pub struct FlowSettingBranchS {
    pub setting: f64,
    pub numeric_text: Option<String>,
    pub step: f64,
    pub setpoint_m3h: f64,
    pub local_71c: f64,
    pub dp: f64,
    pub p6: f64,
}

impl FlowSettingBranchS {
    /// All numeric output fields must be finite; CLI probes reject otherwise.
    pub fn is_finite(&self) -> bool {
        [
            self.setting,
            self.step,
            self.setpoint_m3h,
            self.local_71c,
            self.dp,
            self.p6,
        ]
        .iter()
        .all(|value| value.is_finite())
    }
}

/// Pure Branch-S flow-controller bracket step. The caller selects Branch S
/// when `a_hi≈0` or both `x_hi/x_lo` are≈0; this function enforces
/// that dispatch plus a finite in-bracket query `q_lo <= q_m3h <= q_hi`.
/// Fallback at or below the last row, above-first-row error `0x5a0`, search, and
/// label-string formatting remain stateful caller paths and return `None` here.
pub fn flow_setting_branch_s_45e220(input: FlowSettingBranchSInput) -> Option<FlowSettingBranchS> {
    let FlowSettingBranchSInput {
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
    } = input;
    if [q_m3h, q_hi, x_hi, a_hi, y_hi, q_lo, x_lo, y_lo, kvs, rho]
        .iter()
        .any(|value| !value.is_finite())
        || !(h1024_gleich(a_hi, 0.0) || (h1024_gleich(x_hi, 0.0) && h1024_gleich(x_lo, 0.0)))
        || sc_compare(q_m3h, q_lo) < 0
        || sc_compare(q_hi, q_m3h) < 0
    {
        return None;
    }

    let dq = h1024_sc_durch(q_hi - q_lo, 1.0);
    let mut m = h1024_sc_durch(q_hi - q_m3h, dq);
    if sc_compare(1.0, m) < 0 {
        m = 1.0;
    }
    let step = sc_floor_zero(m);
    let setpoint_m3h = q_hi - step * dq;
    let use_lower = step != 0.0;
    let setting = if use_lower { x_lo } else { x_hi };
    let numeric_text = if h1024_gleich(setting, 0.0) {
        None
    } else {
        Some(format!("{setting:.2}"))
    };
    let a_eff = if h1024_gleich(a_hi, 0.0) { 1.0 } else { a_hi };
    let local_71c = if !h1024_gleich(y_hi, 0.0) && !h1024_gleich(y_lo, 0.0) {
        sc_interpol(step, y_hi, a_eff, y_lo)
    } else {
        y_hi
    };
    // Original mode0/1 pressure loss: q is already internal m³/h, then
    // FUN_00460720 applies its documented second 0.001 conversion.
    let dp = pressure_loss_460720(q_m3h, 0.0, rho, 0, kvs, 0.0, 0.0);
    Some(FlowSettingBranchS {
        setting,
        numeric_text,
        step,
        setpoint_m3h,
        local_71c,
        dp,
        p6: local_71c + dp,
    })
}

/// Inputs for the pure fallback used when `q` is at or below the last V44D
/// row of the selected family (`A6`/`S3`, and n=1 equality). Only the last row plus `Kvs`/`rho`
/// are needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowSettingFallbackInput {
    pub q_m3h: f64,
    pub last_q: f64,
    pub last_x: f64,
    pub last_y: f64,
    pub kvs: f64,
    pub rho: f64,
}

/// Pure fallback result (`q` at or below last row): setting/label text from the last
/// row, setpoint=`last_q`, local=`last_y`, bug-faithful `dp` and `p6`.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowSettingFallback {
    pub setting: f64,
    pub numeric_text: Option<String>,
    pub setpoint_m3h: f64,
    pub local_71c: f64,
    pub dp: f64,
    pub p6: f64,
}

impl FlowSettingFallback {
    /// All numeric output fields must be finite; CLI probes reject otherwise.
    pub fn is_finite(&self) -> bool {
        [
            self.setting,
            self.setpoint_m3h,
            self.local_71c,
            self.dp,
            self.p6,
        ]
        .iter()
        .all(|value| value.is_finite())
    }
}

/// Pure fallback at or below the last row. Returns `None` unless finite and
/// `vergleiche(q,last_q) <= 0`, matching the original fallback branch. In a
/// normal multi-row family `q == last_q` already resolves as the last bracket;
/// equality matters for a one-row family. Label-string text for x≈0 remains
/// unported and yields `numeric_text: None`.
pub fn flow_setting_fallback_below_last_45e220(
    input: FlowSettingFallbackInput,
) -> Option<FlowSettingFallback> {
    let FlowSettingFallbackInput {
        q_m3h,
        last_q,
        last_x,
        last_y,
        kvs,
        rho,
    } = input;
    if [q_m3h, last_q, last_x, last_y, kvs, rho]
        .iter()
        .any(|value| !value.is_finite())
        || sc_compare(q_m3h, last_q) > 0
    {
        return None;
    }
    let dp = pressure_loss_460720(q_m3h, 0.0, rho, 0, kvs, 0.0, 0.0);
    let numeric_text = if h1024_gleich(last_x, 0.0) {
        None
    } else {
        Some(format!("{last_x:.2}"))
    };
    Some(FlowSettingFallback {
        setting: last_x,
        numeric_text,
        setpoint_m3h: last_q,
        local_71c: last_y,
        dp,
        p6: last_y + dp,
    })
}

/// Pure above-first-row error decision (`A8`): the stateful caller returns
/// failure `0x5a0` and writes no setting/pressure fields when `q` is strictly
/// above the first row (`vergleiche(q, first_q) > 0`).
pub fn flow_query_above_first_error_45e220(q_m3h: f64, first_q: f64) -> bool {
    q_m3h.is_finite() && first_q.is_finite() && sc_compare(q_m3h, first_q) > 0
}

/// Outcome of the recovered V44D bracket scan in `FUN_0045e220`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BracketOutcome {
    /// `q` is above the first row under the open `1e-8` comparison
    /// (`0x45e335`–`0x45e36b`): original error `0x5a0`, return 0.
    AboveFirst,
    /// First adjacent pair `(cur, next)` with `cur + 1 == next`, where `cur`
    /// is the earlier/higher-q row and `next` the later/lower-q row.
    Bracket { cur: usize, next: usize },
    /// No bracket, `q` at or below the last row: the last row provides text/y and
    /// `*param_7`; dp is calculated afterwards. Der Assemblerzweig `0x45e84d` ->
    /// `0x45e8df` (q über der letzten Zeile) kommt nie vor: Ohne Treffer liegt q
    /// nach jedem Vergleich unter der geprüften Zeile, am Ende also unter der letzten.
    FallbackLastRow { last: usize },
}

/// Pure V44D bracket selection (`0x45e392`–`0x45e81c` and fallback
/// `0x45e822`–`0x45e8db`). `q38` must be the complete family in DAO/KEY
/// order, not sorted by q; `q` is the internal m³/h flow (`V_lh * 0.001`).
/// Comparisons use the recovered open `1e-8` band. Returns `None` for an
/// empty/non-finite input (the original `erstRec==0` error `0x596` is outside
/// this pure function).
pub fn select_bracket(q38: &[f64], q: f64) -> Option<BracketOutcome> {
    if q38.is_empty() || !q.is_finite() || q38.iter().any(|value| !value.is_finite()) {
        return None;
    }
    if sc_compare(q, q38[0]) > 0 {
        return Some(BracketOutcome::AboveFirst);
    }
    for index in 1..q38.len() {
        if sc_compare(q, q38[index - 1]) <= 0 && sc_compare(q, q38[index]) >= 0 {
            return Some(BracketOutcome::Bracket {
                cur: index - 1,
                next: index,
            });
        }
    }
    let last = q38.len() - 1;
    Some(BracketOutcome::FallbackLastRow { last })
}

/// One V44D row in DAO order with the four fields consumed by the recovered
/// flow-controller step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowControllerRow {
    pub q_m3h: f64,
    pub x: f64,
    pub a: f64,
    pub y: f64,
}

/// Result at a selected bracket: the caller dispatch is Branch A when
/// `cur.a != 0 && (cur.x != 0 || next.x != 0)`, otherwise Branch S.
#[derive(Clone, Debug, PartialEq)]
pub enum FlowControllerBranchResult {
    BranchA(FlowSettingBranchA),
    BranchS(FlowSettingBranchS),
}

/// Composed pure result of `FUN_0045e220` up to (but excluding) record
/// formatting/error-code plumbing and the stateful DAO row iteration.
#[derive(Clone, Debug, PartialEq)]
pub enum FlowControllerEvaluation {
    AboveFirst,
    Bracket {
        cur: usize,
        next: usize,
        result: FlowControllerBranchResult,
    },
    Fallback {
        last: usize,
        result: FlowSettingFallback,
    },
    /// Toter Assemblerzweig, siehe [`BracketOutcome::FallbackLastRow`]. Nur für
    /// die Zuordnung der Dialogmeldungen erhalten.
    UnchangedAboveLast,
}

impl FlowControllerEvaluation {
    /// Above-first/unchanged carry no numeric output; branch/fallback results
    /// must have all numeric fields finite before CLI serialization.
    pub fn is_finite(&self) -> bool {
        match self {
            FlowControllerEvaluation::AboveFirst | FlowControllerEvaluation::UnchangedAboveLast => {
                true
            }
            FlowControllerEvaluation::Bracket { result, .. } => match result {
                FlowControllerBranchResult::BranchA(value) => value.is_finite(),
                FlowControllerBranchResult::BranchS(value) => value.is_finite(),
            },
            FlowControllerEvaluation::Fallback { result, .. } => result.is_finite(),
        }
    }
}

/// Pure composition `select_bracket` → Branch A/S dispatch → branch/fallback
/// arithmetic for a complete family in DAO order. `q_m3h` is the internal
/// flow (`V_lh * 0.001`). Returns `None` for non-finite inputs or an empty
/// family; the original DAO error `0x596` / iteration remains outside.
pub fn evaluate_flow_controller_45e220(
    rows: &[FlowControllerRow],
    q_m3h: f64,
    kvs: f64,
    rho: f64,
) -> Option<FlowControllerEvaluation> {
    if rows.is_empty()
        || !q_m3h.is_finite()
        || !kvs.is_finite()
        || !rho.is_finite()
        || rows.iter().any(|row| {
            !row.q_m3h.is_finite() || !row.x.is_finite() || !row.a.is_finite() || !row.y.is_finite()
        })
    {
        return None;
    }
    let q38: Vec<f64> = rows.iter().map(|row| row.q_m3h).collect();
    match select_bracket(&q38, q_m3h)? {
        BracketOutcome::AboveFirst => Some(FlowControllerEvaluation::AboveFirst),
        BracketOutcome::FallbackLastRow { last } => {
            let row = rows[last];
            let result = flow_setting_fallback_below_last_45e220(FlowSettingFallbackInput {
                q_m3h,
                last_q: row.q_m3h,
                last_x: row.x,
                last_y: row.y,
                kvs,
                rho,
            })?;
            Some(FlowControllerEvaluation::Fallback { last, result })
        }
        BracketOutcome::Bracket { cur, next } => {
            let upper = rows[cur];
            let lower = rows[next];
            let branch_a = !h1024_gleich(upper.a, 0.0)
                && (!h1024_gleich(upper.x, 0.0) || !h1024_gleich(lower.x, 0.0));
            let result = if branch_a {
                let input = FlowSettingBranchAInput {
                    q_m3h,
                    q_hi: upper.q_m3h,
                    x_hi: upper.x,
                    a_hi: upper.a,
                    y_hi: upper.y,
                    q_lo: lower.q_m3h,
                    x_lo: lower.x,
                    y_lo: lower.y,
                };
                FlowControllerBranchResult::BranchA(flow_setting_branch_a_45e220(input)?)
            } else {
                let input = FlowSettingBranchSInput {
                    q_m3h,
                    q_hi: upper.q_m3h,
                    x_hi: upper.x,
                    a_hi: upper.a,
                    y_hi: upper.y,
                    q_lo: lower.q_m3h,
                    x_lo: lower.x,
                    y_lo: lower.y,
                    kvs,
                    rho,
                };
                FlowControllerBranchResult::BranchS(flow_setting_branch_s_45e220(input)?)
            };
            // Jeder Treffer springt nach 0x45e822 und wird dort erneut mit der
            // unteren Zeile verglichen. Bei Gleichheit ersetzen deren Text, Druck
            // und Sollstrom das Interpolationsergebnis (0x45e84d bis 0x45e8db).
            // An inneren Stützstellen ist beides gleich, dort bleibt der Rechenweg benannt.
            verify_last_row(q_m3h, kvs, rho, cur, next, lower, result)
        }
    }
}

fn verify_last_row(
    q_m3h: f64,
    kvs: f64,
    rho: f64,
    cur: usize,
    next: usize,
    lower: FlowControllerRow,
    result: FlowControllerBranchResult,
) -> Option<FlowControllerEvaluation> {
    if sc_compare(q_m3h, lower.q_m3h) <= 0 {
        let row = flow_setting_fallback_below_last_45e220(FlowSettingFallbackInput {
            q_m3h,
            last_q: lower.q_m3h,
            last_x: lower.x,
            last_y: lower.y,
            kvs,
            rho,
        })?;
        let (setting, setpoint, p6) = match &result {
            FlowControllerBranchResult::BranchA(v) => (v.setting, v.setpoint_m3h, v.p6),
            FlowControllerBranchResult::BranchS(v) => (v.setting, v.setpoint_m3h, v.p6),
        };
        if !h1024_gleich(setting, row.setting)
            || !h1024_gleich(setpoint, row.setpoint_m3h)
            || !h1024_gleich(p6, row.p6)
        {
            return Some(FlowControllerEvaluation::Fallback {
                last: next,
                result: row,
            });
        }
    }
    Some(FlowControllerEvaluation::Bracket { cur, next, result })
}

/// Read one V44D family from the installed `db8sta.db3` in DAO `KEY` order
/// (`naechstRec` order; equal to rowid order in the current DB) and decode the
/// four fields consumed by the flow-controller step. The family name is the
/// 22-byte `DATEN[0..22]` prefix. Opens the database read-only.
pub fn load_v44d_family_rows(sta_path: &Path, family: &str) -> Result<Vec<FlowControllerRow>> {
    ensure!(
        family.len() == 22 && family.is_ascii(),
        "V44D family name must be the 22-byte ASCII prefix"
    );
    let connection = crate::db::open_readonly(sta_path)
        .with_context(|| format!("could not open {} read-only", sta_path.display()))?;
    let mut statement = connection
        .prepare("SELECT KEY, DATEN FROM \"V44D\" WHERE substr(KEY,1,22)=?1 ORDER BY KEY")
        .context("could not prepare V44D query")?;
    let mut rows = statement
        .query([family])
        .context("could not query V44D rows")?;
    let mut result = Vec::new();
    while let Some(row) = rows.next().context("could not read V44D row")? {
        let key: String = row.get(0).context("V44D.KEY is not text")?;
        let data: Vec<u8> = row.get(1).context("V44D.DATEN is not a blob")?;
        ensure!(
            data.len() >= 0x60,
            "V44D record {key} is {} bytes, expected at least96",
            data.len()
        );
        ensure!(
            &data[..22] == family.as_bytes(),
            "V44D record {key} DATEN prefix differs from requested family"
        );
        let read = |offset: usize| -> Result<f64> {
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&data[offset..offset + 8]);
            let value = f64::from_le_bytes(bytes);
            ensure!(
                value.is_finite(),
                "non-finite V44D field at offset {offset:#x}"
            );
            Ok(value)
        };
        result.push(FlowControllerRow {
            q_m3h: read(0x38)?,
            x: read(0x48)?,
            a: read(0x50)?,
            y: read(0x58)?,
        });
    }
    Ok(result)
}

/// Pure V31D→V44D family-prefix mapping recovered in task-38
/// (`0x45e2e0`–`0x45e306`): copy `V31D[0:22]` and overwrite the first four
/// bytes with `"V44D"`. Accepts a 22-byte key or a NUL-padded DB key; extra
/// non-NUL suffix bytes are rejected rather than silently truncated.
pub fn v44d_family_from_v31d_key(v31d_key: &str) -> Option<String> {
    let key = v31d_key.trim_end_matches('\0');
    if key.len() != 22 {
        return None;
    }
    let prefix = key.get(..22)?;
    if prefix.len() != 22
        || !prefix.is_ascii()
        || !prefix.starts_with("V31D")
        || !prefix[4..].bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(format!("V44D{}", &prefix[4..22]))
}

/// Read the catalog `Kvs` (`V31D+0x38`) for the V31D row selected by its
/// 22-byte key prefix. The `V31D` key is NUL-padded to 34 bytes in DB8STA, so
/// lookup uses the prefix rather than key equality. Opens the DB read-only.
pub fn load_v31d_kvs_for_key(sta_path: &Path, v31d_key: &str) -> Result<Option<f64>> {
    let key = v31d_key.trim_end_matches('\0');
    let prefix = key.get(..22).with_context(|| {
        format!(
            "V31D key must contain a 22-byte prefix, got {} bytes",
            key.len()
        )
    })?;
    ensure!(
        prefix.starts_with("V31D") && prefix.bytes().all(|byte| byte.is_ascii_alphanumeric()),
        "V31D key prefix must be 22 ASCII bytes beginning with V31D"
    );
    let connection = crate::db::open_readonly(sta_path)
        .with_context(|| format!("could not open {} read-only", sta_path.display()))?;
    let mut statement = connection
        .prepare("SELECT KEY, DATEN FROM \"V31D\" WHERE substr(KEY,1,22)=?1 ORDER BY KEY LIMIT 1")
        .context("could not prepare V31D query")?;
    let mut rows = statement
        .query([prefix])
        .context("could not query V31D rows")?;
    let Some(row) = rows.next().context("could not read V31D row")? else {
        return Ok(None);
    };
    let db_key: String = row.get(0).context("V31D.KEY is not text")?;
    let data: Vec<u8> = row.get(1).context("V31D.DATEN is not a blob")?;
    ensure!(
        data.len() >= 0x40,
        "V31D record {} is {} bytes, expected at least64",
        db_key,
        data.len()
    );
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&data[0x38..0x40]);
    let kvs = f64::from_le_bytes(bytes);
    ensure!(kvs.is_finite(), "non-finite V31D Kvs at 0x38");
    Ok(Some(kvs))
}

/// Result of evaluating by a V31D key: derived V44D family and catalog `Kvs`
/// are retained alongside the composed evaluation.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowControllerV31dEvaluation {
    pub v31d_key: String,
    pub family: String,
    pub kvs: f64,
    pub evaluation: FlowControllerEvaluation,
}

/// Pure V31D-key driven composition: derive the V44D family prefix from the
/// selected V31D key, read the catalog `Kvs`, load the V44D family in KEY order
/// and run [`evaluate_flow_controller_45e220`]. The caller still supplies the
/// internal flow `q_m3h` and density `rho`; no EID project rows are read.
pub fn evaluate_flow_controller_by_v31d_key(
    sta_path: &Path,
    v31d_key: &str,
    q_m3h: f64,
    rho: f64,
) -> Result<FlowControllerV31dEvaluation> {
    ensure!(
        q_m3h.is_finite() && rho.is_finite(),
        "q and rho must be finite"
    );
    let family = v44d_family_from_v31d_key(v31d_key)
        .with_context(|| format!("invalid V31D key prefix {v31d_key:?}"))?;
    let kvs = load_v31d_kvs_for_key(sta_path, v31d_key)?
        .with_context(|| format!("V31D key {v31d_key:?} not found"))?;
    let rows = load_v44d_family_rows(sta_path, &family)?;
    ensure!(
        !rows.is_empty(),
        "no V44D rows for derived family {family} (V31D Kvs={kvs})"
    );
    let evaluation = evaluate_flow_controller_45e220(&rows, q_m3h, kvs, rho)
        .ok_or_else(|| anyhow::anyhow!("q/rows outside finite preconditions"))?;
    Ok(FlowControllerV31dEvaluation {
        v31d_key: v31d_key.trim_end_matches('\0').chars().take(22).collect(),
        family,
        kvs,
        evaluation,
    })
}

/// Deterministic key candidates derived from a `tagKATREIB6` header by
/// `holeVent` (task-38 §4.2–4.4). This is **only key construction**: selection
/// still needs the non-persisted V31X runtime list and its eight string
/// filters, which are not reconstructed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoleVentTagKeys {
    pub v11d_key: String,
    pub v21d_key: String,
    pub v31d_filter_prefix: String,
    pub v31d_key: String,
    pub v31x_key: String,
}

/// Parse the 48-byte `tagKATREIB6` header (flag bytes, 18-byte V31D suffix,
/// 8×3 group digits, 3-byte rest code, NUL; following doubles are ignored)
/// into the pure key candidates built by `holeVent` for the observed
/// `param_7 != 0` callers (all DB8.EXE callers, e.g. `0x45e27b` pushes 1).
/// The exact V21D/V31D candidates are built for both `tag[1]` values in that
/// mode; task-39 corrected the earlier `tag[1] != 0` assumption. `None` for a
/// short tag, `tag[0] != 0` (the V21D recursion branch), a non-NUL `tag[47]`,
/// or non-alphanumeric key fields. This is deliberately stricter than the
/// original string checks.
pub fn holevent_tag_keys(tag: &[u8]) -> Option<HoleVentTagKeys> {
    if tag.len() < 48 || tag[0] != 0 || tag[47] != 0 {
        return None;
    }
    let suffix = &tag[2..20];
    let group = &tag[20..44];
    let rest = &tag[44..47];
    if !suffix
        .iter()
        .chain(group)
        .chain(rest)
        .all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    let text = |bytes: &[u8]| std::str::from_utf8(bytes).ok().map(str::to_string);
    let suffix = text(suffix)?;
    let group = text(group)?;
    text(rest)?;
    let head = &suffix[..11];
    let middle = &suffix[11..15];
    let tail = &suffix[15..18];
    Some(HoleVentTagKeys {
        v11d_key: format!("V11D{head}"),
        v21d_key: format!("V21D{}", &suffix[..15]),
        v31d_filter_prefix: format!("V31D{}", &suffix[..15]),
        v31d_key: format!("V31D{suffix}"),
        v31x_key: format!("V31X{head}{group}{middle}{tail}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Treffer<'a> = (usize, usize, &'a FlowControllerBranchResult);

    /// Zeilenpaar und Zweig, `None` bei Rückfall oder Originalfehler.
    fn bracket(evaluation: &FlowControllerEvaluation) -> Option<Treffer<'_>> {
        match evaluation {
            FlowControllerEvaluation::Bracket { cur, next, result } => Some((*cur, *next, result)),
            _ => None,
        }
    }

    fn fallback(evaluation: &FlowControllerEvaluation) -> Option<(usize, &FlowSettingFallback)> {
        match evaluation {
            FlowControllerEvaluation::Fallback { last, result } => Some((*last, result)),
            _ => None,
        }
    }

    fn branch_a(result: &FlowControllerBranchResult) -> Option<&FlowSettingBranchA> {
        match result {
            FlowControllerBranchResult::BranchA(value) => Some(value),
            FlowControllerBranchResult::BranchS(_) => None,
        }
    }

    fn branch_s(result: &FlowControllerBranchResult) -> Option<&FlowSettingBranchS> {
        match result {
            FlowControllerBranchResult::BranchS(value) => Some(value),
            FlowControllerBranchResult::BranchA(_) => None,
        }
    }

    #[test]
    fn exact_hit_on_last_row_takes_its_raw_pressure() {
        // Muster der 24 DN-80-Familien: letzte Zeile mit Druck 0.
        let row = |q_m3h, x, y| FlowControllerRow {
            q_m3h,
            x,
            a: 1.0,
            y,
        };
        let rows = [row(12.0, 2.0, 500.0), row(9.2, 1.0, 0.0)];
        let evaluate = |q| evaluate_flow_controller_45e220(&rows, q, 0.0, 985.29).unwrap();
        assert_eq!(fallback(&evaluate(9.2)).unwrap().1.p6, 0.0);
        assert_eq!(fallback(&evaluate(9.1)).unwrap().1.p6, 0.0);
        let inside = evaluate(9.3);
        let (_, _, result) = bracket(&inside).unwrap();
        assert_eq!(branch_a(result).unwrap().p6, 500.0);
    }

    #[test]
    fn branch_a_matches_all_derived_task33_vectors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-flow-controller-branch-a-golden.json")).unwrap(),
        )
        .expect("flow-controller golden JSON");
        assert_eq!(
            golden["schema"],
            "danbasic8.rebuild.flow-controller-branch-a-golden.v1"
        );
        assert_eq!(golden["derived_static_only"], true);
        assert_eq!(golden["stored_oracle"], false);
        assert_eq!(golden["project_data"], false);
        let cases = golden["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 10);
        for case in cases {
            let value = |key: &str| case[key].as_f64().expect("finite input");
            let result = flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                q_m3h: value("q_m3h"),
                q_hi: value("q_hi"),
                x_hi: value("x_hi"),
                a_hi: value("a_hi"),
                y_hi: value("y_hi"),
                q_lo: value("q_lo"),
                x_lo: value("x_lo"),
                y_lo: value("y_lo"),
            })
            .unwrap_or_else(|| panic!("{case}: None"));
            assert_eq!(
                result.setting.to_bits(),
                value("expected_setting").to_bits()
            );
            assert_eq!(result.formatted_setting, case["expected_formatted_setting"]);
            assert_eq!(result.step.to_bits(), value("expected_step").to_bits());
            assert_eq!(
                result.setpoint_m3h.to_bits(),
                value("expected_setpoint_m3h").to_bits()
            );
            assert_eq!(
                result.local_71c.to_bits(),
                value("expected_local_71c").to_bits()
            );
            // serde_json's default parser may round the long derived dp/p6
            // decimals by one ULP; compare to within 4 ULP.
            let expected_dp = value("expected_dp");
            assert!(
                (result.dp - expected_dp).abs() <= 4.0 * f64::EPSILON * expected_dp.abs(),
                "{case}: dp {} vs {expected_dp}",
                result.dp
            );
            // serde_json's default decimal parser may differ by one ULP from
            // the Python-derived decimal for S1's p6; compare the exact
            // addition from fixture parts and allow that single-ULP literal.
            let expected_p6 = value("expected_p6");
            assert!(
                (result.p6 - expected_p6).abs() <= 4.0 * f64::EPSILON * expected_p6.abs(),
                "{case}: {} vs {expected_p6}",
                result.p6
            );
            assert_eq!(
                result.p6.to_bits(),
                (result.local_71c + result.dp).to_bits()
            );
        }
        for floor_case in golden["sc_floor_vectors"].as_array().unwrap() {
            assert_eq!(
                sc_floor_zero(floor_case["input"].as_f64().unwrap()).to_bits(),
                floor_case["expected"].as_f64().unwrap().to_bits(),
                "{floor_case}"
            );
        }
    }

    #[test]
    fn branch_a_rejects_inputs_outside_its_preconditions() {
        let valid = FlowSettingBranchAInput {
            q_m3h: 0.6,
            q_hi: 0.68,
            x_hi: 40.0,
            a_hi: 2.5,
            y_hi: 200.0,
            q_lo: 0.51,
            x_lo: 30.0,
            y_lo: 200.0,
        };
        // a_hi=0 selects Branch S, not this core.
        assert!(
            flow_setting_branch_a_45e220(FlowSettingBranchAInput { a_hi: 0.0, ..valid }).is_none()
        );
        // Both x endpoints zero is also not Branch A.
        assert!(
            flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                x_hi: 0.0,
                x_lo: 0.0,
                ..valid
            })
            .is_none()
        );
        // x == -1 is handled inside FUN_0045fa30 as the sentinel path:
        // A_eff=1,L=1,setting=fl. Branch-A dispatch still applies when A!=0
        // and at least one x endpoint is nonzero.
        for input in [
            FlowSettingBranchAInput {
                x_hi: -1.0,
                ..valid
            },
            FlowSettingBranchAInput {
                x_lo: -1.0,
                ..valid
            },
        ] {
            let sentinel = flow_setting_branch_a_45e220(input).expect("sentinel inside Branch A");
            assert_eq!(sentinel.step, 0.0);
            assert_eq!(sentinel.setting, 0.0);
            assert_eq!(sentinel.formatted_setting, "0.00");
            assert_eq!(sentinel.setpoint_m3h, 0.68);
            assert_eq!(sentinel.local_71c, 200.0);
            assert_eq!(sentinel.p6, 200.0);
        }
        // Query must lie inside the selected bracket.
        assert!(
            flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                q_m3h: 0.3,
                ..valid
            })
            .is_none()
        );
        assert!(
            flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                q_m3h: 0.7,
                ..valid
            })
            .is_none()
        );
        assert!(
            flow_setting_branch_a_45e220(FlowSettingBranchAInput {
                q_m3h: f64::NAN,
                ..valid
            })
            .is_none()
        );
    }

    #[test]
    fn branch_s_matches_derived_task33_bracket_vectors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-flow-controller-branch-a-golden.json")).unwrap(),
        )
        .expect("flow-controller golden JSON");
        let cases = golden["branch_s_cases"].as_array().unwrap();
        assert_eq!(cases.len(), 4);
        for case in cases {
            let value = |key: &str| case[key].as_f64().expect("finite Branch-S input");
            let result = flow_setting_branch_s_45e220(FlowSettingBranchSInput {
                q_m3h: value("q_m3h"),
                q_hi: value("q_hi"),
                x_hi: value("x_hi"),
                a_hi: value("a_hi"),
                y_hi: value("y_hi"),
                q_lo: value("q_lo"),
                x_lo: value("x_lo"),
                y_lo: value("y_lo"),
                kvs: value("kvs"),
                rho: value("rho"),
            })
            .unwrap_or_else(|| panic!("{case}: None"));
            assert_eq!(result.step.to_bits(), value("expected_step").to_bits());
            assert_eq!(
                result.setting.to_bits(),
                value("expected_setting").to_bits()
            );
            assert_eq!(
                result.numeric_text.as_deref(),
                case["expected_numeric_text"].as_str()
            );
            assert_eq!(
                result.setpoint_m3h.to_bits(),
                value("expected_setpoint_m3h").to_bits()
            );
            assert_eq!(
                result.local_71c.to_bits(),
                value("expected_local_71c").to_bits()
            );
            // serde_json's default parser may round the long derived dp/p6
            // decimals by one ULP; compare to within 4 ULP.
            let expected_dp = value("expected_dp");
            assert!(
                (result.dp - expected_dp).abs() <= 4.0 * f64::EPSILON * expected_dp.abs(),
                "{case}: dp {} vs {expected_dp}",
                result.dp
            );
            let expected_p6 = value("expected_p6");
            assert!(
                (result.p6 - expected_p6).abs() <= 4.0 * f64::EPSILON * expected_p6.abs(),
                "{case}: {} vs {expected_p6}",
                result.p6
            );
            assert_eq!(
                result.p6.to_bits(),
                (result.local_71c + result.dp).to_bits()
            );
        }
        // Caller dispatch also allows Branch S when A_hi!=0 but both row x
        // values are zero (label-text path; numeric_text None here).
        let both_zero = flow_setting_branch_s_45e220(FlowSettingBranchSInput {
            q_m3h: 0.6,
            q_hi: 0.68,
            x_hi: 0.0,
            a_hi: 2.5,
            y_hi: 200.0,
            q_lo: 0.51,
            x_lo: 0.0,
            y_lo: 200.0,
            kvs: 0.0,
            rho: 985.0,
        })
        .expect("A!=0 with both x zero dispatches to S");
        assert_eq!(both_zero.step, 0.0);
        assert_eq!(both_zero.setpoint_m3h, 0.68);
        assert_eq!(both_zero.local_71c, 200.0);
        assert_eq!(both_zero.p6, 200.0);
        assert!(both_zero.numeric_text.is_none());
        // x=-1 with A!=0 is Branch A's internal sentinel, not caller Branch S.
        assert!(
            flow_setting_branch_s_45e220(FlowSettingBranchSInput {
                x_hi: -1.0,
                a_hi: 2.5,
                ..FlowSettingBranchSInput {
                    q_m3h: 0.6,
                    q_hi: 0.68,
                    x_hi: 0.0,
                    a_hi: 2.5,
                    y_hi: 200.0,
                    q_lo: 0.51,
                    x_lo: 30.0,
                    y_lo: 200.0,
                    kvs: 0.0,
                    rho: 985.0,
                }
            })
            .is_none()
        );
    }

    #[test]
    fn fallback_and_above_first_error_match_task33_vectors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-flow-controller-branch-a-golden.json")).unwrap(),
        )
        .expect("flow-controller golden JSON");
        let cases = golden["fallback_cases"].as_array().unwrap();
        assert_eq!(cases.len(), 2);
        for case in cases {
            let value = |key: &str| case[key].as_f64().expect("finite fallback input");
            let result = flow_setting_fallback_below_last_45e220(FlowSettingFallbackInput {
                q_m3h: value("q_m3h"),
                last_q: value("last_q"),
                last_x: value("last_x"),
                last_y: value("last_y"),
                kvs: value("kvs"),
                rho: value("rho"),
            })
            .unwrap_or_else(|| panic!("{case}: None"));
            assert_eq!(
                result.setting.to_bits(),
                value("expected_setting").to_bits()
            );
            assert_eq!(
                result.numeric_text.as_deref(),
                case["expected_numeric_text"].as_str()
            );
            assert_eq!(
                result.setpoint_m3h.to_bits(),
                value("expected_setpoint_m3h").to_bits()
            );
            assert_eq!(
                result.local_71c.to_bits(),
                value("expected_local_71c").to_bits()
            );
            for key in ["dp", "p6"] {
                let expected = value(&format!("expected_{key}"));
                let actual = if key == "dp" { result.dp } else { result.p6 };
                assert!(
                    (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                    "{case}: {key} {actual} vs {expected}"
                );
            }
            assert_eq!(
                result.p6.to_bits(),
                (result.local_71c + result.dp).to_bits()
            );
        }
        // Original fallback condition is q <= last_q. In multi-row families
        // q==last resolves as the last bracket; equality matters for n=1.
        let equal_last = flow_setting_fallback_below_last_45e220(FlowSettingFallbackInput {
            q_m3h: 0.34,
            last_q: 0.34,
            last_x: 20.0,
            last_y: 200.0,
            kvs: 0.0,
            rho: 985.29,
        })
        .expect("fallback accepts q==last_q");
        assert_eq!(equal_last.setting, 20.0);
        assert_eq!(equal_last.setpoint_m3h, 0.34);
        assert_eq!(equal_last.p6, 200.0);
        let one_row = [FlowControllerRow {
            q_m3h: 0.34,
            x: 20.0,
            a: 0.0,
            y: 200.0,
        }];
        assert!(matches!(
            evaluate_flow_controller_45e220(&one_row, 0.34, 0.0, 985.29),
            Some(FlowControllerEvaluation::Fallback { last: 0, .. })
        ));
        for case in golden["error_boundary_cases"].as_array().unwrap() {
            let actual = flow_query_above_first_error_45e220(
                case["q_m3h"].as_f64().unwrap(),
                case["first_q"].as_f64().unwrap(),
            );
            assert_eq!(actual, case["expected_error"].as_bool().unwrap(), "{case}");
        }
    }

    #[test]
    fn select_bracket_matches_all_56_task36_vectors_exactly() {
        const SEARCH_KINDS: [&str; 3] = ["above_first", "bracket", "fallback_last_row"];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-v44d-bracket-search-golden.json")).unwrap(),
        )
        .expect("bracket-search golden JSON");
        assert_eq!(
            golden["schema"],
            "danbasic8.rebuild.v44d-bracket-search-golden.v1"
        );
        assert_eq!(golden["derived_static_only"], true);
        assert_eq!(golden["stored_oracle"], false);
        assert_eq!(golden["rows_source_dao_order"], true);
        let families = golden["families"].as_object().unwrap();
        let cases = golden["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 56);
        for case in cases {
            let family = case["family"].as_str().unwrap();
            let q38: Vec<f64> = families[family]
                .as_array()
                .unwrap_or_else(|| panic!("missing family {family}"))
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect();
            let q_bits = u64::from_str_radix(
                case["q_bits"].as_str().unwrap().trim_start_matches("0x"),
                16,
            )
            .expect("q_bits hex");
            let outcome = select_bracket(&q38, f64::from_bits(q_bits)).unwrap();
            let expected = &case["expected"];
            let kind = expected["kind"].as_str().unwrap();
            assert!(SEARCH_KINDS.contains(&kind), "{case}");
            match kind {
                "above_first" => assert_eq!(outcome, BracketOutcome::AboveFirst, "{case}"),
                "bracket" => assert_eq!(
                    outcome,
                    BracketOutcome::Bracket {
                        cur: expected["cur"].as_u64().unwrap() as usize,
                        next: expected["next"].as_u64().unwrap() as usize,
                    },
                    "{case}"
                ),
                _ => assert_eq!(
                    outcome,
                    BracketOutcome::FallbackLastRow {
                        last: expected["last"].as_u64().unwrap() as usize,
                    },
                    "{case}"
                ),
            }
        }
        assert!(select_bracket(&[], 1.0).is_none());
        assert!(select_bracket(&[f64::NAN], 1.0).is_none());
        // Every search vector also runs through the composed evaluator, so
        // all 11 families (including every non-monotonic form) exercise
        // dispatch and arithmetic rather than only the five families used by
        // the 17 explicit result vectors.
        let eval: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-flow-controller-evaluate-golden.json")).unwrap(),
        )
        .expect("evaluate golden JSON");
        let full_families = eval["families"].as_object().unwrap();
        for case in cases {
            let family = case["family"].as_str().unwrap();
            let rows: Vec<FlowControllerRow> = full_families[family]
                .as_array()
                .unwrap_or_else(|| panic!("missing full family {family}"))
                .iter()
                .map(|row| FlowControllerRow {
                    q_m3h: row["q_m3h"].as_f64().unwrap(),
                    x: row["x"].as_f64().unwrap(),
                    a: row["a"].as_f64().unwrap(),
                    y: row["y"].as_f64().unwrap(),
                })
                .collect();
            let q_bits = u64::from_str_radix(
                case["q_bits"].as_str().unwrap().trim_start_matches("0x"),
                16,
            )
            .unwrap();
            let evaluation =
                evaluate_flow_controller_45e220(&rows, f64::from_bits(q_bits), 0.0, 985.29)
                    .unwrap_or_else(|| panic!("{case}: evaluate None"));
            let expected = &case["expected"];
            match expected["kind"].as_str().unwrap() {
                "above_first" => {
                    assert_eq!(evaluation, FlowControllerEvaluation::AboveFirst, "{case}")
                }
                "fallback_last_row" => {
                    assert_eq!(bracket(&evaluation), None, "{case}");
                    let (last, _) = fallback(&evaluation).unwrap();
                    assert_eq!(last as u64, expected["last"].as_u64().unwrap(), "{case}");
                }
                _ => {
                    assert_eq!(fallback(&evaluation), None, "{case}");
                    let (cur, next, result) = bracket(&evaluation).unwrap();
                    assert_eq!(cur as u64, expected["cur"].as_u64().unwrap(), "{case}");
                    assert_eq!(next as u64, expected["next"].as_u64().unwrap(), "{case}");
                    let upper = &rows[cur];
                    let lower = &rows[next];
                    let branch_a = !h1024_gleich(upper.a, 0.0)
                        && (!h1024_gleich(upper.x, 0.0) || !h1024_gleich(lower.x, 0.0));
                    assert_eq!(
                        matches!(result, FlowControllerBranchResult::BranchA(_)),
                        branch_a,
                        "{case}: dispatch kind"
                    );
                }
            }
        }
    }

    #[test]
    fn evaluate_composes_search_dispatch_and_arithmetic_for_17_cases() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("db8-flow-controller-evaluate-golden.json")).unwrap(),
        )
        .expect("flow-controller evaluate golden JSON");
        assert_eq!(
            golden["schema"],
            "danbasic8.rebuild.flow-controller-evaluate-golden.v1"
        );
        assert_eq!(golden["derived_static_only"], true);
        assert_eq!(golden["stored_oracle"], false);
        assert_eq!(golden["rows_source_dao_order"], true);
        let families = golden["families"].as_object().unwrap();
        let cases = golden["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 17);
        for case in cases {
            let family = case["family"].as_str().unwrap();
            let rows: Vec<FlowControllerRow> = families[family]
                .as_array()
                .unwrap_or_else(|| panic!("missing family {family}"))
                .iter()
                .map(|row| FlowControllerRow {
                    q_m3h: row["q_m3h"].as_f64().unwrap(),
                    x: row["x"].as_f64().unwrap(),
                    a: row["a"].as_f64().unwrap(),
                    y: row["y"].as_f64().unwrap(),
                })
                .collect();
            let outcome = evaluate_flow_controller_45e220(
                &rows,
                case["q_m3h"].as_f64().unwrap(),
                case["kvs"].as_f64().unwrap(),
                case["rho"].as_f64().unwrap(),
            )
            .unwrap_or_else(|| panic!("{case}: None"));
            let expected = &case["expected"];
            match expected["kind"].as_str().unwrap() {
                "above_first" => {
                    assert_eq!(outcome, FlowControllerEvaluation::AboveFirst, "{case}")
                }
                "fallback_last_row" => {
                    let (last, result) = fallback(&outcome).unwrap();
                    assert_eq!(last as u64, expected["last"].as_u64().unwrap());
                    let exp = &expected["result"];
                    assert_eq!(
                        result.setting.to_bits(),
                        exp["setting"].as_f64().unwrap().to_bits()
                    );
                    assert_eq!(result.numeric_text.as_deref(), exp["numeric_text"].as_str());
                    assert_eq!(
                        result.setpoint_m3h.to_bits(),
                        exp["setpoint_m3h"].as_f64().unwrap().to_bits()
                    );
                    assert_eq!(
                        result.local_71c.to_bits(),
                        exp["local_71c"].as_f64().unwrap().to_bits()
                    );
                    check_fallback(case, result, exp);
                }
                kind => {
                    let (cur, next, result) = bracket(&outcome).unwrap();
                    assert_eq!(cur as u64, expected["cur"].as_u64().unwrap());
                    assert_eq!(next as u64, expected["next"].as_u64().unwrap());
                    let exp = &expected["result"];
                    match kind {
                        "branch_a" => {
                            assert_eq!(branch_s(result), None, "{case}");
                            let value = branch_a(result).unwrap();
                            assert_eq!(
                                value.setting.to_bits(),
                                exp["setting"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(value.formatted_setting, exp["formatted_setting"]);
                            assert_eq!(
                                value.step.to_bits(),
                                exp["step"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(
                                value.setpoint_m3h.to_bits(),
                                exp["setpoint_m3h"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(
                                value.local_71c.to_bits(),
                                exp["local_71c"].as_f64().unwrap().to_bits()
                            );
                            check_branch_a(case, exp, value);
                        }
                        _ => {
                            assert_eq!(kind, "branch_s", "{case}");
                            assert_eq!(branch_a(result), None, "{case}");
                            let value = branch_s(result).unwrap();
                            assert_eq!(
                                value.setting.to_bits(),
                                exp["setting"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(value.numeric_text.as_deref(), exp["numeric_text"].as_str());
                            assert_eq!(
                                value.step.to_bits(),
                                exp["step"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(
                                value.setpoint_m3h.to_bits(),
                                exp["setpoint_m3h"].as_f64().unwrap().to_bits()
                            );
                            assert_eq!(
                                value.local_71c.to_bits(),
                                exp["local_71c"].as_f64().unwrap().to_bits()
                            );
                            check_branch_b(case, exp, value);
                        }
                    }
                }
            }
        }
        assert!(evaluate_flow_controller_45e220(&[], 1.0, 0.0, 1000.0).is_none());
        assert!(
            evaluate_flow_controller_45e220(
                &[FlowControllerRow {
                    q_m3h: f64::NAN,
                    x: 1.0,
                    a: 1.0,
                    y: 1.0,
                }],
                1.0,
                0.0,
                1000.0
            )
            .is_none()
        );
    }

    fn check_fallback(
        case: &serde_json::Value,
        result: &FlowSettingFallback,
        exp: &serde_json::Value,
    ) {
        for key in ["dp", "p6"] {
            let actual = if key == "dp" { result.dp } else { result.p6 };
            let expected = exp[key].as_f64().unwrap();
            assert!(
                (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                "{case}: {key} {actual} vs {expected}"
            );
        }
    }

    fn check_branch_a(
        case: &serde_json::Value,
        exp: &serde_json::Value,
        value: &FlowSettingBranchA,
    ) {
        for key in ["dp", "p6"] {
            let actual = if key == "dp" { value.dp } else { value.p6 };
            let expected = exp[key].as_f64().unwrap();
            assert!(
                (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                "{case}: {key} {actual} vs {expected}"
            );
        }
    }

    fn check_branch_b(
        case: &serde_json::Value,
        exp: &serde_json::Value,
        value: &FlowSettingBranchS,
    ) {
        for key in ["dp", "p6"] {
            let actual = if key == "dp" { value.dp } else { value.p6 };
            let expected = exp[key].as_f64().unwrap();
            assert!(
                (actual - expected).abs() <= 4.0 * f64::EPSILON * expected.abs(),
                "{case}: {key} {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn v31d_family_prefix_mapping_is_pure_prefix_substitution() {
        assert_eq!(
            v44d_family_from_v31d_key("V31DDAN13N001000025001").as_deref(),
            Some("V44DDAN13N001000025001")
        );
        assert_eq!(
            v44d_family_from_v31d_key("V31DDAN23H023000065001\0\0\0\0\0\0\0\0\0\0\0\0").as_deref(),
            Some("V44DDAN23H023000065001")
        );
        assert_eq!(
            v44d_family_from_v31d_key("V31DDAN13N001000025001extra"),
            None
        );
        assert!(v44d_family_from_v31d_key("V31DDAN13N00100002500").is_none());
        assert!(v44d_family_from_v31d_key("V44DDAN13N001000025001").is_none());
        assert!(v44d_family_from_v31d_key("V31DDAN13N00100002500!").is_none());
    }

    #[test]
    fn loaders_use_key_order_and_committed_fixture_needs_no_installed_db() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let fixture = root.join("db8-v44d-loader-fixture.db3");
        // Rows were inserted with rowid order 003,002,001; KEY order is 001..003.
        let rows = load_v44d_family_rows(&fixture, "V44DSYN13N001000025001").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.iter().map(|row| row.q_m3h).collect::<Vec<_>>(),
            vec![1.7, 1.0, 0.34]
        );
        assert_eq!(
            rows.iter().map(|row| row.x).collect::<Vec<_>>(),
            vec![100.0, 50.0, 20.0]
        );
        assert_eq!(rows[0].a, 2.5);
        assert_eq!(rows[2].a, 0.0);
        assert_eq!(rows[0].y, 200.0);
        let evaluation = evaluate_flow_controller_45e220(&rows, 0.6, 0.0, 985.29).unwrap();
        let (cur, next, result) = bracket(&evaluation).unwrap();
        assert_eq!((cur, next), (1, 2));
        assert!(matches!(result, FlowControllerBranchResult::BranchA(_)));

        assert_eq!(
            load_v31d_kvs_for_key(&fixture, "V31DSYN13N001000025001").unwrap(),
            Some(0.0)
        );
        assert_eq!(
            load_v31d_kvs_for_key(&fixture, "V31DSYN23H023000065001").unwrap(),
            Some(60.0)
        );
        assert_eq!(
            load_v31d_kvs_for_key(&fixture, "V31DSYN11A001000015001").unwrap(),
            Some(0.9)
        );
        assert_eq!(
            load_v31d_kvs_for_key(&fixture, "V31DSYN99Z999000099001").unwrap(),
            None
        );
        let by_key =
            evaluate_flow_controller_by_v31d_key(&fixture, "V31DSYN23H023000065001", 20.0, 985.29)
                .unwrap();
        assert_eq!(by_key.v31d_key, "V31DSYN23H023000065001");
        assert_eq!(by_key.family, "V44DSYN23H023000065001");
        assert_eq!(by_key.kvs, 60.0);
        let (cur, next, result) = bracket(&by_key.evaluation).unwrap();
        assert_eq!((cur, next), (0, 1));
        let value = branch_s(result).unwrap();
        assert_eq!(value.setting, 5.0);
        assert_eq!(value.numeric_text.as_deref(), Some("5.00"));
        assert_eq!(value.setpoint_m3h, 28.6);
        assert_eq!(value.local_71c, 200.0);
        let dp_expected = 0.00010947666666666666_f64;
        assert!((value.dp - dp_expected).abs() <= 4.0 * f64::EPSILON * dp_expected);

        let short = load_v44d_family_rows(&fixture, "V44DSYN99Z999000099001").unwrap_err();
        assert!(short.to_string().contains("expected at least96"), "{short}");
        assert!(
            load_v44d_family_rows(&fixture, "V44DSYN88Z888000088001")
                .unwrap()
                .is_empty()
        );
        let missing =
            evaluate_flow_controller_by_v31d_key(&fixture, "V31DSYN99Z999000099001", 1.0, 985.29)
                .unwrap_err();
        assert!(missing.to_string().contains("not found"), "{missing}");
        // Offline tag→V31D→V44D end-to-end against the committed fixture's
        // synthetic filter head (no installed DB8STA needed).
        use crate::v31x::{V31xTagSelection, load_v31d_rows_for_head, select_v31d_row_for_tag};
        let v31d_rows = load_v31d_rows_for_head(&fixture, "SYN12B00100").unwrap();
        assert_eq!(v31d_rows.len(), 2);
        let mut tag = vec![0u8, 1];
        tag.extend_from_slice(b"SYN12B001000015001");
        tag.extend_from_slice(b"001000000001000001001001");
        tag.extend_from_slice(b"001");
        tag.push(0);
        let selected = select_v31d_row_for_tag(&tag, &v31d_rows).unwrap();
        let tag_text = std::str::from_utf8(&tag[2..47]).unwrap();
        let first = &v31d_rows[0];
        assert_eq!(first.key, "V31DSYN12B001000015001");
        assert_eq!(first.filters[0], b"A");
        assert_eq!(first.filters[3], b"D");
        assert_eq!(
            selected,
            V31xTagSelection::Selected {
                v31x_key: format!(
                    "V31X{}{}{}",
                    &tag_text[..11],
                    &tag_text[18..42],
                    &tag_text[11..18]
                ),
                filters: first.filters.clone(),
                row: Box::new(first.clone()),
            }
        );
        let by_tag =
            evaluate_flow_controller_by_v31d_key(&fixture, "V31DSYN12B001000015001", 0.6, 985.29)
                .unwrap();
        assert_eq!(by_tag.family, "V44DSYN12B001000015001");
        assert_eq!(by_tag.kvs, 12.5);
        let (cur, next, result) = bracket(&by_tag.evaluation).unwrap();
        assert_eq!((cur, next), (0, 1));
        assert!(matches!(result, FlowControllerBranchResult::BranchA(_)));
    }

    #[test]
    fn holevent_tag_keys_match_task38_hkd_and_std_examples() {
        fn make_tag(suffix: &str, group: &str, rest: &str, flags: [u8; 2]) -> Vec<u8> {
            let mut tag = Vec::new();
            tag.extend_from_slice(&flags);
            tag.extend_from_slice(suffix.as_bytes());
            tag.extend_from_slice(group.as_bytes());
            tag.extend_from_slice(rest.as_bytes());
            tag.push(0);
            assert_eq!(tag.len(), 48);
            tag.extend_from_slice(&[0u8; 32]); // the four doubles are ignored
            tag
        }
        let hkd = make_tag(
            "DAN11A001000015001",
            "001000000001000001001001",
            "001",
            [0, 1],
        );
        let keys = holevent_tag_keys(&hkd).unwrap();
        assert_eq!(keys.v11d_key, "V11DDAN11A00100");
        assert_eq!(keys.v21d_key, "V21DDAN11A001000015");
        assert_eq!(keys.v31d_filter_prefix, "V31DDAN11A001000015");
        assert_eq!(keys.v31d_key, "V31DDAN11A001000015001");
        assert_eq!(
            keys.v31x_key,
            "V31XDAN11A001000010000000010000010010010015001"
        );
        assert_eq!(keys.v31x_key.len(), 46);
        let std = make_tag(
            "DAN13E002000020001",
            "001000000001000001001000",
            "000",
            [0, 1],
        );
        let keys = holevent_tag_keys(&std).unwrap();
        assert_eq!(keys.v11d_key, "V11DDAN13E00200");
        assert_eq!(keys.v21d_key, "V21DDAN13E002000020");
        assert_eq!(keys.v31d_filter_prefix, "V31DDAN13E002000020");
        assert_eq!(keys.v31d_key, "V31DDAN13E002000020001");
        assert_eq!(
            keys.v31x_key,
            "V31XDAN13E002000010000000010000010010000020001"
        );
        assert_eq!(keys.v31x_key.len(), 46);
        // Task-39: with param_7!=0 (all DB8.EXE callers), tag[1]==0 does NOT
        // suppress exact V21D/V31D candidates.
        let tag1_zero = make_tag(
            "DAN11A001000015001",
            "001000000001000001001001",
            "001",
            [0, 0],
        );
        let keys = holevent_tag_keys(&tag1_zero).unwrap();
        assert_eq!(keys.v31d_key, "V31DDAN11A001000015001");
        assert_eq!(keys.v21d_key, "V21DDAN11A001000015");
        assert_eq!(keys.v31d_filter_prefix, "V31DDAN11A001000015");
        // tag[0]!=0 enters the V21D recursion branch, building no V31X keys.
        let mut tag0 = hkd.clone();
        tag0[0] = 1;
        assert!(holevent_tag_keys(&tag0).is_none());
        let mut bad_terminator = hkd.clone();
        bad_terminator[47] = b'X';
        assert!(holevent_tag_keys(&bad_terminator).is_none());
        assert!(holevent_tag_keys(&hkd[..47]).is_none());
        let mut bad = hkd.clone();
        bad[5] = b'!';
        assert!(holevent_tag_keys(&bad).is_none());
    }
}
