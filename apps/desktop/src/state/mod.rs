//! Application state and all side effects (files, docker, background tasks).

use std::path::PathBuf;

use ocbox_core::{AppLog, AppSettings, ProjectLayout, short_path};
use rune::{AppHandle, TextEdit};

mod docker;
mod env;
mod environment;
mod logs;
mod models;
mod proxy;
mod section;
#[cfg(test)]
mod tests;

pub use docker::{DockerAction, DockerPage};
pub use env::EnvPage;
#[cfg(test)]
pub use env::EnvForm;
pub use environment::EnvironmentPage;
pub use logs::{LogsPage, LogsTab};
pub use models::{
    DeleteTarget, EditorMode, ModelForm, ModelsPage, OpencodeTab, PermissionForm, ProviderForm,
    RemoteModels,
};
pub use proxy::{LocationForm, ProxyPage, ServerForm};
pub use section::Section;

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
    pub environment: EnvironmentPage,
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
            environment: EnvironmentPage::default(),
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
        if section == Section::Environment {
            self.refresh_environment();
        }
    }

    /// Переключает вкладку страницы «Логи» и подгружает её содержимое.
    pub fn open_logs_tab(&mut self, tab: LogsTab) {
        self.logs.tab = tab;
        self.refresh_logs_tab(tab);
    }

    pub fn any_dirty(&self) -> bool {
        self.models.dirty || self.proxy.dirty || self.env.dirty
    }

    pub fn section_dirty(&self, section: Section) -> bool {
        match section {
            Section::Opencode => self.models.dirty,
            Section::Proxy => self.proxy.dirty,
            Section::Env => self.env.dirty,
            Section::Overview | Section::Docker | Section::Environment | Section::Logs => false,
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
                if ensure
                    && let Err(error) = layout.ensure_ready()
                {
                    self.log_error(format!("Подготовка проекта: {error}"));
                    self.set_toast(error.to_string(), false);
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
        if self.section == Section::Environment {
            self.refresh_environment();
        }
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

    /// Закрывает окно «Перезапустить opencode?» без перезапуска и напоминает,
    /// что настройка вступит в силу после пересоздания контейнера.
    pub fn dismiss_free_models_restart(&mut self) {
        if self.models.pending_free_models_restart.take().is_none() {
            return;
        }
        self.set_toast(
            if self.env.free_models_visible() {
                "Бесплатные модели OpenCode включены — перезапустите opencode в разделе Docker"
            } else {
                "Бесплатные модели OpenCode скрыты — перезапустите opencode в разделе Docker"
            },
            true,
        );
    }

    /// Отменяет переключение бесплатных моделей и возвращает прежнее значение в `.env`.
    pub fn cancel_free_models_restart(&mut self) {
        let Some(previous) = self.models.pending_free_models_restart.take() else {
            return;
        };
        match self.env.set_free_models_visible(previous) {
            Ok(()) => {
                self.log_info("Переключение бесплатных моделей OpenCode отменено");
                self.set_toast("Переключение бесплатных моделей OpenCode отменено", true);
            }
            Err(error) => {
                let message = format!("Не удалось вернуть настройку .env: {error}");
                self.log_error(&message);
                self.set_toast(message, false);
            }
        }
    }

    /// Подтверждает перезапуск: пересоздаёт opencode, чтобы он перечитал `.env`.
    pub fn confirm_free_models_restart(&mut self) {
        self.models.pending_free_models_restart = None;
        self.start_action(DockerAction::RestartOpencode);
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

}

impl crate::ui::PageDirty for State {
    fn mark_page_dirty(&mut self) {
        match self.section {
            Section::Opencode => self.models.dirty = true,
            Section::Proxy => self.proxy.dirty = true,
            Section::Env => self.env.dirty = true,
            Section::Overview | Section::Docker | Section::Environment | Section::Logs => {}
        }
    }
}

pub(crate) fn form_text(value: &str) -> TextEdit {
    TextEdit::new(value)
}
