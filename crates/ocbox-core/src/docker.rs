//! All docker access lives here. Methods are synchronous and may block; the UI
//! runs them on background threads and then applies the result to its state.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use crate::config::ProjectLayout;

/// Получает очищенные строки вывода docker по мере их появления.
pub type ProgressSink = Arc<dyn Fn(String) + Send + Sync + 'static>;

/// На Windows GUI-процесс без консоли иначе открывает мелькающее консольное
/// окно для каждого дочернего `docker.exe` (опрос `ps`, логи, команды).
#[cfg(windows)]
fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut process = Command::new(program);
    process.creation_flags(CREATE_NO_WINDOW);
    process
}

#[cfg(not(windows))]
fn hidden_command(program: &str) -> Command {
    Command::new(program)
}

/// State of one container from `docker compose ps`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContainerStatus {
    pub service: String,
    pub name: String,
    pub state: String,
    pub status: String,
    pub ports: String,
}

impl ContainerStatus {
    pub fn running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }
}

#[derive(Clone, Debug)]
pub struct CommandResult {
    pub command: Vec<String>,
    pub exit_code: i32,
    pub output: String,
}

impl CommandResult {
    pub fn ok(&self) -> bool {
        self.exit_code == 0
    }

    pub fn command_line(&self) -> String {
        self.command.join(" ")
    }
}

#[derive(Clone, Debug)]
pub struct PsResult {
    pub containers: Vec<ContainerStatus>,
    pub error: Option<String>,
}

impl PsResult {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }
}

/// Derived environment state the UI uses to enable commands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvironmentState {
    pub any: bool,
    pub any_running: bool,
    pub all_running: bool,
    pub opencode_running: bool,
    pub proxy_running: bool,
}

impl EnvironmentState {
    pub fn of(containers: &[ContainerStatus]) -> Self {
        let any = !containers.is_empty();
        let broken = containers.iter().any(is_broken);
        let any_running = containers.iter().any(ContainerStatus::running);
        let opencode_running = is_running(containers, "opencode");
        let proxy_running = is_running(containers, "proxy");
        let all_running = any
            && !broken
            && opencode_running
            && proxy_running
            && containers.iter().all(ContainerStatus::running);
        Self {
            any,
            any_running,
            all_running,
            opencode_running,
            proxy_running,
        }
    }

    pub fn can_restart(containers: &[ContainerStatus], service: &str) -> bool {
        containers
            .iter()
            .any(|item| matches_service(item, service) && (item.running() || is_broken(item)))
    }
}

pub fn is_broken(container: &ContainerStatus) -> bool {
    matches!(
        container.state.to_lowercase().as_str(),
        "restarting" | "created" | "dead"
    )
}

fn is_running(items: &[ContainerStatus], service: &str) -> bool {
    items
        .iter()
        .any(|item| matches_service(item, service) && item.running())
}

fn matches_service(item: &ContainerStatus, service: &str) -> bool {
    let key = service.to_lowercase();
    let name = item.name.to_lowercase();
    key == item.service.to_lowercase() || key == name || name.ends_with(&format!("-{key}"))
}

/// A running log stream; it can be stopped at any time.
pub struct LogStream {
    child: Arc<Mutex<Option<Child>>>,
    finished: Arc<AtomicBool>,
}

impl LogStream {
    pub fn running(&self) -> bool {
        !self.finished.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.kill();
        }
    }
}

pub struct DockerService {
    layout: ProjectLayout,
    docker_binary: String,
    path_env: OsString,
}

impl DockerService {
    pub fn new(layout: ProjectLayout) -> Self {
        let docker_binary = find_docker();
        let path_env = docker_path_env(
            &docker_binary,
            std::env::var_os("PATH").as_deref(),
            crate::config::home_dir().as_deref(),
        );
        Self {
            layout,
            docker_binary,
            path_env,
        }
    }

    pub fn layout(&self) -> &ProjectLayout {
        &self.layout
    }

    pub fn docker_binary(&self) -> &str {
        &self.docker_binary
    }

