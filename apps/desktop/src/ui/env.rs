//! .env page: workspace selection, storage paths and KEY=VALUE variables.

use rune::tok::Theme;
use rune::{El, col, row, text};

use crate::state::{EditorMode, EnvForm, State, short_path};
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.0).padding(24.0).child(top_bar(s, t));

    if let Some(error) = &s.env.load_error {
        page = page.child(error_row(t, &format!("Не удалось прочитать .env: {error}")));
    }
    if let Some(error) = &s.env.error {
        page = page.child(error_row(t, error));
    }

    match s.env.mode {
        EditorMode::Raw => page = page.child(raw_card(s, t)),
        EditorMode::Form => {
            page = page.child(workspace_card(s, t));
            page = page.child(variables(s, t));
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
                s.env.mode == EditorMode::Form,
                |s: &mut State| {
                    if s.env.mode == EditorMode::Raw {
                        s.env.to_form();
                    }
                },
            ),
            segment(t, ".env", s.env.mode == EditorMode::Raw, |s: &mut State| {
                if s.env.mode == EditorMode::Form {
                    s.env.to_raw();
                }
            }),
        ],
    );
    let mut right = row().gap(8.0).center_y().child(mode);
    if s.env.mode == EditorMode::Form {
        right = right.child(button(
            "Добавить переменную",
            ButtonKind::Primary,
            true,
            t,
            |s: &mut State| {
                s.env.add_entry();
            },
        ));
    }
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .child(
            text(match s.env.mode {
                EditorMode::Form => "Переменные окружения",
                EditorMode::Raw => ".env целиком",
            })
            .font(H2)
            .color(t.text),
        )
        .child(right)
}

fn workspace_card(s: &State, t: Theme) -> El {
    let exists = s.workspace_exists();
    let path = s.workspace_display();
    let default_hint = short_path(&ocbox_core::config::default_workspace_dir());
    let status = if exists {
        pill(t, "Каталог найден", good())
    } else {
        pill(t, "Каталог не найден", danger())
    };
    let mut card = card(t)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(card_title(
                    t,
                    "Рабочий каталог",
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
                                s.env.error = Some(format!(
                                    "Не удалось открыть выбор каталога: {error}"
                                ));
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
                        Err(error) => s.env.error = Some(error),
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
                    .color(if exists { good() } else { danger() }),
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

/// Список каталогов, выбранных ранее: нажатие подставляет путь в поле.
fn recent_workspaces(s: &State, t: Theme) -> Option<El> {
    let current = s.workspace_path();
    let entries: Vec<_> = s
        .settings
        .recent_workspaces()
        .iter()
        .filter(|path| current.as_deref() != Some(path.as_path()))
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut list = col().w_full().gap(6.0).child(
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
                text("Нажмите, чтобы подставить путь".to_string())
                    .font(TINY)
                    .color(t.text_secondary.alpha(0.7)),
            ),
    );
    for path in entries {
        let label = short_path(path);
        let target = path.clone();
        let item = row()
            .w_full()
            .gap(10.0)
            .center_y()
            .padding(8.0)
            .radius(7.0)
            .fill(t.control_track)
            .hover_fill(t.hover)
            .press_fill(t.press)
            .focusable(true)
            .role("button")
            .label(label.clone())
            .child(
                text("○".to_string())
                    .font(MONO)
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
            .child(text("Выбрать".to_string()).font(TINY).color(accent()))
            .on_press(move |s: &mut State| s.env.set_workspace(&target));
        list = list.child(item);
    }
    Some(list)
}

fn variables(s: &State, t: Theme) -> El {
    let mut list = card(t).child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .child(card_title(
                t,
                "Переменные",
                "Комментарии и пустые строки сохраняются. WORKSPACE задан выше.",
            ))
            .child(button(
                "Добавить",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.env.add_entry();
                },
            )),
    );
    let mut shown = 0usize;
    for (index, entry) in s.env.entries.iter().enumerate() {
        if entry.key.text.trim() == "WORKSPACE" {
            continue;
        }
        shown += 1;
        list = list.child(env_row(t, entry, index));
    }
    if shown == 0 {
        list = list.child(
            text("Других переменных нет.".to_string())
                .font(SMALL)
                .color(t.text_secondary)
                .padding(8.0),
        );
    }
    list
}

fn env_row(t: Theme, entry: &EnvForm, index: usize) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_end()
        .padding(10.0)
        .radius(9.0)
        .fill(t.control_track)
        .child(col().w(230.0).shrink().child(field(
            t,
            "Ключ",
            &entry.key,
            "OPENCODE_CONFIG",
            rune::edit_access(move |s: &mut State| &mut s.env.entries[index].key),
        )))
        .child(col().grow(1.0).min_w(0.0).child(field(
            t,
            "Значение",
            &entry.value,
            "путь или значение",
            rune::edit_access(move |s: &mut State| &mut s.env.entries[index].value),
        )))
        .child(button(
            "Удалить",
            ButtonKind::Ghost,
            true,
            t,
            move |s: &mut State| {
                if index < s.env.entries.len() {
                    s.env.entries.remove(index);
                }
                s.env.dirty = true;
            },
        ))
}

fn raw_card(s: &State, t: Theme) -> El {
    card(t)
        .child(card_title(
            t,
            ".env",
            "Полный файл. Кавычки добавляются автоматически только при необходимости.",
        ))
        .child(code_area(
            t,
            &s.env.raw,
            "WORKSPACE=\nOPENCODE_CONFIG=\nOPENCODE_DATA=\n",
            420.0,
            |s: &mut State| &mut s.env.raw,
        ))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("После сохранения форма перечитает файл.".to_string())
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
