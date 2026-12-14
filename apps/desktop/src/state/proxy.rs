//! Proxy page: forms over `nginx-proxy.conf` servers and locations.

use std::path::PathBuf;

use ocbox_core::{FileIo, LocationVm, NginxDocument, ProjectLayout, ServerVm};
use rune::TextEdit;

use super::{EditorMode, form_text};

#[derive(Default)]
pub struct ProxyPage {
    pub layout: Option<ProjectLayout>,
    pub mode: EditorMode,
    pub doc: Option<NginxDocument>,
    pub servers: Vec<ServerForm>,
    pub selected: usize,
    pub raw: TextEdit,
    /// Текст в raw-редакторе на момент входа в него — чтобы отличать
    /// переключение режима от реальной правки.
    raw_baseline: String,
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
                self.raw_baseline.clear();
                self.servers.clear();
                self.dirty = false;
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
                self.raw_baseline = text;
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
        self.raw_baseline = raw_text.to_string();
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

    pub fn enter_raw_mode(&mut self) {
        if let Some(mut document) = self.doc.clone() {
            let servers = match self.server_vms() {
                Ok(servers) => servers,
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            };
            if let Err(error) = document.apply(&servers) {
                self.error = Some(error.to_string());
                return;
            }
            let rendered = document.render();
            self.raw = form_text(&rendered);
            self.raw_baseline = rendered;
            self.doc = Some(document);
            self.error = None;
        }
        self.mode = EditorMode::Raw;
    }

    pub fn enter_form_mode(&mut self) {
        let was_dirty = self.dirty;
        let raw_changed = self.raw.text != self.raw_baseline;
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
        self.dirty = was_dirty || raw_changed;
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
