//! Small design-system helpers shared by every page.

use rune::Color;
use rune::tok::TextStyle;
use rune::{El, Shadow, TextEdit, col, el, row, text, text_input};

use crate::theme::Theme;

pub const HERO: TextStyle = TextStyle::new(28.0, 700.0);
pub const H1: TextStyle = TextStyle::new(20.0, 650.0);
pub const H2: TextStyle = TextStyle::new(15.0, 650.0);
pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
pub const SMALL: TextStyle = TextStyle::new(12.0, 450.0);
pub const TINY: TextStyle = TextStyle::new(11.0, 500.0);
pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono();
pub const MONO_SMALL: TextStyle = TextStyle::new(11.0, 400.0).mono();

/// Высота однострочного поля ввода и его рамки — общие для всех форм.
const FIELD_HEIGHT: f32 = 36.0;
const FIELD_BORDER: f32 = 1.0;

/// Внутренний отступ по вертикали, при котором строка встаёт по центру поля.
fn field_padding_y() -> f32 {
    ((FIELD_HEIGHT - 2.0 * FIELD_BORDER - BODY.line_px()) / 2.0).max(0.0)
}

/// Акцент кнопок и активных элементов (в VS Code — цвет кнопки).
pub fn accent(t: Theme) -> Color {
    t.accent
}

/// Мягкая заливка акцентом: выделенные пункты, герой-карточка, шаги.
pub fn accent_soft(t: Theme) -> Color {
    t.accent_text.alpha(if t.dark { 0.18 } else { 0.12 })
}

/// Акцентный текст и ссылки (в VS Code — светлее кнопки).
pub fn accent_text(t: Theme) -> Color {
    t.accent_text
}

pub fn good(t: Theme) -> Color {
    t.good
}

pub fn warn(t: Theme) -> Color {
    t.warn
}

pub fn danger(t: Theme) -> Color {
    t.danger
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    Subtle,
}

pub fn button<S: 'static>(
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    t: Theme,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let element = button_element(label, kind, enabled, t).disabled(!enabled);
    if enabled {
        element.on_press(on_press)
    } else {
        element.opacity(0.45)
    }
}

pub fn button_tx<S: 'static>(
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    t: Theme,
    on_press: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    let element = button_element(label, kind, enabled, t).disabled(!enabled);
    if enabled {
        element.on_press(on_press)
    } else {
        element.opacity(0.45)
    }
}

fn button_element(label: &str, kind: ButtonKind, enabled: bool, t: Theme) -> El {
    let (bg, fg, border) = if !enabled {
        (t.control_track, t.text_secondary, None)
    } else {
        match kind {
            ButtonKind::Primary => (accent(t), t.on_accent, None),
            ButtonKind::Secondary => (t.card, t.text, Some(t.card_border)),
            ButtonKind::Ghost => (Color::TRANSPARENT, t.text_secondary, None),
            ButtonKind::Danger => (danger(t).alpha(0.14), danger(t), Some(danger(t).alpha(0.3))),
            ButtonKind::Subtle => (t.control_track, t.text, None),
        }
    };
    let hover = match kind {
        ButtonKind::Primary => t.accent_hover,
        ButtonKind::Danger => danger(t).alpha(0.22),
        _ => t.hover,
    };
    let press = match kind {
        ButtonKind::Primary => t.accent_press,
        _ => t.press,
    };
    let mut element = el()
        .px(14.0)
        .py(7.0)
        .min_h(34.0)
        .radius(8.0)
        .center()
        .focusable(enabled)
        .role("button")
        .label(label.to_string())
        .fill(bg)
        .hover_fill(hover)
        .press_fill(press)
        .child(text(label.to_string()).font(SMALL).color(fg));
    if let Some(border) = border {
        element = element.border(1.0, border).border_layout();
    }
    element
}

/// Состояние, которое умеет отметить свою страницу как изменённую. Поля ввода
/// вызывают его сами — обёртка вокруг поля для этого не годится: обработчик
/// ввода ставится только на сам `text_input`.
pub trait PageDirty {
    fn mark_page_dirty(&mut self);
}

/// Рамка однострочного ввода — общая для полей с подписью и ячеек таблицы.
fn input_frame(t: Theme, label: &str, edit: &TextEdit) -> El {
    text_input(edit, BODY)
        .single_line()
        .label(label.to_string())
        .h(FIELD_HEIGHT)
        // Однострочный ввод рисует текст от верхнего края, поэтому
        // вертикальный отступ делаем симметричным и текст встаёт по центру.
        .py(field_padding_y())
        .px(10.0)
        .radius(7.0)
        .border(1.0, t.card_border)
        .border_layout()
        .color(t.text)
}

