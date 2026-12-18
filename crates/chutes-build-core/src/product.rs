//! Product-level capabilities for the Chutes Build distribution.
//!
//! These constants are intentionally compile-time policy. Remote configuration
//! must not be able to re-enable features that the privacy contract excludes.
//! Each constant names its enforcement site: if you change a value, update
//! the enforcement to match, and vice versa.

/// Uploading or publicly sharing local sessions is not part of Chutes Build.
///
/// The sharing surface and its cloud upload path have been removed. This
/// constant remains the policy floor: no future code may reintroduce sharing.
pub const REMOTE_SESSION_SHARING: bool = false;

/// Session list/search/delete operate only on the local session store.
///
/// There is no remote registry to query: cross-device pull targets the
/// backend session API, which Chutes does not serve (unknown ids fail closed
/// as `NotFound`).
pub const REMOTE_SESSION_REGISTRY: bool = false;

/// Remote driving of this machine is not part of Chutes Build.
///
/// The relay connection and its entrypoints have been removed.
/// `Distribution::current()` still withholds `RemoteControl` for any
/// compatibility surface, and the compiled gateway defaults point at the
/// discard port.
pub const REMOTE_WORKSPACE_EXPOSURE: bool = false;

/// Product analytics and event reporting are not part of Chutes Build. The
/// telemetry crates are retained, but no configuration or remote setting can
/// switch them on: `Distribution::current()`
/// withholds `Telemetry`, which forces the telemetry mode to `Disabled`,
/// disables trace upload, and (via the feature registry) the feedback
/// surface and session-signal sync. This constant is the floor every consumer
/// applies.
pub const TELEMETRY: bool = false;

/// Trace archives can be exported locally but are never uploaded by Chutes Build.
///
/// Enforced by the `Telemetry` withholding above (`resolve_trace_upload`
/// resolves false) and by `SESSION_TRACES_BUCKET` defaulting to `None`
/// unless baked in at compile time for an operator-owned bucket.
pub const REMOTE_TRACE_UPLOAD: bool = false;

/// The coding-data-retention toggle is local-only in Chutes Build.
///
/// Chutes serves no retention API, so `setCodingDataRetention` records the
/// opt-out in local auth state and never PUTs. The pager defaults to
/// opted-out.
pub const CODING_DATA_RETENTION_CONTROLS: bool = false;

/// Upstream feedback upload is not part of Chutes Build.
///
/// Enforced by gating the `Feedback` and `FeedbackTraceCard` features on the
/// `Telemetry` capability, which this distribution withholds: popups, the
/// `/feedback` command, and session-signal sync stay off.
pub const REMOTE_FEEDBACK: bool = false;