    pub fn compose_command_line(&self) -> String {
        format!(
            "{} compose -f {} --project-directory {}",
            self.docker_binary,
            self.layout.compose_file().display(),
            self.layout.root().display()
        )
    }

    /// `--build` обязателен: с парой `build:` + `image: opencode-dev:latest`
    /// Compose сначала пытается тянуть локальный образ из реестра и пишет
    /// «pull access denied», только потом собирает. Флаг сразу выбирает сборку.
    pub fn up(&self) -> CommandResult {
        self.run_compose(&["up", "-d", "--build"], 600)
    }

    /// Building the image installs a full toolchain and may take a long time.
    pub fn build(&self) -> CommandResult {
        self.run_compose(&["build"], 1800)
    }

    pub fn down(&self) -> CommandResult {
        self.run_compose(&["down"], 600)
    }

    /// Пересоздаёт opencode, а не делает обычный `restart`: только так
    /// применяются переменные окружения из `.env` (в том числе переключатель
    /// бесплатных моделей) и правки `docker-compose.yml`.
    pub fn restart_opencode(&self) -> CommandResult {
        self.recreate_opencode()
    }

    /// Пересоздаёт контейнер opencode, чтобы применились переменные окружения
    /// из `.env` (обычный restart их не перечитывает).
    pub fn recreate_opencode(&self) -> CommandResult {
        self.run_compose(&["up", "-d", "--build", "--force-recreate", "opencode"], 600)
    }

    pub fn restart_proxy(&self) -> CommandResult {
        self.run_compose(&["restart", "proxy"], 600)
    }

    /// Перезапускает окружение с пересозданием контейнеров, чтобы `.env` и
    /// `docker-compose.yml` применились без ручного «Пересоздать opencode».
    pub fn restart_all(&self) -> CommandResult {
        self.run_compose(&["up", "-d", "--build", "--force-recreate"], 600)
    }

    pub fn check_compose_config(&self) -> CommandResult {
        self.run_compose(&["config", "-q"], 60)
    }

    /// То же, что `compose`, но с потоковой передачей строк вывода: сборка и
    /// загрузка образа могут идти долго, и пользователь должен видеть прогресс.
    pub fn compose_streaming(
        &self,
        args: &[&str],
        timeout_seconds: u64,
        on_line: ProgressSink,
    ) -> CommandResult {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        self.execute_with_progress(
            self.compose_command(&args),
            timeout_seconds,
            Some(on_line),
        )
    }

    /// Validates an nginx config the official way, with `nginx -t`.
    pub fn check_nginx(&self, config: &Path) -> CommandResult {
        self.execute(self.nginx_check_command(config), 120)
    }

    pub fn check_nginx_streaming(&self, config: &Path, on_line: ProgressSink) -> CommandResult {
        self.execute_with_progress(
            self.nginx_check_command(config),
            120,
            Some(on_line),
        )
    }

    fn nginx_check_command(&self, config: &Path) -> Vec<String> {
        vec![
            self.docker_binary.clone(),
            "run".into(),
            "--rm".into(),
            "-v".into(),
            format!("{}:/etc/nginx/nginx.conf:ro", config.display()),
            "nginx:alpine".into(),
            "nginx".into(),
            "-t".into(),
        ]
    }

    pub fn check_docker(&self) -> CommandResult {
        self.execute(
            vec![
                self.docker_binary.clone(),
                "version".into(),
                "--format".into(),
                "{{.Server.Version}}".into(),
            ],
            20,
        )
    }

    /// Reads OS, resources, installed tools and environment variables from the
    /// running opencode container, plus host and Docker engine versions.
    pub fn system_info(&self) -> crate::system::SystemInfo {
        let result = self.run_compose(
            &[
                "exec",
                "-T",
                "opencode",
                "sh",
                "-lc",
                crate::system::SYSTEM_SCRIPT,
            ],
            45,
        );
        let report = if result.ok() {
            Some(crate::system::parse_system_report(&result.output))
        } else {
            None
        };
        let error = if result.ok() {
            None
        } else {
            let output = result.output.trim();
            if output.contains("is not running") {
                Some(
                    "Контейнер opencode не запущен — запустите окружение в разделе Docker."
                        .to_string(),
                )
            } else if output.is_empty() {
                Some(format!(
                    "Не удалось получить сведения о контейнере: код {}",
                    result.exit_code
                ))
            } else {
                Some(output.to_string())
            }
        };
        let docker = self.check_docker();
        let docker_version = if docker.ok() {
            docker.output.trim().to_string()
        } else {
            String::new()
        };
        crate::system::SystemInfo {
            host: crate::system::HostInfo {
                os: crate::system::host_os(),
                kernel: crate::system::host_kernel(),
                architecture: std::env::consts::ARCH.to_string(),
                docker_version,
            },
            report,
            error,
        }
    }

