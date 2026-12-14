//! Logs page: application journal and container log tabs.

use std::path::PathBuf;

use ocbox_core::{CommandResult, DockerService, short_path};
use rune::TextEdit;

use super::{State, form_text};

/// Сколько последних байт журнала показывать на странице логов.
const LOG_VIEW_BYTES: usize = 256 * 1024;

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

impl State {
    pub fn refresh_logs_tab(&mut self, tab: LogsTab) {
        match tab {
            LogsTab::Application => self.refresh_logs(),
            LogsTab::Opencode | LogsTab::Nginx => self.refresh_container_logs(tab),
        }
    }

    /// Заново читает хвост журнала приложения для страницы «Логи».
    pub fn refresh_logs(&mut self) {
        match self.app_log().read_tail(LOG_VIEW_BYTES) {
            Ok(text) => {
                self.logs.edit = form_text(&text);
                self.logs.error = None;
            }
            Err(error) => {
                self.logs.error = Some(error.to_string());
            }
        }
    }

    /// Запрашивает последние строки логов контейнера в фоновой задаче.
    fn refresh_container_logs(&mut self, tab: LogsTab) {
        let Some(service) = tab.service() else {
            return;
        };
        if self.logs.container(tab).is_some_and(|slot| slot.loading) {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(layout) = self.layout.clone() else {
            if let Some(slot) = self.logs.container_mut(tab) {
                slot.error = Some("Каталог проекта не найден".into());
            }
            return;
        };
        if let Some(slot) = self.logs.container_mut(tab) {
            slot.loading = true;
            slot.error = None;
        }
        let label = tab.label();
        self.log_info(format!("Чтение: {label}"));
        let task = rune::task::spawn("ocbox container logs", move || {
            let result = DockerService::new(layout).logs_service(service, 400);
            handle.update(move |state, tx| {
                state.apply_container_logs(tab, result);
                tx.instant();
            });
        });
        if task.is_err()
            && let Some(slot) = self.logs.container_mut(tab)
        {
            slot.loading = false;
            slot.error = Some("Не удалось запустить фоновую задачу".into());
        }
    }

    fn apply_container_logs(&mut self, tab: LogsTab, result: CommandResult) {
        let label = tab.label();
        let ok = result.ok();
        let output = result.output.trim().to_string();
        let exit_code = result.exit_code;
        let lines = output.lines().count();
        if let Some(slot) = self.logs.container_mut(tab) {
            slot.loading = false;
            if ok {
                slot.edit = form_text(&output);
                slot.error = None;
            } else {
                slot.error = Some(if output.is_empty() {
                    format!("{label}: код {exit_code}")
                } else {
                    output.clone()
                });
            }
        }
        if ok {
            self.log_info(format!("{label}: получено строк — {lines}"));
        } else {
            let detail = if output.is_empty() {
                format!("код {exit_code}")
            } else {
                output
            };
            self.log_error(format!("{label}: ошибка — {detail}"));
        }
    }
}
