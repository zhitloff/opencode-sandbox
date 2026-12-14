//! OpenCode page: providers with their models and the agent's permission rules.

use crate::theme::Theme;
use rune::{Align, El, ScrollSpec, Shadow, Side, TextEdit, col, row, text};

use crate::state::{
    DeleteTarget, EditorMode, ModelForm, OpencodeTab, PermissionForm, ProviderForm, RemoteModels,
    Section, State,
};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.0).padding(24.0).child(tabs(s, t));

    if let Some(error) = &s.models.load_error {
        page = page.child(error_row(
            t,
            &format!("Не удалось прочитать opencode.json: {error}"),
        ));
    }
    if let Some(error) = &s.models.error {
        page = page.child(error_row(t, error));
    }

    match s.models.tab {
        OpencodeTab::Models => {
            page = page.child(models_top_bar(s, t));
            match s.models.mode {
                EditorMode::Raw => {
                    page = page.child(raw_card(s, t));
                }
                EditorMode::Form => {
                    page = page.child(editor(s, t));
                }
            }
        }
        OpencodeTab::Permissions => {
            page = page.child(permissions(s, t));
        }
    }
    page
}

fn tabs(s: &State, t: Theme) -> El {
    page_tabs(
        t,
        [
            page_tab(
                t,
                "tab-models",
                "Модели",
                s.models.tab == OpencodeTab::Models,
                |s: &mut State| {
                    s.models.tab = OpencodeTab::Models;
                    s.models.package_open = None;
                },
            ),
            page_tab(
                t,
                "tab-rules",
                "Правила доступа",
                s.models.tab == OpencodeTab::Permissions,
                |s: &mut State| {
                    s.models.tab = OpencodeTab::Permissions;
                    s.models.package_open = None;
                },
            ),
        ],
    )
}

/// Заголовок вкладки моделей и её действия: форма/JSON и новый провайдер.
fn models_top_bar(s: &State, t: Theme) -> El {
    let mode = segmented(
        t,
        [
            segment(
                t,
                "Форма",
                s.models.mode == EditorMode::Form,
                |s: &mut State| {
                    if s.models.mode == EditorMode::Raw {
                        s.models.enter_form_mode();
                    }
                    s.models.package_open = None;
                },
            ),
            segment(
                t,
                "JSON",
                s.models.mode == EditorMode::Raw,
                |s: &mut State| {
                    if s.models.mode == EditorMode::Form {
                        s.models.enter_raw_mode();
                    }
                    s.models.package_open = None;
                },
            ),
        ],
    );
    let mut right = row()
        .gap(12.0)
        .center_y()
        .child(free_models_toggle(s, t))
        .child(mode);
    if s.models.mode == EditorMode::Form {
        right = right.child(button(
            "Добавить провайдера",
            ButtonKind::Primary,
            true,
            t,
            |s: &mut State| {
                let index = s.models.providers.len();
                s.models.providers.push(ProviderForm::blank());
                s.models.select_provider(index);
                s.models.dirty = true;
            },
        ));
    }
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .child(match s.models.mode {
            EditorMode::Form => card_title(
                t,
                "Провайдеры и модели",
                "Ключ, адрес OpenAI-совместимого API и список моделей каждого сервера.",
            ),
            EditorMode::Raw => card_title(
                t,
                "opencode.json целиком",
                "Полный файл — на случай, когда формы не хватает.",
            ),
        })
        .child(right)
}

