use std::sync::Arc;

use clawcode_agent_hints::{
    decode, hint_header_for, install, HintAdapter, HintConfig, MessageView, RequestFacts,
    RequestKind, State,
};

fn facts(kind: RequestKind) -> RequestFacts {
    RequestFacts {
        provider: "anthropic".to_string(),
        model: "claude-sonnet-4".to_string(),
        messages: vec![MessageView::new("user", "hello, world")],
        tools: vec!["Read".to_string()],
        kind: Some(kind),
        system_text: None,
        now: None,
    }
}

fn make_adapter() -> HintAdapter {
    HintAdapter::new(
        Some("ah-adapter".to_string()),
        HintConfig {
            cache_min_prefix_tokens: 0,
            ..HintConfig::default()
        },
    )
    .expect("adapter")
}

#[test]
fn headers_decode_to_the_start_hint() {
    let adapter = make_adapter();
    let header = adapter
        .try_headers(&facts(RequestKind::Turn))
        .unwrap()
        .unwrap();
    assert_eq!(header.name, "X-Agent-Hint");
    let decoded = decode(&header.value).unwrap();
    assert_eq!(decoded["session"]["session_id"], "ah-adapter");
    assert_eq!(decoded["session"]["state"], "start");
}

#[test]
fn auxiliary_kinds_are_hint_free() {
    let adapter = make_adapter();
    for kind in [RequestKind::Compaction, RequestKind::SideQuestion] {
        assert!(adapter.try_headers(&facts(kind)).unwrap().is_none());
    }
    assert_eq!(adapter.snapshot().call_index, 0);
}

#[test]
fn hint_failures_fail_open() {
    let adapter = make_adapter();
    adapter.isolate();
    assert!(adapter.headers(&facts(RequestKind::Turn)).is_none());
    adapter.clear_isolation();
    assert!(adapter.headers(&facts(RequestKind::Turn)).is_some());
}

#[test]
fn a_compaction_request_carries_the_superseded_epoch_and_a_placeholder_body() {
    let adapter = make_adapter();
    let _ = adapter.headers(&facts(RequestKind::Turn)).unwrap();
    adapter.note_accepted();
    let client =
        clawcode_agent_hints::ManageClient::new("https://gateway.example", "claude-sonnet-4");
    let request = adapter.compact_request(&client).unwrap();

    let decoded = request
        .headers
        .iter()
        .find(|(name, _)| name == "X-Agent-Hint")
        .map(|(_, value)| decode(value).unwrap())
        .expect("hint header");
    assert_eq!(decoded["session"]["state"], "compact");
    assert_eq!(decoded["session"]["epoch"], 0);
    assert_eq!(
        request.body,
        "{\"messages\":[],\"model\":\"claude-sonnet-4\",\"stream\":false}"
    );
    assert_eq!(adapter.snapshot().epoch, 1);

    let next = decode(&adapter.headers(&facts(RequestKind::Turn)).unwrap().value).unwrap();
    assert_eq!(next["session"]["epoch"], 1);
    assert!(next.get("cache_control").is_none());
}

#[test]
fn lifecycle_requests_keep_the_resume_call_index_convention() {
    let adapter = make_adapter();
    let _ = adapter.headers(&facts(RequestKind::Turn)).unwrap();
    let client = clawcode_agent_hints::ManageClient::new("https://gateway.example", "m");
    let resume = adapter.lifecycle_request(&client, State::Resume).unwrap();
    let decoded = decode(
        &resume
            .headers
            .iter()
            .find(|(name, _)| name == "X-Agent-Hint")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(decoded["session"]["state"], "resume");
    assert_eq!(decoded["session"]["call_index"], 2);
    assert_eq!(
        decoded["context_management"]["edits"][0]["type"],
        "prefetch"
    );
}

#[test]
fn facts_from_an_anthropic_body_count_messages_not_blocks() {
    let body = serde_json::json!({
        "model": "claude-sonnet-4",
        "system": [{"type": "text", "text": "You are Claw Code."}],
        "messages": [
            {"role": "user", "content": [{"type": "text", "text": "list the crates"}]},
            {"role": "assistant", "content": [
                {"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}
            ]},
            {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": "api, runtime"}
            ]}
        ],
        "tools": [{"name": "Bash"}, {"name": "Read"}],
    });
    let facts = RequestFacts::from_body("anthropic", "claude-sonnet-4", &body);
    assert_eq!(facts.messages.len(), 3);
    assert!(facts.messages[1].has_tool_call);
    assert!(facts.messages[2].has_tool_result);
    assert_eq!(facts.tools, vec!["Bash".to_string(), "Read".to_string()]);
    assert_eq!(facts.system_text.as_deref(), Some("You are Claw Code."));
    assert_eq!(facts.view().messages.len(), 3);
}

#[test]
fn the_global_install_is_used_by_the_patched_client() {
    let adapter = Arc::new(make_adapter());
    install(adapter.clone()).expect("first install wins");
    let (name, value) = hint_header_for(&facts(RequestKind::Turn)).expect("installed hint");
    assert_eq!(name, "X-Agent-Hint");
    assert_eq!(
        decode(&value).unwrap()["session"]["session_id"],
        "ah-adapter"
    );
    // A second install must not replace the first adapter.
    assert!(install(Arc::new(make_adapter())).is_err());
}