    pub fn ps(&self) -> PsResult {
        let result = self.run_compose(&["ps", "--format", "json"], 30);
        if !result.ok() {
            let message = if result.output.trim().is_empty() {
                format!("docker compose ps завершился с кодом {}", result.exit_code)
            } else {
                result.output
            };
            PsResult {
                containers: Vec::new(),
                error: Some(message),
            }
        } else {
            PsResult {
                containers: parse_ps(&result.output),
                error: None,
            }
        }
    }

    /// Logs of one compose service (`opencode` or `proxy`), without ANSI colors.
    pub fn logs_service(&self, service: &str, tail: usize) -> CommandResult {
        self.run_compose(
            &[
                "logs",
                "--no-color",
                "--tail",
                &tail.to_string(),
                service,
            ],
            60,
        )
    }

    pub fn logs_snapshot(&self, tail: usize) -> CommandResult {
        self.logs_service("opencode", tail)
    }

    /// Logs of both services (for the password and general troubleshooting).
    pub fn logs_both(&self, tail: usize) -> CommandResult {
        self.run_compose(
            &[
                "logs",
                "--no-color",
                "--tail",
                &tail.to_string(),
                "opencode",
                "proxy",
            ],
            60,
        )
    }

    /// Ответ OpenAI-совместимого сервера на запрос списка моделей.
    ///
    /// Запрос выполняется изнутри compose-сети: провайдеры адресуются именами
    /// сервисов (`http://proxy:8001/v1`), которые с хоста не резолвятся. В
    /// образе `opencode` есть curl, в `nginx:alpine` — busybox wget; второй
    /// вариант спасает, когда контейнер opencode остановлен.
    pub fn fetch_models(&self, url: &str) -> CommandResult {
        let url = crate::models::container_url(url);
        let opencode = self.run_compose(
            &[
                "exec",
                "-T",
                "opencode",
                "curl",
                "-fsS",
                "--max-time",
                "25",
                url.as_str(),
            ],
            45,
        );
        if opencode.ok() {
            return opencode;
        }
        let proxy = self.run_compose(
            &[
                "exec",
                "-T",
                "proxy",
                "wget",
                "-q",
                "-T",
                "25",
                "-O",
                "-",
                url.as_str(),
            ],
            45,
        );
        if proxy.ok() {
            return proxy;
        }
        // Если opencode даже не запущен, его ошибка — только «service is not
        // running»; полезнее рассказать, что ответил (или не ответил) proxy.
        if opencode.output.contains("is not running") {
            proxy
        } else {
            opencode
        }
    }