/// Компактный переключатель бесплатных моделей самого OpenCode в верхней
/// строке вкладки. Живёт в `.env`, поэтому сохраняется сразу и требует
/// пересоздания контейнера, чтобы попасть в окружение opencode.
fn free_models_toggle(s: &State, t: Theme) -> El {
    let visible = s.env.free_models_visible();
    row()
        .gap(8.0)
        .center_y()
        .child(
            col()
                .gap(1.0)
                .items_end()
                .child(
                    text("Бесплатные модели OpenCode".to_string())
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(
                    text("после перезапуска opencode".to_string())
                        .font(TINY)
                        .color(t.text_secondary.alpha(0.7)),
                ),
        )
        .child(switch(
            t,
            "free-models-toggle",
            "Показывать бесплатные модели OpenCode",
            visible,
            true,
            |s: &mut State| {
                let previous = s.env.free_models_visible();
                let visible = !previous;
                match s.env.set_free_models_visible(visible) {
                    Ok(()) => {
                        s.log_info(if visible {
                            "Бесплатные модели OpenCode включены"
                        } else {
                            "Бесплатные модели OpenCode скрыты"
                        });
                        s.models.pending_free_models_restart = Some(previous);
                    }
                    Err(error) => {
                        s.log_error(format!("Не удалось сохранить .env: {error}"));
                        s.set_toast(format!("Не удалось сохранить .env: {error}"), false)
                    }
                }
            },
        ))
}

fn editor(s: &State, t: Theme) -> El {
    let Some(provider) = s.models.providers.get(s.models.selected) else {
        return card(t)
            .child(card_title(
                t,
                "Пока нет провайдеров",
                "Добавьте LM Studio, llama-server или любой OpenAI-совместимый сервер.",
            ))
            .child(
                col()
                    .w_full()
                    .center()
                    .padding(28.0)
                    .radius(10.0)
                    .fill(t.control_track)
                    .child(button(
                        "Добавить провайдера",
                        ButtonKind::Primary,
                        true,
                        t,
                        |s: &mut State| {
                            let index = s.models.providers.len();
                            s.models.providers.push(ProviderForm::blank());
                            s.models.select_provider(index);
                            s.models.dirty = true;
                        },
                    )),
            );
    };
    let index = s.models.selected;

    let list = provider_list(s, t);
    let open = s.models.package_open == Some(index);
    let detail = provider_detail(t, provider, index, open);

    row()
        .w_full()
        .gap(16.0)
        .items_start()
        .child(col().w(280.0).shrink().child(list))
        .child(col().grow(1.0).min_w(0.0).child(detail))
}

fn provider_list(s: &State, t: Theme) -> El {
    let mut list = card(t).child(card_title(
        t,
        "Провайдеры",
        &format!("Настроено: {}", s.models.providers.len()),
    ));
    for (index, provider) in s.models.providers.iter().enumerate() {
        let selected = index == s.models.selected;
        let title = if provider.name.text.trim().is_empty() {
            provider.id.text.trim().to_string()
        } else {
            provider.name.text.trim().to_string()
        };
        let subtitle = if provider.base_url.text.trim().is_empty() {
            "адрес не задан".to_string()
        } else {
            provider.base_url.text.trim().to_string()
        };
        list = list.child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(10.0)
                .padding(10.0)
                .radius(9.0)
                .fill(if selected {
                    accent_soft(t)
                } else {
                    t.control_track
                })
                .hover_fill(if selected { accent_soft(t) } else { t.hover })
                .on_press(move |s: &mut State| s.models.select_provider(index))
                .child(
                    col()
                        .gap(2.0)
                        .shrink()
                        .min_w(0.0)
                        .child(
                            text(if title.is_empty() {
                                "Без имени".into()
                            } else {
                                title
                            })
                            .font(SMALL)
                            .color(if selected { accent_text(t) } else { t.text })
                            .truncate(),
                        )
                        .child(
                            text(subtitle)
                                .font(TINY)
                                .color(t.text_secondary)
                                .truncate_middle(),
                        ),
                )
                .child(pill(
                    t,
                    &format!("{}", provider.models.len()),
                    if selected { accent_text(t) } else { t.text_secondary },
                )),
        );
    }
    list
}

/// Ключ поля пакета: по нему выпадающий список находит своё место.
fn package_key(index: usize) -> String {
    format!("provider-package-{index}")
}

