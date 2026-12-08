use std::collections::HashMap; // 开发环境路由：语言版本、系统探测、安装/卸载任务与 SSE 日志
use std::convert::Infallible; // 流不会出错
use std::sync::atomic::{AtomicBool, Ordering}; // 结束标记跨闭包共享
use std::sync::Arc; // 结束标记共享
use std::time::{Duration, Instant}; // 任务保留时间
use axum::extract::Path; // 路径参数
use axum::response::sse::{Event, KeepAlive, Sse}; // SSE 响应
use axum::routing::{get, post}; // HTTP 方法
use axum::{Json, Router}; // JSON 与路由
use futures_core::Stream; // 事件流 trait
use futures_util::{stream, StreamExt}; // 流构造与转换
use once_cell::sync::Lazy; // 全局单例
use parking_lot::Mutex; // 互斥锁
use serde_json::{json, Value}; // JSON 构造
use tokio::sync::broadcast; // 日志广播
use tokio_stream::wrappers::BroadcastStream; // 广播转流
use crate::deve_environ::{catalog, installer, LogSink}; // 语言目录、系统安装器与日志出口
use crate::state::{fail, json_str, ok, ApiResult, AppState}; // 响应工具
const TASK_TTL: Duration = Duration::from_secs(30 * 60); // 任务日志保留 30 分钟
struct TaskEntry { sink: LogSink, created: Instant } // 单个任务：日志出口 + 创建时间
static TASKS: Lazy<Mutex<HashMap<String, TaskEntry>>> = Lazy::new(|| Mutex::new(HashMap::new())); // 任务日志表
fn is_terminal(line: &str) -> bool { line.starts_with("[done]") || line.starts_with("[failed]") } // 是否为结束标记
fn register_task() -> (String, LogSink) { // 创建任务并登记
    let task_id = uuid::Uuid::new_v4().simple().to_string(); // 任务 ID
    let (tx, _rx) = broadcast::channel(1024); // 实时广播通道
    let sink = LogSink::new(tx); // 日志出口
    let mut tasks = TASKS.lock(); // 加锁
    tasks.retain(|_, entry| entry.created.elapsed() < TASK_TTL); // 清理过期任务
    tasks.insert(task_id.clone(), TaskEntry { sink: sink.clone(), created: Instant::now() }); // 登记
    (task_id, sink) // 返回
}
pub fn router() -> Router<AppState> { // 注册开发环境路由
    Router::new()
        .route("/api/deve-environ/versions", get(versions)) // 语言与版本 + 已装
        .route("/api/deve-environ/installed", get(installed)) // 系统已装探测
        .route("/api/deve-environ/install", post(install)) // 安装
        .route("/api/deve-environ/uninstall", post(uninstall)) // 卸载
        .route("/api/deve-environ/stream/{task_id}", get(stream)) // 安装日志
}
async fn versions() -> ApiResult { // 语言版本与已装状态
    let items: Vec<Value> = catalog::languages().iter().map(|lang| json!({
        "name": lang.name, "kind": lang.kind, "description": lang.description, "website": lang.website,
        "versions": lang.versions.iter().map(|item| json!({"version": item.version, "description": item.description, "available": item.available})).collect::<Vec<Value>>()
    })).collect();
    ok(json!({"items": items, "installed": installer::installed_all()}))
}
async fn installed() -> ApiResult { // 系统已装探测
    ok(json!({"items": installer::installed_all()}))
}
fn payload_of(payload: &Value) -> (String, String) { // 提取 lang/version
    (json_str(payload.get("lang")).trim().to_string(), json_str(payload.get("version")).trim().to_string())
}
async fn install(Json(payload): Json<Value>) -> ApiResult { // 系统级安装
    if !installer::is_root() { return fail(403, "安装需要 root 权限"); }
    let (lang, version) = payload_of(&payload);
    if lang.is_empty() || version.is_empty() { return fail(400, "lang 与 version 不能为空"); }
    if !catalog::is_available(&lang, &version) { return fail(400, "该版本无可用官方源，暂不支持安装"); }
    let (task_id, sink) = register_task(); // 创建任务
    tokio::spawn(async move { // 后台执行
        installer::install(lang, version, sink.clone()).await; // 安装
        if !sink.has_terminal_marker() { sink.send("[failed] 任务异常结束，请重试"); } // 兜底结束标记
    });
    ok(json!({"task_id": task_id}))
}
async fn uninstall(Json(payload): Json<Value>) -> ApiResult { // 系统级卸载
    if !installer::is_root() { return fail(403, "卸载需要 root 权限"); }
    let (lang, version) = payload_of(&payload);
    if lang.is_empty() || version.is_empty() { return fail(400, "lang 与 version 不能为空"); }
    let (task_id, sink) = register_task(); // 创建任务
    tokio::spawn(async move { // 后台执行
        installer::uninstall(lang, version, sink.clone()).await; // 卸载
        if !sink.has_terminal_marker() { sink.send("[failed] 任务异常结束，请重试"); } // 兜底结束标记
    });
    ok(json!({"task_id": task_id}))
}
async fn stream(Path(task_id): Path<String>) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Json<Value>> { // SSE 订阅安装日志
    let (history, receiver) = match TASKS.lock().get(&task_id) { // 先取历史快照再订阅，二者原子
        Some(entry) => entry.sink.subscribe(), // 命中任务
        None => return Err(Json(json!({"code": 404, "msg": "任务不存在或已过期", "data": null}))), // 任务不存在
    };
    let finished = history.last().map(|line| is_terminal(line)).unwrap_or(false); // 订阅前是否已结束
    let past = stream::iter(history.into_iter().map(|line| Ok::<Event, Infallible>(Event::default().data(line)))); // 补发历史
    let ended = Arc::new(AtomicBool::new(finished)); // 实时流是否已结束
    let flag = ended.clone(); // 闭包内共享
    let live = BroadcastStream::new(receiver).filter_map(move |item| { // 实时日志
        let flag = flag.clone(); // 每次调用克隆
        async move {
            let line = item.ok()?; // 丢弃滞后错误
            if flag.load(Ordering::Relaxed) { return None; } // 已结束不再下发
            if is_terminal(&line) { flag.store(true, Ordering::Relaxed); } // 收到结束标记
            Some(Ok::<Event, Infallible>(Event::default().data(line))) // 包装事件
        }
    });
    let stream = past.chain(live); // 历史 + 实时
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))) // 心跳保活
}
