//! Where the managed docker project lives and how its files are created.
//!
//! By default the app uses `docker-opencode/` next to the working directory.
//! If it is absent (a packaged build), the embedded templates are unpacked to
//! `~/.opencode-sandbox/docker-opencode`, so the app is self-contained.
//! Existing installs migrated from the old `~/.ocbox/docker-opencode` keep
//! their edited files.

use std::path::{Component, Path, PathBuf};

use crate::env::EnvDocument;

/// Error raised while reading, writing or validating a configuration file.
#[derive(Debug, Clone)]
pub struct ConfigError {
    message: String,
}

impl ConfigError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// Reading and writing config files.
///
/// Files are written on the spot, not through a temporary file and rename:
/// `opencode.json` and `nginx-proxy.conf` are bind-mounted into containers as
/// single files, and replacing the inode on Linux makes the container keep the
/// old version until it is recreated.
pub struct FileIo;

impl FileIo {
    pub fn read(path: &Path) -> Result<String, ConfigError> {
        std::fs::read_to_string(path)
            .map_err(|e| ConfigError::new(format!("Не удалось прочитать {}: {e}", file_name(path))))
    }

    pub fn write(path: &Path, text: &str) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ConfigError::new(format!("Не удалось создать {}: {e}", parent.display()))
            })?;
        }
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)
            .map_err(|e| {
                ConfigError::new(format!("Не удалось записать {}: {e}", file_name(path)))
            })?;
        file.write_all(text.as_bytes())
            .map_err(|e| ConfigError::new(format!("Не удалось записать {}: {e}", file_name(path))))
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

struct Template {
    name: &'static str,
    bytes: &'static [u8],
}

/// Единый список встроенных файлов проекта: имя одновременно задаёт и
/// `TEMPLATE_FILES`, и путь для `include_bytes!`, поэтому списки не разойдутся.
macro_rules! define_templates {
    ($($name:literal),+ $(,)?) => {
        /// Files the app expects in the managed project (relative to its root).
        pub const TEMPLATE_FILES: &[&str] = &[$($name),+];

        fn templates() -> &'static [Template] {
            &[$(
                Template {
                    name: $name,
                    bytes: include_bytes!(concat!("../../../docker-opencode/", $name)),
                }
            ),+]
        }
    };
}

define_templates![
    "docker-compose.yml",
    "Dockerfile",
    ".dockerignore",
    "nginx-proxy.conf",
    "opencode.json",
    ".env.example",
    "update-opencode.sh",
    "migrate-storage.sh",
];

fn ensure_templates(root: &Path) -> Result<(), ConfigError> {
    for template in templates() {
        let target = root.join(template.name);
        if !target.exists() {
            write_template(&target, template)?;
        }
    }
    ensure_free_models_env(root)?;
    ensure_free_models_aliases(root)?;
    ensure_free_models_stream(root)?;
    Ok(())
}

const FREE_MODELS_KEY: &str = "OPENCODE_DISABLE_FREE_MODELS";
const FREE_MODELS_ALIASES: [&str; 2] = ["opencode.ai", "models.opencode.ai"];

/// Добавляет в существующий `docker-compose.yml` проброс
/// `OPENCODE_DISABLE_FREE_MODELS` из `.env` в контейнер opencode.
///
/// Файлы старых установок не перезаписываются шаблонами, иначе пропали бы
/// правки пользователя. Без этой строки переключатель бесплатных моделей
/// пишет `.env`, но контейнер переменную не получает и модели не появляются.
fn ensure_free_models_env(root: &Path) -> Result<(), ConfigError> {
    let path = root.join("docker-compose.yml");
    let text = FileIo::read(&path)?;
    if let Some(patched) = add_free_models_env(&text) {
        FileIo::write(&path, &patched)?;
    }
    Ok(())
}

fn add_free_models_env(text: &str) -> Option<String> {
    if text.contains(FREE_MODELS_KEY) {
        return None;
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    let indent_of = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let is_comment_or_blank = |line: &str| {
        let trimmed = line.trim();
        trimmed.is_empty() || trimmed.starts_with('#')
    };

    let start = lines.iter().position(|line| {
        let trimmed = line.trim_start();
        indent_of(line) == 2
            && trimmed.strip_prefix("opencode:").is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(' ') || rest.starts_with('#')
            })
    })?;

    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if !is_comment_or_blank(line) && indent_of(line) <= 2 {
            end = index;
            break;
        }
    }

    let environment = (start + 1..end).find(|&index| {
        let line = lines[index].as_str();
        indent_of(line) == 4
            && line
                .trim_start()
                .strip_prefix("environment:")
                .is_some_and(|rest| {
                    let rest = rest.trim();
                    rest.is_empty() || rest.starts_with('#')
                })
    });

    if let Some(environment) = environment {
        let mut block_end = end;
        for (index, line) in lines.iter().enumerate().skip(environment + 1) {
            if index >= end {
                break;
            }
            if !is_comment_or_blank(line) && indent_of(line) <= 4 {
                block_end = index;
                break;
            }
        }
        let last_child = (environment + 1..block_end)
            .rev()
            .find(|&index| !is_comment_or_blank(&lines[index]));
        let list_style =
            (environment + 1..block_end).any(|index| lines[index].trim_start().starts_with("- "));
        let entry = if list_style {
            format!("      - {FREE_MODELS_KEY}=${{{FREE_MODELS_KEY}:-1}}")
        } else {
            format!("      {FREE_MODELS_KEY}: \"${{{FREE_MODELS_KEY}:-1}}\"")
        };
        let insert_at = last_child.map_or(environment + 1, |index| index + 1);
        lines.insert(insert_at, entry);
    } else {
        let insert_at = (start + 1..end)
            .find(|&index| {
                let line = lines[index].as_str();
                indent_of(line) == 4 && line.trim_start().starts_with("volumes:")
            })
            .or_else(|| {
                (start + 1..end).find_map(|index| {
                    let line = lines[index].as_str();
                    (indent_of(line) == 4 && line.trim_start().starts_with("command:"))
                        .then_some(index + 1)
                })
            })
            .unwrap_or(end);
        let block = [
            "    environment:".to_string(),
            "      # Скрываем бесплатные модели, которые OpenCode предоставляет сам.".into(),
            "      # Чтобы вернуть их в список, укажите OPENCODE_DISABLE_FREE_MODELS=0 в .env."
                .into(),
            format!("      {FREE_MODELS_KEY}: \"${{{FREE_MODELS_KEY}:-1}}\""),
        ];
        lines.splice(insert_at..insert_at, block);
    }

    let mut rendered = lines.join(newline);
    if trailing_newline {
        rendered.push_str(newline);
    }
    Some(rendered)
}

