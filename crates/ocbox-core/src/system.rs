//! Information about the system inside the opencode container: OS, resources,
//! installed toolchain and environment variables.
//!
//! Everything is collected by a single POSIX shell script run with
//! `docker compose exec opencode sh -lc`. The output is line-based with section
//! markers so it can be parsed without any locale-dependent formatting.

/// One tool found in the container (or a known tool that is not installed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledTool {
    pub key: String,
    pub label: String,
    pub path: String,
    pub version: String,
    pub installed: bool,
}

impl InstalledTool {
    /// Human-readable version line, e.g. `openjdk version "21.0.5"`.
    pub fn version_text(&self) -> &str {
        if !self.installed {
            "не установлено"
        } else if self.version.trim().is_empty() {
            "версия неизвестна"
        } else {
            self.version.trim()
        }
    }
}

/// Information about the host machine and Docker engine (shown next to the
/// container report).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostInfo {
    pub os: String,
    pub kernel: String,
    pub architecture: String,
    pub docker_version: String,
}

/// Everything the «Окружение» page shows about the opencode container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemReport {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub architecture: String,
    pub cpu_count: String,
    pub uptime: String,
    pub user: String,
    pub workspace: String,
    pub memory_total: String,
    pub memory_used: String,
    pub memory_available: String,
    pub disk_total: String,
    pub disk_used: String,
    pub disk_available: String,
    pub tools: Vec<InstalledTool>,
    pub environment: Vec<(String, String)>,
}

impl SystemReport {
    pub fn installed_count(&self) -> usize {
        self.tools.iter().filter(|tool| tool.installed).count()
    }

    /// Plain-text report for the clipboard.
    pub fn to_text(&self) -> String {
        let mut lines = vec![
            "Система в контейнере opencode".to_string(),
            format!("Узел: {}", self.hostname),
            format!("ОС: {}", self.os),
            format!("Ядро: {}", self.kernel),
            format!("Архитектура: {}", self.architecture),
            format!("Процессоров: {}", self.cpu_count),
            format!("Пользователь: {}", self.user),
            format!("Рабочий каталог: {}", self.workspace),
            format!("Время работы: {}", self.uptime),
            format!(
                "Память: {} (используется {}, доступно {})",
                self.memory_total, self.memory_used, self.memory_available
            ),
            format!(
                "Диск: {} (занято {}, свободно {})",
                self.disk_total, self.disk_used, self.disk_available
            ),
        ];
        if !self.tools.is_empty() {
            lines.push(String::new());
            lines.push("Установленные инструменты:".into());
            for tool in &self.tools {
                if tool.installed {
                    let path = if tool.path.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", tool.path)
                    };
                    lines.push(format!("  {} — {}{path}", tool.label, tool.version_text()));
                } else {
                    lines.push(format!("  {} — не установлено", tool.label));
                }
            }
        }
        if !self.environment.is_empty() {
            lines.push(String::new());
            lines.push("Переменные окружения:".into());
            for (key, value) in &self.environment {
                lines.push(format!("  {key}={value}"));
            }
        }
        lines.join("\n")
    }
}

/// Result of reading the container environment plus host information.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub host: HostInfo,
    pub report: Option<SystemReport>,
    pub error: Option<String>,
}

impl SystemInfo {
    pub fn to_text(&self) -> String {
        let mut parts = Vec::new();
        if let Some(report) = &self.report {
            parts.push(report.to_text());
        }
        if let Some(error) = &self.error {
            parts.push(format!("Ошибка: {error}"));
        }
        let host = &self.host;
        if !host.os.is_empty() || !host.docker_version.is_empty() {
            let mut lines = vec!["Хост-система".to_string()];
            if !host.os.is_empty() {
                lines.push(format!("ОС хоста: {}", host.os));
            }
            if !host.kernel.is_empty() {
                lines.push(format!("Ядро хоста: {}", host.kernel));
            }
            if !host.architecture.is_empty() {
                lines.push(format!("Архитектура хоста: {}", host.architecture));
            }
            if !host.docker_version.is_empty() {
                lines.push(format!("Docker Engine: {}", host.docker_version));
            }
            parts.push(lines.join("\n"));
        }
        parts.join("\n\n")
    }
}

