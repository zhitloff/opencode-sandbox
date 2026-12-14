//! «Окружение» page state: system facts and installed tools inside the
//! opencode container, read from a background task.

use ocbox_core::{DockerService, HostInfo, SystemInfo, SystemReport};

use super::State;

#[derive(Default)]
pub struct EnvironmentPage {
    pub host: HostInfo,
    pub report: Option<SystemReport>,
    pub loading: bool,
    pub error: Option<String>,
}

impl EnvironmentPage {
    pub fn apply(&mut self, info: SystemInfo) {
        self.host = info.host;
        self.report = info.report;
        self.error = info.error;
        self.loading = false;
    }

    pub fn report_text(&self) -> String {
        SystemInfo {
            host: self.host.clone(),
            report: self.report.clone(),
            error: self.error.clone(),
        }
        .to_text()
    }
}

impl State {
    /// Запрашивает сведения о системе внутри контейнера в фоновой задаче.
    pub fn refresh_environment(&mut self) {
        if self.environment.loading {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(layout) = self.layout.clone() else {
            self.environment.error = Some("Каталог проекта не найден".into());
            return;
        };
        self.environment.loading = true;
        self.environment.error = None;
        self.log_info("Чтение окружения контейнера opencode");
        let task = rune::task::spawn("ocbox system info", move || {
            let info = DockerService::new(layout).system_info();
            handle.update(move |state, tx| {
                state.apply_system_info(info);
                tx.instant();
            });
        });
        if task.is_err() {
            self.environment.loading = false;
            self.environment.error = Some("Не удалось запустить фоновую задачу".into());
        }
    }

    fn apply_system_info(&mut self, info: SystemInfo) {
        let tools = info.report.as_ref().map(SystemReport::installed_count);
        let error = info.error.clone();
        self.environment.apply(info);
        match (error, tools) {
            (None, Some(tools)) => {
                self.log_info(format!(
                    "Окружение контейнера прочитано: инструментов — {tools}"
                ));
            }
            (Some(error), _) => {
                self.log_error(format!("Окружение контейнера: {error}"));
            }
            (None, None) => {}
        }
    }
}
