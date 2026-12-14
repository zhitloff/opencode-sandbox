//! Docker page: environment status, lifecycle actions, tools and logs.

use crate::theme::Theme;
use rune::{El, ScrollSpec, col, el, row, text};

use crate::state::{DockerAction, State};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let state = s.docker.environment();
    let busy = s.docker.busy.is_some();
    let status_color = if s.docker.error.is_some() {
        danger(t)
    } else if state.all_running {
        good(t)
    } else if state.any_running {
        warn(t)
    } else {
        t.text_secondary
    };

    let mut actions = row().gap(8.0).flex_wrap();
    actions = actions.child(button(
        "Запустить",
        ButtonKind::Primary,
        !busy && !state.all_running,
        t,
        |s: &mut State| s.start_action(DockerAction::Up),
    ));
    actions = actions.child(button(
        "Остановить",
        ButtonKind::Secondary,
        !busy && state.any_running,
        t,
        |s: &mut State| s.start_action(DockerAction::Down),
    ));
    actions = actions.child(button(
        "Перезапустить",
        ButtonKind::Secondary,
        !busy && state.any,
        t,
        |s: &mut State| s.start_action(DockerAction::RestartAll),
    ));
    actions = actions.child(button(
        "Рестарт opencode",
        ButtonKind::Ghost,
        !busy && ocbox_core::EnvironmentState::can_restart(&s.docker.containers, "opencode"),
        t,
        |s: &mut State| s.start_action(DockerAction::RestartOpencode),
    ));
    actions = actions.child(button(
        "Пересоздать opencode",
        ButtonKind::Ghost,
        !busy && state.any,
        t,
        |s: &mut State| s.start_action(DockerAction::RecreateOpencode),
    ));
    actions = actions.child(button(
        "Рестарт proxy",
        ButtonKind::Ghost,
        !busy && ocbox_core::EnvironmentState::can_restart(&s.docker.containers, "proxy"),
        t,
        |s: &mut State| s.start_action(DockerAction::RestartProxy),
    ));

    let hero = card(t).child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .gap(20.0)
            .child(
                col()
                    .gap(7.0)
                    .shrink()
                    .child(
                        row()
                            .gap(9.0)
                            .center_y()
                            .child(el().size(9.0, 9.0).radius(5.0).fill(status_color))
                            .child(
                                text(s.docker.state_label().to_string())
                                    .font(H1)
                                    .color(t.text),
                            ),
                    )
                    .child(
                        text(if let Some(busy) = &s.docker.busy {
                            format!("Выполняется: {busy}…")
                        } else if let Some(error) = &s.docker.error {
                            error.clone()
                        } else {
                            "Состояние обновляется каждые несколько секунд.".into()
                        })
                        .font(SMALL)
                        .color(t.text_secondary)
                        .wrap(),
                    ),
            )
            .child(actions),
    );

    let mut containers = card(t).child(card_title(
        t,
        "Сервисы",
        "opencode работает без доступа в интернет; nginx пробрасывает только UI.",
    ));
    if s.docker.containers.is_empty() {
        containers = containers.child(
            col()
                .w_full()
                .center()
                .gap(6.0)
                .padding(24.0)
                .radius(9.0)
                .fill(t.control_track)
                .child(muted(
                    t,
                    if s.docker.loading {
                        "Читаю состояние…"
                    } else {
                        "Контейнеры ещё не созданы"
                    },
                ))
                .child(
                    text(
                        "Нажмите «Запустить» — при первом запуске образ соберётся автоматически."
                            .to_string(),
                    )
                    .font(SMALL)
                    .color(t.text_secondary)
                    .wrap(),
                ),
        );
    } else {
        for container in &s.docker.containers {
            let color = if container.running() {
                good(t)
            } else if container.state.eq_ignore_ascii_case("exited") {
                t.text_secondary
            } else {
                warn(t)
            };
            containers = containers.child(
                row()
                    .w_full()
                    .justify_between()
                    .center_y()
                    .gap(16.0)
                    .padding(11.0)
                    .radius(9.0)
                    .fill(t.control_track)
                    .child(
                        row()
                            .gap(10.0)
                            .center_y()
                            .shrink()
                            .child(el().size(8.0, 8.0).radius(4.0).fill(color))
                            .child(
                                col()
                                    .gap(1.0)
                                    .shrink()
                                    .child(
                                        text(if container.service.is_empty() {
                                            container.name.clone()
                                        } else {
                                            container.service.clone()
                                        })
                                        .font(SMALL)
                                        .color(t.text),
                                    )
                                    .child(
                                        text(
                                            if container.name != container.service
                                                && !container.name.is_empty()
                                            {
                                                format!("{} · {}", container.name, container.status)
                                            } else {
                                                container.status.clone()
                                            },
                                        )
                                        .font(TINY)
                                        .color(t.text_secondary)
                                        .truncate_middle(),
                                    ),
                            ),
                    )
                    .child(pill(
                        t,
                        &container.state,
                        if container.running() {
                            good(t)
                        } else {
                            t.text_secondary
                        },
                    ))
                    .child(
                        text(if container.ports.is_empty() {
                            "—".into()
                        } else {
                            container.ports.clone()
                        })
                        .font(MONO_SMALL)
                        .color(t.text_secondary),
                    ),
            );
        }
    }

    let tools = card(t)
        .child(card_title(
            t,
            "Проверки и обслуживание",
            "Официальные команды compose и nginx.",
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(button(
                    "Проверить compose",
                    ButtonKind::Secondary,
                    !busy,
                    t,
                    |s: &mut State| s.start_action(DockerAction::CheckCompose),
                ))
                .child(button(
                    "nginx -t",
                    ButtonKind::Secondary,
                    !busy,
                    t,
                    |s: &mut State| {
                        s.save_all();
                        s.start_action(DockerAction::CheckNginx);
                    },
                ))
                .child(button(
                    "Собрать образ",
                    ButtonKind::Secondary,
                    !busy,
                    t,
                    |s: &mut State| s.start_action(DockerAction::Build),
                ))
                .child(button(
                    "Показать логи",
                    ButtonKind::Secondary,
                    !busy,
                    t,
                    |s: &mut State| s.start_action(DockerAction::Logs),
                ))
                .child(button(
                    "Пароль UI",
                    ButtonKind::Secondary,
                    !busy,
                    t,
                    |s: &mut State| s.start_action(DockerAction::Password),
                )),
        );

    let mut hint = tools;
    if let Some((message, ok)) = &s.docker.result {
        hint = hint.child(if *ok {
            success_row(t, message)
        } else {
            error_row(t, message)
        });
    }
    if let Some(password) = &s.docker.password {
        hint = hint.child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(12.0)
                .padding(10.0)
                .radius(8.0)
                .fill(accent_soft(t))
                .child(text("Пароль UI").font(TINY).color(t.text_secondary))
                .child(
                    text(password.clone())
                        .font(MONO)
                        .color(t.text)
                        .shrink()
                        .truncate_middle(),
                )
                .child(button_tx(
                    "Скопировать",
                    ButtonKind::Subtle,
                    true,
                    t,
                    {
                        let password = password.clone();
                        move |_: &mut State, tx: &mut rune::Tx| tx.copy(password.clone())
                    },
                )),
        );
    }

    let mut body = col()
        .w_full()
        .gap(16.0)
        .padding(24.0)
        .child(hero)
        .child(containers)
        .child(hint);
    if s.docker.logs_visible {
        body = body.child(logs_card(s, t));
    }
    body
}

fn logs_card(s: &State, t: Theme) -> El {
    let logs = if s.docker.logs.is_empty() {
        "Логи пусты — запустите окружение и обновите.".to_string()
    } else {
        s.docker.logs.clone()
    };
    card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(card_title(t, "Логи", "opencode + proxy, без ANSI-цветов."))
                .child(button(
                    "Скрыть",
                    ButtonKind::Ghost,
                    true,
                    t,
                    |s: &mut State| {
                        s.docker.logs_visible = false;
                    },
                )),
        )
        .child(
            col()
                .w_full()
                .h(300.0)
                .min_h(0.0)
                .radius(9.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .border_layout()
                .scroll(ScrollSpec::default())
                .padding(12.0)
                .child(text(logs).font(MONO_SMALL).color(t.text_secondary).wrap()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(button(
                    "Обновить",
                    ButtonKind::Secondary,
                    true,
                    t,
                    |s: &mut State| {
                        s.start_action(DockerAction::Logs);
                    },
                ))
                .child(button(
                    "Найти пароль",
                    ButtonKind::Ghost,
                    true,
                    t,
                    |s: &mut State| {
                        s.start_action(DockerAction::Password);
                    },
                )),
        )
}
