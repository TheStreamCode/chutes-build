use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;
use tokio::fs;
use tokio::process::Command;

use chutes_shell::env::ChutesEnvironment;
use chutes_shell::util::chutes_home::chutes_home;

const NPM_PACKAGE: &str = "chutes-build";
pub const GH_RELEASE_REPO: &str = "TheStreamCode/chutes-build";

/// Primary CLI base URL: Cloudflare-fronted chutes.ai endpoint with edge caching for binaries and origin-respecting no-cache for channel pointers.
pub(crate) const CLI_BASE_URL_PRIMARY: &str = "https://chutes.ai/cli";

/// Fallback CLI base URL: direct GCS, used when the primary is unreachable (Cloudflare outage, regional CF egress issue, DNS hijack, etc.).
pub(crate) const CLI_BASE_URL_FALLBACK: &str =
    "https://storage.googleapis.com/chutes-build-public-artifacts/cli";

/// CLI base URLs in preference order.
/// Callers (channel-pointer fetch, binary download, in-app updater) try each in turn and stop at the first success.
pub(crate) const CLI_BASE_URLS: &[&str] = &[CLI_BASE_URL_PRIMARY, CLI_BASE_URL_FALLBACK];

/// [`CLI_BASE_URLS`], unless tests set `CHUTES_BUILD_CLI_BASE_URL` to point fetches and downloads at one base (as they set `CHUTES_BUILD_INSTALLER`).
/// Loopback-only: downloads are verified by a smoke test, not a checksum, so redirecting to an arbitrary base could serve a hijacked install.
pub(crate) fn cli_base_urls() -> Vec<String> {
    if let Some(base) = loopback_base_override() {
        return vec![base];
    }
    CLI_BASE_URLS.iter().map(|s| (*s).to_owned()).collect()
}

/// `CHUTES_BUILD_CLI_BASE_URL` when it names a loopback base.
pub(crate) fn loopback_base_override() -> Option<String> {
    let base = std::env::var("CHUTES_BUILD_CLI_BASE_URL").ok()?;
    let base = base.trim();
    if is_loopback_base(base) {
        return Some(base.to_owned());
    }
    if !base.is_empty() {
        tracing::warn!("CHUTES_BUILD_CLI_BASE_URL ignored: only loopback bases are honored");
    }
    None
}

/// Parsed, not prefix-matched: `http://127.0.0.1:9@evil.com` starts with a
/// loopback prefix but its host is `evil.com` (userinfo trick).
/// `https` loopback is allowed so merge CI can smoke rustls/aws-lc against a
/// local SHA-512 server (GB-6134); non-loopback https is still rejected.
fn is_loopback_base(base: &str) -> bool {
    let Ok(u) = url::Url::parse(base) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d == "localhost",
        None => false,
    }
}

/// Minimal configuration the update system needs from the environment. Constructed once from `ChutesEnvironment` at
/// startup and threaded through the update call chain. `auto_update` and `version` never need to know about the
/// `ChutesEnvironment` enum directly.
#[derive(Debug, Clone)]
pub struct UpdateConfig {
    /// Chat API proxy base URL (versioned `https://cli-chat-proxy.chutes.ai/v1` endpoint).
    pub proxy_base_url: String,
    /// Auth scope key for `~/.chutes-build/auth.json`.
    pub auth_scope: String,
    /// Enterprise deployment key (CHUTES_BUILD_DEPLOYMENT_KEY).
    pub deployment_key: Option<String>,
    /// Optional extra auth material forwarded with requests when present.
    pub alpha_test_key: Option<String>,
    /// Release channel: "stable" or "alpha". Loaded from config.
    pub channel: String,
    /// Custom npm registry URL. When set, passed as `--registry=` to npm CLI.
    pub npm_registry: Option<String>,
}

impl UpdateConfig {
    pub fn from_environment(env: &ChutesEnvironment) -> Self {
        Self {
            proxy_base_url: env.cli_chat_proxy_base_url(),
            auth_scope: chutes_login::LoginConfig::default().auth_scope(),
            deployment_key: None,
            alpha_test_key: None,
            channel: "stable".to_string(),
            npm_registry: None,
        }
    }
}

#[derive(Debug, serde::Serialize, Deserialize)]
struct ChutesVersion {
    version: String,
    #[serde(default)]
    stable_version: Option<String>,
    checked_at: String,
}

impl ChutesVersion {
    fn is_fresh(&self, now: time::OffsetDateTime, ttl: Duration) -> bool {
        if let Ok(dt) = time::OffsetDateTime::parse(
            &self.checked_at,
            &time::format_description::well_known::Rfc3339,
        ) {
            // Clock-skew guard: future timestamps are never fresh.
            if dt > now {
                return false;
            }
            now - dt < ttl
        } else {
            false
        }
    }

    fn new(version: String, stable_version: Option<String>, now: time::OffsetDateTime) -> Self {
        let checked_at = now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| now.to_string());
        Self {
            version,
            stable_version,
            checked_at,
        }
    }
}

