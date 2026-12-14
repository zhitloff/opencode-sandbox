use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use ocbox_core::{AppSettings, FileIo, ProjectLayout};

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
        include_str!("../../../../docker-opencode/nginx-proxy.conf"),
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
        include_str!("../../../../docker-opencode/nginx-proxy.conf"),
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

    assert!(
        !page.free_models_visible(),
        "без ключа compose скрывает модели"
    );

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
    assert!(
        page.dirty,
        "несохранённая правка WORKSPACE ждёт общей кнопки"
    );
    let text = FileIo::read(&layout.env_file()).unwrap();
    assert!(text.contains("WORKSPACE=/tmp/old"));
    assert!(text.contains("OPENCODE_DISABLE_FREE_MODELS=0"));
}

#[test]
fn env_save_keeps_comments_and_workspace() {
    let layout = temp_layout();
    std::fs::write(
        layout.env_file(),
        include_str!("../../../../docker-opencode/.env.example"),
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
