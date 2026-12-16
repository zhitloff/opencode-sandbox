//! OpenCode Sandbox — a friendly desktop shell for opencode in an isolated
//! docker network. UI is built with Rune (the library used by opencode-rune).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod state;
mod theme;
mod ui;

use ocbox_core::ContainerStatus;
use rune::{App, AppSpec, Cx, El};
use state::{LogsTab, OpencodeTab, Section, State};

fn view(s: &State, cx: &mut Cx<State>) -> El {
    ui::view(s, cx)
}

fn demo_containers(s: &mut State) {
    s.docker.error = None;
    s.docker.containers = vec![
        ContainerStatus {
            service: "opencode".into(),
            name: "opencode".into(),
            state: "running".into(),
            status: "Up 12 minutes".into(),
            ports: "4096→4096/tcp".into(),
        },
        ContainerStatus {
            service: "proxy".into(),
            name: "opencode-proxy".into(),
            state: "running".into(),
            status: "Up 12 minutes".into(),
            ports: "4096→4096/tcp".into(),
        },
    ];
}

fn demo_logs() -> String {
    [
        "opencode  | server listening on http://0.0.0.0:4096",
        "opencode  | server password oIqQuLteybdE3wZ4BL6CobW-9geOKiqilLiBtlZtWok",
        "proxy     | /docker-entrypoint.sh: Configuration complete; ready for start up",
        "proxy     | 172.20.0.1 - - [request] GET / HTTP/1.1 200",
        "opencode  | provider lmstudio: model list refreshed (0 models)",
    ]
    .join("\n")
}

