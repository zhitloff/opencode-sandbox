//! Workspace page: where the project is mounted into the container.

use crate::theme::Theme;
use rune::{El, ScrollSpec, col, row, text};

use ocbox_core::short_path;

use crate::state::State;
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.0).padding(24.0);

    if let Some(error) = &s.env.load_error {
        page = page.child(error_row(t, &format!("Не удалось прочитать .env: {error}")));
    }
    if let Some(error) = &s.env.error {
        page = page.child(error_row(t, error));
    }

    page.child(workspace_card(s, t))
}

fn workspace_card(s: &State, t: Theme) -> El {
    let exists = s.workspace_exists();
    let path = s.workspace_display();
    let default_hint = short_path(&ocbox_core::config::default_workspace_dir());
    let status = if exists {
        pill(t, "Каталог найден", good(t))
    } else {
        pill(t, "Каталог не найден", danger(t))
    };
    let mut card = card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(card_title(
                    t,
                    "Каталог проекта",
                    "Монтируется в /workspace. Здесь агент видит ваш проект.",
                ))
                .child(status),
        )
        .child(field(
            t,
            "Путь WORKSPACE",
            &s.env.workspace,
            "/Users/you/project",
            |s: &mut State| &mut s.env.workspace,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(button_tx(
                    "Выбрать папку…",
                    ButtonKind::Secondary,
                    true,
                    t,
                    |s: &mut State, tx: &mut rune::Tx| {
                        let options = rune::FileDialogOptions {
                            title: "Рабочий каталог для opencode".into(),
                            directory: s.workspace_path(),
                            confirm_label: Some("Выбрать".into()),
                            ..Default::default()
                        };
                        tx.open_folder(options, |s: &mut State, result, tx| match result {
                            Ok(Some(path)) => {
                                s.env.set_workspace(&path);
                                s.set_toast(
                                    format!(
                                        "Рабочий каталог: {}",
                                        short_path(&path)
                                    ),
                                    true,
                                );
                                tx.instant();
                            }
                            Ok(None) => {}
                            Err(error) => {
                                let message = format!(
                                    "Не удалось открыть выбор каталога: {error}"
                                );
                                s.log_error(&message);
                                s.env.error = Some(message);
                            }
                        });
                    },
                ))
                .child(button(
                    "Вернуть по умолчанию",
                    ButtonKind::Ghost,
                    !s.env.workspace_is_default(),
                    t,
                    |s: &mut State| match s.env.reset_workspace() {
                        Ok(()) => {
                            s.set_toast("Рабочий каталог сброшен к значению по умолчанию", true)
                        }
                        Err(error) => {
                            s.log_error(format!("Сброс рабочего каталога: {error}"));
                            s.env.error = Some(error);
                        }
                    },
                ))
                .child(
                    text(format!("По умолчанию: {default_hint}"))
                        .font(TINY)
                        .color(t.text_secondary)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    if let Some(recent) = recent_workspaces(s, t) {
        card = card.child(recent);
    }
    card.child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .padding(10.0)
            .radius(8.0)
            .fill(t.control_track)
            .child(
                text(if exists { "●" } else { "○" })
                    .font(MONO)
                    .color(if exists { good(t) } else { danger(t) }),
            )
            .child(path_text(t, &path))
            .child(
                text(if exists {
                    "Путь существует и будет смонтирован в контейнер."
                } else {
                    "Каталог создаётся при запуске, но лучше указать существующий проект."
                })
                .font(TINY)
                .color(t.text_secondary)
                .shrink()
                .wrap(),
            ),
    )
}

/// Таблица каталогов, выбранных ранее: «Выбрать» подставляет путь в поле,
/// «Удалить» убирает каталог из списка. Строк может быть сколько угодно —
/// таблица прокручивается.
fn recent_workspaces(s: &State, t: Theme) -> Option<El> {
    let current = s.workspace_path();
    let entries: Vec<(usize, &std::path::Path)> = s
        .settings
        .recent_workspaces()
        .iter()
        .enumerate()
        .filter(|(_, path)| current.as_deref() != Some(path.as_path()))
        .map(|(index, path)| (index, path.as_path()))
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut rows = col().w_full().gap(0.0);
    for (row_index, (index, path)) in entries.into_iter().enumerate() {
        if row_index > 0 {
            rows = rows.child(divider(t));
        }
        rows = rows.child(recent_row(t, index, path));
    }

    Some(
        col()
            .w_full()
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .center_y()
                    .child(
                        text("Ранее выбранные каталоги".to_string())
                            .font(TINY)
                            .color(t.text_secondary),
                    )
                    .child(
                        text("Нажмите «Выбрать», чтобы подставить путь".to_string())
                            .font(TINY)
                            .color(t.text_secondary.alpha(0.7)),
                    ),
            )
            .child(
                col()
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
                            .child(
                                col()
                                    .w(15.0)
                                    .child(table_head(t, " ")),
                            )
                            .child(
                                col()
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .child(table_head(t, "Каталог")),
                            )
                            .child(col().w(176.0).child(table_head(t, "Действия"))),
                    )
                    .child(divider(t))
                    .child(
                        col()
                            .w_full()
                            .gap(0.0)
                            .max_h(220.0)
                            .scroll(ScrollSpec::default())
                            .child(rows),
                    ),
            ),
    )
}

fn recent_row(t: Theme, index: usize, path: &std::path::Path) -> El {
    let label = short_path(path);
    let target = path.to_path_buf();
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(10.0)
        .hover_fill(t.hover)
        .key(format!("recent-{index}"))
        .child(
            text("○".to_string())
                .font(MONO_SMALL)
                .color(t.text_secondary.alpha(0.5)),
        )
        .child(
            text(label)
                .font(MONO_SMALL)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate_middle(),
        )
        .child(button(
            "Выбрать",
            ButtonKind::Ghost,
            true,
            t,
            move |s: &mut State| s.env.set_workspace(&target),
        ))
        .child(button(
            "Удалить",
            ButtonKind::Ghost,
            true,
            t,
            move |s: &mut State| s.pending_forget_workspace = Some(index),
        ))
}

/// Окно подтверждения: убрать каталог из списка ранее выбранных.
pub fn forget_dialog(s: &State, t: Theme) -> Option<El> {
    let index = s.pending_forget_workspace?;
    let path = s.settings.recent_workspaces().get(index)?;
    let label = short_path(path);
    let message = format!(
        "Каталог «{label}» пропадёт из списка ранее выбранных. Сам каталог на диске и путь WORKSPACE не изменятся."
    );
    Some(dialog(
        t,
        "recent-delete-dialog",
        "Убрать каталог из списка?",
        &message,
        [
            button(
                "Отмена",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.pending_forget_workspace = None;
                },
            ),
            button(
                "Удалить",
                ButtonKind::Danger,
                true,
                t,
                |s: &mut State| {
                    s.confirm_forget_recent_workspace();
                },
            ),
        ],
        |s: &mut State| s.pending_forget_workspace = None,
    ))
}
