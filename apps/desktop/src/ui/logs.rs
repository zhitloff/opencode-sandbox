//! Logs page: the application journal stored in `~/.opencode-sandbox/logs/`.

use crate::theme::Theme;
use rune::{El, col, row, text, text_input};

use crate::state::State;
use crate::ui::components::*;

pub fn view(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.0).padding(24.0);
    if let Some(error) = &s.logs.error {
        page = page.child(error_row(
            t,
            &format!("Не удалось прочитать журнал: {error}"),
        ));
    }
    page = page.child(journal_card(s, t));
    page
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
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(
                    text("Содержимое журнала".to_string())
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(
                    text_input(&s.logs.edit, MONO_SMALL)
                        .label("Содержимое журнала".to_string())
                        .placeholder(
                            "Записей пока нет — журнал заполняется по мере работы приложения."
                                .to_string(),
                            t.text_secondary.alpha(0.55),
                        )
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
                ),
        )
}
