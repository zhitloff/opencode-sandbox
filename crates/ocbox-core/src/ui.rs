//! Links into the opencode web UI.
//!
//! The web app accepts `auth_token` in the query string: it is the base64 of
//! `opencode:<password>` and both authorises the page load and lets the UI
//! connect to the server without showing the pairing/password screen. The
//! token is a supported opencode mechanism, not an app-specific hack.

/// Address of the UI published by the nginx proxy.
///
/// Открываем по `127.0.0.1`, а не по `localhost`: браузер хранит сохранённые
/// серверы opencode в localStorage, привязанном к origin. Если там осталась
/// старая запись с прежним паролем (после пересоздания контейнера он меняется),
/// UI подставляет её вместо `auth_token` из ссылки и показывает экран
/// подключения. Чистый origin `127.0.0.1` обходит такие устаревшие записи.
pub const UI_BASE_URL: &str = "http://127.0.0.1:4096/";

/// Builds the UI address, adding an `auth_token` for a one-click sign-in when
/// the password is already known. Without a password the plain address opens
/// the usual connect screen.
pub fn ui_url(password: Option<&str>) -> String {
    match password.map(str::trim).filter(|value| !value.is_empty()) {
        Some(password) => {
            let token = base64(format!("opencode:{password}").as_bytes());
            format!("{UI_BASE_URL}?auth_token={}", percent_encode(&token))
        }
        None => UI_BASE_URL.to_string(),
    }
}

/// `+`, `/` and `=` are legal in base64 but have a special meaning in a query
/// string (`+` becomes a space, for example), so escape them.
fn percent_encode(token: &str) -> String {
    let mut encoded = String::with_capacity(token.len());
    for ch in token.chars() {
        match ch {
            '+' => encoded.push_str("%2B"),
            '/' => encoded.push_str("%2F"),
            '=' => encoded.push_str("%3D"),
            other => encoded.push(other),
        }
    }
    encoded
}

fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);

        output.push(ALPHABET[(first >> 2) as usize] as char);
        output.push(ALPHABET[(((first & 0b11) << 4) | (second >> 4)) as usize] as char);
        if chunk.len() > 1 {
            output.push(ALPHABET[(((second & 0b1111) << 2) | (third >> 6)) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(ALPHABET[(third & 0b111111) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_password_opens_the_connect_screen() {
        assert_eq!(ui_url(None), "http://127.0.0.1:4096/");
        assert_eq!(ui_url(Some("")), "http://127.0.0.1:4096/");
        assert_eq!(ui_url(Some("   ")), "http://127.0.0.1:4096/");
    }

    #[test]
    fn password_becomes_an_auth_token() {
        assert_eq!(
            ui_url(Some("test")),
            "http://127.0.0.1:4096/?auth_token=b3BlbmNvZGU6dGVzdA%3D%3D"
        );
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(
            base64(b"opencode:oIqQuLteybdE3wZ4BL6CobW-9geOKiqilLiBtlZtWok"),
            "b3BlbmNvZGU6b0lxUXVMdGV5YmRFM3daNEJMNkNvYlctOWdlT0tpcWlsTGlCdGxadFdvaw=="
        );
    }
}
