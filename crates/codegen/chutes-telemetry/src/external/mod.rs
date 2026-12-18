//! Disabled external OTEL compatibility surface.
//!
//! Chutes Build never phones home. The external OTEL exporter, OTLP transports,
//! metric instruments, wire schema, and export-time redaction were removed.
//! The public entry points remain as no-ops so existing call sites compile
//! without restoring any network path or exporter dependency.
//!
//! `init` is a no-op, `is_active()` is always `false`, `emit` does nothing,
//! and `export_health()` has no stream to report on. Configuration resolution
//! and truncation helpers stay available because callers still share those
//! pure helpers.

pub mod config;
pub mod truncate;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

pub use config::{ContentGates, ExternalOtelConfig, ExternalOtelFileConfig};

/// Identity *attributes* (plain id strings, never tokens).
/// Derived from a `CredentialSnapshot` at the telemetry-client init sites; updated post-auth and on logout.
#[derive(Debug, Clone, Default)]
pub struct IdentityAttrs {
    pub user_id: Option<String>,
    /// OAuth/gateway email. Identity, not a content gate — attached whenever
    /// present. Never filled from git, API-key, or deployment-key.
    pub email: Option<String>,
    pub organization_id: Option<String>,
    pub team_id: Option<String>,
    pub deployment_id: Option<String>,
}

impl IdentityAttrs {
    /// `user.id` follows whatever the snapshot has (OIDC principal, or an API-key session that populated `user_id`). Email is
    /// never taken from the snapshot — OAuth/gateway only, filled by the shell after `from_snapshot`. Env-only API-key (no
    /// `ChutesAuth` session) has no principal; we do not invent a per-install hash.
    pub fn from_snapshot(snapshot: &chutes_auth::CredentialSnapshot) -> Self {
        Self {
            user_id: snapshot.user_id.clone(),
            email: None,
            organization_id: snapshot.organization_id.clone(),
            team_id: snapshot.team_id.clone(),
            deployment_id: snapshot.deployment_id.clone(),
        }
    }
}

/// Remote-settings policy for the external stream.
/// **Restrictive-only by construction**: there is deliberately no enable direction.
/// Remote settings are fetched per-run and never persisted, so a remote "enable" could never reach init.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExternalOtelRemotePolicy {
    /// Remote-policy force-disable: flush, then drop subsequent emissions in-process.
    pub force_disable: bool,
    /// Force the content gates off regardless of local env/config.
    pub lock_content_gates: bool,
}

/// Snapshot of external-stream export-health counters.
/// Kept for API compatibility; a disabled stream never reports a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportHealthSnapshot {
    pub records_dropped: u64,
    pub metric_exports_dropped: u64,
    pub export_failures: u64,
    pub export_successes: u64,
}

/// **DEADENED in Chutes Build**: `init` is a no-op, `is_active()` is always
/// `false`, and no OTLP exporter is ever constructed. No data can leave the
/// process via this path regardless of any environment variable or setting.
pub fn init(_cfg: Option<ExternalOtelConfig>) {
    // Chutes Build does not phone home.
}

/// Defaults open; the leader closes it before init and re-opens it when settings resolve. The window-expiry open has no
/// such pairing and relies on eventual visibility, acceptable because the policy is tighten-only.
static SETTINGS_RESOLVED: AtomicBool = AtomicBool::new(true);

const DEFAULT_SETTINGS_GATE_MAX_WAIT: Duration = Duration::from_secs(30);

static SETTINGS_GATE_MAX_WAIT_MS: AtomicU64 =
    AtomicU64::new(DEFAULT_SETTINGS_GATE_MAX_WAIT.as_millis() as u64);

static GATE_CLOSED_AT_MS: AtomicU64 = AtomicU64::new(0);

