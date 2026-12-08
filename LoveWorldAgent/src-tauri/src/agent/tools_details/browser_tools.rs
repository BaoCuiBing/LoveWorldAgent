use serde_json::{json, Value}; // 内置浏览器基础工具：名称/参数与 utils/browser.rs 对齐
use crate::agent::tools::{blocking, params, ToolDef}; // 工具定义与同步包装
use crate::utils::browser; // 浏览器管理器
fn mapping(name: &str, value: &Value) -> Value { // 映射工具参数，缺失字段保持原样
    let mut map = serde_json::Map::new();
    let keys: &[&str] = match name {
        "browser_open" | "browser_navigate" => &["url"],
        "browser_click" => &["ref", "double_click", "button"],
        "browser_type" => &["ref", "text", "submit", "slowly"],
        "browser_take_screenshot" => &["filename", "type", "full_page"],
        "browser_evaluate" => &["function"],
        "browser_tabs" => &["action", "index", "url"],
        _ => &[],
    };
    if let Some(entries) = value.as_object() { for (key, item) in entries { map.insert(key.clone(), item.clone()); } }
    for key in keys { if let Some(item) = value.get(*key) { map.insert((*key).to_string(), item.clone()); } }
    Value::Object(map)
}
pub fn build_browser_tools() -> Vec<ToolDef> { // 构造基础浏览器工具集
    let specs: Vec<(&str, &str, Value, f64)> = vec![
        ("browser_open", "在内置无头浏览器打开网址并返回状态；首次使用会自动准备 Chromium 便携版", params(&[("url", "string", "要打开的网址")]), 180.0),
        ("browser_navigate", "导航当前标签页到指定网址", params(&[("url", "string", "目标网址")]), 30.0),
        ("browser_snapshot", "获取当前页面结构化快照与可交互元素 ref；点击/输入前必须先取快照", params(&[]), 25.0),
        ("browser_click", "按快照中的元素 ref 点击", params(&[("ref", "string", "元素 ref"), ("double_click", "boolean", "可选，是否双击"), ("button", "string", "可选，left/right/middle")]), 20.0),
        ("browser_type", "向快照中的输入框 ref 写入文本；submit 为输入后回车", params(&[("ref", "string", "元素 ref"), ("text", "string", "输入文本"), ("submit", "boolean", "可选，输入后回车"), ("slowly", "boolean", "可选，逐字符输入")]), 20.0),
        ("browser_take_screenshot", "截取当前页面并落盘，返回图片绝对路径", params(&[("filename", "string", "可选，文件名"), ("type", "string", "可选，png/jpeg"), ("full_page", "boolean", "可选，整页截图")]), 30.0),
        ("browser_read_text", "读取当前页面的纯文本内容", params(&[]), 20.0),
        ("browser_evaluate", "在当前页面执行一段 JS 函数体并返回结果", params(&[("function", "string", "JS 函数体")]), 25.0),
        ("browser_tabs", "标签页操作：list/new/close/select；new 可带 url，close/select 带 index", params(&[("action", "string", "list/new/close/select"), ("index", "integer", "可选，标签下标"), ("url", "string", "可选，新建标签网址")]), 20.0),
        ("browser_state", "读取内置浏览器状态（运行/标题/地址/标签列表）", params(&[]), 20.0),
    ];
    specs.into_iter().map(|(name, description, parameters, timeout)| { // 逐规格生成工具
        let tool_name = name.to_string();
        ToolDef::new(name, description, parameters, blocking(move |args: String| {
            let value: Value = serde_json::from_str(&args).unwrap_or_else(|_| json!({}));
            let manager = browser::manager();
            let mapped = mapping(&tool_name, &value);
            manager.tool(&tool_name, &mapped, timeout).to_string()
        })).with_group("browser")
    }).collect()
}