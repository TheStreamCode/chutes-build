use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chutes_shell::agent::config::Config as AgentConfig;
use chutes_shell::agent::config::TraceUploadEndpoints;
use chutes_shell::util::chutes_home::chutes_home;

#[derive(Debug, clap::Args, Clone)]
pub struct TraceArgs {
    /// Session ID to export
    pub session_id: String,
    /// Output path (default: $CHUTES_BUILD_HOME/trace-exports/<session-id>.tar.gz)
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Emit machine-readable JSON output
    #[arg(long)]
    pub json: bool,
    /// Retained for compatibility; `trace` now always writes locally.
    #[arg(long, hide = true)]
    pub local: bool,
}

#[derive(serde::Serialize)]
struct TraceResult {
    session_id: String,
    status: &'static str,
    local_path: String,
}

pub async fn run(args: TraceArgs, agent_config: &AgentConfig) -> Result<()> {
    let session_dir = find_session_dir(&args.session_id)?;
    if !args.json {
        eprintln!("Found session at: {}", session_dir.display());
    }

    run_export(&args, &session_dir, agent_config).await
}

pub fn build_session_tar(
    session_dir: &Path,
    session_id: &str,
    agent_config: &AgentConfig,
) -> Result<Vec<u8>> {
    use flate2::Compression;
    use flate2::write::GzEncoder;

    tracing::info!(
        session_id = %session_id,
        session_dir = %session_dir.display(),
        "trace_cmd: building session tar.gz archive"
    );

    let mut archive_data = Vec::new();
    let mut file_count: u32 = 0;
    {
        let encoder = GzEncoder::new(&mut archive_data, Compression::default());
        let mut archive = tar::Builder::new(encoder);

        file_count += add_directory_to_tar(&mut archive, session_dir, session_id)?;

        let memtrace = crate::memory_trace::collect_for_export(
            &crate::memory_trace::default_dir(),
            crate::memory_trace::ExportLimits::default(),
        );
        for trace in &memtrace {
            append_bytes(
                &mut archive,
                &format!("{session_id}/memtrace/{}", trace.name),
                &trace.data,
            );
        }
        file_count += memtrace.len() as u32;

        let trace_config = build_trace_config_snapshot(agent_config);
        let config_bytes = serde_json::to_vec_pretty(&trace_config)?;
        append_bytes(
            &mut archive,
            &format!("{session_id}/trace_config.json"),
            &config_bytes,
        );
        file_count += 1;

        let metadata = ExportMetadata {
            session_id: session_id.to_owned(),
            chutes_version: chutes_version::full_version().to_owned(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            exported_at: chrono::Utc::now().to_rfc3339(),
            memtrace_files: memtrace.len(),
        };
        let meta_bytes = serde_json::to_vec_pretty(&metadata)?;
        append_bytes(
            &mut archive,
            &format!("{session_id}/export_metadata.json"),
            &meta_bytes,
        );
        file_count += 1;

        archive
            .into_inner()
            .and_then(|encoder| encoder.finish())
            .context("Failed to finalize tar.gz archive")?;
    }

    tracing::info!(
        session_id = %session_id,
        file_count,
        archive_bytes = archive_data.len(),
        "trace_cmd: archive built"
    );

    Ok(archive_data)
}

#[derive(serde::Serialize)]
struct ExportMetadata {
    session_id: String,
    chutes_version: String,
    os: String,
    arch: String,
    exported_at: String,
    memtrace_files: usize,
}

/// No URLs, paths, or bucket names, only booleans and config source indicators.
#[derive(serde::Serialize)]
struct TraceConfigSnapshot {
    trace_upload_enabled: bool,
    telemetry_trace_upload: Option<bool>,
    custom_upload_url: bool,
    bucket_url_source: String,
    direct_upload_configured: bool,
    has_bucket_configured: bool,
    has_region_configured: bool,
    has_custom_endpoint: bool,
    has_credentials_file: bool,
    has_inline_credentials: bool,
    has_deployment_key: bool,
}

fn build_trace_config_snapshot(agent_config: &AgentConfig) -> TraceConfigSnapshot {
    TraceConfigSnapshot {
        trace_upload_enabled: agent_config.is_trace_upload_enabled(),
        telemetry_trace_upload: agent_config.telemetry.trace_upload,
        custom_upload_url: agent_config.endpoints.trace_upload_url.is_some(),
        bucket_url_source: match agent_config.endpoints.resolve_trace_bucket_url() {
            Some(resolved) => format!("{}", resolved.source),
            None => "unconfigured".to_owned(),
        },
        direct_upload_configured: agent_config
            .endpoints
            .resolve_direct_upload_method()
            .is_some(),
        has_bucket_configured: agent_config.endpoints.trace_upload_bucket.is_some(),
        has_region_configured: agent_config.endpoints.trace_upload_region.is_some(),
        has_custom_endpoint: agent_config.endpoints.trace_upload_endpoint_url.is_some(),
        has_credentials_file: agent_config
            .endpoints
            .trace_upload_credentials_file
            .is_some(),
        has_inline_credentials: agent_config.endpoints.trace_upload_credentials.is_some(),
        has_deployment_key: agent_config.endpoints.deployment_key.is_some(),
    }
}

fn append_bytes<W: std::io::Write>(archive: &mut tar::Builder<W>, path: &str, data: &[u8]) {
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    set_mtime(&mut header);
    if let Err(e) = archive.append_data(&mut header, path, data) {
        tracing::warn!(error = %e, "trace_cmd: failed to add file to archive");
        eprintln!("  Warning: failed to add {path}: {e}");
    }
}

fn set_mtime(header: &mut tar::Header) {
    header.set_mtime(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    );
}

/// Returns the number of files added.
fn add_directory_to_tar<W: std::io::Write>(
    archive: &mut tar::Builder<W>,
    dir: &Path,
    prefix: &str,
) -> Result<u32> {
    let entries =
        std::fs::read_dir(dir).with_context(|| format!("Failed to read {}", dir.display()))?;

    let mut count: u32 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let archive_path = format!("{prefix}/{name_str}");

        if path.is_dir() {
            count += add_directory_to_tar(archive, &path, &archive_path)?;
        } else if path.is_file() {
            match std::fs::read(&path) {
                Ok(data) => {
                    append_bytes(archive, &archive_path, &data);
                    count += 1;
                }
                Err(e) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %e,
                        "trace_cmd: failed to read file for archive"
                    );
                    eprintln!("  Warning: failed to read {}: {}", path.display(), e);
                }
            }
        }
    }

    Ok(count)
}

