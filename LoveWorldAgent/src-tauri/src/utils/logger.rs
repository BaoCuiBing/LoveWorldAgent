use std::collections::HashMap; // 日志工具：按调用源文件拆分写入 logs/<源文件名>.log，按行数滚动归档
use std::fs::{File, OpenOptions}; // 文件句柄与打开选项
use std::io::Write; // 写入 trait
use std::path::{Path, PathBuf}; // 路径类型
use chrono::{FixedOffset, Utc}; // 时间格式化
use once_cell::sync::Lazy; // 全局惰性状态
use parking_lot::Mutex; // 互斥锁
pub const LOG_FORMAT_TIME: &str = "%Y-%m-%d %H:%M:%S"; // 时间格式
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] // 级别可比较
pub enum Level { // 日志级别，数值越大越严重
    Debug, // 调试
    Info, // 信息
    Warn, // 警告
    Error, // 错误
}
impl Level { // 级别解析与标签
    pub fn parse(text: &str) -> Level { // 从字符串解析级别
        match text.trim().to_uppercase().as_str() { // 归一化大写
            "DEBUG" => Level::Debug, // 调试
            "WARN" | "WARNING" => Level::Warn, // 警告
            "ERROR" => Level::Error, // 错误
            _ => Level::Info, // 默认信息
        }
    }
    pub fn label(self) -> &'static str { // 级别标签文本
        match self { // 按级别分派
            Level::Debug => "DEBUG", // 调试
            Level::Info => "INFO", // 信息
            Level::Warn => "WARNING", // 警告
            Level::Error => "ERROR", // 错误
        }
    }
}
struct FileState { // 单个日志文件的写入状态
    lines: usize, // 当前行数
    file: Option<File>, // 文件句柄
}
struct State { // 日志全局状态
    dir: PathBuf, // 日志目录
    level: Level, // 最低级别
    max_lines: usize, // 归档阈值
    files: HashMap<String, FileState>, // 按源文件维护的状态
}
static STATE: Lazy<Mutex<State>> = Lazy::new(|| { // 全局日志状态
    Mutex::new(State { dir: PathBuf::from("logs"), level: Level::Info, max_lines: 30000, files: HashMap::new() }) // 默认配置
});
/// 由调用位置推导日志文件名：`src/agent/mcp.rs` → `agent_mcp.log`，`src/main.rs` → `main.log`
fn file_stem_of(location: &str) -> String {
    let normalized = location.replace('\\', "/"); // 兼容 Windows 路径
    let tail = match normalized.rfind("src/") { // 只保留 src 之后的部分
        Some(index) => &normalized[index + 4..], // 命中源码根
        None => normalized.rsplit('/').next().unwrap_or(normalized.as_str()), // 兜底取文件名
    };
    let stem = tail.rsplit_once('.').map(|(left, _)| left).unwrap_or(tail); // 去掉扩展名
    let name = stem.replace('/', "_").trim_matches('_').to_string(); // 目录层级用下划线连接
    if name.is_empty() { "app".to_string() } else { name } // 兜底文件名
}
fn count_lines(path: &Path) -> usize { // 统计文件行数
    std::fs::read(path).map(|bytes| bytes.iter().filter(|byte| **byte == b'\n').count()).unwrap_or(0) // 数换行符
}
fn open_file(dir: &Path, name: &str) -> FileState { // 打开指定日志文件并统计行数
    if let Err(err) = std::fs::create_dir_all(dir) { eprintln!("[LOGGER] 创建日志目录失败: {err}"); } // 创建目录
    let path = dir.join(name); // 日志路径
    let lines = count_lines(&path); // 统计现有行数
    let file = match OpenOptions::new().create(true).append(true).open(&path) { // 追加模式打开
        Ok(file) => Some(file), // 成功保存句柄
        Err(err) => { // 失败
            eprintln!("[LOGGER] 打开日志文件失败 {}: {err}", path.display()); // 报错到 stderr
            None // 无句柄
        }
    };
    FileState { lines, file } // 返回状态
}
pub fn init(dir: &Path, level: &str, max_lines: usize) { // 初始化日志配置
    let mut state = STATE.lock(); // 加锁
    state.dir = dir.to_path_buf(); // 设置目录
    state.level = Level::parse(level); // 设置级别
    state.max_lines = max_lines.max(100); // 归档阈值至少 100
    state.files.clear(); // 重置全部文件状态，下次写入时按需重建
}
fn next_archive_num(dir: &Path, name: &str) -> u32 { // 计算下一个归档编号
    let Ok(entries) = std::fs::read_dir(dir) else { return 1; }; // 读目录失败返回 1
    let mut max = 0u32; // 当前最大编号
    let suffix = format!("_{name}"); // 归档后缀
    for entry in entries.flatten() { // 遍历条目
        let file_name = entry.file_name().to_string_lossy().to_string(); // 文件名
        let Some(middle) = file_name.strip_prefix("old_").and_then(|rest| rest.strip_suffix(&suffix)) else { continue; }; // 匹配 old_N_<文件名>
        if let Ok(value) = middle.parse::<u32>() { max = max.max(value); } // 取编号最大值
    }
    max + 1 // 下一个编号
}
fn archive(dir: &Path, name: &str, state: &mut FileState) { // 归档当前日志并重建
    let path = dir.join(name); // 当前日志路径
    let target = dir.join(format!("old_{}_{name}", next_archive_num(dir, name))); // 归档路径
    state.file = None; // 释放句柄
    match std::fs::rename(&path, &target) { // 重命名归档
        Ok(()) => { // 成功
            *state = open_file(dir, name); // 重建日志
            eprintln!("[LOGGER] 日志已归档: {}，重建 {name} 继续写入", target.display()); // 记录
        }
        Err(err) => { // 失败
            state.lines = 0; // 重置行数
            eprintln!("[LOGGER] 归档 {name} 失败: {err}"); // 报错
        }
    }
}
#[track_caller] // 取调用位置而非本函数位置
pub fn log(level: Level, module: &str, message: &str) { // 写一条日志
    let name = format!("{}.log", file_stem_of(std::panic::Location::caller().file())); // 调用源文件对应日志名
    let mut state = STATE.lock(); // 加锁
    if level < state.level { return; } // 低于阈值丢弃
    let stamp = Utc::now().with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap()).format(LOG_FORMAT_TIME).to_string(); // 东八区时间
    let line = format!("{stamp} [{}] {module}: {message}\n", level.label()); // 格式化日志行
    let mut stdout = std::io::stdout(); // 标准输出
    let _ = stdout.write_all(line.as_bytes()); // 输出到控制台
    let _ = stdout.flush(); // 刷送
    let dir = state.dir.clone(); // 目录副本，避免与 files 借用冲突
    let max_lines = state.max_lines; // 阈值副本
    let entry = state.files.entry(name.clone()).or_insert_with(|| open_file(&dir, &name)); // 按需打开对应文件
    if let Some(file) = entry.file.as_mut() { // 写文件
        let _ = file.write_all(line.as_bytes()); // 追加
        let _ = file.flush(); // 刷送
    }
    entry.lines += 1; // 行数递增
    if entry.lines >= max_lines { archive(&dir, &name, entry); } // 达阈值归档
}
#[track_caller] // 保留原始调用位置
pub fn debug(module: &str, message: &str) { // 调试日志
    log(Level::Debug, module, message); // 委托
}
#[track_caller] // 保留原始调用位置
pub fn info(module: &str, message: &str) { // 信息日志
    log(Level::Info, module, message); // 委托
}
#[track_caller] // 保留原始调用位置
pub fn warn(module: &str, message: &str) { // 警告日志
    log(Level::Warn, module, message); // 委托
}
#[track_caller] // 保留原始调用位置
pub fn error(module: &str, message: &str) { // 错误日志
    log(Level::Error, module, message); // 委托
}