/// Добавляет proxy-контейнеру сетевые алиасы `opencode.ai` и
/// `models.opencode.ai` в `isolated_network`: без них контейнер opencode не
/// сможет даже найти нужные хосты, оставаясь в изолированной сети.
fn ensure_free_models_aliases(root: &Path) -> Result<(), ConfigError> {
    let path = root.join("docker-compose.yml");
    let text = FileIo::read(&path)?;
    if let Some(patched) = add_free_models_aliases(&text) {
        FileIo::write(&path, &patched)?;
    }
    Ok(())
}

fn line_indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn is_comment_or_blank(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn block_end(lines: &[String], start: usize, parent_indent: usize) -> usize {
    for (index, line) in lines.iter().enumerate().skip(start) {
        if !is_comment_or_blank(line) && line_indent(line) <= parent_indent {
            return index;
        }
    }
    lines.len()
}

fn split_inline_comment(text: &str) -> (&str, Option<&str>) {
    match text.find('#') {
        Some(index) => (text[..index].trim_end(), Some(&text[index..])),
        None => (text, None),
    }
}

fn has_alias(lines: &[String], start: usize, end: usize, name: &str) -> bool {
    lines[start..end].iter().any(|line| {
        let trimmed = line.trim_start();
        trimmed.strip_prefix("- ").is_some_and(|rest| {
            let (value, _) = split_inline_comment(rest);
            value.trim() == name
        })
    })
}

fn render_lines(lines: Vec<String>, newline: &str, trailing_newline: bool) -> String {
    let mut rendered = lines.join(newline);
    if trailing_newline {
        rendered.push_str(newline);
    }
    rendered
}

fn add_free_models_aliases(text: &str) -> Option<String> {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    let service = lines.iter().position(|line| {
        line_indent(line) == 2
            && line
                .trim_start()
                .strip_prefix("proxy:")
                .is_some_and(|rest| {
                    rest.is_empty() || rest.starts_with(' ') || rest.starts_with('#')
                })
    })?;
    let service_end = block_end(&lines, service + 1, 2);
    let networks = (service + 1..service_end).find(|&index| {
        let line = lines[index].as_str();
        line_indent(line) == 4
            && line
                .trim_start()
                .strip_prefix("networks:")
                .is_some_and(|rest| {
                    let rest = rest.trim();
                    rest.is_empty() || rest.starts_with('#')
                })
    })?;
    let networks_end = block_end(&lines, networks + 1, 4);

    if FREE_MODELS_ALIASES
        .iter()
        .all(|name| has_alias(&lines, networks, networks_end, name))
    {
        return None;
    }

    let list_style = (networks + 1..networks_end).any(|index| {
        line_indent(&lines[index]) == 6 && lines[index].trim_start().starts_with("- ")
    });

    if list_style {
        let mut replacement = Vec::new();
        let mut found_isolated = false;
        for line in &lines[networks + 1..networks_end] {
            let trimmed = line.trim_start();
            if line_indent(line) == 6 && trimmed.starts_with("- ") {
                let (item, comment) = split_inline_comment(trimmed);
                let name = item.trim_start_matches("- ").trim();
                if name == "isolated_network" {
                    found_isolated = true;
                    let mut entry = "      isolated_network:".to_string();
                    if let Some(comment) = comment {
                        entry.push_str("  ");
                        entry.push_str(comment);
                    }
                    replacement.push(entry);
                    replacement.push("        aliases:".into());
                    replacement.push("          - opencode.ai".into());
                    replacement.push("          - models.opencode.ai".into());
                } else {
                    let mut entry = format!("      {name}: {{}}");
                    if let Some(comment) = comment {
                        entry.push_str("  ");
                        entry.push_str(comment);
                    }
                    replacement.push(entry);
                }
            } else {
                replacement.push(line.clone());
            }
        }
        if !found_isolated {
            replacement.push("      isolated_network:".into());
            replacement.push("        aliases:".into());
            replacement.push("          - opencode.ai".into());
            replacement.push("          - models.opencode.ai".into());
        }
        lines.splice(networks + 1..networks_end, replacement);
        return Some(render_lines(lines, newline, trailing_newline));
    }

    let isolated = (networks + 1..networks_end).find(|&index| {
        line_indent(&lines[index]) == 6
            && lines[index]
                .trim_start()
                .strip_prefix("isolated_network:")
                .is_some_and(|rest| {
                    let rest = rest.trim();
                    rest.is_empty() || rest.starts_with('#') || rest.starts_with("{}")
                })
    });
    let Some(isolated) = isolated else {
        let block = [
            "      isolated_network:",
            "        aliases:",
            "          - opencode.ai",
            "          - models.opencode.ai",
        ];
        lines.splice(
            networks_end..networks_end,
            block.iter().map(|line| (*line).to_string()),
        );
        return Some(render_lines(lines, newline, trailing_newline));
    };

    let isolated_line = lines[isolated].trim_start();
    let rest = isolated_line
        .strip_prefix("isolated_network:")
        .unwrap_or("");
    let (_, comment) = split_inline_comment(rest);
    if rest.trim_start().starts_with("{}") {
        let mut key = "      isolated_network:".to_string();
        if let Some(comment) = comment {
            key.push_str("  ");
            key.push_str(comment);
        }
        lines[isolated] = key;
        let block = [
            "        aliases:".to_string(),
            "          - opencode.ai".to_string(),
            "          - models.opencode.ai".to_string(),
        ];
        lines.splice(isolated + 1..isolated + 1, block);
        return Some(render_lines(lines, newline, trailing_newline));
    }

    let isolated_end = block_end(&lines, isolated + 1, 6);
    let aliases = (isolated + 1..isolated_end).find(|&index| {
        line_indent(&lines[index]) == 8
            && lines[index]
                .trim_start()
                .strip_prefix("aliases:")
                .is_some_and(|rest| {
                    let rest = rest.trim();
                    rest.is_empty() || rest.starts_with('#') || rest == "[]"
                })
    });
    if let Some(aliases) = aliases {
        let aliases_end = block_end(&lines, aliases + 1, 8);
        let missing: Vec<String> = FREE_MODELS_ALIASES
            .iter()
            .filter(|name| !has_alias(&lines, aliases, aliases_end, name))
            .map(|name| format!("          - {name}"))
            .collect();
        if missing.is_empty() {
            return None;
        }
        let aliases_trimmed = lines[aliases].trim_start();
        let aliases_rest = aliases_trimmed
            .strip_prefix("aliases:")
            .unwrap_or("")
            .trim();
        if aliases_rest.starts_with("[]") {
            lines[aliases] = "        aliases:".to_string();
        }
        let last_child = (aliases + 1..aliases_end)
            .rev()
            .find(|&index| !is_comment_or_blank(&lines[index]));
        let insert_at = last_child.map_or(aliases + 1, |index| index + 1);
        lines.splice(insert_at..insert_at, missing);
    } else {
        let block = [
            "        aliases:".to_string(),
            "          - opencode.ai".to_string(),
            "          - models.opencode.ai".to_string(),
        ];
        lines.splice(isolated + 1..isolated + 1, block);
    }
    Some(render_lines(lines, newline, trailing_newline))
}

const FREE_MODELS_STREAM_INNER: &str = r#"    # Бесплатные модели OpenCode обращаются к каталогу models.opencode.ai и API
    # opencode.ai по HTTPS. Контейнер opencode в изолированной сети не имеет своего
    # выхода в интернет, поэтому пропускаем TLS по SNI через proxy-контейнер:
    # сертификаты не подменяются, доступны только эти два домена.
    map $ssl_preread_server_name $opencode_upstream {
        opencode.ai opencode.ai:443;
        models.opencode.ai models.opencode.ai:443;
        default 127.0.0.1:9; # прочие SNI — отказ
    }

    server {
        listen 443;
        ssl_preread on;

        # Публичный resolver, а не Docker DNS 127.0.0.11: в isolated_network
        # имена opencode.ai/models.opencode.ai указывают на сам proxy-контейнер.
        resolver 1.1.1.1 8.8.8.8 valid=30s ipv6=off;
        resolver_timeout 5s;

        proxy_pass $opencode_upstream;
        proxy_connect_timeout 10s;
        proxy_timeout 1h;
    }"#;

fn free_models_stream_block(newline: &str) -> String {
    format!(
        "stream {{{newline}{}{newline}}}",
        FREE_MODELS_STREAM_INNER.replace('\n', newline)
    )
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in line.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && q == '"' {
                escaped = true;
                continue;
            }
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '#' => break,
            '"' | '\'' => quote = Some(ch),
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn find_top_level_stream_block(lines: &[String]) -> Option<(usize, usize)> {
    let mut depth = 0i32;
    for (index, line) in lines.iter().enumerate() {
        if depth == 0 {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("stream") {
                let starts_with_space = rest.chars().next().is_some_and(char::is_whitespace);
                if (rest.is_empty() || starts_with_space || rest.starts_with('{'))
                    && rest.trim_start().starts_with('{')
                {
                    let mut inner_depth = 0i32;
                    for (end, inner_line) in lines.iter().enumerate().skip(index) {
                        inner_depth += brace_delta(inner_line);
                        if inner_depth <= 0 {
                            return Some((index, end));
                        }
                    }
                    return Some((index, lines.len().saturating_sub(1)));
                }
            }
        }
        depth += brace_delta(line);
    }
    None
}

/// Добавляет в `nginx-proxy.conf` старый установкам блок `stream` с
/// паспроxy по SNI для бесплатных моделей OpenCode.
fn ensure_free_models_stream(root: &Path) -> Result<(), ConfigError> {
    let path = root.join("nginx-proxy.conf");
    let text = FileIo::read(&path)?;
    if let Some(patched) = add_free_models_stream(&text) {
        FileIo::write(&path, &patched)?;
    }
    Ok(())
}

fn add_free_models_stream(text: &str) -> Option<String> {
    if text.contains("models.opencode.ai") {
        return None;
    }
    if !text.contains("http") && !text.contains("events") {
        return None;
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    if let Some((_, close)) = find_top_level_stream_block(&lines) {
        if lines[close].trim() != "}" {
            return None;
        }
        let inner: Vec<String> = FREE_MODELS_STREAM_INNER
            .lines()
            .map(str::to_string)
            .collect();
        lines.splice(close..close, inner);
        return Some(render_lines(lines, newline, trailing_newline));
    }

    let mut rendered = text.to_string();
    if !rendered.is_empty() && !rendered.ends_with('\n') {
        rendered.push_str(newline);
    }
    if !rendered.is_empty() {
        rendered.push_str(newline);
    }
    rendered.push_str(&free_models_stream_block(newline));
    rendered.push_str(newline);
    Some(rendered)
}

fn ensure_env(root: &Path) -> Result<(), ConfigError> {
    let env = root.join(".env");
    if env.exists() {
        return Ok(());
    }
    let example = root.join(".env.example");
    if example.exists() {
        std::fs::copy(&example, &env)
            .map_err(|e| ConfigError::new(format!("Не удалось создать {}: {e}", env.display())))?;
    } else {
        FileIo::write(&env, "WORKSPACE=\n")?;
    }
    Ok(())
}

const WORKSPACE_KEY: &str = "WORKSPACE";
const LEGACY_DEFAULT_WORKSPACE: &str = "./workspace";
const OPENCODE_CONFIG_KEY: &str = "OPENCODE_CONFIG";
const OPENCODE_DATA_KEY: &str = "OPENCODE_DATA";

/// Layout of the managed docker project.
#[derive(Clone, Debug)]
pub struct ProjectLayout {
    root: PathBuf,
}

impl ProjectLayout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: normalize(&root.into()),
        }
    }

    /// Finds the managed project: `OCBOX_PROJECT`, then `./docker-opencode`,
    /// then the embedded copy in `~/.opencode-sandbox/docker-opencode`.
    pub fn resolve_project_dir() -> Result<Self, ConfigError> {
        if let Some(override_dir) = std::env::var_os("OCBOX_PROJECT") {
            let text = override_dir.to_string_lossy();
            if !text.trim().is_empty() {
                return Ok(Self::new(text.trim()));
            }
        }

        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let local = normalize(&cwd.join("docker-opencode"));
        if local.join("docker-compose.yml").is_file() {
            return Ok(Self::new(local));
        }
        unpack_embedded_project()
    }

    /// Creates missing template files and `.env`, then prepares the default
    /// workspace and opencode storage directories.
    pub fn ensure_ready(&self) -> Result<(), ConfigError> {
        std::fs::create_dir_all(&self.root).map_err(|e| {
            ConfigError::new(format!(
                "Не удалось подготовить каталог проекта {}: {e}",
                self.root.display()
            ))
        })?;
        ensure_templates(&self.root)?;
        ensure_env(&self.root)?;
        let env = self.env_file();
        self.prepare_default_workspace(&env)?;
        self.prepare_default_storage(&env)?;
        self.ensure_opencode_json()?;
        Ok(())
    }

    /// Creates `opencode.json` in the opencode config directory from the
    /// project template on first launch, and never overwrites existing config.
    fn ensure_opencode_json(&self) -> Result<(), ConfigError> {
        let target = self.opencode_json();
        if target.exists() {
            return Ok(());
        }
        let template = self.root.join("opencode.json");
        let bytes = if template.is_file() {
            std::fs::read(&template).map_err(|e| {
                ConfigError::new(format!(
                    "Не удалось прочитать шаблон {}: {e}",
                    template.display()
                ))
            })?
        } else {
            templates()
                .iter()
                .find(|item| item.name == "opencode.json")
                .map(|item| item.bytes.to_vec())
                .unwrap_or_default()
        };
        write_bytes(&target, &bytes)
    }

    /// Fills in the default workspace when `.env` has an empty or legacy value.
    fn prepare_default_workspace(&self, env: &Path) -> Result<(), ConfigError> {
        let workspace = default_workspace_dir();
        let text = FileIo::read(env)?;
        let mut document = EnvDocument::parse(&text);
        let raw = document
            .value(WORKSPACE_KEY)
            .unwrap_or("")
            .trim()
            .to_string();
        let use_default = raw.is_empty() || raw == LEGACY_DEFAULT_WORKSPACE;
        if use_default {
            document.set(WORKSPACE_KEY, workspace.to_string_lossy());
            FileIo::write(env, &document.render())?;
        }
        std::fs::create_dir_all(&workspace).map_err(|e| {
            ConfigError::new(format!("Не удалось создать {}: {e}", workspace.display()))
        })
    }

    /// Adds opencode config/data directories to `.env` when unset, and creates them.
    fn prepare_default_storage(&self, env: &Path) -> Result<(), ConfigError> {
        let text = FileIo::read(env)?;
        let mut document = EnvDocument::parse(&text);
        let mut changed = false;
        changed |= set_default(
            &mut document,
            OPENCODE_CONFIG_KEY,
            &default_opencode_config_dir(),
        );
        changed |= set_default(
            &mut document,
            OPENCODE_DATA_KEY,
            &default_opencode_data_dir(),
        );
        if changed {
            FileIo::write(env, &document.render())?;
        }
        for dir in [default_opencode_config_dir(), default_opencode_data_dir()] {
            std::fs::create_dir_all(&dir).map_err(|e| {
                ConfigError::new(format!("Не удалось создать {}: {e}", dir.display()))
            })?;
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn compose_file(&self) -> PathBuf {
        self.root.join("docker-compose.yml")
    }

    pub fn nginx_conf(&self) -> PathBuf {
        self.root.join("nginx-proxy.conf")
    }

    /// Host directory mounted as opencode config: `OPENCODE_CONFIG` from
    /// `.env`, or `~/.opencode-sandbox/opencode-config` by default.
    pub fn opencode_config_dir(&self) -> PathBuf {
        if let Ok(text) = FileIo::read(&self.env_file()) {
            let document = EnvDocument::parse(&text);
            let raw = document.value(OPENCODE_CONFIG_KEY).unwrap_or("");
            if let Some(path) = self.resolve_path_value(raw) {
                return path;
            }
        }
        default_opencode_config_dir()
    }

    pub fn opencode_json(&self) -> PathBuf {
        self.opencode_config_dir().join("opencode.json")
    }

    pub fn env_file(&self) -> PathBuf {
        self.root.join(".env")
    }

    pub fn env_example(&self) -> PathBuf {
        self.root.join(".env.example")
    }

    pub fn is_complete(&self) -> bool {
        self.missing_files().is_empty()
    }

    pub fn missing_files(&self) -> Vec<String> {
        let mut missing: Vec<String> = TEMPLATE_FILES
            .iter()
            .filter(|name| !self.root.join(name).is_file())
            .map(|name| (*name).to_string())
            .collect();
        if !self.env_file().is_file() {
            missing.push(".env".into());
        }
        missing
    }

    /// `~`-shortened path for the interface.
    pub fn display_path(&self) -> String {
        short_path(&self.root)
    }

    /// Expands `WORKSPACE` to a path on disk. Relative paths are resolved from
    /// the docker project root, exactly as docker compose understands them.
    pub fn resolve_workspace(&self, raw_value: &str) -> Option<PathBuf> {
        self.resolve_path_value(raw_value)
    }

    fn resolve_path_value(&self, raw_value: &str) -> Option<PathBuf> {
        let mut value = raw_value.trim();
        if value.is_empty() {
            return None;
        }
        let bytes = value.as_bytes();
        if bytes.len() >= 2 {
            let first = bytes[0];
            let last = bytes[bytes.len() - 1];
            if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
                value = &value[1..value.len() - 1];
            }
        }
        let path = Path::new(value);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        Some(normalize(&resolved))
    }
}

fn set_default(document: &mut EnvDocument, key: &str, value: &Path) -> bool {
    let empty = document.value(key).unwrap_or("").trim().is_empty();
    if empty {
        document.set(key, value.to_string_lossy());
    }
    empty
}

fn unpack_embedded_project() -> Result<ProjectLayout, ConfigError> {
    let home = home_dir().unwrap_or_else(|| PathBuf::from("."));
    let target = home.join(".opencode-sandbox").join("docker-opencode");
    let legacy = home.join(".ocbox").join("docker-opencode");
    unpack_embedded_project_into(&target, &legacy)
}

fn unpack_embedded_project_into(
    target: &Path,
    legacy: &Path,
) -> Result<ProjectLayout, ConfigError> {
    std::fs::create_dir_all(target).map_err(|e| {
        ConfigError::new(format!(
            "Не удалось развернуть встроенный проект в {}: {e}",
            target.display()
        ))
    })?;
    migrate_legacy_project(legacy, target)?;
    ensure_templates(target)?;
    ensure_env(target)?;
    Ok(ProjectLayout::new(target))
}

/// Moves files from the old `~/.ocbox/docker-opencode` into the new location.
/// Existing files in `target` win, so repeated runs never overwrite edits made
/// after the update. The old directory is removed once everything is copied.
fn migrate_legacy_project(legacy: &Path, target: &Path) -> Result<(), ConfigError> {
    if !legacy.is_dir() {
        return Ok(());
    }
    copy_missing_tree(legacy, target)?;
    if legacy != target {
        std::fs::remove_dir_all(legacy).map_err(|e| {
            ConfigError::new(format!(
                "Не удалось удалить старый каталог проекта {}: {e}",
                legacy.display()
            ))
        })?;
        if let Some(parent) = legacy.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
    Ok(())
}

fn copy_missing_tree(from: &Path, to: &Path) -> Result<(), ConfigError> {
    std::fs::create_dir_all(to)
        .map_err(|e| ConfigError::new(format!("Не удалось создать {}: {e}", to.display())))?;
    let entries = std::fs::read_dir(from)
        .map_err(|e| ConfigError::new(format!("Не удалось прочитать {}: {e}", from.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            ConfigError::new(format!("Не удалось прочитать {}: {e}", from.display()))
        })?;
        let source = entry.path();
        let destination = to.join(entry.file_name());
        let file_type = entry.file_type().map_err(|e| {
            ConfigError::new(format!("Не удалось прочитать {}: {e}", source.display()))
        })?;
        if file_type.is_dir() {
            copy_missing_tree(&source, &destination)?;
        } else if !destination.exists() {
            std::fs::copy(&source, &destination).map_err(|e| {
                ConfigError::new(format!(
                    "Не удалось перенести {} в {}: {e}",
                    source.display(),
                    destination.display()
                ))
            })?;
        }
    }
    Ok(())
}

fn write_template(path: &Path, template: &Template) -> Result<(), ConfigError> {
    write_bytes(path, template.bytes)?;
    if template.name.ends_with(".sh") {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(
                |e| {
                    ConfigError::new(format!(
                        "Не удалось сделать исполняемым {}: {e}",
                        path.display()
                    ))
                },
            )?;
        }
    }
    Ok(())
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ConfigError::new(format!("Не удалось создать {}: {e}", parent.display()))
        })?;
    }
    std::fs::write(path, bytes)
        .map_err(|e| ConfigError::new(format!("Не удалось записать {}: {e}", path.display())))
}