/// POSIX shell script executed inside the opencode container.
///
/// Lines are tab-separated:
///   `key\tvalue` under `@@SYSTEM@@`,
///   `tool\tkey\tpath\tversion` under `@@TOOLS@@`,
///   `env\tKEY=VALUE` under `@@ENV@@`.
pub const SYSTEM_SCRIPT: &str = r#"
printf '@@SYSTEM@@\n'
printf 'hostname\t%s\n' "$(hostname 2>/dev/null || cat /etc/hostname 2>/dev/null)"
os="$(. /etc/os-release 2>/dev/null; printf '%s' "${PRETTY_NAME:-}")"
printf 'os\t%s\n' "$os"
printf 'kernel\t%s\n' "$(uname -sr 2>/dev/null)"
printf 'arch\t%s\n' "$(uname -m 2>/dev/null)"
cpus="$(nproc 2>/dev/null)"
if [ -z "$cpus" ]; then cpus="$(grep -c '^processor' /proc/cpuinfo 2>/dev/null)"; fi
printf 'cpus\t%s\n' "$cpus"
printf 'uptime\t%s\n' "$(cut -d. -f1 /proc/uptime 2>/dev/null)"
printf 'user\t%s\n' "$(id -un 2>/dev/null)"
printf 'workspace\t%s\n' "$(pwd 2>/dev/null)"
mem_total="$(awk '/^MemTotal:/ {print $2}' /proc/meminfo 2>/dev/null)"
mem_available="$(awk '/^MemAvailable:/ {print $2}' /proc/meminfo 2>/dev/null)"
if [ -z "$mem_available" ]; then mem_available="$(awk '/^MemFree:/ {print $2}' /proc/meminfo 2>/dev/null)"; fi
printf 'mem_total_kb\t%s\n' "$mem_total"
printf 'mem_available_kb\t%s\n' "$mem_available"
printf 'disk_total_kb\t%s\n' "$(df -Pk / 2>/dev/null | awk 'NR==2 {print $2}')"
printf 'disk_used_kb\t%s\n' "$(df -Pk / 2>/dev/null | awk 'NR==2 {print $3}')"
printf 'disk_available_kb\t%s\n' "$(df -Pk / 2>/dev/null | awk 'NR==2 {print $4}')"
printf '@@TOOLS@@\n'
tool() {
  key="$1"
  shift
  path="$(command -v "$key" 2>/dev/null)"
  if [ -z "$path" ]; then
    printf 'tool\t%s\t\t\n' "$key"
    return
  fi
  version="$("$@" 2>&1 | head -n 1 | tr '\t\n' '  ' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
  printf 'tool\t%s\t%s\t%s\n' "$key" "$path" "$version"
}
tool opencode opencode --version
tool java java -version
tool javac javac -version
tool node node --version
tool npm npm --version
tool npx npx --version
tool python3 python3 --version
tool pip3 pip3 --version
tool git git --version
tool go go version
tool rustc rustc --version
tool cargo cargo --version
tool gcc gcc --version
tool g++ g++ --version
tool make make --version
tool cmake cmake --version
tool curl curl --version
tool wget wget --version
tool jq jq --version
tool ssh ssh -V
tool unzip unzip -v
tool tar tar --version
tool openssl openssl version
tool pkg-config pkg-config --version
tool dpkg dpkg --version
printf '@@ENV@@\n'
env 2>/dev/null | LC_ALL=C sort | sed 's/^/env\t/'
"#;

fn tool_label(key: &str) -> String {
    match key {
        "opencode" => "opencode",
        "java" => "JDK · java",
        "javac" => "JDK · javac",
        "node" => "Node.js",
        "npm" => "npm",
        "npx" => "npx",
        "python3" => "Python 3",
        "pip3" => "pip 3",
        "git" => "Git",
        "go" => "Go",
        "rustc" => "Rust · rustc",
        "cargo" => "Rust · cargo",
        "gcc" => "GCC",
        "g++" => "G++",
        "make" => "GNU Make",
        "cmake" => "CMake",
        "curl" => "curl",
        "wget" => "wget",
        "jq" => "jq",
        "ssh" => "OpenSSH",
        "unzip" => "unzip",
        "tar" => "tar",
        "openssl" => "OpenSSL",
        "pkg-config" => "pkg-config",
        "dpkg" => "dpkg",
        other => other,
    }
    .to_string()
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else if value >= 10.0 || (value - value.round()).abs() < 0.05 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn format_kb(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok().map(|kb| kb * 1024)
}

fn format_size(raw: &str) -> String {
    format_kb(raw)
        .map(format_bytes)
        .unwrap_or_else(|| "неизвестно".into())
}

fn format_uptime(raw: &str) -> String {
    let Some(seconds) = raw.trim().parse::<u64>().ok() else {
        return "неизвестно".into();
    };
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days} д {hours} ч")
    } else if hours > 0 {
        format!("{hours} ч {minutes} мин")
    } else {
        format!("{minutes} мин")
    }
}

