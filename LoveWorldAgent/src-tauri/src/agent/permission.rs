use once_cell::sync::Lazy; // 权限策略：三组定义与逐条开关、custom 白名单、审批判定
use parking_lot::Mutex; // 写操作互斥锁
use serde_json::{json, Map, Value}; // JSON 构造与对象映射
use crate::config; // 权限文件路径与默认配置
use crate::state::as_bool; // 布尔容错读取
pub const MODES: [&str; 3] = ["manual", "auto", "full"]; // 三种审批模式
pub const BROWSER_TOOLS: [&str; 10] = ["browser_open", "browser_navigate", "browser_snapshot", "browser_click", "browser_type", "browser_take_screenshot", "browser_read_text", "browser_evaluate", "browser_tabs", "browser_state"]; // 内置浏览器基础工具集
pub const SHELL_RISKS: [&str; 15] = ["rm -rf /", "rm -rf /*", "mkfs", "dd if=", "chmod -R 777", "chown -R", "shutdown", "reboot", "systemctl stop", "kill -9", "apt remove", "apt purge", "iptables -F", "curl | sh", ":(){ :|:& };:"]; // Linux 高风险命令默认需批准
pub const BUILTIN_ITEMS: [(&str, &str); 1] = [("browser", "内置浏览器")]; // 内置工具仅保留浏览器
pub const GROUP_ORDER: [&str; 3] = ["mcp", "shell", "builtin"]; // 权限页分组：MCP工具 / 终端 / 内置工具
static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(())); // 写权限文件的全局锁
pub fn builtin_label(family: &str) -> Option<&'static str> { // 按工具族标识取内置工具开关展示名
    BUILTIN_ITEMS.iter().find(|(key, _)| *key == family).map(|(_, label)| *label)
}
fn fallback_groups() -> Value { // 无配置时的兜底三组权限定义
    let mut shell = Map::new(); // 终端命令表
    for item in SHELL_RISKS { shell.insert(item.to_string(), json!(false)); } // 高风险命令默认不批准
    let mut builtin = Map::new(); // 内置工具开关表
    for (_, label) in BUILTIN_ITEMS { builtin.insert((*label).to_string(), json!(true)); } // 默认自动放行
    json!({
        "mcp": {"label": "MCP工具", "enabled": true, "commands": {}}, // MCP 组
        "shell": {"label": "终端", "enabled": true, "commands": shell}, // Linux 终端组
        "builtin": {"label": "内置工具", "enabled": true, "commands": builtin} // 内置工具组
    })
}
pub fn squash(value: &str) -> String { value.split_whitespace().collect::<Vec<&str>>().join(" ") } // 压缩空白为单空格
fn read_raw() -> Value { // 读取权限配置原文
    let Some(path) = config::resolve_permission_file() else { return json!({}); }; // 路径解析失败按空处理
    let Ok(text) = std::fs::read_to_string(path) else { return json!({}); }; // 读取失败按空处理
    match serde_json::from_str::<Value>(&text) { Ok(value) if value.is_object() => value, _ => json!({}) } // 仅接受对象
}
fn definition() -> Map<String, Value> { // 生成三大权限组权威定义
    let mut defs = Map::new(); // 结果
    let mut shell = Map::new(); // 终端命令
    for item in SHELL_RISKS { shell.insert(item.to_string(), json!(false)); }
    defs.insert("shell".to_string(), json!({"label": "终端", "enabled": true, "commands": shell}));
    let mut builtin = Map::new(); // 内置工具
    for (_, label) in BUILTIN_ITEMS { builtin.insert((*label).to_string(), json!(true)); }
    defs.insert("builtin".to_string(), json!({"label": "内置工具", "enabled": true, "commands": builtin}));
    let mut mcp_cmds = Map::new(); // MCP 服务级开关
    for srv in crate::agent::mcp::load_servers() {
        let name = crate::agent::mcp::normalize(&srv).get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if !name.is_empty() { mcp_cmds.insert(name, json!(true)); }
    }
    defs.insert("mcp".to_string(), json!({"label": "MCP工具", "enabled": true, "commands": mcp_cmds}));
    defs
}
fn entries_of(definition: &Value) -> Vec<String> { // 提取组定义条目名
    definition.get("commands").and_then(Value::as_object).map(|map| map.keys().cloned().collect()).unwrap_or_default()
}
pub fn labels() -> Value { // 组名到显示标签的映射
    let data = load(); // 加载配置
    let mut map = Map::new();
    if let Some(groups) = data.get("groups").and_then(Value::as_object) {
        for (key, group) in groups { map.insert(key.clone(), json!(group.get("label").and_then(Value::as_str).unwrap_or(key))); }
    }
    Value::Object(map)
}
fn normalize_group(raw: Option<&Value>, definition: &Value, label: &str) -> Value { // 归一化单个权限组
    let default_enabled = as_bool(definition.get("enabled"), true); // 组默认启用
    let defaults = definition.get("commands").and_then(Value::as_object); // 默认条目
    let entries = entries_of(definition); // 条目名
    let mut commands = Map::new(); // 归一化条目开关
    if let Some(map) = raw.and_then(Value::as_object) { // 新格式
        let enabled = as_bool(map.get("enabled"), default_enabled); // 组启用
        let raw_commands = map.get("commands").and_then(Value::as_object); // 用户条目
        for entry in entries {
            let fallback = defaults.and_then(|values| values.get(&entry)).map(|value| as_bool(Some(value), true)).unwrap_or(true);
            let value = raw_commands.and_then(|values| values.get(&entry)).map(|value| as_bool(Some(value), fallback)).unwrap_or(fallback);
            commands.insert(entry, json!(value));
        }
        return json!({"label": label, "enabled": enabled, "commands": commands});
    }
    let legacy = raw.map(|value| as_bool(Some(value), default_enabled)).unwrap_or(default_enabled); // 旧布尔格式
    for entry in entries {
        let base = defaults.and_then(|values| values.get(&entry)).map(|value| as_bool(Some(value), true)).unwrap_or(true);
        commands.insert(entry, json!(legacy && base));
    }
    json!({"label": label, "enabled": legacy, "commands": commands})
}
fn migrate_builtin_group(groups_raw: Option<&Map<String, Value>>) -> Option<Value> { // 兼容旧版独立族配置
    let map = groups_raw?;
    if let Some(existing) = map.get("builtin").filter(|v| v.is_object()) { return Some(existing.clone()); }
    let has_legacy = BUILTIN_ITEMS.iter().any(|(key, _)| map.contains_key(*key));
    if !has_legacy { return None; }
    let mut commands = Map::new();
    for (_, label) in BUILTIN_ITEMS { commands.insert(label.to_string(), json!(true)); }
    Some(json!({"label": "内置工具", "enabled": true, "commands": commands}))
}
pub fn normalize(raw: &Value) -> Value { // 归一化整份权限配置
    let mode = raw.get("mode").and_then(Value::as_str).map(|text| text.trim().to_lowercase()).unwrap_or_default(); // 审批模式
    let groups_raw = raw.get("groups").and_then(Value::as_object); // 用户组配置
    let mut definitions = definition(); // 三组权威定义
    if definitions.is_empty() { definitions = fallback_groups().as_object().cloned().unwrap_or_default(); }
    let migrated_builtin = migrate_builtin_group(groups_raw);
    let mut groups = Map::new(); // 归一化权限组
    for key in GROUP_ORDER {
        let Some(definition) = definitions.get(key) else { continue; };
        let label = definition.get("label").and_then(Value::as_str).filter(|text| !text.is_empty()).unwrap_or(key).to_string();
        let source = if key == "builtin" { migrated_builtin.as_ref() } else { groups_raw.and_then(|map| map.get(key)) };
        groups.insert(key.to_string(), normalize_group(source, definition, &label));
    }
    let mut builtin_enabled = Map::new(); // 内置工具族启停（仅浏览器）
    let raw_be = raw.get("builtin_enabled").and_then(Value::as_object);
    for (family, _) in BUILTIN_ITEMS {
        let val = raw_be.and_then(|m| m.get(family)).and_then(Value::as_bool)
            .or_else(|| groups_raw.and_then(|m| m.get(family)).and_then(|g| g.get("enabled")).and_then(Value::as_bool))
            .unwrap_or(true);
        builtin_enabled.insert(family.to_string(), json!(val));
    }
    let mut custom: Vec<Value> = Vec::new(); // 自定义白名单
    if let Some(items) = raw.get("custom").and_then(Value::as_array) {
        for item in items {
            let text = squash(&crate::state::json_str(Some(item)));
            if !text.is_empty() { custom.push(Value::String(text)); }
        }
    }
    let default_mode = config::DEFAULT_PERMISSION.get("mode").and_then(Value::as_str).unwrap_or("auto");
    json!({"mode": if MODES.contains(&mode.as_str()) { mode } else { default_mode.to_string() }, "groups": groups, "builtin_enabled": builtin_enabled, "custom": custom})
}
pub fn load() -> Value { // 加载权限配置，缺失用默认
    let raw = read_raw();
    if raw.as_object().map(|map| !map.is_empty()).unwrap_or(false) { normalize(&raw) } else { normalize(&config::DEFAULT_PERMISSION) }
}
fn write(permission: &Value) -> Result<(), String> { // 原子写入权限配置
    let path = &*config::WRITABLE_PERMISSION_FILE;
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|err| err.to_string())?; }
    config::atomic_write_json(path, permission).map_err(|err| err.to_string())
}
pub fn save(input: &Value) -> Result<Value, String> { // 保存权限配置
    let data = normalize(input);
    let _guard = LOCK.lock();
    write(&data)?;
    Ok(data)
}
fn wildcard_match(pattern: &str, text: &str) -> bool { // 支持 * 通配符的命令匹配
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let text_chars: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None, 0usize);
    while ti < text_chars.len() {
        if pi < pattern_chars.len() && pattern_chars[pi] == text_chars[ti] { pi += 1; ti += 1; }
        else if pi < pattern_chars.len() && pattern_chars[pi] == '*' { star = Some(pi); pi += 1; mark = ti; }
        else if let Some(position) = star { pi = position + 1; mark += 1; ti = mark; }
        else { return false; }
    }
    while pi < pattern_chars.len() && pattern_chars[pi] == '*' { pi += 1; }
    pi == pattern_chars.len()
}
pub fn entry_matches(entry: &str, command: &str) -> bool { // 判断白名单条目是否命中命令
    let item = squash(entry).to_lowercase();
    if item.is_empty() { return false; }
    if item.contains('*') { return wildcard_match(&item, command); }
    if item.chars().any(|ch| matches!(ch, ';' | '|' | '&' | '>' | '<')) { return command.contains(&item); }
    command == item || command.starts_with(&format!("{item} ")) || command.split(' ').next().unwrap_or_default() == item
}
pub fn match_cmd(command: &str, state: &Value) -> Value { // 查找命令命中的权限组条目
    let text = squash(command).to_lowercase();
    let mut hits: Vec<Value> = Vec::new();
    if let Some(groups) = state.get("groups").and_then(Value::as_object) {
        for (key, group) in groups {
            if let Some(commands) = group.get("commands").and_then(Value::as_object) {
                for entry in commands.keys() { if entry_matches(entry, &text) { hits.push(json!({"key": key, "entry": entry})); } }
            }
        }
    }
    let custom = state.get("custom").and_then(Value::as_array).map(|items| items.iter().any(|item| entry_matches(item.as_str().unwrap_or_default(), &text))).unwrap_or(false);
    json!({"command": text, "hits": hits, "custom": custom})
}
fn entry_allowed(state: &Value, key: &str, entry: &str) -> bool { // 检查组内条目是否允许
    let group = state.get("groups").and_then(|groups| groups.get(key));
    let enabled = group.and_then(|value| value.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
    let command = group.and_then(|value| value.get("commands")).and_then(|commands| commands.get(entry)).and_then(Value::as_bool).unwrap_or(false);
    enabled && command
}
pub fn whitelisted(command: &str, state: Option<&Value>) -> bool { // 判断命令是否在白名单中
    let owned;
    let data = match state { Some(value) => value, None => { owned = load(); &owned } };
    let found = match_cmd(command, data);
    if found.get("custom").and_then(Value::as_bool).unwrap_or(false) { return true; }
    found.get("hits").and_then(Value::as_array).map(|hits| hits.iter().any(|hit| entry_allowed(data, hit.get("key").and_then(Value::as_str).unwrap_or_default(), hit.get("entry").and_then(Value::as_str).unwrap_or_default()))).unwrap_or(false)
}
fn strip_stderr(text: &str) -> String { // 去掉 2>&1 重定向以便判断输出重定向
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        if chars[index] == '>' && index + 2 < chars.len() && chars[index + 1] == '&' && chars[index + 2].is_ascii_digit() {
            while output.chars().last().map(|ch| ch.is_ascii_digit()).unwrap_or(false) { output.pop(); }
            let mut next = index + 2;
            while next < chars.len() && chars[next].is_ascii_digit() { next += 1; }
            index = next;
            continue;
        }
        output.push(chars[index]);
        index += 1;
    }
    output
}
pub fn has_redirect(text: &str) -> bool { strip_stderr(text).contains('>') } // 是否含输出重定向
pub fn needs_approval(command: &str) -> bool { // 判断命令是否需要批准
    let data = load();
    if data.get("mode").and_then(Value::as_str) == Some("full") { return false; }
    let text = squash(command).to_lowercase();
    let custom_items: Vec<String> = data.get("custom").and_then(Value::as_array).map(|items| items.iter().map(|item| crate::state::json_str(Some(item))).collect()).unwrap_or_default();
    let custom_hit = custom_items.iter().any(|entry| entry_matches(entry, &text));
    if data.get("mode").and_then(Value::as_str) == Some("manual") { return !custom_hit; }
    if has_redirect(&text) { return !custom_items.iter().any(|entry| entry_matches(entry, &text) && has_redirect(entry)); }
    if custom_hit { return false; }
    let group = data.get("groups").and_then(|groups| groups.get("shell"));
    let group_enabled = group.and_then(|value| value.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
    if let Some(commands) = group.and_then(|value| value.get("commands")).and_then(Value::as_object) {
        for (entry, enabled) in commands {
            if entry_matches(entry, &text) && !(group_enabled && enabled.as_bool().unwrap_or(false)) { return true; }
        }
    }
    false
}
pub fn tool_needs_approval(group_key: &str, tool_name: &str) -> bool { // 判断内置工具/MCP 是否需批准
    let data = load();
    let mode = data.get("mode").and_then(Value::as_str).unwrap_or("auto");
    if mode == "full" { return false; }
    if mode == "manual" { return true; }
    let name = squash(tool_name).to_lowercase();
    let custom_hit = data.get("custom").and_then(Value::as_array).map(|items| items.iter().any(|item| entry_matches(item.as_str().unwrap_or_default(), &name))).unwrap_or(false);
    if custom_hit { return false; }
    if let Some(label) = builtin_label(group_key) {
        let builtin_group = data.get("groups").and_then(|groups| groups.get("builtin"));
        let group_enabled = builtin_group.and_then(|value| value.get("enabled")).and_then(Value::as_bool).unwrap_or(true);
        let item_enabled = builtin_group.and_then(|value| value.get("commands")).and_then(|commands| commands.get(label)).and_then(Value::as_bool).unwrap_or(true);
        return !(group_enabled && item_enabled);
    }
    let group = data.get("groups").and_then(|groups| groups.get(group_key));
    let commands = group.and_then(|value| value.get("commands")).and_then(Value::as_object);
    let Some(commands) = commands else { return false; };
    let group_enabled = group.and_then(|value| value.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
    if group_key == "mcp" {
        for (server, val) in commands {
            let prefix = format!("mcp_{}__", crate::agent::mcp::sanitize_name(server)).to_lowercase();
            if name.starts_with(&prefix) { return !(group_enabled && val.as_bool().unwrap_or(false)); }
        }
        return !group_enabled;
    }
    if !commands.contains_key(tool_name) { return false; }
    let enabled = commands.get(tool_name).and_then(Value::as_bool).unwrap_or(false);
    !(group_enabled && enabled)
}
pub fn reason(command: &str) -> String { // 生成命令需批准的中文理由
    let data = load();
    let mode = data.get("mode").and_then(Value::as_str).unwrap_or("auto");
    if mode == "full" { return "完全访问：不检查白名单，直接在本机执行。".to_string(); }
    let prefix = if mode == "auto" { "自动审批" } else { "手动审批" };
    let text = squash(command).to_lowercase();
    if has_redirect(&text) { return format!("{prefix}：该命令含输出重定向（会写文件/改配置），需要你的批准。"); }
    let group = data.get("groups").and_then(|groups| groups.get("shell"));
    let group_enabled = group.and_then(|value| value.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
    if let Some(commands) = group.and_then(|value| value.get("commands")).and_then(Value::as_object) {
        for (entry, enabled) in commands {
            if entry_matches(entry, &text) && !(group_enabled && enabled.as_bool().unwrap_or(false)) {
                return format!("{prefix}：该命令命中 Linux 终端高危项「{entry}」，需要你的批准。");
            }
        }
    }
    if mode == "manual" { return format!("{prefix}：手动审批下每一步操作都需要你的批准。"); }
    format!("{prefix}：该操作需要你的批准。")
}
pub fn tool_reason(group_key: &str, tool_name: &str) -> String { // 生成工具需批准的中文理由
    let data = load();
    let mode = data.get("mode").and_then(Value::as_str).unwrap_or("auto");
    let subject = match group_key { "mcp" => "MCP 工具", _ => "内置浏览器工具" };
    if mode == "full" { return format!("完全访问：不检查白名单，直接执行{subject}。"); }
    let prefix = if mode == "auto" { "自动审批" } else { "手动审批" };
    if mode == "manual" { return format!("{prefix}：{subject}「{tool_name}」需要你的批准。"); }
    if let Some(item_label) = builtin_label(group_key) {
        return format!("{prefix}：{subject}「{tool_name}」在「内置工具 / {item_label}」下被设为需批准。");
    }
    let label = data.get("groups").and_then(|groups| groups.get(group_key)).and_then(|group| group.get("label")).and_then(Value::as_str).unwrap_or(group_key);
    format!("{prefix}：{subject}「{tool_name}」在「{label}」组内被设为需批准。")
}
pub fn builtin_family_enabled_in(data: &Value, family: &str) -> bool { // 读取内置工具族启用态
    data.get("builtin_enabled").and_then(|map| map.get(family)).and_then(Value::as_bool)
        .or_else(|| data.get("groups").and_then(|groups| groups.get(family)).and_then(|group| group.get("enabled")).and_then(Value::as_bool))
        .unwrap_or(true)
}
pub fn is_family_enabled(family: &str) -> bool { builtin_family_enabled_in(&load(), family) } // 读取族启用态
pub fn set_family_enabled(family: &str, enabled: bool) -> Result<bool, String> { // 持久化族启用态
    let mut data = load();
    if !data.get("builtin_enabled").map(Value::is_object).unwrap_or(false) { data["builtin_enabled"] = json!({}); }
    if let Some(map) = data.get_mut("builtin_enabled").and_then(Value::as_object_mut) { map.insert(family.to_string(), json!(enabled)); }
    let saved = save(&data)?;
    Ok(builtin_family_enabled_in(&saved, family))
}
pub fn blocked_in(data: &Value, group_key: &str, tool_name: &str) -> Option<String> { // 内置工具族关闭硬拦截
    if group_key != "browser" { return None; }
    if builtin_family_enabled_in(data, group_key) { return None; }
    let label = builtin_label(group_key).unwrap_or(group_key);
    Some(format!("{label}已关闭：{tool_name} 被拒绝执行。请到「设置 → 内置工具 → {label}」开启。"))
}
pub fn tool_blocked(group_key: &str, tool_name: &str) -> Option<String> { blocked_in(&load(), group_key, tool_name) } // 读配置后判定
pub fn append_custom(command: &str) -> Value { // 追加命令到自定义白名单
    let text = squash(command);
    if text.is_empty() { return load(); }
    let _guard = LOCK.lock();
    let mut data = load();
    let existed = data.get("custom").and_then(Value::as_array).map(|items| items.iter().any(|item| item.as_str().map(|value| value.to_lowercase() == text.to_lowercase()).unwrap_or(false))).unwrap_or(false);
    if !existed {
        if let Some(items) = data.get_mut("custom").and_then(Value::as_array_mut) { items.push(Value::String(text)); }
        let _ = write(&data);
    }
    load()
}
pub fn snapshot() -> Value { // 权限配置快照，附带组元数据
    let data = load();
    let mut meta: Vec<Value> = Vec::new();
    if let Some(groups) = data.get("groups").and_then(Value::as_object) {
        let mut keys: Vec<String> = GROUP_ORDER.iter().filter(|key| groups.contains_key(**key)).map(|key| key.to_string()).collect();
        keys.extend(groups.keys().filter(|key| !GROUP_ORDER.contains(&key.as_str())).cloned());
        for key in keys {
            if let Some(group) = groups.get(&key) {
                meta.push(json!({"key": key, "label": group.get("label").and_then(Value::as_str).unwrap_or(&key), "commands": group.get("commands").and_then(Value::as_object).map(|commands| commands.keys().cloned().collect::<Vec<String>>()).unwrap_or_default()}));
            }
        }
    }
    let mut result = data;
    result["groups_meta"] = Value::Array(meta);
    result
}
#[cfg(test)]
mod tests { // 权限基础行为
    use super::*;
    #[test]
    fn browser_tools_are_base_set() { assert_eq!(BROWSER_TOOLS.len(), 10); assert!(!BROWSER_TOOLS.contains(&"browser_waiting_for_user_interaction")); }
    #[test]
    fn linux_risks_are_blocked() { let norm = normalize(&json!({"mode": "auto", "groups": {}, "custom": []})); assert!(needs_approval("rm -rf /")); assert!(needs_approval("shutdown -h now")); let _ = norm; }
    #[test]
    fn closed_browser_blocks_tools() { let data = json!({"builtin_enabled": {"browser": false}}); assert!(blocked_in(&data, "browser", "browser_open").is_some()); }
    #[test]
    fn normalize_keeps_three_groups() { let norm = normalize(&json!({"mode": "auto", "groups": {}, "custom": []})); let groups = norm["groups"].as_object().unwrap(); assert_eq!(groups.len(), 3); assert_eq!(groups["builtin"]["commands"]["内置浏览器"], json!(true)); }
}