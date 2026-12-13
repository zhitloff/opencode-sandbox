//! `KEY=VALUE` documents that keep comments and blank lines.
//!
//! Values are stored unquoted; quotes are added back only when docker compose
//! would otherwise misread the value (spaces, `#`, quotes).

/// One `KEY=VALUE` line; comments directly above it travel with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub leading: Vec<String>,
}

impl EnvEntry {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            leading: Vec::new(),
        }
    }
}

/// A parsed `.env` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnvDocument {
    pub entries: Vec<EnvEntry>,
    pub trailing: Vec<String>,
}

impl EnvDocument {
    pub fn parse(text: &str) -> Self {
        let mut document = Self::default();
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines: Vec<&str> = normalized.split('\n').collect();
        // A final newline is a terminator, not an extra blank line.
        if lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }

        let mut pending: Vec<String> = Vec::new();
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                pending.push(line.to_string());
                continue;
            }
            let Some(equals) = line.find('=') else {
                pending.push(line.to_string());
                continue;
            };
            let mut key = line[..equals].trim();
            if let Some(rest) = key.strip_prefix("export ") {
                key = rest.trim();
            }
            let value = unquote(line[equals + 1..].trim());
            let mut entry = EnvEntry::new(key, value);
            entry.leading = std::mem::take(&mut pending);
            document.entries.push(entry);
        }
        document.trailing = pending;
        document
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.entry(key).map(|entry| entry.value.as_str())
    }

    pub fn entry(&self, key: &str) -> Option<&EnvEntry> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    pub fn entry_mut(&mut self, key: &str) -> Option<&mut EnvEntry> {
        self.entries.iter_mut().find(|entry| entry.key == key)
    }

    /// Returns the entry for `key`, inserting an empty one at the top if absent.
    pub fn put_if_absent(&mut self, key: &str) -> &mut EnvEntry {
        if let Some(index) = self.entries.iter().position(|entry| entry.key == key) {
            return &mut self.entries[index];
        }
        self.entries.insert(0, EnvEntry::new(key, ""));
        &mut self.entries[0]
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.put_if_absent(key).value = value.into();
    }

    pub fn render(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for entry in &self.entries {
            if entry.key.trim().is_empty() {
                continue;
            }
            lines.extend(entry.leading.iter().cloned());
            lines.push(format!(
                "{}={}",
                entry.key.trim(),
                format_value(&entry.value)
            ));
        }
        lines.extend(self.trailing.iter().cloned());
        if lines.is_empty() {
            return String::new();
        }
        let mut out = lines.join("\n");
        out.push('\n');
        out
    }
}

fn unquote(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

fn format_value(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let needs_quotes = value.chars().any(char::is_whitespace)
        || value.contains('#')
        || value.contains('"')
        || value.contains('\'');
    if !needs_quotes {
        return value.to_string();
    }
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_keeps_comments() {
        let text = "# комментарий\nWORKSPACE=/Users/paul/project\n\n# ещё один\nOTHER=value\n";
        let document = EnvDocument::parse(text);
        assert_eq!(document.value("WORKSPACE"), Some("/Users/paul/project"));
        assert_eq!(document.value("OTHER"), Some("value"));
        assert_eq!(document.render(), text);
    }

    #[test]
    fn unquotes_and_requotes_values_with_spaces() {
        let mut document = EnvDocument::parse("WORKSPACE=\"/Users/paul/My Projects\"\n");
        assert_eq!(document.value("WORKSPACE"), Some("/Users/paul/My Projects"));
        document.set("WORKSPACE", "/Users/paul/Another Project");
        assert!(
            document
                .render()
                .contains("WORKSPACE=\"/Users/paul/Another Project\"")
        );
    }

    #[test]
    fn put_if_absent_adds_missing_key() {
        let mut document = EnvDocument::parse("# заголовок\nOTHER=1\n");
        document.set("WORKSPACE", "/tmp");
        let rendered = document.render();
        assert!(rendered.contains("WORKSPACE=/tmp"));
        assert!(rendered.contains("# заголовок"));
        assert!(rendered.contains("OTHER=1"));
    }

    #[test]
    fn missing_key_is_none() {
        assert_eq!(EnvDocument::parse("A=1\n").value("B"), None);
    }

    #[test]
    fn round_trips_real_example() {
        let text = include_str!("../../../docker-opencode/.env.example");
        assert_eq!(EnvDocument::parse(text).render(), text);
    }

    #[test]
    fn blank_document_renders_empty() {
        assert_eq!(EnvDocument::parse("").render(), "");
    }
}
