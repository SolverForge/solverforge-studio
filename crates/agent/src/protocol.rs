//! The client half of the canonical session wire (`hermes-gateway-v1`): the
//! fences a control, an answer or an edit must present, learned only from the
//! owner's own frames, snapshots, receipts and refusals. One instance per
//! attached session; Studio attaches each connection to exactly one.

use crate::{AgentError, SessionEvent};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Lifecycle frames that claim (or end) an execution.
const LIFECYCLE: [&str; 4] = [
    "session.info",
    "message.start",
    "message.complete",
    "message.error",
];

/// Operations whose re-application is harmless: an acknowledged later edit
/// retires an older retained request of the same kind.
const VALUE_OPERATIONS: [&str; 5] = ["rename", "archive", "model", "reasoning", "workspace"];

#[derive(Debug, Clone)]
struct Authority {
    epoch: String,
    generation: i64,
    terminal: bool,
    retired: HashSet<String>,
}

/// What admitting one event decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// A late or superseded frame: change nothing.
    Drop,
    /// Apply it. `newer_execution` means a newer owner start or snapshot took
    /// over, so a Stop latch of the previous execution no longer holds.
    Apply { newer_execution: bool },
}

#[derive(Debug, Default)]
pub struct Fences {
    generation: Option<i64>,
    revision: Option<i64>,
    prompts: HashMap<String, Value>,
    /// Retained edits by `[operation, payload]`: a retry after a lost reply
    /// re-presents the same request id instead of a second edit.
    mutations: Vec<(String, String, Value)>,
    authority: Option<Authority>,
    /// Unique per attachment, so request ids never collide across restarts.
    prefix: String,
    next_request: u64,
    /// The owner holds queued input on the user's Stop (`queue_held` in its
    /// snapshot); an older owner refuses the parameter.
    holds_queue: bool,
}