/// Выпадающий список пакетов провайдера.
///
/// Живёт в корне окна, а не в карточке: так прокрутка страницы его не обрезает.
pub fn package_menu(s: &State, t: Theme) -> Option<El> {
    if s.section != Section::Opencode
        || s.models.tab != OpencodeTab::Models
        || s.models.mode != EditorMode::Form
    {
        return None;
    }
    let index = s.models.package_open?;
    let provider = s.models.providers.get(index)?;
    if !provider.editing {
        return None;
    }
    let current = provider.package.text.trim().to_string();
    let mut options = col()
        .w_full()
        .gap(1.0)
        .max_h(340.0)
        .scroll(ScrollSpec::default());

    // Пакет мог прийти из файла и не быть в списке — показываем его первым.
    if !current.is_empty() && !ocbox_core::PROVIDER_PACKAGES.contains(&current.as_str()) {
        let chosen = current.clone();
        options = options.child(select_option(t, &current, true, move |s: &mut State| {
            s.models.choose_package(index, &chosen);
        }));
        options = options.child(divider(t));
    }
    for package in ocbox_core::PROVIDER_PACKAGES {
        let selected = *package == current;
        let chosen = package.to_string();
        options = options.child(select_option(t, package, selected, move |s: &mut State| {
            s.models.choose_package(index, &chosen);
        }));
    }

    Some(
        col()
            .key("provider-package-menu")
            .w(460.0)
            .max_h(380.0)
            .gap(6.0)
            .padding(8.0)
            .radius(10.0)
            .fill(t.card)
            .border(1.0, t.card_border)
            .border_layout()
            .box_shadow(Shadow {
                x: 0.0,
                y: 10.0,
                blur: 32.0,
                spread: 0.0,
                color: t.shadow,
                inset: false,
            })
            .modal(true, |s: &mut State| s.models.package_open = None)
            .anchored(package_key(index), Side::Bottom, Align::Start, 4.0)
            .child(options),
    )
}

fn provider_detail(t: Theme, provider: &ProviderForm, index: usize, open: bool) -> El {
    let editing = provider.editing;
    let toggle = if editing {
        button(
            "Готово",
            ButtonKind::Primary,
            true,
            t,
            move |s: &mut State| {
                if let Some(provider) = s.models.providers.get_mut(index) {
                    provider.editing = false;
                }
                s.models.package_open = None;
            },
        )
    } else {
        button(
            "Редактировать",
            ButtonKind::Secondary,
            true,
            t,
            move |s: &mut State| {
                s.models.package_open = None;
                if let Some(provider) = s.models.providers.get_mut(index) {
                    provider.editing = true;
                }
            },
        )
    };

    let mut detail = card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(12.0)
                .child(card_title(
                    t,
                    "Настройки провайдера",
                    if editing {
                        "Поля открыты для правки — изменения вступят в силу после сохранения."
                    } else {
                        "Ключ, имя и адрес OpenAI-совместимого API. Чтобы изменить, нажмите «Редактировать»."
                    },
                ))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(toggle)
                        .child(button(
                            "Удалить",
                            ButtonKind::Danger,
                            true,
                            t,
                            move |s: &mut State| {
                                s.models.pending_delete = Some(DeleteTarget::Provider { index });
                            },
                        )),
                ),
        )
        .child(two_fields(
            form_field(
                t,
                "ID (ключ)",
                &provider.id,
                "lmstudio",
                editing,
                rune::edit_access(move |s: &mut State| &mut s.models.providers[index].id),
            ),
            form_field(
                t,
                "Отображаемое имя",
                &provider.name,
                "LM Studio",
                editing,
                rune::edit_access(move |s: &mut State| &mut s.models.providers[index].name),
            ),
        ))
        .child(if editing {
            select_field(
                t,
                SelectSpec {
                    key: &package_key(index),
                    label: "Пакет провайдера",
                    value: provider.package.text.trim(),
                    placeholder: "@opencode/ai/providers/openai-compatible",
                    open,
                    enabled: true,
                },
                move |s: &mut State| s.models.toggle_package_menu(index),
            )
        } else {
            readonly_field(t, "Пакет провайдера", &provider.package)
        })
        .child(form_field(
            t,
            "Base URL",
            &provider.base_url,
            "http://proxy:1234/v1",
            editing,
            rune::edit_access(move |s: &mut State| &mut s.models.providers[index].base_url),
        ))
        .child(endpoint_row(t, provider, index, editing))
        .child(
            text("Запрос уходит из контейнера opencode: адреса вида proxy:8001 доступны только внутри docker-сети.".to_string())
                .font(TINY)
                .color(t.text_secondary)
                .wrap(),
        );
    if let Some(remote) = remote_models_card(t, provider, index) {
        detail = detail.child(remote);
    }
    detail = detail.child(divider(t)).child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .gap(12.0)
            .child(card_title(
                t,
                "Модели",
                "Пустой список означает, что opencode спросит модели у сервера.",
            ))
            .child(button(
                "Добавить модель",
                ButtonKind::Secondary,
                editing,
                t,
                move |s: &mut State| {
                    if let Some(provider) = s.models.providers.get_mut(index) {
                        provider.models.push(ModelForm::blank());
                    }
                    s.models.dirty = true;
                },
            )),
    );

    if provider.models.is_empty() {
        detail = detail.child(
            text("Модели не перечислены.".to_string())
                .font(SMALL)
                .color(t.text_secondary)
                .padding(10.0),
        );
    } else {
        detail = detail.child(model_table(t, provider, index, editing));
    }
    detail
}

