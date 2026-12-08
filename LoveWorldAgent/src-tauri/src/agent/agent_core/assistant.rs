use std::collections::BTreeMap; // 主智能体装配：全局提示词 + 模型补丁 + 工具纪律 + 规则/技能/摘要注入 + 子智能体派发工具
use std::path::PathBuf; // 规则目录路径类型
use std::sync::Arc; // 工具处理器跨线程共享所有权
use serde_json::{json, Value}; // JSON 构造与动态值读取
use goose_agent::events::AgentEvent; // 子智能体事件转发的 SSE 事件类型
use rusqlite::Connection; // 主会话数据库连接
use tokio::sync::mpsc::UnboundedSender; // 主会话 SSE 通道
use crate::agent::{agents_repo, chat_prefs, models, rules, skills}; // 智能体仓库/会话偏好/模型/规则/技能
use crate::agent::agent_core::context; // 历史摘要与关键事实注入
use crate::agent::settings::AgentSettings; // 智能体设置入口
use crate::agent::tools::{params, ToolDef, ToolHandler}; // 工具定义、参数与异步处理器
use crate::agent::tools_details::ask_tools::build_ask_tool; // 提问工具构造器
use crate::agent::tools_details::browser_tools::build_browser_tools; // 浏览器工具构造器
use crate::agent::tools_details::pdf_tools::build_pdf_tools; // PDF 文本层读取工具构造器
use crate::agent::tools_details::command_tools::build_command_tools; // 命令工具构造器
use crate::agent::tools_details::common::remember_tool_meta; // 工具元数据旁路写入
use crate::agent::tools_details::file_tools::build_file_tools; // 文件工具构造器
use crate::agent::tools_details::rule_tools::build_rule_tools; // 规则工具构造器
use crate::agent::tools_details::skill_tools::build_skill_tools; // 技能工具构造器
use crate::agent::tools_details::terminal_tools::build_terminal_tools; // 终端工具构造器
use crate::agent::tools_details::todo_tools::build_todo_tool; // 待办工具构造器
use crate::config; // 项目路径与配置读取
pub const TOOL_DISCIPLINE_HEAD: [&str; 4] = [
    "每次写操作后回报文件名与变更摘要，不要重复粘贴全文；收到工具结果先判断是否达成目标，再决定下一步。",
    "通用文件工具（file_list/file_read/file_write/file_delete）只操作项目目录内的文本文件：写前先读，路径用项目相对路径；src-tauri/static/config.json 与 .venv、node_modules、dist、webdist 一律禁止访问；file_delete 仅在用户明确要求删除时调用。",
    "规则只读：系统提示已注入生效规则；需要补充上下文时用 rule_list 了解现状、rule_read 读取正文，不要尝试写入或删除规则。",
    "规则用简洁中文 Markdown：一级标题说明主题，正文用编号条目；一条规则只表达一个约束，避免空话。",
];
pub const DISCIPLINE_SKILL: &str = "技能只读：系统提示已列出启用技能的名称与用途，需要细节时调用 skill_read 读取正文；不要尝试修改技能。";
pub const TOOL_DISCIPLINE_TAIL: [&str; 3] = [
    "执行命令前用一句话说明目的；command_run 返回码非零时如实转述错误，不掩饰也不重复同一条失败命令。",
    "命令被用户拒绝后，不要重试同一条命令，改换思路或向用户提一个精确的问题。",
    "需要让用户看到命令执行过程时用终端工具族：terminal_open 建会话（拿 session_id，同目录会复用）→ terminal_send 发命令（submit 默认 true，返回 wait_reason 与本次新增输出）。terminal_send 已经带回本次输出，不要紧接着调 terminal_read。启动 npm run dev / uvicorn --reload 等长驻开发服务时必须传 background=true，之后用 terminal_read(since) 读增量日志、terminal_list 查存活；普通一次性命令不要关闭终端会话。只要结果时可用 command_run；两者同样受权限白名单约束，被拒后不要重试同一条命令。",
];
pub const DISCIPLINE_BROWSER: &str = "内置浏览器为 Linux 无头 Chromium，无可见窗口：导航用 browser_open/browser_navigate；交互前先 browser_snapshot 取元素 ref，再 browser_click/browser_type；页面结构变化后旧 ref 失效，必须重新 snapshot。需要等待或排障时用 browser_read_text/browser_take_screenshot/browser_evaluate；标签页用 browser_tabs，状态用 browser_state。需要人工登录或验证码时返回截图与说明文本，不要尝试唤起窗口。";
pub const TOOL_LIST_DISCIPLINE: &str = "# 工具清单纪律\n1. 工具（function/MCP，可直接调用）、技能（skill_*，按需读取的说明文档）、子智能体（agent_call 派发）三者不同；用户问\"有哪些工具/能力\"时指可直接调用的工具，不要把技能或子智能体当成工具清单。\n2. 回答工具清单时严格依据下方「当前实际注册的工具清单」与你的工具 schema 逐项枚举，可归类但不得遗漏，也不得编造清单之外的工具。\n3. 清单随对话开关与 MCP 连接动态变化，以本次注入的清单为准。";
pub const DISCIPLINE_ASK: &str = "仅在任务目标、范围或交付形式不明确时才用 ask_user 向用户提问（一次可提多个问题，options 可为空）；能自行判断或已问过的不要重复提问。";
pub const DISCIPLINE_TODO: &str = "多步任务（≥ 3 步）必须用 todo_write 维护本次任务的待办清单：动手前先提交一份全量清单（首条置 in_progress、其余 pending），每完成一步就立即重新提交全量；每次提交都是全量覆盖，status 只能取 pending/in_progress/completed。";
pub const SUBAGENT_DISCIPLINE_CORE: [&str; 6] = [
    "每次写操作后回报文件名与变更摘要，不要重复粘贴全文。",
    "通用文件工具只操作项目目录内的文本文件：写前先读，路径用项目相对路径。",
    "规则只读：需要时用 rule_list 了解现状、rule_read 读取正文，不要尝试写入或删除规则。",
    "规则用简洁中文 Markdown：一级标题说明主题，正文用编号条目。",
    "只使用实际授予你的工具；未出现在工具列表中的能力不要假设可用，禁止调用 agent_list、agent_call、mcp_* 等主智能体工具。",
    "执行命令或终端操作前用一句话说明目的；返回码非零时如实转述错误。",
];
pub const SUBAGENT_DISCIPLINE_SKILL: &str = "技能只读：需要细节时调用 skill_read 读取正文。";
pub const SUBAGENT_DISCIPLINE_BROWSER: &str = "浏览器控制（browser_*）：先 browser_snapshot 取元素 ref 再点击/输入，结构变化后重新 snapshot。";
pub fn resolve_provider(model_name: &str) -> String { // 按模型名解析供应商，空名取首个启用模型
    let llm = config::load_agent_config().get("llm").cloned().unwrap_or(Value::Null);
    let items = models::normalize_llm(&llm);
    for item in &items {
        let config = models::parse_model(item);
        if config.enabled && !config.model.is_empty() && (model_name.is_empty() || config.model == model_name) { return config.provider; }
    }
    models::active_model(&llm).map(|config| config.provider).unwrap_or_default()
}
pub fn build_instructions(provider: &str, ask: bool, todo: bool, browser: bool, has_skills: bool) -> String { // 组装全局纪律提示词
    let mut entries: Vec<&str> = TOOL_DISCIPLINE_HEAD.to_vec();
    if has_skills { entries.push(DISCIPLINE_SKILL); }
    entries.extend(TOOL_DISCIPLINE_TAIL);
    if browser { entries.push(DISCIPLINE_BROWSER); }
    if ask { entries.push(DISCIPLINE_ASK); }
    if todo { entries.push(DISCIPLINE_TODO); }
    let lines = entries.iter().enumerate().map(|(idx, text)| format!("{}. {text}", idx + 1)).collect::<Vec<String>>().join("\n");
    let body = format!("# 工具与写操作纪律\n{lines}");
    let provider = if provider.is_empty() { resolve_provider("") } else { provider.to_string() };
    format!("{}\n\n{body}", agents_repo::global_prompt(&provider))
}
fn shared_instructions(settings: &AgentSettings, session_id: &str) -> String { // 组装项目/规则/技能/历史上下文
    let rule_text = rules::load_rules(&settings.rule_dir);
    let rule_text = if rule_text.is_empty() { "（暂无规则）".to_string() } else { rule_text };
    let rule_index = rules::model_decision_index(&settings.rule_dir);
    let index_text = if rule_index.is_empty() { String::new() } else { format!("\n## 按需读取的规则（按 description 判断是否 rule_read）\n{rule_index}\n") };
    let project_text = config::project_path().map(|path| path.to_string_lossy().to_string()).unwrap_or_else(|| "（尚未选择项目文件夹：file_* 与 command_run 不可用，请提示用户先在顶栏选择项目文件夹）".to_string());
    let context_text = if session_id.is_empty() { String::new() } else { context::inject_text(session_id) };
    let skill_text = if skills::has_enabled(&settings.skill_dir) { format!("\n## 可用技能（仅启用项，正文按需 skill_read）\n{}\n", skills::skill_index_text(&settings.skill_dir)) } else { String::new() };
    format!("\n## 当前项目目录（file_* 与 command_run 的根目录）\n{project_text}\n\n## 规则（必须遵守）\n{rule_text}\n{index_text}{skill_text}{context_text}")
}
fn family_of(name: &str) -> &'static str { // 按工具名前缀归类
    for (prefix, label) in [("browser_", "浏览器"), ("file_", "文件"), ("rule_", "规则"), ("skill_", "技能"), ("terminal_", "终端"), ("command_", "命令"), ("agent_", "子智能体"), ("mcp_", "MCP")] {
        if name.starts_with(prefix) { return label; }
    }
    if name == "ask_user" || name == "todo_write" { "交互" } else { "其他" }
}
pub fn tool_catalog_text(tools: &[ToolDef], mcp_catalog: &BTreeMap<String, Vec<String>>) -> String { // 生成实际注册工具清单
    let mut grouped: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for tool in tools { grouped.entry(family_of(&tool.name)).or_default().push(tool.name.clone()); }
    let mut lines = vec!["\n## 当前实际注册的工具清单（回答\"有哪些工具\"时据此逐项枚举）".to_string(), format!("内置工具（{}）：", tools.len())];
    for (label, items) in &grouped { lines.push(format!("- {label}：{}", items.join(", "))); }
    if !mcp_catalog.is_empty() {
        let total: usize = mcp_catalog.values().map(Vec::len).sum();
        lines.push(format!("MCP 工具（{total}，调用名为 mcp_<服务>__<工具>）："));
        for (server, items) in mcp_catalog { if !items.is_empty() { lines.push(format!("- {server}（{}）：{}", items.len(), items.join(", "))); } }
    }
    format!("{}\n", lines.join("\n"))
}
pub fn document_discipline() -> &'static str { // 文档处理纪律
    "\n## 文档处理纪律（必须遵守）\n- 题目 PDF 用 pdf_read 读取；若返回 textLayerMissing=true（无文本层），直接按套说明.md与素材结构作答，禁止反复 OCR/渲染页面。\n- 命令只用于构建、测试与系统操作，不得作为 Office 文件的读写通道。\n- 图片与二进制文件优先用 file_* 与预览接口查看，不做不可逆转换。"
}
pub fn base_tools(settings: &AgentSettings, browser: bool) -> Vec<ToolDef> { // 装配主智能体基础工具集
    let root = config::project_path();
    let mut tools = build_rule_tools(settings.rule_dir.clone());
    tools.extend(build_skill_tools(settings.skill_dir.clone()));
    tools.extend(build_file_tools(root.clone()));
    tools.extend(build_pdf_tools(root.clone()));
    tools.extend(build_command_tools(root.clone(), settings.command_timeout_seconds));
    tools.extend(build_terminal_tools(root, settings.command_timeout_seconds));
    if browser { tools.extend(build_browser_tools()); }
    tools
}
pub fn agent_instructions(agent_def: &Value, has_skills: bool) -> String { // 生成子智能体角色提示词
    let name = agent_def.get("name").and_then(Value::as_str).unwrap_or_default();
    let body = agent_def.get("body").and_then(Value::as_str).unwrap_or_default().trim();
    let wanted: Vec<String> = agent_def.get("tools").and_then(Value::as_array).map(|items| items.iter().map(|item| crate::state::json_str(Some(item)).trim().to_lowercase()).collect()).unwrap_or_default();
    let allows = |key: &str| wanted.is_empty() || wanted.iter().any(|item| item == key);
    let mut entries: Vec<&str> = SUBAGENT_DISCIPLINE_CORE.to_vec();
    if has_skills && allows("skill") { entries.push(SUBAGENT_DISCIPLINE_SKILL); }
    if allows("browser") && crate::utils::browser::enabled() { entries.push(SUBAGENT_DISCIPLINE_BROWSER); }
    let lines = entries.iter().enumerate().map(|(idx, text)| format!("{}. {text}", idx + 1)).collect::<Vec<String>>().join("\n");
    let discipline = format!("# 工具与写操作纪律\n{lines}");
    format!("你是运行在 LoveWorldAgent（Linux Web 服务）的子智能体（自定义智能体）：能独立完成自己范围内的任务，但主要由主智能体 Agent 调用；调用方只给一段任务描述，请直接产出结果，不要把问题抛回给调用方。\n\n你是「{name}」。{body}\n\n{discipline}\n\n纪律：只操作任务范围内的文件；不编造不存在的规则或技能；不确定时先读取再行动。")
}
pub fn agent_tools(settings: &AgentSettings, agent_def: &Value) -> Vec<ToolDef> { // 按子智能体白名单裁剪工具
    let wanted: Vec<String> = agent_def.get("tools").and_then(Value::as_array).map(|items| items.iter().map(|item| crate::state::json_str(Some(item)).trim().to_lowercase()).collect()).unwrap_or_default();
    if wanted.is_empty() { return base_tools(settings, crate::utils::browser::enabled()); }
    let root = config::project_path();
    let mut tools: Vec<ToolDef> = Vec::new();
    if wanted.iter().any(|item| item == "rule") { tools.extend(build_rule_tools(settings.rule_dir.clone())); }
    if wanted.iter().any(|item| item == "skill") { tools.extend(build_skill_tools(settings.skill_dir.clone())); }
    if wanted.iter().any(|item| item == "file") { tools.extend(build_file_tools(root.clone())); tools.extend(build_pdf_tools(root.clone())); }
    if wanted.iter().any(|item| item == "command") {
        tools.extend(build_command_tools(root.clone(), settings.command_timeout_seconds));
        tools.extend(build_terminal_tools(root.clone(), settings.command_timeout_seconds));
    }
    if wanted.iter().any(|item| item == "browser") && crate::utils::browser::enabled() { tools.extend(build_browser_tools()); }
    tools
}
#[derive(Clone)] // 主会话桥接上下文可克隆
pub struct ParentContext { // 主会话桥接：子智能体事件写回主会话
    pub db: Arc<parking_lot::Mutex<Connection>>,
    pub session_id: String,
    pub tx: UnboundedSender<AgentEvent>,
}
#[derive(Clone)] // 子智能体运行描述可克隆
pub struct SubagentRun {
    pub parent: ParentContext,
    pub call_id: String,
    pub agent_id: String,
    pub agent_name: String,
}
pub fn build_subagent_tools(settings: &AgentSettings, provider: &str, parent: &ParentContext) -> Vec<ToolDef> { // 构造 agent_list 与 agent_call 派发工具
    let list = ToolDef::new("agent_list", "列出可调用的自定义子智能体（id/name/when）；停用或不可派发的不在列表中", params(&[]), {
        crate::agent::tools::blocking(|_args: String| {
            let items: Vec<Value> = agents_repo::list_agents().into_iter().filter(|item| item.get("enabled").and_then(Value::as_bool).unwrap_or(false) && item.get("callable").and_then(Value::as_bool).unwrap_or(false)).map(|item| json!({"id": item.get("id").cloned().unwrap_or(Value::Null), "name": item.get("name").cloned().unwrap_or(Value::Null), "when": item.get("when").cloned().unwrap_or(Value::Null)})).collect();
            if items.is_empty() { return "（当前没有可调用的子智能体）".to_string(); }
            serde_json::to_string(&items).unwrap_or_else(|_| "（当前没有可调用的子智能体）".to_string())
        })
    });
    let settings = settings.clone();
    let provider = provider.to_string();
    let parent = parent.clone();
    let call: ToolHandler = Arc::new(move |args: String| {
        let settings = settings.clone();
        let provider = provider.clone();
        let parent = parent.clone();
        Box::pin(async move {
            let value: Value = serde_json::from_str(&args).unwrap_or_else(|_| json!({}));
            let agent_id = value.get("agent_id").and_then(Value::as_str).unwrap_or_default().to_string();
            let task = value.get("task").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            let Some(agent_def) = agents_repo::load_agent(&agent_id) else { return format!("调用失败：子智能体不存在、已停用或不可派发: {agent_id}"); };
            if !agent_def.get("callable").and_then(Value::as_bool).unwrap_or(false) { return format!("调用失败：子智能体不存在、已停用或不可派发: {agent_id}"); }
            if task.is_empty() { return "调用失败：任务描述不能为空".to_string(); }
            let name = agent_def.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
            let tools = agent_tools(&settings, &agent_def);
            let instructions = agent_instructions(&agent_def, skills::has_enabled(&settings.skill_dir));
            let call_id = format!("agent_{}", uuid::Uuid::new_v4().simple());
            let run = SubagentRun { parent: parent.clone(), call_id: call_id.clone(), agent_id: agent_id.clone(), agent_name: name.clone() };
            let begin = std::time::Instant::now();
            let result = crate::agent::agent_core::state_machine::run_task(&settings, &provider, &instructions, tools, &task, settings.max_turns, Some(run)).await;
            let (ok, summary) = match &result { Ok(text) => (true, crate::state::truncate_chars(text, 400)), Err(err) => (false, crate::state::truncate_chars(err, 400)) };
            remember_tool_meta("agent_call", json!({"callId": call_id, "agentId": agent_id, "agentName": name, "task": task, "ok": ok, "summary": summary, "error": if ok { String::new() } else { summary.clone() }, "durationMs": begin.elapsed().as_millis() as i64}));
            match result {
                Ok(text) => if text.trim().is_empty() { "（子智能体没有返回内容）".to_string() } else { text.trim().to_string() },
                Err(err) => format!("调用失败：{err}"),
            }
        })
    });
    let call = ToolDef::new("agent_call", "把一段任务派发给指定子智能体并返回其最终答复；agent_id 取自 agent_list", params(&[("agent_id", "string", "子智能体 id"), ("task", "string", "任务描述")]), call);
    vec![list, call]
}
pub fn build_tools(settings: &AgentSettings, agent_def: Option<&Value>, switches: &Value, mcp_defs: Vec<ToolDef>, parent: &ParentContext) -> Vec<ToolDef> { // 统一工具装配入口
    if let Some(agent_def) = agent_def { return agent_tools(settings, agent_def); }
    let provider = resolve_provider("");
    let browser = crate::utils::browser::enabled();
    let mut tools = base_tools(settings, browser);
    tools.extend(build_subagent_tools(settings, &provider, parent));
    if switches.get("ask").and_then(Value::as_bool).unwrap_or(true) { tools.extend(build_ask_tool(true)); }
    if switches.get("todo").and_then(Value::as_bool).unwrap_or(true) { tools.extend(build_todo_tool(true)); }
    tools.extend(mcp_defs);
    tools
}
pub fn build_system_prompt(settings: &AgentSettings, agent_def: Option<&Value>, tools: &[ToolDef], mcp_catalog: &BTreeMap<String, Vec<String>>, provider: &str, session_id: &str) -> String { // 组装最终系统提示词
    let has_skills = skills::has_enabled(&settings.skill_dir);
    if let Some(agent_def) = agent_def { return format!("{}{}{}", agent_instructions(agent_def, has_skills), document_discipline(), shared_instructions(settings, session_id)); }
    let switches = chat_prefs::flags();
    let browser = crate::utils::browser::enabled();
    let instructions = build_instructions(provider, switches.get("ask").and_then(Value::as_bool).unwrap_or(true), switches.get("todo").and_then(Value::as_bool).unwrap_or(true), browser, has_skills);
    format!("{instructions}\n\n{TOOL_LIST_DISCIPLINE}{}{}{}", tool_catalog_text(tools, mcp_catalog), document_discipline(), shared_instructions(settings, session_id))
}
pub fn build_base_system_prompt(settings: &AgentSettings, agent_def: Option<&Value>, tools: &[ToolDef], mcp_catalog: &BTreeMap<String, Vec<String>>, provider: &str) -> String { // 构建不含会话动态摘要的基础提示词
    build_system_prompt(settings, agent_def, tools, mcp_catalog, provider, "")
}
pub fn rule_dir(settings: &AgentSettings) -> PathBuf { settings.rule_dir.clone() } // 暴露规则目录