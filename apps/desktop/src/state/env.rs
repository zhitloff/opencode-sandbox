//! Workspace page: forms over `.env`.

use std::path::PathBuf;

use ocbox_core::{EnvDocument, EnvEntry, FileIo, ProjectLayout, short_path};
use rune::TextEdit;

use super::form_text;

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
                self.doc = None;
                self.entries.clear();
                self.workspace = form_text("");
                self.dirty = false;
                self.error = None;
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
        let value = if visible { "0" } else { "1" };
        document.set(FREE_MODELS_KEY, value);
        let rendered = document.render();
        FileIo::write(&path, &rendered).map_err(|error| error.to_string())?;
        // Не пересобираем все поля формы: в них могут быть несохранённые
        // правки, которые переключатель не должен молча затирать.
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.key.text.trim() == FREE_MODELS_KEY)
        {
            entry.value = form_text(value);
        } else {
            let leading = document
                .entry(FREE_MODELS_KEY)
                .map(|entry| entry.leading.clone())
                .unwrap_or_default();
            self.entries.insert(
                0,
                EnvForm {
                    key: form_text(FREE_MODELS_KEY),
                    value: form_text(value),
                    leading,
                },
            );
        }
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
        std::fs::create_dir_all(&path)
            .map_err(|error| format!("Не удалось создать {}: {error}", short_path(&path)))?;
        self.set_workspace(&path);
        Ok(())
    }

    /// Уже выбран каталог по умолчанию — кнопку сброса можно не показывать активной.
    pub fn workspace_is_default(&self) -> bool {
        let default = ocbox_core::config::default_workspace_dir();
        self.workspace.text.trim() == default.to_string_lossy().trim()
    }
}