/// Строка запроса списка моделей: endpoint и кнопка «Получить список».
///
/// Endpoint — настройка запроса, а не часть opencode.json, поэтому он не
/// помечает страницу как изменённую, но правится только в режиме
/// редактирования — как Base URL.
fn endpoint_row(t: Theme, provider: &ProviderForm, index: usize, editing: bool) -> El {
    let loading = matches!(provider.remote, RemoteModels::Loading);
    let can_fetch = !loading && !provider.base_url.text.trim().is_empty();
    row()
        .w_full()
        .gap(10.0)
        .items_end()
        .child(col().grow(1.0).min_w(0.0).child(form_field(
            t,
            "Models endpoint",
            &provider.endpoint,
            ocbox_core::DEFAULT_ENDPOINT,
            editing,
            rune::edit_access(move |s: &mut State| &mut s.models.providers[index].endpoint),
        )))
        .child(button(
            if loading {
                "Запрашиваю…"
            } else {
                "Получить список"
            },
            ButtonKind::Secondary,
            can_fetch,
            t,
            move |s: &mut State| s.fetch_provider_models(index),
        ))
}

/// Ответ сервера: что можно добавить в список моделей провайдера.
fn remote_models_card(t: Theme, provider: &ProviderForm, index: usize) -> Option<El> {
    let (ids, missing) = match &provider.remote {
        RemoteModels::Idle => return None,
        RemoteModels::Loading | RemoteModels::Failed(_) => (None, 0),
        RemoteModels::Loaded(ids) => (
            Some(ids),
            ids.iter().filter(|id| !provider.has_model(id)).count(),
        ),
    };
    let url = provider.models_url();
    let subtitle = if url.is_empty() {
        "Сначала укажите Base URL провайдера.".to_string()
    } else {
        url
    };
    let mut head = row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(12.0)
        .child(card_title(t, "Модели на сервере", &subtitle));
    if ids.is_some() {
        head = head.child(button(
            &format!("Добавить все ({missing})"),
            ButtonKind::Secondary,
            missing > 0,
            t,
            move |s: &mut State| {
                let mut added = 0;
                if let Some(provider) = s.models.providers.get_mut(index) {
                    added = provider.add_remote_models();
                }
                if added > 0 {
                    s.models.dirty = true;
                    s.set_toast(format!("Добавлено моделей: {added}"), true);
                }
            },
        ));
    }
    let mut body = flat_card(t).child(head);
    match &provider.remote {
        RemoteModels::Loading => {
            body = body.child(
                text("Запрашиваю список моделей…".to_string())
                    .font(SMALL)
                    .color(t.text_secondary),
            );
        }
        RemoteModels::Failed(message) => {
            body = body.child(error_row(t, message));
        }
        RemoteModels::Loaded(ids) => {
            if ids.is_empty() {
                body = body.child(
                    text("Сервер вернул пустой список моделей.".to_string())
                        .font(SMALL)
                        .color(t.text_secondary),
                );
            }
            for id in ids {
                body = body.child(remote_model_row(t, id, provider.has_model(id), index));
            }
        }
        RemoteModels::Idle => {}
    }
    Some(body)
}