fn main() {
    rune::prewarm_gpu();
    let _ = rune::set_app_icon(include_bytes!("../../../packaging/icon.png").to_vec());
    let spec = AppSpec::<State> {
        scenes: &[
            ("overview", |s| {
                demo_containers(s);
                s.section = Section::Overview;
            }),
            ("docker", |s| {
                demo_containers(s);
                s.section = Section::Docker;
                s.docker.logs = demo_logs();
                s.docker.logs_visible = true;
            }),
            ("models", |s| s.section = Section::Opencode),
            ("proxy", |s| s.section = Section::Proxy),
            ("env", |s| s.section = Section::Env),
            ("environment", |s| {
                demo_containers(s);
                s.section = Section::Environment;
                s.environment.host = ocbox_core::HostInfo {
                    os: "macOS 15.0".into(),
                    kernel: "Darwin 24.0.0".into(),
                    architecture: "aarch64".into(),
                    docker_version: "27.3.1".into(),
                };
                s.environment.report = Some(ocbox_core::parse_system_report(
                    "@@SYSTEM@@\n\
hostname\topencode\n\
os\tUbuntu 24.04.1 LTS\n\
kernel\tLinux 6.8.0-45-generic\n\
arch\taarch64\n\
cpus\t8\n\
uptime\t93784\n\
user\troot\n\
workspace\t/workspace\n\
mem_total_kb\t8000000\n\
mem_available_kb\t5000000\n\
disk_total_kb\t100000000\n\
disk_used_kb\t20000000\n\
disk_available_kb\t80000000\n\
@@TOOLS@@\n\
tool\topencode\t/usr/local/bin/opencode\t1.2.3\n\
tool\tjava\t/usr/lib/jvm/temurin-21-jdk/bin/java\topenjdk version \"21.0.5\" 2024-10-15\n\
tool\tjavac\t/usr/lib/jvm/temurin-21-jdk/bin/javac\tjavac 21.0.5\n\
tool\tnode\t/usr/bin/node\tv22.11.0\n\
tool\tnpm\t/usr/bin/npm\t10.8.2\n\
tool\tpython3\t/usr/bin/python3\tPython 3.12.3\n\
tool\tgo\t/usr/local/go/bin/go\tgo version go1.23.4 linux/arm64\n\
tool\trustc\t/usr/local/cargo/bin/rustc\trustc 1.83.0 (5e1a79984 2024-11-26)\n\
tool\tcargo\t/usr/local/cargo/bin/cargo\tcargo 1.83.0 (5ffbef321 2024-10-29)\n\
tool\tgit\t/usr/bin/git\tgit version 2.43.0\n\
tool\tcmake\t\t\n\
@@ENV@@\n\
env\tJAVA_HOME=/usr/lib/jvm/temurin-21-jdk\n\
env\tPATH=/usr/local/go/bin:/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin\n\
env\tLANG=C.UTF-8\n",
                ));
            }),
            ("logs", |s| s.open_section(Section::Logs)),
            ("logs-opencode", |s| {
                s.open_section(Section::Logs);
                s.logs.tab = LogsTab::Opencode;
                s.logs.opencode.edit = rune::TextEdit::new(
                    "opencode  | server listening on http://0.0.0.0:4096\nopencode  | provider lmstudio: model list refreshed (0 models)",
                );
            }),
            ("logs-nginx", |s| {
                s.open_section(Section::Logs);
                s.logs.tab = LogsTab::Nginx;
                s.logs.nginx.edit = rune::TextEdit::new(
                    "proxy     | /docker-entrypoint.sh: Configuration complete; ready for start up\nproxy     | 172.20.0.1 - - [request] GET / HTTP/1.1 200",
                );
            }),
            ("light", |s| {
                demo_containers(s);
                s.dark = false;
            }),
            ("raw", |s| {
                s.section = Section::Opencode;
                s.models.enter_raw_mode();
            }),
            ("rules", |s| {
                s.section = Section::Opencode;
                s.models.tab = OpencodeTab::Permissions;
            }),
            ("password", |s| {
                demo_containers(s);
                s.section = Section::Docker;
                s.docker.password = Some("oIqQuLteybdE3wZ4BL6CobW-9geOKiqilLiBtlZtWok".into());
            }),
            ("offline", |s| {
                s.docker.containers.clear();
                s.docker.error = Some("Cannot connect to the Docker daemon".into());
            }),
        ],
        ..AppSpec::new("OpenCode Sandbox", (1220.0, 840.0), State::default, view)
    };

    let app = App::new(spec);
    let handle = app.handle();
    let ready = handle.clone();
    app.init(move || State::new(Some(handle)))
        .on_ready(move |_| {
            let handle = ready.clone();
            handle.update(|state, tx| {
                state.start_background();
                tx.instant();
            });
        })
        .on_key_capture(|state, event, _| {
            if event.is_command('s') {
                state.save_all();
                return true;
            }
            if event.is_command('r') {
                state.reload_configs();
                return true;
            }
            for (index, section) in Section::ALL.iter().enumerate() {
                let digit = char::from_digit(index as u32 + 1, 10).unwrap_or('1');
                if event.is_command(digit) {
                    state.open_section(*section);
                    return true;
                }
            }
            false
        })
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{
        DeleteTarget, EditorMode, EnvForm, ModelForm, PermissionForm, ProviderForm, RemoteModels,
        ServerForm,
    };
    use rune::{Env, Runtime};

    fn runtime() -> Runtime<State> {
        Runtime::new(State::default(), view, (1220.0, 840.0), Env::new(true, 1.0))
    }

    #[test]
    fn navigation_switches_sections() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("nav-D").expect("Docker nav item");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.section, Section::Docker);
    }

    #[test]
    fn environment_section_sits_above_logs_and_shows_report() {
        let mut rt = runtime();
        let environment = Section::ALL
            .iter()
            .position(|section| *section == Section::Environment)
            .expect("раздел «Окружение»");
        let logs = Section::ALL
            .iter()
            .position(|section| *section == Section::Logs)
            .expect("раздел «Логи»");
        assert_eq!(
            environment + 1,
            logs,
            "«Окружение» стоит прямо над «Логами»"
        );

        rt.state.section = Section::Environment;
        rt.state.environment.host.os = "macOS 15.0".into();
        rt.state.environment.report = Some(ocbox_core::parse_system_report(
            "@@SYSTEM@@\nhostname\topencode\nos\tUbuntu 24.04.1 LTS\n\
kernel\tLinux 6.8.0\narch\taarch64\ncpus\t8\nuptime\t60\n\
mem_total_kb\t8000000\nmem_available_kb\t5000000\n\
@@TOOLS@@\n\
tool\tjava\t/usr/lib/jvm/temurin-21-jdk/bin/java\topenjdk version \"21.0.5\"\n\
tool\tnpm\t/usr/bin/npm\t10.8.2\n\
@@ENV@@\nenv\tJAVA_HOME=/usr/lib/jvm/temurin-21-jdk\n",
        ));
        rt.frame(0.0);

        assert!(rt.find("nav-E").is_some(), "пункт меню «Окружение» есть");
        rt.find_by_role("button", "Обновить")
            .expect("кнопка обновления сведений");
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.click_by_role("button", "Скопировать");
        rt.frame(0.0);
        let copied = clipboard.text().unwrap_or_default();
        assert!(copied.contains("Ubuntu 24.04.1 LTS"));
        assert!(copied.contains("JDK · java"));
        assert!(copied.contains("JAVA_HOME=/usr/lib/jvm/temurin-21-jdk"));
    }

    #[test]
    fn logs_page_shows_journal_and_copies_it() {
        let mut rt = runtime();
        ocbox_core::AppLog::new(rt.state.logs.path.clone()).info("Проверочная запись журнала");
        rt.frame(0.0);
        let (x, y) = rt.find("nav-L").expect("пункт меню «Логи»");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);

        assert_eq!(rt.state.section, Section::Logs);
        assert!(
            rt.state.logs.edit.text.contains("Проверочная запись журнала"),
            "страница показывает свежие записи журнала"
        );
        let expected = rt.state.logs.edit.text.clone();
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.0);

        rt.click_by_role("button", "Скопировать");
        rt.frame(0.0);

        assert_eq!(
            clipboard.text().as_deref().map(String::as_str),
            Some(expected.as_str()),
            "журнал целиком уходит в буфер обмена"
        );
    }

    #[test]
    fn logs_page_has_app_opencode_and_nginx_tabs() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("nav-L").expect("пункт меню «Логи»");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.logs.tab, LogsTab::Application);
        assert!(rt.find("logs-tab-app").is_some());
        assert!(rt.find("logs-tab-opencode").is_some());
        assert!(rt.find("logs-tab-nginx").is_some());

        let (x, y) = rt.find("logs-tab-opencode").expect("вкладка opencode");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.logs.tab, LogsTab::Opencode);

        let (x, y) = rt.find("logs-tab-nginx").expect("вкладка nginx");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.logs.tab, LogsTab::Nginx);
    }

    #[test]
    fn container_logs_tab_copies_visible_text() {
        let mut rt = runtime();
        rt.state.section = Section::Logs;
        rt.state.logs.tab = LogsTab::Nginx;
        rt.state.logs.nginx.edit = rune::TextEdit::new("proxy | ready");
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.0);

        assert!(rt.find_by_role("button", "Обновить").is_ok());
        rt.click_by_role("button", "Скопировать");
        rt.frame(0.0);

        assert_eq!(
            clipboard.text().as_deref().map(String::as_str),
            Some("proxy | ready"),
            "вкладка контейнера копирует свои логи"
        );
    }

    #[test]
    fn docker_page_copies_known_password_to_clipboard() {
        let mut rt = runtime();
        demo_containers(&mut rt.state);
        rt.state.section = Section::Docker;
        rt.state.docker.password = Some("secret-pass".into());
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.0);

        rt.click_by_role("button", "Скопировать");
        rt.frame(0.0);

        assert_eq!(
            clipboard.text().as_deref().map(String::as_str),
            Some("secret-pass")
        );
    }

    #[test]
    fn opencode_tabs_switch_content() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.frame(0.0);
        let (x, y) = rt.find("tab-rules").expect("permissions tab");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.models.tab, OpencodeTab::Permissions);
    }

    #[test]
    fn theme_toggle_flips_appearance() {
        let mut rt = runtime();
        rt.frame(0.0);
        let before = rt.state.dark;
        let (x, y) = rt.find("theme-toggle").expect("theme toggle");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_ne!(rt.state.dark, before);
    }

    #[test]
    fn editing_model_name_marks_page_dirty() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = true;
        provider.models.push(ModelForm::blank());
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.state.models.dirty = false;
        rt.frame(0.0);

        rt.try_focus_by_role("textbox", "Имя")
            .expect("model name field");
        rt.paste("Qwen");
        rt.frame(0.0);

        assert_eq!(rt.state.models.providers[0].models[0].name.text, "Qwen");
        assert!(
            rt.state.models.dirty,
            "правка поля помечает страницу изменённой"
        );
        let save = rt.find_by_role("button", "Сохранить").expect("save button");
        assert!(!save.disabled, "кнопка «Сохранить» становится активной");
    }

    #[test]
    fn provider_settings_are_locked_until_edit() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = false;
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.frame(0.0);

        assert!(!rt.state.models.providers[0].editing);
        rt.click_by_role("button", "Редактировать");
        assert!(rt.state.models.providers[0].editing);
        rt.click_by_role("button", "Готово");
        assert!(!rt.state.models.providers[0].editing);
    }

    #[test]
    fn permission_rules_are_locked_until_edit() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.tab = OpencodeTab::Permissions;
        rt.state.models.permissions = vec![PermissionForm::blank()];
        rt.frame(0.0);

        assert!(!rt.state.models.permissions_editing);
        assert!(
            rt.try_focus_by_role("textbox", "Ресурс").is_err(),
            "правило закрыто до «Редактировать»"
        );
        let add = rt
            .find_by_role("button", "Добавить правило")
            .expect("add rule button");
        assert!(add.disabled, "«Добавить правило» выключена до правки");

        rt.click_by_role("button", "Редактировать");
        rt.frame(0.0);
        assert!(rt.state.models.permissions_editing);
        let add = rt
            .find_by_role("button", "Добавить правило")
            .expect("add rule button");
        assert!(!add.disabled, "в режиме правки правило можно добавить");

        rt.click_by_role("button", "Добавить правило");
        assert_eq!(rt.state.models.permissions.len(), 2);
        assert!(rt.state.models.dirty, "новое правило ждёт «Сохранить»");

        rt.click_by_role("button", "Готово");
        assert!(!rt.state.models.permissions_editing);
        assert!(rt.state.models.dirty, "правки остаются до сохранения");
    }

    #[test]
    fn save_button_is_enabled_only_with_changes() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        rt.state.models.dirty = false;
        rt.state.proxy.dirty = false;
        rt.state.env.dirty = false;
        rt.frame(0.0);
        let save = rt.find_by_role("button", "Сохранить").expect("save button");
        assert!(save.disabled, "кнопка «Сохранить» выключена без изменений");

        // Нажатие «Добавить провайдера» — это уже несохранённое изменение.
        rt.click_by_role("button", "Добавить провайдера");
        assert!(rt.state.models.dirty);
        let save = rt.find_by_role("button", "Сохранить").expect("save button");
        assert!(!save.disabled, "кнопка «Сохранить» включается при правках");
    }

    #[test]
    fn deleting_provider_waits_for_confirmation() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = true;
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.state.models.dirty = false;
        rt.frame(0.0);

        rt.click_by_role("button", "Удалить");
        rt.frame(0.0);
        assert_eq!(
            rt.state.models.pending_delete,
            Some(DeleteTarget::Provider { index: 0 }),
            "«Удалить» только спрашивает подтверждение"
        );
        assert_eq!(
            rt.state.models.providers.len(),
            1,
            "до подтверждения провайдер остаётся на месте"
        );

        rt.click_by_role("button", "Отмена");
        rt.frame(0.0);
        assert!(rt.state.models.pending_delete.is_none());
        assert_eq!(
            rt.state.models.providers.len(),
            1,
            "«Отмена» ничего не удаляет"
        );
        assert!(!rt.state.models.dirty);
    }

    #[test]
    fn confirming_deletion_removes_provider() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = true;
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.frame(0.0);

        rt.click_by_role("button", "Удалить");
        rt.frame(0.0);
        rt.click_by_role_in("delete-dialog", "button", "Удалить провайдера");
        rt.frame(0.0);

        assert!(rt.state.models.providers.is_empty());
        assert!(rt.state.models.pending_delete.is_none());
        assert!(
            rt.state.models.dirty,
            "удаление вступает в силу после «Сохранить»"
        );
    }

    #[test]
    fn models_endpoint_is_locked_until_edit() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = false;
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.frame(0.0);

        assert!(
            rt.try_focus_by_role("textbox", "Models endpoint").is_err(),
            "до «Редактировать» поле endpoint закрыто"
        );

        rt.click_by_role("button", "Редактировать");
        rt.frame(0.0);
        rt.try_focus_by_role("textbox", "Models endpoint")
            .expect("поле endpoint");
        rt.paste("custom");
        rt.frame(0.0);
        assert_ne!(
            rt.state.models.providers[0].endpoint.text, "/models",
            "после «Редактировать» поле открыто"
        );
    }

    #[test]
    fn provider_can_fetch_and_add_server_models() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        let mut provider = ProviderForm::blank();
        provider.editing = true;
        provider.models.push(ModelForm::from_remote("already-here"));
        provider.remote = RemoteModels::Loaded(vec!["already-here".into(), "fresh-model".into()]);
        rt.state.models.providers = vec![provider];
        rt.state.models.selected = 0;
        rt.state.models.dirty = false;
        rt.frame(0.0);

        assert!(
            rt.try_focus_by_role("textbox", "Models endpoint").is_ok(),
            "после Base URL есть поле endpoint"
        );
        assert!(
            rt.find_by_role("button", "Получить список").is_ok(),
            "рядом с полем есть кнопка запроса"
        );

        rt.click_by_role("button", "Добавить");
        rt.frame(0.0);
        let provider = &rt.state.models.providers[0];
        assert_eq!(
            provider.models.len(),
            2,
            "существующая модель не дублируется"
        );
        assert_eq!(provider.models[1].id.text, "fresh-model");
        assert!(rt.state.models.dirty, "добавление ждёт сохранения");
    }

    #[test]
    fn server_fields_are_locked_until_edit() {
        let mut rt = runtime();
        rt.state.section = Section::Proxy;
        let mut server = ServerForm::blank();
        server.editing = false;
        rt.state.proxy.servers = vec![server];
        rt.state.proxy.selected = 0;
        rt.state.proxy.dirty = false;
        rt.frame(0.0);

        assert!(!rt.state.proxy.servers[0].editing);
        assert!(
            rt.try_focus_by_role("textbox", "listen").is_err(),
            "listen закрыт до «Редактировать»"
        );
        let add = rt
            .find_by_role("button", "Добавить location")
            .expect("add location button");
        assert!(add.disabled, "«Добавить location» выключена до правки");

        rt.click_by_role("button", "Редактировать");
        rt.frame(0.0);
        assert!(rt.state.proxy.servers[0].editing);
        let add = rt
            .find_by_role("button", "Добавить location")
            .expect("add location button");
        assert!(!add.disabled);

        rt.click_by_role("button", "Добавить location");
        assert_eq!(rt.state.proxy.servers[0].locations.len(), 2);
        assert!(rt.state.proxy.dirty, "новый location ждёт «Сохранить»");

        rt.click_by_role("button", "Готово");
        assert!(!rt.state.proxy.servers[0].editing);
        assert!(rt.state.proxy.dirty, "правки остаются до сохранения");
    }

    #[test]
    fn deleting_rule_waits_for_confirmation() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.tab = OpencodeTab::Permissions;
        rt.state.models.permissions = vec![PermissionForm::blank()];
        rt.state.models.permissions_editing = true;
        rt.state.models.dirty = false;
        rt.frame(0.0);

        rt.click_by_role("button", "Удалить");
        rt.frame(0.0);
        assert_eq!(
            rt.state.models.pending_delete,
            Some(DeleteTarget::Permission { index: 0 }),
            "«Удалить» только спрашивает подтверждение"
        );
        assert_eq!(
            rt.state.models.permissions.len(),
            1,
            "до подтверждения правило остаётся на месте"
        );
        assert!(!rt.state.models.dirty);

        rt.click_by_role_in("delete-dialog", "button", "Удалить правило");
        rt.frame(0.0);
        assert!(rt.state.models.permissions.is_empty());
        assert!(rt.state.models.pending_delete.is_none());
        assert!(
            rt.state.models.dirty,
            "удаление вступает в силу после «Сохранить»"
        );
    }

    #[test]
    fn deleting_server_waits_for_confirmation() {
        let mut rt = runtime();
        rt.state.section = Section::Proxy;
        let mut server = ServerForm::blank();
        server.editing = true;
        server.locations.clear();
        rt.state.proxy.servers = vec![server];
        rt.state.proxy.selected = 0;
        rt.state.proxy.dirty = false;
        rt.frame(0.0);

        rt.click_by_role("button", "Удалить");
        rt.frame(0.0);
        assert_eq!(
            rt.state.proxy.pending_delete,
            Some(0),
            "«Удалить» только спрашивает подтверждение"
        );
        assert_eq!(
            rt.state.proxy.servers.len(),
            1,
            "до подтверждения сервер остаётся на месте"
        );
        assert!(!rt.state.proxy.dirty);

        rt.click_by_role_in("server-delete-dialog", "button", "Удалить сервер");
        rt.frame(0.0);
        assert!(rt.state.proxy.servers.is_empty());
        assert!(rt.state.proxy.pending_delete.is_none());
        assert!(
            rt.state.proxy.dirty,
            "удаление вступает в силу после «Сохранить»"
        );
    }

    #[test]
    fn cancel_button_asks_before_discarding_changes() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        rt.state.models.dirty = true;
        rt.state.proxy.dirty = false;
        rt.state.env.dirty = false;
        rt.frame(0.0);

        let cancel = rt
            .find_by_role("button", "Отменить")
            .expect("отмена правок");
        assert!(!cancel.disabled, "кнопка доступна, пока есть правки");
        rt.click_by_role("button", "Отменить");
        rt.frame(0.0);
        assert!(rt.state.pending_discard);
        assert!(
            rt.state.models.dirty,
            "до подтверждения правки остаются на месте"
        );

        rt.click_by_role("button", "Вернуться");
        rt.frame(0.0);
        assert!(!rt.state.pending_discard);
        assert!(rt.state.models.dirty);
    }

    #[test]
    fn confirming_cancel_discards_unsaved_edits() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.mode = EditorMode::Form;
        rt.state.models.dirty = true;
        rt.state.proxy.dirty = false;
        rt.state.env.dirty = false;
        rt.frame(0.0);

        rt.click_by_role("button", "Отменить");
        rt.frame(0.0);
        rt.click_by_role_in("discard-dialog", "button", "Отменить изменения");
        rt.frame(0.0);

        assert!(!rt.state.models.dirty);
        assert!(!rt.state.pending_discard);
    }

    #[test]
    fn models_page_toggles_free_models_in_env() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.tab = OpencodeTab::Models;
        rt.state.models.mode = EditorMode::Form;

        let dir = std::env::temp_dir().join(format!(
            "ocbox-free-models-ui-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let layout = ocbox_core::ProjectLayout::new(dir);
        std::fs::write(layout.env_file(), "WORKSPACE=/tmp/project\n").unwrap();
        rt.state.env.load(&layout);
        rt.frame(0.0);

        let (x, y) = rt
            .find("free-models-toggle")
            .expect("переключатель бесплатных моделей");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);

        assert!(rt.state.env.free_models_visible());
        assert_eq!(
            rt.state.models.pending_free_models_restart,
            Some(false),
            "после переключения спрашиваем подтверждение перезапуска"
        );
        assert!(
            rt.find("free-models-restart-dialog").is_some(),
            "показано модальное окно"
        );
        let text = std::fs::read_to_string(layout.env_file()).unwrap();
        assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=0"));

        rt.click_by_role_in("free-models-restart-dialog", "button", "Позже");
        rt.frame(0.0);
        assert!(rt.state.models.pending_free_models_restart.is_none());
        assert!(rt.find("free-models-restart-dialog").is_none());
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|toast| toast.text.contains("перезапустите opencode")),
            "после «Позже» остаётся напоминание перезапустить opencode"
        );
    }

    #[test]
    fn cancelling_free_models_toggle_restores_env() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.tab = OpencodeTab::Models;
        rt.state.models.mode = EditorMode::Form;

        let dir = std::env::temp_dir().join(format!(
            "ocbox-free-models-cancel-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let layout = ocbox_core::ProjectLayout::new(dir);
        std::fs::write(layout.env_file(), "WORKSPACE=/tmp/project\n").unwrap();
        rt.state.env.load(&layout);
        rt.frame(0.0);

        let (x, y) = rt
            .find("free-models-toggle")
            .expect("переключатель бесплатных моделей");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert!(rt.state.env.free_models_visible());

        rt.click_by_role_in("free-models-restart-dialog", "button", "Отмена");
        rt.frame(0.0);
        assert!(!rt.state.env.free_models_visible());
        assert!(rt.state.models.pending_free_models_restart.is_none());
        assert!(rt.find("free-models-restart-dialog").is_none());
        let text = std::fs::read_to_string(layout.env_file()).unwrap();
        assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=1"));
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|toast| toast.text.contains("отменено"))
        );
    }

    #[test]
    fn confirming_free_models_restart_closes_dialog() {
        let mut rt = runtime();
        rt.state.section = Section::Opencode;
        rt.state.models.tab = OpencodeTab::Models;
        rt.state.models.mode = EditorMode::Form;

        let dir = std::env::temp_dir().join(format!(
            "ocbox-free-models-restart-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let layout = ocbox_core::ProjectLayout::new(dir);
        std::fs::write(layout.env_file(), "WORKSPACE=/tmp/project\n").unwrap();
        rt.state.env.load(&layout);
        rt.frame(0.0);

        let (x, y) = rt
            .find("free-models-toggle")
            .expect("переключатель бесплатных моделей");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert!(rt.state.models.pending_free_models_restart.is_some());

        rt.click_by_role_in(
            "free-models-restart-dialog",
            "button",
            "Перезапустить opencode",
        );
        rt.frame(0.0);
        assert!(rt.state.models.pending_free_models_restart.is_none());
        assert!(rt.find("free-models-restart-dialog").is_none());
    }

    #[test]
    fn docker_page_offers_recreate_opencode() {
        let mut rt = runtime();
        demo_containers(&mut rt.state);
        rt.state.section = Section::Docker;
        rt.frame(0.0);
        rt.find_by_role("button", "Пересоздать opencode")
            .expect("кнопка пересоздания opencode в Docker");
    }

    #[test]
    fn env_page_offers_folder_picker_and_default_reset() {
        let mut rt = runtime();
        rt.state.section = Section::Env;
        rt.state.env.workspace = rune::TextEdit::new("/tmp/custom-project");
        rt.state.env.dirty = false;
        rt.frame(0.0);

        rt.find_by_role("button", "Выбрать папку…")
            .expect("кнопка выбора каталога");

        rt.click_by_role("button", "Вернуть по умолчанию");
        rt.frame(0.0);

        let default = ocbox_core::config::default_workspace_dir();
        assert_eq!(
            rt.state.env.workspace.text, default.to_string_lossy(),
            "сброс возвращает каталог по умолчанию"
        );
        assert!(rt.state.env.dirty, "сброс ждёт «Сохранить»");
        let reset = rt
            .find_by_role("button", "Вернуть по умолчанию")
            .expect("кнопка сброса");
        assert!(reset.disabled, "на значении по умолчанию сброс не нужен");
    }

    #[test]
    fn env_page_hides_managed_variables() {
        let mut rt = runtime();
        rt.state.section = Section::Env;
        rt.state.env.entries = ["OPENCODE_CONFIG", "OPENCODE_DATA"]
            .iter()
            .map(|key| EnvForm {
                key: rune::TextEdit::new(*key),
                value: rune::TextEdit::new("/Users/you/.opencode-sandbox"),
                leading: Vec::new(),
            })
            .collect();
        rt.frame(0.0);

        assert!(
            rt.try_focus_by_role("textbox", "Ключ").is_err(),
            "служебные переменные не показываются в форме"
        );
        assert!(
            rt.find_by_role("button", "Добавить").is_err(),
            "добавить переменную из формы нельзя — только в режиме «.env»"
        );
        rt.find_by_role("button", "Выбрать папку…")
            .expect("рабочий каталог остаётся на странице");
    }

    #[test]
    fn env_page_lists_recent_workspaces_and_picks_them() {
        let mut rt = runtime();
        rt.state.section = Section::Env;
        rt.state.env.workspace = rune::TextEdit::new("/tmp/current-project");
        rt.state.env.dirty = false;

        let settings_path =
            std::env::temp_dir().join(format!("ocbox-recent-ui-{}.json", std::process::id()));
        let mut settings = ocbox_core::AppSettings::load_from(&settings_path);
        settings.remember(std::path::Path::new("/tmp/previous/project"));
        rt.state.settings = settings;
        rt.frame(0.0);

        rt.click_by_role_in("recent-0", "button", "Выбрать");
        rt.frame(0.0);

        assert_eq!(
            rt.state.env.workspace.text, "/tmp/previous/project",
            "«Выбрать» подставляет путь из таблицы"
        );
        assert!(rt.state.env.dirty, "выбор ждёт «Сохранить»");
    }

    #[test]
    fn env_page_deletes_recent_workspace_from_table() {
        let mut rt = runtime();
        rt.state.section = Section::Env;
        rt.state.env.workspace = rune::TextEdit::new("/tmp/current-project");

        let settings_path = std::env::temp_dir().join(format!(
            "ocbox-recent-delete-ui-{}.json",
            std::process::id()
        ));
        let mut settings = ocbox_core::AppSettings::load_from(&settings_path);
        settings.remember(std::path::Path::new("/tmp/previous/project"));
        settings.remember(std::path::Path::new("/tmp/older/project"));
        rt.state.settings = settings;
        rt.frame(0.0);

        rt.click_by_role_in("recent-0", "button", "Удалить");
        rt.frame(0.0);
        assert_eq!(
            rt.state.pending_forget_workspace,
            Some(0),
            "«Удалить» сначала спрашивает подтверждение"
        );
        assert_eq!(
            rt.state.settings.recent_workspaces().len(),
            2,
            "до подтверждения каталог остаётся в списке"
        );

        rt.click_by_role_in("recent-delete-dialog", "button", "Отмена");
        rt.frame(0.0);
        assert!(rt.state.pending_forget_workspace.is_none());
        assert_eq!(
            rt.state.settings.recent_workspaces().len(),
            2,
            "«Отмена» ничего не удаляет"
        );

        rt.click_by_role_in("recent-0", "button", "Удалить");
        rt.frame(0.0);
        rt.click_by_role_in("recent-delete-dialog", "button", "Удалить");
        rt.frame(0.0);

        assert_eq!(
            rt.state.settings.recent_workspaces(),
            [std::path::PathBuf::from("/tmp/previous/project")],
            "подтверждение убирает только выбранную строку"
        );
        assert!(rt.state.pending_forget_workspace.is_none());
        assert_eq!(
            rt.state.env.workspace.text, "/tmp/current-project",
            "удаление из списка не меняет выбранный каталог"
        );
    }
}
