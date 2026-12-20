//! Deterministic, local-only prompt efficiency benchmark.
//!
//! Run with:
//! `cargo run -p chutes-agent --example token_efficiency_benchmark`
//!
//! Project instructions are delivered verbatim by design (the prompt contract
//! tests pin that), so the only measured optimization here is the compact
//! media receipt.

use chutes_tools::types::output::{MediaArtifact, MediaArtifactKind};
use serde::Serialize;

#[derive(Serialize)]
struct Measurement {
    scenario: &'static str,
    baseline_chars: usize,
    candidate_chars: usize,
    baseline_estimated_tokens: u64,
    candidate_estimated_tokens: u64,
    estimated_tokens_saved: u64,
    reduction_percent: f64,
    invariant_passed: bool,
}

fn measurement(
    scenario: &'static str,
    baseline: &str,
    candidate: &str,
    invariant_passed: bool,
) -> Measurement {
    let baseline_tokens = chutes_token_estimation::estimate_tokens(baseline);
    let candidate_tokens = chutes_token_estimation::estimate_tokens(candidate);
    let saved = baseline_tokens.saturating_sub(candidate_tokens);
    let reduction_percent = if baseline_tokens == 0 {
        0.0
    } else {
        saved as f64 * 100.0 / baseline_tokens as f64
    };
    Measurement {
        scenario,
        baseline_chars: baseline.len(),
        candidate_chars: candidate.len(),
        baseline_estimated_tokens: baseline_tokens,
        candidate_estimated_tokens: candidate_tokens,
        estimated_tokens_saved: saved,
        reduction_percent,
        invariant_passed,
    }
}

fn main() {
    let artifact = MediaArtifact {
        schema_version: MediaArtifact::SCHEMA_VERSION,
        kind: MediaArtifactKind::Image,
        path: "C:/repo/.chutes-build/media/demo.png".into(),
        mime_type: "image/png".into(),
        byte_len: 1_842_073,
        provenance_path: Some("C:/repo/.chutes-build/media/demo.json".into()),
        provider: "chutes".into(),
        model: "example-image-model".into(),
        cost: Some(0.42),
    };
    let legacy_media = serde_json::to_string_pretty(&artifact).expect("serializable fixture");
    let compact_media = artifact.prompt_text();
    let media_invariant = compact_media.contains("demo.png")
        && compact_media.contains("image")
        && !compact_media.contains("example-image-model")
        && !compact_media.contains("0.42");

    let measurements = vec![measurement(
        "typed_media_compact_model_receipt",
        &legacy_media,
        &compact_media,
        media_invariant,
    )];
    println!(
        "{}",
        serde_json::to_string_pretty(&measurements).expect("benchmark report serializes")
    );
}