/// Строка ответа сервера: ID модели и кнопка добавления либо пометка, что она
/// уже есть в конфигурации.
fn remote_model_row(t: Theme, id: &str, present: bool, provider_index: usize) -> El {
    let action = if present {
        pill(t, "уже добавлена", t.text_secondary)
    } else {
        let id = id.to_string();
        button(
            "Добавить",
            ButtonKind::Subtle,
            true,
            t,
            move |s: &mut State| {
                let mut added = false;
                if let Some(provider) = s.models.providers.get_mut(provider_index) {
                    added = provider.add_model(&id);
                }
                if added {
                    s.models.dirty = true;
                }
            },
        )
    };
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(12.0)
        .padding(6.0)
        .radius(8.0)
        .hover_fill(t.hover)
        .child(
            col().grow(1.0).min_w(0.0).child(
                text(id.to_string())
                    .font(MONO_SMALL)
                    .color(t.text)
                    .truncate(),
            ),
        )
        .child(action)
}

/// Поле провайдера: в режиме просмотра значение доступно только для чтения.
fn form_field(
    t: Theme,
    label: &str,
    edit: &TextEdit,
    placeholder: &str,
    editable: bool,
    access: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    if editable {
        field(t, label, edit, placeholder, access)
    } else {
        readonly_field(t, label, edit)
    }
}

fn model_table(t: Theme, provider: &ProviderForm, provider_index: usize, editing: bool) -> El {
    let mut table = col()
        .w_full()
        .gap(0.0)
        .radius(10.0)
        .border(1.0, t.card_border)
        .border_layout()
        .child(
            row()
                .w_full()
                .gap(10.0)
                .padding(10.0)
                .child(col().grow(1.3).min_w(0.0).child(table_head(t, "ID модели")))
                .child(col().grow(1.0).min_w(0.0).child(table_head(t, "Имя")))
                .child(col().w(84.0).child(table_head(t, "Действия"))),
        )
        .child(divider(t));
    for (model_index, model) in provider.models.iter().enumerate() {
        if model_index > 0 {
            table = table.child(divider(t));
        }
        table = table.child(model_table_row(
            t,
            model,
            provider_index,
            model_index,
            editing,
        ));
    }
    table
}

/// Строка таблицы: ID и имя модели, удаление справа.
fn model_table_row(
    t: Theme,
    model: &ModelForm,
    provider_index: usize,
    model_index: usize,
    editing: bool,
) -> El {
    row()
        .w_full()
        .gap(10.0)
        .padding(10.0)
        .hover_fill(t.hover)
        .child(col().grow(1.3).min_w(0.0).child(table_cell(
            t,
            "ID модели",
            &model.id,
            "qwen3.6-35b",
            editing,
            rune::edit_access(move |s: &mut State| {
                &mut s.models.providers[provider_index].models[model_index].id
            }),
        )))
        .child(col().grow(1.0).min_w(0.0).child(table_cell(
            t,
            "Имя",
            &model.name,
            "Qwen 3.6 35B",
            editing,
            rune::edit_access(move |s: &mut State| {
                &mut s.models.providers[provider_index].models[model_index].name
            }),
        )))
        .child(col().w(84.0).center_y().child(button(
            "Удалить",
            ButtonKind::Ghost,
            editing,
            t,
            move |s: &mut State| {
                s.models.pending_delete = Some(DeleteTarget::Model {
                    provider: provider_index,
                    model: model_index,
                });
            },
        )))
}

