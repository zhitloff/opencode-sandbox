//! «Окружение» page: system facts and installed tools inside the opencode
//! container, plus host and Docker engine information.

use crate::theme::Theme;
use rune::{El, col, el, row, text};

use crate::state::State;
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let env = &s.environment;
    let has_report = env.report.is_some();
    let has_text = !env.report_text().is_empty();
    let status_color = if env.error.is_some() {
        danger(t)
    } else if has_report {
        good(t)
    } else if env.loading {
        warn(t)
    } else {
        t.text_secondary
    };
    let status_title = if env.loading && !has_report {
        "Читаю окружение…".to_string()
    } else if has_report {
        "Контейнер opencode".to_string()
    } else if env.error.is_some() {
        "Нет данных о контейнере".to_string()
    } else {
        "Окружение не прочитано".to_string()
    };
    let summary = if env.loading {
        "Запрашиваю сведения о системе и установленных инструментах.".to_string()
    } else if let Some(report) = &env.report {
        format!(
            "Установлено инструментов: {} из {}. Данные получены командой docker compose exec.",
            report.installed_count(),
            report.tools.len()
        )
    } else if env.error.is_some() {
        "Запустите окружение и обновите сведения.".to_string()
    } else {
        "Нажмите «Обновить», чтобы прочитать систему внутри контейнера.".to_string()
    };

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
                            .child(text(status_title).font(H1).color(t.text)),
                    )
                    .child(text(summary).font(SMALL).color(t.text_secondary).wrap()),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .shrink()
                    .child(button(
                        "Обновить",
                        ButtonKind::Secondary,
                        !env.loading,
                        t,
                        |s: &mut State| s.refresh_environment(),
                    ))
                    .child(button_tx(
                        "Скопировать",
                        ButtonKind::Primary,
                        has_text && !env.loading,
                        t,
                        |s: &mut State, tx: &mut rune::Tx| {
                            let text = s.environment.report_text();
                            if text.is_empty() {
                                return;
                            }
                            tx.copy(text);
                            s.set_toast("Сведения об окружении скопированы", true);
                        },
                    )),
            ),
    );

    let mut page = col().w_full().gap(16.0).padding(24.0).child(hero);

    if let Some(error) = &env.error {
        page = page.child(error_row(
            t,
            &format!("Не удалось прочитать окружение: {error}"),
        ));
    }

    if let Some(report) = &env.report {
        page = page
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(stat_tile(
                        t,
                        "Система",
                        &clean(&report.os),
                        &format!("узел {}", clean(&report.hostname)),
                    ))
                    .child(stat_tile(
                        t,
                        "Ядро",
                        &clean(&report.kernel),
                        &format!("архитектура {}", clean(&report.architecture)),
                    ))
                    .child(stat_tile(
                        t,
                        "Процессоров",
                        &clean(&report.cpu_count),
                        &format!("пользователь {}", clean(&report.user)),
                    ))
                    .child(stat_tile(
                        t,
                        "Установлено",
                        &format!("{} из {}", report.installed_count(), report.tools.len()),
                        "инструментов в контейнере",
                    )),
            )
            .child(system_card(t, report))
            .child(tools_card(t, report))
            .child(environment_card(t, report));
    } else if env.loading {
        page = page.child(flat_card(t).child(muted(t, "Читаю сведения о системе в контейнере…")));
    }

    if !env.host.os.is_empty() || !env.host.docker_version.is_empty() {
        page = page.child(host_card(s, t));
    }

    page
}

fn clean(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        "—".to_string()
    } else {
        value.to_string()
    }
}

fn system_card(t: Theme, report: &ocbox_core::SystemReport) -> El {
    let memory = if report.memory_total.is_empty() {
        "—".to_string()
    } else {
        format!(
            "{} · используется {}, доступно {}",
            report.memory_total, report.memory_used, report.memory_available
        )
    };
    let disk = if report.disk_total.is_empty() {
        "—".to_string()
    } else {
        format!(
            "{} · занято {}, свободно {}",
            report.disk_total, report.disk_used, report.disk_available
        )
    };
    let facts = [
        ("Операционная система", report.os.clone()),
        ("Ядро", report.kernel.clone()),
        ("Архитектура", report.architecture.clone()),
        ("Процессоров", report.cpu_count.clone()),
        ("Память", memory),
        ("Диск", disk),
        ("Время работы", report.uptime.clone()),
        ("Узел", report.hostname.clone()),
        ("Пользователь", report.user.clone()),
        ("Рабочий каталог", report.workspace.clone()),
    ];
    let mut card = card(t).child(card_title(
        t,
        "Система в контейнере",
        "Операционная система, ресурсы и параметры среды, в которой работает агент.",
    ));
    for (label, value) in facts {
        card = card.child(fact_row(t, label, &clean(&value)));
    }
    card
}

