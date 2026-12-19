//! Policy for progressive built-in tool disclosure.
//!
//! A tool stays in the registry and keeps its normal permissions; the policy
//! only controls whether its definition is advertised before `search_tool`
//! loads it. Match canonical registry ids so client-facing renames do not
//! change the policy.

/// Tools that are hidden from the initial schema and can be found with
/// `search_tool`. Keep `task` and `monitor` out of this list because the base
/// prompt names them directly; keep `workflow` exposed because workflow
/// completion and resume reminders call it by name.
pub const DEFERRED_TOOL_IDS: &[&str] = &[
    "ChutesBuild:browser",
    "ChutesBuild:scheduler_create",
    "ChutesBuild:scheduler_delete",
    "ChutesBuild:scheduler_list",
    "ChutesBuild:update_goal",
    "ChutesBuild:context7_search",
    "ChutesBuild:context7_docs",
    "ChutesBuild:list_media_models",
    "ChutesBuild:describe_media_model",
    "ChutesBuild:generate_media",
    "ChutesBuild:transcribe_audio",
    "ChutesBuild:ocr_page",
];

/// Whether a qualified canonical tool id is deferred by default.
pub(crate) fn is_deferred_tool_id(id: &str) -> bool {
    DEFERRED_TOOL_IDS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_policy_uses_canonical_ids_including_renamed_shell() {
        assert!(is_deferred_tool_id("ChutesBuild:browser"));
        assert!(is_deferred_tool_id("ChutesBuild:generate_media"));
        assert!(is_deferred_tool_id("chutesbuild:ocr_page"));
        assert!(!is_deferred_tool_id("ChutesBuild:workflow"));
        assert!(!is_deferred_tool_id("ChutesBuild:run_terminal_cmd"));
        assert!(!is_deferred_tool_id("ChutesBuild:task"));
        assert!(!is_deferred_tool_id("ChutesBuild:monitor"));
        assert!(!is_deferred_tool_id("ChutesBuild:read_file"));
        assert!(!is_deferred_tool_id("custom:browser"));
    }
}
