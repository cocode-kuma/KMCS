use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

const LOG_LIMIT: usize = 1200;
const DATA_FILE: &str = "kmcs-data.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerProfile {
    id: String,
    name: String,
    directory: String,
    jar_path: String,
    java_path: String,
    min_memory: u32,
    max_memory: u32,
    port: u16,
    rcon_port: u16,
    server_type: String,
    version: String,
    auto_eula: bool,
    created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskProfile {
    id: String,
    name: String,
    enabled: bool,
    schedule: String,
    action: String,
    last_run: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    close_server_on_exit: bool,
    check_update_on_start: bool,
    show_live_metrics: bool,
    default_java_path: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            close_server_on_exit: true,
            check_update_on_start: true,
            show_live_metrics: true,
            default_java_path: "java".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedData {
    servers: Vec<ServerProfile>,
    tasks: Vec<TaskProfile>,
    settings: AppSettings,
}

impl Default for PersistedData {
    fn default() -> Self {
        Self {
            servers: Vec::new(),
            tasks: vec![
                TaskProfile {
                    id: Uuid::new_v4().to_string(),
                    name: "每日自动保存".to_string(),
                    enabled: true,
                    schedule: "每天 03:30".to_string(),
                    action: "save-all".to_string(),
                    last_run: None,
                },
                TaskProfile {
                    id: Uuid::new_v4().to_string(),
                    name: "开服欢迎公告".to_string(),
                    enabled: true,
                    schedule: "服务器启动后".to_string(),
                    action: "say 欢迎来到 KMCS 管理的服务器".to_string(),
                    last_run: None,
                },
            ],
            settings: AppSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogLine {
    time: String,
    stream: String,
    text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerView {
    #[serde(flatten)]
    profile: ServerProfile,
    running: bool,
    started_at: Option<String>,
    pid: Option<u32>,
    memory_kb: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSnapshot {
    servers: Vec<ServerView>,
    tasks: Vec<TaskProfile>,
    settings: AppSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileEntry {
    name: String,
    relative_path: String,
    kind: String,
    size: u64,
    modified: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerEntry {
    name: String,
    uuid: String,
    list_type: String,
    extra: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionEntry {
    name: String,
    kind: String,
    relative_path: String,
    size: u64,
    modified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateServerRequest {
    name: String,
    directory: String,
    jar_path: String,
    java_path: Option<String>,
    min_memory: u32,
    max_memory: u32,
    port: u16,
    rcon_port: u16,
    server_type: String,
    version: String,
    auto_eula: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigProperty {
    key: String,
    value: String,
    label: String,
    group: String,
}

struct ServerRuntime {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    logs: Arc<Mutex<VecDeque<LogLine>>>,
    started_at: String,
}

#[derive(Default)]
struct KmcsState {
    data: Mutex<PersistedData>,
    runtimes: Mutex<HashMap<String, ServerRuntime>>,
}

fn now() -> String {
    Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn data_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("无法读取应用数据目录: {err}"))?;
    fs::create_dir_all(&dir).map_err(|err| format!("无法创建应用数据目录: {err}"))?;
    Ok(dir.join(DATA_FILE))
}

fn load_data(app: &AppHandle) -> PersistedData {
    let Ok(path) = data_path(app) else {
        return PersistedData::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

fn save_data(app: &AppHandle, data: &PersistedData) -> Result<(), String> {
    let path = data_path(app)?;
    let content = serde_json::to_string_pretty(data)
        .map_err(|err| format!("无法序列化 KMCS 数据: {err}"))?;
    fs::write(path, content).map_err(|err| format!("无法保存 KMCS 数据: {err}"))
}

fn push_log(logs: &Arc<Mutex<VecDeque<LogLine>>>, stream: &str, text: impl Into<String>) {
    if let Ok(mut guard) = logs.lock() {
        guard.push_back(LogLine {
            time: now(),
            stream: stream.to_string(),
            text: text.into(),
        });
        while guard.len() > LOG_LIMIT {
            guard.pop_front();
        }
    }
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(
    reader: R,
    stream: &'static str,
    logs: Arc<Mutex<VecDeque<LogLine>>>,
) {
    thread::spawn(move || {
        let reader = BufReader::new(reader);
        for line in reader.lines() {
            match line {
                Ok(text) => push_log(&logs, stream, text),
                Err(err) => {
                    push_log(&logs, "kmcs", format!("日志读取中断: {err}"));
                    break;
                }
            }
        }
    });
}

fn find_server(data: &PersistedData, server_id: &str) -> Result<ServerProfile, String> {
    data.servers
        .iter()
        .find(|server| server.id == server_id)
        .cloned()
        .ok_or_else(|| "没有找到这个服务器".to_string())
}

fn safe_join(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let normalized = relative_path.replace('\\', "/");
    if normalized.contains("..") {
        return Err("路径不能包含上级目录".to_string());
    }
    Ok(root.join(normalized.trim_start_matches('/')))
}

fn ensure_server_files(profile: &ServerProfile) -> Result<(), String> {
    let root = PathBuf::from(&profile.directory);
    fs::create_dir_all(&root).map_err(|err| format!("无法创建服务器目录: {err}"))?;

    let properties = root.join("server.properties");
    if !properties.exists() {
        let content = format!(
            "server-port={}\nrcon.port={}\nenable-rcon=true\nmotd=KMCS Powered Server\ndifficulty=easy\ngamemode=survival\nmax-players=20\nallow-flight=false\nwhite-list=false\nonline-mode=true\n",
            profile.port, profile.rcon_port
        );
        fs::write(properties, content).map_err(|err| format!("无法创建 server.properties: {err}"))?;
    }

    if profile.auto_eula {
        fs::write(root.join("eula.txt"), "eula=true\n")
            .map_err(|err| format!("无法写入 eula.txt: {err}"))?;
    } else if !root.join("eula.txt").exists() {
        fs::write(root.join("eula.txt"), "eula=false\n")
            .map_err(|err| format!("无法创建 eula.txt: {err}"))?;
    }

    for name in ["logs", "plugins", "mods", "backups"] {
        fs::create_dir_all(root.join(name)).map_err(|err| format!("无法创建 {name}: {err}"))?;
    }
    for name in ["whitelist.json", "ops.json", "banned-players.json", "banned-ips.json"] {
        let path = root.join(name);
        if !path.exists() {
            fs::write(path, "[]\n").map_err(|err| format!("无法创建 {name}: {err}"))?;
        }
    }
    Ok(())
}

fn download_vanilla_server_jar(version: &str, target: &Path) -> Result<String, String> {
    let target = target
        .to_str()
        .ok_or_else(|| "server.jar 目标路径无效".to_string())?;
    let script = r#"
param($Version, $Target)
  $ErrorActionPreference = 'Stop'
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  $manifest = Invoke-RestMethod -Uri 'https://piston-meta.mojang.com/mc/game/version_manifest_v2.json'
  if ([string]::IsNullOrWhiteSpace($Version) -or $Version -eq 'latest' -or $Version -eq 'Latest') {
    $Version = $manifest.latest.release
  }
  $item = $manifest.versions | Where-Object { $_.id -eq $Version } | Select-Object -First 1
  if (-not $item) { throw "找不到 Minecraft 版本: $Version" }
  $detail = Invoke-RestMethod -Uri $item.url
  $url = $detail.downloads.server.url
  if (-not $url) { throw "该版本没有官方 server.jar: $Version" }
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Target) | Out-Null
  Invoke-WebRequest -Uri $url -OutFile $Target
  Write-Output $Version
"#;
    let script_path = std::env::temp_dir().join(format!("kmcs-download-{}.ps1", Uuid::new_v4()));
    fs::write(&script_path, script).map_err(|err| format!("无法创建下载脚本: {err}"))?;
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            script_path
                .to_str()
                .ok_or_else(|| "下载脚本路径无效".to_string())?,
            version,
            target,
        ])
        .output()
        .map_err(|err| format!("启动下载器失败: {err}"))?;
    let _ = fs::remove_file(&script_path);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn process_memory_kb(pid: u32) -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        let output = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text.lines().find(|line| line.contains(&pid.to_string()))?;
        let mut columns = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        for ch in line.chars() {
            match ch {
                '"' => in_quotes = !in_quotes,
                ',' if !in_quotes => {
                    columns.push(current.trim_matches('"').to_string());
                    current.clear();
                }
                _ => current.push(ch),
            }
        }
        columns.push(current.trim_matches('"').to_string());
        let mem = columns.last()?.replace(',', "").replace(" K", "").replace('K', "");
        return mem.trim().parse::<u64>().ok();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
        None
    }
}

fn server_root(state: &State<'_, KmcsState>, server_id: &str) -> Result<PathBuf, String> {
    let data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    let profile = find_server(&data, server_id)?;
    Ok(PathBuf::from(profile.directory))
}

fn read_json_array(path: &Path) -> Result<Vec<serde_json::Value>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(path).map_err(|err| format!("无法读取 JSON: {err}"))?;
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&content).map_err(|err| format!("JSON 格式错误: {err}"))
}

fn write_json_array(path: &Path, items: &[serde_json::Value]) -> Result<(), String> {
    let content = serde_json::to_string_pretty(items).map_err(|err| format!("无法序列化 JSON: {err}"))?;
    fs::write(path, format!("{content}\n")).map_err(|err| format!("无法写入 JSON: {err}"))
}

fn player_file_name(list_type: &str) -> Result<&'static str, String> {
    match list_type {
        "whitelist" => Ok("whitelist.json"),
        "ops" => Ok("ops.json"),
        "banned" => Ok("banned-players.json"),
        _ => Err("未知玩家列表类型".to_string()),
    }
}

fn extension_dir_name(kind: &str) -> Result<&'static str, String> {
    match kind {
        "plugin" => Ok("plugins"),
        "mod" => Ok("mods"),
        _ => Err("未知扩展类型".to_string()),
    }
}

#[tauri::command]
fn get_snapshot(state: State<'_, KmcsState>) -> Result<AppSnapshot, String> {
    let data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?
        .clone();
    let mut runtimes = state
        .runtimes
        .lock()
        .map_err(|_| "服务器进程状态被占用".to_string())?;

    let mut stopped = Vec::new();
    let servers = data
        .servers
        .iter()
        .map(|profile| {
            let started_at = runtimes.get(&profile.id).map(|runtime| runtime.started_at.clone());
            let pid = runtimes.get(&profile.id).map(|runtime| runtime.child.id());
            let running = if let Some(runtime) = runtimes.get_mut(&profile.id) {
                match runtime.child.try_wait() {
                    Ok(Some(_)) => {
                        stopped.push(profile.id.clone());
                        false
                    }
                    Ok(None) => true,
                    Err(_) => false,
                }
            } else {
                false
            };
            ServerView {
                profile: profile.clone(),
                running,
                started_at,
                pid,
                memory_kb: pid.and_then(process_memory_kb),
            }
        })
        .collect();

    for id in stopped {
        runtimes.remove(&id);
    }

    Ok(AppSnapshot {
        servers,
        tasks: data.tasks,
        settings: data.settings,
    })
}

#[tauri::command]
fn create_server(
    app: AppHandle,
    state: State<'_, KmcsState>,
    request: CreateServerRequest,
) -> Result<ServerProfile, String> {
    if request.name.trim().is_empty() {
        return Err("服务器名称不能为空".to_string());
    }
    if request.directory.trim().is_empty() {
        return Err("服务器目录不能为空".to_string());
    }

    let mut profile = ServerProfile {
        id: Uuid::new_v4().to_string(),
        name: request.name.trim().to_string(),
        directory: request.directory.trim().to_string(),
        jar_path: request.jar_path.trim().to_string(),
        java_path: request
            .java_path
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "java".to_string()),
        min_memory: request.min_memory.max(128),
        max_memory: request.max_memory.max(request.min_memory).max(512),
        port: request.port,
        rcon_port: request.rcon_port,
        server_type: request.server_type,
        version: request.version.trim().to_string(),
        auto_eula: request.auto_eula,
        created_at: now(),
    };

    let root = PathBuf::from(&profile.directory);
    fs::create_dir_all(&root).map_err(|err| format!("无法创建服务器目录: {err}"))?;
    if profile.jar_path.is_empty() {
        profile.jar_path = root.join("server.jar").to_string_lossy().to_string();
    }
    let jar_path = PathBuf::from(&profile.jar_path);
    if !jar_path.exists()
        && matches!(
            profile.server_type.to_ascii_lowercase().as_str(),
            "vanilla" | "auto" | "official"
        )
    {
        let downloaded_version = download_vanilla_server_jar(&profile.version, &jar_path)?;
        if !downloaded_version.is_empty() {
            profile.version = downloaded_version;
        }
    }
    ensure_server_files(&profile)?;

    let mut data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    data.servers.push(profile.clone());
    save_data(&app, &data)?;
    Ok(profile)
}

#[tauri::command]
fn import_server(
    app: AppHandle,
    state: State<'_, KmcsState>,
    directory: String,
    name: Option<String>,
) -> Result<ServerProfile, String> {
    let root = PathBuf::from(directory.trim());
    if !root.is_dir() {
        return Err("请选择一个有效的服务器目录".to_string());
    }

    let jar = ["server.jar", "paper.jar", "spigot.jar", "fabric-server-launch.jar"]
        .iter()
        .map(|candidate| root.join(candidate))
        .find(|candidate| candidate.exists())
        .or_else(|| {
            fs::read_dir(&root).ok().and_then(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .find(|path| path.extension().is_some_and(|ext| ext == "jar"))
            })
        })
        .unwrap_or_else(|| root.join("server.jar"));

    let profile = ServerProfile {
        id: Uuid::new_v4().to_string(),
        name: name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                root.file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("Minecraft Server")
                    .to_string()
            }),
        directory: root.to_string_lossy().to_string(),
        jar_path: jar.to_string_lossy().to_string(),
        java_path: "java".to_string(),
        min_memory: 512,
        max_memory: 2048,
        port: 25565,
        rcon_port: 25575,
        server_type: "Auto".to_string(),
        version: "Unknown".to_string(),
        auto_eula: false,
        created_at: now(),
    };

    let mut data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    data.servers.push(profile.clone());
    save_data(&app, &data)?;
    Ok(profile)
}

#[tauri::command]
fn remove_server(app: AppHandle, state: State<'_, KmcsState>, server_id: String) -> Result<(), String> {
    stop_server(state.clone(), server_id.clone()).ok();
    let mut data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    data.servers.retain(|server| server.id != server_id);
    save_data(&app, &data)
}

#[tauri::command]
fn start_server(state: State<'_, KmcsState>, server_id: String) -> Result<(), String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };

    let mut runtimes = state
        .runtimes
        .lock()
        .map_err(|_| "服务器进程状态被占用".to_string())?;
    if runtimes.contains_key(&server_id) {
        return Ok(());
    }

    ensure_server_files(&profile)?;
    if !PathBuf::from(&profile.jar_path).exists() {
        return Err("服务端核心 jar 不存在，请先放入 server.jar 或修改核心路径".to_string());
    }

    let logs = Arc::new(Mutex::new(VecDeque::new()));
    push_log(&logs, "kmcs", format!("正在启动 {}", profile.name));
    let mut child = Command::new(&profile.java_path)
        .arg(format!("-Xms{}M", profile.min_memory))
        .arg(format!("-Xmx{}M", profile.max_memory))
        .arg("-jar")
        .arg(&profile.jar_path)
        .arg("nogui")
        .current_dir(&profile.directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("启动服务器失败: {err}"))?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法接入服务器控制台输入".to_string())?;
    if let Some(stdout) = child.stdout.take() {
        spawn_log_reader(stdout, "stdout", logs.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_log_reader(stderr, "stderr", logs.clone());
    }

    runtimes.insert(
        server_id,
        ServerRuntime {
            child,
            stdin: Arc::new(Mutex::new(stdin)),
            logs,
            started_at: now(),
        },
    );
    Ok(())
}

#[tauri::command]
fn stop_server(state: State<'_, KmcsState>, server_id: String) -> Result<(), String> {
    let mut runtimes = state
        .runtimes
        .lock()
        .map_err(|_| "服务器进程状态被占用".to_string())?;
    let Some(mut runtime) = runtimes.remove(&server_id) else {
        return Ok(());
    };

    if let Ok(mut stdin) = runtime.stdin.lock() {
        let _ = stdin.write_all(b"stop\n");
        let _ = stdin.flush();
    }
    push_log(&runtime.logs, "kmcs", "已发送 stop 指令");
    thread::spawn(move || {
        thread::sleep(std::time::Duration::from_secs(8));
        if matches!(runtime.child.try_wait(), Ok(None)) {
            let _ = runtime.child.kill();
        }
    });
    Ok(())
}

#[tauri::command]
fn send_command(state: State<'_, KmcsState>, server_id: String, command: String) -> Result<(), String> {
    let runtimes = state
        .runtimes
        .lock()
        .map_err(|_| "服务器进程状态被占用".to_string())?;
    let runtime = runtimes
        .get(&server_id)
        .ok_or_else(|| "服务器没有运行".to_string())?;
    let mut stdin = runtime
        .stdin
        .lock()
        .map_err(|_| "服务器控制台输入被占用".to_string())?;
    stdin
        .write_all(format!("{}\n", command.trim()).as_bytes())
        .map_err(|err| format!("发送命令失败: {err}"))?;
    stdin.flush().map_err(|err| format!("发送命令失败: {err}"))?;
    push_log(&runtime.logs, "command", format!("> {}", command.trim()));
    Ok(())
}

#[tauri::command]
fn get_logs(state: State<'_, KmcsState>, server_id: String) -> Result<Vec<LogLine>, String> {
    let runtimes = state
        .runtimes
        .lock()
        .map_err(|_| "服务器进程状态被占用".to_string())?;
    let Some(runtime) = runtimes.get(&server_id) else {
        return Ok(Vec::new());
    };
    let logs = runtime.logs.lock().map_err(|_| "日志被占用".to_string())?;
    Ok(logs.iter().rev().take(10).cloned().collect::<Vec<_>>().into_iter().rev().collect())
}

#[tauri::command]
fn list_files(
    state: State<'_, KmcsState>,
    server_id: String,
    relative_path: String,
) -> Result<Vec<FileEntry>, String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };
    let root = PathBuf::from(&profile.directory);
    let dir = safe_join(&root, &relative_path)?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|err| format!("无法读取目录: {err}"))? {
        let entry = entry.map_err(|err| format!("无法读取目录项: {err}"))?;
        let metadata = entry
            .metadata()
            .map_err(|err| format!("无法读取文件信息: {err}"))?;
        let path = entry.path();
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let modified = metadata
            .modified()
            .ok()
            .map(chrono::DateTime::<Utc>::from)
            .map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string());
        entries.push(FileEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            relative_path: relative,
            kind: if metadata.is_dir() { "folder" } else { "file" }.to_string(),
            size: metadata.len(),
            modified,
        });
    }
    entries.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));
    Ok(entries)
}

