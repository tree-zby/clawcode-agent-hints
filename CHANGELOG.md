# Changelog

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
