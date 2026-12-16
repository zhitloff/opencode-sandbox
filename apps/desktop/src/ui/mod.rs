//! Root layout: navigation rail, header, page and status bar.

mod components;
mod docker;
mod env;
mod environment;
mod logs;
mod models;
mod overview;
mod proxy;

use rune::{Color, Cx, El, Icon, ScrollSpec, Shadow, col, el, icon, row, text};

use crate::state::{Section, State};
use crate::theme::Theme;
pub use components::PageDirty;
use components::*;

/// Полоса прозрачного заголовка окна macOS: там система рисует «светофор»,
/// поэтому содержимое начинается ниже, иначе название приложения наезжает на
/// кнопки окна. На других платформах полосы нет — там рамка окна своя.
#[cfg(target_os = "macos")]
const TITLEBAR_BAND: f32 = 28.0;
#[cfg(not(target_os = "macos"))]
const TITLEBAR_BAND: f32 = 0.0;

pub fn view(s: &State, _cx: &mut Cx<State>) -> El {
    let t = Theme::current(s.dark);
    let page = row()
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(sidebar(s, t))
        .child(el().w(1.0).h_full().fill(t.separator))
        .child(
            col()
                .grow(1.0)
                .h_full()
                .min_h(0.0)
                .min_w(0.0)
                .child(titlebar_band(t))
                .child(header(s, t))
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(page(s, t)),
                )
                .child(status_bar(s, t)),
        );
    let mut root = col().w_full().h_full().fill(t.bg).child(page);
    // Список пакетов рисуется поверх страницы, иначе его обрезает прокрутка.
    if let Some(menu) = models::package_menu(s, t) {
        root = root.child(menu);
    }
    // Подтверждения рисуются поверх всей страницы, а не внутри неё.
    if let Some(dialog) = models::free_models_restart_dialog(s, t) {
        root = root.child(dialog);
    }
    if let Some(dialog) = models::delete_dialog(s, t) {
        root = root.child(dialog);
    }
    if let Some(dialog) = proxy::delete_dialog(s, t) {
        root = root.child(dialog);
    }
    if let Some(dialog) = env::forget_dialog(s, t) {
        root = root.child(dialog);
    }
    if let Some(dialog) = discard_dialog(s, t) {
        root = root.child(dialog);
    }
    root
}

/// Окно подтверждения: отменить правки, ещё не записанные на диск.
fn discard_dialog(s: &State, t: Theme) -> Option<El> {
    let documents = s.dirty_documents();
    if !s.pending_discard || documents.is_empty() {
        return None;
    }
    let message = format!(
        "Правки в {} не сохранены. Если отменить, файлы будут перечитаны с диска, а изменения пропадут.",
        join_documents(&documents)
    );
    Some(dialog(
        t,
        "discard-dialog",
        "Отменить изменения?",
        &message,
        [
            button(
                "Вернуться",
                ButtonKind::Secondary,
                true,
                t,
                |s: &mut State| {
                    s.pending_discard = false;
                },
            ),
            button(
                "Отменить изменения",
                ButtonKind::Danger,
                true,
                t,
                |s: &mut State| s.discard_changes(),
            ),
        ],
        |s: &mut State| s.pending_discard = false,
    ))
}

/// Перечисление файлов по-русски: «a», «a и b», «a, b и c».
fn join_documents(documents: &[&str]) -> String {
    match documents {
        [] => String::new(),
        [only] => only.to_string(),
        [head @ .., last] => format!("{} и {last}", head.join(", ")),
    }
}

fn page(s: &State, t: Theme) -> El {
    match s.section {
        Section::Overview => overview::view(s, t),
        Section::Docker => docker::view(s, t),
        Section::Opencode => models::view(s, t),
        Section::Proxy => proxy::view(s, t),
        Section::Env => env::view(s, t),
        Section::Environment => environment::view(s, t),
        Section::Logs => logs::view(s, t),
    }
}

fn sidebar(s: &State, t: Theme) -> El {
    let mut nav = col().w_full().gap(3.0);
    for section in Section::ALL {
        nav = nav.child(nav_item(s, t, section));
    }

    col()
        .w(236.0)
        .h_full()
        .fill(t.card)
        .padding(14.0)
        .pt(14.0 + TITLEBAR_BAND)
        .gap(18.0)
        .child(brand(s, t))
        .child(nav)
        .child(el().grow(1.0).min_h(0.0))
        .child(footer(s, t))
}

