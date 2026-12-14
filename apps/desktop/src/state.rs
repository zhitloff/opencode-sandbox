//! Application state and all side effects (files, docker, background tasks).

use std::path::PathBuf;
use std::time::Duration;

use ocbox_core::{
    AppLog, AppSettings, ContainerStatus, DockerService, EnvDocument, EnvEntry, FileIo, LocationVm,
    Model, NginxDocument, OpencodeDocument, Permission, ProjectLayout, Provider, PsResult,
    ServerVm,
};
use rune::{AppHandle, TextEdit, Tx};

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
        if self
            .logs
            .container(tab)
            .is_some_and(|slot| slot.loading)
        {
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
                                format!(
                                    "Список моделей получен: {count} (запрос: {logged_url})"
                                ),
                            )
                        }
                        Err(message) => {
                            provider.remote = RemoteModels::Failed(message.clone());
                            (
                                format!("Список моделей: {message}"),
                                false,
                                format!(
                                    "Список моделей: {message} (запрос: {logged_url})"
                                ),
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

// --------------------------------------------------------------------- models

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorMode {
    #[default]
    Form,
    Raw,
}

/// Вкладки страницы OpenCode: модели провайдеров и правила доступа агента.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpencodeTab {
    #[default]
    Models,
    Permissions,
}

#[derive(Default)]
pub struct ModelsPage {
    pub layout: Option<ProjectLayout>,
    pub tab: OpencodeTab,
    pub mode: EditorMode,
    pub doc: Option<OpencodeDocument>,
    pub providers: Vec<ProviderForm>,
    pub permissions: Vec<PermissionForm>,
    /// Правила открыты для правки только после нажатия «Редактировать».
    pub permissions_editing: bool,
    pub selected: usize,
    pub raw: TextEdit,
    pub dirty: bool,
    pub error: Option<String>,
    pub load_error: Option<String>,
    /// Удаление ждёт подтверждения в модальном окне.
    pub pending_delete: Option<DeleteTarget>,
    /// Провайдер, у которого раскрыт список пакетов.
    pub package_open: Option<usize>,
}

/// Что пользователь попросил удалить: провайдера или одну из его моделей.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteTarget {
    Provider { index: usize },
    Model { provider: usize, model: usize },
    Permission { index: usize },
}

pub struct ProviderForm {
    /// Поля открыты для правки только после нажатия «Редактировать».
    pub editing: bool,
    pub id: TextEdit,
    pub name: TextEdit,
    pub package: TextEdit,
    pub base_url: TextEdit,
    /// Путь списка моделей (`/models`), в opencode.json не сохраняется.
    pub endpoint: TextEdit,
    /// Последний ответ сервера на запрос списка моделей.
    pub remote: RemoteModels,
    pub models: Vec<ModelForm>,
}

/// Ответ сервера на запрос списка моделей провайдера.
#[derive(Debug, Default)]
pub enum RemoteModels {
    #[default]
    Idle,
    Loading,
    Loaded(Vec<String>),
    Failed(String),
}

impl ProviderForm {
    pub fn blank() -> Self {
        Self {
            // Новый провайдер сразу ждёт заполнения.
            editing: true,
            id: form_text(""),
            name: form_text(""),
            package: form_text("@opencode/ai/providers/openai-compatible"),
            base_url: form_text("http://proxy:1234/v1"),
            endpoint: form_text(ocbox_core::DEFAULT_ENDPOINT),
            remote: RemoteModels::Idle,
            models: Vec::new(),
        }
    }

    /// Адрес запроса списка моделей: `baseURL` + endpoint.
    pub fn models_url(&self) -> String {
        ocbox_core::models_url(self.base_url.text.trim(), self.endpoint.text.trim())
    }

    /// Модель уже есть в конфигурации — по ключу или по `modelID`.
    pub fn has_model(&self, id: &str) -> bool {
        let id = id.trim();
        !id.is_empty()
            && self
                .models
                .iter()
                .any(|model| model.id.text.trim() == id || model.model_id.text.trim() == id)
    }

    /// Добавляет модель, если её ещё нет. Возвращает `true`, когда список изменился.
    pub fn add_model(&mut self, id: &str) -> bool {
        let id = id.trim();
        if id.is_empty() || self.has_model(id) {
            return false;
        }
        self.models.push(ModelForm::from_remote(id));
        true
    }

    /// Добавляет все модели из ответа сервера, кроме уже настроенных.
    pub fn add_remote_models(&mut self) -> usize {
        let RemoteModels::Loaded(ids) = &self.remote else {
            return 0;
        };
        let ids = ids.clone();
        ids.iter().filter(|id| self.add_model(id)).count()
    }
}

pub struct ModelForm {
    pub id: TextEdit,
    pub name: TextEdit,
    /// `modelID` из opencode.json. Необязателен, в таблице не показывается —
    /// но сохранённое значение переживает правку остальных полей.
    pub model_id: TextEdit,
}

impl ModelForm {
    pub fn blank() -> Self {
        Self {
            id: form_text(""),
            name: form_text(""),
            model_id: form_text(""),
        }
    }