fn sandbox_data_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
}

/// Default workspace: `~/.opencode-sandbox/workspace`.
pub fn default_workspace_dir() -> PathBuf {
    sandbox_data_dir().join("workspace")
}

/// Default opencode config: `~/.opencode-sandbox/opencode-config`.
pub fn default_opencode_config_dir() -> PathBuf {
    sandbox_data_dir().join("opencode-config")
}

/// Default opencode data: `~/.opencode-sandbox/opencode-data`.
pub fn default_opencode_data_dir() -> PathBuf {
    sandbox_data_dir().join("opencode-data")
}

pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// `~`-shortened path for the interface.
pub fn short_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(home) = home_dir() {
        let home = home.to_string_lossy();
        if !home.is_empty()
            && let Some(rest) = text.strip_prefix(home.as_ref())
        {
            return format!("~{rest}");
        }
    }
    text.into_owned()
}

/// Lexically normalizes `.`/`..` without touching the filesystem.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_workspace_from_project_root() {
        let layout = ProjectLayout::new("/tmp/project");
        assert_eq!(
            layout.resolve_workspace("./workspace"),
            Some(PathBuf::from("/tmp/project/workspace"))
        );
        assert_eq!(
            layout.resolve_workspace("\"/tmp/My Projects\""),
            Some(PathBuf::from("/tmp/My Projects"))
        );
        assert_eq!(layout.resolve_workspace("   "), None);
    }

    #[test]
    fn display_path_shortens_home() {
        let Some(home) = home_dir() else { return };
        let layout = ProjectLayout::new(home.join("somewhere").join("docker-opencode"));
        assert!(layout.display_path().starts_with("~/somewhere/"));
    }

    #[test]
    fn templates_cover_every_expected_file() {
        let names: Vec<&str> = templates().iter().map(|template| template.name).collect();
        assert_eq!(names, TEMPLATE_FILES);
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "имена шаблонов не повторяются");
        assert!(
            templates()
                .iter()
                .all(|template| !template.bytes.is_empty())
        );
    }

    fn temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "ocbox-config-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn adds_free_models_env_to_old_compose_without_environment() {
        let old = "services:\n  opencode:\n    image: opencode-dev:latest\n    command: serve\n    volumes:\n      - \"./workspace:/workspace\"\n  proxy:\n    image: nginx:alpine\n";
        let patched = add_free_models_env(old).expect("старый compose должен обновиться");
        assert!(patched.contains("    environment:\n"));
        assert!(patched.contains(
            "      OPENCODE_DISABLE_FREE_MODELS: \"${OPENCODE_DISABLE_FREE_MODELS:-1}\""
        ));
        assert!(
            patched.find("environment:").unwrap() < patched.find("volumes:").unwrap(),
            "блок environment остаётся внутри opencode перед volumes"
        );
        assert!(patched.contains("  proxy:\n    image: nginx:alpine"));
        assert_eq!(
            add_free_models_env(&patched),
            None,
            "повторно не дублируется"
        );
    }

    #[test]
    fn adds_free_models_env_to_existing_environment_mapping() {
        let old = "services:\n  opencode:\n    image: opencode-dev:latest\n    environment:\n      FOO: bar\n    volumes:\n      - \"./workspace:/workspace\"\n";
        let patched = add_free_models_env(old).unwrap();
        assert!(patched.contains("      FOO: bar\n"));
        assert!(patched.contains(
            "      FOO: bar\n      OPENCODE_DISABLE_FREE_MODELS: \"${OPENCODE_DISABLE_FREE_MODELS:-1}\"\n    volumes:"
        ));
    }

    #[test]
    fn adds_free_models_env_to_existing_environment_list() {
        let old = "services:\n  opencode:\n    image: opencode-dev:latest\n    environment:\n      - FOO=bar\n    volumes:\n      - \"./workspace:/workspace\"\n";
        let patched = add_free_models_env(old).unwrap();
        assert!(patched.contains(
            "      - FOO=bar\n      - OPENCODE_DISABLE_FREE_MODELS=${OPENCODE_DISABLE_FREE_MODELS:-1}\n    volumes:"
        ));
    }

    #[test]
    fn free_models_env_patch_keeps_custom_compose_untouched() {
        assert_eq!(add_free_models_env("custom compose\n"), None);
        let custom = "services:\n  other:\n    image: nginx\n";
        assert_eq!(add_free_models_env(custom), None);
    }

    #[test]
    fn adds_free_models_aliases_to_list_style_proxy_networks() {
        let old = "services:\n  opencode:\n    image: opencode-dev:latest\n  proxy:\n    image: nginx:alpine\n    networks:\n      - isolated_network  # Для связи с opencode\n      - host_network      # Для доступа к хосту\n";
        let patched = add_free_models_aliases(old).unwrap();
        assert!(patched.contains(
            "      isolated_network:  # Для связи с opencode\n        aliases:\n          - opencode.ai\n          - models.opencode.ai\n"
        ));
        assert!(patched.contains("      host_network: {}  # Для доступа к хосту\n"));
        assert_eq!(
            add_free_models_aliases(&patched),
            None,
            "повторно не дублируется"
        );
    }

    #[test]
    fn adds_free_models_aliases_to_mapping_networks() {
        let old = "services:\n  proxy:\n    image: nginx:alpine\n    networks:\n      isolated_network:\n        aliases:\n          - local.test\n      host_network: {}\n";
        let patched = add_free_models_aliases(old).unwrap();
        assert!(patched.contains(
            "        aliases:\n          - local.test\n          - opencode.ai\n          - models.opencode.ai\n"
        ));
        assert!(patched.contains("      host_network: {}\n"));
        assert_eq!(add_free_models_aliases(&patched), None);
    }

    #[test]
    fn adds_free_models_aliases_to_empty_mapping() {
        let old = "services:\n  proxy:\n    image: nginx:alpine\n    networks:\n      isolated_network: {}\n";
        let patched = add_free_models_aliases(old).unwrap();
        assert!(patched.contains(
            "      isolated_network:\n        aliases:\n          - opencode.ai\n          - models.opencode.ai\n"
        ));
    }

    #[test]
    fn compose_template_has_free_models_aliases() {
        let text = include_str!("../../../docker-opencode/docker-compose.yml");
        assert!(text.contains("- opencode.ai"));
        assert!(text.contains("- models.opencode.ai"));
        assert_eq!(add_free_models_aliases(text), None);
    }

    #[test]
    fn adds_free_models_stream_to_old_nginx_config() {
        let old = "events {\n    worker_connections 1024;\n}\n\nhttp {\n    server {\n    }\n}\n";
        let patched = add_free_models_stream(old).unwrap();
        assert!(patched.contains("stream {\n"));
        assert!(patched.contains("ssl_preread on;"));
        assert!(patched.contains("models.opencode.ai models.opencode.ai:443;"));
        assert!(patched.contains("http {"));
        assert_eq!(
            add_free_models_stream(&patched),
            None,
            "повторно не дублируется"
        );
    }

    #[test]
    fn adds_free_models_stream_inside_existing_stream_block() {
        let old =
            "events {\n}\n\nstream {\n    server {\n        listen 12345;\n    }\n}\n\nhttp {\n}\n";
        let patched = add_free_models_stream(old).unwrap();
        assert_eq!(patched.matches("\nstream {").count(), 1);
        assert_eq!(patched.matches("map $ssl_preread_server_name").count(), 1);
        assert!(patched.contains("listen 12345;"));
        assert!(patched.contains("models.opencode.ai models.opencode.ai:443;"));
        assert!(patched.contains("http {\n}\n"));
    }

    #[test]
    fn nginx_template_has_free_models_stream() {
        let text = include_str!("../../../docker-opencode/nginx-proxy.conf");
        assert!(text.contains("listen 443;"));
        assert!(text.contains("models.opencode.ai models.opencode.ai:443;"));
        assert_eq!(add_free_models_stream(text), None);
    }

    #[test]
    fn ensure_ready_upgrades_free_models_proxy_route() {
        let dir = temp_dir("free-models-route");
        let layout = ProjectLayout::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            layout.env_file(),
            format!(
                "WORKSPACE={}\nOPENCODE_CONFIG={}\nOPENCODE_DATA={}\n",
                dir.join("workspace").display(),
                dir.join("config").display(),
                dir.join("data").display(),
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("docker-compose.yml"),
            "services:\n  opencode:\n    image: opencode-dev:latest\n  proxy:\n    image: nginx:alpine\n    networks:\n      - isolated_network\n      - host_network\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("nginx-proxy.conf"),
            "events {\n    worker_connections 1024;\n}\n\nhttp {\n}\n",
        )
        .unwrap();

        layout.ensure_ready().unwrap();
        let compose = FileIo::read(&dir.join("docker-compose.yml")).unwrap();
        assert!(compose.contains("OPENCODE_DISABLE_FREE_MODELS"));
        assert!(compose.contains("- opencode.ai"));
        assert!(compose.contains("- models.opencode.ai"));
        let nginx = FileIo::read(&dir.join("nginx-proxy.conf")).unwrap();
        assert!(nginx.contains("stream {"));
        assert!(nginx.contains("ssl_preread on;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_ready_upgrades_compose_from_previous_version() {
        let dir = temp_dir("compose-upgrade");
        let layout = ProjectLayout::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            layout.env_file(),
            format!(
                "WORKSPACE={}\nOPENCODE_CONFIG={}\nOPENCODE_DATA={}\n",
                dir.join("workspace").display(),
                dir.join("config").display(),
                dir.join("data").display(),
            ),
        )
        .unwrap();
        let old = "services:\n  opencode:\n    image: opencode-dev:latest\n    command: serve --hostname 0.0.0.0 --port 4096\n    volumes:\n      - \"./workspace:/workspace\"\n";
        std::fs::write(dir.join("docker-compose.yml"), old).unwrap();

        layout.ensure_ready().unwrap();
        let text = FileIo::read(&dir.join("docker-compose.yml")).unwrap();
        assert!(
            text.contains("OPENCODE_DISABLE_FREE_MODELS: \"${OPENCODE_DISABLE_FREE_MODELS:-1}\"")
        );
        assert!(
            text.contains("- \"./workspace:/workspace\""),
            "правки сохраняются"
        );
        layout.ensure_ready().unwrap();
        let text = FileIo::read(&dir.join("docker-compose.yml")).unwrap();
        assert_eq!(
            text.lines()
                .filter(|line| {
                    line.contains("OPENCODE_DISABLE_FREE_MODELS:")
                        || line.contains("- OPENCODE_DISABLE_FREE_MODELS=")
                })
                .count(),
            1,
            "повторный запуск не добавляет дублей"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unpack_migrates_legacy_project_files() {
        let base = temp_dir("migrate");
        let legacy = base.join(".ocbox").join("docker-opencode");
        let target = base.join(".opencode-sandbox").join("docker-opencode");
        std::fs::create_dir_all(legacy.join("workspace")).unwrap();
        std::fs::write(legacy.join("docker-compose.yml"), "custom compose\n").unwrap();
        std::fs::write(legacy.join(".env"), "WORKSPACE=/custom\n").unwrap();
        std::fs::write(legacy.join("update-opencode.sh"), "#!/bin/sh\n").unwrap();
        std::fs::write(legacy.join("workspace").join("notes.txt"), "hello\n").unwrap();

        let layout = unpack_embedded_project_into(&target, &legacy).unwrap();

        assert_eq!(layout.root(), target.as_path());
        assert_eq!(
            FileIo::read(&target.join("docker-compose.yml")).unwrap(),
            "custom compose\n",
            "отредактированный compose сохраняется"
        );
        assert_eq!(
            FileIo::read(&target.join(".env")).unwrap(),
            "WORKSPACE=/custom\n",
            "существующий .env не перезаписывается"
        );
        assert_eq!(
            FileIo::read(&target.join("workspace").join("notes.txt")).unwrap(),
            "hello\n",
            "файлы вложенных каталогов переносятся"
        );
        assert!(
            target.join("Dockerfile").is_file(),
            "недостающие шаблоны создаются"
        );
        assert!(target.join("nginx-proxy.conf").is_file());
        assert!(!legacy.exists(), "старый каталог удаляется после переноса");
        assert!(
            !base.join(".ocbox").exists(),
            "пустой ~/.ocbox тоже убирается"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn unpack_keeps_existing_target_files_when_migrating() {
        let base = temp_dir("migrate-existing");
        let legacy = base.join(".ocbox").join("docker-opencode");
        let target = base.join(".opencode-sandbox").join("docker-opencode");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(legacy.join("nginx-proxy.conf"), "old legacy nginx\n").unwrap();
        std::fs::write(legacy.join(".env"), "WORKSPACE=/legacy\n").unwrap();
        std::fs::write(target.join("nginx-proxy.conf"), "new target nginx\n").unwrap();

        unpack_embedded_project_into(&target, &legacy).unwrap();

        assert_eq!(
            FileIo::read(&target.join("nginx-proxy.conf")).unwrap(),
            "new target nginx\n",
            "файл в новом каталоге имеет приоритет"
        );
        assert_eq!(
            FileIo::read(&target.join(".env")).unwrap(),
            "WORKSPACE=/legacy\n",
            "недостающий в новом каталоге файл переносится из старого"
        );
        assert!(!legacy.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ensure_ready_restores_missing_dockerfile() {
        let dir = std::env::temp_dir().join(format!(
            "ocbox-config-dockerfile-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let layout = ProjectLayout::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            layout.env_file(),
            format!(
                "WORKSPACE={}\nOPENCODE_CONFIG={}\nOPENCODE_DATA={}\n",
                dir.join("workspace").display(),
                dir.join("config").display(),
                dir.join("data").display(),
            ),
        )
        .unwrap();

        layout.ensure_ready().unwrap();
        let dockerfile = dir.join("Dockerfile");
        assert_eq!(
            FileIo::read(&dockerfile).unwrap(),
            include_str!("../../../docker-opencode/Dockerfile"),
            "Dockerfile разворачивается из шаблона"
        );
        assert!(dir.join(".dockerignore").is_file());
        for script in ["update-opencode.sh", "migrate-storage.sh"] {
            let path = dir.join(script);
            assert_eq!(
                FileIo::read(&path).unwrap(),
                std::fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../..")
                        .join("docker-opencode")
                        .join(script)
                )
                .unwrap(),
                "{script} разворачивается из шаблона"
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                assert_eq!(mode & 0o111, 0o111, "{script} должен быть исполняемым");
            }
        }

        // Имитируем обновление со старой версии, где Dockerfile не был встроен.
        std::fs::remove_file(&dockerfile).unwrap();
        layout.ensure_ready().unwrap();
        assert_eq!(
            FileIo::read(&dockerfile).unwrap(),
            include_str!("../../../docker-opencode/Dockerfile"),
            "недостающий Dockerfile досоздаётся при следующем запуске"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_ready_seeds_opencode_json_once() {
        let dir = std::env::temp_dir().join(format!(
            "ocbox-config-seed-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let layout = ProjectLayout::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        let config_dir = dir.join("custom-config");
        std::fs::write(
            layout.env_file(),
            format!(
                "WORKSPACE={}\nOPENCODE_CONFIG={}\nOPENCODE_DATA={}\n",
                dir.join("workspace").display(),
                config_dir.display(),
                dir.join("data").display(),
            ),
        )
        .unwrap();

        layout.ensure_ready().unwrap();
        assert_eq!(layout.opencode_json(), config_dir.join("opencode.json"));
        let seeded = FileIo::read(&layout.opencode_json()).unwrap();
        assert_eq!(
            seeded,
            include_str!("../../../docker-opencode/opencode.json"),
            "конфиг создаётся из шаблона"
        );

        std::fs::write(layout.opencode_json(), "{\"custom\": true}\n").unwrap();
        layout.ensure_ready().unwrap();
        assert_eq!(
            FileIo::read(&layout.opencode_json()).unwrap(),
            "{\"custom\": true}\n",
            "существующий конфиг не перезаписывается"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