/// Пустая полоса под кнопками окна macOS; за неё же удобно тянуть окно.
fn titlebar_band(t: Theme) -> El {
    el().w_full().h(TITLEBAR_BAND).fill(t.bg).window_drag()
}

fn brand(s: &State, t: Theme) -> El {
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(4.0)
        .child(
            el().size(34.0, 34.0)
                .radius(9.0)
                .center()
                .fill(accent(t))
                .child(text("OC".to_string()).font(TINY).color(t.on_accent)),
        )
        .child(
            col()
                .gap(1.0)
                .min_w(0.0)
                .child(
                    text("OpenCode Sandbox".to_string())
                        .font(SMALL)
                        .color(t.text),
                )
                .child(
                    text(format!("v{} · Rust + Rune", env!("CARGO_PKG_VERSION")))
                        .font(TINY)
                        .color(t.text_secondary),
                ),
        )
        .child(el().grow(1.0))
        .child(if s.any_dirty() {
            el().size(7.0, 7.0).radius(4.0).fill(warn(t))
        } else {
            el().size(7.0, 7.0)
        })
}

fn nav_item(s: &State, t: Theme, section: Section) -> El {
    let active = s.section == section;
    let dirty = s.section_dirty(section);
    let mut item = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(8.0)
        .radius(9.0)
        .fill(if active {
            accent_soft(t)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active { accent_soft(t) } else { t.hover })
        .focusable(true)
        .role("tab")
        .key(format!("nav-{}", section.monogram()))
        .label(section.label().to_string())
        .on_press(move |s: &mut State| {
            s.open_section(section);
        })
        .child(
            el().size(26.0, 26.0)
                .radius(7.0)
                .center()
                .fill(if active { accent(t) } else { t.control_track })
                .child(
                    text(section.monogram().to_string())
                        .font(TINY)
                        .color(if active {
                            t.on_accent
                        } else {
                            t.text_secondary
                        }),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(0.0)
                .child(
                    text(section.label().to_string())
                        .font(SMALL)
                        .color(if active { accent_text(t) } else { t.text })
                        .truncate(),
                )
                .child(
                    text(section.hint().to_string())
                        .font(TINY)
                        .color(t.text_secondary)
                        .truncate(),
                ),
        );
    if dirty {
        item = item.child(el().size(6.0, 6.0).radius(3.0).fill(warn(t)));
    }
    item
}

static SUN_ICON: Icon = Icon {
    name: "theme-sun",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.75" stroke="currentColor" stroke-width="1.5" fill="none"/><path d="M8 1.75V3M8 13V14.25M1.75 8H3M13 8H14.25M3.6 3.6L4.45 4.45M11.55 11.55L12.4 12.4M3.6 12.4L4.45 11.55M11.55 4.45L12.4 3.6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};

static MOON_ICON: Icon = Icon {
    name: "theme-moon",
    view: 16.0,
    body: r#"<path d="M13.25 9.5A5.5 5.5 0 0 1 6.5 2.75A5.5 5.5 0 1 0 13.25 9.5Z" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linejoin="round"/>"#,
};

fn footer(s: &State, t: Theme) -> El {
    // Показываем тему, на которую переключимся: в тёмной — солнце, в светлой — луну.
    let (theme_icon, theme_hint) = if s.dark {
        (&SUN_ICON, "Переключить на светлую тему")
    } else {
        (&MOON_ICON, "Переключить на тёмную тему")
    };
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_fit()
                .center()
                .padding(8.0)
                .radius(8.0)
                .fill(t.control_track)
                .hover_fill(t.hover)
                .press_fill(t.press)
                .focusable(true)
                .role("button")
                .key("theme-toggle")
                .label(theme_hint)
                .on_press(|s: &mut State| s.dark = !s.dark)
                .child(icon(theme_icon, 16.0).color(t.accent_text)),
        )
        .child(
            col()
                .w_full()
                .gap(1.0)
                .padding(4.0)
                .child(
                    text("Проект".to_string())
                        .font(TINY)
                        .color(t.text_secondary),
                )
                .child(
                    text(if s.project_label.is_empty() {
                        "не найден".to_string()
                    } else {
                        s.project_label.clone()
                    })
                    .font(MONO_SMALL)
                    .color(t.text_secondary)
                    .truncate_middle(),
                ),
        )
}

fn header(s: &State, t: Theme) -> El {
    let dirty = s.any_dirty();
    let mut save = button(
        "Сохранить",
        ButtonKind::Primary,
        dirty,
        t,
        |s: &mut State| s.save_all(),
    );
    // Пока есть несохранённые изменения, кнопка горит акцентным ореолом.
    if dirty {
        save = save.box_shadow(Shadow {
            x: 0.0,
            y: 2.0,
            blur: 18.0,
            spread: 0.0,
            color: accent(t).alpha(0.5),
            inset: false,
        });
    }
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .gap(16.0)
                .justify_between()
                .center_y()
                .padding(20.0)
                .px(24.0)
                .child({
                    let mut head = col()
                        .gap(3.0)
                        .min_w(0.0)
                        .shrink()
                        .child(text(s.section.title().to_string()).font(H1).color(t.text));
                    let subtitle = s.section.subtitle();
                    if !subtitle.is_empty() {
                        head = head.child(
                            text(subtitle.to_string())
                                .font(SMALL)
                                .color(t.text_secondary)
                                .truncate(),
                        );
                    }
                    head
                })
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(button(
                            "Перечитать",
                            ButtonKind::Ghost,
                            true,
                            t,
                            |s: &mut State| {
                                s.reload_configs();
                            },
                        ))
                        .child(save)
                        .child(button(
                            "Отменить",
                            ButtonKind::Ghost,
                            dirty,
                            t,
                            |s: &mut State| {
                                s.pending_discard = true;
                            },
                        )),
                ),
        )
        .child(divider(t))
}

