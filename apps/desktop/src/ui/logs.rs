//! Logs page: application journal and logs of the opencode and nginx containers.

use crate::theme::Theme;
use rune::{El, col, row, text, text_input};

use crate::state::{LogsTab, State};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col()
        .w_full()
        .gap(16.0)
        .padding(24.0)
        .child(tabs(s, t));

    match s.logs.tab {
        LogsTab::Application => {
            if let Some(error) = &s.logs.error {
                page = page.child(error_row(
                    t,
                    &format!("Не удалось прочитать журнал: {error}"),
                ));
            }
            page = page.child(journal_card(s, t));
        }
        LogsTab::Opencode | LogsTab::Nginx => {
            page = page.child(container_card(s, t, s.logs.tab));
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
                "logs-tab-app",
                LogsTab::Application.label(),
                s.logs.tab == LogsTab::Application,
                |s: &mut State| s.open_logs_tab(LogsTab::Application),
            ),
            page_tab(
                t,
                "logs-tab-opencode",
                LogsTab::Opencode.label(),
                s.logs.tab == LogsTab::Opencode,
                |s: &mut State| s.open_logs_tab(LogsTab::Opencode),
            ),
            page_tab(
                t,
                "logs-tab-nginx",
                LogsTab::Nginx.label(),
                s.logs.tab == LogsTab::Nginx,
                |s: &mut State| s.open_logs_tab(LogsTab::Nginx),
            ),
        ],
    )
}

fn journal_card(s: &State, t: Theme) -> El {
    let path = s.logs.display_path();
    let has_text = !s.logs.edit.text.is_empty();
    let subtitle = format!(
        "Журнал действий приложения и фоновых задач. Файл: {path}. Хранятся последние записи, старые файлы ротируются."
    );
    card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(16.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(card_title(t, "Журнал приложения", &subtitle)),
                )
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .shrink()
                        .child(button(
                            "Обновить",
                            ButtonKind::Secondary,
                            true,
                            t,
                            |s: &mut State| s.refresh_logs(),
                        ))
                        .child(button_tx(
                            "Скопировать",
                            ButtonKind::Primary,
                            has_text,
                            t,
                            |s: &mut State, tx: &mut rune::Tx| {
                                let text = s.logs.edit.text.clone();
                                if text.is_empty() {
                                    return;
                                }
                                tx.copy(text);
                                s.set_toast("Журнал скопирован в буфер обмена", true);
                            },
                        )),
                ),
        )
        .child(viewer(
            t,
            "Содержимое журнала",
            &s.logs.edit,
            "Записей пока нет — журнал заполняется по мере работы приложения.",
        ))
}

fn container_card(s: &State, t: Theme, tab: LogsTab) -> El {
    let Some(slot) = s.logs.container(tab) else {
        return card(t);
    };
    let label = tab.label();
    let subtitle = match tab {
        LogsTab::Opencode => {
            "Последние строки журнала контейнера opencode (docker compose logs --no-color)."
        }
        LogsTab::Nginx => {
            "Последние строки журнала контейнера nginx — сервис proxy в docker compose."
        }
        LogsTab::Application => "",
    };
    let has_text = !slot.edit.text.is_empty();
    let placeholder = if slot.loading {
        "Загружаю логи…"
    } else {
        "Логов пока нет — запустите окружение и нажмите «Обновить»."
    };
    let mut card = card(t).child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .gap(16.0)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(card_title(t, label, subtitle)),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .shrink()
                    .child(button(
                        "Обновить",
                        ButtonKind::Secondary,
                        !slot.loading,
                        t,
                        move |s: &mut State| s.refresh_logs_tab(tab),
                    ))
                    .child(button_tx(
                        "Скопировать",
                        ButtonKind::Primary,
                        has_text,
                        t,
                        move |s: &mut State, tx: &mut rune::Tx| {
                            let Some(slot) = s.logs.container(tab) else {
                                return;
                            };
                            let text = slot.edit.text.clone();
                            if text.is_empty() {
                                return;
                            }
                            tx.copy(text);
                            s.set_toast(
                                format!("{} скопированы в буфер обмена", tab.label()),
                                true,
                            );
                        },
                    )),
            ),
    );
    if let Some(error) = &slot.error {
        card = card.child(error_row(t, &format!("{label}: {error}")));
    }
    card.child(viewer(t, "Содержимое", &slot.edit, placeholder))
}

fn viewer(t: Theme, label: &str, edit: &rune::TextEdit, placeholder: &str) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(
            text(label.to_string())
                .font(TINY)
                .color(t.text_secondary),
        )
        .child(
            text_input(edit, MONO_SMALL)
                .label(label.to_string())
                .placeholder(placeholder.to_string(), t.text_secondary.alpha(0.55))
                .h(460.0)
                .min_h(0.0)
                .return_inserts_newline(true)
                .padding(12.0)
                .radius(9.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .border_layout()
                .color(t.text)
                .read_only(true),
        )
}
