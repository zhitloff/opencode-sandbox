//! The landing page: status, quick actions, key numbers and actionable hints.

use rune::tok::Theme;
use rune::{Color, El, Tx, col, el, row, text};

use crate::state::{DockerAction, Section, State};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let state = s.docker.environment();
    let running = if state.all_running {
        "Окружение работает"
    } else if state.any_running {
        "Окружение запущено частично"
    } else {
        "Окружение остановлено"
    };
    let status_color = if state.all_running {
        good()
    } else if state.any_running {
        warn()
    } else if s.docker.error.is_some() {
        danger()
    } else {
        t.text_secondary
    };
    let status_text = if s.docker.error.is_some() {
        "Docker недоступен"
    } else {
        s.docker.state_label()
    };

    let open_ui = el()
        .px(14.0)
        .py(7.0)
        .min_h(34.0)
        .radius(8.0)
        .center()
        .focusable(true)
        .role("button")
        .label("Открыть UI")
        .fill(accent())
        .hover_fill(hex("#4F6DF7"))
        .press_fill(hex("#3450D8"))
        .on_press(|_: &mut State, tx: &mut Tx| {
            let _ = tx.open_url("http://localhost:4096/");
        })
        .child(text("Открыть UI").font(SMALL).color(Color::WHITE));

    let primary = if state.all_running {
        open_ui
    } else {
        button(
            "Запустить окружение",
            ButtonKind::Primary,
            s.docker.busy.is_none(),
            t,
            |s: &mut State| {
                s.start_action(DockerAction::Up);
            },
        )
    };

    let mut actions = row().gap(8.0).center_y().child(primary);
    if state.all_running {
        actions = actions.child(password_button(s, t));
    }
    if state.any_running {
        actions = actions.child(button(
            "Перезапустить",
            ButtonKind::Secondary,
            s.docker.busy.is_none(),
            t,
            |s: &mut State| s.start_action(DockerAction::RestartAll),
        ));
        actions = actions.child(button(
            "Остановить",
            ButtonKind::Ghost,
            s.docker.busy.is_none(),
            t,
            |s: &mut State| s.start_action(DockerAction::Down),
        ));
    }

    let mut info = col()
        .gap(8.0)
        .shrink()
        .child(pill(t, status_text, status_color))
        .child(text(running.to_string()).font(HERO).color(t.text))
        .child(
            text(format!(
                "opencode · изолированная сеть · {}",
                if s.project_label.is_empty() {
                    "docker-opencode".to_string()
                } else {
                    s.project_label.clone()
                }
            ))
            .font(SMALL)
            .color(t.text_secondary)
            .truncate_middle(),
        );
    if let Some(password) = &s.docker.password {
        info = info.child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    text("Пароль UI".to_string())
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(
                    text(password.clone())
                        .font(MONO_SMALL)
                        .color(t.text)
                        .truncate_middle(),
                ),
        );
    }

    let hero = col()
        .w_full()
        .gap(16.0)
        .padding(22.0)
        .radius(14.0)
        .fill(accent_soft())
        .border(1.0, accent().alpha(0.3))
        .border_layout()
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(20.0)
                .child(info)
                .child(actions),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(stat_tile(
                    t,
                    "Провайдеры",
                    &format!("{}", s.models.providers.len()),
                    &format!("моделей: {}", s.models_count()),
                ))
                .child(stat_tile(
                    t,
                    "Маршруты nginx",
                    &format!("{}", s.proxy.servers.len()),
                    &format!(
                        "маршрутов: {}",
                        s.proxy
                            .servers
                            .iter()
                            .map(|server| server.locations.len())
                            .sum::<usize>()
                    ),
                ))
                .child(stat_tile(
                    t,
                    "Переменные",
                    &format!("{}", s.env.entries.len()),
                    "в .env",
                ))
                .child(stat_tile(
                    t,
                    "WORKSPACE",
                    if s.workspace_exists() {
                        "готов"
                    } else {
                        "нет"
                    },
                    &s.workspace_display(),
                )),
        );

    let containers = col().w_full().gap(2.0);
    let mut list = card(t)
        .child(card_title(
            t,
            "Контейнеры",
            "Статус `docker compose ps`, обновляется автоматически.",
        ))
        .child(containers);
    if s.docker.containers.is_empty() {
        list = list.child(
            text(if let Some(error) = &s.docker.error {
                error.clone()
            } else {
                "Окружение ещё не запускалось — нажмите «Запустить».".into()
            })
            .font(SMALL)
            .color(t.text_secondary)
            .wrap(),
        );
    } else {
        for container in &s.docker.containers {
            let color = if container.running() {
                good()
            } else if container.state.eq_ignore_ascii_case("exited") {
                t.text_secondary
            } else {
                warn()
            };
            list = list.child(
                row()
                    .w_full()
                    .justify_between()
                    .center_y()
                    .gap(12.0)
                    .padding(9.0)
                    .radius(8.0)
                    .fill(t.control_track)
                    .child(
                        row()
                            .gap(9.0)
                            .center_y()
                            .shrink()
                            .child(el().size(7.0, 7.0).radius(4.0).fill(color))
                            .child(
                                text(if container.name.is_empty() {
                                    container.service.clone()
                                } else {
                                    container.name.clone()
                                })
                                .font(SMALL)
                                .color(t.text)
                                .truncate_middle(),
                            ),
                    )
                    .child(
                        text(if container.ports.is_empty() {
                            container.state.clone()
                        } else {
                            format!("{} · {}", container.state, container.ports)
                        })
                        .font(TINY)
                        .color(t.text_secondary),
                    ),
            );
        }
    }

    let hints = hints(s, t);

    let quick = card(t)
        .child(card_title(
            t,
            "Быстрый старт",
            "Три шага до первого запроса модели.",
        ))
        .child(step(
            t,
            "1",
            "Укажите проект",
            "Откройте .env и выберите каталог, который будет смонтирован в /workspace.",
            button(
                "Открыть .env",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.section = Section::Env;
                },
            ),
        ))
        .child(step(
            t,
            "2",
            "Запустите модель",
            "LM Studio или другой OpenAI-совместимый сервер на порту 1234.",
            button(
                "Проверить прокси",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.section = Section::Proxy;
                },
            ),
        ))
        .child(step(
            t,
            "3",
            "Поднимите окружение",
            "Кнопка «Запустить» собирает образ при первом запуске и открывает UI.",
            button(
                "К Docker",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.section = Section::Docker;
                },
            ),
        ));

    col()
        .w_full()
        .gap(16.0)
        .padding(24.0)
        .child(hero)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(list.grow(1.0))
                .child(quick.grow(1.0)),
        )
        .child(hints)
}

