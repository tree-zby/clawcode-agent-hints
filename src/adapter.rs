//! Claw Code adapter: request facts in, `X-Agent-Hint` out.
//!
//! The upstream `api` crate builds its own `reqwest` requests, so the sender is
//! published as a crate plus a small patch that adds one generic
//! outbound-header hook (see `patches/`). Nothing in this module knows about
//! Claw Code types; [`RequestFacts`] is the seam.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::encoder::encode;
use crate::manage::{ManageClient, ManageRequest};
use crate::protocol::{State, HEADER_NAME};
use crate::state::{
    openai_message_views, tool_names, HintError, HintSession, MessageView, RequestView,
    SessionSnapshot,
};

/// Where a model call sits in the harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    /// The agent turn itself, including tool-result continuations.
    Turn,
    /// A summary or server-side compaction request over older history.
    Compaction,
    /// A side question or a session fork.
    SideQuestion,
}

impl RequestKind {
    /// Auxiliary calls never carry a hint (protocol section 7.2).
    #[must_use]
    pub const fn is_auxiliary(self) -> bool {
        !matches!(self, RequestKind::Turn)
    }
}

/// Everything the adapter needs from one outbound request.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RequestFacts {
    pub provider: String,
    pub model: String,
    pub messages: Vec<MessageView>,
    pub tools: Vec<String>,
    pub kind: Option<RequestKind>,
    /// Anthropic-style out-of-band system prompt, when the provider sends one.
    pub system_text: Option<String>,
    /// Seconds on a monotonic clock; used for the adaptive TTL.
    pub now: Option<f64>,
}

impl RequestFacts {
    /// Build facts from the exact JSON body that is about to be sent.
    ///
    /// This is what the `ExtraHeadersProvider` closure receives from the
    /// patched API client: it covers Anthropic (`system` + content blocks) and
    /// OpenAI-compatible (`role`/`content`) bodies with the same code path.
    #[must_use]
    pub fn from_body(provider: &str, model: &str, body: &serde_json::Value) -> Self {
        let messages = body
            .get("messages")
            .map_or_else(Vec::new, openai_message_views);
        Self {
            provider: provider.to_string(),
            model: model.to_string(),
            messages,
            tools: body.get("tools").map_or_else(Vec::new, tool_names),
            kind: Some(RequestKind::Turn),
            system_text: system_text(body.get("system")),
            now: None,
        }
    }

    /// Project the facts into the provider-neutral view used by the state machine.
    #[must_use]
    pub fn view(&self) -> RequestView {
        RequestView {
            messages: self.messages.clone(),
            model: self.model.clone(),
            tools: self.tools.clone(),
            auxiliary: self.kind.unwrap_or(RequestKind::Turn).is_auxiliary(),
            turn_opening: None,
            fingerprint: None,
            system_text: self.system_text.clone(),
            now: self.now,
        }
    }
}

/// A ready-to-send header pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintHeader {
    pub name: &'static str,
    pub value: String,
}

/// Thread-safe owner of one session's mutable facts.
#[derive(Debug)]
pub struct HintAdapter {
    session: Mutex<HintSession>,
}

impl HintAdapter {
    pub fn new(
        session_id: Option<String>,
        config: crate::state::HintConfig,
    ) -> Result<Self, HintError> {
        Ok(Self {
            session: Mutex::new(HintSession::new(session_id, config)?),
        })
    }

    #[must_use]
    pub fn from_session(session: HintSession) -> Self {
        Self {
            session: Mutex::new(session),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HintSession> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn session_id(&self) -> String {
        self.lock().session_id.clone()
    }

    #[must_use]
    pub fn snapshot(&self) -> SessionSnapshot {
        self.lock().snapshot()
    }

    /// Build and encode the hint for one ordinary request.
    pub fn try_headers(&self, facts: &RequestFacts) -> Result<Option<HintHeader>, HintError> {
        let view = facts.view();
        let hint = self.lock().build(&view)?;
        let Some(hint) = hint else {
            return Ok(None);
        };
        let value = encode(&hint).map_err(|error| HintError::InvalidConfig(error.to_string()))?;
        Ok(Some(HintHeader {
            name: HEADER_NAME,
            value,
        }))
    }

    /// Fail-open variant: a hint problem must never break the model call.
    #[must_use]
    pub fn headers(&self, facts: &RequestFacts) -> Option<HintHeader> {
        self.try_headers(facts).ok().flatten()
    }

    pub fn note_accepted(&self) {
        self.lock().note_accepted();
    }

    pub fn note_response_end(&self, now: Option<f64>) {
        self.lock().note_response_end(now);
    }

    pub fn note_rewrite(&self) -> u64 {
        self.lock().note_rewrite()
    }

    pub fn isolate(&self) {
        self.lock().isolate();
    }

    pub fn clear_isolation(&self) {
        self.lock().clear_isolation();
    }

    pub fn lifecycle_request(
        &self,
        client: &ManageClient,
        verb: State,
    ) -> Result<ManageRequest, HintError> {
        client.lifecycle(&mut self.lock(), verb)
    }

    /// Build `compact`, record the rewrite and return the request to send.
    pub fn compact_request(&self, client: &ManageClient) -> Result<ManageRequest, HintError> {
        client.compact(&mut self.lock())
    }
}

static INSTALLED: OnceLock<Arc<HintAdapter>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallError {
    AlreadyInstalled,
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "an agent-hint adapter is already installed")
    }
}

impl std::error::Error for InstallError {}

/// Install the process-wide adapter used by [`hint_header_for`].
pub fn install(adapter: Arc<HintAdapter>) -> Result<(), InstallError> {
    INSTALLED
        .set(adapter)
        .map_err(|_| InstallError::AlreadyInstalled)
}

#[must_use]
pub fn installed() -> Option<&'static Arc<HintAdapter>> {
    INSTALLED.get()
}

/// Entry point for the patched Claw Code API client.
///
/// Returns `None` when no adapter is installed or the hint cannot be built:
/// the caller keeps its original headers and the request still goes out.
#[must_use]
pub fn hint_header_for(facts: &RequestFacts) -> Option<(String, String)> {
    let adapter = INSTALLED.get()?;
    let header = adapter.headers(facts)?;
    Some((header.name.to_string(), header.value))
}

/// Accepts both Anthropic `system` shapes: a plain string and a text-block
/// array.
fn system_text(value: Option<&serde_json::Value>) -> Option<String> {
    match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(text)) if text.is_empty() => None,
        Some(serde_json::Value::String(text)) => Some(text.clone()),
        Some(serde_json::Value::Array(blocks)) => {
            let joined = blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(serde_json::Value::as_str))
                .collect::<Vec<_>>()
                .join("\n");
            if joined.is_empty() {
                None
            } else {
                Some(joined)
            }
        }
        Some(other) => Some(other.to_string()),
    }
}
