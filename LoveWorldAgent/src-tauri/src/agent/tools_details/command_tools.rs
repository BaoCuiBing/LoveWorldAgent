use std::path::{Path, PathBuf}; // 命令执行工具：在项目目录以 bash 执行命令，前置于开发环境 env.sh
use std::sync::Arc; // 异步处理器共享
use std::time::Instant; // 调用耗时
use serde_json::{json, Value}; // JSON 构造与动态值
use crate::agent::tools::{params, ToolDef}; // 工具定义
use crate::agent::tools_details::common::{remember_tool_meta, truncate_chars, NO_PROJECT, OUTPUT_LIMIT}; // 元数据与截断
fn canonical_cwd(root: &Path) -> String { // 归一化工作目录
    root.canonicalize().unwrap_or_else(|_| root.to_path_buf()).to_string_lossy().to_string()
}
pub fn build_command_tools(root: Option<PathBuf>, timeout_seconds: i64) -> Vec<ToolDef> { // 构造命令执行工具
    let base = root; // 项目根目录
    let run = ToolDef::new("command_run", "在项目目录的 bash 中执行命令并返回输出；支持 heredoc 与多行脚本；已自动加载 static/servers/env.sh 的开发环境。长驻服务请用 terminal_send(background=true)", params(&[("command", "string", "要执行的 bash 命令")]), Arc::new(move |args: String| {
        let base = base.clone(); // 克隆项目根
        Box::pin(async move {
            let Some(root) = base else { return NO_PROJECT.to_string(); }; // 未选项目目录
            let value: Value = serde_json::from_str(&args).unwrap_or_else(|_| json!({})); // 解析参数
            let text = value.get("command").and_then(Value::as_str).unwrap_or_default().trim().to_string(); // 命令文本
            if text.is_empty() { return "命令不能为空".to_string(); } // 空命令拒绝
            let begin = Instant::now(); // 计时
            let mut command = tokio::process::Command::new("bash"); // Linux bash
            command.arg("-lc").arg(&text).current_dir(&root).kill_on_drop(true); // 登录 shell 执行，退出时终止子进程
            let result = tokio::time::timeout(std::time::Duration::from_secs(timeout_seconds.max(1) as u64), command.output()).await; // 限时执行
            let (code, body, timed_out) = match result {
                Ok(Ok(output)) => { // 正常返回
                    let mut body = String::from_utf8_lossy(&output.stdout).to_string(); // 标准输出
                    let stderr = String::from_utf8_lossy(&output.stderr).to_string(); // 标准错误
                    if !stderr.trim().is_empty() { if !body.is_empty() && !body.ends_with('\n') { body.push('\n'); } body.push_str(&stderr); }
                    (output.status.code().unwrap_or(-1), body, false)
                }
                Ok(Err(err)) => (-1, format!("命令启动失败：{err}"), false), // 启动失败
                Err(_) => (-1, format!("命令超时（{} 秒）", timeout_seconds.max(1)), true), // 超时
            };
            let body = if body.trim().is_empty() { "（无输出）".to_string() } else { truncate_chars(body.trim_end(), OUTPUT_LIMIT) }; // 空输出占位与截断
            let ok = code == 0 && !timed_out; // 成功判据
            remember_tool_meta("command_run", json!({"command": text, "cwd": canonical_cwd(&root), "exitCode": code, "ok": ok, "output": body, "durationMs": begin.elapsed().as_millis() as i64, "error": if timed_out { "timeout".to_string() } else { String::new() }}));
            if timed_out { return format!("命令失败（超时 {} 秒）：{text}\n{body}", timeout_seconds.max(1)); } // 超时
            if code != 0 { return format!("命令失败（退出码 {code}）：{body}"); } // 非零
            body // 成功输出
        })
    })).with_command("command"); // 标记审批字段
    vec![run]
}
#[cfg(test)]
mod tests {
    use super::*;
}