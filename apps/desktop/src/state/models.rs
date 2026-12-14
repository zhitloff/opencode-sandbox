//! Models and permissions page: forms over `opencode.json`.

use std::path::PathBuf;

use ocbox_core::{
    CommandResult, DockerService, FileIo, Model, OpencodeDocument, Permission, ProjectLayout,
    Provider,
};
use rune::TextEdit;

use super::{State, form_text};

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
    /// Текст в raw-редакторе на момент входа в него — чтобы отличать
    /// переключение режима от реальной правки.
    raw_baseline: String,
    pub dirty: bool,
    pub error: Option<String>,
    pub load_error: Option<String>,
    /// Удаление ждёт подтверждения в модальном окне.
    pub pending_delete: Option<DeleteTarget>,
    /// Переключатель бесплатных моделей ждёт подтверждения перезапуска opencode.
    /// Хранит прежнее значение, чтобы «Отмена» вернула переключатель назад.
    pub pending_free_models_restart: Option<bool>,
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
                if let Some(form) = self.providers.get_mut(provider)
                    && model < form.models.len()
                {
                    form.models.remove(model);
                    self.dirty = true;
                }
            }
            Some(DeleteTarget::Permission { index })
                if index < self.permissions.len() =>
            {
                self.permissions.remove(index);
                self.dirty = true;
            }
            Some(DeleteTarget::Permission { .. }) => {}
            None => {}
        }
    }

    pub fn load(&mut self, layout: &ProjectLayout) {
        self.layout = Some(layout.clone());
        self.pending_delete = None;
        self.pending_free_models_restart = None;
        let path = layout.opencode_json();
        let text = match FileIo::read(&path) {
            Ok(text) => text,
            Err(error) => {
                self.doc = None;
                self.load_error = Some(error.to_string());
                self.raw = form_text("");
                self.raw_baseline.clear();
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
                self.raw_baseline = text;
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
        self.raw_baseline = raw_text.to_string();
        self.doc = Some(document);
        self.dirty = false;
        self.error = None;
    }

    pub fn enter_raw_mode(&mut self) {
        if let Some(mut document) = self.doc.clone() {
            if let Err(error) = Self::apply_forms_into(self, &mut document) {
                self.error = Some(error);
                return;
            }
            let rendered = document.render();
            self.raw = form_text(&rendered);
            self.raw_baseline = rendered;
            self.doc = Some(document);
            self.error = None;
        }
        self.package_open = None;
        self.mode = EditorMode::Raw;
    }

    pub fn enter_form_mode(&mut self) {
        let was_dirty = self.dirty;
        let raw_changed = self.raw.text != self.raw_baseline;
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
        self.dirty = was_dirty || raw_changed;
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
        document
            .apply(&providers, &permissions)
            .map_err(|error| error.to_string())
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

impl State {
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

/// Короткое сообщение об ошибке запроса: тело HTML-ошибки в UI не помещается.
pub(super) fn fetch_error(result: &CommandResult) -> String {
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
