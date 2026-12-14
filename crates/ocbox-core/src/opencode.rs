//! `opencode.json` document. Works on a `serde_json::Map<String, Value>` with
//! preserved key order, so unknown keys and their order survive: the app
//! edits known fields and returns everything else as it was.

use serde_json::{Map, Value};

use crate::config::ConfigError;

/// Provider packages opencode ships; the provider form offers them as a list.
pub const PROVIDER_PACKAGES: &[&str] = &[
    "@opencode/ai/providers/openai",
    "@opencode/ai/providers/openai/chat",
    "@opencode/ai/providers/openai/responses",
    "@opencode/ai/providers/openai-compatible",
    "@opencode/ai/providers/openai-compatible/responses",
    "@opencode/ai/providers/anthropic",
    "@opencode/ai/providers/anthropic-compatible",
    "@opencode/ai/providers/google",
    "@opencode/ai/providers/google-vertex",
    "@opencode/ai/providers/google-vertex/gemini",
    "@opencode/ai/providers/google-vertex/chat",
    "@opencode/ai/providers/google-vertex/responses",
    "@opencode/ai/providers/google-vertex/messages",
    "@opencode/ai/providers/azure",
    "@opencode/ai/providers/azure/chat",
    "@opencode/ai/providers/azure/responses",
    "@opencode/ai/providers/amazon-bedrock",
    "@opencode/ai/providers/amazon-bedrock/mantle",
    "@opencode/ai/providers/amazon-bedrock/mantle/chat",
    "@opencode/ai/providers/amazon-bedrock/mantle/messages",
    "@opencode/ai/providers/amazon-bedrock/mantle/responses",
    "@opencode/ai/providers/openrouter",
    "@opencode/ai/providers/xai",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    /// Key in the provider's `models` object.
    pub id: String,
    pub name: String,
    pub model_id: String,
}

impl Model {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        model_id: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            model_id: model_id.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub package: String,
    pub base_url: String,
    pub models: Vec<Model>,
}

impl Default for Provider {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            package: "@opencode/ai/providers/openai-compatible".into(),
            base_url: "http://proxy:1234/v1".into(),
            models: Vec::new(),
        }
    }
}