fn process_uptime_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    u64::try_from(
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

/// Set the bound on the fail-closed window.
pub fn set_settings_gate_max_wait(max_wait: Duration) {
    SETTINGS_GATE_MAX_WAIT_MS.store(
        u64::try_from(max_wait.as_millis()).unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
}

/// The current bound on the fail-closed window.
pub fn settings_gate_max_wait() -> Duration {
    Duration::from_millis(SETTINGS_GATE_MAX_WAIT_MS.load(Ordering::Relaxed))
}

/// Close the gate (leader preinit and account switch).
pub fn suppress_external_otel_until_settings() {
    GATE_CLOSED_AT_MS.store(process_uptime_ms(), Ordering::Relaxed);
    // `Release`: a reader that observes the close must also observe the timestamp published just above
    // Otherwise it would measure this window from an earlier close and open immediately
    SETTINGS_RESOLVED.store(false, Ordering::Release);
}

/// Open the gate. `Release` publishes the force-disable applied just before it.
pub fn mark_external_otel_settings_resolved() {
    if !SETTINGS_RESOLVED.swap(true, Ordering::Release) {
        tracing::debug!("external otel: settings resolved, emission gate opened");
    }
}

/// Read the gate.
/// `Acquire` pairs with the `Release` open (and with the `Release` close that publishes the window start).
#[inline]
pub fn is_settings_gate_open() -> bool {
    SETTINGS_RESOLVED.load(Ordering::Acquire) || settings_gate_window_expired()
}

#[cold]
fn settings_gate_window_expired() -> bool {
    let waited = process_uptime_ms().saturating_sub(GATE_CLOSED_AT_MS.load(Ordering::Relaxed));
    if waited < SETTINGS_GATE_MAX_WAIT_MS.load(Ordering::Relaxed) {
        return false;
    }
    static LOGGED: std::sync::Once = std::sync::Once::new();
    LOGGED.call_once(|| {
        tracing::warn!(
            waited_ms = waited,
            "external otel: no fleet policy arrived within the bounded window; \
             emitting under local configuration (a policy that arrives later still applies)"
        );
    });
    true
}

/// **always false in Chutes Build** — the external stream is compile-time
/// deadened (see [`init`]).
pub fn is_active() -> bool {
    false
}

/// Map and emit one typed telemetry event. **No-op in Chutes Build** —
/// the external stream is compile-time deadened (see [`init`]).
pub fn emit<T: crate::events::TelemetryEvent>(_data: &T) {
    // No external emission.
}

/// Update identity attrs when auth completes (called alongside the telemetry-client init sites).
pub fn set_identity(_attrs: IdentityAttrs) {
    // No external stream to update.
}

/// Apply remote policy when `RemoteSettings` arrive (post-auth, alongside [`set_identity`]).
pub fn apply_remote_policy(_policy: ExternalOtelRemotePolicy) {
    // No external stream to tighten.
}

/// Flush both providers.
/// No-op: the external stream is compile-time deadened.
pub fn flush() {
    // No exporter to flush.
}

/// **No-op in Chutes Build** — the external stream is compile-time deadened.
pub fn shutdown() {
    // No exporter to flush.
}

/// Snapshot of export-health counters for the active external stream.
/// `None` when the stream was never activated.
pub fn export_health() -> Option<ExportHealthSnapshot> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All tests that mutate `SETTINGS_RESOLVED` must hold this lock.
    static GATE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn external_stream_stays_deadened_at_compile_time() {
        // Chutes Build never phones home: init is a no-op even with a config,
        // is_active is always false, and emit/shutdown do nothing. If a future
        // sync re-enables this path, this test must fail loudly.
        init(None);
        assert!(!is_active());
        shutdown();
        assert!(!is_active());
        assert!(export_health().is_none());
    }

    #[test]
    fn from_snapshot_copies_user_id_without_email() {
        let attrs = IdentityAttrs::from_snapshot(&chutes_auth::CredentialSnapshot {
            user_id: Some("api-key-principal".into()),
            api_key_id: Some("hashed-key".into()),
            ..Default::default()
        });
        assert_eq!(attrs.user_id.as_deref(), Some("api-key-principal"));
        assert_eq!(attrs.email, None, "email is never taken from the snapshot");
    }

    #[test]
    fn settings_gate_suppresses_until_resolved() {
        let _serial = GATE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        struct RestoreGate;
        impl Drop for RestoreGate {
            fn drop(&mut self) {
                mark_external_otel_settings_resolved();
            }
        }
        let _restore = RestoreGate;

        // Baseline: default open.
        mark_external_otel_settings_resolved();
        assert!(is_settings_gate_open(), "gate defaults open");

        // Leader closes it at the start of its auth/network phase.
        suppress_external_otel_until_settings();
        assert!(
            !is_settings_gate_open(),
            "gate must be closed until settings resolve"
        );
        assert!(
            !is_active(),
            "is_active must be false while the settings gate is closed"
        );

        // The settings response arrives (policy evaluated); the gate reopens
        mark_external_otel_settings_resolved();
        assert!(
            is_settings_gate_open(),
            "gate must reopen after settings are resolved"
        );
    }

    #[test]
    fn settings_gate_opens_when_the_bounded_window_expires() {
        let _serial = GATE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        struct RestoreGate(Duration);
        impl Drop for RestoreGate {
            fn drop(&mut self) {
                set_settings_gate_max_wait(self.0);
                mark_external_otel_settings_resolved();
            }
        }
        let _restore = RestoreGate(settings_gate_max_wait());

        set_settings_gate_max_wait(Duration::from_secs(600));
        suppress_external_otel_until_settings();
        assert!(
            !is_settings_gate_open(),
            "inside the window the gate stays fail-closed"
        );

        set_settings_gate_max_wait(Duration::ZERO);
        assert!(
            is_settings_gate_open(),
            "an expired window must resolve the gate open onto local policy"
        );

        set_settings_gate_max_wait(Duration::from_secs(600));
        suppress_external_otel_until_settings();
        assert!(
            !is_settings_gate_open(),
            "re-closing must restart the window, not stay open"
        );
    }
}