pub fn field<S: PageDirty + 'static>(
    t: Theme,
    label: &str,
    edit: &TextEdit,
    placeholder: &str,
    on_edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(
            input_frame(t, label, edit)
                .placeholder(placeholder.to_string(), t.text_secondary.alpha(0.55))
                .fill(t.bg)
                .caret_color(accent(t))
                .on_edit(on_edit)
                .on_input_change(|s: &mut S, _tx| s.mark_page_dirty()),
        )
}

/// Поле только для просмотра: значение видно и его можно выделить, но изменить —
/// лишь после перехода в режим редактирования.
pub fn readonly_field(t: Theme, label: &str, edit: &TextEdit) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(
            input_frame(t, label, edit)
                .fill(t.control_track)
                .read_only(true),
        )
}

/// Поле-выбор: значение и шеврон, по нажатию раскрывает список вариантов.
///
/// `key` нужен, чтобы выпадающий список нашёл поле: он позиционируется
/// относительно него (`El::anchored`).
pub fn select_trigger<S: 'static>(
    t: Theme,
    key: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    open: bool,
    enabled: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let has_value = !value.trim().is_empty();
    let mut trigger = row()
        .key(key.to_string())
        .w_full()
        .h(FIELD_HEIGHT)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .border(1.0, if open { accent(t) } else { t.card_border })
        .border_layout()
        .fill(t.bg)
        .focusable(enabled)
        .role("combobox")
        .label(label.to_string())
        .has_popup(rune::HasPopup::Listbox)
        .expanded(open)
        .child(
            text(if has_value {
                value.trim().to_string()
            } else {
                placeholder.to_string()
            })
            .font(BODY)
            .color(if has_value {
                t.text
            } else {
                t.text_secondary.alpha(0.55)
            })
            .grow(1.0)
            .truncate(),
        )
        .child(text("▾".to_string()).font(SMALL).color(t.text_secondary));
    if enabled {
        trigger = trigger.on_press(on_press);
    } else {
        trigger = trigger.opacity(0.45);
    }
    trigger
}

/// Поле-выбор с подписью — как [`field`], но вместо ввода раскрывает список.
pub fn select_field<S: 'static>(
    t: Theme,
    key: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    open: bool,
    enabled: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(select_trigger(
            t,
            key,
            label,
            value,
            placeholder,
            open,
            enabled,
            on_press,
        ))
}

/// Строка выпадающего списка: подпись и галочка у выбранного варианта.
pub fn select_option<S: 'static>(
    t: Theme,
    label: &str,
    selected: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .padding(8.0)
        .radius(7.0)
        .hover_fill(t.hover)
        .focusable(true)
        .role("option")
        .label(label.to_string())
        .checked(selected)
        .on_press(on_press)
        .child(
            text(label.to_string())
                .font(MONO_SMALL)
                .color(if selected { accent_text(t) } else { t.text })
                .grow(1.0)
                .truncate(),
        )
        .child(
            text(if selected { "✓" } else { "" }.to_string())
                .font(SMALL)
                .color(accent_text(t)),
        )
}

/// Ячейка таблицы: то же поле, но без подписи — названия колонок стоят в шапке.
pub fn table_cell<S: PageDirty + 'static>(
    t: Theme,
    label: &str,
    edit: &TextEdit,
    placeholder: &str,
    editable: bool,
    on_edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
) -> El {
    let cell = input_frame(t, label, edit);
    if editable {
        cell.placeholder(placeholder.to_string(), t.text_secondary.alpha(0.55))
            .fill(t.bg)
            .caret_color(accent(t))
            .on_edit(on_edit)
            .on_input_change(|s: &mut S, _tx| s.mark_page_dirty())
    } else {
        cell.fill(t.control_track).read_only(true)
    }
}

/// Подпись колонки в шапке таблицы.
pub fn table_head(t: Theme, label: &str) -> El {
    text(label.to_string())
        .font(TINY)
        .color(t.text_secondary)
        .px(10.0)
}

pub fn text_area<S: PageDirty + 'static>(
    t: Theme,
    label: &str,
    edit: &TextEdit,
    placeholder: &str,
    min_height: f32,
    on_edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(
            text_input(edit, MONO)
                .label(label.to_string())
                .placeholder(placeholder.to_string(), t.text_secondary.alpha(0.55))
                .min_h(min_height)
                .return_inserts_newline(true)
                .padding(10.0)
                .radius(7.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .border_layout()
                .color(t.text)
                .caret_color(accent(t))
                .on_edit(on_edit)
                .on_input_change(|s: &mut S, _tx| s.mark_page_dirty()),
        )
}

