use crate::agent::config::{Config as AgentConfig, ModelEntry};
use crate::agent::init::{bootstrap_with_cancel, exit_on_config_error};
use crate::agent::mvp_agent::MvpAgent;
use crate::agent::remote_config::{ModelFetchAuth, prefetch_models_blocking};
use crate::leader::CursorWorkerStartArgs;
use crate::leader::protocol::InternalMethod;
use crate::util::chutes_home;
use agent_client_protocol as acp;
use chutes_acp_lib::{
    AcpAgentGatewayReceiver as GatewayReceiver, AcpAgentGatewaySender as GatewaySender,
    LineBufferedRead,
};
#[cfg(test)]
use chutes_login::AuthMode;
use chutes_login::{AuthManager, ChutesAuth, LoginConfig, run_auth_flow};
use parking_lot::Mutex;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, simplex};
use tokio::sync::{Mutex as TokioMutex, mpsc};
use tokio::time::Duration;
use tokio_util::compat::{TokioAsyncReadCompatExt as _, TokioAsyncWriteCompatExt as _};
use tracing::{debug, info, warn};
const MAX_BUFFER_SIZE: usize = 8 * 1024 * 1024;
use indexmap::IndexMap;
/// Bounded wait for the leader flock when it is held but no socket is bound yet.
/// Causes: a spawner mid-handoff, an old-flow client holding the flock across its ~10s spawn window, or a same-version sibling briefly holding it.
/// Exceeds that old-flow window so a legitimately-spawning peer wins the race.
const LEADER_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(15);
/// Holds the agent past `drop(local_set)`; see `LocalRef`. Declared before the `LocalSet` so an unwind keeps that order.
type AgentKeepalive = Rc<std::cell::RefCell<Option<Rc<MvpAgent>>>>;
/// Spawn the agent inside a LocalSet and return a handle to the I/O future.
fn spawn_agent_local(
    agent_config: AgentConfig,
    auth_manager: Arc<AuthManager>,
    prefetched_models: Option<IndexMap<String, ModelEntry>>,
    boot: Option<crate::agent::init::BootstrapPrefetch>,
    memory_config: Option<crate::config::MemoryConfig>,
    outgoing: impl futures::AsyncWrite + Unpin + 'static,
    incoming: impl futures::AsyncRead + Unpin + 'static,
    keepalive: &AgentKeepalive,
) -> impl std::future::Future<Output = Result<(), acp::Error>> {
    let (gw_tx, gw_rx) = tokio::sync::mpsc::unbounded_channel();
    let gateway = GatewaySender::new(gw_tx);
    let mut agent = MvpAgent::new(
        gateway,
        &agent_config,
        auth_manager,
        prefetched_models,
        boot,
    )
    .unwrap_or_else(exit_on_config_error);
    agent.models_manager.spawn_background_refresh();
    if let Some(mc) = memory_config {
        agent.set_memory_config(mc);
    }
    let agent = Rc::new(agent);
    *keepalive.borrow_mut() = Some(Rc::clone(&agent));
    let incoming = LineBufferedRead::spawn_local(incoming);
    let (conn, handle_io) = acp::AgentSideConnection::new(agent, outgoing, incoming, |fut| {
        tokio::task::spawn_local(fut);
    });
    tokio::task::spawn_local(
        GatewayReceiver::new(gw_rx, conn)
            .with_on_meta(chutes_otel::span_from_meta_traceparent)
            .run(),
    );
    handle_io
}
fn internal_reload_request_line(
    id: &str,
    method: InternalMethod,
    params: serde_json::Value,
) -> String {
    crate::leader::protocol::internal_request_line(id, method, params)
}
/// Start a skills file watcher and wire it to inject `chutes.ai/internal/reload_skills` messages into the shared ACP incoming stream.
/// The messages fire when SKILL.md files change on disk.
/// Returns the watcher task, or `None` if no directories could be watched.
fn spawn_skills_file_watcher<W>(
    acp_incoming_tx: &Arc<TokioMutex<W>>,
    skills_paths: &[String],
) -> Option<tokio::task::JoinHandle<()>>
where
    W: tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let cwd = std::env::current_dir().unwrap_or_default();
    let workspace_user_dir = chutes_agent::prompt::workspace_user::optional_workspace_user_dir();
    let (mut watcher, mut skills_rx) = crate::config::watcher::SkillsFileWatcher::start(
        Some(cwd.as_path()),
        workspace_user_dir.as_deref(),
        skills_paths,
    )?;
    let skills_tx = acp_incoming_tx.clone();
    let task = tokio::spawn(async move {
        while let Some(change) = skills_rx.recv().await {
            let created_discovery_dir = watcher.refresh_new_discovery_dirs();
            let (id, method) = match change {
                crate::config::watcher::DiscoveryChange::Skills if !created_discovery_dir => {
                    info!("Skill directory changed on disk, reloading skills for all sessions");
                    ("skills-reload", InternalMethod::ReloadSkills)
                }
                crate::config::watcher::DiscoveryChange::Skills => {
                    info!("Discovery directory created on disk, reloading skills and workflows");
                    ("skills-reload", InternalMethod::ReloadSkills)
                }
                crate::config::watcher::DiscoveryChange::Workflows => {
                    info!(
                        "Workflow directory changed on disk, re-advertising commands for all sessions"
                    );
                    ("workflows-reload", InternalMethod::ReloadWorkflows)
                }
            };
            let line = internal_reload_request_line(id, method, serde_json::json!({}));
            let mut tx = skills_tx.lock().await;
            if let Err(e) = tx.write_all(line.as_bytes()).await {
                warn!(
                    error = %e,
                    "failed to inject skills reload into ACP stream"
                );
            }
        }
    });
    Some(task)
}
/// Register the process-lifetime runtime for shared filesystem watchers ([`chutes_fsnotify::shared`]).
/// Their event loops then run on a runtime that outlives individual sessions (each session builds its own short-lived runtime).
/// Idempotent; safe to call from every agent entrypoint.
fn register_fs_watch_runtime() {
    chutes_fsnotify::set_runtime_handle(tokio::runtime::Handle::current());
}
#[tracing::instrument(level = "debug", skip_all)]
pub async fn run_stdio_agent(
    agent_config: &AgentConfig,
    prefetched_models: Option<IndexMap<String, ModelEntry>>,
    memory_config: Option<crate::config::MemoryConfig>,
) -> anyhow::Result<()> {
    register_fs_watch_runtime();
    if let Err(error) = chutes_tty_utils::kill_current_process_on_parent_death() {
        tracing::warn!(
            %error,
            "failed to bind to parent death; agent will not die with its \
             parent — stdin EOF remains the only cleanup"
        );
    }
    chutes_telemetry::unified_log::set_version(chutes_version::VERSION);
    chutes_file_utils::queue::cleanup_orphaned_uploads(
        &chutes_home::chutes_home(),
        chutes_file_utils::queue::DEFAULT_MAX_AGE,
    );
    if let Ok(version) = std::env::var("CHUTES_BUILD_CLIENT_VERSION") {
        crate::unified_log::info(
            "CHUTES_BUILD_CLIENT_VERSION",
            None,
            Some(serde_json::json!({ "version": version })),
        );
    }
    let _total_timer = crate::instrumentation_timer!("startup.stdio_agent_total");
    let outgoing = tokio::io::stdout().compat_write();
    let mut agent_config = agent_config.clone();
    let (acp_incoming_rx, acp_incoming_tx) = simplex(MAX_BUFFER_SIZE);
    let incoming = acp_incoming_rx.compat();
    let acp_incoming_tx = Arc::new(TokioMutex::new(acp_incoming_tx));
    let stdin_tx = acp_incoming_tx.clone();
    let (stdin_closed_tx, stdin_closed_rx) = tokio::sync::oneshot::channel();
    let mut stdin_lines = chutes_acp_lib::spawn_stdin_line_reader();
    tokio::spawn(async move {
        while let Some(line) = stdin_lines.recv().await {
            let mut tx = stdin_tx.lock().await;
            if tx.write_all(&line).await.is_err() {
                break;
            }
        }
        let _ = stdin_closed_tx.send(());
    });
    let _skills_watcher = spawn_skills_file_watcher(&acp_incoming_tx, &agent_config.skills.paths);
    let agent_keepalive = AgentKeepalive::default();
    let local_set = tokio::task::LocalSet::new();
    let agent_cancel = tokio_util::sync::CancellationToken::new();
    let _cancel_on_exit = agent_cancel.clone().drop_guard();
    let cancel_for_agent = agent_cancel.clone();
    let keepalive_for_spawn = Rc::clone(&agent_keepalive);
    let result = local_set
        .run_until(async move {
            let simplex_tx = acp_incoming_tx;
            tokio::task::spawn_local(async move {
                let _ = stdin_closed_rx.await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                let mut tx = simplex_tx.lock().await;
                let _ = tx.shutdown().await;
            });
            let auth_manager = Arc::new(agent_config.create_auth_manager());
            auth_manager.start_proactive_refresh(cancel_for_agent.clone());
            auth_manager.start_system_power_listener();
            chutes_cloud_config::managed_config::ensure_managed_policy_present(&auth_manager).await;
            let boot = crate::agent::init::resolve_boot_startup_settings(
                &mut agent_config,
                &cancel_for_agent,
                prefetched_models.is_none(),
                auth_manager.current(),
            )
            .await?;
            apply_otel_config(&auth_manager, &agent_config.login_config);
            let handle_io = spawn_agent_local(
                agent_config,
                auth_manager,
                prefetched_models,
                Some(boot),
                memory_config,
                outgoing,
                incoming,
                &keepalive_for_spawn,
            );
            handle_io.await?;
            Ok::<(), anyhow::Error>(())
        })
        .await;
    agent_cancel.cancel();
    crate::terminal::pty_session::close_all().await;
    chutes_telemetry::session_ctx::drain_at_process_exit().await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    result
}
/// Whether the leader's shared [`AuthManager`] should be (re)seeded with the startup-resolved `session`. Staleness is compared by `create_time`, which is always present and bumped on every mint/refresh/login.
/// The narrow "seed only when empty" predicate was insufficient. On a read-only disk, login's `update()` falls back to in-memory-only.
/// The freshly constructed manager can then load an *older* scope entry from disk that login could not overwrite. Seeding only when empty would pin the manager (and its 401 recovery) to that stale snapshot. Never clobbers an equal-or-fresher token: the same key (already in sync) or a token whose `create_time` is newer.
fn should_seed_shared_session(existing: Option<&ChutesAuth>, session: &ChutesAuth) -> bool {
    match existing {
        None => true,
        Some(existing) => {
            existing.key != session.key && session.create_time >= existing.create_time
        }
    }
}
/// Close the external-OTEL gate before telemetry init; see [`crate::agent::otel_gate`].
pub fn suppress_otel() {
    crate::agent::otel_gate::suppress();
}
/// Startup external-OTEL gate for an in-process (embedded) agent.
/// Mirrors the leader startup gate so the pager process is fail-closed by construction at the agent boundary.
pub fn apply_otel_config(auth_manager: &AuthManager, login_config: &LoginConfig) {
    suppress_otel();
    let has_session = auth_manager.current().is_some() || auth_manager.read_disk_auth().is_some();
    if crate::agent::otel_gate::should_open_at_startup(crate::agent::otel_gate::StartupGate {
        channel: crate::agent::otel_gate::resolved_policy_channel(),
        has_session,
        session_pending: crate::agent::otel_gate::is_session_pending(has_session, login_config),
    }) {
        crate::agent::otel_gate::open_at_startup();
    }
}
/// Boot-time switches of [`run_leader`], set by `chutes-build agent leader` flags.
pub struct LeaderRunOptions {
    /// Keep serving after the last IPC client disconnects (devbox / systemd leaders).
    pub no_exit_on_disconnect: bool,
    pub memory_config: Option<crate::config::MemoryConfig>,
    /// Start the worker door after readiness; `None` defers to `[cursor_worker] auto_start`.
    /// Inert on a build without worker support.
    pub cursor_worker: Option<CursorWorkerStartArgs>,
}
/// Another process is wedged inside its own open+flock of the leader lock (stalled Chutes Build home). Only `tracing`
/// here: a socket probe, pid read, or log open under the Chutes Build home could wedge this process too. Best effort: a
/// client-spawned leader's stderr is `$CHUTES_BUILD_HOME/leader.log`, so even this line can park in `write(2)` there.
fn refuse_in_flight_leader_lock(e: crate::leader::LockError) -> anyhow::Error {
    tracing::error!(
        error = %e,
        "leader lock acquisition already in flight in another process (stalled filesystem?); exiting without touching the lock"
    );
    anyhow::Error::new(e).context("refusing to start a second leader-lock acquirer")
}
/// Run the agent in leader mode, accepting IPC connections from multiple clients over a local socket.
/// The IPC server is started (`tokio::spawn`); the socket is bound HERE, before auth.
/// Bounded non-interactive auth (no blocking model/settings prefetch; those stream in after readiness). `None` (BYOK / no session) is not an error.
#[tracing::instrument(level = "debug", skip_all)]
pub async fn run_leader(
    agent_config: &AgentConfig,
    options: LeaderRunOptions,
) -> anyhow::Result<()> {
    use crate::leader::roster_merge::{ExternalRoster, RosterListMerge, run_changed_notifier};
    use crate::leader::{
        LeaderLock, LeaderServerControlState, LeaderServerMetadata, LockError, ShutdownReason,
        compute_ws_url_suffix, run_leader_server,
    };
    use tokio::sync::watch;
    use tokio_util::sync::CancellationToken;
    let LeaderRunOptions {
        no_exit_on_disconnect,
        memory_config,
        cursor_worker: cursor_worker_boot,
    } = options;
    register_fs_watch_runtime();
    chutes_telemetry::unified_log::set_version(chutes_version::VERSION);
    let mut agent_config = agent_config.clone();
    agent_config.mode = crate::agent::config::AgentMode::Leader;
    let ws_url = &agent_config.login_config.ws_url;
    let mut lock = LeaderLock::new(ws_url);
    let socket_path = lock.socket_path().clone();
    match lock.try_acquire() {
        Err(e @ LockError::AcquireInProgress { .. }) => {
            return Err(refuse_in_flight_leader_lock(e));
        }
        Ok(true) => {
            lock.write_pid()?;
            debug!("Acquired leader lock, proceeding as leader");
        }
        Ok(false) => {
            if crate::leader::listener_is_ready(&socket_path) {
                info!(
                    "Another process holds the leader lock with a bound socket ({}). \
                     Exiting so the client adopts it.",
                    socket_path.display()
                );
                return Err(anyhow::anyhow!(
                    "Another leader already holds the lock at {}",
                    socket_path.display()
                ));
            }
            match lock.acquire_reopen_timeout(LEADER_ACQUIRE_TIMEOUT).await {
                Err(e @ LockError::AcquireInProgress { .. }) => {
                    return Err(refuse_in_flight_leader_lock(e));
                }
                Ok(()) => {
                    lock.write_pid()?;
                    debug!("Acquired leader lock after bounded wait, proceeding as leader");
                }
                Err(LockError::Timeout { .. }) => {
                    info!(
                        "Timed out waiting for the leader lock ({}). Exiting so the \
                         client adopts whoever won it.",
                        socket_path.display()
                    );
                    return Err(anyhow::anyhow!(
                        "Timed out acquiring leader lock at {}",
                        socket_path.display()
                    ));
                }
                Err(e) => {
                    return Err(anyhow::anyhow!("Failed to acquire leader lock: {}", e));
                }
            }
        }
        Err(e) => return Err(anyhow::anyhow!("Failed to acquire leader lock: {}", e)),
    }
    lock.cleanup_socket()?;
    info!("Leader server starting");
    tokio::task::spawn_blocking(|| {
        chutes_file_utils::queue::cleanup_orphaned_uploads(
            &chutes_home::chutes_home(),
            chutes_file_utils::queue::DEFAULT_MAX_AGE,
        );
    });
    let (ipc_to_agent_tx, mut ipc_to_agent_rx) = mpsc::unbounded_channel::<String>();
    let (agent_to_ipc_tx, agent_to_ipc_rx) = mpsc::unbounded_channel::<String>();
    let (acp_incoming_rx, acp_incoming_tx) = simplex(MAX_BUFFER_SIZE);
    let (acp_outgoing_rx, acp_outgoing_tx) = simplex(MAX_BUFFER_SIZE);
    let incoming = acp_incoming_rx.compat();
    let outgoing = acp_outgoing_tx.compat_write();
    let acp_incoming_tx = Arc::new(TokioMutex::new(acp_incoming_tx));
    let cancel = CancellationToken::new();
    let _cancel_on_exit = cancel.clone().drop_guard();
    let (ready_tx, ready_rx) = watch::channel(false);
    let (shutdown_tx, _shutdown_reason_rx) = watch::channel(ShutdownReason::Manual);
    let client_count = Arc::new(AtomicUsize::new(0));
    let agent_busy = Arc::new(AtomicBool::new(false));
    let agent_activity = crate::agent::activity::AgentActivity::default();
    let external_roster = ExternalRoster::new();
    let control_state = LeaderServerControlState::new(LeaderServerMetadata {
        pid: std::process::id(),
        socket_path: socket_path.clone(),
        lock_path: lock.lock_path().clone(),
        ws_url_suffix: compute_ws_url_suffix(ws_url),
        leader_binary_version: chutes_version::VERSION.to_string(),
    })
    .with_default_hub_url(agent_config.hub.url.clone())
    .with_cursor_worker(
        agent_config.cursor_worker.clone(),
        agent_config.hub.url.clone(),
        chutes_home::chutes_home(),
        external_roster.clone(),
    );
    let workspace_control = control_state.workspace.clone();
    let cursor_worker_control = control_state.cursor_worker.clone();
    let leader_pid = control_state.metadata.pid;
    let ipc_server_cancel = cancel.clone();
    let socket_path_for_server = socket_path.clone();
    let client_count_for_server = client_count.clone();
    let agent_busy_for_server = agent_busy.clone();
    let agent_activity_for_server = agent_activity.clone();
    let shutdown_tx_for_server = shutdown_tx.clone();
    let ipc_handle = tokio::spawn(async move {
        if let Err(e) = run_leader_server(
            socket_path_for_server,
            ipc_to_agent_tx,
            agent_to_ipc_rx,
            ipc_server_cancel,
            no_exit_on_disconnect,
            client_count_for_server,
            agent_busy_for_server,
            agent_activity_for_server,
            ready_rx,
            shutdown_tx_for_server,
            None,
            control_state,
        )
        .await
        {
            warn!(error = ?e, "Leader server error");
        }
    });
    let socket_ready_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while !crate::leader::listener_is_ready(&socket_path) {
        if tokio::time::Instant::now() >= socket_ready_deadline {
            return Err(anyhow::anyhow!(
                "Timeout waiting for IPC socket to be created"
            ));
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    debug!("IPC socket created");
    let _lock = lock;
    let ctx = &agent_config.login_config;
    suppress_otel();
    let auth: Option<ChutesAuth> =
        chutes_login::try_noninteractive_auth_no_mint(ctx, agent_config.endpoints.proxy_url())
            .await;
    let has_session = auth.is_some()
        || agent_config
            .create_auth_manager()
            .read_disk_auth()
            .is_some();
    let session_pending =
        crate::agent::otel_gate::is_session_pending(has_session, &agent_config.login_config);
    let policy_channel =
        crate::agent::otel_gate::policy_channel_for(&agent_config.endpoints.proxy_url());
    if crate::agent::otel_gate::should_open_at_startup(crate::agent::otel_gate::StartupGate {
        channel: policy_channel,
        has_session,
        session_pending,
    }) {
        info!(
            channel = ?policy_channel,
            has_session,
            session_pending,
            "Opening external-OTEL gate at startup: no fleet policy is pending for this leader"
        );
        crate::agent::otel_gate::open_at_startup();
    }
    let _ = ready_tx.send(true);
    info!(
        "Leader ready: local-only boot (model/settings refresh runs in background), ACP forwarding enabled"
    );
    let agent_keepalive = AgentKeepalive::default();
    let local_set = tokio::task::LocalSet::new();
    let mut agent_config_for_spawn = agent_config.clone();
    agent_config_for_spawn.remote_settings = None;
    let keepalive_for_spawn = Rc::clone(&agent_keepalive);
    crate::util::config::sync_campaign_fields(&mut agent_config_for_spawn);
    let agent_to_ipc_tx_clone = agent_to_ipc_tx.clone();
    let cancel_clone = cancel.clone();
    let shared_auth_manager = Arc::new(agent_config_for_spawn.create_auth_manager());
    shared_auth_manager.start_proactive_refresh(cancel_clone.clone());
    shared_auth_manager.start_system_power_listener();
    if let Some(session) = auth.as_ref()
        && should_seed_shared_session(shared_auth_manager.current_or_expired().as_ref(), session)
    {
        shared_auth_manager.hot_swap(session.clone());
    }
    workspace_control.set_auth_manager(shared_auth_manager.clone());
    cursor_worker_control.set_auth_manager(shared_auth_manager.clone());
    let auth_manager_for_agent = shared_auth_manager.clone();
    let auth_manager_for_config = shared_auth_manager.clone();
    let auth_manager_for_mint = shared_auth_manager.clone();
    chutes_cloud_config::managed_config::ensure_managed_policy_present(&auth_manager_for_agent)
        .await;
    let boot = crate::agent::init::resolve_boot_startup_settings(
        &mut agent_config_for_spawn,
        &cancel_clone,
        true,
        auth_manager_for_agent.current(),
    )
    .await?;
    let (agent_config_for_spawn, shared_models_manager) = match bootstrap_with_cancel(
        &agent_config_for_spawn,
        &auth_manager_for_agent,
        None,
        &cancel_clone,
        Some(boot),
    ) {
        Ok(v) => v,
        Err(e @ crate::agent::init::BootstrapError::Cancelled) => return Err(e.into()),
        Err(e) => exit_on_config_error(e),
    };
    shared_models_manager.spawn_background_refresh();
    let models_manager_for_agent = shared_models_manager.clone();
    let models_manager_for_config = shared_models_manager;
    let recursive_config_watch_enabled = {
        let user_cfg = crate::config::load_from_disk().ok();
        let requirements = crate::agent::config::read_requirements_toml();
        crate::util::config::resolve_mcp_recursive_config_watch(
            requirements.as_ref(),
            user_cfg.as_ref(),
            None,
        )
    };
    local_set
        .run_until(async move {
            let (config_watcher_path_tx, config_watcher_path_rx_opt) = if recursive_config_watch_enabled {
                let (tx, rx) = mpsc::unbounded_channel::<std::path::PathBuf>();
                (Some(tx), Some(rx))
            } else {
                (None, None)
            };
            let mut config_watcher_path_rx = config_watcher_path_rx_opt;
            let agent_config_watcher_path_tx = config_watcher_path_tx.clone();
            let agent_activity_for_agent = agent_activity.clone();
            tokio::task::spawn_local(async move {
                let (gw_tx, gw_rx) = tokio::sync::mpsc::unbounded_channel();
                let gateway = GatewaySender::new(gw_tx);
                let mut agent = MvpAgent::with_models(
                    gateway,
                    &agent_config_for_spawn,
                    auth_manager_for_agent,
                    models_manager_for_agent,
                );
                agent.set_activity(agent_activity_for_agent);
                if let Some(mc) = memory_config {
                    agent.set_memory_config(mc);
                }
                if let Some(tx) = agent_config_watcher_path_tx {
                    agent.set_config_watcher_path_tx(tx);
                }
                let agent = Rc::new(agent);
                *keepalive_for_spawn.borrow_mut() = Some(Rc::clone(&agent));
                let incoming = LineBufferedRead::spawn_local(incoming);
                let (conn, handle_io) = acp::AgentSideConnection::new(
                    agent,
                    outgoing,
                    incoming,
                    |fut| {
                        tokio::task::spawn_local(fut);
                    },
                );
                tokio::task::spawn_local(
                    GatewayReceiver::new(gw_rx, conn)
                        .with_on_meta(chutes_otel::span_from_meta_traceparent)
                        .run(),
                );
                if let Err(e) = handle_io.await {
                    warn!(error = ?e, "Agent I/O handler error");
                }
                info!("Agent task completed");
            });
            let roster_merge = Rc::new(RosterListMerge::new(external_roster.clone()));
            let acp_incoming_tx_ipc = acp_incoming_tx.clone();
            let roster_merge_ipc = roster_merge.clone();
            tokio::task::spawn_local(async move {
                while let Some(msg) = ipc_to_agent_rx.recv().await {
                    roster_merge_ipc.observe_inbound(&msg);
                    let mut tx = acp_incoming_tx_ipc.lock().await;
                    if tx.write_all(msg.as_bytes()).await.is_err()
                        || tx.write_all(b"\n").await.is_err()
                    {
                        warn!("Failed to write IPC message to agent");
                        break;
                    }
                }
            });
            let fan_out = {
                let agent_to_ipc_tx = agent_to_ipc_tx_clone;
                move |msg: String| {
                    let _ = agent_to_ipc_tx.send(msg);
                }
            };
            let fan_out_agent = fan_out.clone();
            let roster_merge_out = roster_merge.clone();
            tokio::task::spawn_local(async move {
                let mut reader = BufReader::new(acp_outgoing_rx);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line).await {
                        Ok(0) => break,
                        Ok(_) => {
                            let msg = line.trim_end_matches(['\r', '\n']);
                            if !msg.is_empty() {
                                fan_out_agent(
                                    roster_merge_out.filter_outbound(msg).into_owned(),
                                );
                            }
                        }
                        Err(e) => {
                            warn!(error = ?e, "Error reading from agent outgoing stream");
                            break;
                        }
                    }
                }
            });
            tokio::task::spawn_local(run_changed_notifier(external_roster, fan_out));
            if session_pending {
                let mint_auth_manager = auth_manager_for_mint;
                let mint_cancel = cancel_clone.clone();
                tokio::task::spawn_local(async move {
                    tokio::select! {
                        biased;
                        _ = mint_cancel.cancelled() => {}
                        minted = chutes_login::mint_session_noninteractive(&mint_auth_manager)
                            => match minted {
                            Some(session) => info!(
                                is_chutes = session.is_chutes_auth(),
                                "background cold-mint acquired a session post-readiness"
                            ),
                            None => warn!(
                                "background cold-mint found no session; leader remains session-less"
                            ),
                        },
                    }
                });
            }
            {
                let control = cursor_worker_control;
                let cancel = cancel_clone.clone();
                tokio::task::spawn_local(async move {
                    control.start_at_boot(cursor_worker_boot, &cancel, leader_pid).await;
                });
            }
            let leader_cancel = cancel_clone.clone();
            let cwd_for_watcher = std::env::current_dir().unwrap_or_default();
            let mut watch_paths = crate::config::find_project_configs(&cwd_for_watcher);
            watch_paths
                .extend(crate::util::config::mcp_json_candidate_paths(&cwd_for_watcher));
            if let Some(home) = chutes_dirs::home_dir() {
                watch_paths.push(home.join(".claude.json"));
            }
            let auth_scope = agent_config.login_config.auth_scope();
            let initial_auth_key_hash = chutes_config::user_chutes_home()
                .map(|g| g.join("auth.json"))
                .and_then(|auth_path| chutes_login::read_auth_json(&auth_path).ok())
                .and_then(|store| {
                    chutes_login::lookup_auth(&store, &auth_scope)
                        .map(|a| crate::config::reloader::hash_auth_key(&a.key))
                })
                .unwrap_or(0);
            let (config_update_tx, mut config_update_rx) = mpsc::unbounded_channel::<
                crate::config::reloader::ConfigUpdate,
            >();
            let watcher_cwd = recursive_config_watch_enabled
                .then_some(cwd_for_watcher.as_path());
            let _config_watcher = if let Some((watcher, events_rx)) = crate::config::watcher::ConfigFileWatcher::start(
                &chutes_home::chutes_home(),
                &watch_paths,
                watcher_cwd,
                None,
            ) {
                let watcher = std::rc::Rc::new(std::cell::RefCell::new(watcher));
                if let Some(mut rx) = config_watcher_path_rx.take() {
                    let cancel_for_drain = cancel_clone.clone();
                    let watcher_for_drain = watcher.clone();
                    tokio::task::spawn_local(async move {
                        loop {
                            tokio::select! {
                                biased;
                                _ = cancel_for_drain.cancelled() => break,
                                cwd = rx.recv() => match cwd {
                                    Some(cwd) => watcher_for_drain.borrow_mut().watch_path(&cwd),
                                    None => break,
                                },
                            }
                        }
                    });
                }
                let initial_config = crate::config::load_from_disk()
                    .unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
                let reloader = crate::config::reloader::ConfigReloader::new(
                    chutes_home::chutes_home(),
                    initial_auth_key_hash,
                    initial_config,
                    auth_scope,
                    None,
                    config_update_tx,
                    agent_config.memory_enabled_override,
                );
                tokio::spawn(reloader.run(events_rx, cancel_clone.clone()));
                Some(watcher)
            } else {
                warn!("Config file watcher failed to start; hot-reload disabled");
                None
            };
            let _skills_watcher = spawn_skills_file_watcher(
                &acp_incoming_tx,
                &agent_config.skills.paths,
            );
            let ipc_tx_for_config = agent_to_ipc_tx.clone();
            let acp_tx_for_config = acp_incoming_tx.clone();
            tokio::task::spawn_local(async move {
                use crate::config::reloader::ConfigUpdate;
                while let Some(update) = config_update_rx.recv().await {
                    match update {
                        ConfigUpdate::Auth(auth) => {
                            info!(
                                key_len = auth.key.len(),
                                expires_at = ?auth.expires_at,
                                "Auth token hot-reloaded from config watcher"
                            );
                            chutes_telemetry::unified_log::info(
                                "auth hot-swapped from disk",
                                None,
                                Some(
                                    serde_json::json!({
                                    "key_len": auth.key.len(),
                                    "expires_at": auth.expires_at.map(|e| e.to_rfc3339()),
                                }),
                                ),
                            );
                            auth_manager_for_config.hot_swap(*auth);
                            models_manager_for_config.on_auth_changed().await;
                            let line = internal_reload_request_line(
                                "config-auth-reloaded",
                                InternalMethod::ReloadAllMcpServers,
                                serde_json::json!({}),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(error = %e, "failed to inject MCP reload after auth hot-swap");
                            }
                        }
                        ConfigUpdate::AuthCleared => {
                            auth_manager_for_config.clear_in_memory();
                            let line = internal_reload_request_line(
                                "config-auth-cleared",
                                InternalMethod::AuthCleared,
                                serde_json::json!({}),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(error = %e, "failed to inject auth-cleared cleanup into ACP stream");
                            }
                            models_manager_for_config.on_auth_changed().await;
                            chutes_telemetry::unified_log::warn(
                                "auth cleared from disk",
                                None,
                                None,
                            );
                            info!("Auth cleared by config watcher");
                        }
                        ConfigUpdate::McpServersChanged => {
                            info!("MCP server config change detected — reloading active sessions");
                            let line = internal_reload_request_line(
                                "config-reload-mcp",
                                InternalMethod::ReloadAllMcpServers,
                                serde_json::json!({}),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(error = %e, "failed to inject MCP reload into ACP stream");
                            }
                        }
                        ConfigUpdate::ProjectMcpServersChanged { cwd } => {
                            info!(
                                cwd = %cwd.display(),
                                "project MCP config change detected — reloading matching sessions"
                            );
                            let line = internal_reload_request_line(
                                "config-reload-project-mcp",
                                InternalMethod::ReloadProjectMcpServers,
                                serde_json::json!({ "cwd": cwd.to_string_lossy() }),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(
                                    error = %e,
                                    "failed to inject project MCP reload into ACP stream"
                                );
                            }
                        }
                        ConfigUpdate::ModelsChanged => {
                            info!("Model config change detected — reloading agent model list");
                            let line = internal_reload_request_line(
                                "config-reload-models",
                                InternalMethod::ReloadModels,
                                serde_json::json!({}),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(error = %e, "failed to inject model reload into ACP stream");
                            }
                        }
                        ConfigUpdate::ModelsCacheChanged => {
                            info!("Models cache change detected — reloading agent model catalog");
                            let line = internal_reload_request_line(
                                "config-reload-models-cache",
                                InternalMethod::ReloadModelsCache,
                                serde_json::json!({}),
                            );
                            let mut tx = acp_tx_for_config.lock().await;
                            if let Err(e) = tx.write_all(line.as_bytes()).await {
                                warn!(
                                    error = %e,
                                    "failed to inject models-cache reload into ACP stream"
                                );
                            }
                        }
                        ConfigUpdate::Memory(mem) => {
                            info!(
                                enabled = mem.enabled,
                                "Memory config change detected by watcher"
                            );
                        }
                        ConfigUpdate::Skills(skills) => {
                            info!(
                                paths = skills.paths.len(),
                                "Skills config change detected by watcher"
                            );
                        }
                        ConfigUpdate::Compat(_compat) => {
                            info!(
                                "Compat config change detected by watcher \
                                 (applies on next agent rebuild)"
                            );
                        }
                        ConfigUpdate::Ui { theme, yolo, fork_secondary_model } => {
                            info!("UI config change detected by watcher");
                            let notification = serde_json::json!({
                                "jsonrpc": "2.0",
                                "method": "chutes.ai/config_changed",
                                "params": {
                                    "section": "ui",
                                    "changes": {
                                        "theme": theme,
                                        "yolo": yolo,
                                        "fork_secondary_model": fork_secondary_model,
                                    }
                                }
                            });
                            let _ = ipc_tx_for_config.send(notification.to_string());
                        }
                    }
                }
            });
            tokio::select! {
                biased;
                _ = ipc_handle => {
                    info!("IPC server stopped, shutting down leader");
                }
                _ = leader_cancel.cancelled() => {
                    info!("Leader cancelled");
                }
            }
            anyhow::Ok(())
        })
        .await?;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn oidc_session(key: &str, create_time: chrono::DateTime<chrono::Utc>) -> ChutesAuth {
        ChutesAuth {
            key: key.into(),
            auth_mode: AuthMode::Oidc,
            oidc_issuer: Some(chutes_login::CHUTES_OAUTH2_ISSUER.to_string()),
            refresh_token: Some(format!("rt-{key}")),
            create_time,
            expires_at: Some(create_time + chrono::Duration::minutes(15)),
            ..ChutesAuth::test_default()
        }
    }
    #[test]
    fn seed_when_manager_empty() {
        let session = oidc_session("resolved", chrono::Utc::now());
        assert!(should_seed_shared_session(None, &session));
    }
    #[test]
    fn skip_when_same_token_already_held() {
        let now = chrono::Utc::now();
        let session = oidc_session("same", now);
        let existing = oidc_session("same", now);
        assert!(!should_seed_shared_session(Some(&existing), &session));
    }
    #[test]
    fn seed_over_staler_disk_entry() {
        let now = chrono::Utc::now();
        let stale = oidc_session("stale-from-disk", now - chrono::Duration::hours(13));
        let session = oidc_session("resolved-at-startup", now);
        assert!(should_seed_shared_session(Some(&stale), &session));
    }
    #[test]
    fn keep_fresher_sibling_refreshed_token() {
        let now = chrono::Utc::now();
        let session = oidc_session("startup", now - chrono::Duration::minutes(5));
        let sibling_fresher = oidc_session("sibling-refreshed", now);
        assert!(!should_seed_shared_session(
            Some(&sibling_fresher),
            &session
        ));
    }
    /// The embedded startup gate (every pager `--no-leader` / fallback path) must be fail-closed by construction.
    /// A session user stays closed until the agent resolves settings, even when an env API key is also present.
    /// The key must not bypass the session's remote policy.
    #[test]
    #[serial_test::serial]
    fn embedded_otel_gate_keeps_a_session_user_fail_closed() {
        use crate::agent::auth_method::{CHUTES_API_KEY_ENV_VAR, LEGACY_CHUTES_API_KEY_ENV_VAR};
        use chutes_telemetry::external::{
            is_settings_gate_open, mark_external_otel_settings_resolved,
        };
        unsafe fn set_or_clear(key: &str, value: Option<std::ffi::OsString>) {
            match value {
                Some(v) => unsafe { std::env::set_var(key, v) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
        /// Restores the api-key env and reopens the gate on drop so no state leaks.
        struct Restore {
            key: Option<std::ffi::OsString>,
            legacy: Option<std::ffi::OsString>,
            proxy: Option<std::ffi::OsString>,
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    set_or_clear(CHUTES_API_KEY_ENV_VAR, self.key.take());
                    set_or_clear(LEGACY_CHUTES_API_KEY_ENV_VAR, self.legacy.take());
                    set_or_clear(PROXY_ENV_VAR, self.proxy.take());
                }
                mark_external_otel_settings_resolved();
            }
        }
        const PROXY_ENV_VAR: &str = "CHUTES_BUILD_CLI_CHAT_PROXY_BASE_URL";
        let _restore = Restore {
            key: std::env::var_os(CHUTES_API_KEY_ENV_VAR),
            legacy: std::env::var_os(LEGACY_CHUTES_API_KEY_ENV_VAR),
            proxy: std::env::var_os(PROXY_ENV_VAR),
        };
        let cfg = LoginConfig::default();
        unsafe {
            std::env::set_var(CHUTES_API_KEY_ENV_VAR, "test-key");
            std::env::remove_var(LEGACY_CHUTES_API_KEY_ENV_VAR);
            std::env::remove_var(PROXY_ENV_VAR);
        }
        let session = ChutesAuth {
            expires_at: chrono::DateTime::from_timestamp(9_999_999_999, 0),
            auth_mode: AuthMode::Oidc,
            oidc_issuer: Some(chutes_login::CHUTES_OAUTH2_ISSUER.to_string()),
            ..ChutesAuth::test_default()
        };
        let with_session = {
            let dir = tempfile::tempdir().unwrap();
            let am = Arc::new(AuthManager::new(dir.path(), LoginConfig::default()));
            am.hot_swap(session);
            am
        };
        apply_otel_config(&with_session, &cfg);
        assert!(
            !is_settings_gate_open(),
            "a session user must boot fail-closed even with an env key set"
        );
    }
    #[test]
    fn internal_reload_request_line_carries_id_params_and_newline() {
        let line = internal_reload_request_line(
            "config-reload-models",
            InternalMethod::ReloadModels,
            serde_json::json!({}),
        );
        assert!(line.ends_with('\n'), "must be a newline-terminated line");
        let msg: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(
            msg.get("method").and_then(|v| v.as_str()),
            Some("_chutes.ai/internal/reload_models"),
            "wire method must carry the `_` ext prefix or the ACP decoder \
             rejects it with method_not_found"
        );
        assert_eq!(
            msg.get("id"),
            Some(&serde_json::json!("config-reload-models"))
        );
        assert_eq!(msg.get("jsonrpc"), Some(&serde_json::json!("2.0")));
        let line = internal_reload_request_line(
            "config-reload-project-mcp",
            InternalMethod::ReloadProjectMcpServers,
            serde_json::json!({ "cwd": "/repo/x" }),
        );
        let msg: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(
            msg.get("params")
                .and_then(|p| p.get("cwd"))
                .and_then(|v| v.as_str()),
            Some("/repo/x")
        );
        let line = internal_reload_request_line(
            "config-auth-cleared",
            InternalMethod::AuthCleared,
            serde_json::json!({}),
        );
        let msg: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(
            msg.get("method").and_then(|v| v.as_str()),
            Some("_chutes.ai/internal/auth_cleared")
        );
    }
}
