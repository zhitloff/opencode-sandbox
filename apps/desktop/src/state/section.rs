//! Разделы приложения и их подписи для навигации и заголовков.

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