#[tauri::command]
fn read_file(state: State<'_, KmcsState>, server_id: String, relative_path: String) -> Result<String, String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };
    let root = PathBuf::from(&profile.directory);
    let path = safe_join(&root, &relative_path)?;
    fs::read_to_string(path).map_err(|err| format!("无法读取文件: {err}"))
}

#[tauri::command]
fn write_file(
    state: State<'_, KmcsState>,
    server_id: String,
    relative_path: String,
    content: String,
) -> Result<(), String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };
    let root = PathBuf::from(&profile.directory);
    let path = safe_join(&root, &relative_path)?;
    fs::write(path, content).map_err(|err| format!("无法保存文件: {err}"))
}

#[tauri::command]
fn create_file_entry(
    state: State<'_, KmcsState>,
    server_id: String,
    relative_path: String,
    kind: String,
) -> Result<(), String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };
    let root = PathBuf::from(&profile.directory);
    let path = safe_join(&root, &relative_path)?;
    if kind == "folder" {
        fs::create_dir_all(path).map_err(|err| format!("无法创建文件夹: {err}"))
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("无法创建父目录: {err}"))?;
        }
        fs::write(path, "").map_err(|err| format!("无法创建文件: {err}"))
    }
}

#[tauri::command]
fn delete_file_entry(
    state: State<'_, KmcsState>,
    server_id: String,
    relative_path: String,
) -> Result<(), String> {
    let root = server_root(&state, &server_id)?;
    let path = safe_join(&root, &relative_path)?;
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|err| format!("无法删除文件夹: {err}"))
    } else {
        fs::remove_file(path).map_err(|err| format!("无法删除文件: {err}"))
    }
}

