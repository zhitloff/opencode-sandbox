//! Docker page state and available compose actions.

use ocbox_core::{ContainerStatus, PsResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockerAction {
    Up,
    Down,
    RestartAll,
    RestartOpencode,
    RecreateOpencode,
    RestartProxy,
    CheckCompose,
    CheckNginx,
    Build,
    Logs,
    Password,
}

impl DockerAction {
    pub fn label(self) -> &'static str {
        match self {
            DockerAction::Up => "Запуск",
            DockerAction::Down => "Остановка",
            DockerAction::RestartAll => "Перезапуск",
            DockerAction::RestartOpencode => "Перезапуск opencode",
            DockerAction::RecreateOpencode => "Пересоздание opencode",
            DockerAction::RestartProxy => "Перезапуск proxy",
            DockerAction::CheckCompose => "Проверка compose",
            DockerAction::CheckNginx => "Проверка nginx -t",
            DockerAction::Build => "Сборка образа",
            DockerAction::Logs => "Чтение логов",
            DockerAction::Password => "Поиск пароля",
        }
    }
}

// --------------------------------------------------------------------- docker

#[derive(Default)]
pub struct DockerPage {
    pub containers: Vec<ContainerStatus>,
    pub error: Option<String>,
    pub loading: bool,
    pub busy: Option<String>,
    pub result: Option<(String, bool)>,
    pub logs: String,
    pub logs_visible: bool,
    pub password: Option<String>,
}

impl DockerPage {
    pub fn apply(&mut self, result: PsResult) {
        self.error = result.error;
        if self.error.is_none() {
            self.containers = result.containers;
        }
    }

    pub fn environment(&self) -> ocbox_core::EnvironmentState {
        ocbox_core::EnvironmentState::of(&self.containers)
    }

    pub fn state_label(&self) -> &'static str {
        let state = self.environment();
        if state.all_running {
            "Работает"
        } else if state.any_running {
            "Частично запущено"
        } else if self.error.is_some() {
            "Docker недоступен"
        } else {
            "Остановлено"
        }
    }
}
