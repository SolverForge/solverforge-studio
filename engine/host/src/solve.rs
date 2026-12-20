//! `solve`: run one retained job and stream it as JSON Lines.
//!
//! stdin stays open after the request line. A `{"control":"cancel"}` line, or
//! stdin closing, cancels the solve; the best plan found so far is still
//! reported, analysed, as the final `done` event.

use std::io::{BufRead, Write};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;
use solverforge::config::SolverConfigOverride;
use solverforge::{Score, SolverEvent, SolverEventMetadata, SolverTelemetry};

use crate::analysis::analyze;
use crate::model::{Kpi, Model, ScoreOf};
use crate::output::Output;
use crate::plan::{apply_weights, parse};
use crate::protocol::{EngineError, Request};

/// Shortest gap between two `progress` events.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);
/// Shortest gap between two `best` events that carry a full plan.
const BEST_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
struct Control {
    control: String,
}

pub fn solve<M: Model, W: Write>(
    request: Request,
    controls: impl BufRead + Send + 'static,
    out: &mut Output<W>,
) -> Result<(), EngineError> {
    let (mut plan, issues) = parse::<M>(
        request.plan,
        request.freeze_before.as_deref(),
        request.roads.as_ref(),
    )?;
    apply_weights::<M>(&mut plan, &request.weights)?;
    let manager = M::manager();
    let started = match &request.termination {
        Some(termination) => manager.solve_with_override(
            plan,
            SolverConfigOverride::with_termination(termination.to_config()),
        ),
        None => manager.solve(plan),
    };
    let (job, mut receiver) =
        started.map_err(|error| EngineError::new("solve_rejected", error.to_string()))?;
    out.event("started", json!({ "model": M::id(), "issues": issues }));
    thread::spawn(move || watch_controls::<M>(controls, job));

    let mut last_progress: Option<Instant> = None;
    let mut last_best: Option<Instant> = None;
    let mut first_feasible_ms = None;
    while let Some(event) = receiver.blocking_recv() {
        // Observe solver events before throttling the desktop stream. This is
        // search feasibility, distinct from the independent experiment verdict.
        let metadata = event.metadata();
        if first_feasible_ms.is_none() && metadata.best_score.is_some_and(|s| s.is_feasible()) {
            first_feasible_ms = Some(metadata.telemetry.elapsed.as_millis() as u64);
        }
        match event {
            SolverEvent::Progress { metadata } => {
                if due(&mut last_progress, PROGRESS_INTERVAL) {
                    out.event("progress", progress::<M>(&metadata, first_feasible_ms));
                }
            }
            SolverEvent::BestSolution { metadata, solution } => {
                if due(&mut last_best, BEST_INTERVAL) {
                    let mut fields = progress::<M>(&metadata, first_feasible_ms);
                    fields["plan"] = M::present(&solution);
                    out.event("best", fields);
                }
            }
            SolverEvent::PauseRequested { .. }
            | SolverEvent::Paused { .. }
            | SolverEvent::Resumed { .. } => {}
            SolverEvent::Completed { metadata, solution } => {
                finish::<M, W>(
                    out,
                    "completed",
                    &metadata.telemetry,
                    first_feasible_ms,
                    solution,
                    &request.max_matches,
                );
                let _ = manager.delete(job);
                return Ok(());
            }
            SolverEvent::Cancelled { metadata } => {
                let snapshot = manager
                    .get_snapshot(job, None)
                    .map_err(|error| EngineError::new("snapshot_unavailable", error.to_string()))?;
                finish::<M, W>(
                    out,
                    "cancelled",
                    &metadata.telemetry,
                    first_feasible_ms,
                    snapshot.solution,
                    &request.max_matches,
                );
                let _ = manager.delete(job);
                return Ok(());
            }
            SolverEvent::Failed { error, .. } => {
                let _ = manager.delete(job);
                return Err(EngineError::new("solve_failed", error));
            }
        }
    }
    Err(EngineError::new(
        "solve_failed",
        "the solver stopped without a final event",
    ))
}

fn watch_controls<M: Model>(controls: impl BufRead, job: usize) {
    for line in controls.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(Control { control }) = serde_json::from_str::<Control>(&line) {
            if control == "cancel" {
                break;
            }
        }
    }
    // A cancel request, or the caller closing stdin, ends the solve. A job
    // that already finished rejects this, which is fine.
    let _ = M::manager().cancel(job);
}

fn due(last: &mut Option<Instant>, interval: Duration) -> bool {
    let now = Instant::now();
    if last.is_some_and(|at| now.duration_since(at) < interval) {
        return false;
    }
    *last = Some(now);
    true
}

fn progress<M: Model>(
    metadata: &SolverEventMetadata<ScoreOf<M>>,
    first_feasible_ms: Option<u64>,
) -> serde_json::Value {
    json!({
        "best_score": metadata.best_score.map(|score| score.to_string()),
        "current_score": metadata.current_score.map(|score| score.to_string()),
        "telemetry": telemetry(&metadata.telemetry, false, first_feasible_ms),
    })
}