/// Окно подтверждения перезапуска opencode после переключения бесплатных моделей.
pub fn free_models_restart_dialog(s: &State, t: Theme) -> Option<El> {
    s.models.pending_free_models_restart?;
    let visible = s.env.free_models_visible();
    let message = format!(
        "{} — настройка сохранена в .env. Чтобы изменение применилось, контейнер opencode нужно пересоздать. Перезапустить его сейчас?",
        if visible {
            "Бесплатные модели OpenCode включены"
        } else {
            "Бесплатные модели OpenCode скрыты"
        }
    );
    Some(dialog(
        t,
        "free-models-restart-dialog",
        "Перезапустить opencode?",
        &message,
        [
            button("Отмена", ButtonKind::Secondary, true, t, |s: &mut State| {
                s.cancel_free_models_restart();
            }),
            button("Позже", ButtonKind::Secondary, true, t, |s: &mut State| {
                s.dismiss_free_models_restart();
            }),
            button(
                "Перезапустить opencode",
                ButtonKind::Primary,
                s.docker.busy.is_none(),
                t,
                |s: &mut State| {
                    s.confirm_free_models_restart();
                },
            ),
        ],
        |s: &mut State| s.dismiss_free_models_restart(),
    ))
}

/// Окно подтверждения удаления провайдера или модели.
pub fn delete_dialog(s: &State, t: Theme) -> Option<El> {
    let target = s.models.pending_delete?;
    let (title, message, confirm) = match target {
        DeleteTarget::Provider { index } => {
            let name = s.models.provider_label(index);
            let models = s.models.providers.get(index).map_or(0, |p| p.models.len());
            let message = if models == 0 {
                format!("Провайдер «{name}» пропадёт из opencode.json после сохранения.")
            } else {
                format!(
                    "Провайдер «{name}» и его модели ({models}) пропадут из opencode.json после сохранения."
                )
            };
            ("Удалить провайдера?", message, "Удалить провайдера")
        }
        DeleteTarget::Model { provider, model } => {
            let name = s.models.model_label(provider, model);
            let owner = s.models.provider_label(provider);
            let message = format!(
                "Модель «{name}» пропадёт из opencode.json после сохранения. Провайдер «{owner}» останется."
            );
            ("Удалить модель?", message, "Удалить модель")
        }
        DeleteTarget::Permission { index } => {
            let label = s
                .models
                .permissions
                .get(index)
                .map(|rule| {
                    format!(
                        "{} {}",
                        rule.action.text.trim(),
                        rule.resource.text.trim()
                    )
                    .trim()
                    .to_string()
                })
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| "Правило".into());
            let message =
                format!("Правило «{label}» пропадёт из opencode.json после сохранения.");
            ("Удалить правило?", message, "Удалить правило")
        }
    };
    Some(dialog(
        t,
        "delete-dialog",
        title,
        &message,
        [
            button(
                "Отмена",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.models.pending_delete = None;
                },
            ),
            button(confirm, ButtonKind::Danger, true, t, |s: &mut State| {
                s.models.confirm_delete();
            }),
        ],
        |s: &mut State| s.models.pending_delete = None,
    ))
}

