//! Chutes-native discovery and multimodal generation tools.

use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use chutes_build_core::media::{ChutesMediaClient, MediaError, MediaResponse};
use tokio::io::AsyncWriteExt as _;

use crate::types::output::{MediaArtifact, MediaArtifactKind, ToolOutput};
use crate::types::requirements::{Expr, ToolRequirement};
use crate::types::resources::Cwd;
use crate::types::tool::{ToolKind, ToolNamespace};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    Speech,
}

impl MediaKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Speech => "speech",
        }
    }
}

/// The public catalogue is several hundred records and generation commands may
/// run back-to-back; caching it briefly keeps `/imagine` from refetching all
/// pages on every call while still following models that come and go.
const CATALOG_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);
static CATALOG_CACHE: std::sync::LazyLock<
    tokio::sync::Mutex<Option<(std::time::Instant, serde_json::Value)>>,
> = std::sync::LazyLock::new(|| tokio::sync::Mutex::new(None));

async fn shared_catalog(client: &ChutesMediaClient) -> Result<serde_json::Value, String> {
    {
        let guard = CATALOG_CACHE.lock().await;
        if let Some((fetched_at, catalog)) = guard.as_ref()
            && fetched_at.elapsed() < CATALOG_CACHE_TTL
        {
            return Ok(catalog.clone());
        }
    }
    let catalog = client.list().await.map_err(|error| error.to_string())?;
    *CATALOG_CACHE.lock().await = Some((std::time::Instant::now(), catalog.clone()));
    Ok(catalog)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ListMediaModelsInput {
    /// Optional media capability filter.
    pub kind: Option<MediaKind>,
    /// Optional case-insensitive text filter over name, slug, template, and tagline.
    pub query: Option<String>,
    /// Maximum results to return (1..100, default 25).
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct DescribeMediaModelInput {
    /// Chute id, slug, or model name returned by `list_media_models`.
    pub model: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct GenerateMediaInput {
    /// Chute id, slug, or model name. Leave empty to let the tool pick a
    /// currently available model of `kind` from the live public catalog; a
    /// plain name is resolved against that catalog too.
    #[serde(default)]
    pub model: String,
    /// Expected output family.
    pub kind: MediaKind,
    /// Text prompt. Placed into the cord's own prompt field (`prompt`, `text`,
    /// ... — whichever it declares), so a plain
    /// `{model, kind, prompt}` call works without inspecting the schema first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Extra cord payload fields, merged over `prompt`. Only needed for
    /// non-default settings (size, steps, voice, input assets, ...).
    /// Workspace file paths in non-text fields are encoded as base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    /// Optional cord name or public path. The primary POST cord is selected by default.
    pub cord: Option<String>,
    /// Relative output directory within the current workspace.
    pub output_dir: Option<String>,
    /// Optional safe filename stem. The extension is selected from the response type.
    pub filename: Option<String>,
}

#[derive(Debug, Default)]
pub struct ListMediaModelsTool;

impl crate::types::tool_metadata::ToolMetadata for ListMediaModelsTool {
    fn kind(&self) -> ToolKind {
        ToolKind::List
    }

    fn tool_namespace(&self) -> ToolNamespace {
        ToolNamespace::ChutesBuild
    }

    fn description_template(&self) -> &str {
        "List public Chutes media models for image generation/editing, video, and speech. This queries the live Chutes catalog and never exposes the API key."
    }

    fn requires_expr(&self) -> Expr<ToolRequirement> {
        Expr::True
    }
}

impl chutes_tool_runtime::Tool for ListMediaModelsTool {
    type Args = ListMediaModelsInput;
    type Output = ToolOutput;

    fn id(&self) -> chutes_tool_protocol::ToolId {
        tool_id("list_media_models")
    }

    fn description(
        &self,
        _: &chutes_tool_runtime::ListToolsContext,
    ) -> chutes_tool_types::ToolDescription {
        chutes_tool_types::ToolDescription::new(
            "list_media_models",
            crate::types::tool_metadata::ToolMetadata::description_template(self),
        )
    }

    fn capabilities(&self) -> chutes_tool_protocol::ToolCapabilities {
        read_only_capabilities()
    }

    async fn run(
        &self,
        ctx: chutes_tool_runtime::ToolCallContext,
        input: ListMediaModelsInput,
    ) -> Result<ToolOutput, chutes_tool_runtime::ToolError> {
        let credentials = super::resolve_credentials(&ctx)
            .map_err(|error| execution_error("list_media_models", error))?;
        let client = ChutesMediaClient::from_credentials(credentials)
            .map_err(|error| execution_error("list_media_models", error))?;
        let catalog = shared_catalog(&client)
            .await
            .map_err(|error| execution_error("list_media_models", error))?;
        let query = input
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty());
        let limit = input.limit.unwrap_or(25).clamp(1, 100);
        let models = catalog_records(&catalog)
            .into_iter()
            .filter_map(summarize_model)
            .filter(|model| {
                input
                    .kind
                    .is_none_or(|kind| model["kind"].as_str() == Some(kind.as_str()))
                    && query.is_none_or(|query| {
                        model
                            .to_string()
                            .to_lowercase()
                            .contains(&query.to_lowercase())
                    })
            })
            .take(limit)
            .collect::<Vec<_>>();
        let count = models.len();
        let result = if count == 0 {
            serde_json::json!({
                "count": count,
                "models": models,
                "message": empty_media_message(input.kind),
            })
        } else {
            serde_json::json!({ "count": count, "models": models })
        };
        pretty_text(result, "list_media_models")
    }
}

fn empty_media_message(kind: Option<MediaKind>) -> String {
    let category = kind.map_or("media", MediaKind::as_str);
    format!(
        "No {category} models are currently available in the Chutes catalog. {category} generation cannot be performed right now.",
    )
}

#[derive(Debug, Default)]
pub struct DescribeMediaModelTool;

impl crate::types::tool_metadata::ToolMetadata for DescribeMediaModelTool {
    fn kind(&self) -> ToolKind {
        ToolKind::Read
    }

    fn tool_namespace(&self) -> ToolNamespace {
        ToolNamespace::ChutesBuild
    }

    fn description_template(&self) -> &str {
        "Describe a Chutes media model, its callable cords, input schemas, methods, and output types before generation."
    }

    fn requires_expr(&self) -> Expr<ToolRequirement> {
        Expr::True
    }
}

impl chutes_tool_runtime::Tool for DescribeMediaModelTool {
    type Args = DescribeMediaModelInput;
    type Output = ToolOutput;

    fn id(&self) -> chutes_tool_protocol::ToolId {
        tool_id("describe_media_model")
    }

    fn description(
        &self,
        _: &chutes_tool_runtime::ListToolsContext,
    ) -> chutes_tool_types::ToolDescription {
        chutes_tool_types::ToolDescription::new(
            "describe_media_model",
            crate::types::tool_metadata::ToolMetadata::description_template(self),
        )
    }

    fn capabilities(&self) -> chutes_tool_protocol::ToolCapabilities {
        read_only_capabilities()
    }

    async fn run(
        &self,
        ctx: chutes_tool_runtime::ToolCallContext,
        input: DescribeMediaModelInput,
    ) -> Result<ToolOutput, chutes_tool_runtime::ToolError> {
        let credentials = super::resolve_credentials(&ctx)
            .map_err(|error| execution_error("describe_media_model", error))?;
        let client = ChutesMediaClient::from_credentials(credentials)
            .map_err(|error| execution_error("describe_media_model", error))?;
        let (detail, _identifier) = resolve_model_detail(&client, input.model.trim())
            .await
            .map_err(|error| execution_error("describe_media_model", error))?;
        pretty_text(compact_detail(&detail), "describe_media_model")
    }
}

#[derive(Debug, Default)]
pub struct GenerateMediaTool;

impl crate::types::tool_metadata::ToolMetadata for GenerateMediaTool {
    fn compact_input_schema(&self) -> bool {
        true
    }

    fn kind(&self) -> ToolKind {
        ToolKind::Other
    }

    fn tool_namespace(&self) -> ToolNamespace {
        ToolNamespace::ChutesBuild
    }

    fn description_template(&self) -> &str {
        "Generate or edit an image, generate a video, or synthesize speech with a Chutes model. For speech-to-text, prefer the transcribe_audio tool. `{kind, prompt}` is enough: when `model` is omitted the tool picks a currently available model of that kind from the live catalog, so no model name has to be guessed or hardcoded. When `model` is set it is resolved against the catalog (a chute id is the most direct form), the cord is selected, and the prompt is placed into the field that cord declares; video models that take structured content receive a text part. Required fields with schema defaults are filled automatically. Add `params` only for non-default settings (size, ratio, duration, resolution, steps, voice) or to pass a workspace file as an input asset. Call describe_media_model only when a call reports a schema mismatch or you need an exact field name. Outputs and a provenance sidecar are saved only inside the current workspace."
    }

    fn requires_expr(&self) -> Expr<ToolRequirement> {
        Expr::True
    }
}

impl chutes_tool_runtime::Tool for GenerateMediaTool {
    type Args = GenerateMediaInput;
    type Output = ToolOutput;

    fn id(&self) -> chutes_tool_protocol::ToolId {
        tool_id("generate_media")
    }

    fn description(
        &self,
        _: &chutes_tool_runtime::ListToolsContext,
    ) -> chutes_tool_types::ToolDescription {
        chutes_tool_types::ToolDescription::new(
            "generate_media",
            crate::types::tool_metadata::ToolMetadata::description_template(self),
        )
    }

    fn capabilities(&self) -> chutes_tool_protocol::ToolCapabilities {
        chutes_tool_protocol::ToolCapabilities {
            is_read_only: false,
            tool_scope: Some(chutes_tool_protocol::ToolScope::Write),
            ..Default::default()
        }
    }

    async fn run(
        &self,
        ctx: chutes_tool_runtime::ToolCallContext,
        input: GenerateMediaInput,
    ) -> Result<ToolOutput, chutes_tool_runtime::ToolError> {
        let resources = crate::types::tool_metadata::shared_resources(&ctx)?;
        let cwd = resources.lock().await.require::<Cwd>()?.0.clone();
        let credentials = super::resolve_credentials(&ctx)
            .map_err(|error| execution_error("generate_media", error))?;
        let client = ChutesMediaClient::from_credentials(credentials)
            .map_err(|error| execution_error("generate_media", error))?;
        let (detail, resolved_model, fallback_note) =
            resolve_with_fallback(&client, input.model.trim(), input.kind)
                .await
                .map_err(|error| execution_error("generate_media", error))?;
        let cord = select_cord(&detail, input.kind, input.cord.as_deref())
            .map_err(|error| execution_error("generate_media", error))?;
        let invoke_base = invoke_base_url(&detail)
            .ok_or_else(|| execution_error("generate_media", "model has no invocation URL"))?;
        let mut params = match input.params {
            Some(serde_json::Value::Object(params)) => params,
            None | Some(serde_json::Value::Null) => serde_json::Map::new(),
            Some(_) => {
                return Err(execution_error(
                    "generate_media",
                    "params must be a JSON object",
                ));
            }
        };
        normalize_params_for_cord(&cord.schema, &mut params);
        if let Some(prompt) = input.prompt.as_deref() {
            apply_prompt(&cord.schema, &mut params, prompt);
        }
        if params.is_empty() {
            return Err(execution_error(
                "generate_media",
                format!(
                    "nothing to send: provide `prompt` (or `params`). {}",
                    describe_schema(&cord.schema)
                ),
            ));
        }
        inject_required_defaults(&cord.schema, &mut params);
        let allow_unknown = env_flag_default("CHUTES_ALLOW_UNKNOWN_PARAMS", false);
        if let Err(error) = validate_schema_fields(&cord.schema, &params, allow_unknown) {
            if inject_required_model(&cord.schema, &mut params, &resolved_model)
                && validate_schema_fields(&cord.schema, &params, allow_unknown).is_ok()
            {
                // The model was required by the cord wrapper and is now filled
                // with the resolved catalogue entry.
            } else {
                return Err(execution_error("generate_media", error));
            }
        }
        encode_workspace_assets(&mut params, &cwd)
            .await
            .map_err(|error| execution_error("generate_media", error))?;

        if env_flag_default("CHUTES_WARMUP", true) {
            let _ = client.warmup(&resolved_model).await;
        }
        let url = format!("{}{}", invoke_base.trim_end_matches('/'), cord.path);
        let response = invoke_with_cold_start_retry(
            &client,
            &resolved_model,
            &url,
            &cord.method,
            &serde_json::Value::Object(params),
            env_usize("CHUTES_COLD_START_RETRIES", 4).min(10),
        )
        .await
        .map_err(|error| execution_error("generate_media", error))?;
        let media = resolve_media_response(&client, response, input.kind)
            .await
            .map_err(|error| execution_error("generate_media", error))?;
        assert_content_type(input.kind, &media.content_type)
            .map_err(|error| execution_error("generate_media", error))?;
        let sniff = media
            .read_prefix(8 * 1024)
            .await
            .map_err(|error| execution_error("generate_media", error))?;
        let detected = verify_media_content(input.kind, &sniff)
            .map_err(|error| execution_error("generate_media", error))?;

        let configured_output = input.output_dir.clone().or_else(|| {
            std::env::var("CHUTES_OUTPUT_DIR").ok().map(|base| {
                PathBuf::from(base)
                    .join(input.kind.as_str())
                    .to_string_lossy()
                    .into_owned()
            })
        });
        let output_dir = secure_output_dir(&cwd, configured_output.as_deref(), input.kind)
            .await
            .map_err(|error| execution_error("generate_media", error))?;
        let extension = detected
            .map(|detected| detected.extension())
            .unwrap_or_else(|| extension_for(&media.content_type, input.kind));
        let stem = input
            .filename
            .as_deref()
            .map(sanitize_filename)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(default_filename_stem);
        let path = output_dir.join(format!("{stem}.{extension}"));
        let provenance = if env_flag_default("CHUTES_PROVENANCE", true) {
            let mut provenance = serde_json::json!({
                "provider": "chutes",
                "model": &resolved_model,
                "kind": input.kind.as_str(),
                "cord": cord.path,
                "content_type": &media.content_type,
                "cost": media.cost,
                "created_at": chrono::Utc::now().to_rfc3339(),
            });
            if let (Some(note), Some(object)) =
                (fallback_note.as_deref(), provenance.as_object_mut())
            {
                object.insert(
                    "fallback_note".to_owned(),
                    serde_json::Value::String(note.to_owned()),
                );
            }
            Some(
                serde_json::to_vec_pretty(&provenance)
                    .map_err(|error| execution_error("generate_media", error))?,
            )
        } else {
            None
        };
        let sidecar = write_artifact_bundle(
            &path,
            &media,
            provenance.as_deref(),
            &format!("{extension}.provenance.json"),
        )
        .await
        .map_err(|error| execution_error("generate_media", error))?;
        let byte_len = media.byte_len();

        Ok(ToolOutput::MediaArtifact(MediaArtifact {
            schema_version: MediaArtifact::SCHEMA_VERSION,
            kind: match input.kind {
                MediaKind::Image => MediaArtifactKind::Image,
                MediaKind::Video => MediaArtifactKind::Video,
                MediaKind::Speech => MediaArtifactKind::Speech,
            },
            path,
            mime_type: media.content_type,
            byte_len,
            provenance_path: sidecar,
            provider: "chutes".to_owned(),
            model: resolved_model,
            cost: media.cost,
        }))
    }
}

#[derive(Debug, Clone)]
struct Cord {
    name: String,
    path: String,
    method: String,
    content_type: Option<String>,
    schema: Option<serde_json::Value>,
}

fn catalog_records(value: &serde_json::Value) -> Vec<&serde_json::Value> {
    value
        .as_array()
        .or_else(|| value.get("items").and_then(serde_json::Value::as_array))
        .or_else(|| value.get("chutes").and_then(serde_json::Value::as_array))
        .or_else(|| value.get("data").and_then(serde_json::Value::as_array))
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

/// Everything a kind classifier may look at for one catalog record: template,
/// tagline, name/slug, a bounded readme slice (the listing carries it, and several
/// media chutes have an empty tagline), and the cords.
fn record_searchable(value: &serde_json::Value) -> String {
    let mut text = String::new();
    for key in ["standard_template", "template", "tagline", "name", "slug"] {
        if let Some(part) = value.get(key).and_then(serde_json::Value::as_str) {
            text.push_str(part);
            text.push(' ');
        }
    }
    if let Some(readme) = value.get("readme").and_then(serde_json::Value::as_str) {
        text.extend(readme.chars().take(2000));
        text.push(' ');
    }
    if let Some(cords) = value.get("cords") {
        text.push_str(&cords.to_string());
    }
    text
}

/// The identifier `GET /chutes/{id}` accepts: the chute id. Slugs and names only
/// address the public docs page; `describe` 404s on them.
fn record_identifier(record: &serde_json::Value) -> Option<String> {
    first_string(record, &["chute_id", "id", "slug", "name"])
}

/// Human-facing label used in notes and errors.
fn record_label(record: &serde_json::Value) -> Option<String> {
    first_string(record, &["slug", "name", "chute_id", "id"])
}

fn is_disabled(record: &serde_json::Value) -> bool {
    record
        .get("disabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

/// Records that share a model family but are not generation endpoints: editors,
/// OCR/classification helpers, multimodal chat models, and embeddings.
fn is_non_generation_media(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "ocr",
        "classifier",
        "nsfw",
        "docuextract",
        "document extraction",
        "embedding",
        "rerank",
        "multimodal reasoning",
        "tool call",
        "tool-call",
        "chat completion",
    ]
    .iter()
    .any(|term| text.contains(term))
}

/// Chat completion chutes commonly mention images, video, and audio in their
/// readme, so keyword matching alone would offer them as media generators.
fn is_chat_only_record(value: &serde_json::Value) -> bool {
    matches!(
        first_string(value, &["standard_template", "template"]).as_deref(),
        Some("vllm")
    )
}

/// The generation family a catalogue record can serve, or `None` for chat
/// models, classifiers, OCR, embeddings, and other non-generation records.
fn media_kind_for_record(value: &serde_json::Value) -> Option<&'static str> {
    if is_chat_only_record(value) {
        return None;
    }
    let searchable = record_searchable(value);
    if is_non_generation_media(&searchable) {
        return None;
    }
    infer_kind(&searchable)
}

/// Order candidates by how likely they are to serve now: hot first, then active
/// instances, then invocation count. Deterministic for tests.
fn record_score(record: &serde_json::Value) -> i64 {
    let mut score = 0i64;
    if record
        .get("hot")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        score += 1_000_000;
    }
    let active = record
        .get("instances")
        .and_then(serde_json::Value::as_array)
        .map(|instances| {
            instances
                .iter()
                .filter(|instance| {
                    instance
                        .get("active")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);
    score += (active.min(1000) as i64) * 1_000;
    let invocations = record
        .get("invocation_count")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    score += invocations.min(1_000_000) / 100;
    score
}

/// Labels of generation models for `kind`, best first, skipping `exclude` and any
/// non-generation record.
fn media_candidates(
    catalog: &serde_json::Value,
    kind: MediaKind,
    exclude: Option<&str>,
) -> Vec<String> {
    let excluded = exclude.map(normalize_model_key);
    let mut seen = std::collections::HashSet::new();
    let mut candidates: Vec<(i64, String)> = catalog_records(catalog)
        .into_iter()
        .filter(|record| !is_disabled(record))
        .filter_map(|record| {
            let label = record_label(record)?;
            let key = normalize_model_key(&label);
            if excluded.as_deref() == Some(key.as_str()) || !seen.insert(key) {
                return None;
            }
            if media_kind_for_record(record).is_none_or(|found| found != kind.as_str()) {
                return None;
            }
            Some((record_score(record), label))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().map(|(_, label)| label).collect()
}

/// The callable identifier for a catalog label: the chute id, else the label.
fn catalog_identifier(catalog: &serde_json::Value, label: &str) -> Option<String> {
    let wanted = normalize_model_key(label);
    catalog_records(catalog)
        .into_iter()
        .find(|record| {
            ["slug", "name", "chute_id", "id"].iter().any(|field| {
                first_string(record, &[*field])
                    .is_some_and(|value| normalize_model_key(&value) == wanted)
            })
        })
        .and_then(record_identifier)
}

fn summarize_model(value: &serde_json::Value) -> Option<serde_json::Value> {
    let name = first_string(value, &["name", "slug", "chute_id", "id"])?;
    let slug = first_string(value, &["slug"]);
    let tagline = first_string(value, &["tagline"]);
    let template = first_string(value, &["standard_template", "template"]);
    Some(serde_json::json!({
        "id": first_string(value, &["chute_id", "id"]),
        "name": name,
        "slug": slug,
        "username": first_string(value, &["username"])
            .or_else(|| value.pointer("/user/username").and_then(serde_json::Value::as_str).map(str::to_owned)),
        "tagline": tagline,
        "template": template,
        "kind": media_kind_for_record(value),
    }))
}

fn compact_detail(value: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": first_string(value, &["chute_id", "id"]),
        "name": first_string(value, &["name", "slug", "chute_id", "id"]),
        "slug": first_string(value, &["slug"]),
        "username": first_string(value, &["username"])
            .or_else(|| value.pointer("/user/username").and_then(serde_json::Value::as_str).map(str::to_owned)),
        "tagline": first_string(value, &["tagline"]),
        "template": first_string(value, &["standard_template", "template"]),
        "invoke_base_url": invoke_base_url(value),
        "cords": parse_cords(value).into_iter().map(|cord| serde_json::json!({
            "name": cord.name,
            "path": cord.path,
            "method": cord.method,
            "output_content_type": cord.content_type,
            "input_schema": cord.schema,
        })).collect::<Vec<_>>(),
    })
}

fn parse_cords(value: &serde_json::Value) -> Vec<Cord> {
    value
        .get("cords")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .map(|cord| {
            let path =
                first_string(cord, &["public_api_path", "path"]).unwrap_or_else(|| "/".to_owned());
            let path = if path.starts_with('/') {
                path
            } else {
                format!("/{path}")
            };
            Cord {
                name: first_string(cord, &["name"]).unwrap_or_else(|| {
                    path.trim_start_matches('/')
                        .split('/')
                        .next_back()
                        .unwrap_or("generate")
                        .to_owned()
                }),
                path,
                method: first_string(cord, &["public_api_method", "method"])
                    .unwrap_or_else(|| "POST".to_owned())
                    .to_uppercase(),
                content_type: first_string(cord, &["output_content_type"]),
                schema: first_value(cord, &["input_schema", "minimal_input_schema", "input"])
                    .or_else(|| cord.pointer("/schema/input").cloned()),
            }
        })
        .collect()
}

/// Field names cords use for their main free-text input, most specific first.
/// `apply_prompt` picks the first one the cord actually declares, so callers
/// pass `prompt` and the tool adapts to `text` (speech) without a describe
/// round-trip.
const PROMPT_FIELDS: &[&str] = &[
    "prompt",
    "text",
    "text_prompt",
    "prompt_text",
    "input_text",
    "description",
    "query",
];

/// Fetch a model's detail, accepting a plain catalog name where the API
/// expects an id or slug.
///
/// `describe` is a keyed lookup, so a human-facing name ("FLUX.1 schnell")
/// 404s and the caller has to run `list_media_models` first. On failure this
/// searches the catalog once and retries with the record's own slug/id;
/// returns the identifier that resolved, for warmup and provenance.
pub(crate) async fn resolve_model_detail(
    client: &ChutesMediaClient,
    model: &str,
) -> Result<(serde_json::Value, String), String> {
    if model.is_empty() {
        return Err("model must not be empty".to_owned());
    }
    let direct = client.describe(model).await;
    if let Ok(detail) = direct {
        return Ok((detail, model.to_owned()));
    }
    let catalog = shared_catalog(client).await.map_err(|error| {
        format!("model `{model}` was not found and the catalog lookup failed: {error}")
    })?;
    let records = catalog_records(&catalog);
    let wanted = normalize_model_key(model);
    let matched = records
        .iter()
        .find(|record| model_keys(record).iter().any(|key| key == &wanted))
        .or_else(|| {
            records.iter().find(|record| {
                ["slug", "name"].iter().any(|field| {
                    first_string(record, &[*field])
                        .is_some_and(|value| normalize_model_key(&value).contains(&wanted))
                })
            })
        });
    let Some(record) = matched else {
        let mut candidates: Vec<String> = records
            .iter()
            .filter_map(|record| first_string(record, &["slug", "name"]))
            .take(15)
            .collect();
        candidates.sort();
        return Err(format!(
            "model `{model}` was not found in the Chutes catalog. Known models include: {}. \
             Use list_media_models with a `query` to search the full catalog.",
            candidates.join(", ")
        ));
    };
    let identifier = record_identifier(record)
        .ok_or_else(|| format!("catalog entry for `{model}` has no usable identifier"))?;
    let detail = client.describe(&identifier).await.map_err(|error| {
        format!("model `{model}` resolved to `{identifier}` but describe failed: {error}")
    })?;
    Ok((detail, identifier))
}

/// Resolve the requested model, falling back to same-kind catalog
/// alternatives when it is gone. Returns the detail, the id that will
/// actually serve, and a provenance note when a substitution happened.
///
/// At most two alternatives are described: models come and go, but the
/// substitution must stay cheap and legible. When nothing can serve, the
/// error names everything tried and points at `list_media_models`.
async fn resolve_with_fallback(
    client: &ChutesMediaClient,
    model: &str,
    kind: MediaKind,
) -> Result<(serde_json::Value, String, Option<String>), String> {
    let model = model.trim();
    // An omitted model is the normal `/imagine` path: ask the live catalog which
    // generation chutes are available right now instead of pinning a name that
    // can disappear or be renamed.
    if model.is_empty() {
        let catalog = shared_catalog(client).await.map_err(|error| {
            format!(
                "no {} model was requested and the catalog lookup failed: {error}",
                kind.as_str()
            )
        })?;
        let Some(label) = media_candidates(&catalog, kind, None).into_iter().next() else {
            return Err(format!(
                "no {} model is currently available in the Chutes catalog; call list_media_models kind={} to browse alternatives",
                kind.as_str(),
                kind.as_str()
            ));
        };
        let identifier = catalog_identifier(&catalog, &label).unwrap_or_else(|| label.clone());
        let detail = client.describe(&identifier).await.map_err(|error| {
            format!(
                "auto-selected {} model `{label}` could not be described: {error}",
                kind.as_str()
            )
        })?;
        return Ok((
            detail,
            identifier,
            Some(format!("auto-selected `{label}` from the live catalog")),
        ));
    }
    match resolve_model_detail(client, model).await {
        Ok((detail, id)) => Ok((detail, id, None)),
        Err(first_error) => {
            let catalog = shared_catalog(client).await.map_err(|error| {
                format!("{first_error} (catalog lookup for alternatives failed: {error})")
            })?;
            let mut tried = vec![model.to_owned()];
            let mut candidates = equivalent_media_models(&catalog, model, kind);
            if candidates.is_empty() {
                candidates = media_candidates(&catalog, kind, Some(model));
            }
            for candidate in candidates.into_iter().take(2) {
                tried.push(candidate.clone());
                let identifier =
                    catalog_identifier(&catalog, &candidate).unwrap_or_else(|| candidate.clone());
                match client.describe(&identifier).await {
                    Ok(detail) => {
                        let note = format!(
                            "model `{model}` was not found; using available {} model `{candidate}`",
                            kind.as_str()
                        );
                        return Ok((detail, identifier, Some(note)));
                    }
                    Err(_) => continue,
                }
            }
            Err(format!(
                "{first_error} No available {} model could serve the request (tried: {}). Use list_media_models kind={} to browse alternatives.",
                kind.as_str(),
                tried.join(", "),
                kind.as_str()
            ))
        }
    }
}

/// Catalog slugs whose inferred kind matches, excluding the failed name.
/// Pure over a fetched body so the selection stays hermetic and testable.
fn equivalent_media_models(
    catalog: &serde_json::Value,
    exclude: &str,
    kind: MediaKind,
) -> Vec<String> {
    media_candidates(catalog, kind, Some(exclude))
}

/// Lowercase alphanumerics only, so "FLUX.1 schnell", "flux-1-schnell" and
/// "FLUX.1-schnell" all compare equal.
fn normalize_model_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Normalized identifiers a caller may use for a catalog record: slug, name,
/// ids, and the model name without its vendor prefix (`alibaba/wan-3.0` also
/// answers to `wan3.0`).
fn model_keys(record: &serde_json::Value) -> Vec<String> {
    let mut keys = Vec::new();
    let mut push = |value: &str| {
        let key = normalize_model_key(value);
        if !key.is_empty() && !keys.contains(&key) {
            keys.push(key);
        }
    };
    for field in ["slug", "name", "chute_id", "id"] {
        if let Some(value) = first_string(record, &[field]) {
            push(&value);
        }
    }
    if let Some(name) = first_string(record, &["name"])
        && let Some((_, short)) = name.rsplit_once('/')
    {
        push(short);
    }
    keys
}

/// Move caller fields under a cord's single object wrapper (`args`,
/// `input_args`, ...). A caller naturally writes `width`/`height` at the top
/// level, while these cords expect them inside the wrapper; merging here keeps
/// both forms working without a describe round-trip.
fn normalize_params_for_cord(
    schema: &Option<serde_json::Value>,
    params: &mut serde_json::Map<String, serde_json::Value>,
) {
    let Some(wrapper) = single_prompt_wrapper(schema) else {
        return;
    };
    let mut nested = match params.remove(&wrapper) {
        Some(serde_json::Value::Object(nested)) => nested,
        Some(other) => {
            // Leave a non-object wrapper alone for validation to report.
            params.insert(wrapper, other);
            return;
        }
        None => serde_json::Map::new(),
    };
    for (key, value) in std::mem::take(params) {
        nested.entry(key).or_insert(value);
    }
    params.insert(wrapper, serde_json::Value::Object(nested));
}

/// Some image cords require the selected model inside their `args` wrapper.
/// Local validation reports it; fill it with the already resolved catalogue
/// identifier and let validation run once more.
fn inject_required_model(
    schema: &Option<serde_json::Value>,
    params: &mut serde_json::Map<String, serde_json::Value>,
    resolved_model: &str,
) -> bool {
    if resolved_model.trim().is_empty() {
        return false;
    }
    if let Some(wrapper) = single_prompt_wrapper(schema) {
        let entry = params
            .entry(wrapper)
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        let Some(nested) = entry.as_object_mut() else {
            return false;
        };
        nested
            .entry("model")
            .or_insert_with(|| serde_json::Value::String(resolved_model.to_owned()));
        return true;
    }
    params
        .entry("model")
        .or_insert_with(|| serde_json::Value::String(resolved_model.to_owned()));
    true
}

/// Place `prompt` into the field this cord declares for free text, leaving an
/// explicit `params` entry untouched.
///
/// Cords can declare either a plain text field (`prompt`, `text`, ...) or a
/// structured content array (`content: [{type: "text", text: ...}]`, as Wan
/// 3.0 does). With no published schema it falls back to `prompt`, the
/// overwhelmingly common field name. When a schema exists but declares no
/// text input, nothing is inserted: guessing would trip unknown-field
/// validation, whereas the resulting error names the fields the cord accepts.
fn apply_prompt(
    schema: &Option<serde_json::Value>,
    params: &mut serde_json::Map<String, serde_json::Value>,
    prompt: &str,
) {
    if let Some((container, field)) = prompt_target(schema) {
        insert_prompt_value(
            params,
            container.as_deref(),
            &field,
            serde_json::Value::String(prompt.to_owned()),
        );
        return;
    }
    if let Some((container, field)) = content_prompt_target(schema) {
        insert_prompt_value(
            params,
            container.as_deref(),
            &field,
            serde_json::json!([{ "type": "text", "text": prompt }]),
        );
        return;
    }
    // A v2 chute can publish `{"properties":{"args":{"type":"any"}}}` without
    // the nested properties (or with `$ref`s we cannot resolve). The prompt
    // still belongs inside that single wrapper object.
    if let Some(wrapper) = single_prompt_wrapper(schema) {
        let entry = params
            .entry(wrapper)
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(map) = entry.as_object_mut() {
            map.entry("prompt")
                .or_insert_with(|| serde_json::Value::String(prompt.to_owned()));
        }
        return;
    }
    if schema.is_none() {
        params
            .entry("prompt")
            .or_insert_with(|| serde_json::Value::String(prompt.to_owned()));
    }
}

fn insert_prompt_value(
    params: &mut serde_json::Map<String, serde_json::Value>,
    container: Option<&str>,
    field: &str,
    value: serde_json::Value,
) {
    let slot = match container {
        Some(wrapper) => {
            let entry = params
                .entry(wrapper.to_owned())
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            match entry.as_object_mut() {
                Some(map) => map,
                // The caller passed a non-object under the wrapper key; leave
                // it alone and let schema validation report it.
                None => return,
            }
        }
        None => params,
    };
    slot.entry(field.to_owned()).or_insert(value);
}

/// Locate a structured content input such as `content: [{type, text, ...}]`
/// as `(wrapper, field)`, descending one level into a single-object wrapper.
fn content_prompt_target(schema: &Option<serde_json::Value>) -> Option<(Option<String>, String)> {
    let properties = schema.as_ref()?.get("properties")?.as_object()?;
    if let Some(field) = structured_content_field(properties) {
        return Some((None, field));
    }
    properties.iter().find_map(|(key, value)| {
        let nested = value.get("properties")?.as_object()?;
        structured_content_field(nested).map(|field| (Some(key.clone()), field))
    })
}

fn structured_content_field(
    properties: &serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    properties
        .iter()
        .find_map(|(name, spec)| is_structured_prompt_array(spec).then(|| name.clone()))
}

fn is_structured_prompt_array(spec: &serde_json::Value) -> bool {
    let Some(items) = spec.get("items") else {
        return false;
    };
    let mut item_schemas = Vec::new();
    match items {
        serde_json::Value::Object(map) => {
            for key in ["oneOf", "anyOf"] {
                if let Some(options) = map.get(key).and_then(serde_json::Value::as_array) {
                    item_schemas.extend(options.iter());
                }
            }
            if item_schemas.is_empty() {
                item_schemas.push(items);
            }
        }
        serde_json::Value::Array(options) => item_schemas.extend(options.iter()),
        _ => return false,
    }
    item_schemas.iter().any(|item| item_accepts_text_part(item))
}

fn item_accepts_text_part(item: &serde_json::Value) -> bool {
    let Some(properties) = item
        .get("properties")
        .and_then(serde_json::Value::as_object)
    else {
        return false;
    };
    let text_is_string = properties
        .get("text")
        .and_then(|spec| spec.get("type"))
        .and_then(serde_json::Value::as_str)
        == Some("string");
    let type_is_text = properties
        .get("type")
        .and_then(|spec| spec.get("const"))
        .and_then(serde_json::Value::as_str)
        == Some("text");
    text_is_string && type_is_text
}

/// Fill required top-level fields that declare a non-null schema default.
/// Some published cords (the Wan 3.0 video models) mark `duration` required
/// while giving it a default; JSON Schema validation does not apply defaults
/// by itself, so do it before validating or sending.
fn inject_required_defaults(
    schema: &Option<serde_json::Value>,
    params: &mut serde_json::Map<String, serde_json::Value>,
) {
    let Some(schema) = schema.as_ref() else {
        return;
    };
    let Some(properties) = schema
        .get("properties")
        .and_then(serde_json::Value::as_object)
    else {
        return;
    };
    let Some(required) = schema.get("required").and_then(serde_json::Value::as_array) else {
        return;
    };
    for name in required.iter().filter_map(serde_json::Value::as_str) {
        if params.contains_key(name) {
            continue;
        }
        if let Some(default) = properties
            .get(name)
            .and_then(|spec| spec.get("default"))
            .filter(|value| !value.is_null())
        {
            params.insert(name.to_owned(), default.clone());
        }
    }
}

/// Locate the prompt field as `(wrapper, field)`, descending one level into a
/// single-object wrapper (the `args` shape some cords require).
fn prompt_target(schema: &Option<serde_json::Value>) -> Option<(Option<String>, String)> {
    let properties = schema.as_ref()?.get("properties")?.as_object()?;
    if let Some(field) = first_prompt_field(properties) {
        return Some((None, field));
    }
    properties.iter().find_map(|(key, value)| {
        let nested = value.get("properties")?.as_object()?;
        first_prompt_field(nested).map(|field| (Some(key.clone()), field))
    })
}

/// The single object-shaped wrapper a schema requires when its nested properties
/// are unavailable (`args`, `input_args`, ...), so a prompt can still be placed.
fn single_prompt_wrapper(schema: &Option<serde_json::Value>) -> Option<String> {
    let schema = schema.as_ref()?;
    let properties = schema.get("properties")?.as_object()?;
    if properties.len() != 1 {
        return None;
    }
    let (name, spec) = properties.iter().next()?;
    let is_objectish = spec
        .get("type")
        .and_then(serde_json::Value::as_str)
        .is_none_or(|ty| ty == "object" || ty == "any" || ty == "null");
    if !is_objectish {
        return None;
    }
    let normalized = name.to_ascii_lowercase();
    if matches!(
        normalized.as_str(),
        "args" | "input_args" | "input" | "payload"
    ) {
        Some(name.clone())
    } else {
        None
    }
}

fn first_prompt_field(properties: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    PROMPT_FIELDS.iter().find_map(|candidate| {
        properties
            .keys()
            .find(|key| key.eq_ignore_ascii_case(candidate))
            .cloned()
    })
}

/// One-line rendering of a cord's accepted fields, for error messages.
///
/// Errors carry this inline so a mismatch is fixable on the next call rather
/// than costing a `describe_media_model` round-trip first.
fn describe_schema(schema: &Option<serde_json::Value>) -> String {
    let Some(properties) = schema
        .as_ref()
        .and_then(|schema| schema.get("properties"))
        .and_then(serde_json::Value::as_object)
    else {
        return "This cord publishes no input schema; call describe_media_model for its cords."
            .to_owned();
    };
    let required: Vec<&str> = schema
        .as_ref()
        .and_then(|schema| schema.get("required"))
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    let fields: Vec<String> = properties
        .iter()
        .map(|(name, spec)| {
            let ty = spec
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("any");
            if required.contains(&name.as_str()) {
                format!("{name}: {ty} (required)")
            } else {
                format!("{name}: {ty}")
            }
        })
        .collect();
    format!("Cord accepts: {}.", fields.join(", "))
}

fn select_cord(
    detail: &serde_json::Value,
    kind: MediaKind,
    requested: Option<&str>,
) -> Result<Cord, String> {
    let cords = parse_cords(detail);
    if cords.is_empty() {
        return Err("model exposes no callable cords".to_owned());
    }
    if let Some(requested) = requested {
        let requested = requested.trim_start_matches('/').to_lowercase();
        return cords
            .into_iter()
            .find(|cord| {
                cord.name.to_lowercase() == requested
                    || cord.path.trim_start_matches('/').to_lowercase() == requested
            })
            .ok_or_else(|| format!("cord `{requested}` was not found"));
    }
    let preferences: &[&str] = match kind {
        MediaKind::Image => &["generate", "text-to-image", "text2image", "edit"],
        MediaKind::Video => &["generate", "text-to-video", "image-to-video"],
        MediaKind::Speech => &["generate", "tts", "text-to-speech", "speak"],
    };
    preferences
        .iter()
        .find_map(|preferred| {
            cords
                .iter()
                .find(|cord| cord.name.eq_ignore_ascii_case(preferred))
                .cloned()
        })
        .or_else(|| cords.iter().find(|cord| cord.method == "POST").cloned())
        .or_else(|| cords.first().cloned())
        .ok_or_else(|| "model exposes no callable cords".to_owned())
}

pub(crate) fn invoke_base_url(value: &serde_json::Value) -> Option<String> {
    if let Some(explicit) = first_string(value, &["invocation_url", "invoke_url", "subdomain"]) {
        return Some(explicit.trim_end_matches('/').to_owned());
    }
    let slug = first_string(value, &["slug"])?;
    let username = first_string(value, &["username"]).or_else(|| {
        value
            .pointer("/user/username")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    });
    let label = username
        .filter(|username| !slug.starts_with(&format!("{username}-")))
        .map_or_else(|| slug.clone(), |username| format!("{username}-{slug}"));
    Some(format!("https://{label}.chutes.ai"))
}

/// Validates `params` against the cord's full (possibly nested) JSON Schema
/// -- not just its top-level `required`/`properties` -- so a payload that
/// gets the outer shape right (e.g. the `args` wrapper some cords require)
/// but has the wrong fields *inside* a nested object is rejected locally,
/// with a precise error, instead of round-tripping to Chutes for a generic
/// "Invalid input parameters" 400.
fn validate_schema_fields(
    schema: &Option<serde_json::Value>,
    params: &serde_json::Map<String, serde_json::Value>,
    allow_unknown: bool,
) -> Result<(), String> {
    let Some(published) = schema.as_ref() else {
        return Ok(());
    };
    let mut closed = published.clone();
    close_object_schemas(&mut closed, !allow_unknown);
    let validator = match jsonschema::validator_for(&closed) {
        Ok(validator) => validator,
        Err(error) => {
            // The published schema can reference definitions it does not ship
            // (some v2 chutes omit `/definitions/...`). Local validation is a
            // best-effort pre-check; the server remains the authority, so a
            // malformed schema must not block an otherwise valid call.
            tracing::warn!(%error, "cord input_schema is not a valid JSON Schema; skipping local validation");
            return Ok(());
        }
    };
    let instance = serde_json::Value::Object(params.clone());
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|error| {
            let path = error.instance_path.to_string();
            if path.is_empty() {
                error.to_string()
            } else {
                format!("{path}: {error}")
            }
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "params do not match the cord's input schema: {}. {} Retry with corrected params{}",
            errors.join("; "),
            describe_schema(schema),
            if allow_unknown {
                ""
            } else {
                "; set CHUTES_ALLOW_UNKNOWN_PARAMS=1 to bypass unknown-field checks"
            }
        ))
    }
}

/// Recursively force (`close = true`) `additionalProperties: false` on every
/// object schema segment that declares `properties` and doesn't already
/// restrict it itself. Chutes cord schemas rarely set `additionalProperties`
/// themselves, but this tool treats every declared-`properties` object as
/// closed by default (catches typo'd field names instead of silently
/// dropping/forwarding them) -- `CHUTES_ALLOW_UNKNOWN_PARAMS=1` disables this
/// pass entirely (`close = false`), leaving the schema exactly as Chutes
/// published it, standard JSON Schema's open-by-default semantics included.
///
/// Never overwrites a schema that already has an opinion:
/// `additionalProperties` (boolean *or* schema-valued -- either means the
/// author already restricted or intentionally allowed extra fields) and
/// `unevaluatedProperties` are both left untouched when present, so this
/// tool only ever narrows validation the schema left unspecified, never a
/// restriction (or permission) Chutes explicitly declared.
fn close_object_schemas(schema: &mut serde_json::Value, close: bool) {
    if !close {
        return;
    }
    match schema {
        serde_json::Value::Object(map) => {
            if map.contains_key("properties")
                && !map.contains_key("additionalProperties")
                && !map.contains_key("unevaluatedProperties")
            {
                map.insert("additionalProperties".to_owned(), serde_json::json!(false));
            }
            for (key, value) in map.iter_mut() {
                // `contains`, `if`/`then`/`else`, and `not` are predicate
                // subschemas, not payload object definitions. Closing them
                // would reject valid items that merely fail to mention every
                // constrained property (Wan 3.0's `content.contains` names
                // only `type`, for example).
                if matches!(key.as_str(), "contains" | "if" | "then" | "else" | "not") {
                    continue;
                }
                close_object_schemas(value, close);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                close_object_schemas(item, close);
            }
        }
        _ => {}
    }
}

/// Known free-text field names that must never be treated as a file path,
/// however path-like their value happens to look. Checked at every nesting
/// level (a `caption` inside `args.caption` is excluded exactly like a
/// top-level `caption` would be), not just at the top level.
const TEXT_FIELDS: &[&str] = &[
    "prompt",
    "negative_prompt",
    "text",
    "caption",
    "description",
    "style",
];

/// Recursively walks `params` and base64-encodes any string value that
/// resolves to a real file inside the workspace, so nested wrapper shapes
/// some cords require (e.g. `{"args": {"image": "input.png"}}`) are handled
/// the same as a top-level field. Values under a `url` key become data URIs so
/// structured inputs such as `image_url.url` accept local workspace images.
async fn encode_workspace_assets(
    params: &mut serde_json::Map<String, serde_json::Value>,
    cwd: &Path,
) -> Result<(), String> {
    let canonical_cwd = dunce::canonicalize(cwd).map_err(|error| error.to_string())?;
    for (key, value) in params.iter_mut() {
        encode_workspace_assets_in_value(key, value, &canonical_cwd).await?;
    }
    Ok(())
}

fn encode_workspace_assets_in_value<'a>(
    key: &'a str,
    value: &'a mut serde_json::Value,
    cwd: &'a Path,
) -> futures::future::BoxFuture<'a, Result<(), String>> {
    Box::pin(async move {
        if TEXT_FIELDS.contains(&key.to_lowercase().as_str()) {
            return Ok(());
        }
        match value {
            serde_json::Value::String(candidate) => {
                let data_uri = key.eq_ignore_ascii_case("url");
                if let Some(encoded) = encode_workspace_file(candidate, cwd, data_uri).await? {
                    *candidate = encoded;
                }
            }
            serde_json::Value::Array(items) => {
                // Array items have no field name of their own; the parent
                // key's text-field exclusion still applies to each element
                // (e.g. an `examples` array of caption strings).
                for item in items.iter_mut() {
                    encode_workspace_assets_in_value(key, item, cwd).await?;
                }
            }
            serde_json::Value::Object(map) => {
                for (child_key, child_value) in map.iter_mut() {
                    encode_workspace_assets_in_value(child_key, child_value, cwd).await?;
                }
            }
            _ => {}
        }
        Ok(())
    })
}

async fn encode_workspace_file(
    value: &str,
    cwd: &Path,
    data_uri: bool,
) -> Result<Option<String>, String> {
    if value.len() > 1_024 || value.contains('\n') {
        return Ok(None);
    }
    let candidate = Path::new(value);
    let path = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        cwd.join(candidate)
    };
    if !path.is_file() {
        return Ok(None);
    }
    let canonical = dunce::canonicalize(&path).map_err(|error| error.to_string())?;
    if !canonical.starts_with(cwd) {
        return Err(format!(
            "input asset is outside the workspace: {}",
            path.display()
        ));
    }
    let max_bytes =
        env_usize("CHUTES_MAX_INPUT_ASSET_BYTES", 64 * 1024 * 1024).clamp(1, 512 * 1024 * 1024);
    let metadata = tokio::fs::metadata(&canonical)
        .await
        .map_err(|error| error.to_string())?;
    if metadata.len() > max_bytes as u64 {
        return Err(format!(
            "input asset exceeds the configured {max_bytes}-byte safety limit: {}",
            path.display()
        ));
    }
    let bytes = tokio::fs::read(canonical)
        .await
        .map_err(|error| error.to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    if data_uri {
        let mime = infer::get(&bytes)
            .map(|kind| kind.mime_type())
            .unwrap_or("application/octet-stream");
        return Ok(Some(format!("data:{mime};base64,{encoded}")));
    }
    Ok(Some(encoded))
}

async fn invoke_with_cold_start_retry(
    client: &ChutesMediaClient,
    model: &str,
    url: &str,
    method: &str,
    body: &serde_json::Value,
    max_retries: usize,
) -> Result<MediaResponse, MediaError> {
    let mut attempt = 0usize;
    loop {
        match client.invoke(url, method, body).await {
            Ok(response) => return Ok(response),
            Err(error) if attempt < max_retries && is_cold_start_error(&error) => {
                attempt += 1;
                let _ = client.warmup(model).await;
                tokio::time::sleep(std::time::Duration::from_secs(8 * attempt as u64)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

fn env_flag_default(name: &str, default: bool) -> bool {
    std::env::var(name).ok().map_or(default, |value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn is_cold_start_error(error: &MediaError) -> bool {
    match error {
        MediaError::Http { status: 503, .. } => true,
        MediaError::Http { status, body } if *status >= 500 => {
            let body = body.to_lowercase();
            ["no instances", "instance", "cold", "capacity", "not ready"]
                .iter()
                .any(|needle| body.contains(needle))
        }
        _ => false,
    }
}

async fn resolve_media_response(
    client: &ChutesMediaClient,
    response: MediaResponse,
    kind: MediaKind,
) -> Result<MediaResponse, String> {
    if !response.content_type.to_lowercase().contains("json") {
        return Ok(response);
    }
    let cost = response.cost;
    let response_bytes = response
        .bytes()
        .ok_or_else(|| "JSON media response was not available in memory".to_owned())?;
    let value: serde_json::Value =
        serde_json::from_slice(response_bytes).map_err(|error| error.to_string())?;
    if let Some(candidate) = find_asset_string(&value).map(str::to_owned) {
        return decode_media_candidate(client, &candidate, kind, cost).await;
    }
    if let Some(status_url) = value
        .get("status_url")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
    {
        return poll_operation_until_media(client, &status_url, value, kind, cost).await;
    }
    Err(format!(
        "model returned JSON without a recognizable media asset (response shape: {})",
        json_shape_summary(&value)
    ))
}

/// Some chutes (the Wan 3.0 video models) submit an asynchronous operation and
/// return `{id, status, status_url}` instead of media bytes. Poll that status
/// endpoint until it carries an asset, a terminal error, or the timeout fires.
async fn poll_operation_until_media(
    client: &ChutesMediaClient,
    status_url: &str,
    initial: serde_json::Value,
    kind: MediaKind,
    cost: Option<f64>,
) -> Result<MediaResponse, String> {
    let timeout_secs =
        env_usize("CHUTES_VIDEO_POLL_TIMEOUT_SECS", 900).clamp(1, 24 * 60 * 60) as u64;
    let interval_ms = env_usize("CHUTES_VIDEO_POLL_INTERVAL_MS", 3_000).clamp(250, 60_000) as u64;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let mut current = initial;
    loop {
        if let Some(candidate) = find_asset_string(&current).map(str::to_owned) {
            let cost = cost.or_else(|| operation_cost(&current));
            return decode_media_candidate(client, &candidate, kind, cost).await;
        }
        if let Some(error) = operation_error(&current) {
            return Err(error);
        }
        let status = current
            .get("status")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown");
        if is_terminal_operation_status(status) {
            return Err(format!(
                "video operation ended with status `{status}` without a media asset (response shape: {})",
                json_shape_summary(&current)
            ));
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out after {timeout_secs}s waiting for video operation {status_url} (last status: {status})"
            ));
        }
        tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;
        current = client
            .poll_operation(status_url)
            .await
            .map_err(|error| format!("failed to poll video operation {status_url}: {error}"))?;
    }
}

fn operation_cost(value: &serde_json::Value) -> Option<f64> {
    let charge = value.get("charge")?;
    charge
        .get("amount")
        .unwrap_or(charge)
        .as_str()
        .and_then(|amount| amount.parse().ok())
        .or_else(|| charge.get("amount").unwrap_or(charge).as_f64())
}

fn operation_error(value: &serde_json::Value) -> Option<String> {
    if let Some(error) = value.get("error").filter(|value| !value.is_null()) {
        let message = error
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| error.to_string());
        return Some(format!(
            "video operation failed: {}",
            message.chars().take(500).collect::<String>()
        ));
    }
    let status = value
        .get("status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if matches!(
        status.to_ascii_lowercase().as_str(),
        "failed" | "error" | "errored" | "cancelled" | "canceled" | "expired" | "rejected"
    ) {
        let detail = value
            .get("detail")
            .or_else(|| value.get("message"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("no error detail");
        return Some(format!(
            "video operation ended with status `{status}`: {detail}"
        ));
    }
    if let Some(result) = value.get("result") {
        if let Some(error) = result.get("error").filter(|error| !error.is_null()) {
            return Some(format!("video operation failed: {error}"));
        }
        let result_status = result
            .get("status")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if is_terminal_operation_status(result_status)
            && !matches!(
                result_status.to_ascii_lowercase().as_str(),
                "completed" | "complete" | "succeeded" | "success" | "done"
            )
        {
            let detail = result
                .get("detail")
                .or_else(|| result.get("message"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("no error detail");
            return Some(format!(
                "video operation ended with status `{result_status}`: {detail}"
            ));
        }
    }
    None
}

fn is_terminal_operation_status(status: &str) -> bool {
    matches!(
        status.to_ascii_lowercase().as_str(),
        "failed"
            | "error"
            | "errored"
            | "cancelled"
            | "canceled"
            | "expired"
            | "rejected"
            | "complete"
            | "completed"
            | "succeeded"
            | "success"
            | "done"
    )
}

async fn decode_media_candidate(
    client: &ChutesMediaClient,
    candidate: &str,
    kind: MediaKind,
    cost: Option<f64>,
) -> Result<MediaResponse, String> {
    if let Some((metadata, encoded)) = candidate
        .strip_prefix("data:")
        .and_then(|value| value.split_once(','))
    {
        let content_type = metadata
            .split(';')
            .next()
            .unwrap_or(default_content_type(kind));
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded.trim())
            .map_err(|error| error.to_string())?;
        return Ok(MediaResponse::from_bytes(
            bytes,
            content_type.to_owned(),
            cost,
        ));
    }
    if candidate.starts_with("https://") || candidate.starts_with("http://") {
        let mut downloaded = client
            .download(candidate)
            .await
            .map_err(|error| error.to_string())?;
        downloaded.cost = cost.or(downloaded.cost);
        return Ok(downloaded);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(candidate.trim())
        .map_err(|error| error.to_string())?;
    Ok(MediaResponse::from_bytes(
        bytes,
        default_content_type(kind).to_owned(),
        cost,
    ))
}

/// Compact schema-like summary of a JSON response for error messages: keys and
/// short scalar values only, never long base64 payloads.
fn json_shape_summary(value: &serde_json::Value) -> String {
    fn walk(value: &serde_json::Value, depth: usize, out: &mut String) {
        if depth > 3 {
            out.push_str("...");
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                out.push('{');
                for (index, (key, child)) in map.iter().take(20).enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(key);
                    out.push(':');
                    walk(child, depth + 1, out);
                }
                if map.len() > 20 {
                    out.push_str(", ...");
                }
                out.push('}');
            }
            serde_json::Value::Array(items) => {
                out.push('[');
                for (index, child) in items.iter().take(3).enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    walk(child, depth + 1, out);
                }
                if items.len() > 3 {
                    out.push_str(", ...");
                }
                out.push(']');
            }
            serde_json::Value::String(text) if text.chars().count() <= 160 => {
                out.push_str(&format!("{text:?}"));
            }
            serde_json::Value::String(text) => {
                out.push_str(&format!("<string len={}>", text.len()));
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    walk(value, 0, &mut out);
    out
}

fn find_asset_string(value: &serde_json::Value) -> Option<&str> {
    const KEYS: &[&str] = &[
        "url",
        "image_url",
        "video_url",
        "video_b64",
        "video_base64",
        "videos",
        "artifacts",
        "audio_url",
        "result_url",
        "output_url",
        "b64_json",
        "base64",
        "image",
        "video",
        "audio",
        "output",
        "result",
        "data",
    ];
    match value {
        serde_json::Value::String(value) if !value.is_empty() => Some(value),
        serde_json::Value::Array(values) => values.iter().find_map(find_asset_string),
        serde_json::Value::Object(values) => KEYS.iter().find_map(|key| {
            values.get(*key).and_then(|value| match value {
                serde_json::Value::String(value) if !value.is_empty() => Some(value.as_str()),
                value => find_asset_string(value),
            })
        }),
        _ => None,
    }
}

async fn secure_output_dir(
    cwd: &Path,
    requested: Option<&str>,
    kind: MediaKind,
) -> Result<PathBuf, String> {
    let canonical_cwd = dunce::canonicalize(cwd).map_err(|error| error.to_string())?;
    let requested = requested
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets").join("chutes").join(kind.as_str()));
    if requested.is_absolute()
        || requested.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("output_dir must be a relative path inside the workspace".to_owned());
    }
    let target = canonical_cwd.join(requested);
    let mut existing_ancestor = target.as_path();
    while !existing_ancestor.exists() {
        existing_ancestor = existing_ancestor
            .parent()
            .ok_or_else(|| "output_dir has no existing workspace ancestor".to_owned())?;
    }
    let canonical_ancestor =
        dunce::canonicalize(existing_ancestor).map_err(|error| error.to_string())?;
    if !canonical_ancestor.starts_with(&canonical_cwd) {
        return Err("output_dir must stay inside the current workspace".to_owned());
    }
    tokio::fs::create_dir_all(&target)
        .await
        .map_err(|error| error.to_string())?;
    let canonical_target = dunce::canonicalize(&target).map_err(|error| error.to_string())?;
    if !canonical_target.starts_with(&canonical_cwd) {
        return Err("output_dir must stay inside the current workspace".to_owned());
    }
    Ok(canonical_target)
}

async fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    let write_result = match file.write_all(bytes).await {
        Ok(()) => file.flush().await,
        Err(error) => Err(error),
    };
    if let Err(error) = write_result {
        drop(file);
        let _ = tokio::fs::remove_file(path).await;
        return Err(error);
    }
    Ok(())
}

async fn write_artifact_bundle(
    media_path: &Path,
    media: &MediaResponse,
    provenance: Option<&[u8]>,
    provenance_extension: &str,
) -> Result<Option<PathBuf>, std::io::Error> {
    media.write_new(media_path).await?;
    let Some(provenance) = provenance else {
        return Ok(None);
    };
    let sidecar = media_path.with_extension(provenance_extension);
    if let Err(error) = write_new_file(&sidecar, provenance).await {
        if let Err(cleanup_error) = tokio::fs::remove_file(media_path).await {
            return Err(std::io::Error::new(
                error.kind(),
                format!(
                    "{error}; additionally failed to roll back {}: {cleanup_error}",
                    media_path.display()
                ),
            ));
        }
        return Err(error);
    }
    Ok(Some(sidecar))
}

fn assert_content_type(kind: MediaKind, content_type: &str) -> Result<(), String> {
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if content_type.is_empty() || content_type.ends_with("/octet-stream") {
        return Ok(());
    }
    let expected = match kind {
        MediaKind::Image => "image/",
        MediaKind::Video => "video/",
        MediaKind::Speech => "audio/",
    };
    if ["image/", "video/", "audio/"]
        .iter()
        .any(|family| content_type.starts_with(family))
        && !content_type.starts_with(expected)
    {
        return Err(format!(
            "model returned `{content_type}`, expected `{expected}*`"
        ));
    }
    Ok(())
}

/// Confirms `bytes` actually look like the requested media family before
/// they're saved to disk, using magic-byte detection rather than trusting
/// only the (server- or proxy-controlled) declared `Content-Type` header.
/// Chutes error responses are typically HTML or JSON; neither has a
/// reliable magic-byte signature (`infer` can't identify them), so those are
/// caught separately by a lightweight textual sniff.
///
/// Returns the sniffed type on success (`None` when the bytes are a
/// recognized family member but not one `infer` has a matcher for, or when
/// they're inconclusive but pass through anyway -- e.g. a real WAV/FLAC
/// variant `infer` doesn't cover) so the caller can prefer it over the
/// declared header when choosing a filename extension.
fn verify_media_content(kind: MediaKind, bytes: &[u8]) -> Result<Option<infer::Type>, String> {
    if bytes.is_empty() {
        return Err("model returned an empty response body".to_owned());
    }
    if looks_like_text_error_document(bytes) {
        return Err(format!(
            "model returned what looks like an HTML/JSON/text document instead of {} data",
            kind.as_str()
        ));
    }
    let Some(detected) = infer::get(bytes) else {
        // No magic-byte match at all (e.g. some raw PCM/less-common audio
        // containers): not proof of anything either way, fall through to
        // the header-based check already run by the caller.
        return Ok(None);
    };
    let expected_family = match kind {
        MediaKind::Image => "image/",
        MediaKind::Video => "video/",
        MediaKind::Speech => "audio/",
    };
    if !detected.mime_type().starts_with(expected_family) {
        return Err(format!(
            "response bytes are `{}` (detected from content), expected `{expected_family}*`",
            detected.mime_type()
        ));
    }
    Ok(Some(detected))
}

/// Cheap prefix sniff for HTML/JSON error bodies, which `infer`'s
/// magic-byte matchers can't catch (plain text has no binary signature).
/// Only a short prefix is UTF-8-decoded; real binary media essentially
/// never happens to be valid UTF-8 there, so this is a fast, low-risk check
/// that doesn't require decoding the whole (possibly huge) response.
fn looks_like_text_error_document(bytes: &[u8]) -> bool {
    let prefix_len = bytes.len().min(512);
    let Some(prefix) = bytes.get(..prefix_len) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(prefix) else {
        return false;
    };
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        return true;
    }
    (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
}

fn extension_for(content_type: &str, kind: MediaKind) -> &'static str {
    match content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/ogg" => "ogg",
        "audio/flac" => "flac",
        _ => match kind {
            MediaKind::Image => "png",
            MediaKind::Video => "mp4",
            MediaKind::Speech => "wav",
        },
    }
}

fn default_content_type(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "image/png",
        MediaKind::Video => "video/mp4",
        MediaKind::Speech => "audio/wav",
    }
}

fn infer_kind(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase();
    // Video first: video chutes describe themselves as "diffusion" and say
    // "image" (image-to-video), so the image branch must not see them first.
    [
        "video",
        "text2video",
        "text-to-video",
        "image2video",
        "image-to-video",
        "i2v",
        "t2v",
        "animate",
        "wan2",
        "wan3",
        "wan-3",
        "wan 3",
        "ltx",
        "cogvideo",
        "hunyuanvideo",
        "mp4",
    ]
    .iter()
    .any(|term| text.contains(term))
    .then_some("video")
    .or_else(|| {
        [
            "tts",
            "text-to-speech",
            "text to speech",
            "speech synthesis",
            "speech generation",
            "voice cloning",
            "voice design",
            "speak",
        ]
        .iter()
        .any(|term| text.contains(term))
        .then_some("speech")
    })
    .or_else(|| {
        [
            "image",
            "diffusion",
            "flux",
            "text2image",
            "text-to-image",
            "t2i",
            "sdxl",
        ]
        .iter()
        .any(|term| text.contains(term))
        .then_some("image")
    })
}

fn first_string(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
}

fn first_value(value: &serde_json::Value, keys: &[&str]) -> Option<serde_json::Value> {
    keys.iter().find_map(|key| value.get(*key).cloned())
}

fn sanitize_filename(value: &str) -> String {
    let stem = Path::new(value)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("asset");
    stem.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches(['.', '-'])
        .to_owned()
}

fn default_filename_stem() -> String {
    format!(
        "asset-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f"),
        uuid::Uuid::new_v4().simple()
    )
}

fn pretty_text(
    value: serde_json::Value,
    tool: &str,
) -> Result<ToolOutput, chutes_tool_runtime::ToolError> {
    serde_json::to_string_pretty(&value)
        .map(|text| ToolOutput::Text(text.into()))
        .map_err(|error| execution_error(tool, error))
}

fn tool_id(name: &str) -> chutes_tool_protocol::ToolId {
    chutes_tool_protocol::ToolId::new(name).expect("valid tool id")
}

fn execution_error(tool: &str, error: impl std::fmt::Display) -> chutes_tool_runtime::ToolError {
    chutes_tool_runtime::ToolError::execution(tool_id(tool), error.to_string())
}

fn read_only_capabilities() -> chutes_tool_protocol::ToolCapabilities {
    chutes_tool_protocol::ToolCapabilities {
        is_read_only: true,
        tool_scope: Some(chutes_tool_protocol::ToolScope::Read),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        value.as_object().cloned().expect("object")
    }

    fn wan_video_schema() -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "required": ["content", "duration"],
            "additionalProperties": false,
            "properties": {
                "content": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 11,
                    "allOf": [
                        {
                            "contains": {
                                "type": "object",
                                "required": ["role"],
                                "properties": { "role": { "enum": ["first_frame"] } }
                            },
                            "maxContains": 1,
                            "minContains": 0
                        },
                        {
                            "contains": {
                                "type": "object",
                                "required": ["role"],
                                "properties": { "role": { "enum": ["last_frame"] } }
                            },
                            "maxContains": 1,
                            "minContains": 0
                        },
                        {
                            "not": {
                                "allOf": [
                                    {
                                        "contains": {
                                            "type": "object",
                                            "required": ["role"],
                                            "properties": {
                                                "role": { "enum": ["first_frame", "last_frame"] }
                                            }
                                        },
                                        "minContains": 1
                                    },
                                    {
                                        "contains": {
                                            "type": "object",
                                            "required": ["role"],
                                            "properties": { "role": { "enum": ["reference_image"] } }
                                        },
                                        "minContains": 1
                                    }
                                ]
                            }
                        },
                        {
                            "if": {
                                "contains": {
                                    "type": "object",
                                    "required": ["role"],
                                    "properties": { "role": { "enum": ["last_frame"] } }
                                },
                                "minContains": 1
                            },
                            "then": {
                                "contains": {
                                    "type": "object",
                                    "required": ["role"],
                                    "properties": { "role": { "enum": ["first_frame"] } }
                                },
                                "minContains": 1
                            }
                        }
                    ],
                    "items": {
                        "oneOf": [
                            {
                                "type": "object",
                                "required": ["type", "text"],
                                "additionalProperties": false,
                                "properties": {
                                    "type": { "const": "text" },
                                    "text": { "type": "string" }
                                }
                            },
                            {
                                "type": "object",
                                "required": ["type", "image_url", "role"],
                                "additionalProperties": false,
                                "properties": {
                                    "type": { "const": "image_url" },
                                    "role": { "enum": ["first_frame", "last_frame", "reference_image"] },
                                    "image_url": {
                                        "type": "object",
                                        "required": ["url"],
                                        "additionalProperties": false,
                                        "properties": { "url": { "type": "string" } }
                                    }
                                }
                            }
                        ]
                    },
                    "contains": {
                        "type": "object",
                        "properties": { "type": { "const": "text" } }
                    },
                    "minContains": 1,
                    "maxContains": 1,
                    "prefixItems": [
                        {
                            "type": "object",
                            "required": ["type", "text"],
                            "additionalProperties": false,
                            "properties": {
                                "type": { "const": "text" },
                                "text": { "type": "string" }
                            }
                        }
                    ]
                },
                "duration": { "type": "integer", "default": 5, "minimum": 2, "maximum": 30 },
                "resolution": { "enum": ["480p", "720p", "1080p"], "default": "720p" },
                "ratio": { "enum": ["16:9", "9:16", "adaptive"] }
            }
        })
    }

    #[test]
    fn top_level_params_move_into_a_single_args_wrapper() {
        let schema = Some(serde_json::json!({
            "type": "object",
            "required": ["args"],
            "properties": {
                "args": {
                    "type": "object",
                    "properties": {
                        "prompt": {"type": "string"},
                        "width": {"type": "integer"},
                        "height": {"type": "integer"}
                    }
                }
            }
        }));
        let mut params = object(serde_json::json!({"width": 1280, "height": 720}));
        normalize_params_for_cord(&schema, &mut params);
        assert_eq!(
            serde_json::Value::Object(params),
            serde_json::json!({"args": {"width": 1280, "height": 720}})
        );
    }

    #[test]
    fn a_required_model_is_filled_inside_the_args_wrapper() {
        let schema = Some(serde_json::json!({
            "type": "object",
            "required": ["args"],
            "properties": {
                "args": {
                    "type": "object",
                    "required": ["model", "prompt"],
                    "properties": {
                        "model": {"type": "string"},
                        "prompt": {"type": "string"}
                    }
                }
            }
        }));
        let mut params = object(serde_json::json!({}));
        apply_prompt(&schema, &mut params, "a red apple");
        assert!(validate_schema_fields(&schema, &params, false).is_err());
        assert!(inject_required_model(&schema, &mut params, "imageclassic"));
        assert!(validate_schema_fields(&schema, &params, false).is_ok());
        assert_eq!(params["args"]["model"], "imageclassic");
        assert_eq!(params["args"]["prompt"], "a red apple");
    }

    /// Serializes tests that call `encode_workspace_assets`/
    /// `encode_workspace_file` against the process-global
    /// `CHUTES_MAX_INPUT_ASSET_BYTES` env var, so the one test that mutates
    /// it can't make an unrelated concurrently-running test see a bogus
    /// byte limit.
    async fn with_asset_encoding_lock<F, Fut, R>(f: F) -> R
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = R>,
    {
        static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = LOCK.lock().await;
        f().await
    }

    /// A caller that passes only `prompt` must produce a payload the cord
    /// accepts, whatever that cord calls its text field — that is what lets
    /// `{model, kind, prompt}` work without a describe round-trip first.
    #[test]
    fn prompt_lands_in_the_field_the_cord_declares() {
        let cases = [
            (
                serde_json::json!({"properties": {"prompt": {"type": "string"}}}),
                "prompt",
            ),
            (
                serde_json::json!({"properties": {"text": {"type": "string"}}}),
                "text",
            ),
        ];
        for (schema, expected) in cases {
            let mut params = serde_json::Map::new();
            apply_prompt(&Some(schema), &mut params, "a red bicycle");
            assert_eq!(
                params.get(expected).and_then(serde_json::Value::as_str),
                Some("a red bicycle"),
                "prompt should land in `{expected}`: {params:?}"
            );
            assert_eq!(params.len(), 1, "no other field should be invented");
        }
    }

    /// Some cords nest their inputs under a wrapper object; the prompt has to
    /// follow it there instead of landing at the top level and failing
    /// validation.
    #[test]
    fn prompt_descends_into_a_wrapper_object() {
        let schema = serde_json::json!({
            "properties": {"args": {"type": "object", "properties": {"prompt": {"type": "string"}}}}
        });
        let mut params = serde_json::Map::new();
        apply_prompt(&Some(schema), &mut params, "a blue door");
        assert_eq!(
            serde_json::Value::Object(params)
                .pointer("/args/prompt")
                .and_then(serde_json::Value::as_str),
            Some("a blue door")
        );
    }

    #[test]
    fn explicit_params_win_over_the_prompt_shorthand() {
        let schema = serde_json::json!({"properties": {"prompt": {"type": "string"}}});
        let mut params = serde_json::Map::new();
        params.insert("prompt".to_owned(), serde_json::json!("explicit"));
        apply_prompt(&Some(schema), &mut params, "shorthand");
        assert_eq!(
            params.get("prompt").and_then(serde_json::Value::as_str),
            Some("explicit")
        );
    }

    /// Guessing `prompt` against a schema that has no text field would trip
    /// unknown-field validation; staying out of the way lets the caller get an
    /// error that names the real fields instead.
    #[test]
    fn video_prompt_fills_structured_content_and_required_defaults() {
        let schema = Some(wan_video_schema());
        let mut params = serde_json::Map::new();
        apply_prompt(&schema, &mut params, "a cat playing piano");
        inject_required_defaults(&schema, &mut params);
        assert_eq!(
            params.get("content"),
            Some(&serde_json::json!([
                { "type": "text", "text": "a cat playing piano" }
            ]))
        );
        assert_eq!(params.get("duration"), Some(&serde_json::json!(5)));
        assert!(validate_schema_fields(&schema, &params, false).is_ok());
    }

    #[test]
    fn explicit_video_content_and_duration_survive_prompt_and_defaults() {
        let schema = Some(wan_video_schema());
        let mut params = object(serde_json::json!({
            "content": [{ "type": "text", "text": "explicit prompt" }],
            "duration": 10
        }));
        apply_prompt(&schema, &mut params, "shorthand prompt");
        inject_required_defaults(&schema, &mut params);
        assert_eq!(
            params.get("content"),
            Some(&serde_json::json!([
                { "type": "text", "text": "explicit prompt" }
            ]))
        );
        assert_eq!(params.get("duration"), Some(&serde_json::json!(10)));
        assert!(validate_schema_fields(&schema, &params, false).is_ok());
    }

    #[test]
    fn prompt_goes_inside_an_unresolvable_args_wrapper() {
        // v2 chutes publish `{"properties":{"args":{"$ref":...}}}`; the prompt
        // belongs inside the wrapper even when its nested properties are missing.
        let schema = Some(serde_json::json!({
            "type": "object",
            "required": ["args"],
            "properties": { "args": { "$ref": "#/definitions/GenerateInput" } },
            "definitions": {}
        }));
        let mut params = serde_json::Map::new();
        apply_prompt(&schema, &mut params, "a red apple");
        assert_eq!(
            serde_json::Value::Object(params),
            serde_json::json!({"args": {"prompt": "a red apple"}})
        );
    }

    #[test]
    fn invalid_published_schema_does_not_block_dispatch() {
        // Some chutes reference definitions they do not ship. Local validation is
        // best-effort; the server remains the authority.
        let schema = Some(serde_json::json!({
            "type": "object",
            "required": ["args"],
            "properties": { "args": { "$ref": "#/definitions/Missing" } }
        }));
        let params = serde_json::json!({"args": {"prompt": "x"}});
        let params = params.as_object().expect("object").clone();
        assert!(validate_schema_fields(&schema, &params, false).is_ok());
    }

    #[test]
    fn no_prompt_field_means_no_guess() {
        let schema = serde_json::json!({"properties": {"image_b64": {"type": "string"}}});
        let mut params = serde_json::Map::new();
        apply_prompt(&Some(schema), &mut params, "ignored");
        assert!(params.is_empty(), "should not invent a field: {params:?}");

        let mut params = serde_json::Map::new();
        apply_prompt(&None, &mut params, "kept");
        assert_eq!(
            params.get("prompt").and_then(serde_json::Value::as_str),
            Some("kept"),
            "with no schema, `prompt` is the safe default"
        );
    }

    /// The schema-mismatch error is the model's only feedback channel; if it
    /// does not carry the accepted fields, the fix costs another
    /// `describe_media_model` call.
    #[test]
    fn schema_mismatch_error_names_the_accepted_fields() {
        let schema = Some(serde_json::json!({
            "type": "object",
            "properties": {"prompt": {"type": "string"}, "steps": {"type": "integer"}},
            "required": ["prompt"],
        }));
        let mut params = serde_json::Map::new();
        params.insert("promt".to_owned(), serde_json::json!("typo"));
        let error = validate_schema_fields(&schema, &params, false)
            .expect_err("a typo'd field must be rejected");
        assert!(error.contains("prompt: string (required)"), "{error}");
        assert!(error.contains("steps: integer"), "{error}");
        assert!(
            !error.contains("Call describe_media_model again"),
            "the error should be self-sufficient: {error}"
        );
    }

    #[test]
    fn model_keys_compare_across_punctuation_and_case() {
        assert_eq!(normalize_model_key("FLUX.1-schnell"), "flux1schnell");
        assert_eq!(normalize_model_key("FLUX.1 schnell"), "flux1schnell");
        assert_ne!(
            normalize_model_key("flux-dev"),
            normalize_model_key("flux-pro")
        );
    }

    #[test]
    fn model_keys_include_the_vendor_stripped_name() {
        let record = serde_json::json!({
            "chute_id": "f45fe8f0-7325-5da0-b0a4-a88d914d0405",
            "slug": "chutes-alibaba-wan-3-0",
            "name": "alibaba/wan-3.0"
        });
        let keys = model_keys(&record);
        assert!(keys.contains(&normalize_model_key("wan3.0")));
        assert!(keys.contains(&normalize_model_key("alibaba/wan-3.0")));
        assert!(keys.contains(&normalize_model_key("chutes-alibaba-wan-3-0")));
    }

    #[test]
    fn invoke_url_does_not_duplicate_owner() {
        let detail = serde_json::json!({ "username": "mike", "slug": "mike-flux" });
        assert_eq!(
            invoke_base_url(&detail).as_deref(),
            Some("https://mike-flux.chutes.ai")
        );
    }

    #[test]
    fn output_filename_is_sanitized() {
        assert_eq!(sanitize_filename("../my unsafe/image.png"), "image");
    }

    #[test]
    fn accepts_real_media_bytes_for_each_family() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
        let jpeg = b"\xff\xd8\xff\xe0\x00\x10JFIF";
        let webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ";
        let gif = b"GIF89a\x01\x00\x01\x00";
        let mp4 = b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00isomiso2avc1mp41";
        let webm = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01";
        let wav = b"RIFF\x00\x00\x00\x00WAVEfmt ";
        let mp3 = b"ID3\x03\x00\x00\x00\x00\x00\x00";
        let ogg = b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00";
        let flac = b"fLaC\x00\x00\x00\x22";

        for (bytes, kind, label) in [
            (&png[..], MediaKind::Image, "png"),
            (&jpeg[..], MediaKind::Image, "jpeg"),
            (&webp[..], MediaKind::Image, "webp"),
            (&gif[..], MediaKind::Image, "gif"),
            (&mp4[..], MediaKind::Video, "mp4"),
            (&webm[..], MediaKind::Video, "webm"),
            (&wav[..], MediaKind::Speech, "wav"),
            (&mp3[..], MediaKind::Speech, "mp3"),
            (&ogg[..], MediaKind::Speech, "ogg"),
            (&flac[..], MediaKind::Speech, "flac"),
        ] {
            let result = verify_media_content(kind, bytes);
            assert!(result.is_ok(), "{label} should be accepted: {result:?}");
        }
    }

    #[test]
    fn rejects_html_error_page() {
        let body = b"<!DOCTYPE html><html><body>502 Bad Gateway</body></html>";
        assert!(verify_media_content(MediaKind::Image, body).is_err());
    }

    #[test]
    fn rejects_json_error_payload() {
        let body = br#"{"error": "no instances available"}"#;
        assert!(verify_media_content(MediaKind::Image, body).is_err());
    }

    #[test]
    fn rejects_empty_response() {
        assert!(verify_media_content(MediaKind::Image, b"").is_err());
    }

    #[test]
    fn rejects_wrong_media_family_by_content() {
        let wav = b"RIFF\x00\x00\x00\x00WAVEfmt ";
        // Real audio bytes returned when an image was requested must still
        // be rejected -- the declared header isn't the only thing checked.
        assert!(verify_media_content(MediaKind::Image, wav).is_err());
    }

    #[test]
    fn octet_stream_with_real_media_bytes_is_identified_and_accepted() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
        let detected = verify_media_content(MediaKind::Image, png).unwrap();
        assert_eq!(detected.unwrap().mime_type(), "image/png");
    }

    #[test]
    fn video_content_type_extensions_and_defaults() {
        assert!(assert_content_type(MediaKind::Video, "video/mp4").is_ok());
        assert!(assert_content_type(MediaKind::Video, "video/webm; codecs=vp9").is_ok());
        assert!(assert_content_type(MediaKind::Video, "image/png").is_err());
        assert_eq!(
            extension_for("application/octet-stream", MediaKind::Video),
            "mp4"
        );
        assert_eq!(extension_for("video/mp4", MediaKind::Video), "mp4");
        assert_eq!(extension_for("video/webm", MediaKind::Video), "webm");
        assert_eq!(default_content_type(MediaKind::Video), "video/mp4");
    }

    #[test]
    fn find_asset_string_recognizes_video_fields() {
        assert_eq!(
            find_asset_string(&serde_json::json!({
                "video_url": "https://cdn.example/video.mp4"
            })),
            Some("https://cdn.example/video.mp4")
        );
        assert_eq!(
            find_asset_string(&serde_json::json!({ "video_b64": "QUJD" })),
            Some("QUJD")
        );
        assert_eq!(
            find_asset_string(&serde_json::json!({ "video_base64": "REVG" })),
            Some("REVG")
        );
    }

    #[test]
    fn async_video_operation_status_is_classified() {
        let submitted = serde_json::json!({
            "id": "op-1",
            "status": "submitted",
            "status_url": "https://api.chutes.ai/external/operations/op-1",
            "result": null,
            "error": null
        });
        assert_eq!(find_asset_string(&submitted), None);
        assert_eq!(operation_error(&submitted), None);
        assert!(!is_terminal_operation_status("submitted"));
        assert!(!is_terminal_operation_status("running"));

        let completed = serde_json::json!({
            "status": "completed",
            "result": { "video_url": "https://cdn.example/video.mp4" }
        });
        assert_eq!(
            find_asset_string(&completed),
            Some("https://cdn.example/video.mp4")
        );
        assert!(is_terminal_operation_status("completed"));

        let actual = serde_json::json!({
            "id": "op-1",
            "status": "succeeded",
            "status_url": "https://api.chutes.ai/external/operations/op-1",
            "charge": { "amount": "0.08" },
            "result": {
                "status": "complete",
                "artifact_count": 1,
                "artifacts": [{
                    "index": 0,
                    "kind": "video",
                    "content_type": "video/mp4",
                    "available": true,
                    "url": "https://api.chutes.ai/external/operations/op-1/artifacts/0"
                }]
            }
        });
        assert_eq!(
            find_asset_string(&actual),
            Some("https://api.chutes.ai/external/operations/op-1/artifacts/0")
        );
        assert_eq!(operation_cost(&actual), Some(0.08));
        assert_eq!(operation_error(&actual), None);
        assert!(is_terminal_operation_status("complete"));

        let failed = serde_json::json!({
            "status": "failed",
            "error": "content policy rejection"
        });
        assert_eq!(
            operation_error(&failed).as_deref(),
            Some("video operation failed: content policy rejection")
        );
    }

    #[test]
    fn schema_guard_catches_wrong_fields_nested_inside_a_required_wrapper() {
        // Mirrors a real cord shape: the top-level payload must wrap the
        // actual arguments in `args`, and `args` itself has its own
        // required/known fields. The old top-level-only checker accepted
        // any payload with an `args` key, regardless of what was inside it.
        let schema = Some(serde_json::json!({
            "type": "object",
            "required": ["args"],
            "properties": {
                "args": {
                    "type": "object",
                    "required": ["prompt"],
                    "properties": {
                        "prompt": { "type": "string" },
                        "size": { "type": "string" }
                    }
                }
            }
        }));
        let correct = serde_json::json!({"args": {"prompt": "a cat"}})
            .as_object()
            .cloned()
            .unwrap();
        assert!(validate_schema_fields(&schema, &correct, false).is_ok());

        let missing_nested = serde_json::json!({"args": {"size": "1024x1024"}})
            .as_object()
            .cloned()
            .unwrap();
        assert!(validate_schema_fields(&schema, &missing_nested, false).is_err());

        let unknown_nested = serde_json::json!({"args": {"prompt": "a cat", "typo": true}})
            .as_object()
            .cloned()
            .unwrap();
        assert!(validate_schema_fields(&schema, &unknown_nested, false).is_err());
        assert!(validate_schema_fields(&schema, &unknown_nested, true).is_ok());
    }

    #[test]
    fn schema_guard_rejects_missing_and_unknown_fields() {
        let schema = Some(serde_json::json!({
            "required": ["prompt"],
            "properties": { "prompt": { "type": "string" } }
        }));
        let missing = serde_json::Map::new();
        assert!(validate_schema_fields(&schema, &missing, false).is_err());

        let mut unknown = serde_json::Map::new();
        unknown.insert("prompt".to_owned(), serde_json::json!("hello"));
        unknown.insert("typo".to_owned(), serde_json::json!(true));
        assert!(validate_schema_fields(&schema, &unknown, false).is_err());
        assert!(validate_schema_fields(&schema, &unknown, true).is_ok());
    }

    #[tokio::test]
    async fn output_directory_cannot_escape_workspace() {
        let root = tempfile::tempdir().unwrap();
        assert!(
            secure_output_dir(root.path(), Some("../outside"), MediaKind::Image)
                .await
                .is_err()
        );
        let outside = tempfile::tempdir().unwrap();
        assert!(
            secure_output_dir(root.path(), outside.path().to_str(), MediaKind::Image)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn generated_media_does_not_overwrite_existing_files() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("asset.png");
        write_new_file(&path, b"first").await.unwrap();
        assert!(write_new_file(&path, b"second").await.is_err());
        assert_eq!(tokio::fs::read(path).await.unwrap(), b"first");
    }

    #[tokio::test]
    async fn provenance_failure_rolls_back_new_media_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("asset.png");
        let sidecar = root.path().join("asset.png.provenance.json");
        tokio::fs::write(&sidecar, b"existing").await.unwrap();

        let result = write_artifact_bundle(
            &path,
            &MediaResponse::from_bytes(b"new media".to_vec(), "image/png".to_owned(), None),
            Some(b"new provenance"),
            "png.provenance.json",
        )
        .await;

        assert!(result.is_err());
        assert!(!path.exists(), "media must be rolled back");
        assert_eq!(tokio::fs::read(sidecar).await.unwrap(), b"existing");
    }

    #[test]
    fn schema_close_preserves_explicit_additional_properties_true() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } },
            "additionalProperties": true
        });
        close_object_schemas(&mut schema, true);
        assert_eq!(schema["additionalProperties"], serde_json::json!(true));
    }

    #[test]
    fn schema_close_preserves_schema_valued_additional_properties() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } },
            "additionalProperties": { "type": "string" }
        });
        close_object_schemas(&mut schema, true);
        assert_eq!(
            schema["additionalProperties"],
            serde_json::json!({ "type": "string" })
        );
    }

    #[test]
    fn schema_close_preserves_unevaluated_properties() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } },
            "unevaluatedProperties": false
        });
        close_object_schemas(&mut schema, true);
        assert!(
            !schema
                .as_object()
                .unwrap()
                .contains_key("additionalProperties"),
            "must not add additionalProperties alongside an explicit unevaluatedProperties: {schema}"
        );
    }

    #[test]
    fn schema_close_still_closes_schemas_with_no_explicit_opinion() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } }
        });
        close_object_schemas(&mut schema, true);
        assert_eq!(schema["additionalProperties"], serde_json::json!(false));
    }

    #[test]
    fn allow_unknown_leaves_the_schema_completely_untouched() {
        // CHUTES_ALLOW_UNKNOWN_PARAMS must never *remove* a restriction the
        // provider declared -- it only disables this tool's own default.
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } },
            "additionalProperties": false
        });
        let original = schema.clone();
        close_object_schemas(&mut schema, false);
        assert_eq!(
            schema, original,
            "allow_unknown must not alter provider schema"
        );
    }

    #[tokio::test]
    async fn url_fields_encode_workspace_files_as_data_uris() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
            std::fs::write(root.path().join("first.png"), png).unwrap();
            let mut params = serde_json::json!({
                "content": [{
                    "type": "image_url",
                    "role": "first_frame",
                    "image_url": { "url": "first.png" }
                }]
            })
            .as_object()
            .cloned()
            .unwrap();
            encode_workspace_assets(&mut params, root.path())
                .await
                .unwrap();
            let url = params["content"][0]["image_url"]["url"].as_str().unwrap();
            let prefix = "data:image/png;base64,";
            assert!(url.starts_with(prefix), "{url}");
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(&url[prefix.len()..])
                    .unwrap(),
                png
            );
        })
        .await;
    }

    #[tokio::test]
    async fn encodes_asset_nested_inside_an_object_wrapper() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("input.png"), b"fake png bytes").unwrap();
            let mut params = serde_json::json!({ "args": { "image": "input.png" } })
                .as_object()
                .cloned()
                .unwrap();
            encode_workspace_assets(&mut params, root.path())
                .await
                .unwrap();
            let encoded = params["args"]["image"].as_str().unwrap();
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .unwrap(),
                b"fake png bytes"
            );
        })
        .await;
    }

    #[tokio::test]
    async fn encodes_asset_nested_inside_an_array_of_objects() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("a.png"), b"a-bytes").unwrap();
            std::fs::write(root.path().join("b.png"), b"b-bytes").unwrap();
            let mut params = serde_json::json!({
                "images": [{ "path": "a.png" }, { "path": "b.png" }]
            })
            .as_object()
            .cloned()
            .unwrap();
            encode_workspace_assets(&mut params, root.path())
                .await
                .unwrap();
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(params["images"][0]["path"].as_str().unwrap())
                    .unwrap(),
                b"a-bytes"
            );
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(params["images"][1]["path"].as_str().unwrap())
                    .unwrap(),
                b"b-bytes"
            );
        })
        .await;
    }

    #[tokio::test]
    async fn text_fields_are_never_treated_as_paths_even_when_nested() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            // A file that happens to exist at this relative path -- if the
            // exclusion didn't apply at nested levels too, this would
            // wrongly get base64-encoded instead of staying literal prompt
            // text.
            std::fs::write(root.path().join("a cat"), b"decoy").unwrap();
            let mut params = serde_json::json!({ "args": { "prompt": "a cat" } })
                .as_object()
                .cloned()
                .unwrap();
            encode_workspace_assets(&mut params, root.path())
                .await
                .unwrap();
            assert_eq!(params["args"]["prompt"], serde_json::json!("a cat"));
        })
        .await;
    }

    #[tokio::test]
    async fn rejects_asset_outside_the_workspace() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            let outside_file = outside.path().join("secret.png");
            std::fs::write(&outside_file, b"outside bytes").unwrap();
            let mut params = serde_json::json!({ "image": outside_file.to_str().unwrap() })
                .as_object()
                .cloned()
                .unwrap();
            assert!(
                encode_workspace_assets(&mut params, root.path())
                    .await
                    .is_err()
            );
        })
        .await;
    }

    #[tokio::test]
    async fn rejects_oversized_asset() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("big.bin"), vec![0u8; 4096]).unwrap();
            // SAFETY: serialized by `with_asset_encoding_lock` against every
            // other test in this module that reads this env var.
            unsafe {
                std::env::set_var("CHUTES_MAX_INPUT_ASSET_BYTES", "10");
            }
            let mut params = serde_json::json!({ "image": "big.bin" })
                .as_object()
                .cloned()
                .unwrap();
            let result = encode_workspace_assets(&mut params, root.path()).await;
            unsafe {
                std::env::remove_var("CHUTES_MAX_INPUT_ASSET_BYTES");
            }
            assert!(result.is_err());
        })
        .await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn rejects_symlink_escaping_the_workspace() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            let target = outside.path().join("secret.png");
            std::fs::write(&target, b"outside bytes").unwrap();
            let link = root.path().join("escape.png");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            let mut params = serde_json::json!({ "image": "escape.png" })
                .as_object()
                .cloned()
                .unwrap();
            assert!(
                encode_workspace_assets(&mut params, root.path())
                    .await
                    .is_err()
            );
        })
        .await;
    }

    #[tokio::test]
    async fn relative_and_absolute_in_workspace_paths_both_resolve() {
        with_asset_encoding_lock(|| async {
            let root = tempfile::tempdir().unwrap();
            let canonical_root = dunce::canonicalize(root.path()).unwrap();
            std::fs::write(canonical_root.join("rel.png"), b"rel-bytes").unwrap();
            std::fs::write(canonical_root.join("abs.png"), b"abs-bytes").unwrap();
            let abs_path = canonical_root.join("abs.png").to_str().unwrap().to_owned();
            let mut params = serde_json::json!({
                "rel": "rel.png",
                "abs": abs_path,
            })
            .as_object()
            .cloned()
            .unwrap();
            encode_workspace_assets(&mut params, root.path())
                .await
                .unwrap();
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(params["rel"].as_str().unwrap())
                    .unwrap(),
                b"rel-bytes"
            );
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(params["abs"].as_str().unwrap())
                    .unwrap(),
                b"abs-bytes"
            );
        })
        .await;
    }

    #[test]
    fn equivalent_media_models_match_kind_and_skip_excluded() {
        let catalog = serde_json::json!([
            {"slug": "old-image", "tagline": "text2image diffusion"},
            {"slug": "new-image", "tagline": "flux text2image"},
            {"slug": "voice-clone", "tagline": "text-to-speech and voice cloning"},
        ]);
        assert_eq!(
            equivalent_media_models(&catalog, "old-image", MediaKind::Image),
            vec!["new-image".to_owned()]
        );
        assert_eq!(
            equivalent_media_models(&catalog, "missing", MediaKind::Speech),
            vec!["voice-clone".to_owned()]
        );
        assert!(equivalent_media_models(&catalog, "voice-clone", MediaKind::Speech).is_empty());
    }

    /// The account API's `describe` endpoint only accepts chute ids; slugs 404.
    #[test]
    fn catalog_identifier_prefers_chute_id_over_slug_and_name() {
        let catalog = serde_json::json!([
            {
                "chute_id": "2cc39ac2-4e9f-50de-849f-e99e45729396",
                "id": "ignored-id",
                "slug": "vonkaiser-z-image-turbo",
                "name": "z-image-turbo",
            }
        ]);
        assert_eq!(
            catalog_identifier(&catalog, "vonkaiser-z-image-turbo"),
            Some("2cc39ac2-4e9f-50de-849f-e99e45729396".to_owned())
        );
        assert_eq!(
            catalog_identifier(&catalog, "z-image-turbo"),
            Some("2cc39ac2-4e9f-50de-849f-e99e45729396".to_owned()),
            "matches on name too, but still resolves to the id"
        );
        assert_eq!(catalog_identifier(&catalog, "missing"), None);
    }

    #[test]
    fn empty_media_message_names_the_missing_category() {
        assert!(
            empty_media_message(Some(MediaKind::Image))
                .contains("No image models are currently available")
        );
        assert!(
            empty_media_message(Some(MediaKind::Video))
                .contains("No video models are currently available")
        );
        assert!(
            empty_media_message(Some(MediaKind::Speech))
                .contains("No speech models are currently available")
        );
        assert!(empty_media_message(None).contains("No media models are currently available"));
    }

    /// Audio generation chutes mention transcription and language models in
    /// their readme, and image edit chutes carry "edit" in their name. Neither
    /// may be filtered out as non-generation records.
    #[test]
    fn media_candidates_keep_kinds_apart() {
        let catalog = serde_json::json!([
            {
                "chute_id": "speech-id",
                "slug": "vonkaiser-audiodojo",
                "tagline": "One chute covering text-to-speech, voice cloning, transcription, and denoising",
                "readme": "Accurate English ASR via a speech-augmented language model. TTS is included.",
                "hot": true,
            },
            {
                "chute_id": "image-id",
                "slug": "vonkaiser-z-image-turbo",
                "tagline": "Z-Image Turbo: fast text-to-image generation",
                "hot": true,
            },
            {
                "chute_id": "edit-id",
                "slug": "vonkaiser-qwen-image-edit-2511",
                "tagline": "Qwen-Image-Edit image editing",
            },
            {
                "chute_id": "ocr-id",
                "slug": "vonkaiser-docuextract",
                "tagline": "Document OCR and extraction from images",
            },
            {
                "chute_id": "chat-id",
                "slug": "chutes-nemotron-omni",
                "tagline": "Multimodal reasoning: video, audio, image, and text",
                "standard_template": "vllm",
            },
        ]);
        let images = media_candidates(&catalog, MediaKind::Image, None);
        assert_eq!(
            images,
            vec![
                "vonkaiser-z-image-turbo".to_owned(),
                "vonkaiser-qwen-image-edit-2511".to_owned()
            ],
            "hot image generators come first; edit chutes are image-capable, OCR and chat are not"
        );
        assert_eq!(
            media_candidates(&catalog, MediaKind::Speech, None),
            vec!["vonkaiser-audiodojo".to_owned()],
            "a multi-endpoint audio chute must not be hidden by its transcription or language-model wording"
        );
        assert_eq!(
            media_candidates(&catalog, MediaKind::Image, Some("vonkaiser-z-image-turbo")),
            vec!["vonkaiser-qwen-image-edit-2511".to_owned()]
        );
    }

    /// Video chutes publish schemas that mention `image_url` for image-to-video
    /// and call themselves "diffusion"; they must stay video and never leak
    /// into image candidates.
    #[test]
    fn video_candidates_include_wan_models_and_never_image() {
        let catalog = serde_json::json!([
            {
                "chute_id": "f45fe8f0-7325-5da0-b0a4-a88d914d0405",
                "slug": "chutes-alibaba-wan-3-0",
                "name": "alibaba/wan-3.0",
                "tagline": "Wan 3.0 video generation",
                "hot": true,
                "cords": [{
                    "method": "POST",
                    "path": "/generate",
                    "input_schema": wan_video_schema()
                }]
            },
            {
                "chute_id": "image-id",
                "slug": "vonkaiser-z-image-turbo",
                "tagline": "Z-Image Turbo: fast text-to-image generation",
                "hot": true
            },
            {
                "chute_id": "chat-id",
                "slug": "chutes-nemotron-omni",
                "tagline": "Multimodal reasoning: video, audio, image, and text",
                "standard_template": "vllm"
            }
        ]);
        assert_eq!(
            media_candidates(&catalog, MediaKind::Video, None),
            vec!["chutes-alibaba-wan-3-0".to_owned()]
        );
        assert_eq!(
            media_candidates(&catalog, MediaKind::Image, None),
            vec!["vonkaiser-z-image-turbo".to_owned()]
        );
    }

    /// The bare-command path: pick the available generation model, not the first record.
    #[test]
    fn media_candidates_prefer_hot_models() {
        let catalog = serde_json::json!([
            {
                "chute_id": "cold-id",
                "slug": "cold-image",
                "tagline": "text-to-image generation",
                "invocation_count": 10,
            },
            {
                "chute_id": "hot-id",
                "slug": "hot-image",
                "tagline": "text-to-image generation",
                "invocation_count": 10,
                "hot": true,
            },
        ]);
        assert_eq!(
            media_candidates(&catalog, MediaKind::Image, None).first(),
            Some(&"hot-image".to_owned())
        );
    }
}
