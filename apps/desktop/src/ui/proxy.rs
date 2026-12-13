//! Proxy page: nginx servers, locations and the raw config.

use rune::tok::Theme;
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
                        s.proxy.to_form();
                    }
                },
            ),
            segment(
                t,
                "nginx.conf",
                s.proxy.mode == EditorMode::Raw,
                |s: &mut State| {
                    if s.proxy.mode == EditorMode::Form {
                        s.proxy.to_raw();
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
                let index = s.proxy.servers.len();
                s.proxy.servers.push(ServerForm::blank());
                s.proxy.selected = index;
                s.proxy.dirty = true;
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
    let Some(server) = s.proxy.servers.get(s.proxy.selected) else {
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
                            let index = s.proxy.servers.len();
                            s.proxy.servers.push(ServerForm::blank());
                            s.proxy.selected = index;
                            s.proxy.dirty = true;
                        },
                    )),
            );
    };
    let index = s.proxy.selected;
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
    let mut list = card(t).child(card_title(
        t,
        "Серверы",
        &format!("{} блока server", s.proxy.servers.len()),
    ));
    for (index, server) in s.proxy.servers.iter().enumerate() {
        let selected = index == s.proxy.selected;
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
                    accent_soft()
                } else {
                    t.control_track
                })
                .hover_fill(if selected { accent_soft() } else { t.hover })
                .on_press(move |s: &mut State| s.proxy.selected = index)
                .child(
                    col()
                        .gap(2.0)
                        .min_w(0.0)
                        .shrink()
                        .child(
                            text(format!(":{}", server.listen.text.trim()))
                                .font(SMALL)
                                .color(if selected { accent() } else { t.text }),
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
                    if selected { accent() } else { t.text_secondary },
                )),
        );
    }
    list
}

fn server_detail(_s: &State, t: Theme, server: &ServerForm, index: usize) -> El {
    let mut detail = card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(card_title(
                    t,
                    "Блок server",
                    "Порт на хосте и имя сервера, которое ждёт nginx.",
                ))
                .child(button(
                    "Удалить",
                    ButtonKind::Danger,
                    true,
                    t,
                    move |s: &mut State| {
                        if index < s.proxy.servers.len() {
                            s.proxy.servers.remove(index);
                            s.proxy.selected = s
                                .proxy
                                .selected
                                .min(s.proxy.servers.len().saturating_sub(1));
                            s.proxy.dirty = true;
                        }
                    },
                )),
        )
        .child(two_fields(
            touch(
                field(
                    t,
                    "listen",
                    &server.listen,
                    "4096",
                    rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].listen),
                ),
                |s: &mut State| s.proxy.dirty = true,
            ),
            touch(
                field(
                    t,
                    "server_name",
                    &server.server_name,
                    "localhost",
                    rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].server_name),
                ),
                |s: &mut State| s.proxy.dirty = true,
            ),
        ))
        .child(touch(
            text_area(
                t,
                "Доп. директивы server",
                &server.extra,
                "client_max_body_size 10m;",
                80.0,
                rune::edit_access(move |s: &mut State| &mut s.proxy.servers[index].extra),
            ),
            |s: &mut State| s.proxy.dirty = true,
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
                    true,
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
            detail = detail.child(location_card(t, location, index, location_index));
        }
    }
    detail
}

fn location_card(
    t: Theme,
    location: &LocationForm,
    server_index: usize,
    location_index: usize,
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
                    true,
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
            touch(
                field(
                    t,
                    "Путь",
                    &location.path,
                    "/",
                    rune::edit_access(move |s: &mut State| {
                        &mut s.proxy.servers[server_index].locations[location_index].path
                    }),
                ),
                |s: &mut State| s.proxy.dirty = true,
            ),
            touch(
                field(
                    t,
                    "proxy_pass",
                    &location.proxy_pass,
                    "http://host.docker.internal:1234",
                    rune::edit_access(move |s: &mut State| {
                        &mut s.proxy.servers[server_index].locations[location_index].proxy_pass
                    }),
                ),
                |s: &mut State| s.proxy.dirty = true,
            ),
        ))
        .child(touch(
            field(
                t,
                "Заголовок Host",
                &location.host_header,
                "$host",
                rune::edit_access(move |s: &mut State| {
                    &mut s.proxy.servers[server_index].locations[location_index].host_header
                }),
            ),
            |s: &mut State| s.proxy.dirty = true,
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
        .child(touch(
            text_area(
                t,
                "Доп. директивы location",
                &location.extra,
                "proxy_read_timeout 3600s;",
                70.0,
                rune::edit_access(move |s: &mut State| {
                    &mut s.proxy.servers[server_index].locations[location_index].extra
                }),
            ),
            |s: &mut State| s.proxy.dirty = true,
        ))
}

fn raw_card(s: &State, t: Theme) -> El {
    card(t)
        .child(card_title(
            t,
            "nginx-proxy.conf",
            "Полный файл. Правьте вручную и проверяйте через nginx -t.",
        ))
        .child(touch(
            code_area(
                t,
                &s.proxy.raw,
                "events {\n}\n\nhttp {\n}",
                460.0,
                |s: &mut State| &mut s.proxy.raw,
            ),
            |s: &mut State| s.proxy.dirty = true,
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