impl Provider {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        package: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            package: package.into(),
            base_url: base_url.into(),
            models: Vec::new(),
        }
    }

    pub fn summary(&self) -> String {
        let title = if self.name.trim().is_empty() {
            self.id.trim()
        } else {
            self.name.trim()
        };
        format!("{title}  ·  {}", self.id.trim())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Permission {
    pub action: String,
    pub resource: String,
    pub effect: String,
}

impl Permission {
    pub fn new(
        action: impl Into<String>,
        resource: impl Into<String>,
        effect: impl Into<String>,
    ) -> Self {
        Self {
            action: action.into(),
            resource: resource.into(),
            effect: effect.into(),
        }
    }
}

/// Parsed `opencode.json`.
#[derive(Clone, Debug)]
pub struct OpencodeDocument {
    root: Map<String, Value>,
}

impl OpencodeDocument {
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        if text.trim().is_empty() {
            return Err(ConfigError::new("Файл opencode.json пуст."));
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|e| ConfigError::new(format!("Некорректный JSON: {e}")))?;
        match value {
            Value::Object(root) => Ok(Self { root }),
            _ => Err(ConfigError::new(
                "Корень opencode.json должен быть JSON-объектом.",
            )),
        }
    }

    pub fn root(&self) -> &Map<String, Value> {
        &self.root
    }

    /// Two-space pretty JSON with `"key": "value"` spacing and a final newline.
    pub fn render(&self) -> String {
        let mut text = serde_json::to_string_pretty(&Value::Object(self.root.clone()))
            .unwrap_or_else(|_| "{}".into());
        text.push('\n');
        text
    }

    pub fn providers(&self) -> Vec<Provider> {
        let mut providers = Vec::new();
        let Some(map) = self.root.get("providers").and_then(Value::as_object) else {
            return providers;
        };
        for (id, node) in map {
            let name = node
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_string();
            let package = node
                .get("package")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let base_url = node
                .get("settings")
                .and_then(|settings| settings.get("baseURL"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mut provider = Provider::new(id.clone(), name, package, base_url);
            if let Some(models) = node.get("models").and_then(Value::as_object) {
                for (model_id, model) in models {
                    provider.models.push(Model::new(
                        model_id.clone(),
                        model
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(model_id),
                        model.get("modelID").and_then(Value::as_str).unwrap_or(""),
                    ));
                }
            }
            providers.push(provider);
        }
        providers
    }

    pub fn permissions(&self) -> Vec<Permission> {
        let mut permissions = Vec::new();
        let Some(array) = self.root.get("permissions").and_then(Value::as_array) else {
            return permissions;
        };
        for node in array {
            permissions.push(Permission::new(
                node.get("action").and_then(Value::as_str).unwrap_or(""),
                node.get("resource").and_then(Value::as_str).unwrap_or(""),
                node.get("effect").and_then(Value::as_str).unwrap_or(""),
            ));
        }
        permissions
    }

    /// Checks that identifiers the form is about to write are unique.
    pub fn validate(providers: &[Provider]) -> Result<(), ConfigError> {
        let mut seen_providers = std::collections::HashSet::new();
        let mut duplicates: Vec<String> = Vec::new();
        for provider in providers {
            let id = provider.id.trim();
            if id.is_empty() {
                continue;
            }
            if !seen_providers.insert(id) {
                let item = format!("провайдер «{id}»");
                if !duplicates.contains(&item) {
                    duplicates.push(item);
                }
            }
            let mut seen_models = std::collections::HashSet::new();
            for model in &provider.models {
                let model_id = model.id.trim();
                if model_id.is_empty() {
                    continue;
                }
                if !seen_models.insert(model_id) {
                    let item = format!("модель «{model_id}» у провайдера «{id}»");
                    if !duplicates.contains(&item) {
                        duplicates.push(item);
                    }
                }
            }
        }
        if duplicates.is_empty() {
            Ok(())
        } else {
            Err(ConfigError::new(format!(
                "Повторяются идентификаторы: {}.",
                duplicates.join(", ")
            )))
        }
    }

    /// Moves form state into the JSON tree (the file is not written yet).
    pub fn apply(
        &mut self,
        providers: &[Provider],
        permissions: &[Permission],
    ) -> Result<(), ConfigError> {
        Self::validate(providers)?;
        let old_providers = self
            .root
            .get("providers")
            .and_then(Value::as_object)
            .cloned();
        let mut new_providers = Map::new();
        let mut used_ids = std::collections::HashSet::new();

        for provider in providers {
            let id = provider.id.trim();
            if id.is_empty() || !used_ids.insert(id.to_string()) {
                continue;
            }
            let mut target = old_providers
                .as_ref()
                .and_then(|map| map.get(id))
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();

            let title = if provider.name.trim().is_empty() {
                id
            } else {
                provider.name.trim()
            };
            target.insert("name".into(), Value::String(title.to_string()));

            let package = provider.package.trim();
            if package.is_empty() {
                target.remove("package");
            } else {
                target.insert("package".into(), Value::String(package.to_string()));
            }

            let mut settings = target
                .get("settings")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let base_url = provider.base_url.trim();
            if base_url.is_empty() {
                settings.remove("baseURL");
            } else {
                settings.insert("baseURL".into(), Value::String(base_url.to_string()));
            }
            target.insert("settings".into(), Value::Object(settings));

            let old_models = target.get("models").and_then(Value::as_object).cloned();
            let mut models = Map::new();
            let mut used_models = std::collections::HashSet::new();
            for model in &provider.models {
                let model_id = model.id.trim();
                if model_id.is_empty() || !used_models.insert(model_id.to_string()) {
                    continue;
                }
                let mut node = old_models
                    .as_ref()
                    .and_then(|map| map.get(model_id))
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let model_name = if model.name.trim().is_empty() {
                    model_id
                } else {
                    model.name.trim()
                };
                node.insert("name".into(), Value::String(model_name.to_string()));
                let custom_id = model.model_id.trim();
                if custom_id.is_empty() {
                    node.remove("modelID");
                } else {
                    node.insert("modelID".into(), Value::String(custom_id.to_string()));
                }
                models.insert(model_id.to_string(), Value::Object(node));
            }
            target.insert("models".into(), Value::Object(models));
            new_providers.insert(id.to_string(), Value::Object(target));
        }
        self.root
            .insert("providers".into(), Value::Object(new_providers));

        let mut array = Vec::with_capacity(permissions.len());
        for permission in permissions {
            let mut node = Map::new();
            node.insert(
                "action".into(),
                Value::String(permission.action.trim().to_string()),
            );
            node.insert(
                "resource".into(),
                Value::String(permission.resource.trim().to_string()),
            );
            node.insert(
                "effect".into(),
                Value::String(permission.effect.trim().to_string()),
            );
            array.push(Value::Object(node));
        }
        self.root.insert("permissions".into(), Value::Array(array));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!("../../../docker-opencode/opencode.json");

    #[test]
    fn parses_real_config() {
        let document = OpencodeDocument::parse(CONFIG).unwrap();
        let providers = document.providers();
        let permissions = document.permissions();

        assert!(!providers.is_empty());
        assert!(
            providers
                .iter()
                .any(|provider| provider.id == "lmstudio"
                    && provider.base_url == "http://proxy:1234/v1"),
            "провайдер lmstudio из шаблона разбирается"
        );
        assert_eq!(permissions.len(), 5);
        assert!(permissions.iter().any(|rule| rule.resource == "**/.env*"));
    }

    #[test]
    fn round_trip_keeps_data_and_normalizes_formatting() {
        let mut document = OpencodeDocument::parse(CONFIG).unwrap();
        let providers = document.providers();
        let permissions = document.permissions();
        document.apply(&providers, &permissions).unwrap();
        let rendered = document.render();

        let reparsed = OpencodeDocument::parse(&rendered).unwrap();
        assert_eq!(reparsed.render(), rendered);
        let reparsed_providers = reparsed.providers();
        assert_eq!(reparsed_providers.len(), providers.len());
        assert_eq!(reparsed.permissions().len(), permissions.len());
        assert_eq!(reparsed_providers[0].base_url, "http://proxy:1234/v1");
        // Настройки живого конфига меняются, поэтому сравниваем данные, а не
        // конкретные имена моделей.
        for (before, after) in providers.iter().zip(&reparsed_providers) {
            assert_eq!(before.id, after.id);
            assert_eq!(before.base_url, after.base_url);
            assert_eq!(before.models.len(), after.models.len());
            for (before, after) in before.models.iter().zip(&after.models) {
                assert_eq!(before.id, after.id);
                assert_eq!(before.name, after.name);
                assert_eq!(
                    before.model_id, after.model_id,
                    "modelID модели «{}» переживает round-trip",
                    before.id
                );
            }
        }
    }

    #[test]
    fn edits_provider_and_adds_model() {
        let mut document = OpencodeDocument::parse(CONFIG).unwrap();
        let mut providers = document.providers();
        let permissions = document.permissions();
        providers[0].base_url = "http://proxy:9999/v1".into();
        providers[0]
            .models
            .push(Model::new("local-model", "Local Model", "local-model"));

        document.apply(&providers, &permissions).unwrap();
        let rendered = document.render();

        assert!(rendered.contains("\"http://proxy:9999/v1\""));
        assert!(rendered.contains("\"local-model\""));

        let reparsed = OpencodeDocument::parse(&rendered).unwrap();
        assert_eq!(reparsed.providers()[0].base_url, "http://proxy:9999/v1");
        assert_eq!(reparsed.providers()[0].models.len(), 1);
        assert_eq!(
            reparsed.providers()[0].models[0].model_id,
            "local-model",
            "modelID новой модели сохраняется"
        );
    }

    #[test]
    fn unknown_fields_are_preserved() {
        let json = r#"{
  "$schema": "x",
  "custom": {"nested": true},
  "providers": {
    "p": {
      "name": "P",
      "npm": "@scope/provider",
      "settings": {"baseURL": "http://p:1/v1", "timeout": 30},
      "models": {"m": {"name": "M", "reasoning": true}}
    }
  },
  "permissions": [{"action": "read", "resource": "**", "effect": "deny", "note": "x"}]
}
"#;
        let mut document = OpencodeDocument::parse(json).unwrap();
        let providers = document.providers();
        let permissions = document.permissions();
        document.apply(&providers, &permissions).unwrap();
        let rendered = document.render();

        for key in [
            "\"custom\"",
            "\"npm\"",
            "\"timeout\"",
            "\"reasoning\"",
            "\"$schema\"",
        ] {
            assert!(rendered.contains(key), "{key} должен сохраниться");
        }
        assert!(!rendered.contains("\"note\""));
    }

    #[test]
    fn removes_provider_and_permissions() {
        let mut document = OpencodeDocument::parse(
            r#"{"providers": {"a": {"name": "A"}, "b": {"name": "B"}},
                 "permissions": [{"action": "read", "resource": "**", "effect": "deny"}]}"#,
        )
        .unwrap();
        let mut providers = document.providers();
        providers.retain(|provider| provider.id != "a");
        document.apply(&providers, &[]).unwrap();
        let rendered = document.render();

        assert!(rendered.contains("\"b\""));
        assert!(!rendered.contains("\"a\": {"));
        assert!(rendered.contains("\"permissions\": []"));
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(OpencodeDocument::parse(r#"{"providers": "#).is_err());
        assert!(OpencodeDocument::parse("[]").is_err());
        assert!(OpencodeDocument::parse("").is_err());
    }

    #[test]
    fn keeps_empty_models_object() {
        let mut document =
            OpencodeDocument::parse(r#"{"providers": {"p": {"name": "P", "models": {}}}}"#)
                .unwrap();
        let providers = document.providers();
        let permissions = document.permissions();
        document.apply(&providers, &permissions).unwrap();
        assert!(document.render().contains("\"models\": {}"));
    }

    #[test]
    fn rejects_duplicate_provider_and_model_ids() {
        let mut document =
            OpencodeDocument::parse(r#"{"providers": {"p": {"name": "P"}}}"#).unwrap();
        let before = document.render();
        let mut first = Provider::new("dup", "A", "pkg", "http://a");
        first.models.push(Model::new("m", "M1", ""));
        first.models.push(Model::new("m", "M2", ""));
        let providers = vec![
            first,
            Provider::new("dup", "B", "pkg", "http://b"),
        ];

        let error = document.apply(&providers, &[]).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("dup"), "ошибка называет провайдера");
        assert!(message.contains("m"), "ошибка называет модель");
        assert_eq!(
            document.render(),
            before,
            "ошибка валидации не меняет документ"
        );
    }
}