/// Parses the output of [`SYSTEM_SCRIPT`].
pub fn parse_system_report(output: &str) -> SystemReport {
    let mut report = SystemReport::default();
    let mut section = "";
    let mut mem_total_kb: Option<u64> = None;
    let mut mem_available_kb: Option<u64> = None;
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line
            .strip_prefix("@@")
            .and_then(|rest| rest.strip_suffix("@@"))
        {
            section = name;
            continue;
        }
        match section {
            "SYSTEM" => {
                let Some((key, value)) = line.split_once('\t') else {
                    continue;
                };
                match key {
                    "hostname" => report.hostname = value.to_string(),
                    "os" => report.os = value.to_string(),
                    "kernel" => report.kernel = value.to_string(),
                    "arch" => report.architecture = value.to_string(),
                    "cpus" => report.cpu_count = value.to_string(),
                    "uptime" => report.uptime = format_uptime(value),
                    "user" => report.user = value.to_string(),
                    "workspace" => report.workspace = value.to_string(),
                    "mem_total_kb" => mem_total_kb = value.trim().parse().ok(),
                    "mem_available_kb" => mem_available_kb = value.trim().parse().ok(),
                    "disk_total_kb" => report.disk_total = format_size(value),
                    "disk_used_kb" => report.disk_used = format_size(value),
                    "disk_available_kb" => report.disk_available = format_size(value),
                    _ => {}
                }
            }
            "TOOLS" => {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 4 && parts[0] == "tool" {
                    let key = parts[1].trim();
                    if key.is_empty() {
                        continue;
                    }
                    let path = parts[2].trim().to_string();
                    let version = parts[3].trim().to_string();
                    let installed = !path.is_empty();
                    report.tools.push(InstalledTool {
                        key: key.to_string(),
                        label: tool_label(key),
                        path,
                        version,
                        installed,
                    });
                }
            }
            "ENV" => {
                if let Some(rest) = line.strip_prefix("env\t")
                    && let Some((key, value)) = rest.split_once('=')
                {
                    report
                        .environment
                        .push((key.to_string(), value.to_string()));
                }
            }
            _ => {}
        }
    }
    if let (Some(total), Some(available)) = (mem_total_kb, mem_available_kb) {
        report.memory_total = format_bytes(total * 1024);
        report.memory_available = format_bytes(available * 1024);
        report.memory_used = format_bytes(total.saturating_sub(available) * 1024);
    }
    report
}

/// Host OS name, best effort and without extra dependencies.
pub fn host_os() -> String {
    #[cfg(target_os = "macos")]
    {
        let product = command_output("sw_vers", &["-productName"]);
        let version = command_output("sw_vers", &["-productVersion"]);
        match (product, version) {
            (Some(product), Some(version)) if !product.is_empty() && !version.is_empty() => {
                return format!("{product} {version}");
            }
            _ => return format!("macOS {}", std::env::consts::ARCH),
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
                    let value = value.trim().trim_matches('"');
                    if !value.is_empty() {
                        return value.to_string();
                    }
                }
            }
        }
        return "Linux".into();
    }
    #[allow(unreachable_code)]
    std::env::consts::OS.to_string()
}

