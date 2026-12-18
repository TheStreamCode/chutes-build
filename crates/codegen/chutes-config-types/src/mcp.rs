//! This module re-exports the MCP server config types from `chutes-config`.
//! It also holds the deprecated `RelaySyncConfig`.

use serde::{Deserialize, Serialize};

pub use chutes_config::{
    KNOWN_MCP_SERVER_FIELDS, McpConfig, McpJsonOAuthBlock, McpPreferenceSource, McpPreferencesFile,
    McpServerConfig, McpServerConfigProblem, McpServerPreferences, McpServerProblemSeverity,
    McpServerTransportConfig, McpSetupConfig, McpSetupDerivedValue, McpSetupField,
    McpSetupFieldType, McpSetupOption, McpSetupResolution,
};

/// Deprecated configuration for relay session sharing (`[relay]` in config.toml).
/// Session relay sync was removed; no runtime code reads this type.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RelaySyncConfig {
    pub enabled: Option<bool>,
}

impl RelaySyncConfig {
    /// Check if relay sync is enabled. `CHUTES_BUILD_RELAY_SYNC_ENABLED` takes precedence over config.
    pub fn is_enabled(&self) -> bool {
        if let Ok(env_val) = std::env::var("CHUTES_BUILD_RELAY_SYNC_ENABLED") {
            return env_val.eq_ignore_ascii_case("true") || env_val == "1";
        }
        self.enabled.unwrap_or(false)
    }
}