fn status_bar(s: &State, t: Theme) -> El {
    let (message, color) = match &s.toast {
        Some(toast) if toast.ok => (toast.text.clone(), good(t)),
        Some(toast) => (toast.text.clone(), danger(t)),
        None if s.docker.busy.is_some() => {
            let mut message = format!(
                "Выполняется: {}…",
                s.docker.busy.clone().unwrap_or_default()
            );
            if let Some(progress) = &s.docker.progress {
                message.push(' ');
                message.push_str(progress);
            }
            (message, warn(t))
        }
        None => (
            if s.docker.error.is_some() {
                "Docker недоступен — проверьте Docker Desktop".to_string()
            } else if s.docker.environment().all_running {
                "Окружение работает · UI на http://127.0.0.1:4096/".to_string()
            } else {
                "Готово".to_string()
            },
            if s.docker.error.is_some() {
                danger(t)
            } else {
                t.status_text
            },
        ),
    };
    col().w_full().child(
        row()
            .w_full()
            .h(32.0)
            .px(16.0)
            .gap(12.0)
            .center_y()
            .fill(t.status_bg)
            .child(el().size(6.0, 6.0).radius(3.0).fill(color))
            .child(
                text(message)
                    .font(TINY)
                    .color(t.status_text)
                    .shrink()
                    .truncate_middle(),
            )
            .child(el().grow(1.0))
            .child(
                text(format!(
                    "{}/{} контейнеров · {}",
                    s.docker
                        .containers
                        .iter()
                        .filter(|container| container.running())
                        .count(),
                    s.docker.containers.len(),
                    if s.project_label.is_empty() {
                        "docker-opencode"
                    } else {
                        &s.project_label
                    }
                ))
                .font(TINY)
                .color(t.status_text),
            )
            .child(if s.toast.is_some() {
                el().px(8.0)
                    .py(2.0)
                    .radius(4.0)
                    .focusable(true)
                    .role("button")
                    .label("Закрыть сообщение")
                    .hover_fill(t.status_text.alpha(0.2))
                    .on_press(|s: &mut State| s.toast = None)
                    .child(text("×".to_string()).font(SMALL).color(t.status_text))
            } else {
                el().size(0.0, 0.0)
            }),
    )
}