#[tauri::command]
fn list_player_entries(
    state: State<'_, KmcsState>,
    server_id: String,
    list_type: String,
) -> Result<Vec<PlayerEntry>, String> {
    let root = server_root(&state, &server_id)?;
    let file_name = player_file_name(&list_type)?;
    let path = root.join(file_name);
    let items = read_json_array(&path)?;
    Ok(items
        .into_iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let uuid = item
                .get("uuid")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            Some(PlayerEntry {
                name,
                uuid,
                list_type: list_type.clone(),
                extra: item,
            })
        })
        .collect())
}

#[tauri::command]
fn add_player_entry(
    state: State<'_, KmcsState>,
    server_id: String,
    list_type: String,
    name: String,
) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("玩家名不能为空".to_string());
    }
    let root = server_root(&state, &server_id)?;
    let file_name = player_file_name(&list_type)?;
    let path = root.join(file_name);
    let mut items = read_json_array(&path)?;
    if items
        .iter()
        .any(|item| item.get("name").and_then(|value| value.as_str()) == Some(trimmed))
    {
        return Ok(());
    }
    let entry = match list_type.as_str() {
        "ops" => serde_json::json!({
            "uuid": Uuid::new_v4().to_string(),
            "name": trimmed,
            "level": 4,
            "bypassesPlayerLimit": false
        }),
        "banned" => serde_json::json!({
            "uuid": Uuid::new_v4().to_string(),
            "name": trimmed,
            "created": now(),
            "source": "KMCS",
            "expires": "forever",
            "reason": "Banned by KMCS"
        }),
        _ => serde_json::json!({
            "uuid": Uuid::new_v4().to_string(),
            "name": trimmed
        }),
    };
    items.push(entry);
    write_json_array(&path, &items)
}