/// Многострочное поле только для просмотра: значение видно целиком, но правка —
/// лишь после перехода в режим редактирования.
pub fn readonly_text_area(t: Theme, label: &str, edit: &TextEdit, min_height: f32) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(
            text_input(edit, MONO)
                .label(label.to_string())
                .min_h(min_height)
                .return_inserts_newline(true)
                .padding(10.0)
                .radius(7.0)
                .fill(t.control_track)
                .border(1.0, t.card_border)
                .border_layout()
                .color(t.text)
                .read_only(true),
        )
}

pub fn card(t: Theme) -> El {
    col()
        .w_full()
        .gap(12.0)
        .padding(18.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .border_layout()
}

pub fn two_fields(left: El, right: El) -> El {
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(col().grow(1.0).min_w(0.0).child(left))
        .child(col().grow(1.0).min_w(0.0).child(right))
}

pub fn code_area<S: PageDirty + 'static>(
    t: Theme,
    edit: &TextEdit,
    placeholder: &str,
    min_height: f32,
    on_edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
) -> El {
    text_input(edit, MONO)
        .label("Текстовый редактор".to_string())
        .placeholder(placeholder.to_string(), t.text_secondary.alpha(0.55))
        .min_h(min_height)
        .return_inserts_newline(true)
        .padding(12.0)
        .radius(9.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .border_layout()
        .color(t.text)
        .caret_color(accent(t))
        .on_edit(on_edit)
        .on_input_change(|s: &mut S, _tx| s.mark_page_dirty())
}

pub fn flat_card(t: Theme) -> El {
    col()
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(10.0)
        .fill(t.control_track)
}

pub fn card_title(t: Theme, title: &str, subtitle: &str) -> El {
    col()
        .w_full()
        .min_w(0.0)
        .shrink()
        .gap(3.0)
        .child(text(title.to_string()).font(H2).color(t.text))
        .child(
            text(subtitle.to_string())
                .font(SMALL)
                .color(t.text_secondary)
                .wrap(),
        )
}

/// Модальное окно поверх страницы: затемнение, карточка по центру и действия справа.
///
/// Клик мимо карточки и Escape вызывают `on_dismiss` — обычно это «Отмена».
pub fn dialog<S: 'static>(
    t: Theme,
    key: &str,
    title: &str,
    message: &str,
    actions: impl IntoIterator<Item = El>,
    on_dismiss: impl Fn(&mut S) + 'static,
) -> El {
    let dismiss = std::rc::Rc::new(on_dismiss);
    let scrim = dismiss.clone();
    el().key(key.to_string())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.scrim)
        .center()
        .child(
            col()
                .w(460.0)
                .gap(16.0)
                .padding(20.0)
                .radius(12.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .border_layout()
                .box_shadow(Shadow {
                    x: 0.0,
                    y: 14.0,
                    blur: 48.0,
                    spread: 0.0,
                    color: t.shadow,
                    inset: false,
                })
                .role("dialog")
                .label(title.to_string())
                .modal(true, move |s: &mut S| scrim(s))
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(text(title.to_string()).font(H2).color(t.text))
                        .child(
                            text(message.to_string())
                                .font(SMALL)
                                .color(t.text_secondary)
                                .wrap(),
                        ),
                )
                .child(row().w_full().justify_end().gap(8.0).children(actions)),
        )
}

pub fn pill(_t: Theme, label: &str, color: Color) -> El {
    row()
        .px(9.0)
        .py(4.0)
        .radius(999.0)
        .gap(6.0)
        .center_y()
        .w_fit()
        .fill(color.alpha(0.14))
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(text(label.to_string()).font(TINY).color(color))
}

pub fn stat_tile(t: Theme, label: &str, value: &str, hint: &str) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .padding(14.0)
        .radius(10.0)
        .fill(t.control_track)
        .child(text(label.to_string()).font(TINY).color(t.text_secondary))
        .child(text(value.to_string()).font(H1).color(t.text).truncate())
        .child(
            text(hint.to_string())
                .font(SMALL)
                .color(t.text_secondary)
                .truncate(),
        )
}

pub fn divider(t: Theme) -> El {
    el().w_full().h(1.0).fill(t.separator)
}

