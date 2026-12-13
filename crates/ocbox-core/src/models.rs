//! Список моделей OpenAI-совместимого сервера: адрес запроса и разбор ответа.
//!
//! Провайдеры в конфигурации адресуются именами compose-сервисов
//! (`http://proxy:8001/v1`), поэтому и запрос списка моделей уходит из
//! контейнера: с хоста такие имена не резолвятся.

use serde_json::Value;

/// Адрес списка моделей, если поле оставили пустым.
pub const DEFAULT_ENDPOINT: &str = "/models";

/// Склеивает `baseURL` провайдера с endpoint'ом списка моделей.
///
/// Полный `http(s)://…` в endpoint'е используется как есть — это удобно, когда
/// список живёт по нестандартному адресу.
pub fn models_url(base_url: &str, endpoint: &str) -> String {
    let endpoint = endpoint.trim();
    if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
        return endpoint.to_string();
    }
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return String::new();
    }
    let endpoint = if endpoint.is_empty() {
        DEFAULT_ENDPOINT
    } else {
        endpoint
    };
    if endpoint.starts_with('/') {
        format!("{base}{endpoint}")
    } else {
        format!("{base}/{endpoint}")
    }
}

/// Переписывает loopback-адрес на `host.docker.internal`.
///
/// Внутри контейнера `localhost` — это сам контейнер, а сервер на хосте (LM
/// Studio, mlx и т.п.) доступен по `host.docker.internal`.
pub fn container_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let (host, port) = split_authority(authority);
    if !is_loopback_host(host) {
        return url.to_string();
    }
    format!("{scheme}://host.docker.internal{port}{path}")
}

fn split_authority(authority: &str) -> (&str, &str) {
    if authority.starts_with('[') {
        return match authority.find(']') {
            Some(end) => (&authority[..=end], &authority[end + 1..]),
            None => (authority, ""),
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => {
            (host, &authority[host.len()..])
        }
        _ => (authority, ""),
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(
        host,
        "localhost" | "127.0.0.1" | "0.0.0.0" | "::1" | "[::1]"
    )
}

/// Разбирает ответ `GET …/models`, оставляя только идентификаторы моделей.
///
/// Поддерживаются привычный формат OpenAI (`{"data": [{"id": …}]}`),
/// `{"models": […]}` и просто массив — некоторые локальные серверы отвечают
/// так. Порядок сервера сохраняется, повторы отбрасываются.
pub fn parse_models(text: &str) -> Result<Vec<String>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Сервер вернул пустой ответ.".into());
    }
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("Ответ сервера — не JSON: {error}"))?;
    let mut ids = Vec::new();
    match &value {
        Value::Array(items) => collect_ids(items, &mut ids),
        Value::Object(map) => {
            let items = ["data", "models"]
                .iter()
                .find_map(|key| map.get(*key).and_then(Value::as_array));
            match items {
                Some(items) => collect_ids(items, &mut ids),
                None => collect_ids(std::slice::from_ref(&value), &mut ids),
            }
        }
        _ => return Err("Неожиданный ответ сервера: ожидался список моделей.".into()),
    }
    if ids.is_empty() {
        return Err("Сервер вернул пустой список моделей.".into());
    }
    Ok(ids)
}

fn collect_ids(items: &[Value], ids: &mut Vec<String>) {
    for item in items {
        let id = match item {
            Value::String(id) => Some(id.as_str()),
            Value::Object(node) => node
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| node.get("name").and_then(Value::as_str)),
            _ => None,
        };
        let Some(id) = id.map(str::trim).filter(|id| !id.is_empty()) else {
            continue;
        };
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_base_url_and_endpoint() {
        assert_eq!(
            models_url("http://proxy:8001/v1", "/models"),
            "http://proxy:8001/v1/models"
        );
        assert_eq!(
            models_url("http://proxy:8001/v1/", "models"),
            "http://proxy:8001/v1/models"
        );
        assert_eq!(
            models_url("http://proxy:8001/v1", ""),
            "http://proxy:8001/v1/models"
        );
        assert_eq!(
            models_url("http://proxy:8001/v1", "api/models"),
            "http://proxy:8001/v1/api/models"
        );
        assert_eq!(
            models_url("http://proxy:8001/v1", "http://host:1/модели"),
            "http://host:1/модели"
        );
        assert_eq!(models_url("", "/models"), "");
    }

    #[test]
    fn rewrites_only_loopback_addresses() {
        assert_eq!(
            container_url("http://localhost:1234/v1/models"),
            "http://host.docker.internal:1234/v1/models"
        );
        assert_eq!(
            container_url("http://127.0.0.1:8000/v1/models"),
            "http://host.docker.internal:8000/v1/models"
        );
        assert_eq!(
            container_url("http://[::1]:8000/v1/models"),
            "http://host.docker.internal:8000/v1/models"
        );
        assert_eq!(
            container_url("http://proxy:8001/v1/models"),
            "http://proxy:8001/v1/models"
        );
        assert_eq!(
            container_url("https://openrouter.ai/api/v1/models"),
            "https://openrouter.ai/api/v1/models"
        );
        assert_eq!(container_url("не url"), "не url");
    }

    #[test]
    fn parses_openai_style_list() {
        let body = r#"{"object":"list","data":[
            {"id":"qwen3.6-35b","object":"model"},
            {"id":"nemotron","object":"model"}
        ]}"#;
        assert_eq!(parse_models(body).unwrap(), ["qwen3.6-35b", "nemotron"]);
    }

    #[test]
    fn parses_plain_arrays_and_model_lists() {
        assert_eq!(parse_models(r#"["a","b"]"#).unwrap(), ["a", "b"]);
        assert_eq!(
            parse_models(r#"{"models":[{"name":"llama3"},{"id":"qwen"}]}"#).unwrap(),
            ["llama3", "qwen"]
        );
    }

    #[test]
    fn skips_duplicates_and_empty_ids() {
        let body = r#"{"data":[{"id":"a"},{"id":"a"},{"id":""},{"name":"b"}]}"#;
        assert_eq!(parse_models(body).unwrap(), ["a", "b"]);
    }

    #[test]
    fn rejects_non_model_answers() {
        assert!(parse_models("").is_err());
        assert!(parse_models("<html>502</html>").is_err());
        assert!(parse_models(r#"{"data":[]}"#).is_err());
        assert!(parse_models("42").is_err());
    }
}