pub fn host_kernel() -> String {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        command_output("uname", &["-sr"]).unwrap_or_default()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        String::new()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "@@SYSTEM@@\n\
hostname\topencode\n\
os\tUbuntu 24.04.1 LTS\n\
kernel\tLinux 6.8.0-45-generic\n\
arch\taarch64\n\
cpus\t8\n\
uptime\t93784\n\
user\troot\n\
workspace\t/workspace\n\
mem_total_kb\t8000000\n\
mem_available_kb\t5000000\n\
disk_total_kb\t100000000\n\
disk_used_kb\t20000000\n\
disk_available_kb\t80000000\n\
@@TOOLS@@\n\
tool\topencode\t/usr/local/bin/opencode\t1.2.3\n\
tool\tjava\t/usr/lib/jvm/temurin-21-jdk/bin/java\topenjdk version \"21.0.5\" 2024-10-15\n\
tool\tjavac\t/usr/lib/jvm/temurin-21-jdk/bin/javac\tjavac 21.0.5\n\
tool\tnpm\t/usr/bin/npm\t10.8.2\n\
tool\tcmake\t\t\n\
@@ENV@@\n\
env\tJAVA_HOME=/usr/lib/jvm/temurin-21-jdk\n\
env\tPATH=/usr/local/go/bin:/usr/local/cargo/bin:/usr/bin\n";

    #[test]
    fn parses_system_facts_and_sizes() {
        let report = parse_system_report(SAMPLE);
        assert_eq!(report.hostname, "opencode");
        assert_eq!(report.os, "Ubuntu 24.04.1 LTS");
        assert_eq!(report.kernel, "Linux 6.8.0-45-generic");
        assert_eq!(report.architecture, "aarch64");
        assert_eq!(report.cpu_count, "8");
        assert_eq!(report.uptime, "1 д 2 ч");
        assert_eq!(report.memory_total, "7.6 ГБ");
        assert_eq!(report.memory_available, "4.8 ГБ");
        assert_eq!(report.memory_used, "2.9 ГБ");
        assert_eq!(report.disk_total, "95 ГБ");
        assert_eq!(report.disk_used, "19 ГБ");
        assert_eq!(report.disk_available, "76 ГБ");
    }

    #[test]
    fn parses_tools_and_marks_missing_ones() {
        let report = parse_system_report(SAMPLE);
        assert_eq!(report.tools.len(), 5);
        assert_eq!(report.installed_count(), 4);
        let java = &report.tools[1];
        assert_eq!(java.key, "java");
        assert_eq!(java.label, "JDK · java");
        assert!(java.installed);
        assert_eq!(java.version, "openjdk version \"21.0.5\" 2024-10-15");
        assert_eq!(java.path, "/usr/lib/jvm/temurin-21-jdk/bin/java");
        let cmake = &report.tools[4];
        assert!(!cmake.installed);
        assert_eq!(cmake.version_text(), "не установлено");
    }

    #[test]
    fn parses_environment_and_keeps_values_with_equals() {
        let report = parse_system_report(SAMPLE);
        assert_eq!(
            report.environment,
            vec![
                (
                    "JAVA_HOME".to_string(),
                    "/usr/lib/jvm/temurin-21-jdk".to_string()
                ),
                (
                    "PATH".to_string(),
                    "/usr/local/go/bin:/usr/local/cargo/bin:/usr/bin".to_string()
                ),
            ]
        );
        let broken = parse_system_report("@@ENV@@\nenv\tFLAGS=a=b=c\n");
        assert_eq!(
            broken.environment,
            vec![("FLAGS".to_string(), "a=b=c".to_string())]
        );
    }

    #[test]
    fn text_report_lists_tools_and_env() {
        let report = parse_system_report(SAMPLE);
        let text = report.to_text();
        assert!(text.contains("Установленные инструменты:"));
        assert!(text.contains("JDK · java"));
        assert!(text.contains("openjdk version"));
        assert!(text.contains("CMake — не установлено"));
        assert!(text.contains("JAVA_HOME=/usr/lib/jvm/temurin-21-jdk"));
    }

    #[test]
    fn uptime_format_handles_minutes_and_days() {
        assert_eq!(format_uptime("42"), "0 мин");
        assert_eq!(format_uptime("600"), "10 мин");
        assert_eq!(format_uptime("7200"), "2 ч 0 мин");
        assert_eq!(format_uptime("90061"), "1 д 1 ч");
        assert_eq!(format_uptime(""), "неизвестно");
    }

    #[test]
    fn empty_output_gives_empty_report() {
        let report = parse_system_report("");
        assert!(report.tools.is_empty());
        assert!(report.environment.is_empty());
        assert_eq!(report.uptime, "");
        assert!(report.to_text().contains("Система в контейнере opencode"));
    }
}