#[tauri::command]
fn remove_player_entry(
    state: State<'_, KmcsState>,
    server_id: String,
    list_type: String,
    name: String,
) -> Result<(), String> {
    let root = server_root(&state, &server_id)?;
    let file_name = player_file_name(&list_type)?;
    let path = root.join(file_name);
    let mut items = read_json_array(&path)?;
    items.retain(|item| item.get("name").and_then(|value| value.as_str()) != Some(name.as_str()));
    write_json_array(&path, &items)
}

#[tauri::command]
fn list_extensions(
    state: State<'_, KmcsState>,
    server_id: String,
    kind: String,
) -> Result<Vec<ExtensionEntry>, String> {
    let root = server_root(&state, &server_id)?;
    let dir_name = extension_dir_name(&kind)?;
    let dir = root.join(dir_name);
    fs::create_dir_all(&dir).map_err(|err| format!("无法创建扩展目录: {err}"))?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|err| format!("无法读取扩展目录: {err}"))? {
        let entry = entry.map_err(|err| format!("无法读取扩展文件: {err}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let metadata = entry.metadata().map_err(|err| format!("无法读取扩展信息: {err}"))?;
        let modified = metadata
            .modified()
            .ok()
            .map(chrono::DateTime::<Utc>::from)
            .map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string());
        entries.push(ExtensionEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            kind: kind.clone(),
            relative_path: format!("{}/{}", dir_name, entry.file_name().to_string_lossy()),
            size: metadata.len(),
            modified,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

#[tauri::command]
fn install_extension_file(
    state: State<'_, KmcsState>,
    server_id: String,
    kind: String,
    source_path: String,
) -> Result<(), String> {
    let source = PathBuf::from(source_path.trim());
    if !source.is_file() {
        return Err("请选择一个有效的 .jar 文件".to_string());
    }
    let root = server_root(&state, &server_id)?;
    let dir_name = extension_dir_name(&kind)?;
    let target_dir = root.join(dir_name);
    fs::create_dir_all(&target_dir).map_err(|err| format!("无法创建扩展目录: {err}"))?;
    let file_name = source
        .file_name()
        .ok_or_else(|| "扩展文件名无效".to_string())?;
    fs::copy(&source, target_dir.join(file_name)).map_err(|err| format!("安装扩展失败: {err}"))?;
    Ok(())
}

#[tauri::command]
fn remove_extension_file(
    state: State<'_, KmcsState>,
    server_id: String,
    relative_path: String,
) -> Result<(), String> {
    let root = server_root(&state, &server_id)?;
    if !(relative_path.starts_with("plugins/") || relative_path.starts_with("mods/")) {
        return Err("只能删除 plugins 或 mods 目录里的扩展".to_string());
    }
    let path = safe_join(&root, &relative_path)?;
    fs::remove_file(path).map_err(|err| format!("删除扩展失败: {err}"))
}

#[tauri::command]
fn read_server_properties(
    state: State<'_, KmcsState>,
    server_id: String,
) -> Result<Vec<ConfigProperty>, String> {
    let content = read_file(state, server_id, "server.properties".to_string())?;
    let mut result = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        result.push(ConfigProperty {
            key: key.to_string(),
            value: value.to_string(),
            label: property_label(key),
            group: property_group(key),
        });
    }
    Ok(result)
}

#[tauri::command]
fn write_server_properties(
    state: State<'_, KmcsState>,
    server_id: String,
    properties: Vec<ConfigProperty>,
) -> Result<(), String> {
    let mut lines = vec!["# KMCS managed server.properties".to_string()];
    for property in properties {
        lines.push(format!("{}={}", property.key, property.value));
    }
    write_file(
        state,
        server_id,
        "server.properties".to_string(),
        format!("{}\n", lines.join("\n")),
    )
}

#[tauri::command]
fn apply_motd(
    state: State<'_, KmcsState>,
    server_id: String,
    motd: String,
) -> Result<(), String> {
    let root = server_root(&state, &server_id)?;
    let path = root.join("server.properties");
    let content = fs::read_to_string(&path).unwrap_or_default();
    let mut found = false;
    let mut lines = Vec::new();
    for line in content.lines() {
        if line.trim_start().starts_with("motd=") {
            lines.push(format!("motd={motd}"));
            found = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("motd={motd}"));
    }
    fs::write(path, format!("{}\n", lines.join("\n"))).map_err(|err| format!("无法应用 MOTD: {err}"))
}

fn property_label(key: &str) -> String {
    match key {
        "motd" => "服务器 MOTD",
        "server-port" => "游戏端口",
        "max-players" => "最大玩家数",
        "difficulty" => "游戏难度",
        "gamemode" => "默认模式",
        "online-mode" => "正版验证",
        "white-list" => "白名单",
        "allow-flight" => "允许飞行",
        "enable-rcon" => "启用 RCON",
        "rcon.port" => "RCON 端口",
        _ => key,
    }
    .to_string()
}

fn property_group(key: &str) -> String {
    match key {
        "motd" | "server-port" | "max-players" => "基础",
        "difficulty" | "gamemode" | "allow-flight" => "玩法",
        "online-mode" | "white-list" => "玩家",
        "enable-rcon" | "rcon.port" => "远程",
        _ => "其他",
    }
    .to_string()
}

#[tauri::command]
fn accept_eula(state: State<'_, KmcsState>, server_id: String) -> Result<(), String> {
    let profile = {
        let data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        find_server(&data, &server_id)?
    };
    fs::write(PathBuf::from(profile.directory).join("eula.txt"), "eula=true\n")
        .map_err(|err| format!("无法写入 EULA: {err}"))
}

#[tauri::command]
fn save_tasks(
    app: AppHandle,
    state: State<'_, KmcsState>,
    tasks: Vec<TaskProfile>,
) -> Result<(), String> {
    let mut data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    data.tasks = tasks;
    save_data(&app, &data)
}

#[tauri::command]
fn run_task(
    app: AppHandle,
    state: State<'_, KmcsState>,
    server_id: String,
    task_id: String,
) -> Result<(), String> {
    let action = {
        let mut data = state
            .data
            .lock()
            .map_err(|_| "KMCS 数据被占用".to_string())?;
        let task = data
            .tasks
            .iter_mut()
            .find(|task| task.id == task_id)
            .ok_or_else(|| "没有找到这个任务".to_string())?;
        if !task.enabled {
            return Err("任务未启用".to_string());
        }
        task.last_run = Some(now());
        let action = task.action.clone();
        save_data(&app, &data)?;
        action
    };
    send_command(state, server_id, action)
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, KmcsState>,
    settings: AppSettings,
) -> Result<(), String> {
    let mut data = state
        .data
        .lock()
        .map_err(|_| "KMCS 数据被占用".to_string())?;
    data.settings = settings;
    save_data(&app, &data)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(KmcsState::default())
        .setup(|app| {
            let data = load_data(&app.handle());
            let state = app.state::<KmcsState>();
            if let Ok(mut guard) = state.data.lock() {
                *guard = data;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            create_server,
            import_server,
            remove_server,
            start_server,
            stop_server,
            send_command,
            get_logs,
            list_files,
            read_file,
            write_file,
            create_file_entry,
            delete_file_entry,
            list_player_entries,
            add_player_entry,
            remove_player_entry,
            list_extensions,
            install_extension_file,
            remove_extension_file,
            read_server_properties,
            write_server_properties,
            apply_motd,
            accept_eula,
            save_tasks,
            run_task,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running KMCS");
}