    /// Модель из ответа сервера: ключ и имя совпадают, `modelID` не нужен —
    /// opencode обращается к серверу по ключу модели.
    pub fn from_remote(id: &str) -> Self {
        Self {
            id: form_text(id),
            name: form_text(id),
            model_id: form_text(""),
        }
    }
}

pub struct PermissionForm {
    pub action: TextEdit,
    pub resource: TextEdit,
    pub effect: TextEdit,
}

impl PermissionForm {
    pub fn blank() -> Self {
        Self {
            action: form_text("read"),
            resource: form_text("**"),
            effect: form_text("deny"),
        }
    }
}

fn form_text(value: &str) -> TextEdit {
    TextEdit::new(value)
}

/// Короткое сообщение об ошибке запроса: тело HTML-ошибки в UI не помещается.
fn fetch_error(result: &ocbox_core::CommandResult) -> String {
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

impl ModelsPage {
    /// Имя провайдера, как его видит пользователь.
    pub fn provider_label(&self, index: usize) -> String {
        let Some(provider) = self.providers.get(index) else {
            return "Без имени".into();
        };
        let name = provider.name.text.trim();
        if name.is_empty() {
            let id = provider.id.text.trim();
            if id.is_empty() {
                "Без имени".into()
            } else {
                id.to_string()
            }
        } else {
            name.to_string()
        }
    }

    /// Выбирает провайдера и сворачивает раскрытый список пакетов.
    pub fn select_provider(&mut self, index: usize) {
        self.selected = index;
        self.package_open = None;
    }

    /// Раскрывает список пакетов провайдера или сворачивает его.
    pub fn toggle_package_menu(&mut self, index: usize) {
        self.package_open = (self.package_open != Some(index)).then_some(index);
    }

    /// Ставит выбранный пакет и закрывает список.
    pub fn choose_package(&mut self, index: usize, package: &str) {
        if let Some(provider) = self.providers.get_mut(index) {
            provider.package.text = package.trim().to_string();
            self.dirty = true;
        }
        self.package_open = None;
    }

    /// Имя модели для окна подтверждения: имя, иначе ID, иначе modelID.
    pub fn model_label(&self, provider: usize, model: usize) -> String {
        let Some(form) = self
            .providers
            .get(provider)
            .and_then(|p| p.models.get(model))
        else {
            return "Без имени".into();
        };
        for value in [&form.name, &form.id, &form.model_id] {
            let value = value.text.trim();
            if !value.is_empty() {
                return value.to_string();
            }
        }
        "Без имени".into()
    }

    /// Выполняет удаление, подтверждённое в модальном окне.
    pub fn confirm_delete(&mut self) {
        match self.pending_delete.take() {
            Some(DeleteTarget::Provider { index }) => {
                if index < self.providers.len() {
                    self.providers.remove(index);
                    self.selected = self.selected.min(self.providers.len().saturating_sub(1));
                    self.package_open = None;
                    self.dirty = true;
                }
            }
            Some(DeleteTarget::Model { provider, model }) => {
                if let Some(form) = self.providers.get_mut(provider) {
                    if model < form.models.len() {
                        form.models.remove(model);
                        self.dirty = true;
                    }
                }
            }
            Some(DeleteTarget::Permission { index }) => {
                if index < self.permissions.len() {
                    self.permissions.remove(index);
                    self.dirty = true;
                }
            }
            None => {}
        }
    }

    pub fn load(&mut self, layout: &ProjectLayout) {
        self.layout = Some(layout.clone());
        self.pending_delete = None;
        let path = layout.opencode_json();
        let text = match FileIo::read(&path) {
            Ok(text) => text,
            Err(error) => {
                self.doc = None;
                self.load_error = Some(error.to_string());
                self.raw = form_text("");
                self.providers.clear();
                self.permissions.clear();
                self.dirty = false;
                return;
            }
        };
        match OpencodeDocument::parse(&text) {
            Ok(document) => {
                self.adopt(document, &text);
                self.load_error = None;
            }
            Err(error) => {
                self.doc = None;
                self.providers.clear();
                self.permissions.clear();
                self.raw = form_text(&text);
                self.load_error = Some(error.to_string());
                self.dirty = false;
            }
        }
    }

    fn adopt(&mut self, document: OpencodeDocument, raw_text: &str) {
        self.providers = document
            .providers()
            .into_iter()
            .map(|provider| ProviderForm {
                editing: false,
                id: form_text(&provider.id),
                name: form_text(&provider.name),
                package: form_text(&provider.package),
                base_url: form_text(&provider.base_url),
                endpoint: form_text(ocbox_core::DEFAULT_ENDPOINT),
                remote: RemoteModels::Idle,
                models: provider
                    .models
                    .into_iter()
                    .map(|model| ModelForm {
                        id: form_text(&model.id),
                        name: form_text(&model.name),
                        model_id: form_text(&model.model_id),
                    })
                    .collect(),
            })
            .collect();
        self.permissions = document
            .permissions()
            .into_iter()
            .map(|permission| PermissionForm {
                action: form_text(&permission.action),
                resource: form_text(&permission.resource),
                effect: form_text(&permission.effect),
            })
            .collect();
        self.permissions_editing = false;
        self.package_open = None;
        if self.selected >= self.providers.len() {
            self.selected = self.providers.len().saturating_sub(1);
        }
        self.raw = form_text(raw_text);
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
    }

    pub fn to_raw(&mut self) {
        if let Some(mut document) = self.doc.clone() {
            if Self::apply_forms_into(self, &mut document).is_ok() {
                self.raw = form_text(&document.render());
                self.doc = Some(document);
            }
        }
        self.package_open = None;
        self.mode = EditorMode::Raw;
    }

    pub fn to_form(&mut self) {
        if !self.raw.text.trim().is_empty() {
            match OpencodeDocument::parse(&self.raw.text) {
                Ok(document) => {
                    let text = self.raw.text.clone();
                    self.adopt(document, &text);
                }
                Err(error) => {
                    self.error = Some(error.to_string());
                    return;
                }
            }
        }
        self.dirty = true;
        self.mode = EditorMode::Form;
    }

    fn apply_forms_into(&self, document: &mut OpencodeDocument) -> Result<(), String> {
        let providers: Vec<Provider> = self
            .providers
            .iter()
            .map(|provider| Provider {
                id: provider.id.text.trim().to_string(),
                name: provider.name.text.trim().to_string(),
                package: provider.package.text.trim().to_string(),
                base_url: provider.base_url.text.trim().to_string(),
                models: provider
                    .models
                    .iter()
                    .map(|model| Model {
                        id: model.id.text.trim().to_string(),
                        name: model.name.text.trim().to_string(),
                        model_id: model.model_id.text.trim().to_string(),
                    })
                    .collect(),
            })
            .collect();
        let permissions: Vec<Permission> = self
            .permissions
            .iter()
            .map(|permission| Permission {
                action: permission.action.text.trim().to_string(),
                resource: permission.resource.text.trim().to_string(),
                effect: permission.effect.text.trim().to_string(),
            })
            .collect();
        document.apply(&providers, &permissions);
        Ok(())
    }

    pub fn save(&mut self) -> Result<(), String> {
        let path = self
            .doc_path()
            .ok_or_else(|| "Каталог проекта не найден".to_string())?;
        if self.mode == EditorMode::Raw {
            let parsed = OpencodeDocument::parse(&self.raw.text)
                .map_err(|error| format!("opencode.json: {error}"))?;
            let text = self.raw.text.clone();
            FileIo::write(&path, &text).map_err(|error| error.to_string())?;
            self.adopt(parsed, &text);
            return Ok(());
        }
        let mut document = self
            .doc
            .clone()
            .ok_or_else(|| "opencode.json не загружен".to_string())?;
        Self::apply_forms_into(self, &mut document)?;
        let rendered = document.render();
        FileIo::write(&path, &rendered).map_err(|error| error.to_string())?;
        self.raw = form_text(&rendered);
        self.doc = Some(document);
        self.providers
            .iter_mut()
            .for_each(|provider| provider.editing = false);
        self.package_open = None;
        self.dirty = false;
        self.error = None;
        Ok(())
    }

    fn doc_path(&self) -> Option<PathBuf> {
        self.layout.as_ref().map(ProjectLayout::opencode_json)
    }
}

// ---------------------------------------------------------------------- proxy

#[derive(Default)]
pub struct ProxyPage {
    pub layout: Option<ProjectLayout>,
    pub mode: EditorMode,
    pub doc: Option<NginxDocument>,
    pub servers: Vec<ServerForm>,
    pub selected: usize,
    pub raw: TextEdit,
    pub dirty: bool,
    pub error: Option<String>,
    pub load_error: Option<String>,
    pub warnings: Vec<String>,
    /// Удаление сервера ждёт подтверждения в модальном окне.
    pub pending_delete: Option<usize>,
}

pub struct ServerForm {
    /// Поля открыты для правки только после нажатия «Редактировать».
    pub editing: bool,
    pub origin: Option<ocbox_core::Directive>,
    pub listen: TextEdit,
    pub server_name: TextEdit,
    pub extra: TextEdit,
    pub locations: Vec<LocationForm>,
}

impl ServerForm {
    pub fn blank() -> Self {
        Self {
            // Новый сервер сразу ждёт заполнения.
            editing: true,
            origin: None,
            listen: form_text("8080"),
            server_name: form_text("localhost"),
            extra: form_text(""),
            locations: vec![LocationForm::blank()],
        }
    }

    /// Постоянный блок доступа к UI opencode: он есть в конфиге всегда,
    /// поэтому на странице прокси не показывается и не редактируется.
    pub fn is_fixed(&self) -> bool {
        self.locations.iter().any(|location| {
            let target = location.proxy_pass.text.trim().to_ascii_lowercase();
            target.starts_with("http://opencode:") || target.starts_with("https://opencode:")
        })
    }
}

pub struct LocationForm {
    pub origin: Option<ocbox_core::Directive>,
    pub path: TextEdit,
    pub proxy_pass: TextEdit,
    pub host_header: TextEdit,
    pub http_version_11: bool,
    pub buffering_off: bool,
    pub extra: TextEdit,
}

impl LocationForm {
    pub fn blank() -> Self {
        Self {
            origin: None,
            path: form_text("/"),
            proxy_pass: form_text("http://host.docker.internal:8080"),
            host_header: form_text("$host"),
            http_version_11: false,
            buffering_off: false,
            extra: form_text(""),
        }
    }
}

impl ProxyPage {
    pub fn load(&mut self, layout: &ProjectLayout) {
        self.layout = Some(layout.clone());
        self.pending_delete = None;
        let path = layout.nginx_conf();
        let text = match FileIo::read(&path) {
            Ok(text) => text,
            Err(error) => {
                self.doc = None;
                self.load_error = Some(error.to_string());
                self.raw = form_text("");
                self.servers.clear();
                return;
            }
        };
        match NginxDocument::parse(&text) {
            Ok(document) => {
                self.adopt(document, &text);
                self.load_error = None;
            }
            Err(error) => {
                self.doc = None;
                self.servers.clear();
                self.raw = form_text(&text);
                self.load_error = Some(error.to_string());
                self.dirty = false;
            }
        }
    }

    fn adopt(&mut self, document: NginxDocument, raw_text: &str) {
        self.servers = document
            .servers()
            .into_iter()
            .map(ServerForm::from)
            .collect();
        self.select_visible_or_first();
        self.raw = form_text(raw_text);
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
        self.warnings.clear();
    }

    /// Серверы, которые видит пользователь: блок opencode закреплён и скрыт.
    pub fn visible_servers(&self) -> impl Iterator<Item = (usize, &ServerForm)> {
        self.servers
            .iter()
            .enumerate()
            .filter(|(_, server)| !server.is_fixed())
    }

    pub fn visible_count(&self) -> usize {
        self.visible_servers().count()
    }

    /// Текущая карточка: выбранная или первая видимая, если выбор указывает
    /// на скрытый блок.
    pub fn selection(&self) -> Option<(usize, &ServerForm)> {
        self.visible_servers()
            .find(|(index, _)| *index == self.selected)
            .or_else(|| self.visible_servers().next())
    }

    /// Добавляет пустой сервер и открывает его для заполнения.
    pub fn add_blank(&mut self) {
        let index = self.servers.len();
        self.servers.push(ServerForm::blank());
        self.selected = index;
        self.dirty = true;
    }

    fn select_visible_or_first(&mut self) {
        let visible = self
            .servers
            .get(self.selected)
            .is_some_and(|server| !server.is_fixed());
        if visible {
            return;
        }
        let first = self
            .visible_servers()
            .next()
            .map(|(index, _)| index)
            .unwrap_or(0);
        self.selected = first;
    }

    pub fn to_raw(&mut self) {
        if let Some(mut document) = self.doc.clone() {
            if let Ok(servers) = self.server_vms() {
                if document.apply(&servers).is_ok() {
                    self.raw = form_text(&document.render());
                    self.doc = Some(document);
                }
            }
        }
        self.mode = EditorMode::Raw;
    }

    pub fn to_form(&mut self) {
        if !self.raw.text.trim().is_empty() {
            match NginxDocument::parse(&self.raw.text) {
                Ok(document) => {
                    let text = self.raw.text.clone();
                    self.adopt(document, &text);
                }
                Err(error) => {
                    self.error = Some(error.to_string());
                    return;
                }
            }
        }
        self.dirty = true;
        self.mode = EditorMode::Form;
    }

    pub fn server_vms(&self) -> Result<Vec<ServerVm>, String> {
        let mut servers = Vec::with_capacity(self.servers.len());
        for form in &self.servers {
            let mut server = ServerVm::default();
            server.set_origin(form.origin.clone());
            server.listen = form.listen.text.trim().to_string();
            server.server_name = form.server_name.text.trim().to_string();
            server.extra_directives = form.extra.text.clone();
            for location in &form.locations {
                let mut vm = LocationVm::default();
                vm.set_origin(location.origin.clone());
                vm.path = location.path.text.trim().to_string();
                vm.proxy_pass = location.proxy_pass.text.trim().to_string();
                vm.host_header = location.host_header.text.trim().to_string();
                vm.http_version_11 = location.http_version_11;
                vm.buffering_off = location.buffering_off;
                vm.extra_directives = location.extra.text.clone();
                server.locations.push(vm);
            }
            servers.push(server);
        }
        Ok(servers)
    }

    /// Подпись сервера для окна подтверждения: порт и первый proxy_pass.
    pub fn server_label(&self, index: usize) -> String {
        let Some(server) = self.servers.get(index) else {
            return "Без имени".into();
        };
        let listen = server.listen.text.trim();
        if listen.is_empty() {
            "Без порта".into()
        } else {
            format!(":{listen}")
        }
    }

    /// Выполняет удаление сервера, подтверждённое в модальном окне.
    pub fn confirm_delete(&mut self) {
        let Some(index) = self.pending_delete.take() else {
            return;
        };
        if index < self.servers.len() {
            self.servers.remove(index);
            self.selected = self.selected.min(self.servers.len().saturating_sub(1));
            self.select_visible_or_first();
            self.dirty = true;
        }
    }

    pub fn validate(&mut self) {
        let Ok(servers) = self.server_vms() else {
            self.warnings = vec!["Не удалось собрать серверы из формы.".into()];
            return;
        };
        self.warnings = self
            .doc
            .as_ref()
            .map(|document| document.validate(&servers))
            .unwrap_or_default();
    }

    pub fn save(&mut self) -> Result<(), String> {
        let path = self
            .path()
            .ok_or_else(|| "Каталог проекта не найден".to_string())?;
        if self.mode == EditorMode::Raw {
            let document = NginxDocument::parse(&self.raw.text)
                .map_err(|error| format!("nginx-proxy.conf: {error}"))?;
            let text = self.raw.text.clone();
            FileIo::write(&path, &self.raw.text).map_err(|error| error.to_string())?;
            self.adopt(document, &text);
            return Ok(());
        }
        let servers = self.server_vms()?;
        let mut document = self
            .doc
            .clone()
            .ok_or_else(|| "nginx-proxy.conf не загружен".to_string())?;
        document
            .apply(&servers)
            .map_err(|error| error.to_string())?;
        let rendered = document.render();
        FileIo::write(&path, &rendered).map_err(|error| error.to_string())?;
        self.raw = form_text(&rendered);
        self.warnings = document.validate(&servers);
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
        Ok(())
    }

    fn path(&self) -> Option<PathBuf> {
        self.layout.as_ref().map(ProjectLayout::nginx_conf)
    }
}

impl From<ServerVm> for ServerForm {
    fn from(server: ServerVm) -> Self {
        let origin = server.origin().cloned();
        Self {
            editing: false,
            origin,
            listen: form_text(&server.listen),
            server_name: form_text(&server.server_name),
            extra: form_text(&server.extra_directives),
            locations: server
                .locations
                .into_iter()
                .map(|location| LocationForm {
                    origin: location.origin().cloned(),
                    path: form_text(&location.path),
                    proxy_pass: form_text(&location.proxy_pass),
                    host_header: form_text(&location.host_header),
                    http_version_11: location.http_version_11,
                    buffering_off: location.buffering_off,
                    extra: form_text(&location.extra_directives),
                })
                .collect(),
        }
    }
}

// ------------------------------------------------------------------------ env

/// Переменная compose, управляющая бесплатными моделями самого OpenCode:
/// `1`/`true` — скрыть, `0` — показывать. При отсутствии ключа compose
/// подставляет `1`, поэтому по умолчанию модели скрыты.
const FREE_MODELS_KEY: &str = "OPENCODE_DISABLE_FREE_MODELS";

#[derive(Default)]
pub struct EnvPage {
    pub layout: Option<ProjectLayout>,
    pub doc: Option<EnvDocument>,
    pub entries: Vec<EnvForm>,
    pub workspace: TextEdit,
    pub dirty: bool,
    pub error: Option<String>,
    pub load_error: Option<String>,
}

pub struct EnvForm {
    pub key: TextEdit,
    pub value: TextEdit,
    pub leading: Vec<String>,
}

impl EnvPage {
    pub fn load(&mut self, layout: &ProjectLayout) {
        self.layout = Some(layout.clone());
        let path = layout.env_file();
        let text = match FileIo::read(&path) {
            Ok(text) => text,
            Err(error) => {
                self.load_error = Some(error.to_string());
                return;
            }
        };
        let document = EnvDocument::parse(&text);
        self.fill_entries(&document);
        self.workspace = form_text(document.value("WORKSPACE").unwrap_or(""));
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
        self.load_error = None;
    }

    fn fill_entries(&mut self, document: &EnvDocument) {
        self.entries = document
            .entries
            .iter()
            .map(|entry| EnvForm {
                key: form_text(&entry.key),
                value: form_text(&entry.value),
                leading: entry.leading.clone(),
            })
            .collect();
    }

    fn adopt(&mut self, document: EnvDocument) {
        self.fill_entries(&document);
        self.workspace = form_text(document.value("WORKSPACE").unwrap_or(""));
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
    }

    /// Показывать ли бесплатные модели OpenCode (обратное к
    /// `OPENCODE_DISABLE_FREE_MODELS`). Без ключа compose подставляет `1`,
    /// поэтому отсутствие настройки означает «скрыты».
    pub fn free_models_visible(&self) -> bool {
        let Some(document) = &self.doc else {
            return false;
        };
        match document.value(FREE_MODELS_KEY).map(str::trim) {
            None | Some("") => false,
            Some(value) => !matches!(value.to_ascii_lowercase().as_str(), "1" | "true"),
        }
    }

    /// Записывает переключатель бесплатных моделей в `.env` сразу, не ожидая
    /// общей кнопки «Сохранить». Несохранённые правки WORKSPACE в форме при
    /// этом остаются в поле и не пропадают.
    pub fn set_free_models_visible(&mut self, visible: bool) -> Result<(), String> {
        let path = self
            .path()
            .ok_or_else(|| "Каталог проекта не найден".to_string())?;
        let mut document = self
            .doc
            .clone()
            .ok_or_else(|| "Не удалось прочитать .env".to_string())?;
        document.set(FREE_MODELS_KEY, if visible { "0" } else { "1" });
        let rendered = document.render();
        FileIo::write(&path, &rendered).map_err(|error| error.to_string())?;
        self.fill_entries(&document);
        self.doc = Some(document);
        self.error = None;
        Ok(())
    }

    fn apply_forms(&self, document: &mut EnvDocument) {
        let mut entries: Vec<EnvEntry> = self
            .entries
            .iter()
            .filter(|entry| !entry.key.text.trim().is_empty())
            .map(|entry| EnvEntry {
                key: entry.key.text.trim().to_string(),
                value: entry.value.text.clone(),
                leading: entry.leading.clone(),
            })
            .collect();
        let workspace = self.workspace.text.trim();
        match entries.iter_mut().find(|entry| entry.key == "WORKSPACE") {
            Some(entry) => entry.value = workspace.to_string(),
            None => entries.insert(0, EnvEntry::new("WORKSPACE", workspace)),
        }
        document.entries = entries;
    }

    pub fn save(&mut self) -> Result<(), String> {
        let path = self
            .path()
            .ok_or_else(|| "Каталог проекта не найден".to_string())?;
        let mut document = self.doc.clone().unwrap_or_default();
        self.apply_forms(&mut document);
        let rendered = document.render();
        FileIo::write(&path, &rendered).map_err(|error| error.to_string())?;
        self.adopt(document);
        self.workspace = self
            .doc
            .as_ref()
            .and_then(|document| document.value("WORKSPACE"))
            .map(form_text)
            .unwrap_or_default();
        Ok(())
    }

    fn path(&self) -> Option<PathBuf> {
        self.layout.as_ref().map(ProjectLayout::env_file)
    }

    /// Оставляет в поле WORKSPACE путь, выбранный пользователем.
    pub fn set_workspace(&mut self, path: &std::path::Path) {
        self.workspace = form_text(&path.to_string_lossy());
        self.dirty = true;
    }

    /// Возвращает WORKSPACE к каталогу по умолчанию
    /// (`~/.opencode-sandbox/workspace`, см. `ocbox_core::config`).
    ///
    /// Каталог создаётся сразу: иначе после сброса статус показывал бы «не найден»,
    /// хотя выбрать этот путь — всегда рабочий вариант.
    pub fn reset_workspace(&mut self) -> Result<(), String> {
        let path = ocbox_core::config::default_workspace_dir();
        std::fs::create_dir_all(&path).map_err(|error| {
            format!("Не удалось создать {}: {error}", short_path(&path))
        })?;
        self.set_workspace(&path);
        Ok(())
    }

    /// Уже выбран каталог по умолчанию — кнопку сброса можно не показывать активной.
    pub fn workspace_is_default(&self) -> bool {
        let default = ocbox_core::config::default_workspace_dir();
        self.workspace.text.trim() == default.to_string_lossy().trim()
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn temp_layout() -> ProjectLayout {
        let dir = std::env::temp_dir().join(format!(
            "ocbox-state-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let layout = ProjectLayout::new(dir.clone());
        std::fs::write(
            layout.env_file(),
            format!(
                "WORKSPACE={}\nOPENCODE_CONFIG={}\nOPENCODE_DATA={}\n",
                dir.join("workspace").display(),
                dir.join("opencode-config").display(),
                dir.join("opencode-data").display(),
            ),
        )
        .unwrap();
        layout
    }

    #[test]
    fn proxy_save_keeps_comments_and_edits_host() {
        let layout = temp_layout();
        std::fs::write(
            layout.nginx_conf(),
            include_str!("../../../docker-opencode/nginx-proxy.conf"),
        )
        .unwrap();
        let mut page = ProxyPage::default();
        page.load(&layout);
        page.servers[3].locations[0].host_header = form_text("example.local");
        page.dirty = true;
        page.save().unwrap();

        let text = FileIo::read(&layout.nginx_conf()).unwrap();
        assert!(text.contains("proxy_set_header Host example.local;"));
        assert!(text.contains("Сервер (llama-server/mlx и т.п.)"));
        assert!(text.contains("# Проксирование UI opencode (порт 4096)"));
        assert!(text.contains("events {"));
    }

    #[test]
    fn opencode_server_is_hidden_but_kept_on_save() {
        let layout = temp_layout();
        std::fs::write(
            layout.nginx_conf(),
            include_str!("../../../docker-opencode/nginx-proxy.conf"),
        )
        .unwrap();
        let mut page = ProxyPage::default();
        page.load(&layout);

        assert_eq!(page.visible_count(), 3);
        assert!(page.servers[0].is_fixed(), "блок opencode закреплён");
        assert_eq!(
            page.selection().map(|(index, _)| index),
            Some(1),
            "выбор не должен оставаться на скрытом блоке"
        );

        page.servers[1].locations[0].host_header = form_text("example.local");
        page.dirty = true;
        page.save().unwrap();

        let text = FileIo::read(&layout.nginx_conf()).unwrap();
        assert!(text.contains("proxy_set_header Host example.local;"));
        assert!(text.contains("http://opencode:4096"));
        assert!(text.contains("# Проксирование UI opencode (порт 4096)"));
    }

    #[test]
    fn deleting_last_visible_server_skips_the_hidden_block() {
        let mut page = ProxyPage::default();
        page.servers = vec![ServerForm::blank(), ServerForm::blank()];
        page.servers[0].locations[0].proxy_pass = form_text("http://opencode:4096");
        page.selected = 1;
        page.pending_delete = Some(1);
        page.confirm_delete();

        assert_eq!(page.visible_count(), 0);
        assert!(page.selection().is_none());
    }

    #[test]
    fn models_save_preserves_unknown_keys() {
        let layout = temp_layout();
        let json = r#"{
  "$schema": "x",
  "custom": {"nested": true},
  "providers": {
    "p": {
      "name": "P",
      "settings": {"baseURL": "http://p:1/v1", "timeout": 30},
      "models": {"m": {"name": "M", "reasoning": true}}
    }
  },
  "permissions": []
}
"#;
        FileIo::write(&layout.opencode_json(), json).unwrap();
        let mut page = ModelsPage::default();
        page.load(&layout);
        page.providers[0].base_url = form_text("http://p:2/v1");
        page.dirty = true;
        page.save().unwrap();

        let text = FileIo::read(&layout.opencode_json()).unwrap();
        assert!(text.contains("\"http://p:2/v1\""));
        assert!(text.contains("\"timeout\": 30"));
        assert!(text.contains("\"reasoning\": true"));
        assert!(text.contains("\"custom\""));
    }

    #[test]
    fn package_menu_selects_a_known_package() {
        let mut page = ModelsPage::default();
        page.providers = vec![ProviderForm::blank()];
        page.toggle_package_menu(0);
        assert_eq!(page.package_open, Some(0));

        page.choose_package(0, "@opencode/ai/providers/anthropic");
        assert_eq!(page.package_open, None);
        assert_eq!(
            page.providers[0].package.text,
            "@opencode/ai/providers/anthropic"
        );
        assert!(page.dirty, "выбор пакета ждёт сохранения");
    }

    #[test]
    fn selecting_provider_closes_package_menu() {
        let mut page = ModelsPage::default();
        page.providers = vec![ProviderForm::blank(), ProviderForm::blank()];
        page.toggle_package_menu(0);
        page.select_provider(1);

        assert_eq!(page.selected, 1);
        assert!(page.package_open.is_none());
    }

    #[test]
    fn confirm_delete_removes_only_the_chosen_model() {
        let mut page = ModelsPage::default();
        let mut provider = ProviderForm::blank();
        provider.models.push(ModelForm::blank());
        provider.models.push(ModelForm::blank());
        page.providers = vec![provider];
        page.pending_delete = Some(DeleteTarget::Model {
            provider: 0,
            model: 1,
        });
        page.confirm_delete();

        assert_eq!(page.providers[0].models.len(), 1);
        assert!(page.pending_delete.is_none());
        assert!(page.dirty, "удаление модели ждёт сохранения");
    }

    #[test]
    fn adding_remote_model_skips_existing_entries() {
        let mut provider = ProviderForm::blank();
        provider.models.push(ModelForm::blank());
        provider.models[0].id = form_text("qwen3.6-35b");
        provider.models[0].model_id = form_text("Qwen3.6-35B-A3B.gguf");

        assert!(provider.has_model("qwen3.6-35b"), "совпадение по ключу");
        assert!(
            provider.has_model("Qwen3.6-35B-A3B.gguf"),
            "совпадение по modelID"
        );
        assert!(
            !provider.add_model("qwen3.6-35b"),
            "дубликат не добавляется"
        );

        assert!(provider.add_model("nemotron"));
        assert_eq!(provider.models.len(), 2);
        assert_eq!(provider.models[1].id.text, "nemotron");
        assert_eq!(provider.models[1].name.text, "nemotron");
        assert!(
            provider.models[1].model_id.text.is_empty(),
            "modelID необязателен и не записывается для новых моделей"
        );
        assert!(
            !provider.add_model("nemotron"),
            "повторный клик ничего не меняет"
        );
    }

    #[test]
    fn adds_all_server_models_except_configured() {
        let mut provider = ProviderForm::blank();
        provider.models.push(ModelForm::from_remote("a"));
        provider.remote = RemoteModels::Loaded(vec!["a".into(), "b".into(), "c".into()]);

        assert_eq!(provider.add_remote_models(), 2);
        assert_eq!(provider.models.len(), 3);
        assert_eq!(provider.models[1].id.text, "b");
        assert_eq!(provider.models[2].id.text, "c");
        assert_eq!(
            provider.add_remote_models(),
            0,
            "повторно ничего не добавляется"
        );
    }

    #[test]
    fn models_url_uses_base_url_and_endpoint() {
        let mut provider = ProviderForm::blank();
        provider.base_url = form_text("http://proxy:8001/v1/");
        provider.endpoint = form_text("models");
        assert_eq!(provider.models_url(), "http://proxy:8001/v1/models");

        provider.endpoint = form_text("");
        assert_eq!(provider.models_url(), "http://proxy:8001/v1/models");

        provider.base_url = form_text("");
        assert_eq!(provider.models_url(), "");
    }

    #[test]
    fn fetch_error_stays_short() {
        let result = |output: &str, exit_code: i32| ocbox_core::CommandResult {
            command: Vec::new(),
            exit_code,
            output: output.into(),
        };
        assert_eq!(fetch_error(&result("", 1)), "Запрос завершился с кодом 1");
        assert_eq!(
            fetch_error(&result("<html>502 Bad Gateway</html>", 8)),
            "Сервер вернул ошибку вместо списка моделей."
        );
        assert_eq!(
            fetch_error(&result(
                "\ncurl: (22) The requested URL returned error: 404\n",
                22
            )),
            "curl: (22) The requested URL returned error: 404"
        );
        let long = fetch_error(&result(&"x".repeat(500), 1));
        assert_eq!(long.chars().count(), 241, "длинный текст обрезается");
    }

    #[test]
    fn free_models_toggle_writes_env_and_keeps_comments() {
        let layout = temp_layout();
        std::fs::write(
            layout.env_file(),
            "# комментарий\nWORKSPACE=/tmp/project\nOPENCODE_CONFIG=/tmp/cfg\nOPENCODE_DATA=/tmp/data\n",
        )
        .unwrap();
        let mut page = EnvPage::default();
        page.load(&layout);

        assert!(!page.free_models_visible(), "без ключа compose скрывает модели");

        page.set_free_models_visible(true).unwrap();
        assert!(page.free_models_visible());
        let text = FileIo::read(&layout.env_file()).unwrap();
        assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=0"));
        assert!(text.contains("# комментарий"));
        assert!(text.contains("WORKSPACE=/tmp/project"));

        page.set_free_models_visible(false).unwrap();
        assert!(!page.free_models_visible());
        let text = FileIo::read(&layout.env_file()).unwrap();
        assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=1"));

        std::fs::write(
            layout.env_file(),
            "WORKSPACE=/tmp/project\nOPENCODE_DISABLE_FREE_MODELS=0\n",
        )
        .unwrap();
        page.load(&layout);
        assert!(page.free_models_visible(), "значение 0 включает модели");
    }

    #[test]
    fn free_models_toggle_keeps_unsaved_workspace_edit() {
        let layout = temp_layout();
        std::fs::write(layout.env_file(), "WORKSPACE=/tmp/old\n").unwrap();
        let mut page = EnvPage::default();
        page.load(&layout);
        page.workspace = form_text("/tmp/new");
        page.dirty = true;

        page.set_free_models_visible(true).unwrap();

        assert_eq!(page.workspace.text, "/tmp/new");
        assert!(page.dirty, "несохранённая правка WORKSPACE ждёт общей кнопки");
        let text = FileIo::read(&layout.env_file()).unwrap();
        assert!(text.contains("WORKSPACE=/tmp/old"));
        assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=0"));
    }

    #[test]
    fn env_save_keeps_comments_and_workspace() {
        let layout = temp_layout();
        std::fs::write(
            layout.env_file(),
            include_str!("../../../docker-opencode/.env.example"),
        )
        .unwrap();
        let mut page = EnvPage::default();
        page.load(&layout);
        page.workspace = form_text("/tmp/my project");
        page.dirty = true;
        page.save().unwrap();

        let text = FileIo::read(&layout.env_file()).unwrap();
        assert!(text.contains("WORKSPACE=\"/tmp/my project\""));
        assert!(text.contains("# Каталог кода, который монтируется в /workspace."));
        assert!(text.contains("OPENCODE_CONFIG="));
    }

    #[test]
    fn saving_env_remembers_workspace_in_settings() {
        let layout = temp_layout();
        std::fs::write(layout.env_file(), "WORKSPACE=\n").unwrap();
        let settings_path = std::env::temp_dir().join(format!(
            "ocbox-state-settings-{}-{}.json",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut state = State {
            dark: true,
            section: Section::Env,
            layout: Some(layout.clone()),
            project_label: String::new(),
            handle: None,
            models: ModelsPage::default(),
            proxy: ProxyPage::default(),
            env: EnvPage::default(),
            docker: DockerPage::default(),
            logs: LogsPage::new(State::initial_log_path()),
            settings: AppSettings::load_from(&settings_path),
            toast: None,
            pending_discard: false,
            pending_forget_workspace: None,
        };
        state.env.load(&layout);
        state.env.workspace = form_text("/tmp/chosen project");
        state.env.dirty = true;

        state.save_all();

        assert_eq!(
            state.settings.recent_workspaces(),
            [PathBuf::from("/tmp/chosen project")]
        );
        let reloaded = AppSettings::load_from(&settings_path);
        assert_eq!(
            reloaded.recent_workspaces(),
            state.settings.recent_workspaces(),
            "недавние каталоги переживают перезапуск приложения"
        );
    }
}
