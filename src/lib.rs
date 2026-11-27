//! Agent Hint protocol (`X-Agent-Hint`, v1.0) sender for
//! [Claw Code](https://github.com/ultraworkers/claw-code).
//!
//! The crate is dependency-free with respect to the harness: it turns request
//! facts into one HTTP header and never touches the request body.
//!
//! ```no_run
//! use std::sync::Arc;
//! use clawcode_agent_hints::{HintAdapter, HintConfig, RequestFacts, RequestKind};
//!
//! let adapter = Arc::new(HintAdapter::new(None, HintConfig::default()).unwrap());
//! clawcode_agent_hints::install(adapter.clone()).unwrap();
//!
//! let facts = RequestFacts {
//!     provider: "anthropic".into(),
//!     model: "claude-sonnet-4".into(),
//!     messages: vec![],
//!     tools: vec![],
//!     kind: Some(RequestKind::Turn),
//!     system_text: None,
//!     now: None,
//! };
//! if let Some((name, value)) = clawcode_agent_hints::hint_header_for(&facts) {
//!     let _ = (name, value); // add to the outbound request headers
//! }
//! ```

pub mod adapter;
pub mod encoder;
pub mod manage;
pub mod protocol;
pub mod state;

pub use adapter::{
    hint_header_for, install, installed, HintAdapter, HintHeader, InstallError, RequestFacts,
    RequestKind,
};
pub use encoder::{decode, encode, DecodeError, EncodeError};
pub use manage::{ManageClient, ManageRequest};
pub use protocol::{is_manage_hint, validate, Priority, State, HEADER_NAME, MAX_HEADER_BYTES};
pub use state::{
    derive_turn_opening, estimate_prefix_tokens, estimate_text_tokens, new_session_id,
    openai_message_views, request_fingerprint, tool_names, Derive, HintConfig, HintError,
    HintSession, MessageView, RequestView, SessionIsolated, SessionSnapshot,
};

/// Crate version, kept in sync with the Git tag.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
