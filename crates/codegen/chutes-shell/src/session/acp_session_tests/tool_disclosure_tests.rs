use super::support::*;
use super::*;
use chutes_test_support::sse::{
    chat_completion_script_exact, chat_completions_reasoning_then_tool_call_events,
};
use chutes_test_support::{MockInferenceServer, ScriptedResponse};
use std::sync::Arc;
use std::time::Duration;

/// Build a real Agent through the production builder and install it on the
/// lightweight test actor. The stock test agent bypasses the builder, so it
/// has neither the default catalog nor the disclosure resource.
async fn disclosure_agent() -> chutes_agent::Agent {
    chutes_agent::AgentBuilder::new(
        std::env::temp_dir(),
        Arc::new(chutes_tools::computer::local::LocalTerminalBackend::new()),
        chutes_tools::notification::ToolNotificationHandle::noop(),
    )
    .from_definition(chutes_agent::AgentDefinition::default_chutes_build())
    .build()
    .await
    .expect("default Chutes Build agent")
}

async fn disclosure_actor() -> SessionActor {
    let mut actor = plain_actor().await;
    let agent = disclosure_agent().await;
    *actor.agent.borrow_mut() = agent;
    actor
}

fn names(definitions: &[chutes_tools::types::definition::ToolDefinition]) -> Vec<String> {
    definitions
        .iter()
        .map(|definition| definition.function.name.clone())
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn deferred_tools_are_filtered_then_loaded_by_search_tool() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let actor = disclosure_actor().await;
            let before = names(&actor.prepare_tool_definitions_inner().await);
            assert!(before.contains(&"search_tool".to_string()));
            assert!(!before.contains(&"browser".to_string()));
            assert!(!before.contains(&"generate_media".to_string()));

            actor
                .agent
                .borrow()
                .tool_bridge()
                .call(
                    "search_tool",
                    serde_json::json!({"query": "browser", "limit": 5}),
                    "call-disclosure-1",
                )
                .await
                .expect("search_tool must dispatch");

            let after = names(&actor.prepare_tool_definitions_inner().await);
            assert_eq!(&after[..before.len()], before.as_slice());
            assert_eq!(after.last().map(String::as_str), Some("browser"));
        })
        .await;
}

async fn scripted_disclosure_actor(server: &MockInferenceServer) -> Arc<SessionActor> {
    let sampling_cfg = chutes_sampler::SamplerConfig {
        api_key: Some("test-key".to_string()),
        base_url: server.url(),
        model: "test".to_string(),
        api_backend: chutes_sampler::ApiBackend::ChatCompletions,
        context_window: 256_000,
        max_retries: Some(0),
        idle_timeout_secs: Some(30),
        ..Default::default()
    };
    let (sampler_event_tx, sampler_event_rx) =
        tokio::sync::mpsc::unbounded_channel::<chutes_sampler::SamplingEvent>();
    let sampler_handle = chutes_sampler::SamplerActor::spawn(
        sampling_cfg,
        chutes_sampler::RetryPolicy {
            max_retries: 0,
            ..Default::default()
        },
        sampler_event_tx,
    );
    let (gateway_tx, gateway_rx) =
        tokio::sync::mpsc::unbounded_channel::<chutes_acp_lib::AcpClientMessage>();
    drain_gateway(gateway_rx);
    let (persistence_tx, persistence_rx) = tokio::sync::mpsc::unbounded_channel::<PersistenceMsg>();
    drain_persistence(persistence_rx);
    let mut actor = create_test_actor(0, 256_000, 85, gateway_tx, persistence_tx).await;
    actor.sampler_handle = sampler_handle;
    *actor.agent.borrow_mut() = disclosure_agent().await;
    let mut cfg = actor
        .chat_state_handle
        .get_sampling_config()
        .await
        .expect("test actor has sampling config");
    cfg.base_url = server.url();
    cfg.api_backend = chutes_sampling_types::ApiBackend::ChatCompletions;
    cfg.model = "test".to_string();
    actor.chat_state_handle.update_sampling_config(cfg);
    let mut creds = actor.chat_state_handle.get_credentials().await;
    creds.api_key = Some("test-key".to_string());
    actor.chat_state_handle.update_credentials(creds);
    actor
        .workspace_ops
        .bind_local_session(
            &actor.session_id_string(),
            actor.tool_context.cwd.as_path().to_path_buf(),
            actor.tool_context.hunk_tracker_handle.clone(),
            actor.agent.borrow().tool_bridge().toolset(),
            None,
        )
        .expect("bind_local_session");
    let actor = Arc::new(actor);
    {
        let drainer = actor.clone();
        let mut sampler_event_rx = sampler_event_rx;
        tokio::task::spawn_local(async move {
            while let Some(event) = sampler_event_rx.recv().await {
                drainer.handle_sampling_event(event).await;
            }
        });
    }
    actor
}

fn tool_names(body: &serde_json::Value) -> Vec<&str> {
    body.get("tools")
        .and_then(|tools| tools.as_array())
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| {
                    tool.pointer("/function/name")
                        .and_then(|name| name.as_str())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn search_tool_loads_builtin_for_the_next_model_step_in_the_same_turn() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test runtime");
            tokio::task::LocalSet::new().block_on(&rt, async {
                let server = MockInferenceServer::start().await.expect("mock server");
                server.enqueue_response(
                    "/v1/chat/completions",
                    ScriptedResponse::sse(chat_completions_reasoning_then_tool_call_events(
                        "",
                        "call-disclosure-step-1",
                        "search_tool",
                        r#"{"query":"browser","limit":5}"#,
                        "test",
                    )),
                );
                server.enqueue_response(
                    "/v1/chat/completions",
                    ScriptedResponse::sse(chat_completion_script_exact("done", "test")),
                );
                let actor = scripted_disclosure_actor(&server).await;
                let prompt_blocks = vec![acp::ContentBlock::Text(acp::TextContent::new(
                    "Find the browser tool and report what it does.".to_string(),
                ))];
                let outcome = tokio::time::timeout(
                    Duration::from_secs(60),
                    actor.handle_prompt(
                        "disclosure-turn",
                        prompt_blocks,
                        PromptMode::Agent,
                        None,
                        None,
                        None,
                        None,
                        true,
                        false,
                        None,
                        None,
                        None,
                    ),
                )
                .await
                .expect("turn must finish within timeout");
                assert!(outcome.is_ok(), "turn must succeed: {outcome:?}");

                let bodies: Vec<serde_json::Value> = server
                    .requests()
                    .into_iter()
                    .filter(|request| request.path == "/v1/chat/completions")
                    .filter_map(|request| request.body)
                    .collect();
                assert_eq!(
                    bodies.len(),
                    2,
                    "search_tool and the follow-up are two model steps"
                );
                let first = tool_names(&bodies[0]);
                let second = tool_names(&bodies[1]);
                assert!(first.contains(&"search_tool"));
                assert!(!first.contains(&"browser"));
                assert!(second.contains(&"search_tool"));
                assert!(
                    second.contains(&"browser"),
                    "browser must be advertised on the next step after search_tool"
                );
                assert!(bodies[1].to_string().contains("browser"));
            });
        })
        .expect("spawn large-stack test thread")
        .join()
        .expect("turn test thread");
}