    pub fn follow_logs<F, G>(&self, tail: usize, on_line: F, on_exit: G) -> LogStream
    where
        F: Fn(String) + Send + 'static,
        G: Fn(i32) + Send + 'static,
    {
        let command = self.compose_command(&[
            "logs".to_string(),
            "-f".into(),
            "--no-color".into(),
            "--tail".into(),
            tail.to_string(),
            "opencode".into(),
            "proxy".into(),
        ]);
        let mut process = hidden_command(&command[0]);
        process.args(&command[1..]);
        process.env("PATH", &self.path_env);
        process.current_dir(self.layout.root());
        process.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match process.spawn() {
            Ok(child) => child,
            Err(error) => {
                on_line(format!("Не удалось запустить docker: {error}"));
                on_exit(-1);
                return LogStream {
                    child: Arc::new(Mutex::new(None)),
                    finished: Arc::new(AtomicBool::new(true)),
                };
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child = Arc::new(Mutex::new(Some(child)));
        let finished = Arc::new(AtomicBool::new(false));
        let thread_child = Arc::clone(&child);
        let thread_finished = Arc::clone(&finished);
        std::thread::spawn(move || {
            let reader = std::thread::spawn(move || {
                if let Some(stream) = stdout {
                    read_stream(stream, &on_line);
                }
                if let Some(stream) = stderr {
                    read_stream(stream, &on_line);
                }
            });
            let code = loop {
                let status = thread_child.lock().ok().and_then(|mut guard| {
                    guard
                        .as_mut()
                        .and_then(|child| child.try_wait().ok().flatten())
                });
                if let Some(status) = status {
                    break status.code().unwrap_or(-1);
                }
                std::thread::sleep(Duration::from_millis(100));
            };
            let _ = reader.join();
            thread_finished.store(true, Ordering::Relaxed);
            on_exit(code);
        });
        LogStream { child, finished }
    }

    fn run_compose(&self, args: &[&str], timeout_seconds: u64) -> CommandResult {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        self.execute(self.compose_command(&args), timeout_seconds)
    }

    fn compose_command(&self, args: &[String]) -> Vec<String> {
        let mut command = vec![
            self.docker_binary.clone(),
            "compose".into(),
            "-f".into(),
            self.layout.compose_file().to_string_lossy().into_owned(),
            "--project-directory".into(),
            self.layout.root().to_string_lossy().into_owned(),
        ];
        command.extend(args.iter().cloned());
        command
    }

    fn execute(&self, command: Vec<String>, timeout_seconds: u64) -> CommandResult {
        self.execute_with_progress(command, timeout_seconds, None)
    }

    fn execute_with_progress(
        &self,
        command: Vec<String>,
        timeout_seconds: u64,
        on_line: Option<ProgressSink>,
    ) -> CommandResult {
        let mut process = hidden_command(&command[0]);
        process.args(&command[1..]);
        process.env("PATH", &self.path_env);
        process.current_dir(self.layout.root());
        process.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match process.spawn() {
            Ok(child) => child,
            Err(error) => {
                return CommandResult {
                    command,
                    exit_code: -1,
                    output: format!("Не удалось запустить docker: {error}"),
                };
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let out_progress = on_line.clone();
        let out_thread = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(stream) = stdout {
                collect_stream(stream, &mut text, out_progress);
            }
            text
        });
        let err_progress = on_line;
        let err_thread = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(stream) = stderr {
                collect_stream(stream, &mut text, err_progress);
            }
            text
        });

        let deadline = Instant::now() + Duration::from_secs(timeout_seconds);
        let mut timed_out = false;
        let exit_code = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        timed_out = true;
                        break -1;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break -1;
                }
            }
        };

        let mut output = out_thread.join().unwrap_or_default();
        let errors = err_thread.join().unwrap_or_default();
        if !errors.is_empty() {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str(&errors);
        }
        if timed_out {
            output.push_str(&format!(
                "\nКоманда не завершилась за {timeout_seconds} с и была остановлена."
            ));
        } else {
            output = output.trim_end().to_string();
        }
        CommandResult {
            command,
            exit_code,
            output,
        }
    }
}

fn collect_stream<R: Read>(mut stream: R, text: &mut String, progress: Option<ProgressSink>) {
    let mut buffer = [0u8; 4096];
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let read = match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        pending.extend_from_slice(&buffer[..read]);
        let mut start = 0;
        for index in 0..pending.len() {
            let byte = pending[index];
            if byte == b'\n' || byte == b'\r' {
                if index > start {
                    push_stream_line(&pending[start..index], text, progress.as_ref());
                }
                start = index + 1;
            }
        }
        if start > 0 {
            pending.drain(..start);
        }
    }
    if !pending.is_empty() {
        push_stream_line(&pending, text, progress.as_ref());
    }
}

