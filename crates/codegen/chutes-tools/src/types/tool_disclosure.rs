//! Session-local progressive disclosure for built-in tools.
//!
//! The full built-in catalog stays registered in the tool bridge. Only core
//! tools are advertised to the model until `search_tool` finds and marks a
//! deferred tool as loaded. MCP tools are outside this catalog.

use std::collections::HashSet;

use crate::types::definition::ToolDefinition;

/// A built-in tool known to the disclosure catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinToolDescriptor {
    pub name: String,
    pub description: String,
    pub deferred: bool,
}

/// Whether a matched built-in tool was already exposed or became exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinToolMatchStatus {
    Available,
    Enabled,
}

impl BuiltinToolMatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Enabled => "enabled",
        }
    }
}

/// A search result returned to the model by `search_tool`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinToolMatch {
    pub tool_name: String,
    pub description: String,
    pub status: BuiltinToolMatchStatus,
}

/// The session's built-in tool catalog and its loaded deferred set.
#[derive(Debug, Clone, Default)]
pub struct BuiltinToolCatalog {
    tools: Vec<BuiltinToolDescriptor>,
    loaded: HashSet<String>,
    loading_disabled: bool,
}

impl BuiltinToolCatalog {
    /// Build a catalog from the final built-in definitions after the policy has
    /// decided which names are deferred.
    pub fn from_definitions(
        definitions: &[ToolDefinition],
        is_deferred: impl Fn(&str) -> bool,
    ) -> Self {
        let tools = definitions
            .iter()
            .map(|definition| BuiltinToolDescriptor {
                name: definition.function.name.clone(),
                description: definition.function.description.clone().unwrap_or_default(),
                deferred: is_deferred(&definition.function.name),
            })
            .collect();
        Self {
            tools,
            loaded: HashSet::new(),
            loading_disabled: false,
        }
    }

    pub fn tools(&self) -> &[BuiltinToolDescriptor] {
        &self.tools
    }

    pub fn is_loaded(&self, name: &str) -> bool {
        self.loaded.contains(name)
    }

    pub fn loaded_names(&self) -> Vec<String> {
        self.loaded.iter().cloned().collect()
    }

    pub fn is_deferred(&self, name: &str) -> bool {
        self.tools
            .iter()
            .find(|tool| tool.name == name)
            .is_some_and(|tool| tool.deferred)
    }

    /// Whether a definition should be advertised for this session. Unknown
    /// names stay exposed so dynamic and MCP definitions are never hidden by a
    /// missing catalog entry.
    pub fn is_exposed(&self, name: &str) -> bool {
        !self.is_deferred(name) || self.loaded.contains(name)
    }

    /// Filter definitions to the exposed set, keeping core definitions in
    /// their original order and appending loaded deferred definitions after
    /// them. Appending keeps the already-cached prefix intact on each load.
    pub fn exposed_definitions(&self, definitions: Vec<ToolDefinition>) -> Vec<ToolDefinition> {
        let mut core = Vec::new();
        let mut loaded = Vec::new();
        for definition in definitions {
            let name = definition.function.name.as_str();
            if !self.is_exposed(name) {
                continue;
            }
            if self.is_deferred(name) {
                loaded.push(definition);
            } else {
                core.push(definition);
            }
        }
        core.extend(loaded);
        core
    }

    /// Prevent further deferred tools from loading, while keeping the already
    /// exposed definitions untouched. Used by verbatim mirror-fork sessions.
    pub fn disable_loading(&mut self) {
        self.loading_disabled = true;
    }

    pub fn is_loading_disabled(&self) -> bool {
        self.loading_disabled
    }

    /// Mark deferred tools found in restored history as loaded. Core and
    /// unknown names are ignored.
    pub fn mark_loaded_from_history<I>(&mut self, names: I)
    where
        I: IntoIterator<Item = String>,
    {
        let deferred: HashSet<&str> = self
            .tools
            .iter()
            .filter(|tool| tool.deferred)
            .map(|tool| tool.name.as_str())
            .collect();
        for name in names {
            if deferred.contains(name.as_str()) {
                self.loaded.insert(name);
            }
        }
    }

    /// Search built-in tools by keyword and mark matched deferred tools loaded.
    /// The response only contains matches for this query; loading is monotonic.
    pub fn search_and_load(&mut self, query: &str, limit: usize) -> Vec<BuiltinToolMatch> {
        if limit == 0 {
            return Vec::new();
        }
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }

        let query_tokens = tokenize(&query);
        let mut scored: Vec<(u32, usize)> = self
            .tools
            .iter()
            .enumerate()
            .filter_map(|(index, tool)| {
                let score = score_tool(&query, &query_tokens, tool);
                (score > 0).then_some((score, index))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0).then_with(|| {
                let a_name = self.tools.get(a.1).map(|tool| tool.name.as_str());
                let b_name = self.tools.get(b.1).map(|tool| tool.name.as_str());
                a_name.cmp(&b_name)
            })
        });

        let mut matches = Vec::new();
        for (_, index) in scored.into_iter().take(limit) {
            let Some(tool) = self.tools.get(index) else {
                continue;
            };
            let status = if !tool.deferred || self.loaded.contains(&tool.name) {
                BuiltinToolMatchStatus::Available
            } else if self.loading_disabled {
                continue;
            } else {
                BuiltinToolMatchStatus::Enabled
            };
            let tool_name = tool.name.clone();
            let description = tool.description.clone();
            if status == BuiltinToolMatchStatus::Enabled {
                self.loaded.insert(tool_name.clone());
            }
            matches.push(BuiltinToolMatch {
                tool_name,
                description,
                status,
            });
        }
        matches
    }
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn score_tool(query: &str, query_tokens: &[String], tool: &BuiltinToolDescriptor) -> u32 {
    let name = tool.name.to_lowercase();
    if name == query {
        return 1_000;
    }

    let name_tokens = tokenize(&name);
    let description = tool.description.to_lowercase();
    let description_tokens = tokenize(&description);
    let mut score = 0u32;
    for token in query_tokens {
        if name_tokens.iter().any(|candidate| candidate == token) {
            score = score.saturating_add(10);
        } else if name.contains(token) {
            score = score.saturating_add(4);
        }
        if description_tokens
            .iter()
            .any(|candidate| candidate == token)
        {
            score = score.saturating_add(3);
        } else if description.contains(token) {
            score = score.saturating_add(1);
        }
    }
    if description.contains(query) {
        score = score.saturating_add(2);
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(name: &str, description: &str) -> ToolDefinition {
        ToolDefinition::function(
            name,
            Some(description),
            serde_json::json!({"type": "object", "properties": {}}),
        )
    }

    fn catalog() -> BuiltinToolCatalog {
        BuiltinToolCatalog::from_definitions(
            &[
                definition("read_file", "Read a file"),
                definition(
                    "browser",
                    "Control a local browser session and navigate pages",
                ),
                definition("generate_media", "Generate an image from a prompt"),
            ],
            |name| name != "read_file",
        )
    }

    #[test]
    fn exposes_core_tools_and_hides_deferred_tools_until_loaded() {
        let mut catalog = catalog();
        assert!(catalog.is_exposed("read_file"));
        assert!(!catalog.is_exposed("browser"));
        assert!(!catalog.is_exposed("generate_media"));
        assert!(catalog.is_exposed("mcp__unknown"));

        let matches = catalog.search_and_load("browser", 5);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].tool_name, "browser");
        assert_eq!(matches[0].status, BuiltinToolMatchStatus::Enabled);
        assert!(catalog.is_exposed("browser"));
        assert!(catalog.is_loaded("browser"));
        assert!(!catalog.is_exposed("generate_media"));
    }

    #[test]
    fn already_exposed_matches_do_not_become_enabled() {
        let mut catalog = catalog();
        let matches = catalog.search_and_load("read file", 5);
        assert_eq!(matches[0].tool_name, "read_file");
        assert_eq!(matches[0].status, BuiltinToolMatchStatus::Available);
        assert!(!catalog.is_loaded("read_file"));
    }

    #[test]
    fn exact_name_beats_description_matches_and_limit_is_respected() {
        let mut catalog = catalog();
        let matches = catalog.search_and_load("browser", 1);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].tool_name, "browser");
        assert!(catalog.is_exposed("browser"));

        let matches = catalog.search_and_load("image", 5);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].tool_name, "generate_media");
    }

    #[test]
    fn disabled_loading_does_not_expose_deferred_matches() {
        let mut catalog = catalog();
        catalog.disable_loading();
        assert!(catalog.search_and_load("browser", 5).is_empty());
        assert!(!catalog.is_exposed("browser"));
    }

    #[test]
    fn history_marks_only_deferred_tools() {
        let mut catalog = catalog();
        catalog.mark_loaded_from_history(vec![
            "browser".to_owned(),
            "read_file".to_owned(),
            "unknown".to_owned(),
        ]);
        assert!(catalog.is_exposed("browser"));
        assert!(!catalog.is_exposed("generate_media"));
        assert!(!catalog.is_loaded("read_file"));
    }

    #[test]
    fn exposed_order_keeps_core_prefix_and_appends_loaded_tools() {
        let mut catalog = catalog();
        let names = |catalog: &BuiltinToolCatalog| {
            catalog
                .exposed_definitions(vec![
                    definition("read_file", "Read a file"),
                    definition("browser", "Control a local browser session"),
                    definition("generate_media", "Generate an image"),
                    definition("mcp__external", "Dynamic MCP tool"),
                ])
                .into_iter()
                .map(|definition| definition.function.name)
                .collect::<Vec<_>>()
        };
        let before = names(&catalog);
        assert_eq!(before, vec!["read_file", "mcp__external"]);
        catalog.search_and_load("browser", 5);
        let after = names(&catalog);
        assert_eq!(after, vec!["read_file", "mcp__external", "browser"]);
    }
}
