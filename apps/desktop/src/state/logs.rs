//! Logs page: application journal and container log tabs.

use std::path::PathBuf;

use ocbox_core::short_path;
use rune::TextEdit;

use super::form_text;

// ----------------------------------------------------------------------- logs

/// Вкладки раздела «Логи»: журнал приложения и логи контейнеров.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogsTab {
    #[default]
    Application,
    Opencode,
    Nginx,
}

impl LogsTab {
    pub fn label(self) -> &'static str {
        match self {
            LogsTab::Application => "Логи приложения",
            LogsTab::Opencode => "Логи opencode",
            LogsTab::Nginx => "Логи nginx",
        }
    }

    /// Имя сервиса в docker compose для вкладок контейнеров.
    pub fn service(self) -> Option<&'static str> {
        match self {
            LogsTab::Application => None,
            LogsTab::Opencode => Some("opencode"),
            LogsTab::Nginx => Some("proxy"),
        }
    }
}

/// Логи одного контейнера на странице «Логи».
pub struct ContainerLogs {
    pub edit: TextEdit,
    pub loading: bool,
    pub error: Option<String>,
}

impl Default for ContainerLogs {
    fn default() -> Self {
        Self {
            edit: form_text(""),
            loading: false,
            error: None,
        }
    }
}

/// Страница логов: путь к журналу приложения, последние записи и логи сервисов.
pub struct LogsPage {
    pub path: PathBuf,
    pub tab: LogsTab,
    pub edit: TextEdit,
    pub error: Option<String>,
    pub opencode: ContainerLogs,
    pub nginx: ContainerLogs,
}

impl LogsPage {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            tab: LogsTab::Application,
            edit: form_text(""),
            error: None,
            opencode: ContainerLogs::default(),
            nginx: ContainerLogs::default(),
        }
    }

    pub fn display_path(&self) -> String {
        short_path(&self.path)
    }

    pub fn container(&self, tab: LogsTab) -> Option<&ContainerLogs> {
        match tab {
            LogsTab::Application => None,
            LogsTab::Opencode => Some(&self.opencode),
            LogsTab::Nginx => Some(&self.nginx),
        }
    }

    pub fn container_mut(&mut self, tab: LogsTab) -> Option<&mut ContainerLogs> {
        match tab {
            LogsTab::Application => None,
            LogsTab::Opencode => Some(&mut self.opencode),
            LogsTab::Nginx => Some(&mut self.nginx),
        }
    }
}