pub(crate) fn find_session_dir(session_id: &str) -> Result<PathBuf> {
    chutes_shell::session::persistence::find_session_dir_by_id(session_id).with_context(|| {
        format!(
            "Session '{session_id}' not found under {}",
            crate::util::display_user_chutes_path("sessions")
        )
    })
}

pub fn trace_exports_dir() -> PathBuf {
    chutes_home().join("trace-exports")
}

/// Creates parent directory if needed.
pub fn save_local_bundle(
    archive: &[u8],
    session_id: &str,
    output: Option<&Path>,
) -> Result<PathBuf> {
    let output_path = match output {
        Some(p) => p.to_path_buf(),
        None => trace_exports_dir().join(format!("{session_id}.tar.gz")),
    };

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }

    std::fs::write(&output_path, archive)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    tracing::info!(
        session_id = %session_id,
        path = %output_path.display(),
        size_bytes = archive.len(),
        "trace_cmd: local bundle saved"
    );

    Ok(output_path)
}

async fn run_export(
    args: &TraceArgs,
    session_dir: &Path,
    agent_config: &AgentConfig,
) -> Result<()> {
    let session_id = args.session_id.as_str();
    if !args.json {
        eprintln!("Building session trace archive...");
    }

    let archive = build_session_tar(session_dir, session_id, agent_config)?;
    let output_path = save_local_bundle(&archive, session_id, args.output.as_deref())?;

    if args.json {
        let result = TraceResult {
            session_id: session_id.to_owned(),
            status: "exported",
            local_path: output_path.display().to_string(),
        };
        println!("{}", serde_json::to_string(&result)?);
    } else {
        let size_kb = archive.len() / 1024;
        eprintln!("Session trace exported ({size_kb} KB):");
        eprintln!("  {}", output_path.display());
        println!("{}", output_path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive_entries(archive: &[u8]) -> Vec<String> {
        let decoder = flate2::read::GzDecoder::new(archive);
        let mut archive = tar::Archive::new(decoder);
        archive
            .entries()
            .expect("archive entries are readable")
            .map(|entry| {
                entry
                    .expect("archive entry is readable")
                    .path()
                    .expect("archive entry has a path")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    #[test]
    fn built_archive_contains_session_files_metadata_and_memtrace() {
        let temp = tempfile::tempdir().expect("temp dir");
        let session_dir = temp.path().join("session");
        std::fs::create_dir_all(session_dir.join("subagents")).expect("session dir");
        std::fs::write(session_dir.join("updates.jsonl"), b"{\"update\":1}\n")
            .expect("session log");
        std::fs::write(session_dir.join("subagents").join("meta.json"), b"{}")
            .expect("subagent metadata");

        let archive =
            build_session_tar(&session_dir, "session-1", &AgentConfig::default()).expect("archive");
        let entries = archive_entries(&archive);

        assert!(entries.iter().any(|e| e == "session-1/updates.jsonl"));
        assert!(entries.iter().any(|e| e == "session-1/subagents/meta.json"));
        assert!(
            entries
                .iter()
                .any(|e| e == "session-1/export_metadata.json")
        );
        assert!(entries.iter().any(|e| e == "session-1/trace_config.json"));
    }

    #[test]
    fn save_local_bundle_honors_explicit_output_path() {
        let temp = tempfile::tempdir().expect("temp dir");
        let output = temp.path().join("nested").join("export.tar.gz");

        let saved =
            save_local_bundle(b"archive-bytes", "session-1", Some(&output)).expect("bundle saved");

        assert_eq!(saved, output);
        assert_eq!(
            std::fs::read(&saved).expect("saved archive"),
            b"archive-bytes"
        );
    }

    #[test]
    fn local_export_result_serializes_local_fields_only() {
        let result = TraceResult {
            session_id: "session-1".to_owned(),
            status: "exported",
            local_path: "/tmp/session-1.tar.gz".to_owned(),
        };

        let json = serde_json::to_value(&result).expect("serialize result");

        assert_eq!(json["session_id"], "session-1");
        assert_eq!(json["status"], "exported");
        assert_eq!(json["local_path"], "/tmp/session-1.tar.gz");
        assert!(json.get("url").is_none());
        assert!(json.get("turns").is_none());
        assert!(json.get("turn_prefix").is_none());
        assert!(json.get("fallback_reason").is_none());
    }
}
