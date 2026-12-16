//! Docker page state and available compose actions.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ocbox_core::{AppLog, ContainerStatus, DockerService, ProgressSink, PsResult};
use rune::Tx;

use super::{LogsTab, Section, State};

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
    /// Последняя строка прогресса текущей docker-команды.
    pub progress: Option<String>,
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

impl State {
    /// Применяет результат `docker compose ps` и пишет в журнал только смену
    /// состояния, чтобы опрос раз в три секунды не засорял лог.
    fn apply_ps(&mut self, result: PsResult) {
        let previous_error = self.docker.error.clone();
        let previous_containers = self.docker.containers.clone();
        self.docker.apply(result);
        if self.docker.error != previous_error {
            match &self.docker.error {
                Some(error) => self.log_warn(format!("Docker недоступен: {error}")),
                None => self.log_info("Docker снова доступен"),
            }
        } else if self.docker.error.is_none() && self.docker.containers != previous_containers {
            self.log_info(format!("Docker: {}", self.containers_summary()));
        }
    }

    fn containers_summary(&self) -> String {
        if self.docker.containers.is_empty() {
            return "контейнеры не созданы".into();
        }
        self.docker
            .containers
            .iter()
            .map(|container| {
                let name = if container.service.is_empty() {
                    &container.name
                } else {
                    &container.service
                };
                format!("{name}={}", container.state)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn start_background(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.refresh_ps();

        let Some(layout) = self.layout.clone() else {
            return;
        };
        // Poll the compose state every three seconds; the UI only commits when
        // something actually changed.
        rune::task::spawn("ocbox docker poll", move || {
            loop {
                std::thread::sleep(Duration::from_secs(3));
                let result = DockerService::new(layout.clone()).ps();
                handle.update_if(move |state, tx| {
                    let changed = state.docker.containers != result.containers
                        || state.docker.error != result.error;
                    if changed {
                        state.apply_ps(result);
                        tx.instant();
                    }
                    changed
                });
            }
        })
        .ok();
    }

    pub fn refresh_ps(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(layout) = self.layout.clone() else {
            return;
        };
        self.docker.loading = true;
        rune::task::spawn("ocbox docker ps", move || {
            let result = DockerService::new(layout).ps();
            handle.update(move |state, tx| {
                state.docker.loading = false;
                state.apply_ps(result);
                tx.instant();
            });
        })
        .ok();
    }

    /// Открывает web-UI opencode в браузере.
    ///
    /// Пароль всегда берётся из свежих логов контейнеров: при старте opencode
    /// генерирует новый пароль, поэтому кэшированный мог устареть (например,
    /// после перезапуска контейнера вне приложения). Пока пароль не появился в
    /// логах, задача несколько раз повторяет чтение — при первом запуске
    /// контейнер успевает напечатать пароль не мгновенно. Ссылка несёт
    /// `auth_token`, и opencode входит сразу, минуя экран подключения. Без
    /// пароля открывается обычная страница входа.
    pub fn open_ui(&mut self, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            let url = ocbox_core::ui_url(self.docker.password.as_deref());
            let _ = tx.open_url(&url);
            return;
        };
        let Some(layout) = self.layout.clone() else {
            let url = ocbox_core::ui_url(self.docker.password.as_deref());
            let _ = tx.open_url(&url);
            return;
        };
        let cached = self.docker.password.clone();

        self.log_info("Поиск пароля UI и открытие в браузере");
        self.set_toast("Ищу пароль и открываю UI…", true);
        let task = rune::task::spawn("ocbox open ui", move || {
            let service = DockerService::new(layout);
            let mut found = None;
            for attempt in 0..15 {
                let result = service.logs_both(500);
                if let Some(password) = ocbox_core::LogParser::find_password(&result.output) {
                    found = Some(password);
                    break;
                }
                if attempt < 14 {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            handle.update(move |state, tx| {
                let from_logs = found.is_some();
                if let Some(password) = found {
                    state.docker.password = Some(password);
                    state.log_info("Пароль UI найден в логах контейнеров");
                } else if cached.is_some() && state.docker.password.is_none() {
                    state.docker.password = cached;
                }
                let url = ocbox_core::ui_url(state.docker.password.as_deref());
                let auto = state.docker.password.is_some();
                match tx.open_url(&url) {
                    Ok(()) => {
                        state.set_toast(
                            if auto {
                                "UI открыт с автовходом"
                            } else {
                                "UI открыт — введите пароль вручную"
                            },
                            true,
                        );
                        if from_logs || auto {
                            state.log_info("Открыт UI opencode с автовходом");
                        }
                    }
                    Err(error) => {
                        state.log_error(format!("Не удалось открыть UI: {error}"));
                        state.set_toast(format!("Не удалось открыть браузер: {error}"), false);
                    }
                }
                tx.instant();
            });
        });
        if task.is_err() {
            let url = ocbox_core::ui_url(self.docker.password.as_deref());
            let _ = tx.open_url(&url);
            self.set_toast("Не удалось запустить открытие UI", false);
        }
    }

    pub fn start_action(&mut self, action: DockerAction) {
        if self.docker.busy.is_some() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            self.set_toast("Фоновые задачи ещё не готовы", false);
            return;
        };
        let Some(layout) = self.layout.clone() else {
            self.set_toast("Каталог проекта не найден", false);
            return;
        };

        self.docker.busy = Some(action.label().to_string());
        self.docker.progress = None;
        self.docker.result = None;
        // Пароль opencode печатается в логах при старте: после перезапуска
        // старый пароль может быть уже недействителен.
        if matches!(
            action,
            DockerAction::Up
                | DockerAction::Down
                | DockerAction::RestartAll
                | DockerAction::RestartOpencode
                | DockerAction::RecreateOpencode
        ) {
            self.docker.password = None;
        }
        let label = action.label();
        let slow = matches!(
            action,
            DockerAction::Up
                | DockerAction::RestartAll
                | DockerAction::RestartOpencode
                | DockerAction::RecreateOpencode
                | DockerAction::Build
        );
        self.log_info(format!(
            "Docker: {label} — запуск{}",
            if slow {
                " (сборка и загрузка образов могут занять несколько минут)"
            } else {
                ""
            }
        ));
        let log_path = self.logs.path.clone();
        let progress_handle = handle.clone();
        rune::task::spawn("ocbox docker action", move || {
            let app_log = AppLog::new(log_path);
            let last_ui_update = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
            let progress_log = app_log.clone();
            let progress_handle = progress_handle.clone();
            let progress_sink: ProgressSink = Arc::new(move |line: String| {
                progress_log.info(format!("Docker: {label}: {line}"));
                let due = {
                    let mut last = last_ui_update
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    let now = Instant::now();
                    if now.duration_since(*last) >= Duration::from_millis(150) {
                        *last = now;
                        true
                    } else {
                        false
                    }
                };
                if due {
                    progress_handle.update(move |state, tx| {
                        state.docker.progress = Some(line);
                        if state.section == Section::Logs
                            && state.logs.tab == LogsTab::Application
                        {
                            state.refresh_logs();
                        }
                        tx.instant();
                    });
                }
            });
            let service = DockerService::new(layout.clone());
            let result = match action {
                DockerAction::Up => service.compose_streaming(
                    &["up", "-d", "--build"],
                    600,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::Down => service.compose_streaming(
                    &["down"],
                    600,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::RestartAll => service.compose_streaming(
                    &["up", "-d", "--build", "--force-recreate"],
                    600,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::RestartOpencode | DockerAction::RecreateOpencode => service
                    .compose_streaming(
                        &["up", "-d", "--build", "--force-recreate", "opencode"],
                        600,
                        Arc::clone(&progress_sink),
                    ),
                DockerAction::RestartProxy => service.compose_streaming(
                    &["restart", "proxy"],
                    600,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::CheckCompose => service.compose_streaming(
                    &["config", "-q"],
                    60,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::CheckNginx => service.check_nginx_streaming(
                    &layout.nginx_conf(),
                    Arc::clone(&progress_sink),
                ),
                DockerAction::Build => service.compose_streaming(
                    &["build"],
                    1800,
                    Arc::clone(&progress_sink),
                ),
                DockerAction::Logs => service.logs_both(300),
                DockerAction::Password => service.logs_both(500),
            };
            let password = if matches!(action, DockerAction::Password) {
                ocbox_core::LogParser::find_password(&result.output)
            } else {
                None
            };
            let logs = if matches!(action, DockerAction::Logs | DockerAction::Password) {
                Some(result.output.clone())
            } else {
                None
            };
            let ps = service.ps();
            let command_line = result.command_line();
            handle.update(move |state, tx| {
                state.docker.busy = None;
                state.docker.progress = None;
                state.apply_ps(ps);
                if let Some(logs) = logs {
                    let lines = logs.lines().count();
                    state.log_info(format!("{label}: прочитано строк — {lines}"));
                    state.docker.logs = logs;
                    state.docker.logs_visible = true;
                }
                if let Some(password) = password {
                    state.docker.password = Some(password);
                    state.log_info("Пароль UI найден в логах контейнеров");
                }
                let command_ok = result.ok();
                let failure = || {
                    let tail = result.output.trim();
                    if tail.is_empty() {
                        format!("{label}: код {}", result.exit_code)
                    } else {
                        format!("{label}: {}", tail.lines().last().unwrap_or(tail))
                    }
                };
                let text = if command_ok {
                    format!("{label}: готово")
                } else {
                    failure()
                };
                if command_ok {
                    state.log_info(format!("Docker: {label}: готово"));
                } else {
                    // Вывод «логов» и поиска пароля содержит пароль UI —
                    // в журнал приложения его не переносим.
                    let sensitive = matches!(action, DockerAction::Logs | DockerAction::Password);
                    let mut message = format!(
                        "Docker: {label}: ошибка (код {}), команда: {command_line}",
                        result.exit_code
                    );
                    if !sensitive {
                        let output = result.output.trim();
                        if !output.is_empty() {
                            let clipped: String = output.chars().take(4000).collect();
                            message.push('\n');
                            message.push_str(&clipped);
                            if output.chars().count() > 4000 {
                                message.push_str("\n… вывод обрезан");
                            }
                        }
                    }
                    state.log_error(message);
                }
                state.docker.result = Some((text.clone(), command_ok));
                state.set_toast(text, command_ok);
                if state.section == Section::Logs && state.logs.tab == LogsTab::Application {
                    state.refresh_logs();
                }
                tx.instant();
            });
        })
        .ok();
    }
}