fn stamp(epoch: &Value, generation: &Value) -> Option<(String, i64)> {
    let epoch = match epoch {
        Value::Number(n) => n.as_i64().map(|n| n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }?;
    let generation = generation.as_i64().filter(|g| *g >= 0)?;
    Some((epoch, generation))
}

/// Whether a correction reached no agent: refused before any turn saw it, or
/// rejected with `delivered: false`. Only then are its words safe to admit as
/// the next prompt; any other rejection may follow delivery and is never
/// re-sent.
pub fn undelivered_correction(verdict: &Result<Value, AgentError>) -> bool {
    match verdict {
        Ok(ack) => ack["status"] == "rejected" && ack["delivered"] == false,
        Err(AgentError::Rpc { data, .. }) => matches!(
            data["reason"].as_str(),
            Some("execution_not_ready" | "stale_generation" | "unsupported_control")
        ),
        Err(_) => false,
    }
}

impl Fences {
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            ..Self::default()
        }
    }

    /// Adopt the execution a receipt started (`prompt.submit` answers
    /// `started` with its generation): controls typed before the turn's own
    /// stamped frames arrive must still name that turn.
    pub fn adopt_receipt(&mut self, receipt: &Value) {
        if let Some(generation) = receipt["execution_generation"].as_i64()
            && self.generation.is_none_or(|current| generation > current)
        {
            self.generation = Some(generation);
        }
    }

    /// `session.interrupt` params for the user's Stop of the execution on
    /// screen. The owner refuses it as `stale_generation` once that turn
    /// ended, so the Stop never reaches the turn after it.
    pub fn interrupt(&self, session_id: &str) -> Result<Value, AgentError> {
        let mut params = json!({
            "session_id": session_id,
            "execution_generation": self.generation()?,
        });
        if self.holds_queue {
            params["hold_queue"] = json!(true);
        }
        Ok(params)
    }

    /// `session.steer` / `session.redirect` params: a correction typed while
    /// the execution on screen runs. It never reaches a later turn.
    pub fn correction(&self, session_id: &str, text: &str) -> Result<Value, AgentError> {
        Ok(json!({
            "session_id": session_id,
            "execution_generation": self.generation()?,
            "text": text,
        }))
    }

    /// The execution generation a control (`session.interrupt`, `.steer`,
    /// `.redirect`) names, so it can never land on a later turn.
    pub fn generation(&self) -> Result<i64, AgentError> {
        self.generation.ok_or_else(|| {
            AgentError::Protocol(
                "Session execution identity unavailable; reconnect before controlling this turn"
                    .into(),
            )
        })
    }

    /// Fence one event and learn from it. Only an applied event moves the
    /// generation a control names or opens a prompt an answer may reach.
    pub fn admit(&mut self, event: &SessionEvent) -> Admission {
        let generation = event
            .generation
            .or_else(|| event.payload["execution_generation"].as_i64());
        if let (Some(generation), Some(current)) = (generation, self.generation)
            && generation < current
        {
            return Admission::Drop;
        }
        let admission = self.execution(event);
        if admission == Admission::Drop {
            return admission;
        }
        if let Some(generation) = generation {
            self.generation = Some(generation);
        }
        if let Some(revision) = event.payload["revision"].as_i64() {
            match event.kind.as_str() {
                "session.info" => self.revision = Some(revision),
                "session.updated" if self.revision.is_none_or(|r| revision > r) => {
                    self.revision = Some(revision);
                    self.retire_superseded(revision);
                }
                _ => {}
            }
        }
        if let Some(prompt_id) = event.payload["prompt_id"].as_str() {
            if event.kind.ends_with(".settled") {
                self.prompts.remove(prompt_id);
            } else if matches!(event.kind.as_str(), "approval.request" | "clarify.request") {
                self.prompts
                    .insert(prompt_id.to_owned(), event.payload.clone());
            }
        }
        admission
    }

    /// The owner's execution fence: output may follow the current owner but
    /// never establish another; a stamped late lifecycle frame is dropped.
    fn execution(&mut self, event: &SessionEvent) -> Admission {
        let kind = event.kind.as_str();
        let lifecycle = LIFECYCLE.contains(&kind);
        let previous = self.authority.clone();
        let own = stamp(&event.epoch, &json!(event.generation));
        let stamped = own.clone().or_else(|| {
            (kind == "session.info")
                .then(|| {
                    stamp(
                        &event.payload["authority_epoch"],
                        &event.payload["execution_generation"],
                    )
                })
                .flatten()
        });
        if !lifecycle {
            let accept = match (&stamped, &previous) {
                (None, _) | (_, None) => true,
                (Some((epoch, generation)), Some(prev)) => {
                    prev.epoch == *epoch && prev.generation == *generation && !prev.terminal
                }
            };
            return if accept {
                Admission::Apply {
                    newer_execution: false,
                }
            } else {
                Admission::Drop
            };
        }
        let Some((epoch, generation)) = stamped else {
            // An admission-only frame (a queued row's cancellation) never
            // speaks for a turn; an unstamped snapshot changes nothing tracked.
            if !event.epoch.is_null() && event.admission_id.is_some() {
                return Admission::Drop;
            }
            let accept = previous.as_ref().is_none_or(|prev| {
                kind == "session.info"
                    && event.payload["running"] != true
                    && event.payload["execution_generation"]
                        .as_i64()
                        .is_some_and(|g| g >= prev.generation)
            });
            return if accept {
                Admission::Apply {
                    newer_execution: false,
                }
            } else {
                Admission::Drop
            };
        };
        let terminal = matches!(kind, "message.complete" | "message.error")
            || event.payload["running"] == false;
        let mut retired = previous
            .as_ref()
            .map(|p| p.retired.clone())
            .unwrap_or_default();
        if let Some(prev) = &previous {
            if prev.retired.contains(&epoch) {
                return Admission::Drop;
            }
            if prev.epoch == epoch {
                if generation < prev.generation
                    || (generation == prev.generation
                        && prev.terminal
                        && (kind == "message.start" || event.payload["running"] == true))
                {
                    return Admission::Drop;
                }
            } else {
                if kind != "session.info" && kind != "message.start" {
                    return Admission::Drop;
                }
                retired.insert(prev.epoch.clone());
            }
        }
        let same_terminal = previous
            .as_ref()
            .is_some_and(|p| p.epoch == epoch && p.generation == generation && p.terminal);
        let next = Authority {
            epoch,
            generation,
            terminal: terminal || same_terminal,
            retired,
        };
        let newer_execution = previous.as_ref().is_some_and(|prev| {
            !next.terminal && (prev.epoch != next.epoch || next.generation > prev.generation)
        });
        self.authority = Some(next);
        Admission::Apply { newer_execution }
    }

    /// Learn from a `session.resume` snapshot: its fences and open prompts.
    pub fn snapshot(&mut self, session_id: &str, snapshot: &Value) -> Vec<Value> {
        self.holds_queue = snapshot.get("queue_held").is_some();
        // A snapshot is the owner's current state: prompts it no longer
        // lists are settled.
        self.prompts.clear();
        self.admit(&SessionEvent {
            kind: "session.info".into(),
            session_id: session_id.to_owned(),
            payload: snapshot.clone(),
            ..SessionEvent::default()
        });
        let prompts: Vec<Value> = snapshot["prompts"].as_array().cloned().unwrap_or_default();
        for prompt in &prompts {
            let kind = prompt["kind"].as_str().unwrap_or_default();
            self.admit(&SessionEvent {
                kind: format!("{kind}.request"),
                session_id: session_id.to_owned(),
                payload: prompt.clone(),
                ..SessionEvent::default()
            });
        }
        prompts
    }

    pub(crate) fn still_open(&self, displayed: &Value) -> bool {
        displayed["prompt_id"].as_str().is_some_and(|id| {
            !id.is_empty()
                && self.prompts.get(id) == Some(displayed)
                && displayed["execution_generation"].as_i64().is_some()
        })
    }

    /// `approval.respond` / `clarify.respond` params for an open prompt of
    /// the current execution; anything else is stale.
    pub fn answer(
        &self,
        session_id: &str,
        prompt_id: &str,
        field: &str,
        value: Value,
    ) -> Result<Value, AgentError> {
        let prompt = self
            .prompts
            .get(prompt_id)
            .filter(|p| p["execution_generation"].as_i64() == self.generation)
            .ok_or_else(|| {
                AgentError::Protocol(
                    "Prompt is stale or unavailable; reconnect before responding".into(),
                )
            })?;
        Ok(json!({
            "session_id": session_id,
            "execution_generation": prompt["execution_generation"],
            "prompt_id": prompt_id,
            field: value,
        }))
    }

    /// `session.mutate` params for an edit, retained until the owner answers
    /// so a retry after a lost reply is the same request.
    pub fn mutation(
        &mut self,
        session_id: &str,
        operation: &str,
        payload: Value,
        with_generation: bool,
    ) -> Result<Value, AgentError> {
        let key = payload.to_string();
        self.mutations
            .retain(|(op, k, _)| op == operation && *k == key);
        if let Some((_, _, retained)) = self.mutations.first() {
            return Ok(retained.clone());
        }
        let revision = self.revision.ok_or_else(|| {
            AgentError::Protocol(
                "Session revision unavailable; reopen the session before editing metadata".into(),
            )
        })?;
        self.next_request += 1;
        let mut mutation = json!({
            "session_id": session_id,
            "request_id": format!("{}-{}", self.prefix, self.next_request),
            "expected_revision": revision,
            "operation": operation,
            "payload": payload,
        });
        if with_generation {
            mutation["expected_generation"] = json!(self.generation()?);
        }
        self.mutations
            .push((operation.to_owned(), key, mutation.clone()));
        Ok(mutation)
    }

    /// The owner acknowledged an edit.
    pub fn applied(&mut self, params: &Value, receipt: &Value) {
        self.forget(params);
        if let Some(revision) = receipt["revision"].as_i64() {
            if self.revision.is_none_or(|r| revision >= r) {
                self.revision = Some(revision);
            }
            self.retire_superseded(revision);
        }
        if let Some(generation) = receipt["execution_generation"].as_i64()
            && self.generation.is_none_or(|g| generation > g)
        {
            self.generation = Some(generation);
        }
    }

    /// The owner refused a request. A typed fence refusal wrote nothing: its
    /// request is forgotten and the fences it names are adopted (never
    /// backwards). A transport failure keeps the request for an exact retry.
    pub fn refused(&mut self, params: &Value, error: &AgentError) {
        let AgentError::Rpc { data, .. } = error else {
            return;
        };
        let reason = data["reason"].as_str();
        if reason == Some("revision_conflict") || reason == Some("stale_generation") {
            self.forget(params);
        } else {
            return;
        }
        if let Some(revision) = data["revision"].as_i64()
            && self.revision.is_none_or(|r| revision > r)
        {
            self.revision = Some(revision);
        }
        if let Some(generation) = data["execution_generation"].as_i64()
            && self.generation.is_none_or(|g| generation > g)
        {
            self.generation = Some(generation);
        }
    }

    fn forget(&mut self, params: &Value) {
        self.mutations
            .retain(|(_, _, m)| m["request_id"] != params["request_id"]);
    }

    fn retire_superseded(&mut self, revision: i64) {
        self.mutations.retain(|(op, _, m)| {
            !(VALUE_OPERATIONS.contains(&op.as_str())
                && m["expected_revision"]
                    .as_i64()
                    .is_some_and(|r| r < revision))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, generation: Option<i64>, payload: Value) -> SessionEvent {
        SessionEvent {
            kind: kind.into(),
            session_id: "s".into(),
            epoch: if generation.is_some() {
                json!(7)
            } else {
                Value::Null
            },
            generation,
            payload,
            ..SessionEvent::default()
        }
    }

    #[test]
    fn controls_name_the_generation_the_owner_last_stamped() {
        let mut fences = Fences::new("t");
        assert!(fences.generation().is_err());
        fences.admit(&event("message.start", Some(3), json!({})));
        assert_eq!(fences.generation().unwrap(), 3);
        // An older frame neither moves the fence nor applies.
        assert_eq!(
            fences.admit(&event("message.delta", Some(2), json!({"text": "x"}))),
            Admission::Drop
        );
        assert_eq!(fences.generation().unwrap(), 3);
    }

    #[test]
    fn a_finished_execution_cannot_be_restarted_by_a_late_start() {
        let mut fences = Fences::new("t");
        fences.admit(&event("message.start", Some(4), json!({})));
        fences.admit(&event("message.complete", Some(4), json!({})));
        assert_eq!(
            fences.admit(&event("message.start", Some(4), json!({}))),
            Admission::Drop
        );
        assert_eq!(
            fences.admit(&event("message.start", Some(5), json!({}))),
            Admission::Apply {
                newer_execution: true
            }
        );
    }

    #[test]
    fn answers_only_reach_prompts_of_the_current_execution() {
        let mut fences = Fences::new("t");
        fences.admit(&event(
            "approval.request",
            Some(2),
            json!({"prompt_id": "p1", "execution_generation": 2}),
        ));
        let params = fences.answer("s", "p1", "choice", json!("once")).unwrap();
        assert_eq!(params["execution_generation"], 2);
        fences.admit(&event("message.start", Some(3), json!({})));
        assert!(fences.answer("s", "p1", "choice", json!("once")).is_err());
        fences.admit(&event(
            "clarify.settled",
            Some(3),
            json!({"prompt_id": "p1"}),
        ));
        assert!(fences.answer("s", "p1", "choice", json!("once")).is_err());
    }

    #[test]
    fn a_retried_rename_is_the_same_request_until_answered() {
        let mut fences = Fences::new("t");
        fences.snapshot("s", &json!({"revision": 9, "execution_generation": 1}));
        let first = fences
            .mutation("s", "rename", json!({"title": "A"}), false)
            .unwrap();
        let again = fences
            .mutation("s", "rename", json!({"title": "A"}), false)
            .unwrap();
        assert_eq!(first["request_id"], again["request_id"]);
        assert_eq!(first["expected_revision"], 9);
        fences.applied(&first, &json!({"session_id": "s", "revision": 10}));
        let next = fences
            .mutation("s", "rename", json!({"title": "A"}), false)
            .unwrap();
        assert_ne!(next["request_id"], first["request_id"]);
        assert_eq!(next["expected_revision"], 10);
    }

    #[test]
    fn a_fence_refusal_adopts_the_owners_current_fences() {
        let mut fences = Fences::new("t");
        fences.snapshot("s", &json!({"revision": 1, "execution_generation": 1}));
        let params = fences
            .mutation("s", "rename", json!({"title": "B"}), false)
            .unwrap();
        fences.refused(
            &params,
            &AgentError::Rpc {
                method: "session.mutate".into(),
                code: 4009,
                message: "revision_conflict".into(),
                data: json!({"reason": "revision_conflict", "revision": 4}),
            },
        );
        let retry = fences
            .mutation("s", "rename", json!({"title": "B"}), false)
            .unwrap();
        assert_ne!(retry["request_id"], params["request_id"]);
        assert_eq!(retry["expected_revision"], 4);
    }

    #[test]
    fn a_stop_names_the_turn_on_screen_and_holds_the_queue_when_supported() {
        let mut fences = Fences::new("t");
        assert!(fences.interrupt("s").is_err(), "no execution seen yet");
        fences.snapshot("s", &json!({"revision": 1, "execution_generation": 5}));
        assert_eq!(
            fences.interrupt("s").unwrap(),
            json!({"session_id": "s", "execution_generation": 5})
        );
        fences.snapshot(
            "s",
            &json!({"revision": 2, "execution_generation": 6, "queue_held": false}),
        );
        assert_eq!(
            fences.interrupt("s").unwrap(),
            json!({"session_id": "s", "execution_generation": 6, "hold_queue": true})
        );
    }

    #[test]
    fn a_dropped_frame_does_not_move_the_stop_target() {
        let mut fences = Fences::new("t");
        fences.admit(&event("message.start", Some(3), json!({})));
        // A finaliser from another owner epoch speaks for no execution here.
        let mut foreign = event("message.complete", Some(9), json!({}));
        foreign.epoch = json!(8);
        assert_eq!(fences.admit(&foreign), Admission::Drop);
        assert_eq!(fences.generation().unwrap(), 3);
    }

    #[test]
    fn a_snapshot_forgets_prompts_the_owner_no_longer_lists() {
        let mut fences = Fences::new("t");
        fences.snapshot(
            "s",
            &json!({"execution_generation": 2, "prompts": [
                {"kind": "clarify", "prompt_id": "q", "execution_generation": 2}
            ]}),
        );
        assert!(fences.answer("s", "q", "answer", json!("yes")).is_ok());
        fences.snapshot("s", &json!({"execution_generation": 2, "prompts": []}));
        assert!(fences.answer("s", "q", "answer", json!("yes")).is_err());
    }

    #[test]
    fn a_receipt_starts_an_execution_before_its_frames_do() {
        let mut fences = Fences::new("t");
        // The submit receipt names the turn; a Stop or correction typed
        // before any stamped frame must still target it.
        fences.adopt_receipt(&json!({"status": "started", "execution_generation": 6}));
        assert_eq!(fences.generation().unwrap(), 6);
        assert_eq!(
            fences.interrupt("s").unwrap()["execution_generation"],
            json!(6)
        );
        // An older receipt never moves the fence backwards.
        fences.adopt_receipt(&json!({"execution_generation": 2}));
        assert_eq!(fences.generation().unwrap(), 6);
    }

    #[test]
    fn a_correction_names_the_turn_on_screen() {
        let mut fences = Fences::new("t");
        assert!(fences.correction("s", "use Van 2").is_err());
        fences.admit(&event("message.start", Some(4), json!({})));
        assert_eq!(
            fences.correction("s", "use Van 2").unwrap(),
            json!({"session_id": "s", "execution_generation": 4, "text": "use Van 2"})
        );
    }

    #[test]
    fn only_a_correction_no_agent_saw_may_become_the_next_prompt() {
        let refusal = |reason: &str| {
            Err(AgentError::Rpc {
                method: "session.redirect".into(),
                code: 4009,
                message: reason.into(),
                data: json!({"reason": reason}),
            })
        };
        assert!(undelivered_correction(&refusal("stale_generation")));
        assert!(undelivered_correction(&refusal("execution_not_ready")));
        assert!(!undelivered_correction(&refusal("permission_denied")));
        assert!(undelivered_correction(&Ok(
            json!({"status": "rejected", "delivered": false})
        )));
        // A plain rejection may follow delivery: never re-sent.
        assert!(!undelivered_correction(&Ok(json!({"status": "rejected"}))));
        assert!(!undelivered_correction(&Ok(
            json!({"status": "redirected"})
        )));
        assert!(!undelivered_correction(&Err(AgentError::Timeout(
            "session.steer".into()
        ))));
    }
}