fn semver_max(a: &str, b: &str) -> Result<String> {
    let va = semver::Version::parse(a)?;
    let vb = semver::Version::parse(b)?;
    Ok(std::cmp::max(va, vb).to_string())
}

/// Fetch the latest version from npm registry using `npm view`.
/// For alpha channel, fetches both `@alpha` and `@latest` dist-tags and returns the semver-greater.
/// This keeps alpha users from getting stuck when a newer stable ships without updating the alpha dist-tag.
async fn fetch_npm_version(channel: &str, npm_registry: Option<&str>) -> Result<String> {
    if channel == "alpha" {
        let (alpha_v, stable_v) = tokio::try_join!(
            fetch_npm_tag("alpha", npm_registry),
            fetch_npm_tag("latest", npm_registry),
        )?;
        return semver_max(&alpha_v, &stable_v);
    }
    fetch_npm_tag("latest", npm_registry).await
}

/// Test-only entry point: invokes the private [`fetch_npm_tag`] for tests that swap in a fake `npm` via PATH.
#[doc(hidden)]
/// Fetch the `latest` dist-tag over the npm registry HTTPS API instead of
/// spawning the npm CLI. The CLI is not on PATH for every launcher (and on
/// Windows `Command::new("npm")` does not resolve `npm.cmd`), while the
/// registry API is the same source `npm view` reads.
pub async fn fetch_npm_latest_version(npm_registry: Option<&str>) -> Result<String> {
    #[derive(Deserialize)]
    struct LatestPackage {
        version: String,
    }
    let base = npm_registry
        .unwrap_or("https://registry.npmjs.org")
        .trim_end_matches('/');
    let url = format!("{base}/{NPM_PACKAGE}/latest");
    let client = chutes_extra_ca::build_reqwest_client(|builder| {
        builder
            .timeout(Duration::from_secs(10))
            .user_agent("chutes-build-update-check")
    })?;
    let response = client.get(&url).send().await?;
    let status = response.status();
    if !status.is_success() {
        anyhow::bail!("npm registry returned {status} for {url}");
    }
    let package: LatestPackage = response.json().await?;
    if package.version.trim().is_empty() {
        anyhow::bail!("npm registry returned an empty version for {url}");
    }
    Ok(package.version)
}

/// Return `latest` when it is a valid version newer than `current`.
pub fn newer_npm_version(current: &str, latest: &str) -> Option<String> {
    let current = semver::Version::parse(current).ok()?;
    let latest = semver::Version::parse(latest).ok()?;
    (latest > current).then(|| latest.to_string())
}

/// Fetch the npm `latest` tag and return it only when it is newer than the
/// running binary. The request carries no credentials or installation id.
pub async fn fetch_npm_update(npm_registry: Option<&str>) -> Result<Option<String>> {
    let latest = fetch_npm_latest_version(npm_registry).await?;
    Ok(newer_npm_version(&get_installed_chutes_version(), &latest))
}

pub async fn fetch_npm_tag_for_test(tag: &str, npm_registry: Option<&str>) -> Result<String> {
    fetch_npm_tag(tag, npm_registry).await
}

/// Test-only entry point: invokes the private [`fetch_npm_version`] for tests that swap in a fake `npm` via PATH.
#[doc(hidden)]
pub async fn fetch_npm_version_for_test(
    channel: &str,
    npm_registry: Option<&str>,
) -> Result<String> {
    fetch_npm_version(channel, npm_registry).await
}

async fn fetch_npm_tag(tag: &str, npm_registry: Option<&str>) -> Result<String> {
    let pkg_spec = if tag == "latest" {
        NPM_PACKAGE.to_string()
    } else {
        format!("{}@{}", NPM_PACKAGE, tag)
    };
    let mut args = vec!["view", &pkg_spec, "version", "--json"];
    let registry_flag;
    if let Some(registry) = npm_registry {
        registry_flag = format!("--registry={}", registry);
        args.push(&registry_flag);
    }
    let mut cmd = Command::new("npm");
    cmd.args(&args).stdin(std::process::Stdio::null());
    chutes_tools::util::detach_command(&mut cmd);
    cmd.envs(chutes_tools::util::pager_env());
    let output = cmd.output().await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("npm view @{} failed: {}", tag, stderr.trim());
    }

    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(stdout.trim())?;
    match value {
        Value::String(version) => Ok(version),
        Value::Array(values) => values
            .iter()
            .rev()
            .find_map(|entry| entry.as_str().map(|item| item.to_string()))
            .ok_or_else(|| anyhow::anyhow!("npm view @{} returned empty version list", tag)),
        _ => anyhow::bail!("npm view @{} returned unexpected JSON", tag),
    }
}

/// Fetch the latest version from GitHub Releases using `gh release list`.
/// For alpha channel, fetches both pre-release and stable-only, returns the semver-greater.
/// `gh release list --limit 1` orders by publication date, not semver, so we need both.
#[doc(hidden)]
pub async fn fetch_gh_release_version(channel: &str) -> Result<String> {
    if channel == "alpha" {
        let (with_pre, stable_only) = tokio::try_join!(
            fetch_gh_release_latest(false),
            fetch_gh_release_latest(true),
        )?;
        return semver_max(&with_pre, &stable_only);
    }
    fetch_gh_release_latest(true).await
}