pub fn segment<S: 'static>(
    t: Theme,
    label: &str,
    active: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    el().px(12.0)
        .py(6.0)
        .radius(7.0)
        .center()
        .focusable(true)
        .role("tab")
        .label(label.to_string())
        .fill(if active { t.bg } else { Color::TRANSPARENT })
        .hover_fill(if active { t.bg } else { t.hover })
        .on_press(on_press)
        .child(text(label.to_string()).font(SMALL).color(if active {
            t.text
        } else {
            t.text_secondary
        }))
}

pub fn segmented(t: Theme, children: impl IntoIterator<Item = El>) -> El {
    row()
        .w_fit()
        .gap(2.0)
        .padding(3.0)
        .radius(9.0)
        .fill(t.control_track)
        .children(children)
}

/// Таб страницы: подпись с акцентной чертой под ней. Подчёркивание есть только у
/// активного таба, а линия под всей полосой отделяет её от содержимого.
pub fn page_tab<S: 'static>(
    t: Theme,
    key: &str,
    label: &str,
    active: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    col()
        .w_fit()
        .gap(5.0)
        .focusable(true)
        .role("tab")
        .key(key.to_string())
        .label(label.to_string())
        .checked(active)
        .on_press(on_press)
        .child(
            text(label.to_string())
                .font(H2)
                .color(if active { t.text } else { t.text_secondary })
                .px(2.0),
        )
        .child(el().w_full().h(2.0).radius(1.0).fill(if active {
            accent(t)
        } else {
            Color::TRANSPARENT
        }))
}

pub fn page_tabs(t: Theme, children: impl IntoIterator<Item = El>) -> El {
    col()
        .w_full()
        .gap(0.0)
        .child(row().w_full().gap(18.0).items_end().children(children))
        .child(divider(t))
}

pub fn warning_row(t: Theme, message: &str) -> El {
    row()
        .w_full()
        .gap(9.0)
        .center_y()
        .padding(10.0)
        .radius(8.0)
        .fill(warn(t).alpha(0.12))
        .child(el().size(6.0, 6.0).radius(3.0).fill(warn(t)))
        .child(
            text(message.to_string())
                .font(SMALL)
                .color(t.text)
                .wrap()
                .shrink(),
        )
}

pub fn error_row(t: Theme, message: &str) -> El {
    row()
        .w_full()
        .gap(9.0)
        .center_y()
        .padding(10.0)
        .radius(8.0)
        .fill(danger(t).alpha(0.12))
        .child(el().size(6.0, 6.0).radius(3.0).fill(danger(t)))
        .child(
            text(message.to_string())
                .font(SMALL)
                .color(t.text)
                .wrap()
                .shrink(),
        )
}

pub fn success_row(t: Theme, message: &str) -> El {
    row()
        .w_full()
        .gap(9.0)
        .center_y()
        .padding(10.0)
        .radius(8.0)
        .fill(good(t).alpha(0.12))
        .child(el().size(6.0, 6.0).radius(3.0).fill(good(t)))
        .child(
            text(message.to_string())
                .font(SMALL)
                .color(t.text)
                .wrap()
                .shrink(),
        )
}

pub fn switch<S: 'static>(
    t: Theme,
    key: &str,
    label: &str,
    value: bool,
    enabled: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let mut toggle = el()
        .key(key.to_string())
        .size(36.0, 20.0)
        .radius(10.0)
        .focusable(enabled)
        .role("switch")
        .label(label.to_string())
        .checked(value)
        .disabled(!enabled)
        .fill(if value { accent(t) } else { t.control_off })
        .child(
            el().size(16.0, 16.0)
                .radius(8.0)
                .fill(t.knob)
                .absolute(if value { 18.0 } else { 2.0 }, 2.0),
        );
    if enabled {
        toggle = toggle.on_press(on_press);
    } else {
        toggle = toggle.opacity(0.45);
    }
    toggle
}

pub fn toggle_row<S: 'static>(
    t: Theme,
    label: &str,
    hint: &str,
    value: bool,
    enabled: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let key = format!("toggle-{label}");
    row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .padding(10.0)
        .radius(8.0)
        .fill(t.control_track)
        .child(
            col()
                .gap(2.0)
                .shrink()
                .child(text(label.to_string()).font(SMALL).color(t.text))
                .child(text(hint.to_string()).font(TINY).color(t.text_secondary)),
        )
        .child(switch(t, &key, label, value, enabled, on_press))
}

pub fn muted(t: Theme, value: &str) -> El {
    text(value.to_string()).font(SMALL).color(t.text_secondary)
}

pub fn path_text(t: Theme, value: &str) -> El {
    text(value.to_string())
        .font(MONO_SMALL)
        .color(t.text_secondary)
        .truncate_middle()
        .shrink()
}
