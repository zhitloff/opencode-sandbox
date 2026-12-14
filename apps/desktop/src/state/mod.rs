//! Application state and all side effects (files, docker, background tasks).

use std::path::PathBuf;
use std::time::Duration;

use ocbox_core::{AppLog, AppSettings, CommandResult, DockerService, ProjectLayout, PsResult};
use rune::{AppHandle, TextEdit, Tx};

mod docker;
mod env;
mod logs;
mod models;
mod proxy;
#[cfg(test)]
mod tests;

pub use docker::{DockerAction, DockerPage};
pub use env::EnvPage;
#[cfg(test)]
pub use env::EnvForm;
pub use logs::{LogsPage, LogsTab};
pub use models::{
    DeleteTarget, EditorMode, ModelForm, ModelsPage, OpencodeTab, PermissionForm, ProviderForm,
    RemoteModels,
};
pub use proxy::{LocationForm, ProxyPage, ServerForm};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Overview,
    Docker,
    Opencode,
    Proxy,
    Env,
    Logs,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::Overview,
        Section::Docker,
        Section::Opencode,
        Section::Proxy,
        Section::Env,
        Section::Logs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Overview => "Обзор",
            Section::Docker => "Docker",
            Section::Opencode => "Провайдеры",
            Section::Proxy => "Прокси (nginx)",
            Section::Env => "Рабочий каталог",
            Section::Logs => "Логи",
        }
    }

    pub fn monogram(self) -> &'static str {
        match self {
            Section::Overview => "O",
            Section::Docker => "D",
            Section::Opencode => "П",
            Section::Proxy => "P",
            Section::Env => "К",
            Section::Logs => "L",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Section::Overview => "Состояние окружения",
            Section::Docker => "Контейнеры и логи",
            Section::Opencode => "Модели и доступ",
            Section::Proxy => "Маршруты и порты",
            Section::Env => "Проект и хранилище",
            Section::Logs => "Журнал и контейнеры",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Overview => "Добро пожаловать",
            Section::Docker => "Окружение Docker",
            Section::Opencode => "Провайдеры",
            Section::Proxy => "nginx и маршруты",
            Section::Env => "Рабочий каталог",
            Section::Logs => "Логи",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Section::Overview => {
                "Всё важное на одном экране: статус, быстрые действия и подсказки."
            }
            Section::Docker => {
                "Запускайте, останавливайте и проверяйте изолированное окружение opencode."
            }
            Section::Opencode => "Провайдеры, модели и правила доступа агента в одном месте.",
            Section::Proxy => "Порты на хосте, адреса upstream и заголовки, которые видит сервер.",
            Section::Env => "",
            Section::Logs => "Журнал приложения и логи контейнеров opencode и nginx.",
        }
    }
}

/// Сколько последних байт журнала показывать на странице логов.
const LOG_VIEW_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub ok: bool,
}

pub struct State {
    pub dark: bool,
    pub section: Section,
    pub layout: Option<ProjectLayout>,
    pub project_label: String,
    pub handle: Option<AppHandle<State>>,
    pub models: ModelsPage,
    pub proxy: ProxyPage,
    pub env: EnvPage,
    pub docker: DockerPage,
    pub logs: LogsPage,
    /// Пользовательские настройки приложения (не проекта): недавние каталоги.
    pub settings: AppSettings,
    pub toast: Option<Toast>,
    /// Отмена несохранённых правок ждёт подтверждения в модальном окне.
    pub pending_discard: bool,
    /// Удаление каталога из списка ранее выбранных ждёт подтверждения.
    pub pending_forget_workspace: Option<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self::new(None)
    }
}

impl State {
    pub fn new(handle: Option<AppHandle<State>>) -> Self {
        let mut state = Self {
            dark: true,
            section: Section::Overview,
            layout: None,
            project_label: String::new(),
            handle,
            models: ModelsPage::default(),
            proxy: ProxyPage::default(),
            env: EnvPage::default(),
            docker: DockerPage::default(),
            logs: LogsPage::new(Self::initial_log_path()),
            settings: AppSettings::load(),
            toast: None,
            pending_discard: false,
            pending_forget_workspace: None,
        };
        state.log_info(format!(
            "Запуск OpenCode Sandbox v{}",
            env!("CARGO_PKG_VERSION")
        ));
        state.load_all(true);
        state.refresh_logs();
        state
    }

    /// В обычном запуске журнал лежит в `~/.opencode-sandbox/logs/app.log`.
    /// Тесты пишут в собственный временный файл, чтобы не трогать журнал
    /// пользователя и не мешать друг другу.
    fn initial_log_path() -> PathBuf {
        #[cfg(test)]
        {
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join(format!(
                "ocbox-state-log-{}-{index}.log",
                std::process::id()
            ))
        }
        #[cfg(not(test))]
        {
            ocbox_core::default_log_file()
        }
    }