async fn fetch_gh_release_latest(exclude_pre: bool) -> Result<String> {
    let mut args = vec![
        "release",
        "list",
        "--repo",
        GH_RELEASE_REPO,
        "--limit",
        "1",
        "--exclude-drafts",
        "--json",
        "tagName",
        "--jq",
        ".[0].tagName",
    ];
    if exclude_pre {
        args.push("--exclude-pre-releases");
    }
    let mut cmd = Command::new("gh");
    cmd.args(&args).stdin(std::process::Stdio::null());
    chutes_tools::util::detach_command(&mut cmd);
    cmd.envs(chutes_tools::util::pager_env());
    let output = cmd.output().await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("gh release list failed: {}", stderr.trim());
    }

    let tag = String::from_utf8(output.stdout)?.trim().to_string();
    // Tags are formatted as "v0.1.141", strip the leading "v"
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_string();
    if version.is_empty() {
        anyhow::bail!("No releases found in {}", GH_RELEASE_REPO);
    }
    Ok(version)
}

/// No auth required; the release bucket is public. For the alpha channel, fetches both `alpha` and `stable` pointers and
/// returns the semver-greater, matching the npm and gh-release paths. Transient failures are retried twice with a short
/// backoff before falling through to the next base; a definitive 4xx moves straight to the next base.
pub(crate) async fn fetch_gcs_version(channel: &str) -> Result<String> {
    let mut last_err: Option<anyhow::Error> = None;
    let bases = cli_base_urls();
    for (i, base) in bases.iter().enumerate() {
        match fetch_gcs_version_from_base(channel, base).await {
            Ok(v) => return Ok(v),
            Err(e) => {
                if i + 1 < bases.len() {
                    tracing::warn!(
                        "channel pointer fetch from {} failed ({:#}); trying next base URL",
                        base,
                        e
                    );
                }
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("no CLI base URLs configured")))
}

/// Test-only entry point: same as [`fetch_gcs_version`] but reads from `base_url` instead of the hardcoded GCS bucket.
#[doc(hidden)]
pub async fn fetch_gcs_version_from_base(channel: &str, base_url: &str) -> Result<String> {
    if channel == "alpha" {
        let (alpha_v, stable_v) = tokio::try_join!(
            fetch_gcs_channel_pointer("alpha", base_url),
            fetch_gcs_channel_pointer("stable", base_url),
        )?;
        return semver_max(&alpha_v, &stable_v);
    }
    fetch_gcs_channel_pointer(channel, base_url).await
}

async fn fetch_gcs_channel_pointer(channel: &str, base_url: &str) -> Result<String> {
    let url = format!("{}/{}", base_url, channel);
    // The pointer is a tiny text document, so a short deadline is enough. It also keeps
    // `update --check` responsive when the release channel is unreachable: the caller falls
    // through to the next base and the command must not hang for half a minute first.
    let client =
        chutes_extra_ca::build_reqwest_client(|builder| builder.timeout(Duration::from_secs(6)))?;

    let max_retries: u32 = 2;
    let mut last_err = None;
    for attempt in 0..=max_retries {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500 << (attempt - 1))).await;
        }
        let resp = match client.get(&url).send().await {
            Ok(r) => r,
            // Transport errors are transient: retry, then let the caller try the next base.
            Err(e) => {
                last_err = Some(anyhow::anyhow!(
                    "release channel pointer fetch failed for {url}: {e}"
                ));
                continue;
            }
        };
        if !resp.status().is_success() {
            let status = resp.status();
            // Never surface the response body: release-channel errors are XML/HTML bucket
            // diagnostics and the user needs the status, not the storage backend's prose.
            last_err = Some(anyhow::anyhow!(
                "release channel pointer unavailable at {url} (HTTP {status})"
            ));
            // A 4xx is definitive for this base; a 5xx may clear on a retry.
            if status.is_client_error() {
                break;
            }
            continue;
        }
        match resp.text().await {
            Ok(body) => {
                let version = body.trim().to_string();
                if version.is_empty() {
                    last_err = Some(anyhow::anyhow!(
                        "empty {} channel pointer at {}",
                        channel,
                        url
                    ));
                    continue;
                }
                if semver::Version::parse(&version).is_err() {
                    anyhow::bail!(
                        "invalid semver in {} channel pointer: '{}'",
                        channel,
                        version
                    );
                }
                return Ok(version);
            }
            Err(e) => {
                last_err = Some(anyhow::anyhow!(
                    "release channel pointer body read failed for {}: {e}",
                    url
                ));
                continue;
            }
        }
    }
    Err(last_err.unwrap())
}

/// Fetch the latest version for the given installer type without writing the version cache.
/// Use this when the caller needs to control when the cache is written.
/// Auto-update, for example, should only cache after a successful install or when no update is needed.
pub async fn fetch_latest_version(installer: &str, config: &UpdateConfig) -> Result<String> {
    match installer {
        "npm" => fetch_npm_version(&config.channel, config.npm_registry.as_deref()).await,
        "gh-release" => fetch_gh_release_version(&config.channel).await,
        // The WinGet package ships only stable releases, whatever channel is configured.
        crate::winget::WINGET => fetch_gcs_version("stable").await,
        _ => fetch_gcs_version(&config.channel).await,
    }
}

