//! Platform-independent core for OpenCode Sandbox: project layout, config
//! documents, nginx, opencode.json and docker compose.

pub mod config;
pub mod docker;
pub mod env;
pub mod logging;
pub mod models;
pub mod nginx;
pub mod opencode;
pub mod settings;
pub mod system;
pub mod ui;

pub use config::{
    ConfigError, FileIo, ProjectLayout, default_opencode_config_dir, default_opencode_data_dir,
    default_workspace_dir, short_path,
};
pub use docker::{
    CommandResult, ContainerStatus, DockerService, EnvironmentState, LogParser, LogStream,
    ProgressSink, PsResult,
};
pub use env::{EnvDocument, EnvEntry};
pub use logging::{AppLog, MAX_LOG_BYTES, default_log_dir, default_log_file};
pub use models::{DEFAULT_ENDPOINT, container_url, models_url, parse_models};
pub use nginx::{Directive, LocationVm, NginxDocument, NginxParseException, ServerVm};
pub use opencode::{Model, OpencodeDocument, PROVIDER_PACKAGES, Permission, Provider};
pub use settings::{AppSettings, default_settings_path};
pub use system::{
    HostInfo, InstalledTool, SYSTEM_SCRIPT, SystemInfo, SystemReport, parse_system_report,
};
pub use ui::{UI_BASE_URL, ui_url};
