use base64::Engine; // Base64 编解码
use once_cell::sync::OnceCell; // 全局单例
use parking_lot::Mutex; // 互斥锁
use serde_json::{json, Value}; // JSON 构造与解析
use std::os::unix::fs::PermissionsExt; // 执行权限
use std::path::{Path, PathBuf}; // 路径类型
use std::process::{Child, Command, Stdio}; // 无头进程
use std::sync::Arc; // 管理器共享
use std::time::{Duration, Instant}; // 超时控制
use crate::config; // 可写目录
use crate::utils::logger; // 日志输出
pub const DEFAULT_TIMEOUT: f64 = 20.0; // 默认工具超时
const DEVTOOLS_PORT: u16 = 9222; // 本地 DevTools 端口
const CHROMIUM_LAST_CHANGE: &str = "https://storage.googleapis.com/chromium-browser-snapshots/Linux_x64/LAST_CHANGE"; // 便携版版本号
const DEFAULTS: &str = r#"{"enabled":true,"auto_screenshot":true}"#; // 默认浏览器设置
pub fn bundled_file() -> PathBuf { config::LOVEWORD_DIR.join("agent_browser.json") } // 随包设置文件
pub fn writable_file() -> PathBuf { config::WRITABLE_LOVEWORD_DIR.join("agent_browser.json") } // 可写设置文件
pub fn settings_file() -> PathBuf { if writable_file().exists() { writable_file() } else { bundled_file() } } // 对外设置路径
fn read_settings() -> Value { // 读取设置并合并默认值
    let base: Value = serde_json::from_str(DEFAULTS).unwrap_or_else(|_| json!({})); // 默认值
    let text = std::fs::read_to_string(settings_file()).unwrap_or_default(); // 读取文件
    let over: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({})); // 解析覆盖
    let mut merged = base; // 合并结果
    if let (Some(target), Some(source)) = (merged.as_object_mut(), over.as_object()) { for (key, value) in source { target.insert(key.clone(), value.clone()); } }
    merged
}
static SETTINGS: OnceCell<Mutex<Value>> = OnceCell::new(); // 设置缓存
fn settings_cache() -> &'static Mutex<Value> { SETTINGS.get_or_init(|| Mutex::new(read_settings())) } // 初始化缓存
pub fn load() -> Value { settings_cache().lock().clone() } // 读取设置
pub fn save(payload: &Value) -> Value { // 保存设置
    let mut current = settings_cache().lock(); // 加锁缓存
    if let (Some(target), Some(source)) = (current.as_object_mut(), payload.as_object()) { for (key, value) in source { target.insert(key.clone(), value.clone()); } }
    let text = format!("{}\n", serde_json::to_string_pretty(&*current).unwrap_or_default()); // 序列化
    let path = writable_file(); // 目标文件
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    if let Err(err) = std::fs::write(&path, text) { logger::warn("browser", &format!("保存浏览器设置失败: {err}")); }
    current.clone()
}
pub fn enabled() -> bool { load().get("enabled").and_then(Value::as_bool).unwrap_or(true) } // 总开关
pub fn cache_dir() -> PathBuf { config::writable_static_dir().join("additional").join("browser") } // 浏览器缓存目录
pub fn screenshot_dir() -> PathBuf { config::writable_static_dir().join("data").join("browser_screens") } // 截图目录
fn chromium_runs_dir() -> PathBuf { config::writable_static_dir().join("servers").join("runs") } // 便携版安装目录
fn chromium_downloads_dir() -> PathBuf { config::writable_static_dir().join("servers").join("downloads") } // 便携版下载目录
fn find_bin() -> Option<PathBuf> { // 查找已安装 Chromium
    for candidate in ["/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/google-chrome", "/snap/bin/chromium", "/opt/google/chrome/chrome"] {
        let path = PathBuf::from(candidate);
        if path.exists() { return Some(path); }
    }
    if let Ok(entries) = std::fs::read_dir(chromium_runs_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("chromium-") { let path = entry.path().join("chrome-linux").join("chrome"); if path.exists() { return Some(path); } }
        }
    }
    None
}
fn set_executable_dir(dir: &Path) { // 递归补齐解压文件执行权限
    let Ok(entries) = std::fs::read_dir(dir) else { return; };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() { set_executable_dir(&path); }
        else if let Ok(metadata) = std::fs::metadata(&path) { let mut permissions = metadata.permissions(); permissions.set_mode(permissions.mode() | 0o111); let _ = std::fs::set_permissions(&path, permissions); }
    }
}
fn ensure_chromium() -> Result<PathBuf, String> { // 确保存在可用的无头 Chromium
    if let Some(bin) = find_bin() { // 已安装
        if let Some(parent) = bin.parent() { set_executable_dir(parent); } // 补齐解压权限
        return Ok(bin);
    }
    let rev = Command::new("curl").args(["-fsSL", "-m", "20", CHROMIUM_LAST_CHANGE]).output().map_err(|err| format!("获取 Chromium 版本失败: {err}"))?;
    let rev = String::from_utf8_lossy(&rev.stdout).trim().to_string();
    if rev.is_empty() { return Err("获取 Chromium 便携版版本号失败".to_string()); }
    let downloads = chromium_downloads_dir(); // 下载目录
    let runs = chromium_runs_dir(); // 安装目录
    let _ = std::fs::create_dir_all(&downloads);
    let _ = std::fs::create_dir_all(&runs);
    let zip = downloads.join(format!("chromium-{rev}.zip")); // 压缩包
    if !zip.exists() { // 尚未下载
        let url = format!("https://storage.googleapis.com/chromium-browser-snapshots/Linux_x64/{rev}/chrome-linux.zip");
        logger::info("browser", &format!("下载 Chromium 便携版: {url}"));
        let status = Command::new("curl").args(["-fL", "--connect-timeout", "20", "--max-time", "900", "-o"]).arg(&zip).arg(&url).status().map_err(|err| format!("启动 Chromium 下载失败: {err}"))?;
        if !status.success() { let _ = std::fs::remove_file(&zip); return Err(format!("下载 Chromium 便携版失败: {url}")); }
    }
    let target = runs.join(format!("chromium-{rev}")); // 解压目录
    let _ = std::fs::create_dir_all(&target);
    let bin = target.join("chrome-linux").join("chrome"); // 可执行文件
    if !bin.exists() {
        let status = Command::new("python3").args(["-m", "zipfile", "-e"]).arg(&zip).arg(&target).status().map_err(|err| format!("解压 Chromium 失败: {err}"))?;
        if !status.success() { return Err("解压 Chromium 便携版失败".to_string()); }
    }
    set_executable_dir(&target.join("chrome-linux")); // 递归补齐执行权限（crashpad_handler 等）
    if !bin.exists() { return Err("Chromium 便携版解压后缺少 chrome 可执行文件".to_string()); }
    logger::info("browser", &format!("Chromium 便携版就绪: {}", bin.display()));
    Ok(bin)
}
fn http_json(path: &str) -> Result<Value, String> { // 通过 curl 读取 DevTools JSON，避免 keep-alive 阻塞
    let url = format!("http://127.0.0.1:{DEVTOOLS_PORT}{path}");
    let output = Command::new("curl").args(["-s", "-m", "5", &url]).output().map_err(|err| format!("无法连接无头 Chromium DevTools: {err}"))?;
    if !output.status.success() { return Err("DevTools HTTP 请求失败".to_string()); }
    serde_json::from_slice(&output.stdout).map_err(|err| format!("解析 DevTools 响应失败: {err}"))
}
fn page_target() -> Result<Value, String> { // 取首个页面目标
    let list = http_json("/json/list")?;
    let items = list.as_array().cloned().unwrap_or_default();
    items.into_iter().find(|item| item.get("type").and_then(Value::as_str) == Some("page")).ok_or_else(|| "无头浏览器没有可用页面".to_string())
}
fn ws_call(ws_url: &str, method: &str, params: Value, timeout: f64) -> Result<Value, String> { // 通过 WebSocket 调用 CDP
    let (mut socket, _) = tungstenite::connect(ws_url).map_err(|err| format!("连接 DevTools WebSocket 失败: {err}"))?;
    let payload = json!({"id": 1, "method": method, "params": params}).to_string();
    socket.send(tungstenite::Message::Text(payload.into())).map_err(|err| err.to_string())?;
    let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(3.0));
    while Instant::now() < deadline {
        let message = socket.read().map_err(|err| format!("读取 DevTools 响应失败: {err}"))?;
        if let tungstenite::Message::Text(text) = message {
            let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
            if value.get("id").and_then(Value::as_i64) == Some(1) {
                if let Some(err) = value.get("error") { return Err(format!("CDP {method} 失败: {err}")); }
                return Ok(value.get("result").cloned().unwrap_or_else(|| json!({})));
            }
        }
    }
    Err(format!("等待 CDP {method} 响应超时"))
}
fn cdp_call(method: &str, params: Value, timeout: f64) -> Result<Value, String> { // 页面级 CDP 调用
    let target = page_target()?;
    let url = target.get("webSocketDebuggerUrl").and_then(Value::as_str).ok_or_else(|| "页面缺少 WebSocket 地址".to_string())?;
    ws_call(url, method, params, timeout)
}
fn browser_call(method: &str, params: Value, timeout: f64) -> Result<Value, String> { // 浏览器级 CDP 调用
    let version = http_json("/json/version")?;
    let url = version.get("webSocketDebuggerUrl").and_then(Value::as_str).ok_or_else(|| "浏览器缺少 WebSocket 地址".to_string())?;
    ws_call(url, method, params, timeout)
}
fn eval_script(expression: &str, timeout: f64) -> Result<Value, String> { // 页面执行 JS 并取返回值
    let result = cdp_call("Runtime.evaluate", json!({"expression": expression, "returnByValue": true, "awaitPromise": true}), timeout)?;
    if let Some(exception) = result.get("exceptionDetails") { return Err(format!("页面脚本执行失败: {exception}")); }
    Ok(result.get("result").and_then(|item| item.get("value")).cloned().unwrap_or(Value::Null))
}
pub fn normalize_url(url: &str) -> String { // 规范化网址
    let text = url.trim();
    if text.is_empty() { return String::new(); }
    for scheme in ["http://", "https://", "file://", "data:", "blob:", "javascript:", "about:"] { if text.starts_with(scheme) { return text.to_string(); } }
    if text.starts_with("localhost") || text.starts_with("127.0.0.1") { return format!("http://{text}"); }
    format!("https://{text}")
}
pub fn kill_sidecars() -> i32 { // 清理残留无头进程
    let _ = Command::new("pkill").args(["-f", "remote-debugging-port=9222"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    0
}
struct Inner { // 内部可变状态
    child: Mutex<Option<Child>>, // 无头进程
    rect: Mutex<(f64, f64, f64, f64)>, // 记录矩形
    shown: Mutex<bool>, // 显隐标记
    steps: Mutex<Vec<Value>>, // 操作步骤
    seq: Mutex<i64>, // 步骤序号
    last_error: Mutex<String>, // 最近错误
}
pub struct BrowserManager { inner: Inner } // 浏览器管理器
static MANAGER: OnceCell<Arc<BrowserManager>> = OnceCell::new(); // 全局单例
pub fn manager() -> Arc<BrowserManager> { // 获取全局管理器
    MANAGER.get_or_init(|| Arc::new(BrowserManager { inner: Inner { child: Mutex::new(None), rect: Mutex::new((0.0, 0.0, 1280.0, 900.0)), shown: Mutex::new(false), steps: Mutex::new(Vec::new()), seq: Mutex::new(0), last_error: Mutex::new(String::new()) } })).clone()
}
impl Inner { // 内部操作
    fn record(&self, name: &str, args: &Value, ok: bool, message: &str) { // 记录步骤
        let seq = { let mut guard = self.seq.lock(); *guard += 1; *guard };
        let item = json!({"seq": seq, "time": chrono::Local::now().format("%H:%M:%S").to_string(), "name": name, "args": args, "ok": ok, "message": message, "screenshot": if name == "browser_take_screenshot" && ok { message.to_string() } else { String::new() }});
        let mut steps = self.steps.lock();
        steps.push(item);
        if steps.len() > 200 { steps.remove(0); }
    }
    fn running(&self) -> bool { http_json("/json/version").is_ok() } // 端口可用即视为运行
}
impl BrowserManager { // 管理器方法
    pub fn snapshot(&self) -> Value { // 浏览器状态快照
        let running = self.inner.running();
        let tabs = http_json("/json/list").unwrap_or_else(|_| json!([]));
        let first = tabs.as_array().and_then(|items| items.iter().find(|item| item.get("type").and_then(Value::as_str) == Some("page"))).cloned().unwrap_or_else(|| json!({}));
        let url = first.get("url").cloned().unwrap_or(Value::Null);
        json!({"ok": true, "running": running, "pipe": running, "starting": false, "visible": false, "shown": *self.inner.shown.lock(), "title": first.get("title").cloned().unwrap_or(Value::Null), "url": url.clone(), "address": url, "tabs": tabs, "loading": false, "can_back": false, "can_forward": false, "steps": self.steps().len(), "error": *self.inner.last_error.lock()})
    }
    pub fn steps(&self) -> Vec<Value> { self.inner.steps.lock().clone() } // 返回步骤
    pub fn start(&self, rect: (f64, f64, f64, f64), url: &str, _focus: bool) -> Value { // 同步启动
        *self.inner.rect.lock() = rect;
        if self.inner.running() { if !url.trim().is_empty() { return self.navigate(url); } return json!({"ok": true, "reused": true, "state": self.snapshot()}); }
        let bin = match ensure_chromium() { Ok(bin) => bin, Err(error) => { *self.inner.last_error.lock() = error.clone(); return json!({"ok": false, "error": error, "state": self.snapshot()}); } };
        let cache = cache_dir();
        let _ = std::fs::create_dir_all(&cache);
        let mut launch = Command::new(bin); // 启动命令
        launch.args(["--headless=new", "--disable-gpu", "--no-sandbox", "--disable-dev-shm-usage", "--disable-software-rasterizer", "--remote-debugging-address=127.0.0.1", &format!("--remote-debugging-port={DEVTOOLS_PORT}"), &format!("--user-data-dir={}", cache.display()), "about:blank"]); // 无头参数
        launch.stdin(Stdio::null()).stdout(Stdio::null()); // 不占终端
        if let Ok(file) = std::fs::File::create(config::LOG_DIR.join("chromium.log")) { launch.stderr(Stdio::from(file)); } else { launch.stderr(Stdio::null()); } // 记录错误输出
        let child = launch.spawn();
        let Ok(child) = child else { let error = "启动无头 Chromium 失败".to_string(); *self.inner.last_error.lock() = error.clone(); return json!({"ok": false, "error": error}); };
        *self.inner.child.lock() = Some(child);
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline { if self.inner.running() { break; } std::thread::sleep(Duration::from_millis(300)); }
        if !self.inner.running() { let error = "无头 Chromium 启动后 DevTools 端口未就绪（可能缺少系统依赖库）".to_string(); *self.inner.last_error.lock() = error.clone(); self.stop(); return json!({"ok": false, "error": error}); }
        let result = if url.trim().is_empty() { json!({"ok": true, "url": "about:blank"}) } else { self.navigate(url) };
        self.inner.record("browser_open", &json!({"url": url}), result.get("ok").and_then(Value::as_bool).unwrap_or(false), result.get("error").and_then(Value::as_str).unwrap_or(""));
        json!({"ok": result.get("ok").and_then(Value::as_bool).unwrap_or(false), "reused": false, "state": self.snapshot()})
    }
    pub fn start_async(&self, rect: (f64, f64, f64, f64), url: &str) -> Value { self.start(rect, url, true) } // 与同步等同
    pub fn stop(&self) -> Value { // 停止浏览器
        if let Some(mut child) = self.inner.child.lock().take() { let _ = child.kill(); let _ = child.wait(); }
        kill_sidecars();
        *self.inner.shown.lock() = false;
        logger::info("browser", "无头浏览器已停止");
        json!({"ok": true, "state": self.snapshot()})
    }
    pub fn force_stop(&self) { let _ = self.stop(); } // 强停
    pub fn navigate(&self, url: &str) -> Value { // 导航
        let target = normalize_url(url);
        if target.is_empty() { return json!({"ok": false, "error": "网址不能为空"}); }
        match cdp_call("Page.navigate", json!({"url": target}), 25.0) {
            Ok(_) => { std::thread::sleep(Duration::from_millis(700)); self.inner.record("browser_navigate", &json!({"url": target}), true, ""); json!({"ok": true, "url": target, "state": self.snapshot()}) }
            Err(error) => { self.inner.record("browser_navigate", &json!({"url": target}), false, &error); *self.inner.last_error.lock() = error.clone(); json!({"ok": false, "error": error}) }
        }
    }
    pub fn wait_loaded(&self, timeout: f64) -> bool { // 等待页面稳定
        let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(1.0));
        while Instant::now() < deadline { if self.inner.running() { return true; } std::thread::sleep(Duration::from_millis(200)); }
        false
    }
    pub fn wait_initial_ready(&self, _has_url: bool) { std::thread::sleep(Duration::from_millis(300)); } // 短暂等待
    pub fn page_snapshot(&self, timeout: f64) -> Value { // 页面快照并生成可交互 ref
        let script = r#"(() => { const sel = 'a,button,input,select,textarea,[role="button"],[role="link"],[onclick],[contenteditable="true"]'; const nodes = Array.from(document.querySelectorAll(sel)).filter(el => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; }).slice(0, 200); const elements = nodes.map((el, i) => { const ref = 'e' + (i + 1); el.setAttribute('data-lwa-ref', ref); const r = el.getBoundingClientRect(); return { ref, tag: el.tagName.toLowerCase(), type: el.getAttribute('type') || '', text: (el.innerText || el.value || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').trim().slice(0, 120), name: el.getAttribute('name') || '', x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) }; }); return { title: document.title, url: location.href, elements, text: (document.body ? document.body.innerText : '').slice(0, 5000) }; })()"#;
        match eval_script(script, timeout) {
            Ok(value) => { self.inner.record("browser_snapshot", &json!({}), true, ""); json!({"ok": true, "title": value.get("title"), "url": value.get("url"), "elems": value.get("elements"), "elements": value.get("elements"), "text": value.get("text"), "state": self.snapshot()}) }
            Err(error) => { self.inner.record("browser_snapshot", &json!({}), false, &error); json!({"ok": false, "error": error}) }
        }
    }
    pub fn click(&self, args: &Value, timeout: f64) -> Value { // 按 ref 点击
        let Some(reference) = args.get("ref").and_then(Value::as_str) else { return json!({"ok": false, "error": "缺少 ref"}); };
        let expression = format!("(() => {{ const el = document.querySelector('[data-lwa-ref=\"{reference}\"]'); if (!el) return {{ok:false,error:'ref 不存在或已失效，请重新 browser_snapshot'}}; el.scrollIntoView({{block:'center'}}); el.click(); return {{ok:true}}; }})()");
        match eval_script(&expression, timeout) { Ok(value) => { let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false); self.inner.record("browser_click", args, ok, value.get("error").and_then(Value::as_str).unwrap_or("")); value } Err(error) => json!({"ok": false, "error": error}) }
    }
    pub fn type_text(&self, args: &Value, timeout: f64) -> Value { // 按 ref 输入文本
        let Some(reference) = args.get("ref").and_then(Value::as_str) else { return json!({"ok": false, "error": "缺少 ref"}); };
        let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
        let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
        let encoded = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
        let expression = format!("(() => {{ const el = document.querySelector('[data-lwa-ref=\"{reference}\"]'); if (!el) return {{ok:false,error:'ref 不存在或已失效，请重新 browser_snapshot'}}; el.focus(); const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; const setter = Object.getOwnPropertyDescriptor(proto, 'value') ? Object.getOwnPropertyDescriptor(proto, 'value').set : null; if (setter) setter.call(el, {encoded}); else el.value = {encoded}; el.dispatchEvent(new Event('input', {{bubbles:true}})); el.dispatchEvent(new Event('change', {{bubbles:true}})); {} return {{ok:true}}; }})()", if submit { "el.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));" } else { "" });
        match eval_script(&expression, timeout) { Ok(value) => { let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false); self.inner.record("browser_type", args, ok, value.get("error").and_then(Value::as_str).unwrap_or("")); value } Err(error) => json!({"ok": false, "error": error}) }
    }
    pub fn tabs(&self, args: &Value, timeout: f64) -> Value { // 标签页列表/新建/切换/关闭
        let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
        let items = |result: &Value| result.get("targetInfos").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().filter(|item| item.get("type").and_then(Value::as_str) == Some("page")).collect::<Vec<Value>>();
        let result = match action {
            "list" => match browser_call("Target.getTargets", json!({}), timeout) { Ok(value) => json!({"ok": true, "tabs": items(&value)}), Err(error) => json!({"ok": false, "error": error}) },
            "new" => { let url = normalize_url(args.get("url").and_then(Value::as_str).unwrap_or("about:blank")); match browser_call("Target.createTarget", json!({"url": url}), timeout) { Ok(_) => json!({"ok": true}), Err(error) => json!({"ok": false, "error": error}) } }
            "select" | "close" => {
                let index = args.get("index").and_then(Value::as_i64).unwrap_or(0) as usize;
                match browser_call("Target.getTargets", json!({}), timeout) {
                    Ok(value) => match items(&value).get(index).cloned() {
                        Some(target) => { let id = target.get("targetId").and_then(Value::as_str).unwrap_or_default().to_string(); let method = if action == "select" { "Target.activateTarget" } else { "Target.closeTarget" }; match browser_call(method, json!({"targetId": id}), timeout) { Ok(_) => json!({"ok": true}), Err(error) => json!({"ok": false, "error": error}) } }
                        None => json!({"ok": false, "error": "标签下标不存在"}),
                    },
                    Err(error) => json!({"ok": false, "error": error}),
                }
            }
            _ => json!({"ok": false, "error": format!("不支持的 tabs action: {action}")}),
        };
        self.inner.record("browser_tabs", args, result.get("ok").and_then(Value::as_bool).unwrap_or(false), result.get("error").and_then(Value::as_str).unwrap_or(""));
        result
    }
    pub fn take_screenshot_with_timeout(&self, args: &Value, timeout: f64) -> Value { // 截图并落盘
        let full_page = args.get("fullPage").or_else(|| args.get("full_page")).and_then(Value::as_bool).unwrap_or(false);
        let result = match cdp_call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": full_page}), timeout) {
            Ok(result) => result,
            Err(error) => { self.inner.record("browser_take_screenshot", args, false, &error); return json!({"ok": false, "error": error}); }
        };
        let Some(encoded) = result.get("data").and_then(Value::as_str) else { return json!({"ok": false, "error": "截图响应缺少数据"}); };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else { return json!({"ok": false, "error": "截图数据解码失败"}); };
        let dir = screenshot_dir();
        let _ = std::fs::create_dir_all(&dir);
        let name = args.get("filename").and_then(Value::as_str).map(|text| text.trim().to_string()).filter(|text| !text.is_empty()).unwrap_or_else(|| format!("browser-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        let path = dir.join(Path::new(&name).file_name().map(|value| value.to_os_string()).unwrap_or_else(|| "browser.png".into()));
        if let Err(err) = std::fs::write(&path, bytes) { return json!({"ok": false, "error": err.to_string()}); }
        self.inner.record("browser_take_screenshot", args, true, &path.to_string_lossy());
        json!({"ok": true, "path": path.to_string_lossy()})
    }
    pub fn take_screenshot(&self, args: &Value) -> Value { self.take_screenshot_with_timeout(args, 25.0) } // 默认超时
    pub fn clear_screenshots(&self) -> Value { // 清空截图
        let dir = screenshot_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else { return json!({"data": {"deleted": 0}}); };
        let deleted = entries.flatten().filter(|entry| entry.path().is_file() && std::fs::remove_file(entry.path()).is_ok()).count();
        json!({"data": {"deleted": deleted}})
    }
    pub fn tool(&self, name: &str, args: &Value, timeout: f64) -> Value { // 统一工具入口
        let result = match name {
            "browser_open" => self.start((0.0, 0.0, 1280.0, 900.0), args.get("url").and_then(Value::as_str).unwrap_or_default(), false),
            "browser_navigate" => self.navigate(args.get("url").and_then(Value::as_str).unwrap_or_default()),
            "browser_snapshot" => self.page_snapshot(timeout),
            "browser_state" => self.snapshot(),
            "browser_click" => self.click(args, timeout),
            "browser_type" => self.type_text(args, timeout),
            "browser_tabs" => self.tabs(args, timeout),
            "browser_read_text" => match eval_script("document.body ? document.body.innerText : ''", timeout) { Ok(value) => json!({"ok": true, "text": value}), Err(error) => json!({"ok": false, "error": error}) },
            "browser_evaluate" => match eval_script(args.get("function").and_then(Value::as_str).unwrap_or("null"), timeout) { Ok(value) => json!({"ok": true, "result": value}), Err(error) => json!({"ok": false, "error": error}) },
            "browser_take_screenshot" => self.take_screenshot_with_timeout(args, timeout),
            _ => json!({"ok": false, "error": format!("无头浏览器暂不支持 {name}")}),
        };
        if !matches!(name, "browser_open" | "browser_navigate" | "browser_snapshot" | "browser_take_screenshot" | "browser_tabs") {
            self.inner.record(name, args, result.get("ok").and_then(Value::as_bool).unwrap_or(false), result.get("error").and_then(Value::as_str).unwrap_or(""));
        }
        result
    }
    pub fn settings(&self) -> Value { // 读取设置并附加状态
        let mut value = load();
        if let Some(map) = value.as_object_mut() { map.insert("running".to_string(), json!(self.inner.running())); map.insert("ok".to_string(), json!(true)); }
        value
    }
    pub fn save_settings(&self, payload: &Value) -> Value { // 保存设置
        let merged = save(payload);
        if let Some(enabled) = payload.get("enabled").and_then(Value::as_bool) { logger::info("browser", &format!("浏览器总开关: {enabled}")); }
        json!({"ok": true, "settings": merged, "running": self.inner.running()})
    }
    pub fn import_payload(&self, _payload: &Value) -> Value { json!({"ok": false, "error": "无头模式不支持导入 Cookie"}) } // 不支持导入
}