fn whole_units_per_second(count: u64, elapsed: std::time::Duration) -> u64 {
    let nanos = elapsed.as_nanos();
    if nanos == 0 {
        0
    } else {
        let per_second = u128::from(count)
            .saturating_mul(1_000_000_000)
            .checked_div(nanos)
            .unwrap_or(0);
        u64::try_from(per_second).unwrap_or(u64::MAX)
    }
}

/// The totals every event carries. `full` adds phases and selectors: the
/// per-phase and per-selector books SolverForge kept, copied field for field,
/// plus the time building this object took.
fn telemetry(
    telemetry: &SolverTelemetry,
    full: bool,
    first_feasible_ms: Option<u64>,
) -> serde_json::Value {
    let started = std::time::Instant::now();
    let mut out = json!({
        "elapsed_ms": telemetry.elapsed.as_millis() as u64,
        "steps": telemetry.step_count,
        "moves_generated": telemetry.moves_generated,
        "moves_evaluated": telemetry.moves_evaluated,
        "moves_speculative": telemetry.moves_speculative,
        "moves_accepted": telemetry.moves_accepted,
        "moves_applied": telemetry.moves_applied,
        "moves_not_doable": telemetry.moves_not_doable,
        "moves_acceptor_rejected": telemetry.moves_acceptor_rejected,
        "moves_forager_ignored": telemetry.moves_forager_ignored,
        "score_calculations": telemetry.score_calculations,
        "generation_ms": telemetry.generation_time.as_millis() as u64,
        "evaluation_ms": telemetry.evaluation_time.as_millis() as u64,
        "first_feasible_ms": first_feasible_ms,
        "moves_applied_improving": telemetry.moves_applied_improving,
        "improvements_per_second": (!telemetry.elapsed.is_zero()).then(|| telemetry.moves_applied_improving as f64 / telemetry.elapsed.as_secs_f64()),
        "moves_per_second": (!telemetry.elapsed.is_zero()).then(|| whole_units_per_second(telemetry.moves_evaluated, telemetry.elapsed)),
        "acceptance_rate": if telemetry.moves_evaluated == 0 {
            0.0
        } else {
            telemetry.moves_accepted as f64 / telemetry.moves_evaluated as f64
        },
    });
    if !full {
        return out;
    }
    out["phases"] = serde_json::Value::Array(
        telemetry
            .phases
            .iter()
            .map(|phase| {
                json!({
                    "phase_index": phase.phase_index,
                    "phase_type": phase.phase_type,
                    "elapsed_ms": phase.elapsed.as_millis() as u64,
                    "steps": phase.step_count,
                    "moves_generated": phase.moves_generated,
                    "moves_evaluated": phase.moves_evaluated,
                    "moves_speculative": phase.moves_speculative,
                    "moves_accepted": phase.moves_accepted,
                    "moves_applied": phase.moves_applied,
                    "score_calculations": phase.score_calculations,
                    "generation_ms": phase.generation_time.as_millis() as u64,
                    "evaluation_ms": phase.evaluation_time.as_millis() as u64,
                })
            })
            .collect(),
    );
    out["selectors"] = serde_json::Value::Array(
        telemetry
            .selector_telemetry
            .iter()
            .map(|selector| {
                json!({
                    "label": selector.selector_label,
                    "moves_generated": selector.moves_generated,
                    "moves_evaluated": selector.moves_evaluated,
                    "moves_accepted": selector.moves_accepted,
                    "moves_applied": selector.moves_applied,
                    "moves_not_doable": selector.moves_not_doable,
                    "moves_acceptor_rejected": selector.moves_acceptor_rejected,
                    "moves_forager_ignored": selector.moves_forager_ignored,
                    "generation_ms": selector.generation_time.as_millis() as u64,
                    "evaluation_ms": selector.evaluation_time.as_millis() as u64,
                })
            })
            .collect(),
    );
    out["telemetry_ms"] = json!(started.elapsed().as_millis() as u64);
    out
}

fn finish<M: Model, W: Write>(
    out: &mut Output<W>,
    status: &str,
    stats: &SolverTelemetry,
    first_feasible_ms: Option<u64>,
    solution: M::Plan,
    max_matches: &usize,
) {
    let kpis: Vec<Kpi> = M::kpis(&solution);
    let plan = M::present(&solution);
    let analysis = analyze::<M>(solution, *max_matches);
    out.event(
        "done",
        json!({
            "status": status,
            "score": analysis.score,
            "feasible": analysis.feasible,
            "telemetry": telemetry(stats, true, first_feasible_ms),
            "plan": plan,
            "analysis": analysis.constraints,
            "kpis": kpis,
        }),
    );
}