/// Копирует пароль UI. Если пароль уже нашёлся в логах — сразу кладёт его в
/// буфер обмена, иначе читает логи opencode в фоне и копирует найденное.
fn password_button(s: &State, t: Theme) -> El {
    match &s.docker.password {
        Some(password) => {
            let password = password.clone();
            button_tx(
                "Скопировать пароль",
                ButtonKind::Secondary,
                true,
                t,
                move |s: &mut State, tx: &mut Tx| {
                    tx.copy(password.clone());
                    s.set_toast("Пароль UI скопирован в буфер обмена", true);
                },
            )
        }
        None => button(
            "Скопировать пароль",
            ButtonKind::Secondary,
            s.docker.busy.is_none(),
            t,
            |s: &mut State| s.start_action(DockerAction::CopyPassword),
        ),
    }
}

fn step(t: Theme, number: &str, title: &str, body: &str, action: El) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(10.0)
        .radius(9.0)
        .fill(t.control_track)
        .child(
            el().size(26.0, 26.0)
                .radius(13.0)
                .center()
                .fill(accent_soft())
                .child(text(number.to_string()).font(TINY).color(accent())),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title.to_string()).font(SMALL).color(t.text))
                .child(
                    text(body.to_string())
                        .font(TINY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        )
        .child(action)
}

fn hints(s: &State, t: Theme) -> El {
    let mut problems: Vec<String> = Vec::new();
    if s.layout.is_none() {
        problems.push("Каталог docker-opencode не найден.".into());
    }
    if let Some(error) = &s.docker.error {
        problems.push(format!("Docker: {error}"));
    }
    if let Some(error) = &s.models.load_error {
        problems.push(format!("opencode.json: {error}"));
    }
    if let Some(error) = &s.proxy.load_error {
        problems.push(format!("nginx-proxy.conf: {error}"));
    }
    if let Some(error) = &s.env.load_error {
        problems.push(format!(".env: {error}"));
    }
    if !s.workspace_exists() {
        problems.push(
            "WORKSPACE не указывает на существующий каталог — контейнер не запустится.".into(),
        );
    }
    problems.extend(s.proxy.warnings.iter().cloned());
    if let Some(toast) = &s.toast {
        if !toast.ok {
            problems.push(toast.text.clone());
        }
    }

    let mut body = col().w_full().gap(8.0);
    if problems.is_empty() {
        body = body.child(success_row(
            t,
            "Всё готово: конфиги читаются, окружение можно запускать.",
        ));
    } else {
        for problem in problems {
            body = body.child(warning_row(t, &problem));
        }
    }
    card(t)
        .child(card_title(
            t,
            "Проверка перед запуском",
            "Здесь появятся проблемы, которые стоит решить.",
        ))
        .child(body)
}

#[allow(dead_code)]
fn _assert_layout(_: &State) {}
