//! Application journal written next to the user-level settings.
//!
//! The log lives in `~/.opencode-sandbox/logs/app.log`. Records are appended
//! under a process-wide mutex, so background docker tasks and UI actions can
//! write safely. When the file reaches [`MAX_LOG_BYTES`], it is rotated to
//! `app.log.1`; the previous file is kept for context and replaced on the next
//! rotation. Logging never fails the caller: write errors are ignored.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{ConfigError, FileIo, home_dir};

/// Size after which the current journal is rotated.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// `~/.opencode-sandbox/logs/app.log`.
pub fn default_log_file() -> PathBuf {
    default_log_dir().join("app.log")
}

/// `~/.opencode-sandbox/logs`.
pub fn default_log_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
        .join("logs")
}

/// Append-only text journal at a fixed path.
#[derive(Clone, Debug)]
pub struct AppLog {
    path: PathBuf,
}

impl AppLog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn info(&self, message: impl AsRef<str>) {
        self.record("INFO", message.as_ref());
    }

    pub fn warn(&self, message: impl AsRef<str>) {
        self.record("WARN", message.as_ref());
    }

    pub fn error(&self, message: impl AsRef<str>) {
        self.record("ERROR", message.as_ref());
    }

    /// Appends one timestamped record. Never panics and never returns errors.
    pub fn record(&self, level: &str, message: &str) {
        let stamp = timestamp_utc();
        let mut text = String::new();
        for (index, line) in message.lines().enumerate() {
            if index == 0 {
                text.push_str(&format!("{stamp} {level:<5} {line}\n"));
            } else {
                text.push_str("                        ");
                text.push_str(line);
                text.push('\n');
            }
        }
        if message.is_empty() {
            text.push_str(&format!("{stamp} {level:<5}\n"));
        }
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        self.rotate_if_needed();
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = file.write_all(text.as_bytes());
        }
    }

    fn rotate_if_needed(&self) {
        let Ok(metadata) = std::fs::metadata(&self.path) else {
            return;
        };
        if metadata.len() < MAX_LOG_BYTES {
            return;
        }
        let rotated = rotated_path(&self.path);
        let _ = std::fs::remove_file(&rotated);
        let _ = std::fs::rename(&self.path, &rotated);
    }

    /// Whole journal: the rotated previous file followed by the current one.
    pub fn read(&self) -> Result<String, ConfigError> {
        let mut bytes = Vec::new();
        if let Ok(previous) = std::fs::read(rotated_path(&self.path)) {
            bytes.extend_from_slice(&previous);
        }
        if let Ok(current) = std::fs::read(&self.path) {
            bytes.extend_from_slice(&current);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Last `max_bytes` of the journal, starting at a line boundary.
    pub fn read_tail(&self, max_bytes: usize) -> Result<String, ConfigError> {
        let text = self.read()?;
        let bytes = text.as_bytes();
        if bytes.len() <= max_bytes {
            return Ok(text);
        }
        let cut = bytes.len() - max_bytes;
        let start = bytes[cut..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| cut + offset + 1)
            .unwrap_or(cut);
        Ok(String::from_utf8_lossy(&bytes[start..]).into_owned())
    }

    /// Removes the current journal and the rotated previous one.
    pub fn clear(&self) -> Result<(), ConfigError> {
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let rotated = rotated_path(&self.path);
        if rotated.exists() {
            std::fs::remove_file(&rotated)
                .map_err(|e| ConfigError::new(format!("Не удалось очистить журнал: {e}")))?;
        }
        if self.path.exists() {
            FileIo::write(&self.path, "")
                .map_err(|e| ConfigError::new(format!("Не удалось очистить журнал: {e}")))?;
        }
        Ok(())
    }
}

fn rotated_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

/// UTC time in `YYYY-MM-DD HH:MM:SSZ` form; no external time crate needed.
fn timestamp_utc() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (hour, minute, second) = (time / 3600, (time % 3600) / 60, time % 60);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}Z")
}

/// Converts days since 1970-01-01 to a proleptic Gregorian date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn temp_log_path() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ocbox-log-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("logs").join("app.log")
    }

    #[test]
    fn default_log_lives_in_opencode_sandbox_dir() {
        let path = default_log_file();
        assert!(path.ends_with(".opencode-sandbox/logs/app.log"));
    }

    #[test]
    fn record_appends_timestamped_lines() {
        let path = temp_log_path();
        let log = AppLog::new(&path);
        log.info("Запуск");
        log.error("Строка 1\nСтрока 2");

        let text = log.read().unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "многострочное сообщение сохраняет строки");
        assert!(lines[0].contains(" INFO  Запуск"), "{}", lines[0]);
        assert!(lines[1].contains(" ERROR Строка 1"), "{}", lines[1]);
        assert!(lines[2].starts_with("                        Строка 2"));
        assert!(
            lines[0].starts_with("20") && lines[0].as_bytes()[19] == b'Z',
            "метка времени в начале строки: {}",
            lines[0]
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn read_tail_starts_on_a_line_boundary() {
        let path = temp_log_path();
        let log = AppLog::new(&path);
        for index in 0..20 {
            log.info(format!("запись номер {index}"));
        }
        let tail = log.read_tail(120).unwrap();
        assert!(tail.len() <= 120);
        assert!(tail.lines().all(|line| line.contains(" INFO  ")));
        let last = tail.lines().last().unwrap();
        assert!(last.ends_with("запись номер 19"), "{last}");
    }

    #[test]
    fn clear_removes_records() {
        let path = temp_log_path();
        let log = AppLog::new(&path);
        log.info("что-то");
        log.clear().unwrap();
        assert_eq!(log.read().unwrap(), "");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn civil_dates_match_known_epochs() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(20_454), (2026, 1, 1));
    }
}