    fn app_log(&self) -> AppLog {
        AppLog::new(self.logs.path.clone())
    }

    pub fn log_info(&self, message: impl AsRef<str>) {
        self.app_log().info(message);
    }

    pub fn log_warn(&self, message: impl AsRef<str>) {
        self.app_log().warn(message);
    }

    pub fn log_error(&self, message: impl AsRef<str>) {
        self.app_log().error(message);
    }

    /// Переключает раздел; при входе в «Логи» обновляет открытую вкладку.
    pub fn open_section(&mut self, section: Section) {
        self.section = section;
        self.toast = None;
        if section == Section::Logs {
            self.refresh_logs_tab(self.logs.tab);
        }
    }

    /// Переключает вкладку страницы «Логи» и подгружает её содержимое.
    pub fn open_logs_tab(&mut self, tab: LogsTab) {
        self.logs.tab = tab;
        self.refresh_logs_tab(tab);
    }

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
        if task.is_err() {
            if let Some(slot) = self.logs.container_mut(tab) {
                slot.loading = false;
                slot.error = Some("Не удалось запустить фоновую задачу".into());
            }
        }
    }

    fn apply_container_logs(&mut self, tab: LogsTab, result: ocbox_core::CommandResult) {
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

    pub fn any_dirty(&self) -> bool {
        self.models.dirty || self.proxy.dirty || self.env.dirty
    }

    pub fn section_dirty(&self, section: Section) -> bool {
        match section {
            Section::Opencode => self.models.dirty,
            Section::Proxy => self.proxy.dirty,
            Section::Env => self.env.dirty,
            Section::Overview | Section::Docker | Section::Logs => false,
        }
    }

    pub fn set_toast(&mut self, text: impl Into<String>, ok: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            ok,
        });
    }

    /// Resolves the project, creates missing files, then reads every config.
    pub fn load_all(&mut self, ensure: bool) {
        match ProjectLayout::resolve_project_dir() {
            Ok(layout) => {
                if ensure {
                    if let Err(error) = layout.ensure_ready() {
                        self.log_error(format!("Подготовка проекта: {error}"));
                        self.set_toast(error.to_string(), false);
                    }
                }
                self.project_label = layout.display_path();
                self.log_info(format!("Проект: {}", self.project_label));
                self.layout = Some(layout.clone());
                self.models.load(&layout);
                self.proxy.load(&layout);
                self.env.load(&layout);
                let errors = [
                    ("opencode.json", self.models.load_error.as_deref()),
                    ("nginx-proxy.conf", self.proxy.load_error.as_deref()),
                    (".env", self.env.load_error.as_deref()),
                ];
                for (name, error) in errors {
                    if let Some(error) = error {
                        self.log_error(format!("{name}: {error}"));
                    }
                }
            }
            Err(error) => {
                self.log_error(format!("Каталог проекта не найден: {error}"));
                self.set_toast(error.to_string(), false);
            }
        }
    }

    /// Re-reads every file, but never silently throws away unsaved edits.
    pub fn reload_configs(&mut self) {
        if self.any_dirty() {
            self.log_warn("Перечитывание отложено: есть несохранённые изменения");
            self.set_toast(
                "Есть несохранённые изменения — сохраните или отмените их",
                false,
            );
            return;
        }
        self.reload_from_disk();
        self.log_info("Файлы перечитаны с диска");
        self.set_toast("Файлы перечитаны с диска", true);
    }

    /// Drops unsaved edits and reads the files again.
    pub fn discard_changes(&mut self) {
        self.pending_discard = false;
        self.reload_from_disk();
        self.log_info("Несохранённые изменения отменены");
        self.set_toast("Несохранённые изменения отменены", true);
    }

    /// Файлы, в которых есть несохранённые правки, — для окна «Отменить изменения?».
    pub fn dirty_documents(&self) -> Vec<&'static str> {
        let mut documents = Vec::new();
        if self.models.dirty {
            documents.push("opencode.json");
        }
        if self.proxy.dirty {
            documents.push("nginx-proxy.conf");
        }
        if self.env.dirty {
            documents.push(".env");
        }
        documents
    }

    fn reload_from_disk(&mut self) {
        let Some(layout) = self.layout.clone() else {
            self.load_all(false);
            return;
        };
        self.models.load(&layout);
        self.proxy.load(&layout);
        self.env.load(&layout);
    }

    pub fn save_all(&mut self) {
        let mut saved = Vec::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        if self.models.dirty {
            match self.models.save() {
                Ok(()) => {
                    saved.push("opencode.json");
                    self.log_info("Сохранён opencode.json");
                }
                Err(error) => {
                    self.log_error(format!("Не удалось сохранить opencode.json: {error}"));
                    errors.push(error);
                }
            }
        }
        if self.proxy.dirty {
            match self.proxy.save() {
                Ok(()) => {
                    saved.push("nginx-proxy.conf");
                    self.log_info("Сохранён nginx-proxy.conf");
                }
                Err(error) => {
                    self.log_error(format!("Не удалось сохранить nginx-proxy.conf: {error}"));
                    errors.push(error);
                }
            }
        }
        if self.env.dirty {
            match self.env.save() {
                Ok(()) => {
                    saved.push(".env");
                    self.log_info("Сохранён .env");
                    if let Err(error) = self.remember_workspace() {
                        self.log_warn(format!("Настройки: {error}"));
                        warnings.push(error);
                    }
                }
                Err(error) => {
                    self.log_error(format!("Не удалось сохранить .env: {error}"));
                    errors.push(error);
                }
            }
        }
        if !errors.is_empty() {
            self.set_toast(errors.join(" · "), false);
        } else if saved.is_empty() {
            self.set_toast("Изменений нет", true);
        } else if warnings.is_empty() {
            self.set_toast(format!("Сохранено: {}", saved.join(", ")), true);
        } else {
            let mut message = format!("Сохранено: {}", saved.join(", "));
            for warning in warnings {
                message.push_str(" · ");
                message.push_str(&warning);
            }
            self.set_toast(message, false);
        }
    }

    /// Запоминает текущий WORKSPACE в настройках приложения, чтобы каталог
    /// можно было выбрать снова. Вызывается после успешного сохранения `.env`.
    fn remember_workspace(&mut self) -> Result<(), String> {
        let Some(path) = self.workspace_path() else {
            return Ok(());
        };
        if !self.settings.remember(&path) {
            return Ok(());
        }
        self.settings
            .save()
            .map_err(|error| format!("каталог не запомнен: {error}"))?;
        self.log_info(format!("Запомнен рабочий каталог: {}", short_path(&path)));
        Ok(())
    }

    /// Подтверждает удаление каталога из окна «Убрать каталог?».
    pub fn confirm_forget_recent_workspace(&mut self) {
        if let Some(index) = self.pending_forget_workspace.take() {
            self.forget_recent_workspace(index);
        }
    }

    /// Убирает каталог из списка ранее выбранных и сохраняет настройки.
    pub fn forget_recent_workspace(&mut self, index: usize) {
        if !self.settings.forget(index) {
            return;
        }
        match self.settings.save() {
            Ok(()) => {
                self.log_info("Каталог убран из ранее выбранных");
                self.set_toast("Каталог убран из ранее выбранных", true)
            }
            Err(error) => {
                self.log_error(format!("Не удалось сохранить настройки: {error}"));
                self.set_toast(format!("Не удалось сохранить настройки: {error}"), false)
            }
        }
    }

    pub fn workspace_path(&self) -> Option<PathBuf> {
        let layout = self.layout.as_ref()?;
        layout.resolve_workspace(&self.env.workspace.text)
    }

    pub fn workspace_exists(&self) -> bool {
        self.workspace_path().is_some_and(|path| path.is_dir())
    }

    pub fn workspace_display(&self) -> String {
        let Some(path) = self.workspace_path() else {
            return "не задан".into();
        };
        short_path(&path)
    }

    pub fn models_count(&self) -> usize {
        self.models
            .providers
            .iter()
            .map(|provider| provider.models.len())
            .sum()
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

    /// Открывает web-UI opencode в браузере.
    ///
    /// Если пароль сервера уже известен (или находится в логах), ссылка несёт
    /// `auth_token`, и opencode входит сразу, минуя экран подключения. Без
    /// пароля открывается обычная страница входа.
    pub fn open_ui(&mut self, tx: &mut Tx) {
        if let Some(password) = self.docker.password.clone() {
            let url = ocbox_core::ui_url(Some(&password));
            let _ = tx.open_url(&url);
            self.log_info("Открыт UI opencode с автовходом");
            self.set_toast("UI открыт с автовходом", true);
            return;
        }
        let Some(handle) = self.handle.clone() else {
            let url = ocbox_core::ui_url(None);
            let _ = tx.open_url(&url);
            return;
        };
        let Some(layout) = self.layout.clone() else {
            let url = ocbox_core::ui_url(None);
            let _ = tx.open_url(&url);
            return;
        };

        self.log_info("Поиск пароля UI и открытие в браузере");
        self.set_toast("Ищу пароль и открываю UI…", true);
        let task = rune::task::spawn("ocbox open ui", move || {
            let result = DockerService::new(layout).logs_both(500);
            let password = ocbox_core::LogParser::find_password(&result.output);
            handle.update(move |state, tx| {
                let found = password.is_some();
                if let Some(password) = password {
                    state.docker.password = Some(password);
                    state.log_info("Пароль UI найден в логах контейнеров");
                }
                let url = ocbox_core::ui_url(state.docker.password.as_deref());
                let _ = tx.open_url(&url);
                state.set_toast(
                    if found {
                        "UI открыт с автовходом"
                    } else {
                        "UI открыт — введите пароль вручную"
                    },
                    true,
                );
                tx.instant();
            });
        });
        if task.is_err() {
            let url = ocbox_core::ui_url(None);
            let _ = tx.open_url(&url);
            self.set_toast("Не удалось запустить открытие UI", false);
        }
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
        self.log_info(format!("Docker: {label} — запуск"));
        rune::task::spawn("ocbox docker action", move || {
            let service = DockerService::new(layout.clone());
            let result = match action {
                DockerAction::Up => service.up(),
                DockerAction::Down => service.down(),
                DockerAction::RestartAll => service.restart_all(),
                DockerAction::RestartOpencode => service.restart_opencode(),
                DockerAction::RecreateOpencode => service.recreate_opencode(),
                DockerAction::RestartProxy => service.restart_proxy(),
                DockerAction::CheckCompose => service.check_compose_config(),
                DockerAction::CheckNginx => service.check_nginx(&layout.nginx_conf()),
                DockerAction::Build => service.build(),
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
                tx.instant();
            });
        })
        .ok();
    }

    /// Запрашивает у сервера провайдера список моделей (`baseURL + endpoint`).
    ///
    /// Запрос уходит в фоновой задаче изнутри compose-сети, поэтому кнопку
    /// можно нажимать и во время правки формы.
    pub fn fetch_provider_models(&mut self, index: usize) {
        let Some(provider) = self.models.providers.get(index) else {
            return;
        };
        if matches!(provider.remote, RemoteModels::Loading) {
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
        let url = provider.models_url();
        if url.is_empty() {
            self.set_toast("Сначала укажите Base URL провайдера", false);
            return;
        }
        self.models.providers[index].remote = RemoteModels::Loading;
        let logged_url = url.clone();
        self.log_info(format!(
            "Запрос списка моделей: {}",
            self.models.provider_label(index)
        ));
        rune::task::spawn("ocbox models list", move || {
            let result = DockerService::new(layout).fetch_models(&url);
            let outcome = if result.ok() {
                ocbox_core::parse_models(&result.output)
            } else {
                Err(fetch_error(&result))
            };
            handle.update(move |state, tx| {
                let (toast, ok, log_line) = {
                    let Some(provider) = state.models.providers.get_mut(index) else {
                        return;
                    };
                    match outcome {
                        Ok(models) => {
                            let count = models.len();
                            provider.remote = RemoteModels::Loaded(models);
                            (
                                format!("Сервер вернул моделей: {count}"),
                                true,
                                format!("Список моделей получен: {count} (запрос: {logged_url})"),
                            )
                        }
                        Err(message) => {
                            provider.remote = RemoteModels::Failed(message.clone());
                            (
                                format!("Список моделей: {message}"),
                                false,
                                format!("Список моделей: {message} (запрос: {logged_url})"),
                            )
                        }
                    }
                };
                if ok {
                    state.log_info(log_line);
                } else {
                    state.log_error(log_line);
                }
                state.set_toast(toast, ok);
                tx.instant();
            });
        })
        .ok();
    }
}

