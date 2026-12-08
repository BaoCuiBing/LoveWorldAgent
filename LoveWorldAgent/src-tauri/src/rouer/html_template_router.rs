use std::path::PathBuf; // 模板静态目录与截图输出路径
use std::process::Stdio; // 无头浏览器子进程
use std::time::Duration; // 截图超时
use axum::extract::Query; // 查询参数
use axum::routing::{get, post}; // HTTP 方法
use axum::{Json, Router}; // JSON 与路由
use serde::Deserialize; // 查询参数反序列化
use serde_json::{json, Value}; // JSON 构造
use crate::config; // 静态目录与端口
use crate::state::{fail, json_str, ok, ApiResult, AppState}; // 响应工具
use crate::utils::logger; // 运行日志
const CATEGORIES: [&str; 8] = ["落地页", "作品集", "后台数据", "动效交互", "3D 视觉", "滚动叙事", "文档示例", "活动专题"]; // 8 大类
const SHOT_TIMEOUT: u64 = 40; // 单模板截图超时（秒）
fn template_root() -> PathBuf { config::writable_static_dir().join("data").join("html_templates") } // 模板根目录
fn read_manifest() -> Vec<Value> { // 读取模板清单
    let path = template_root().join("manifest.json"); // 清单路径
    let text = std::fs::read_to_string(&path).unwrap_or_default(); // 读取文本
    serde_json::from_str::<Vec<Value>>(&text).unwrap_or_default() // 解析数组
}
fn category_of(kind: &str) -> &'static str { // 按模板类型归入 8 大类
    let text = kind.trim(); // 去空白
    if text.contains("后台") || text.contains("仪表盘") || text.contains("数据") { return "后台数据"; } // 后台与数据
    if text.contains("作品集") || text.contains("名片") { return "作品集"; } // 作品集
    if text.contains("文档") || text.contains("示例") || text.contains("组件库") || text.contains("特效库") { return "文档示例"; } // 文档与示例
    if text.contains("3D") || text.contains("粒子") || text.contains("WebGL") || text.contains("生成艺术") || text.contains("景深") || text.contains("星系") || text.contains("地球") { return "3D 视觉"; } // 3D 视觉
    if text.contains("滚动") || text.contains("叙事") || text.contains("电影式") || text.contains("无限画布") { return "滚动叙事"; } // 滚动叙事
    if text.contains("动画") || text.contains("动效") || text.contains("加载") || text.contains("骨架") || text.contains("转场") || text.contains("液态") || text.contains("形状") || text.contains("视口") || text.contains("菜单") || text.contains("交互卡片") { return "动效交互"; } // 动效交互
    if text.contains("活动") || text.contains("发布") || text.contains("专题") || text.contains("大会") { return "活动专题"; } // 活动专题
    "落地页" // 其余归落地页
}
fn safe_name(name: &str) -> String { // 生成截图文件名用的安全名称
    let mut out = String::new(); // 结果
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || ch > '\u{4e00}' && ch < '\u{9fff}' { out.push(ch); } else { out.push('_'); } // 非法字符替换
    }
    let trimmed = out.trim_matches('_').to_string(); // 去首尾
    if trimmed.is_empty() { "template".to_string() } else { trimmed } // 兜底
}
fn shot_name(name: &str) -> String { format!("{}_img.png", safe_name(name)) } // 截图文件名
fn entry_of(item: &Value) -> String { // 入口文件
    let entry = json_str(item.get("entry")).trim().to_string(); // 清单入口
    if entry.is_empty() { "index.html".to_string() } else { entry } // 默认 index.html
}
fn is_playable(item: &Value) -> bool { // 是否存在可静态预览的入口
    let folder = json_str(item.get("folder")).trim().to_string(); // 目录
    if folder.is_empty() { return false; } // 无目录
    let path = template_root().join(folder).join(entry_of(item)); // 入口路径
    path.is_file() // 入口存在
}
fn item_of(item: &Value) -> Value { // 组装前端需要的模板字段
    let folder = json_str(item.get("folder")).trim().to_string(); // 目录
    let entry = entry_of(item); // 入口
    let name = json_str(item.get("name")).trim().to_string(); // 名称
    let playable = is_playable(item); // 是否可播放
    let shot = shot_name(&name); // 截图文件名
    let shot_path = template_root().join(&folder).join(&shot); // 截图路径
    let has_shot = std::fs::metadata(&shot_path).map(|meta| meta.len() >= 8_000).unwrap_or(false); // 空白截图不算有效缩略图
    let thumbnail = if has_shot { format!("/template-static/{folder}/{shot}") } else { String::new() }; // 缩略图地址
    let play_url = if playable { format!("/template-static/{folder}/{entry}") } else { String::new() }; // 预览地址
    json!({
        "id": item.get("id").cloned().unwrap_or(json!(0)),
        "name": name,
        "type": json_str(item.get("type")),
        "category": category_of(&json_str(item.get("type"))),
        "highlight": json_str(item.get("highlight")),
        "folder": folder,
        "entry": entry,
        "files": item.get("files").cloned().unwrap_or(json!(0)),
        "thumbnail": thumbnail,
        "playable": playable,
        "play_url": play_url,
    })
}
#[derive(Deserialize)] // 列表查询参数
struct ListQuery {
    #[serde(default)] page: Option<usize>, // 页码
    #[serde(default)] page_size: Option<usize>, // 每页数量
    #[serde(default)] category: Option<String>, // 分类
    #[serde(default)] keyword: Option<String>, // 关键词
}
async fn list(Query(query): Query<ListQuery>) -> ApiResult { // 分页查询模板
    let keyword = query.keyword.unwrap_or_default().trim().to_lowercase(); // 关键词
    let category = query.category.unwrap_or_default().trim().to_string(); // 分类
    let page = query.page.unwrap_or(1).max(1); // 页码
    let page_size = query.page_size.unwrap_or(24).clamp(1, 100); // 每页数量
    let mut list: Vec<Value> = read_manifest().iter().map(item_of).filter(|item| { // 读取并过滤
        if !category.is_empty() && category != "全部" && json_str(item.get("category")) != category { return false; } // 分类过滤
        if keyword.is_empty() { return true; } // 无关键词
        let text = format!("{} {} {}", json_str(item.get("name")), json_str(item.get("type")), json_str(item.get("highlight"))).to_lowercase(); // 检索文本
        text.contains(&keyword) // 命中关键词
    }).collect();
    list.sort_by_key(|item| item.get("id").and_then(Value::as_i64).unwrap_or(0)); // 按 id 升序
    let total = list.len(); // 总数
    let start = (page - 1) * page_size; // 起始下标
    let rows: Vec<Value> = if start >= total { Vec::new() } else { list[start..(start + page_size).min(total)].to_vec() }; // 当前页
    let missing_shots = list.iter().filter(|item| json_str(item.get("thumbnail")).is_empty()).count(); // 缺图数量
    ok(json!({"list": rows, "total": total, "page": page, "page_size": page_size, "categories": CATEGORIES, "missing_shots": missing_shots}))
}
fn chrome_bin() -> Option<PathBuf> { // 查找可用的无头 Chromium
    for candidate in ["/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/google-chrome", "/snap/bin/chromium", "/opt/google/chrome/chrome"] {
        let path = PathBuf::from(candidate);
        if path.exists() { return Some(path); }
    }
    let runs = config::writable_static_dir().join("servers").join("runs"); // 便携版目录
    if let Ok(entries) = std::fs::read_dir(runs) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("chromium-") {
                let path = entry.path().join("chrome-linux").join("chrome");
                if path.exists() { return Some(path); }
            }
        }
    }
    None // 未找到
}
async fn capture(bin: &PathBuf, url: &str, output: &PathBuf, budget: u64) -> Result<(), String> { // 单模板截图
    let profile = std::env::temp_dir().join(format!("lwa-shot-{}", uuid::Uuid::new_v4().simple())); // 临时用户目录
    let mut command = tokio::process::Command::new(bin); // 启动参数
    command
        .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", "--hide-scrollbars", "--window-size=1280,800"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--virtual-time-budget={budget}"))
        .arg("--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1")
        .arg(format!("--screenshot={}", output.display()))
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let result = tokio::time::timeout(Duration::from_secs(SHOT_TIMEOUT), command.status()).await.map_err(|_| "截图超时".to_string())?.map_err(|err| err.to_string());
    let _ = std::fs::remove_dir_all(&profile); // 清理临时目录
    result?;
    if output.is_file() { Ok(()) } else { Err("未生成截图文件".to_string()) } // 校验输出
}
fn too_small(path: &PathBuf) -> bool { // 空白页截图通常不足 8KB
    std::fs::metadata(path).map(|meta| meta.len() < 8_000).unwrap_or(true)
}
async fn screenshots(Json(payload): Json<Value>) -> ApiResult { // 批量生成模板缩略图
    let Some(bin) = chrome_bin() else { return fail(500, "未找到可用的无头 Chromium"); }; // 浏览器缺失
    let ids: Vec<i64> = payload.get("ids").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_i64).collect()).unwrap_or_default(); // 指定 id
    let port = config::get_i64(&config::load_config(), &["server", "port"], 8848); // 后端端口
    let mut generated = 0usize; // 生成数量
    let mut skipped = 0usize; // 跳过数量
    let mut failed: Vec<Value> = Vec::new(); // 失败明细
    for raw in read_manifest() { // 遍历模板
        let id = raw.get("id").and_then(Value::as_i64).unwrap_or(0); // 模板 id
        if !ids.is_empty() && !ids.contains(&id) { continue; } // 不在指定范围
        if !is_playable(&raw) { continue; } // 无可静态预览入口
        let name = json_str(raw.get("name")); // 名称
        let folder = json_str(raw.get("folder")); // 目录
        let output = template_root().join(&folder).join(shot_name(&name)); // 输出文件
        if output.is_file() && std::fs::metadata(&output).map(|meta| meta.len() >= 8_000).unwrap_or(false) { skipped += 1; continue; } // 已有有效截图跳过
        let url = format!("http://127.0.0.1:{port}/template-static/{folder}/{}", entry_of(&raw)); // 预览地址
        let mut result = capture(&bin, &url, &output, 2500).await; // 常规等待 2.5 秒
        if result.is_ok() && too_small(&output) { // 空白页重试
            let _ = std::fs::remove_file(&output); // 丢弃空白截图
            result = capture(&bin, &url, &output, 9000).await; // 3D/动画页延长到 9 秒
        }
        match result {
            Ok(()) => { generated += 1; logger::info("html_template", &format!("已生成缩略图: {}", output.display())); }
            Err(err) => { failed.push(json!({"id": id, "name": name, "error": err})); logger::warn("html_template", &format!("缩略图生成失败 {name}: {err}")); }
        }
    }
    ok(json!({"generated": generated, "skipped": skipped, "failed": failed}))
}
pub fn router() -> Router<AppState> { // 注册模板库路由
    Router::new()
        .route("/api/html-templates", get(list)) // 分页列表
        .route("/api/html-templates/screenshots", post(screenshots)) // 批量截图
}
