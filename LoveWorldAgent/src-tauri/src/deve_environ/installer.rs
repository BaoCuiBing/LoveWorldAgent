use std::path::PathBuf; // 系统级开发环境安装器：官方源下载到临时目录，解压到 /opt/lwa-dev
use std::sync::Arc; // 并发信号量共享
use once_cell::sync::Lazy; // 全局单例
use serde_json::{json, Value}; // 探测结果
use tokio::sync::Semaphore; // 单任务串行
use crate::deve_environ::catalog; // 语言目录
use crate::deve_environ::LogSink; // 任务日志出口
use crate::utils::logger; // 运行日志
const DEV_ROOT: &str = "/opt/lwa-dev"; // 系统级安装根目录
const DOWNLOAD_ROOT: &str = "/tmp/lwa-dev-downloads"; // 临时下载目录
static INSTALL_LOCK: Lazy<Arc<Semaphore>> = Lazy::new(|| Arc::new(Semaphore::new(1))); // 同一时刻仅一个安装/卸载
pub fn dev_root() -> PathBuf { PathBuf::from(DEV_ROOT) } // 系统安装根
pub fn downloads_dir() -> PathBuf { let dir = PathBuf::from(DOWNLOAD_ROOT); let _ = std::fs::create_dir_all(&dir); dir } // 临时下载目录
pub fn is_root() -> bool { // 检查运行用户是否为 root
    std::fs::read_to_string("/proc/self/status").ok().and_then(|text| {
        text.lines().find(|line| line.starts_with("Uid:")).and_then(|line| line.split_whitespace().nth(1)).map(|uid| uid == "0")
    }).unwrap_or(false)
}
fn command_of(lang: &str) -> &'static str { // 语言默认命令
    match lang { "python" => "python3", "node" => "node", "go" => "go", "rust" => "rustc", "java" => "java", "ruby" => "ruby", "php" => "php", "swift" => "swift", _ => "" }
}
fn bin_names(lang: &str) -> &'static [&'static str] { // 版本化软链候选
    match lang {
        "python" => &["python3", "python"],
        "node" => &["node", "npm", "npx"],
        "go" => &["go", "gofmt"],
        "rust" => &["rustc", "cargo"],
        "java" => &["java", "javac"],
        "ruby" => &["ruby", "gem"],
        "php" => &["php", "php-cgi"],
        "swift" => &["swift", "swiftc"],
        _ => &[],
    }
}
pub fn installed_lwa_versions(lang: &str) -> Vec<String> { // 扫描 /opt/lwa-dev 中已安装的版本
    let prefix = format!("{lang}-");
    let Ok(entries) = std::fs::read_dir(DEV_ROOT) else { return Vec::new(); };
    let mut versions: Vec<String> = entries.flatten().filter_map(|entry| {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || !entry.path().is_dir() { return None; }
        Some(name.trim_start_matches(&prefix).to_string())
    }).collect();
    versions.sort_by(|a, b| b.cmp(a));
    versions
}
fn parse_version(lang: &str, output: &str) -> String { // 从命令输出解析版本
    let text = output.trim();
    let token = match lang {
        "python" => text.split_whitespace().last(),
        "node" => text.trim_start_matches('v').split_whitespace().next(),
        "go" => text.split_whitespace().find(|part| part.starts_with("go1.")).map(|part| part.trim_start_matches("go")),
        "rust" => text.split_whitespace().nth(1),
        "java" => text.split('"').nth(1),
        "ruby" => text.split_whitespace().nth(1).map(|part| part.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.')),
        "php" => text.split_whitespace().nth(1),
        "swift" => text.split_whitespace().position(|part| part == "version").and_then(|idx| text.split_whitespace().nth(idx + 1)),
        _ => None,
    };
    token.unwrap_or("").trim().to_string()
}
pub fn system_version(lang: &str) -> Option<String> { // 探测系统命令版本
    let command = command_of(lang);
    if command.is_empty() { return None; }
    let args: &[&str] = if lang == "go" { &["version"] } else if lang == "java" { &["--version"] } else { &["--version"] };
    let output = std::process::Command::new(command).args(args).output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string(); // 标准输出
    let stderr = String::from_utf8_lossy(&output.stderr).to_string(); // 标准错误
    let text = if !stdout.trim().is_empty() { stdout } else if !stderr.to_lowercase().contains("error") { stderr } else { return None; }; // 错误输出不当作版本
    let version = parse_version(lang, &text);
    if version.is_empty() || version.contains("symbol") || !version.chars().any(|c| c.is_ascii_digit()) { None } else { Some(version) }
}
pub fn installed_all() -> Vec<Value> { // 汇总系统命令与 /opt/lwa-dev 安装
    let mut items: Vec<Value> = Vec::new();
    for lang in catalog::languages() {
        if let Some(version) = system_version(&lang.kind) {
            items.push(json!({"lang": lang.kind, "version": version, "source": "system", "path": command_of(&lang.kind)}));
        }
        for version in installed_lwa_versions(&lang.kind) {
            items.push(json!({"lang": lang.kind, "version": version, "source": "lwa", "path": format!("{DEV_ROOT}/{}-{}", lang.kind, version)}));
        }
    }
    items
}
async fn run_command(program: &str, args: Vec<String>, timeout_secs: u64) -> Result<String, String> { // 执行命令并返回输出
    let mut command = tokio::process::Command::new(program);
    command.args(&args).kill_on_drop(true);
    let output = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), command.output()).await.map_err(|_| format!("命令超时: {program}"))?.map_err(|err| err.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).trim().to_string()); }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
