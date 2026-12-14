//! Proxy page: nginx servers, locations and the raw config.

use crate::theme::Theme;
use rune::{El, col, row, text};

use crate::state::{DockerAction, EditorMode, LocationForm, ServerForm, State};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.0).padding(24.0).child(top_bar(s, t));

    if let Some(error) = &s.proxy.load_error {
        page = page.child(error_row(
            t,
            &format!("Не удалось прочитать nginx-proxy.conf: {error}"),
        ));
    }
    if let Some(error) = &s.proxy.error {
        page = page.child(error_row(t, error));
    }
    for warning in &s.proxy.warnings {
        page = page.child(warning_row(t, warning));
    }

    match s.proxy.mode {
        EditorMode::Raw => {
            page = page.child(raw_card(s, t));
        }
        EditorMode::Form => {
            page = page.child(editor(s, t));
        }
    }
    page
}

fn top_bar(s: &State, t: Theme) -> El {
    let mode = segmented(
        t,
        [
            segment(
                t,
                "Форма",
                s.proxy.mode == EditorMode::Form,
                |s: &mut State| {
                    if s.proxy.mode == EditorMode::Raw {
                        s.proxy.enter_form_mode();
                    }
                },
            ),
            segment(
                t,
                "nginx.conf",
                s.proxy.mode == EditorMode::Raw,
                |s: &mut State| {
                    if s.proxy.mode == EditorMode::Form {
                        s.proxy.enter_raw_mode();
                    }
                },
            ),
        ],
    );
    let mut right = row().gap(8.0).center_y().child(mode);
    right = right.child(button(
        "Проверить",
        ButtonKind::Secondary,
        true,
        t,
        |s: &mut State| {
            s.proxy.validate();
            if s.proxy.warnings.is_empty() {
                s.set_toast("Маршруты выглядят корректно", true);
            } else {
                s.set_toast("Найдены замечания — смотрите подсказки выше", false);
            }
        },
    ));
    right = right.child(button(
        "nginx -t",
        ButtonKind::Secondary,
        s.docker.busy.is_none(),
        t,
        |s: &mut State| {
            s.save_all();
            s.start_action(DockerAction::CheckNginx);
        },
    ));
    if s.proxy.mode == EditorMode::Form {
        right = right.child(button(
            "Добавить сервер",
            ButtonKind::Primary,
            true,
            t,
            |s: &mut State| {
                s.proxy.add_blank();
            },
        ));
    }
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .child(
            text(match s.proxy.mode {
                EditorMode::Form => "Серверы и location",
                EditorMode::Raw => "nginx-proxy.conf целиком",
            })
            .font(H2)
            .color(t.text),
        )
        .child(right)
}

fn editor(s: &State, t: Theme) -> El {
    let Some((index, server)) = s.proxy.selection() else {
        return card(t)
            .child(card_title(
                t,
                "Нет серверов",
                "Добавьте первый server — например, LM Studio на порту 1234.",
            ))
            .child(
                col()
                    .w_full()
                    .center()
                    .padding(28.0)
                    .radius(10.0)
                    .fill(t.control_track)
                    .child(button(
                        "Добавить сервер",
                        ButtonKind::Primary,
                        true,
                        t,
                        |s: &mut State| {
                            s.proxy.add_blank();
                        },
                    )),
            );
    };
    let list = server_list(s, t);
    let detail = server_detail(s, t, server, index);
    row()
        .w_full()
        .gap(16.0)
        .items_start()
        .child(col().w(280.0).shrink().child(list))
        .child(col().grow(1.0).min_w(0.0).child(detail))
}

