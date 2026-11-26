//! Drop-in wiring for `clawcode-agent-hints` inside the Claw Code CLI.
//!
//! This file is **not** compiled by this repository's CI: it depends on the
//! `api` crate of a patched Claw Code checkout. Copy it into
//! `rust/crates/rusty-claude-cli/src/agent_hints.rs`, add `mod agent_hints;` to
//! that crate's `lib.rs`, and call `install_agent_hints()` once at startup.
//!
//! Prerequisite: `patches/0001-api-extra-headers.patch` applied to Claw Code.

use std::sync::Arc;

use api::{set_extra_headers_provider, ExtraHeadersContext};
use clawcode_agent_hints::{
    hint_header_for, install, HintAdapter, HintConfig, RequestFacts, RequestKind, State,
};

/// Installs the process-wide sender and the generic header hook.
///
/// The adapter is returned so the caller can feed lifecycle facts:
///
/// * after a 2xx: `adapter.note_accepted()`
/// * when a stream ends: `adapter.note_response_end(Some(now_s))`
/// * on `/clear` or process exit: send `adapter.lifecycle_request(&client, State::Stop)?`
/// * after `runtime::compact::compact_session` committed: send
///   `adapter.compact_request(&client)?`
pub fn install_agent_hints() -> Result<Arc<HintAdapter>, Box<dyn std::error::Error>> {
    let adapter = Arc::new(HintAdapter::new(None, HintConfig::default())?);
    install(adapter.clone())?;

    set_extra_headers_provider(Some(Arc::new(|ctx: &ExtraHeadersContext<'_>| {
        let facts = RequestFacts::from_body(ctx.provider, ctx.model, ctx.body);
        hint_header_for(&facts).into_iter().collect()
    })));

    Ok(adapter)
}

/// Optional: classify a call that is not the main line.
///
/// `from_body` assumes `RequestKind::Turn`. If the CLI grows a summariser or a
/// side-question path, build the facts yourself and override the kind so the
/// request stays hint-free:
///
/// ```ignore
/// let mut facts = RequestFacts::from_body(ctx.provider, ctx.model, ctx.body);
/// facts.kind = Some(RequestKind::Compaction);
/// ```
#[allow(dead_code)]
fn auxiliary_example(ctx: &ExtraHeadersContext<'_>) -> RequestFacts {
    let mut facts = RequestFacts::from_body(ctx.provider, ctx.model, ctx.body);
    facts.kind = Some(RequestKind::Compaction);
    facts
}

/// Lifecycle verbs are separate requests, not flags on a normal call.
#[allow(dead_code)]
fn send_stop(
    adapter: &HintAdapter,
    client: &clawcode_agent_hints::ManageClient,
) -> Result<(), Box<dyn std::error::Error>> {
    let request = adapter.lifecycle_request(client, State::Stop)?;
    // Hand `request.method`, `request.url`, `request.headers` and `request.body`
    // to whatever HTTP client the CLI already owns.
    let _ = request;
    Ok(())
}