/// Добавляет строку в собранный вывод и сразу отдаёт её в прогресс, если он
/// подключён. Docker рисует прогресс `\r`-обновлениями и ANSI-кодами, поэтому
/// строки режутся по обоим разделителям и очищаются от управляющих символов.
fn push_stream_line(bytes: &[u8], text: &mut String, progress: Option<&ProgressSink>) {
    let raw = String::from_utf8_lossy(bytes);
    let line = strip_ansi(&raw);
    text.push_str(&line);
    text.push('\n');
    if let Some(sink) = progress {
        let cleaned = line
            .trim_matches(|c: char| c.is_control() || c.is_whitespace())
            .to_string();
        if !cleaned.is_empty() {
            sink(cleaned);
        }
    }
}

fn read_stream<R: std::io::Read>(stream: R, on_line: &impl Fn(String)) {
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        on_line(strip_ansi(&line));
    }
}

fn ansi_regex() -> &'static Regex {
    static ANSI: OnceLock<Regex> = OnceLock::new();
    ANSI.get_or_init(|| Regex::new("\u{1B}\\[[;?0-9]*[a-zA-Z]").expect("valid ANSI regex"))
}

pub fn strip_ansi(text: &str) -> String {
    ansi_regex().replace_all(text, "").into_owned()
}

pub fn parse_ps(output: &str) -> Vec<ContainerStatus> {
    let mut containers = Vec::new();
    let text = output.trim();
    if text.is_empty() {
        return containers;
    }
    if text.starts_with('[') {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            collect_ps(&value, &mut containers);
        }
        return containers;
    }
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            collect_ps(&value, &mut containers);
        }
    }
    containers
}

fn collect_ps(node: &Value, containers: &mut Vec<ContainerStatus>) {
    if let Some(array) = node.as_array() {
        for item in array {
            collect_ps(item, containers);
        }
        return;
    }
    let service = node.get("Service").and_then(Value::as_str).unwrap_or("");
    let name = node.get("Name").and_then(Value::as_str).unwrap_or("");
    if service.is_empty() && name.is_empty() {
        return;
    }
    containers.push(ContainerStatus {
        service: service.to_string(),
        name: name.to_string(),
        state: node
            .get("State")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        status: node
            .get("Status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        ports: format_ports(node.get("Publishers")),
    });
}

fn format_ports(publishers: Option<&Value>) -> String {
    let Some(array) = publishers.and_then(Value::as_array) else {
        return String::new();
    };
    let mut ports = Vec::new();
    for publisher in array {
        let published = publisher
            .get("PublishedPort")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let target = publisher
            .get("TargetPort")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if target == 0 {
            continue;
        }
        let protocol = publisher
            .get("Protocol")
            .and_then(Value::as_str)
            .unwrap_or("tcp");
        if published == 0 {
            ports.push(format!("{target}/{protocol}"));
        } else {
            ports.push(format!("{published}→{target}/{protocol}"));
        }
    }
    ports.join(", ")
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_docker() -> String {
    if let Some(configured) = std::env::var_os("DOCKER_BIN") {
        let text = configured.to_string_lossy();
        if !text.trim().is_empty() {
            return text.trim().to_string();
        }
    }
    let home = crate::config::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let candidates = [
        PathBuf::from("/opt/homebrew/bin/docker"),
        PathBuf::from("/usr/local/bin/docker"),
        home.join(".docker/bin/docker"),
        PathBuf::from("/Applications/Docker.app/Contents/Resources/bin/docker"),
        PathBuf::from("/Applications/OrbStack.app/Contents/MacOS/xbin/docker"),
        PathBuf::from(
            "/Applications/Rancher Desktop.app/Contents/Resources/resources/darwin/bin/docker",
        ),
        PathBuf::from("/usr/bin/docker"),
    ];
    for candidate in candidates {
        if is_executable(&candidate) {
            return candidate.to_string_lossy().into_owned();
        }
    }
    "docker".into()
}

/// Каталоги, где Docker-дистрибутивы держат CLI-плагины и credential helper'ы.
/// Приложению, запущенному из Finder, доступен минимальный PATH, поэтому без
/// этих путей `docker compose` не находит `docker-credential-*`.
fn docker_path_env(docker_binary: &str, current: Option<&OsStr>, home: Option<&Path>) -> OsString {
    let mut entries: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !path.as_os_str().is_empty() && !entries.contains(&path) {
            entries.push(path);
        }
    };

    if let Some(current) = current {
        for path in std::env::split_paths(current) {
            push(path);
        }
    }
    let binary = Path::new(docker_binary);
    if binary.is_absolute()
        && let Some(dir) = binary.parent()
    {
        push(dir.to_path_buf());
    }
    if let Some(home) = home {
        push(home.join(".docker/bin"));
    }
    for dir in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Applications/Docker.app/Contents/Resources/bin",
        "/Applications/OrbStack.app/Contents/MacOS/xbin",
        "/Applications/Rancher Desktop.app/Contents/Resources/resources/darwin/bin",
    ] {
        push(PathBuf::from(dir));
    }

    std::env::join_paths(entries).unwrap_or_else(|_| current.unwrap_or_default().to_os_string())
}

