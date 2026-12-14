//! Палитра в духе VS Code: тёмная Dark+ и светлая Light+.

use rune::Color;

fn color(value: &str) -> Color {
    rune::hex(value).unwrap_or(Color::WHITE)
}

/// Семантические цвета одного оформления. Поля с теми же именами, что и в
/// `rune::tok::Theme`, плюс акценты и статусы, которые зависят от темы.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub card: Color,
    pub card_border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub separator: Color,
    pub control_track: Color,
    pub control_off: Color,
    pub knob: Color,
    pub hover: Color,
    pub press: Color,
    pub shadow: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_press: Color,
    pub accent_text: Color,
    pub on_accent: Color,
    pub good: Color,
    pub warn: Color,
    pub danger: Color,
    pub scrim: Color,
    pub status_bg: Color,
    pub status_text: Color,
}

impl Theme {
    pub fn current(dark: bool) -> Self {
        if dark { Self::dark_plus() } else { Self::light_plus() }
    }

    /// VS Code Dark+ (default dark).
    fn dark_plus() -> Self {
        Self {
            dark: true,
            bg: color("#1E1E1E"),
            card: color("#252526"),
            card_border: color("#3C3C3C"),
            text: color("#D4D4D4"),
            text_secondary: color("#9D9D9D"),
            separator: color("#3C3C3C"),
            control_track: color("#2D2D30"),
            control_off: color("#5A5A5A"),
            knob: color("#FFFFFF"),
            hover: color("#2A2D2E"),
            press: color("#37373D"),
            shadow: color("#000000").alpha(0.5),
            accent: color("#0E639C"),
            accent_hover: color("#1177BB"),
            accent_press: color("#0A4D7A"),
            accent_text: color("#3794FF"),
            on_accent: color("#FFFFFF"),
            good: color("#89D185"),
            warn: color("#CCA700"),
            danger: color("#F48771"),
            scrim: color("#000000").alpha(0.55),
            status_bg: color("#007ACC"),
            status_text: color("#FFFFFF"),
        }
    }

    /// VS Code Light+ (default light).
    fn light_plus() -> Self {
        Self {
            dark: false,
            bg: color("#FFFFFF"),
            card: color("#F3F3F3"),
            card_border: color("#D4D4D4"),
            text: color("#1F1F1F"),
            text_secondary: color("#717171"),
            separator: color("#E7E7E7"),
            control_track: color("#ECECEC"),
            control_off: color("#CECECE"),
            knob: color("#FFFFFF"),
            hover: color("#E8E8E8"),
            press: color("#D6D6D6"),
            shadow: color("#000000").alpha(0.18),
            accent: color("#007ACC"),
            accent_hover: color("#0062A3"),
            accent_press: color("#005A9E"),
            accent_text: color("#005FB8"),
            on_accent: color("#FFFFFF"),
            good: color("#388A34"),
            warn: color("#BF8803"),
            danger: color("#E51400"),
            scrim: color("#000000").alpha(0.3),
            status_bg: color("#007ACC"),
            status_text: color("#FFFFFF"),
        }
    }
}