fn fact_row(t: Theme, label: &str, value: &str) -> El {
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .padding(9.0)
        .radius(8.0)
        .fill(t.control_track)
        .child(
            text(label.to_string())
                .font(TINY)
                .color(t.text_secondary)
                .shrink(),
        )
        .child(
            text(value.to_string())
                .font(MONO_SMALL)
                .color(t.text)
                .truncate_middle()
                .shrink(),
        )
}

fn tools_card(t: Theme, report: &ocbox_core::SystemReport) -> El {
    let subtitle = format!(
        "JDK, Node.js, npm, Python, Go, Rust и другие программы, установленные в образе. Найдено {} из {}.",
        report.installed_count(),
        report.tools.len()
    );
    let mut card = card(t).child(card_title(t, "Установленные инструменты", &subtitle));
    if report.tools.is_empty() {
        return card.child(muted(t, "Список инструментов пуст."));
    }
    for tool in &report.tools {
        let color = if tool.installed {
            good(t)
        } else {
            t.text_secondary
        };
        let path = if tool.installed {
            tool.path.clone()
        } else {
            "не найдено в PATH".to_string()
        };
        let version = clip(tool.version_text(), 140);
        card = card.child(
            row()
                .w_full()
                .items_start()
                .gap(10.0)
                .padding(10.0)
                .radius(8.0)
                .fill(t.control_track)
                .child(el().size(7.0, 7.0).radius(4.0).fill(color))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .center_y()
                                .gap(12.0)
                                .child(
                                    text(tool.label.clone())
                                        .font(SMALL)
                                        .color(if tool.installed {
                                            t.text
                                        } else {
                                            t.text_secondary
                                        })
                                        .shrink(),
                                )
                                .child(
                                    text(path)
                                        .font(MONO_SMALL)
                                        .color(t.text_secondary)
                                        .truncate_middle(),
                                ),
                        )
                        .child(
                            text(version)
                                .font(MONO_SMALL)
                                .color(if tool.installed {
                                    t.text
                                } else {
                                    t.text_secondary
                                })
                                .wrap(),
                        ),
                ),
        );
    }
    card
}

fn clip(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut clipped: String = value.chars().take(max_chars).collect();
    clipped.push('…');
    clipped
}

fn environment_card(t: Theme, report: &ocbox_core::SystemReport) -> El {
    let mut card = card(t).child(card_title(
        t,
        "Переменные окружения",
        "Переменные, которые видит процесс opencode внутри контейнера.",
    ));
    if report.environment.is_empty() {
        return card.child(muted(t, "Переменные окружения не обнаружены."));
    }
    for (key, value) in &report.environment {
        card = card.child(
            row()
                .w_full()
                .items_start()
                .gap(12.0)
                .padding(9.0)
                .radius(8.0)
                .fill(t.control_track)
                .child(
                    text(key.clone())
                        .font(MONO_SMALL)
                        .color(accent_text(t))
                        .w(190.0)
                        .shrink(),
                )
                .child(
                    text(value.clone())
                        .font(MONO_SMALL)
                        .color(t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    }
    card
}

fn host_card(s: &State, t: Theme) -> El {
    let host = &s.environment.host;
    let mut card = card(t).child(card_title(
        t,
        "Хост-система",
        "Машина, на которой запущено приложение, и версия Docker Engine.",
    ));
    for (label, value) in [
        ("ОС хоста", host.os.as_str()),
        ("Ядро хоста", host.kernel.as_str()),
        ("Архитектура", host.architecture.as_str()),
        ("Docker Engine", host.docker_version.as_str()),
    ] {
        if value.trim().is_empty() {
            continue;
        }
        card = card.child(fact_row(t, label, value));
    }
    card
}