async fn download(url: &str, path: &std::path::Path, sink: &LogSink) -> Result<(), String> { // 下载安装包
    if path.exists() && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false) {
        sink.send(format!("[out] 复用已下载安装包: {}", path.display())); // 断点复用时提示
        return Ok(());
    }
    sink.send(format!("[out] 下载: {url}")); // 下载地址
    logger::info("deve_environ", &format!("开始下载: {url}")); // 运行日志
    let result = run_command("curl", vec!["-fL".into(), "--connect-timeout".into(), "20".into(), "--max-time".into(), "1800".into(), "--retry".into(), "2".into(), "-o".into(), path.to_string_lossy().to_string(), url.into()], 1860).await;
    if let Err(err) = result { let _ = std::fs::remove_file(path); return Err(format!("下载失败: {err}")); }
    sink.send(format!("[out] 下载完成: {}", path.display())); // 下载完成
    Ok(())
}
fn ext_of(url: &str) -> &'static str { // 推断压缩格式
    let lower = url.to_lowercase();
    if lower.ends_with(".tar.xz") || lower.ends_with(".txz") { "tar.xz" } else if lower.ends_with(".zip") { "zip" } else { "tar.gz" }
}
async fn extract(path: &std::path::Path, target: &std::path::Path, url: &str, sink: &LogSink) -> Result<(), String> { // 解压到系统目录
    let _ = std::fs::create_dir_all(target);
    sink.send(format!("[out] 解压 {} 到 {}", path.display(), target.display())); // 解压开始
    let archive = path.to_string_lossy().to_string();
    let dest = target.to_string_lossy().to_string();
    let result = if ext_of(url) == "zip" {
        run_command("python3", vec!["-m".into(), "zipfile".into(), "-e".into(), archive, dest.clone()], 600).await
    } else if ext_of(url) == "tar.xz" {
        run_command("tar", vec!["-xJf".into(), archive, "-C".into(), dest.clone(), "--strip-components=1".into()], 600).await
    } else {
        run_command("tar", vec!["-xzf".into(), archive, "-C".into(), dest.clone(), "--strip-components=1".into()], 600).await
    };
    match result { Ok(_) => { sink.send(format!("[out] 解压完成: {dest}")); Ok(()) } Err(err) => Err(format!("解压失败: {err}")) }
}
fn link_binaries(lang: &str, version: &str, target: &std::path::Path) -> usize { // 为可执行文件创建版本化软链，返回成功数量
    let mut linked = 0usize; // 软链计数
    for dir in ["bin", "usr/bin"] {
        for name in bin_names(lang) {
            let binary = target.join(dir).join(name);
            if !binary.exists() { continue; }
            let link = PathBuf::from("/usr/local/bin").join(format!("{name}-{version}"));
            let _ = std::fs::remove_file(&link);
            if std::os::unix::fs::symlink(&binary, &link).is_ok() { linked += 1; } // 成功才计数
        }
    }
    linked
}
pub async fn install(lang: String, version: String, sink: LogSink) { // 系统级安装
    let permit = INSTALL_LOCK.clone().acquire_owned().await;
    let _permit = match permit { Ok(permit) => permit, Err(_) => { sink.send("[failed] 安装队列不可用"); return; } };
    if !catalog::is_available(&lang, &version) { sink.send(format!("[failed] {lang} {version} 无可用的官方源")); return; }
    let url = catalog::download_url(&lang, &version);
    let ext = ext_of(&url);
    let archive = downloads_dir().join(format!("{lang}-{version}.{ext}"));
    let target = dev_root().join(format!("{lang}-{version}"));
    sink.send(format!("[out] 开始安装 {lang} {version}")); // 任务开始
    logger::info("deve_environ", &format!("开始安装 {lang}-{version}")); // 运行日志
    if target.exists() { sink.send(format!("[failed] {lang} {version} 已安装，请先卸载")); return; } // 已安装
    if let Err(err) = download(&url, &archive, &sink).await { sink.send(format!("[failed] {err}")); return; } // 下载
    if let Err(err) = extract(&archive, &target, &url, &sink).await { // 解压
        let _ = std::fs::remove_dir_all(&target); // 失败清理半成品
        sink.send(format!("[failed] {err}")); // 失败标记
        return;
    }
    let linked = link_binaries(&lang, &version, &target); // 软链
    sink.send(format!("[out] 已创建 {linked} 个版本化软链（/usr/local/bin）")); // 软链结果
    sink.send(format!("[done] {lang} {version} 安装完成: {}", target.display())); // 完成标记
    logger::info("deve_environ", &format!("系统级安装完成: {lang}-{version}")); // 运行日志
}
pub async fn uninstall(lang: String, version: String, sink: LogSink) { // 系统级卸载
    let permit = INSTALL_LOCK.clone().acquire_owned().await;
    let _permit = match permit { Ok(permit) => permit, Err(_) => { sink.send("[failed] 卸载队列不可用"); return; } };
    let target = dev_root().join(format!("{lang}-{version}"));
    sink.send(format!("[out] 开始卸载 {lang} {version}")); // 任务开始
    logger::info("deve_environ", &format!("开始卸载 {lang}-{version}")); // 运行日志
    if !target.exists() { sink.send(format!("[failed] {lang} {version} 未安装")); return; }
    match std::fs::remove_dir_all(&target) { Ok(()) => sink.send(format!("[out] 已删除安装目录: {}", target.display())), Err(err) => { sink.send(format!("[failed] 删除失败: {err}")); return; } }
    let mut removed = 0usize; // 软链计数
    for name in bin_names(&lang) { if std::fs::remove_file(format!("/usr/local/bin/{name}-{version}")).is_ok() { removed += 1; } } // 删除软链
    sink.send(format!("[out] 已移除 {removed} 个版本化软链")); // 软链结果
    sink.send(format!("[done] {lang} {version} 已卸载")); // 完成标记
    logger::info("deve_environ", &format!("系统级卸载完成: {lang}-{version}")); // 运行日志
}