/// Extracts the opencode UI password from logs.
pub struct LogParser;

impl LogParser {
    pub fn find_password(text: &str) -> Option<String> {
        if text.trim().is_empty() {
            return None;
        }
        static PASSWORD: OnceLock<Regex> = OnceLock::new();
        let pattern = PASSWORD.get_or_init(|| {
            Regex::new(r"(?iu)(?:password|passwd|пароль)\s*(?:[:=]\s*)?(\S+)")
                .expect("valid password regex")
        });
        let mut last = None;
        for line in text.lines() {
            if let Some(captures) = pattern.captures(line) {
                let candidate = captures.get(1).map(|m| m.as_str().trim()).unwrap_or("");
                if !candidate.is_empty() {
                    last = Some(candidate.to_string());
                }
            }
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: &str, service: &str, name: &str) -> ContainerStatus {
        ContainerStatus {
            service: service.into(),
            name: name.into(),
            state: state.into(),
            status: String::new(),
            ports: String::new(),
        }
    }

    #[test]
    fn empty_environment_has_nothing_to_stop_or_restart() {
        let state = EnvironmentState::of(&[]);
        assert!(!state.any);
        assert!(!state.any_running);
        assert!(!state.all_running);
        assert!(!state.opencode_running);
        assert!(!state.proxy_running);
    }

    #[test]
    fn fully_running_environment_is_complete() {
        let state = EnvironmentState::of(&[
            status("running", "opencode", "opencode"),
            status("running", "proxy", "opencode-proxy"),
        ]);
        assert!(state.any && state.any_running && state.all_running);
        assert!(state.opencode_running && state.proxy_running);
    }

    #[test]
    fn partially_running_environment_is_not_complete() {
        let state = EnvironmentState::of(&[
            status("running", "opencode", "opencode"),
            status("exited", "proxy", "opencode-proxy"),
        ]);
        assert!(state.any_running && !state.all_running);
        assert!(state.opencode_running && !state.proxy_running);
    }

    #[test]
    fn created_or_restarting_container_is_broken() {
        let state = EnvironmentState::of(&[
            status("created", "opencode", "opencode"),
            status("running", "proxy", "opencode-proxy"),
        ]);
        assert!(!state.all_running && !state.opencode_running && state.proxy_running);
        assert!(is_broken(&status("restarting", "proxy", "opencode-proxy")));
    }

    #[test]
    fn proxy_name_does_not_count_as_opencode() {
        let state = EnvironmentState::of(&[status("running", "", "opencode-proxy")]);
        assert!(state.any_running && !state.all_running);
        assert!(!state.opencode_running && state.proxy_running);
    }

    #[test]
    fn detects_containers_by_service_when_name_differs() {
        let state = EnvironmentState::of(&[
            status("running", "opencode", "custom-opencode-name"),
            status("running", "proxy", "custom-proxy-name"),
        ]);
        assert!(state.opencode_running && state.proxy_running && state.all_running);
    }

    #[test]
    fn restartable_only_when_running_or_broken() {
        assert!(EnvironmentState::can_restart(
            &[status("running", "opencode", "opencode")],
            "opencode"
        ));
        assert!(EnvironmentState::can_restart(
            &[status("restarting", "opencode", "opencode")],
            "opencode"
        ));
        assert!(!EnvironmentState::can_restart(
            &[status("exited", "opencode", "opencode")],
            "opencode"
        ));
        assert!(!EnvironmentState::can_restart(&[], "opencode"));
    }

    #[test]
    fn parses_json_array_and_lines() {
        let array = r#"[{"Service":"opencode","Name":"opencode","State":"running","Status":"Up","Publishers":[{"PublishedPort":4096,"TargetPort":4096,"Protocol":"tcp"}]}]"#;
        let parsed = parse_ps(array);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].ports, "4096→4096/tcp");

