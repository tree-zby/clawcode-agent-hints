# Changelog

## 0.1.3

The upstream hook is merged and released, so this crate no longer needs a fork.
[ultraworkers/claw-code#3407](https://github.com/ultraworkers/claw-code/pull/3407)
landed on 2026-11-27 and ships in `v0.1.15`.

- No patch: depend on Claw Code `v0.1.15` or newer. `api::ExtraHeadersHook` and
  `with_extra_headers_provider(...)` are part of the release.
- `patches/0001-api-extra-headers.patch` is archived under `patches/archived/`;
  it targets `ca87526` and must not be applied to `v0.1.15+`.
- Wiring is verified by compiling `integration/clawcode-wiring.rs` against the
  `v0.1.15` tag.
- Protocol crate unchanged.

## 0.1.2

Review follow-up on the upstream PR: `anthropic-beta` and `anthropic-version`
are transport/API-negotiation headers, so the hook must not override them.
Both are now in the reserved list and covered by the unit test. Patch is
333+/11-.

## 0.1.1

The upstream patch is now constructor-injected instead of process-global, which
is the shape a library reviewer expects. The protocol crate itself is unchanged.

- `patches/0001-api-extra-headers.patch`: adds `api::ExtraHeadersHook` and
  `with_extra_headers_provider(...)` on `AnthropicClient`, `OpenAiCompatClient`
  and `ProviderClient`; drops the `static RwLock` and the
  `set_extra_headers_provider` free function.
- The hook ignores transport-owned headers (`authorization`, `content-type`,
  `host`, …) in addition to malformed names and values, so a broken hook cannot
  rewrite credentials or fail a call.
- Upstream patch now carries three tests: invalid/reserved header filtering and
  a raw-TCP wire capture for each provider proving the header reaches the
  request bytes.
- `integration/clawcode-wiring.rs` exports `agent_hint_hook()`; the CLI attaches
  it at client construction with one builder call.

## 0.1.0

First release. Implements the sender side of `agent-hint-protocol` v1.0
(L1 + L2, L3 not claimed) for Claw Code 0.1.14.

- `protocol`: header name, 4 KB budget, six states, priority fold to `{1, 3}`,
  full shape validation (four top-level blocks only).
- `encoder`: base64url without padding, padded input accepted on decode.
- `state`: `start`/`append` derivation, `call_index`, `epoch`, fingerprint-based
  retry reuse, adaptive TTL, wire `msg_offset`, prefix heuristic that treats
  absent text as `None`.
- `manage`: fixed placeholder body, `offload`/`prefetch`/`evict` mapping,
  superseded epoch on `compact`, `resume` using `call_index + 1`.
- `adapter`: `RequestFacts::from_body` for Anthropic and OpenAI-compatible
  bodies, process-wide install, fail-open header generation.
- `patches/0001-api-extra-headers.patch`: generic outbound header hook for
  `crates/api` (`git apply --check` verified, crate type-checked).
- `examples/wire_capture`: real TCP capture of eight requests, decoded with the
  same codec a gateway uses.
