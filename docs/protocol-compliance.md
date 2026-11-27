# Protocol compliance — `clawcode-agent-hints`

Target: **`agent-hint-protocol` v1.0**, level **L1 + L2** (L3 not claimed).

Harness: [Claw Code](https://github.com/ultraworkers/claw-code) `0.1.15+`
(`rust/` workspace, provider layer in `crates/api`).

## 1. L1 checklist

### Transport (W)

| ID | Requirement | Status | Where |
|---|---|---|---|
| W-01 | Hint only in `X-Agent-Hint`, matched case-insensitively | ✅ | `protocol::HEADER_NAME`, tests in `tests/protocol.rs` |
| W-02 | Request body carries no hint field | ✅ | `examples/wire_capture.rs` asserts `body_has_hint_fields = false` |
| W-03 | base64url, no padding, UTF-8 JSON | ✅ | `encoder::encode` / `decode` |
| W-04 | Single header value, ≤ 4 KB | ✅ | `encoder::encode` rejects `> MAX_HEADER_BYTES` |
| W-05 | Auxiliary requests carry no hint | ✅ | `RequestKind::is_auxiliary`; `tests/adapter.rs` |
| W-06 | No session identity → no hint | ✅ | `HintAdapter::try_headers` returns `None` without a session id |
| W-07 | Retry reuses the same hint, `call_index` unchanged | ✅ | fingerprint reuse in `HintSession::build`; `tests/state.rs` |

### Shape

| ID | Requirement | Status |
|---|---|---|
| S-01 | Top level contains only `session` / `context_management` / `priority_control` / `cache_control` | ✅ `protocol::validate` |
| S-02 | Ordinary request: `session.state ∈ {start, append}` | ✅ |
| S-03 | Ordinary request never carries `context_management` | ✅ |
| S-04 | Manage request: `manage_request` is boolean `true` and exactly one edit | ✅ |
| S-05 | `edits[0].target == "session"`, type matches the verb | ✅ `State::edit` |
| S-06 | `priority.level` ∈ {1,3}, paired with the matching reason | ✅ `Priority` |
| S-07 | `cache_control` uses only `type` / `ttl_s` / `msg_offset` | ✅ |

### Values

| ID | Requirement | Status |
|---|---|---|
| V-01 | `call_index` starts at 1 and is monotonic (retries excluded) | ✅ |
| V-02 | `msg_offset` is the **wire** message count, not a token offset | ✅ `RequestView::messages.len()` |
| V-03 | `ttl_s` within [60, 3600] | ✅ clamped |
| V-04 | No `cache_control` on the first request after a rewrite | ✅ `after_rewrite` |
| V-05 | No static prefix claim on a cold signature | ✅ `last_signature` check |

## 2. L2 checklist

| ID | Requirement | Status |
|---|---|---|
| M-01 | `pause` → `offload`, `resume` → `prefetch`, `stop`/`compact` → `evict` | ✅ |
| M-02 | Manage body is the fixed placeholder `{model, messages: [], stream: false}` | ✅ `ManageClient::build` |
| M-03 | Manage requests carry no `priority_control` / `cache_control` | ✅ |
| M-04 | `compact` carries the **superseded** epoch; the next ordinary request uses `epoch + 1` | ✅ `ManageClient::compact` |
| M-05 | `resume` uses `call_index + 1`, other verbs `max(1, call_index)` | ✅ |
| M-06 | An unresolved manage result isolates the session | ✅ `HintSession::isolate` / `assert_ready` |
| M-07 | HTTP 2xx is not treated as KV completion (state is not advanced by transport) | ✅ |

## 3. L3 — not claimed

Claw Code exposes no draft/token-prefetch signal and no archive/delete event for
a live session, so an early `resume` and an archive-triggered `stop` cannot be
derived without inventing one. L3 is therefore out of scope.

## 4. §7.5 Trigger source register

| state | Trigger in this harness | Required | Degradation when missing |
|---|---|---|---|
| `start` / `append` | main-line model request dispatch; `start` only for a genuinely fresh session (`call_index == 1`, no history, not adopted) | yes | none |
| `pause` | no idle/away signal in the CLI; emitted only by an explicit host call (`HintAdapter::lifecycle_request(…, Pause)`) | level-dependent | not sent |
| `resume` | explicit host call before re-entering a paused session | level-dependent | session just continues with `append` |
| `stop` | CLI session teardown (`/clear`, process exit) | level-dependent | only sent when the host destroys the session |
| `compact` | committed local rewrite in `runtime::compact::compact_session`; host calls `HintAdapter::compact_request` after it returns `CompactionResult` | level-dependent | no `compact` sent; KV is not evicted |

## 5. §12.4 Degradation profile

| Missing capability | Degradation used here | Impact |
|---|---|---|
| No manage egress | Not applicable — manage requests are supported | — |
| No persistent event log | In-process counters (`call_index`, `epoch`) | `call_index` resets on restart; `epoch` is never fabricated; snapshot/restore is available for hosts that persist it |
| No user-input boundary | Backwards walk over messages (`derive_turn_opening`) | A turn with no trailing user message (e.g. an adopted session) is prioritised as 1 |
| No interval observation | Host passes `now`; otherwise TTL = 600 | Adaptive TTL is opt-in per request |
| No draft signal | `resume` only immediately before the request | No prefetch lead time |
| No archive event | `stop` only on session teardown | Archived sessions keep KV until deleted |
| Cannot estimate prefix reliably | Local CJK/4-chars-per-token heuristic, 128-token floor | May under-claim `cache_control` for unusual scripts |

## 6. Harness-specific facts

1. **Compaction is local.** `runtime::compact::compact_session` builds the summary
   without a model call, so the only model traffic is the main line. The adapter's
   `RequestKind::Compaction` path still exists (and is covered by
   `tests/adapter.rs` and the capture) for hosts that add an LLM summariser later.
2. **The header hook is upstream.** Since `v0.1.15`, `crates/api` exposes
   `with_extra_headers_provider` on both provider clients and on
   `ProviderClient` (ultraworkers/claw-code#3407). The hook is optional, generic
   and carries no protocol knowledge; this crate supplies the protocol side.
3. **`count_tokens` is not a model call** and is deliberately left unannotated.
4. **No per-task message rebuild.** Unlike CrewAI, Claw Code keeps a growing
   transcript, so `msg_offset` grows monotonically within an epoch.
5. **`system` is out of band.** Anthropic sends the system prompt as a top-level
   `system` field, not as a `messages[]` entry. It is counted for the 128-token
   cache floor (`RequestFacts::system_text`) but never added to `msg_offset`,
   which stays the wire message count.
6. **The header hook sees the body in-process.** `ExtraHeadersContext::body` is
   the already-built JSON body, handed to the host's closure inside the same
   process. The adapter only reads `messages[].role`, content block types,
   `tools[].name` and `system` to derive counts; no prompt text is placed in the
   header or sent anywhere else.