        let lines =
            "{\"Service\":\"opencode\",\"Name\":\"opencode\",\"State\":\"running\"}\nnot json\n";
        assert_eq!(parse_ps(lines).len(), 1);
    }

    #[test]
    fn extracts_password_without_separator() {
        let logs = "server listening on http://0.0.0.0:4096\nserver password oIqQuLteybdE3wZ4BL6CobW-9geOKiqilLiBtlZtWok\n";
        assert_eq!(
            LogParser::find_password(logs).as_deref(),
            Some("oIqQuLteybdE3wZ4BL6CobW-9geOKiqilLiBtlZtWok")
        );
    }

    #[test]
    fn extracts_password_with_colon_or_equals() {
        assert_eq!(
            LogParser::find_password("Password: abc123").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            LogParser::find_password("password=def456").as_deref(),
            Some("def456")
        );
        assert_eq!(
            LogParser::find_password("Пароль: xyz").as_deref(),
            Some("xyz")
        );
    }

    #[test]
    fn docker_path_includes_credential_helpers_for_gui_launch() {
        let home = Path::new("/Users/tester");
        let path = docker_path_env(
            "/Users/tester/.docker/bin/docker",
            Some(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")),
            Some(home),
        );
        let entries: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(entries[0], PathBuf::from("/usr/bin"));
        assert_eq!(entries[1], PathBuf::from("/bin"));
        assert!(entries.contains(&PathBuf::from("/Users/tester/.docker/bin")));
        assert!(entries.contains(&PathBuf::from(
            "/Applications/Docker.app/Contents/Resources/bin"
        )));
        assert!(entries.contains(&PathBuf::from("/usr/local/bin")));
    }

    #[test]
    fn docker_path_keeps_existing_order_without_duplicates() {
        let path = docker_path_env(
            "/Applications/Docker.app/Contents/Resources/bin/docker",
            Some(OsStr::new("/usr/local/bin:/usr/bin:/usr/local/bin")),
            None,
        );
        let entries: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(entries[0], PathBuf::from("/usr/local/bin"));
        assert_eq!(entries[1], PathBuf::from("/usr/bin"));
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.as_path() == Path::new("/usr/local/bin"))
                .count(),
            1
        );
    }

    #[test]
    fn takes_last_password_and_ignores_missing() {
        assert_eq!(
            LogParser::find_password("password first\npassword second\n").as_deref(),
            Some("second")
        );
        assert_eq!(
            LogParser::find_password("server listening on http://0.0.0.0:4096"),
            None
        );
        assert_eq!(LogParser::find_password(""), None);
    }

    struct SmallChunks<'a>(&'a [u8]);

    impl Read for SmallChunks<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let take = self.0.len().min(buf.len()).min(3);
            buf[..take].copy_from_slice(&self.0[..take]);
            self.0 = &self.0[take..];
            Ok(take)
        }
    }

    #[test]
    fn collect_stream_reports_progress_lines_as_they_arrive() {
        let input = b"opencode Pulling\r\x1b[2Kopencode 50%\r\n\x1b[32mDone\x1b[0m\n";
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = Arc::clone(&seen);
        let sink: ProgressSink = Arc::new(move |line| {
            sink_seen.lock().unwrap().push(line);
        });
        let mut full = String::new();
        collect_stream(SmallChunks(input), &mut full, Some(sink));
        assert_eq!(full, "opencode Pulling\nopencode 50%\nDone\n");
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["opencode Pulling", "opencode 50%", "Done"]
        );
    }
}