fn permissions(s: &State, t: Theme) -> El {
    let editing = s.models.permissions_editing;
    let rules = card(t).child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .gap(12.0)
            .child(card_title(
                t,
                "Правила доступа",
                if editing {
                    "Поля открыты для правки — изменения вступят в силу после сохранения."
                } else {
                    "Что агенту разрешено читать и искать. Первое совпавшее правило побеждает. Чтобы изменить, нажмите «Редактировать»."
                },
            ))
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(button(
                        "Добавить правило",
                        ButtonKind::Secondary,
                        editing,
                        t,
                        |s: &mut State| {
                            s.models.permissions.push(PermissionForm::blank());
                            s.models.dirty = true;
                        },
                    ))
                    .child(if editing {
                        button("Готово", ButtonKind::Primary, true, t, |s: &mut State| {
                            s.models.permissions_editing = false;
                        })
                    } else {
                        button(
                            "Редактировать",
                            ButtonKind::Secondary,
                            true,
                            t,
                            |s: &mut State| {
                                s.models.permissions_editing = true;
                            },
                        )
                    }),
            ),
    );
    if s.models.permissions.is_empty() {
        return rules.child(
            text("Правил нет — действуют настройки opencode по умолчанию.".to_string())
                .font(SMALL)
                .color(t.text_secondary)
                .padding(8.0),
        );
    }

    let mut table = col()
        .w_full()
        .gap(0.0)
        .radius(10.0)
        .border(1.0, t.card_border)
        .border_layout()
        .child(
            row()
                .w_full()
                .gap(10.0)
                .padding(10.0)
                .child(col().w(36.0).child(table_head(t, "№")))
                .child(col().w(150.0).child(table_head(t, "Действие")))
                .child(col().grow(1.0).min_w(0.0).child(table_head(t, "Ресурс")))
                .child(col().w(120.0).child(table_head(t, "Эффект")))
                .child(col().w(84.0).child(table_head(t, "Действия"))),
        )
        .child(divider(t));
    for (index, rule) in s.models.permissions.iter().enumerate() {
        if index > 0 {
            table = table.child(divider(t));
        }
        table = table.child(permission_row(t, rule, index, editing));
    }
    rules.child(table)
}

/// Строка таблицы правил: номер, действие, ресурс, эффект и удаление справа.
fn permission_row(t: Theme, rule: &PermissionForm, index: usize, editing: bool) -> El {
    row()
        .w_full()
        .gap(10.0)
        .padding(10.0)
        .center_y()
        .hover_fill(t.hover)
        .child(col().w(36.0).center_y().child(
            text(format!("{}", index + 1))
                .font(TINY)
                .color(t.text_secondary)
                .px(10.0),
        ))
        .child(col().w(150.0).child(table_cell(
            t,
            "Действие",
            &rule.action,
            "read",
            editing,
            rune::edit_access(move |s: &mut State| &mut s.models.permissions[index].action),
        )))
        .child(col().grow(1.0).min_w(0.0).child(table_cell(
            t,
            "Ресурс",
            &rule.resource,
            "**/.env*",
            editing,
            rune::edit_access(move |s: &mut State| &mut s.models.permissions[index].resource),
        )))
        .child(col().w(120.0).child(table_cell(
            t,
            "Эффект",
            &rule.effect,
            "deny",
            editing,
            rune::edit_access(move |s: &mut State| &mut s.models.permissions[index].effect),
        )))
        .child(col().w(84.0).center_y().child(button(
            "Удалить",
            ButtonKind::Ghost,
            editing,
            t,
            move |s: &mut State| {
                s.models.pending_delete = Some(DeleteTarget::Permission { index });
            },
        )))
}

fn raw_card(s: &State, t: Theme) -> El {
    let mut body = card(t)
        .child(card_title(
            t,
            "opencode.json",
            "Полный файл. Неизвестные ключи сохраняются при сохранении формы.",
        ))
        .child(code_area(
            t,
            &s.models.raw,
            "{\n  \"providers\": {}\n}",
            420.0,
            |s: &mut State| &mut s.models.raw,
        ));
    if let Some(error) = &s.models.error {
        body = body.child(error_row(t, error));
    }
    body.child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                text(
                    "Совет: проверьте JSON перед сохранением — разбор идёт до записи на диск."
                        .to_string(),
                )
                .font(TINY)
                .color(t.text_secondary),
            )
            .child(button(
                "Сохранить файл",
                ButtonKind::Primary,
                true,
                t,
                |s: &mut State| {
                    s.save_all();
                },
            )),
    )
}
