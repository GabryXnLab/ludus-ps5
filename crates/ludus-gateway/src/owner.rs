//! Domande dell'agente al proprietario (ARCHITETTURA §14, voce C5).
//!
//! L'harness fa `POST /v1/ask` e resta in attesa; ogni WebSocket del telefono riceve `owner_ask`
//! e risponde con `owner_answer`, che sblocca la richiesta. Senza risposta entro il timeout
//! l'harness riceve `answer: null` e l'agente non fa l'azione delicata.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::{broadcast, oneshot};

use crate::Gateway;

pub const DEFAULT_TIMEOUT_S: f64 = 300.0;
pub const MAX_TIMEOUT_S: f64 = 3600.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    Question,
    Approval,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Solo per `approval`: `true` approva, `false` rifiuta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approve: Option<bool>,
}

struct Pending {
    line: String,
    reply: oneshot::Sender<Answer>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    pending: BTreeMap<u64, Pending>,
}

pub struct Owner {
    inner: Mutex<Inner>,
    events: broadcast::Sender<String>,
}

impl Default for Owner {
    fn default() -> Self {
        Self { inner: Mutex::default(), events: broadcast::channel(64).0 }
    }
}

impl Owner {
    pub fn ask(&self, kind: AskKind, question: &str) -> (u64, oneshot::Receiver<Answer>) {
        let (tx, rx) = oneshot::channel();
        let mut inner = self.inner.lock().unwrap();
        inner.next += 1;
        let id = inner.next;
        let line = json!({"type": "owner_ask", "ask_id": id, "kind": kind, "question": question}).to_string();
        inner.pending.insert(id, Pending { line: line.clone(), reply: tx });
        drop(inner);
        let _ = self.events.send(line);
        (id, rx)
    }

    /// `false` se la domanda non c'è (già risposta, scaduta o mai esistita).
    pub fn answer(&self, id: u64, answer: Answer) -> bool {
        let Some(p) = self.inner.lock().unwrap().pending.remove(&id) else { return false };
        let _ = p.reply.send(answer);
        self.closed(id, "answered");
        true
    }

    fn cancel(&self, id: u64, reason: &str) {
        if self.inner.lock().unwrap().pending.remove(&id).is_some() {
            self.closed(id, reason);
        }
    }

    fn closed(&self, id: u64, reason: &str) {
        let _ = self.events.send(json!({"type": "owner_ask_closed", "ask_id": id, "reason": reason}).to_string());
    }

    /// Le domande aperte, da mandare a un telefono che si collega dopo che sono state fatte.
    pub fn pending_lines(&self) -> Vec<String> {
        self.inner.lock().unwrap().pending.values().map(|p| p.line.clone()).collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.events.subscribe()
    }
}

/// Chiude la domanda anche quando l'harness cade a metà attesa (axum lascia cadere il future).
struct CancelOnDrop<'a> {
    owner: &'a Owner,
    id: u64,
    reason: &'static str,
}

impl Drop for CancelOnDrop<'_> {
    fn drop(&mut self) {
        self.owner.cancel(self.id, self.reason);
    }
}

#[derive(Deserialize)]
pub struct AskBody {
    question: String,
    #[serde(default = "default_kind")]
    kind: AskKind,
    timeout_s: Option<f64>,
}

fn default_kind() -> AskKind {
    AskKind::Question
}

pub async fn ask(State(gw): State<Arc<Gateway>>, Query(q): Query<HashMap<String, String>>, Json(body): Json<AskBody>) -> Response {
    if q.get("token").and_then(|t| gw.tokens.check(t)).is_none() {
        return (StatusCode::UNAUTHORIZED, "token mancante o non valido").into_response();
    }
    let timeout = body.timeout_s.unwrap_or(DEFAULT_TIMEOUT_S).clamp(0.0, MAX_TIMEOUT_S);
    let (id, rx) = gw.owner.ask(body.kind, &body.question);
    let mut guard = CancelOnDrop { owner: &gw.owner, id, reason: "gone" };
    let answer = match tokio::time::timeout(Duration::from_secs_f64(timeout), rx).await {
        Ok(Ok(a)) => Some(a),
        _ => {
            guard.reason = "timeout";
            None
        }
    };
    drop(guard);
    Json(json!({"ask_id": id, "answer": answer})).into_response()
}
