pub mod agent; // 应用入口：初始化配置、日志与技能，启动本地 Axum HTTP 服务
pub mod app; // HTTP 服务组装
pub mod config; // 配置加载与迁移
pub mod deve_environ; // 开发环境（云端运行环境）
pub mod rouer; // 业务路由集合
pub mod state; // 全局应用状态
pub mod utils; // 工具模块
use utils::logger; // 日志输出
pub fn run() { // 应用主流程（纯 Axum 服务，无桌面外壳）
    config::init(); // 初始化配置
    let skill_dir = config::WRITABLE_LOVEWORD_DIR.join("skills"); // 可写技能目录
    let _ = std::fs::create_dir_all(&skill_dir); // 确保技能目录存在
    agent::skills::seed_skills(&skill_dir, &config::LOVEWORD_DIR.join("skills")); // 播种锁定技能
    agent::skills::sync_locked(&skill_dir, "browser", utils::browser::enabled()); // 同步浏览器总开关
    logger::init(&config::LOG_DIR, &config::LOG_LEVEL, *config::LOG_MAX_LINES); // 初始化日志
    logger::info("main", &format!("配置来源: {}", config::CONFIG_FILE.as_ref().map(|path| path.display().to_string()).unwrap_or_else(|| "内置默认值".to_string()))); // 记录配置来源
    let report = &*config::MIGRATION_REPORT; // 迁移报告
    logger::info("main", &format!("智能体配置迁移: agent_config={} permission={} stripped={}", report.get("agent_config").map(|value| value.to_string()).unwrap_or_else(|| "-".to_string()), report.get("permission").map(|value| value.to_string()).unwrap_or_else(|| "-".to_string()), report.get("stripped").map(|value| value.to_string()).unwrap_or_else(|| "-".to_string()))); // 记录迁移结果
    match app::start_server(&config::HTTP_HOST, *config::HTTP_PORT) { // 启动 HTTP 服务
        Ok(()) => logger::info("main", &format!("HTTP 服务已启动: http://{}:{}/api/health", *config::HTTP_HOST, *config::HTTP_PORT)), // 成功
        Err(err) => { logger::error("main", &format!("HTTP 服务启动失败: {err}")); return; } // 失败退出
    }
    crate::rouer::terminal_router::start_reaper(); // 启动终端回收线程
    crate::agent::mcp::spawn_startup_connect(); // 后台连接启用的 MCP 服务
    logger::info("main", "LoveWorldAgent 已就绪（纯 Axum 服务）"); // 记录就绪
    std::thread::park(); // 主线程常驻，HTTP 服务在独立线程运行
}