/// Write the version cache to disk, recording that `version` was seen at the current time. Call after confirming the
/// version is current (no update needed) or after a successful install. `stable_version` records the current stable
/// channel pointer so that `channel_label()` can derive `[alpha]` vs `[stable]` without network I/O.
pub async fn write_version_cache(version: &str, stable_version: Option<&str>) {
    let version_path = chutes_home().join("version.json");
    let now = time::OffsetDateTime::now_utc();
    let json = ChutesVersion::new(
        version.to_string(),
        stable_version.map(|s| s.to_string()),
        now,
    );
    if let Some(dir) = version_path.parent()
        && let Err(e) = fs::create_dir_all(dir).await
    {
        tracing::warn!("failed to create version cache directory: {}", e);
        return;
    }
    let tmp = version_path.with_extension("json.tmp");
    let data = match serde_json::to_vec_pretty(&json) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("failed to serialize version cache: {}", e);
            return;
        }
    };
    if let Err(e) = fs::write(&tmp, data).await {
        tracing::warn!("failed to write version cache tmp file: {}", e);
        return;
    }
    if let Err(e) = fs::rename(&tmp, &version_path).await {
        tracing::warn!("failed to rename version cache file: {}", e);
    }
}

/// Default lifetime of the cached startup npm update check. One anonymous
/// registry request per day is enough to keep the notice current without
/// contacting npm on every launch.
pub const DEFAULT_UPDATE_CHECK_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Cached outcome of the startup npm update check, kept apart from
/// `version.json` so it cannot feed `channel_label()`.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct UpdateCheckCache {
    /// Raw npm `latest` version seen by the last successful check.
    #[serde(default)]
    pub latest: Option<String>,
    /// RFC 3339 timestamp of that check.
    pub checked_at: String,
    /// A version the user dismissed; not offered again until it is superseded.
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn update_check_path() -> std::path::PathBuf {
    chutes_home().join("update-check.json")
}

/// Read the cached update check, if any.
pub async fn read_update_check_cache() -> Option<UpdateCheckCache> {
    let data = fs::read(update_check_path()).await.ok()?;
    serde_json::from_slice(&data).ok()
}

/// Whether `cache` is still within `ttl`. Future timestamps count as stale so
/// a clock jump cannot freeze the notice forever.
pub fn update_check_is_fresh(
    cache: &UpdateCheckCache,
    ttl: Duration,
    now: time::OffsetDateTime,
) -> bool {
    if ttl.is_zero() {
        return false;
    }
    let Ok(checked_at) = time::OffsetDateTime::parse(
        &cache.checked_at,
        &time::format_description::well_known::Rfc3339,
    ) else {
        return false;
    };
    checked_at <= now && now - checked_at < ttl
}

async fn write_update_check_cache_file(cache: &UpdateCheckCache) {
    let path = update_check_path();
    if let Some(dir) = path.parent()
        && let Err(e) = fs::create_dir_all(dir).await
    {
        tracing::warn!("failed to create update-check directory: {}", e);
        return;
    }
    let Ok(data) = serde_json::to_vec_pretty(cache) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if let Err(e) = fs::write(&tmp, data).await {
        tracing::warn!("failed to write update-check cache: {}", e);
        return;
    }
    if let Err(e) = fs::rename(&tmp, &path).await {
        tracing::warn!("failed to rename update-check cache: {}", e);
    }
}

/// A fresh cached decision, without contacting npm. `Some(None)` means the
/// cache is fresh and there is nothing to offer.
pub async fn cached_update_check(current: &str, ttl: Duration) -> Option<Option<String>> {
    let cache = read_update_check_cache().await?;
    if !update_check_is_fresh(&cache, ttl, time::OffsetDateTime::now_utc()) {
        return None;
    }
    Some(offer_update(current, &cache))
}

/// The version to offer from a completed check, skipping one the user already
/// dismissed. Pure so the skip rule is testable without touching the disk.
pub fn offer_update(current: &str, cache: &UpdateCheckCache) -> Option<String> {
    cache
        .latest
        .as_deref()
        .and_then(|latest| newer_npm_version(current, latest))
        .filter(|version| cache.skipped_version.as_deref() != Some(version.as_str()))
}

/// Contact npm once, persist the result, and return the version to offer.
pub async fn check_npm_update_cached(
    current: &str,
    npm_registry: Option<&str>,
) -> Result<Option<String>> {
    let previous_skip = read_update_check_cache()
        .await
        .and_then(|cache| cache.skipped_version);
    let latest = fetch_npm_latest_version(npm_registry).await?;
    write_update_check_cache_file(&UpdateCheckCache {
        latest: Some(latest.clone()),
        checked_at: time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        skipped_version: previous_skip.clone(),
    })
    .await;
    Ok(newer_npm_version(current, &latest)
        .filter(|version| previous_skip.as_deref() != Some(version.as_str())))
}