fn server_list(s: &State, t: Theme) -> El {
    let count = s.proxy.visible_count();
    let current = s.proxy.selection().map(|(index, _)| index);
    let mut list = card(t).child(card_title(
        t,
        "Серверы",
        &format!("{count} {} server", block_word(count)),
    ));
    for (index, server) in s.proxy.visible_servers() {
        let selected = Some(index) == current;
        let target = server
            .locations
            .first()
            .map(|location| location.proxy_pass.text.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "—".into());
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
                .on_press(move |s: &mut State| s.proxy.selected = index)
                .child(
                    col()
                        .gap(2.0)
                        .min_w(0.0)
                        .shrink()
                        .child(
                            text(format!(":{}", server.listen.text.trim()))
                                .font(SMALL)
                                .color(if selected { accent_text(t) } else { t.text }),
                        )
                        .child(
                            text(target)
                                .font(TINY)
                                .color(t.text_secondary)
                                .truncate_middle(),
                        ),
                )
                .child(pill(
                    t,
                    &format!("{}", server.locations.len()),
                    if selected { accent_text(t) } else { t.text_secondary },
                )),
        );
    }
    if s.proxy.servers.iter().any(ServerForm::is_fixed) {
        list = list.child(
            text("Доступ к opencode закреплён и здесь не редактируется.".to_string())
                .font(TINY)
                .color(t.text_secondary)
                .wrap(),
        );
    }
    list
}

/// Склонение слова «блок» для подписи списка серверов.
fn block_word(count: usize) -> &'static str {
    let last_two = count % 100;
    let last = count % 10;
    if (11..=14).contains(&last_two) {
        "блоков"
    } else if last == 1 {
        "блок"
    } else if (2..=4).contains(&last) {
        "блока"
    } else {
        "блоков"
    }
}

fn server_detail(_s: &State, t: Theme, server: &ServerForm, index: usize) -> El {
    let editing = server.editing;
    let toggle = if editing {
        button("Готово", ButtonKind::Primary, true, t, move |s: &mut State| {
            if let Some(server) = s.proxy.servers.get_mut(index) {
                server.editing = false;
            }
        })
    } else {
        button(
            "Редактировать",
            ButtonKind::Secondary,
            true,
            t,
            move |s: &mut State| {
                if let Some(server) = s.proxy.servers.get_mut(index) {
                    server.editing = true;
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
                    "Блок server",
                    if editing {
                        "Поля открыты для правки — изменения вступят в силу после сохранения."
                    } else {
                        "Порт на хосте и имя сервера, которое ждёт nginx. Чтобы изменить, нажмите «Редактировать»."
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
                                s.proxy.pending_delete = Some(index);
                            },
                        )),
                ),
        )
        .child(two_fields(
            form_field(
                t,
                "listen",
                &server.listen,
                "4096",
                editing,
                rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].listen),
            ),
            form_field(
                t,
                "server_name",
                &server.server_name,
                "localhost",
                editing,
                rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].server_name),
            ),
        ))
        .child(form_area(
            t,
            "Доп. директивы server",
            &server.extra,
            "client_max_body_size 10m;",
            80.0,
            editing,
            rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].extra),
        ))
        .child(divider(t))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(card_title(
                    t,
                    "Location",
                    "Куда nginx отправляет запросы и какие заголовки подставляет.",
                ))
                .child(button(
                    "Добавить location",
                    ButtonKind::Secondary,
                    editing,
                    t,
                    move |s: &mut State| {
                        if let Some(server) = s.proxy.servers.get_mut(index) {
                            server.locations.push(LocationForm::blank());
                        }
                        s.proxy.dirty = true;
                    },
                )),
        );

    if server.locations.is_empty() {
        detail = detail.child(
            text("Нет location — сервер не будет проксировать запросы.".to_string())
                .font(SMALL)
                .color(t.text_secondary),
        );
    } else {
        for (location_index, location) in server.locations.iter().enumerate() {
            detail = detail.child(location_card(
                t,
                location,
                index,
                location_index,
                editing,
            ));
        }
    }
    detail
}

/// Поле блока server: в режиме просмотра значение доступно только для чтения.
fn form_field(
    t: Theme,
    label: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    editable: bool,
    access: impl for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
) -> El {
    if editable {
        field(t, label, edit, placeholder, access)
    } else {
        readonly_field(t, label, edit)
    }
}

/// Многострочное поле блока server с той же блокировкой до «Редактировать».
fn form_area(
    t: Theme,
    label: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    min_height: f32,
    editable: bool,
    access: impl for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
) -> El {
    if editable {
        text_area(t, label, edit, placeholder, min_height, access)
    } else {
        readonly_text_area(t, label, edit, min_height)
    }
}

