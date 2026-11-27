//! Drop-in wiring for `clawcode-agent-hints` inside the Claw Code CLI.
//!
//! This file is **not** compiled by this repository's CI: it depends on the
//! `api` crate of Claw Code. Copy it into
//! `rust/crates/rusty-claude-cli/src/agent_hints.rs`, add `mod agent_hints;` to
//! that crate's `lib.rs`, and wrap the provider client with
//! `.with_extra_headers_provider(agent_hint_hook())` where the CLI builds it.
//!
//! Requires Claw Code v0.1.15+ (the hook landed upstream as
//! ultraworkers/claw-code#3407). No patch is needed.

use std::sync::Arc;

use api::{ExtraHeadersContext, ExtraHeadersHook};
use clawcode_agent_hints::{
    hint_header_for, install, HintAdapter, HintConfig, RequestFacts, RequestKind, State,
};

/// Builds the outbound-header hook.
///
/// Attach it at the one place the CLI constructs its client:
///
/// ```ignore
/// let client = api::ProviderClient::from_config(&config)?
///     .with_extra_headers_provider(agent_hint_hook());
/// ```
pub fn agent_hint_hook() -> ExtraHeadersHook {
    ExtraHeadersHook::new(|ctx: &ExtraHeadersContext<'_>| {
        let facts = RequestFacts::from_body(ctx.provider, ctx.model, ctx.body);
        hint_header_for(&facts).into_iter().collect()
    })
}

/// Installs the process-wide sender and returns the adapter.
///
/// Call `agent_hint_hook()` where the client is built; the adapter is returned
/// so the caller can feed lifecycle facts:
///
/// * after a 2xx: `adapter.note_accepted()`
/// * when a stream ends: `adapter.note_response_end(Some(now_s))`
/// * on `/clear` or process exit: send `adapter.lifecycle_request(&client, State::Stop)?`
/// * after `runtime::compact::compact_session` committed: send
///   `adapter.compact_request(&client)?`
pub fn install_agent_hints() -> Result<Arc<HintAdapter>, Box<dyn std::error::Error>> {
    let adapter = Arc::new(HintAdapter::new(None, HintConfig::default())?);
    install(adapter.clone())?;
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
