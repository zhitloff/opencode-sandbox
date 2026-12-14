//! Where the managed docker project lives and how its files are created.
//!
//! By default the app uses `docker-opencode/` next to the working directory.
//! If it is absent (a packaged build), the embedded templates are unpacked to
//! `~/.ocbox/docker-opencode`, so the app is self-contained.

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

/// Files the app expects in the managed project (relative to its root).
pub const TEMPLATE_FILES: &[&str] = &[
    "docker-compose.yml",
    "Dockerfile",
    ".dockerignore",
    "nginx-proxy.conf",
    "opencode.json",
    ".env.example",
    "README.md",
    "opencode.md",
    "update-opencode.sh",
    "migrate-storage.sh",
    "workspace/README.md",
];

struct Template {
    name: &'static str,
    bytes: &'static [u8],
}

fn templates() -> &'static [Template] {
    &[
        Template {
            name: "docker-compose.yml",
            bytes: include_bytes!("../../../docker-opencode/docker-compose.yml"),
        },
        Template {
            name: "Dockerfile",
            bytes: include_bytes!("../../../docker-opencode/Dockerfile"),
        },
        Template {
            name: ".dockerignore",
            bytes: include_bytes!("../../../docker-opencode/.dockerignore"),
        },
        Template {
            name: "nginx-proxy.conf",
            bytes: include_bytes!("../../../docker-opencode/nginx-proxy.conf"),
        },
        Template {
            name: "opencode.json",
            bytes: include_bytes!("../../../docker-opencode/opencode.json"),
        },
        Template {
            name: ".env.example",
            bytes: include_bytes!("../../../docker-opencode/.env.example"),
        },
        Template {
            name: "README.md",
            bytes: include_bytes!("../../../docker-opencode/README.md"),
        },
        Template {
            name: "opencode.md",
            bytes: include_bytes!("../../../docker-opencode/opencode.md"),
        },
        Template {
            name: "update-opencode.sh",
            bytes: include_bytes!("../../../docker-opencode/update-opencode.sh"),
        },
        Template {
            name: "migrate-storage.sh",
            bytes: include_bytes!("../../../docker-opencode/migrate-storage.sh"),
        },
        Template {
            name: "workspace/README.md",
            bytes: include_bytes!("../../../docker-opencode/workspace/README.md"),
        },
    ]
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
    /// then the embedded copy in `~/.ocbox/docker-opencode`.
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
        for template in templates() {
            let target = self.root.join(template.name);
            if !target.exists() {
                write_template(&target, template)?;
            }
        }
        let env = self.env_file();
        if !env.exists() {
            if self.env_example().exists() {
                std::fs::copy(self.env_example(), &env).map_err(|e| {
                    ConfigError::new(format!("Не удалось создать {}: {e}", env.display()))
                })?;
            } else {
                FileIo::write(&env, "WORKSPACE=\n")?;
            }
        }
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

    pub fn readme(&self) -> PathBuf {
        self.root.join("README.md")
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
        let text = self.root.to_string_lossy();
        if let Some(home) = home_dir() {
            let home = home.to_string_lossy();
            if !home.is_empty() {
                if let Some(rest) = text.strip_prefix(home.as_ref()) {
                    return format!("~{rest}");
                }
            }
        }
        text.into_owned()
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
    let target = home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".ocbox")
        .join("docker-opencode");
    std::fs::create_dir_all(&target).map_err(|e| {
        ConfigError::new(format!(
            "Не удалось развернуть встроенный проект в {}: {e}",
            target.display()
        ))
    })?;
    for template in templates() {
        let file = target.join(template.name);
        if !file.exists() {
            write_template(&file, template)?;
        }
    }
    let env = target.join(".env");
    let example = target.join(".env.example");
    if !env.exists() && example.exists() {
        std::fs::copy(&example, &env)
            .map_err(|e| ConfigError::new(format!("Не удалось создать {}: {e}", env.display())))?;
    }
    Ok(ProjectLayout::new(target))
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

/// Default workspace: `~/.opencode-sandbox/workspace`.
pub fn default_workspace_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
        .join("workspace")
}

/// Default opencode config: `~/.opencode-sandbox/opencode-config`.
pub fn default_opencode_config_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
        .join("opencode-config")
}

/// Default opencode data: `~/.opencode-sandbox/opencode-data`.
pub fn default_opencode_data_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
        .join("opencode-data")
}

pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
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