fn location_card(
    t: Theme,
    location: &LocationForm,
    server_index: usize,
    location_index: usize,
    editing: bool,
) -> El {
    flat_card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text(format!("location {}", location_index + 1))
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(button(
                    "Удалить",
                    ButtonKind::Ghost,
                    editing,
                    t,
                    move |s: &mut State| {
                        if let Some(server) = s.proxy.servers.get_mut(server_index) {
                            if location_index < server.locations.len() {
                                server.locations.remove(location_index);
                            }
                        }
                        s.proxy.dirty = true;
                    },
                )),
        )
        .child(two_fields(
            form_field(
                t,
                "Путь",
                &location.path,
                "/",
                editing,
                rune::edit_access(move |s: &mut State| {
                    &mut s.proxy.servers[server_index].locations[location_index].path
                }),
            ),
            form_field(
                t,
                "proxy_pass",
                &location.proxy_pass,
                "http://host.docker.internal:1234",
                editing,
                rune::edit_access(move |s: &mut State| {
                    &mut s.proxy.servers[server_index].locations[location_index].proxy_pass
                }),
            ),
        ))
        .child(form_field(
            t,
            "Заголовок Host",
            &location.host_header,
            "$host",
            editing,
            rune::edit_access(move |s: &mut State| {
                &mut s.proxy.servers[server_index].locations[location_index].host_header
            }),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(toggle_row(
                    t,
                    "HTTP/1.1",
                    "Нужен llama-server и некоторым локальным API.",
                    location.http_version_11,
                    editing,
                    move |s: &mut State| {
                        if let Some(location) = s
                            .proxy
                            .servers
                            .get_mut(server_index)
                            .and_then(|server| server.locations.get_mut(location_index))
                        {
                            location.http_version_11 = !location.http_version_11;
                        }
                        s.proxy.dirty = true;
                    },
                ))
                .child(toggle_row(
                    t,
                    "Без буферизации",
                    "Стриминг ответов модели без задержки.",
                    location.buffering_off,
                    editing,
                    move |s: &mut State| {
                        if let Some(location) = s
                            .proxy
                            .servers
                            .get_mut(server_index)
                            .and_then(|server| server.locations.get_mut(location_index))
                        {
                            location.buffering_off = !location.buffering_off;
                        }
                        s.proxy.dirty = true;
                    },
                )),
        )
        .child(form_area(
            t,
            "Доп. директивы location",
            &location.extra,
            "proxy_read_timeout 3600s;",
            70.0,
            editing,
            rune::edit_access(move |s: &mut State| {
                &mut s.proxy.servers[server_index].locations[location_index].extra
            }),
        ))
}

/// Окно подтверждения удаления блока server.
pub fn delete_dialog(s: &State, t: Theme) -> Option<El> {
    let index = s.proxy.pending_delete?;
    let label = s.proxy.server_label(index);
    let locations = s
        .proxy
        .servers
        .get(index)
        .map_or(0, |server| server.locations.len());
    let message = if locations == 0 {
        format!("Блок server {label} пропадёт из nginx-proxy.conf после сохранения.")
    } else {
        format!(
            "Блок server {label} и его location ({locations}) пропадут из nginx-proxy.conf после сохранения."
        )
    };
    Some(dialog(
        t,
        "server-delete-dialog",
        "Удалить сервер?",
        &message,
        [
            button(
                "Отмена",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.proxy.pending_delete = None;
                },
            ),
            button(
                "Удалить сервер",
                ButtonKind::Danger,
                true,
                t,
                |s: &mut State| {
                    s.proxy.confirm_delete();
                },
            ),
        ],
        |s: &mut State| s.proxy.pending_delete = None,
    ))
}

fn raw_card(s: &State, t: Theme) -> El {
    card(t)
        .child(card_title(
            t,
            "nginx-proxy.conf",
            "Полный файл. Правьте вручную и проверяйте через nginx -t.",
        ))
        .child(code_area(
            t,
            &s.proxy.raw,
            "events {\n}\n\nhttp {\n}",
            460.0,
            |s: &mut State| &mut s.proxy.raw,
        ))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Комментарии и неизвестные блоки сохраняются.".to_string())
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(button(
                    "Сохранить и проверить",
                    ButtonKind::Primary,
                    true,
                    t,
                    |s: &mut State| {
                        s.save_all();
                        s.start_action(DockerAction::CheckNginx);
                    },
                )),
        )
}