impl crate::ui::PageDirty for State {
    fn mark_page_dirty(&mut self) {
        match self.section {
            Section::Opencode => self.models.dirty = true,
            Section::Proxy => self.proxy.dirty = true,
            Section::Env => self.env.dirty = true,
            Section::Overview | Section::Docker | Section::Logs => {}
        }
    }
}

pub fn short_path(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if let Some(home) = ocbox_core::config::home_dir() {
        let home = home.to_string_lossy();
        if !home.is_empty() {
            if let Some(rest) = text.strip_prefix(home.as_ref()) {
                return format!("~{rest}");
            }
        }
    }
    text.into_owned()
}

pub(crate) fn form_text(value: &str) -> TextEdit {
    TextEdit::new(value)
}

/// Короткое сообщение об ошибке запроса: тело HTML-ошибки в UI не помещается.
fn fetch_error(result: &CommandResult) -> String {
    let output = result.output.trim();
    if output.is_empty() {
        return format!("Запрос завершился с кодом {}", result.exit_code);
    }
    if output.starts_with('<') {
        return "Сервер вернул ошибку вместо списка моделей.".into();
    }
    let line = output
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(output)
        .trim();
    const LIMIT: usize = 240;
    if line.chars().count() > LIMIT {
        format!("{}…", line.chars().take(LIMIT).collect::<String>())
    } else {
        line.to_string()
    }
}
