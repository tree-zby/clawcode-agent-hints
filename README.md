# clawcode-agent-hints

[Agent Hint protocol](https://github.com/tree-zby/agent-hint-research) (`X-Agent-Hint`, v1.0) sender for
[Claw Code](https://github.com/ultraworkers/claw-code).

The crate turns one model request into one HTTP header, so a hint-aware
inference gateway can tell **which session a call belongs to**, where it sits in
the session's lifecycle, how urgent it is, and how much of the prefix is still
cacheable. The request body is never touched.

```
POST /v1/messages
x-agent-hint: eyJzZXNzaW9uIjp7InNlc3Npb25faWQiOiJhaC0...
```

## What it sends

| Block | Content |
|---|---|
| `session` | `session_id`, `call_index`, `epoch`, `state` (`start` / `append`) |
| `priority_control` | `level` 3 + `user_waiting` while the user waits; 1 + `critical_path` otherwise |
| `cache_control` | `ephemeral`, adaptive `ttl_s`, `msg_offset` = **wire** message count |
| `context_management` | only on manage requests: `manage_request: true` + one explicit `edits[]` |

Lifecycle verbs (`pause` / `resume` / `stop` / `compact`) are **separate HTTP
requests** with a placeholder body — never flags on a normal call.

## Install

Claw Code's crates are `publish = false`, so use a git/path dependency:

```toml
[dependencies]
clawcode-agent-hints = { git = "https://github.com/tree-zby/clawcode-agent-hints", tag = "v0.1.2" }
```

## Wire-up

Claw Code has no outbound-header hook in `crates/api`, so this repository ships
one small, protocol-agnostic patch (333 lines added, 11 removed; no behaviour
change when no provider is installed):

```bash
git clone https://github.com/ultraworkers/claw-code
cd claw-code
git apply /path/to/clawcode-agent-hints/patches/0001-api-extra-headers.patch
```

Proposed upstream as [ultraworkers/claw-code#3407](https://github.com/ultraworkers/claw-code/pull/3407).

The patch adds `api::ExtraHeadersHook` plus `with_extra_headers_provider(...)`
builders on both clients and on `ProviderClient`. Headers are applied inside
`send_raw_request`, after the body is built, so the hook receives the exact JSON
that is about to be sent and the adapter can count messages and tools without a
second serialisation pass. `count_tokens` is a separate path and stays
unannotated: it is not a model call.

Injection is per client — there is no process-global state — so the hook is
passed where the CLI creates its provider client:

```rust
use std::sync::Arc;
use clawcode_agent_hints::{
    hint_header_for, install, HintAdapter, HintConfig, RequestFacts,
};

let adapter = Arc::new(HintAdapter::new(None, HintConfig::default())?);
install(adapter.clone())?;

let hook = api::ExtraHeadersHook::new(|ctx: &api::ExtraHeadersContext<'_>| {
    let facts = RequestFacts::from_body(ctx.provider, ctx.model, ctx.body);
    hint_header_for(&facts).into_iter().collect()
});

// where the CLI builds its client:
let client = api::ProviderClient::from_config(&config)?
    .with_extra_headers_provider(hook);
```

Headers named by the transport (`authorization`, `content-type`, `host`,
`anthropic-beta`, `anthropic-version`, …) are ignored, and so are values that
are not valid header values: a broken hook can never fail a model call, rewrite
credentials, or change API version negotiation.

Two lifecycle calls complete the adapter:

```rust
adapter.note_accepted();                 // the 2xx came back
adapter.note_response_end(Some(now_s));  // feeds the adaptive TTL

// after runtime::compact::compact_session committed a rewrite:
let request = adapter.compact_request(&manage_client)?; // send it as-is
```

`integration/clawcode-wiring.rs` is the same snippet in one file.

## Verified behaviour

`e2e/evidence/clawcode.json` is a raw HTTP/1.1 capture over `127.0.0.1`, not a
mock: a `TcpListener` records the bytes and the hints are decoded with the same
codec a gateway uses.

| # | Stage | Header | state | call_index | epoch | cache offset | priority |
|---|---|---|---|---|---|---|---|
| 1 | first turn | yes | `start` | 1 | 0 | 1 | 3 |
| 2 | tool continuation | yes | `append` | 2 | 0 | 3 | 1 |
| 3 | compaction summary | **no** | — | — | — | — | — |
| 4 | `compact` manage | yes | `compact` | 2 | **0** (superseded) | — | — |
| 5 | next turn | yes | `append` | 3 | **1** | **suppressed** | 3 |
| 6–8 | `pause` / `resume` / `stop` | yes | verb | 3 / 4 / 3 | 1 | — | — |

Checks in the capture: `every_hint_valid`, `body_has_no_hint_fields`,
`auxiliary_request_has_no_hint` — all `true`.

The patch itself is backed by real runs, not a code read:
[`e2e/evidence/clawcode-upstream-check.txt`](e2e/evidence/clawcode-upstream-check.txt)
records `git apply --check` (`APPLY_OK`), `cargo check -p api`, the three new
tests (including a raw-TCP wire capture per provider), `cargo fmt --all --check`,
`cargo clippy --workspace` and `cargo test --workspace` on a patched clean
checkout. This is a seam-level proof: the wire capture comes from this crate's
HTTP stub, not from a full Claw Code session.

## Compliance

- **L1** (core wire): complete — ordinary requests only, exact four-block shape.
- **L2** (lifecycle): complete — four verbs, explicit `edits`, placeholder body.
- **L3**: not claimed. Claw Code has no draft/prefetch signal and no archive
  event.
- Full checklist, degradation profile (§12.4) and trigger table (§7.5):
  [`docs/protocol-compliance.md`](docs/protocol-compliance.md).

Notable harness fact: `runtime::compact::compact_session` summarises **locally**
(no LLM call), so there are no auxiliary model requests to exclude — the only
model traffic is the main line, and `compact` is emitted from the local rewrite
commit.

## Compatibility

| | |
|---|---|
| Protocol | `agent-hint-protocol` v1.0 |
| Claw Code | 0.1.14 (Rust workspace, `crates/api`) |
| Rust | 1.75+ (no nightly) |
| Dependencies | `serde_json`, `base64`, `sha2` — nothing from the harness |

## Privacy

The crate sends no prompt text, tool output or user content. It only emits an
opaque session id, counters and cache offsets. See [PRIVACY.md](PRIVACY.md).

## License

Apache-2.0.