/// Remember that the user dismissed `version`, preserving the cached check.
/// Blocking: one small file write on a user click, called from the TUI effect
/// loop.
pub fn mark_update_skipped(version: &str) {
    let path = update_check_path();
    let mut cache = std::fs::read(&path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(UpdateCheckCache {
            latest: None,
            checked_at: String::new(),
            skipped_version: None,
        });
    cache.skipped_version = Some(version.to_owned());
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(data) = serde_json::to_vec_pretty(&cache) {
        let _ = std::fs::write(&path, data);
    }
}

/// Fetch the latest version for the given installer type and cache it. Each installer is fully independent: there is no
/// cross-installer fallback. `"npm"`: uses `npm view` against the public registry; `"internal"`: reads the channel
/// pointer from the public GCS bucket; `"gh-release"`: uses `gh release list` against GitHub Releases.
pub async fn get_latest_version(installer: &str, config: &UpdateConfig) -> Result<String> {
    let version = fetch_latest_version(installer, config).await?;
    let stable_ptr = try_fetch_stable_pointer().await;
    write_version_cache(&version, stable_ptr.as_deref()).await;
    Ok(version)
}

pub use chutes_version::installed as get_installed_chutes_version;

/// Returns `None` when there is no parseable managed symlink (Windows copy-based installs, dev builds) or when the
/// symlink is DANGLING — a link whose target binary was deleted (e.g. manual `~/.chutes-build/downloads` cleanup) must not report
/// an installed version, or every updater would claim "already up to date" forever while no runnable binary exists.
pub fn installed_on_disk_version() -> Option<String> {
    #[cfg(unix)]
    {
        let app = chutes_shell::util::chutes_home::chutes_application();
        let target = std::fs::read_link(&app).ok()?;
        // metadata() follows the symlink: Err means the target is gone (dangling link) and the version it names is not actually on disk
        std::fs::metadata(&app).ok()?;
        version_from_versioned_binary_name(target.file_name()?.to_str()?, "chutes-build")
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Handles the internal layout (`chutes-build-0.1.150-macos-aarch64`) and the npm layout without a platform suffix
/// (`chutes-build-0.1.150`). Pre-releases parse whole: `chutes-build-0.1.150-alpha.1-linux-x86_64` gives
/// `0.1.150-alpha.1`. Unknown layouts (`chutes-build-latest`, `chutes-pager-*` when `bin_prefix` is `chutes-build`;
/// the `grok-*` equivalents when it is the legacy `grok` prefix) return `None` instead of garbage.
pub(crate) fn version_from_versioned_binary_name(name: &str, bin_prefix: &str) -> Option<String> {
    const PLATFORM_OS: &[&str] = &["macos", "linux", "darwin", "windows"];
    let suffix = name.strip_prefix(bin_prefix)?.strip_prefix('-')?;
    let parts: Vec<&str> = suffix.split('-').collect();
    let platform_start = parts
        .iter()
        .position(|p| PLATFORM_OS.contains(p))
        .unwrap_or(parts.len());
    let ver_str = parts.get(..platform_start).unwrap_or(&[]).join("-");
    semver::Version::parse(&ver_str).ok()?;
    Some(ver_str)
}

/// Best-effort: returns `None` on any failure, and `channel_label()` returns `""` until the next successful fetch. The
/// entire operation is capped at 500 ms to keep startup and post-install paths fast. The stable pointer is only used to
/// derive the `[alpha]`/`[stable]` channel label; it is never required for correctness.
pub(crate) async fn try_fetch_stable_pointer() -> Option<String> {
    tokio::time::timeout(Duration::from_millis(500), async {
        for base in cli_base_urls() {
            if let Ok(v) = fetch_gcs_channel_pointer("stable", &base).await {
                return Some(v);
            }
        }
        None
    })
    .await
    .unwrap_or(None)
}

/// Read the cached stable version from `~/.chutes-build/version.json` (sync, for display).
///
/// Returns `None` if the file doesn't exist, can't be parsed, or has no `stable_version` field (e.g. written by an older binary).
pub fn cached_stable_version() -> Option<String> {
    let version_path = chutes_home().join("version.json");
    let content = std::fs::read_to_string(&version_path).ok()?;
    let gv: ChutesVersion = serde_json::from_str(&content).ok()?;
    gv.stable_version
}

/// An empty or `"stable"` channel means stable, the installers' default (`CHANNEL="${CHUTES_BUILD_CHANNEL:-stable}"` in install.sh).
pub(crate) fn is_stable_channel(channel: &str) -> bool {
    channel.is_empty() || channel == "stable"
}

/// Returns `Some("alpha")` when `current > stable`, `Some("stable")` when `current <= stable`, or `None` when either version fails to parse.
fn derive_channel<'a>(current: &str, stable: &str) -> Option<&'a str> {
    let current_v = semver::Version::parse(current).ok()?;
    let stable_v = semver::Version::parse(stable).ok()?;
    if current_v > stable_v {
        Some("alpha")
    } else {
        Some("stable")
    }
}

/// Machine-readable channel name derived from the cached stable pointer. Returns `Some("alpha")` when the current version
/// is ahead of the cached stable pointer, `Some("stable")` when at or behind. Returns `None` when no cached pointer is
/// available (first launch, old cache format, parse error).
pub fn channel_name() -> Option<&'static str> {
    use std::sync::OnceLock;
    static NAME: OnceLock<Option<&'static str>> = OnceLock::new();
    *NAME.get_or_init(|| {
        let stable = cached_stable_version()?;
        derive_channel(chutes_version::VERSION, &stable)
    })
}

/// Compares the compiled-in `VERSION` against the stable pointer stored in `~/.chutes-build/version.json` (written by the
/// auto-updater): `" [alpha]"` when the current version is ahead of stable,; `" [stable]"` when at or behind stable,;
/// `""` when no cached pointer is available (first launch, old cache format).
pub fn channel_label() -> &'static str {
    use std::sync::OnceLock;
    static LABEL: OnceLock<&'static str> = OnceLock::new();
    LABEL.get_or_init(|| {
        let stable = match cached_stable_version() {
            Some(s) => s,
            None => return "",
        };
        match derive_channel(chutes_version::VERSION, &stable) {
            Some("alpha") => " [alpha]",
            Some(_) => " [stable]",
            None => "",
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn loopback_base_rejects_userinfo_and_non_loopback() {
        use super::is_loopback_base;
        assert!(is_loopback_base("http://127.0.0.1:8971"));
        assert!(is_loopback_base("http://localhost:8971"));
        assert!(is_loopback_base("http://[::1]:8971"));
        assert!(is_loopback_base("https://127.0.0.1:8971"));
        assert!(is_loopback_base("https://localhost:8971"));
        // Prefix-check bypass vectors.
        assert!(!is_loopback_base("http://127.0.0.1:9@evil.com"));
        assert!(!is_loopback_base("http://localhost.evil.com:80"));
        assert!(!is_loopback_base("https://chutes.ai/cli"));
        assert!(!is_loopback_base("http://192.168.1.1:80"));
        assert!(!is_loopback_base(""));
    }

    use super::*;

    /// Verifies that a future `checked_at` timestamp (e.g. from clock skew or NTP time-warp) is never considered fresh.
    /// Without the clock-skew guard this would return true indefinitely, silently disabling auto-update.
    #[test]
    fn test_is_fresh_rejects_future_timestamp() {
        let now = time::OffsetDateTime::now_utc();
        let future = now + Duration::from_secs(600);
        let v = ChutesVersion::new("0.1.200".to_string(), None, future);
        assert!(
            !v.is_fresh(now, Duration::from_secs(30)),
            "Future timestamp must not be considered fresh (clock-skew guard)."
        );
    }

    /// Disk-version probe: parsing the version out of the managed install's symlink-target file name
    /// (`chutes-build-<version>-<platform>`, plus the legacy `grok-<version>-<platform>` layout).
    #[test]
    fn test_version_from_versioned_binary_name() {
        let cases: &[(&str, Option<&str>)] = &[
            ("grok-0.2.46-darwin-arm64", Some("0.2.46")),
            ("grok-0.1.220-linux-x86_64", Some("0.1.220")),
            ("grok-0.2.5-windows-x86_64.exe", Some("0.2.5")),
            // Pre-releases must round-trip whole
            // Truncating to "0.1.220" would make an alpha install masquerade as the release and mask updates from alpha to stable
            ("grok-0.1.220-alpha.4-linux-x86_64", Some("0.1.220-alpha.4")),
            ("grok-0.1.220-alpha.4", Some("0.1.220-alpha.4")), // npm layout
            ("grok-pager-0.1.5-darwin-arm64", None),           // "pager" is not a version
            ("grok-garbage-darwin-arm64", None),               // unparseable version
            ("grok-0.2.46", Some("0.2.46")),                   // no platform suffix
            ("other-0.2.46-darwin-arm64", None),               // wrong prefix
            ("grok-latest", None),                             // symlink alias, not a version
            ("grok", None),                                    // bare name
            ("", None),
        ];
        for (name, expected) in cases {
            assert_eq!(
                version_from_versioned_binary_name(name, "grok").as_deref(),
                *expected,
                "version_from_versioned_binary_name({name:?})"
            );
        }

        // bin_prefix discrimination: the pager binary parses under its own prefix but not under "grok"
        assert_eq!(
            version_from_versioned_binary_name("grok-pager-0.1.5-darwin-arm64", "grok-pager")
                .as_deref(),
            Some("0.1.5")
        );

        // The live path (`installed_on_disk_version`) parses under "chutes-build": same
        // matrix as the legacy prefix above, plus cross-prefix rejection both ways.
        let live: &[(&str, Option<&str>)] = &[
            ("chutes-build-0.2.46-darwin-arm64", Some("0.2.46")),
            ("chutes-build-0.1.220-linux-x86_64", Some("0.1.220")),
            ("chutes-build-0.2.5-windows-x86_64.exe", Some("0.2.5")),
            (
                "chutes-build-0.1.220-alpha.4-linux-x86_64",
                Some("0.1.220-alpha.4"),
            ),
            ("chutes-build-0.1.220-alpha.4", Some("0.1.220-alpha.4")),
            ("chutes-pager-0.1.5-darwin-arm64", None),
            ("chutes-build-garbage-darwin-arm64", None),
            ("chutes-build-0.2.46", Some("0.2.46")),
            ("other-0.2.46-darwin-arm64", None),
            ("chutes-build-latest", None),
            ("chutes-build", None),
            ("grok-0.2.46-darwin-arm64", None),
            ("", None),
        ];
        for (name, expected) in live {
            assert_eq!(
                version_from_versioned_binary_name(name, "chutes-build").as_deref(),
                *expected,
                "version_from_versioned_binary_name({name:?})"
            );
        }
        assert_eq!(
            version_from_versioned_binary_name("grok-0.2.46-darwin-arm64", "chutes-build")
                .as_deref(),
            None,
            "legacy name must not parse under the live prefix"
        );
        assert_eq!(
            version_from_versioned_binary_name("chutes-pager-0.1.5-darwin-arm64", "chutes-pager")
                .as_deref(),
            Some("0.1.5")
        );
    }

    // ────────────────────────────────────────────────────────────────────── derive_channel — invariant matrix. Tests the
    // pure comparison logic that determines [alpha] vs [stable]. Covers current 0.1.X-alpha.N, future 0.2.X, edge cases, and
    // errors. ──────────────────────────────────────────────────────────────────────

    #[test]
    fn test_derive_channel_matrix() {
        // (current, stable_pointer, expected_channel)
        let cases: &[(&str, &str, Option<&str>)] = &[
            // ── Current 0.1.X workflow ──
            ("0.1.220-alpha.2", "0.1.219", Some("alpha")), // alpha ahead of stable
            ("0.1.219", "0.1.219", Some("stable")),        // stable user on latest
            ("0.1.218", "0.1.219", Some("stable")),        // stable user behind latest
            ("0.1.220-alpha.2", "0.1.220-alpha.2", Some("stable")), // pointer matches exactly
            ("0.1.220-alpha.2", "0.1.220", Some("stable")), // semver: release > pre-release
            // ── Future 0.2.X workflow ──
            ("0.2.5", "0.2.3", Some("alpha")), // alpha ahead of stable
            ("0.2.5", "0.2.5", Some("stable")), // promoted to stable
            ("0.2.3", "0.2.5", Some("stable")), // behind stable
            ("0.2.0", "0.2.0", Some("stable")), // first release, both 0.2.0
            // ── Cross-regime upgrade ──
            ("0.2.0", "0.1.219", Some("alpha")), // new regime ahead of old stable
            ("0.1.220-alpha.2", "0.2.0", Some("stable")), // old pre-release < new stable
            // ── Error cases ──
            ("garbage", "0.1.219", None), // unparseable current
            ("0.1.219", "garbage", None), // unparseable stable
            ("", "0.1.219", None),        // empty current
            ("0.1.219", "", None),        // empty stable
        ];

        for (current, stable, expected) in cases {
            let result = derive_channel(current, stable);
            assert_eq!(
                result, *expected,
                "derive_channel({:?}, {:?}) = {:?}, expected {:?}",
                current, stable, result, expected,
            );
        }
    }

    // ──────────────────────────────────────────────────────────────────────
    // semver_max — invariant matrix
    // ──────────────────────────────────────────────────────────────────────

    #[test]
    fn test_semver_max_matrix() {
        // (a, b, expected)
        let cases: &[(&str, &str, &str)] = &[
            ("0.1.140", "0.1.140", "0.1.140"),                         // equal
            ("0.1.140", "0.1.141", "0.1.141"),                         // b higher
            ("0.1.141", "0.1.140", "0.1.141"),                         // a higher
            ("0.1.148-alpha.3", "0.1.148", "0.1.148"),                 // release > pre-release
            ("0.1.148", "0.1.148-alpha.3", "0.1.148"),                 // commutative
            ("0.1.148-alpha.1", "0.1.148-alpha.3", "0.1.148-alpha.3"), // pre-release ordering
            ("0.1.149-alpha.1", "0.1.148", "0.1.149-alpha.1"),         // higher base wins
            ("0.0.0", "0.0.1", "0.0.1"),                               // zero versions
            ("0.99.99", "1.0.0", "1.0.0"),                             // major jump
        ];

        for (a, b, expected) in cases {
            assert_eq!(
                semver_max(a, b).unwrap(),
                *expected,
                "semver_max({:?}, {:?})",
                a,
                b,
            );
        }
    }

    #[test]
    fn test_semver_max_invalid_input_returns_err() {
        assert!(semver_max("garbage", "0.1.141").is_err());
        assert!(semver_max("0.1.141", "garbage").is_err());
        assert!(semver_max("foo", "bar").is_err());
    }

    // ──────────────────────────────────────────────────────────────────────
    // ChutesVersion JSON shape — backward compatibility invariants
    // ──────────────────────────────────────────────────────────────────────

    #[test]
    fn test_version_json_backward_compat() {
        // Old format (no stable_version) must parse; serde(default) fills None
        let old = r#"{"version":"0.1.180","checked_at":"2026-04-22T10:30:00Z"}"#;
        let v: ChutesVersion = serde_json::from_str(old).unwrap();
        assert_eq!(v.version, "0.1.180");
        assert!(v.stable_version.is_none());

        // New format with stable_version round-trips correctly.
        let now = time::OffsetDateTime::now_utc();
        let new = ChutesVersion::new("0.2.5".to_string(), Some("0.2.3".to_string()), now);
        let json = serde_json::to_string(&new).unwrap();
        let parsed: ChutesVersion = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.version, "0.2.5");
        assert_eq!(parsed.stable_version.as_deref(), Some("0.2.3"));

        assert!(
            time::OffsetDateTime::parse(
                &parsed.checked_at,
                &time::format_description::well_known::Rfc3339,
            )
            .is_ok()
        );

        // Unknown fields are ignored (forward-compat).
        let future = r#"{"version":"0.1.180","checked_at":"2026-04-22T10:30:00Z","future":"ok"}"#;
        assert!(serde_json::from_str::<ChutesVersion>(future).is_ok());

        // Missing required field (checked_at) is rejected.
        let missing = r#"{"version":"0.1.180"}"#;
        assert!(serde_json::from_str::<ChutesVersion>(missing).is_err());
    }

    // ──────────────────────────────────────────────────────────────────────
    // is_fresh — TTL boundary invariants
    // ──────────────────────────────────────────────────────────────────────

    #[test]
    fn test_is_fresh_ttl_boundaries() {
        let now = time::OffsetDateTime::now_utc();
        let v = ChutesVersion::new("0.1.200".to_string(), None, now);

        // Within the TTL the timestamp is fresh
        assert!(v.is_fresh(now, Duration::from_secs(60)));
        assert!(v.is_fresh(now + Duration::from_secs(29), Duration::from_secs(30)));

        // At the TTL boundary it is not fresh (strict <)
        assert!(!v.is_fresh(now + Duration::from_secs(30), Duration::from_secs(30)));

        // Past the TTL it is not fresh
        assert!(!v.is_fresh(now + Duration::from_secs(31), Duration::from_secs(30)));

        // A zero TTL is never fresh
        assert!(!v.is_fresh(now, Duration::ZERO));

        // A malformed timestamp is not fresh
        let bad = ChutesVersion {
            version: "0.1.200".to_string(),
            stable_version: None,
            checked_at: "not-rfc3339".to_string(),
        };
        assert!(!bad.is_fresh(now, Duration::from_secs(60)));
    }

    #[test]
    fn newer_npm_version_only_returns_a_newer_semver() {
        assert_eq!(
            newer_npm_version("2.0.13", "2.0.14").as_deref(),
            Some("2.0.14")
        );
        assert_eq!(newer_npm_version("2.0.13", "2.0.13"), None);
        assert_eq!(newer_npm_version("2.0.14", "2.0.13"), None);
        assert_eq!(newer_npm_version("not-a-version", "2.0.14"), None);
        assert_eq!(newer_npm_version("2.0.13", "not-a-version"), None);
    }

    fn cache(latest: Option<&str>, checked_at: &str, skipped: Option<&str>) -> UpdateCheckCache {
        UpdateCheckCache {
            latest: latest.map(str::to_owned),
            checked_at: checked_at.to_owned(),
            skipped_version: skipped.map(str::to_owned),
        }
    }

    #[test]
    fn offer_update_skips_a_dismissed_version() {
        let now = time::OffsetDateTime::now_utc();
        let stamp = now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        let dismissed = cache(Some("2.0.15"), &stamp, Some("2.0.15"));
        assert_eq!(offer_update("2.0.13", &dismissed), None);
        let newer = cache(Some("2.0.16"), &stamp, Some("2.0.15"));
        assert_eq!(offer_update("2.0.13", &newer).as_deref(), Some("2.0.16"));
        let current = cache(Some("2.0.13"), &stamp, None);
        assert_eq!(offer_update("2.0.13", &current), None);
    }

    #[test]
    fn update_check_cache_ttl_and_clock_rules() {
        let now = time::OffsetDateTime::now_utc();
        let stamp = |when: time::OffsetDateTime| {
            cache(
                Some("2.0.14"),
                &when
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap(),
                None,
            )
        };
        let ttl = Duration::from_secs(24 * 60 * 60);
        assert!(update_check_is_fresh(&stamp(now), ttl, now));
        assert!(!update_check_is_fresh(
            &stamp(now - Duration::from_secs(25 * 60 * 60)),
            ttl,
            now
        ));
        assert!(
            !update_check_is_fresh(&stamp(now + Duration::from_secs(60)), ttl, now),
            "a future timestamp must count as stale"
        );
        assert!(!update_check_is_fresh(&stamp(now), Duration::ZERO, now));
        assert!(!update_check_is_fresh(
            &cache(Some("2.0.14"), "not-rfc3339", None),
            ttl,
            now
        ));
    }
}
