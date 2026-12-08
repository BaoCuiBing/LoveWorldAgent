pub mod catalog; // 语言目录与版本
pub mod installer; // 下载、解压、软链与日志
use std::sync::Arc; // 共享日志缓冲
use parking_lot::Mutex; // 互斥锁
use tokio::sync::broadcast; // 实时广播
const MAX_BUFFER_LINES: usize = 4000; // 单任务日志缓冲上限，避免长任务无限占用内存
#[derive(Clone)] // 可跨任务克隆
pub struct LogSink { // 安装/卸载任务日志出口：先入缓冲再广播，订阅者可补发历史
    lines: Arc<Mutex<Vec<String>>>, // 历史日志
    tx: broadcast::Sender<String>, // 实时通道
}
impl LogSink { // 日志写入与订阅
    pub fn new(tx: broadcast::Sender<String>) -> Self { // 创建日志出口
        Self { lines: Arc::new(Mutex::new(Vec::new())), tx } // 初始化
    }
    pub fn send(&self, line: impl Into<String>) { // 写入一行日志
        let line = line.into(); // 转为字符串
        let mut lines = self.lines.lock(); // 加锁保证“入缓冲 + 广播”原子有序
        lines.push(line.clone()); // 追加历史
        if lines.len() > MAX_BUFFER_LINES { lines.drain(..1000); } // 超限丢弃最旧
        let _ = self.tx.send(line); // 广播给已订阅者
    }
    pub fn subscribe(&self) -> (Vec<String>, broadcast::Receiver<String>) { // 原子获取历史快照并订阅后续
        let lines = self.lines.lock(); // 与 send 互斥，避免漏发或重复
        (lines.clone(), self.tx.subscribe()) // 历史 + 实时
    }
    pub fn last(&self) -> Option<String> { // 最近一行，用于判断结束标记
        self.lines.lock().last().cloned() // 取末尾
    }
    pub fn has_terminal_marker(&self) -> bool { // 是否已出现结束标记
        self.last().map(|line| line.starts_with("[done]") || line.starts_with("[failed]")).unwrap_or(false) // 判断前缀
    }
}
