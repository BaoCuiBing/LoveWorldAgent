# 世界Agent（LoveWorldAgent）

LoveWorldAgent 是面向 Linux 服务器的 AI 对话应用：以对话为核心，提供会话、SSE 流式对话、模型配置、MCP、技能、规则、权限、项目文件树、上传、终端、无头浏览器与「开发环境（云端运行环境）」。

## 当前内容

- `LoveWorldAgent/frontend/`：Vue 3 + Vite 6 + Tailwind 4 + reka-ui + lucide 前端，唯一页面为对话工作台。
- `LoveWorldAgent/src-tauri/`：Rust + Axum 后端，监听 `0.0.0.0:8848`，托管 `frontend/dist`。
- `src-tauri/src/deve_environ/`：开发环境目录与安装器（8 语言 × 5 版本，真实下载解压）。
- `src-tauri/static/servers/`：`app_images.json`（8 种语言版本）、`downloads/` 与 `runs/`（Chromium 便携版）；开发环境安装到 `/opt/lwa-dev`。
- `src-tauri/static/config.json`：主配置（监听地址、端口、主题、项目目录）。
- `src-tauri/static/.loveword/`：模型、权限、MCP、浏览器配置（含真实模型密钥，禁止提交）。
- `src-tauri/static/data/lwa.db`：会话、消息、轮次、用量与上下文（开发环境与模板库不落库）。

## 快速开始

环境要求：Node.js、npm、Rust/Cargo。

```bash
cd /www/wwwroot/BiSaiProjects/LoveWorldAgent/src-tauri
cargo run
```

```bash
cd /www/wwwroot/BiSaiProjects/LoveWorldAgent/frontend
npm run dev
```

打开 `http://127.0.0.1:5173/`。Vite 监听 `0.0.0.0:5173`，将 `/api` 代理到 `http://127.0.0.1:8848` 并支持 WebSocket。健康检查：`GET /api/health`。

构建前端：

```bash
cd /www/wwwroot/BiSaiProjects/LoveWorldAgent/frontend
npm run build
```

产物输出到 `frontend/dist/`，由后端静态托管。

## 验证命令

```bash
cd /www/wwwroot/BiSaiProjects/LoveWorldAgent/src-tauri && cargo check
cd /www/wwwroot/BiSaiProjects/LoveWorldAgent/frontend && npm run build
curl -s http://127.0.0.1:8848/api/health
curl -s "http://127.0.0.1:8848/api/html-templates?page=1&page_size=3"
```

模板缩略图（首次或新增模板后执行；无头 Chromium 逐个截图，94 个可预览模板约 30~40 分钟）：

```bash
curl -s -X POST http://127.0.0.1:8848/api/html-templates/screenshots \
  -H 'Content-Type: application/json' -d '{}'
```

## 主要能力

- 对话与会话：SSE 流式事件、停止、审批作答、手动压缩、消息与用量持久化。
- 内置浏览器：Rust 原生 CDP 驱动无头 Chromium；首次自动下载便携版到 `static/servers`；基础工具集 `browser_open/navigate/snapshot/click/type/take_screenshot/read_text/evaluate/tabs/state`，快照返回可交互 ref。
- 开发环境：设置 → 开发环境，8 种语言单环境系统级安装；官方源下载解压到 `/opt/lwa-dev`，逐行安装/卸载并通过 SSE 输出日志；任务日志先缓冲后补发，流结束必有 `[done]/[failed]`，页面据此刷新按钮状态。
- 模板库：后端读取 `static/data/html_templates/manifest.json` 分页返回 100 个真实模板并按 8 大类归类；模板静态资源挂载在 `/template-static`；批量截图生成 `<模板名称>_img.png` 作为卡片缩略图；点击卡片标题弹 iframe 实时预览（纯工程源码的模板标记为不可预览）。
- 日志：`utils/logger.rs` 按调用源文件拆分写入 `static/logs/<源文件名>.log`（如 `agent_mcp.log`、`rouer_terminal_router.log`），单文件超阈值归档为 `old_N_<文件名>.log`。
- 权限：`mcp` / `shell`（终端）/ `builtin`（内置浏览器）三组，Linux 高风险命令默认需批准。
- MCP：stdio 方式通过 `npx` 启动，当前 Chrome DevTools MCP 与 GitHub 均已连接。
- 项目目录：全盘目录浏览选择，文件树与文本读写限制在项目根内。
- World随机游：侧栏第 4 项打开 `views/balls_game/` 的星团大作战，仅“开始游戏/结束游戏”两个操作，移动、分裂、吐球、互噬全部自动随机。

## 技术约定

- 前端 `0.0.0.0:5173`；后端 `0.0.0.0:8848`。
- 业务响应 `{ code, msg, data }`；健康检查为 `{"code":200,"status":"healthy","service":"LoveWorldAgent"}`。
- 终端：`portable-pty` + `/bin/bash`；开发环境使用系统级安装，不再生成 `env.sh`。
- 无头浏览器：DevTools 端口 9222；Chromium 缺失时自动下载，失败返回明确错误。

## 界面交互

- 全局禁用浏览器默认右键菜单；文件 tab 提供 关闭/关闭其它/关闭已保存/关闭全部。
- 侧栏提供模板库、我的站点、World随机游三个全屏页面。
- AI 回合默认折叠为“任务已完成，耗时 xx”，点击展开；有文件变更时显示汇总卡片。
- 页面布局自适应窄窗口：三栏允许收缩，右侧面板页签不裁切。

## 文档

完整文档见 [mds/项目文档索引.md](mds/项目文档索引.md)。

## 安全边界

`static/.loveword/agent_config.json` 与 `agent_mcp.json` 含真实密钥，禁止提交或公开；建议轮换并改用环境变量。当前接口未鉴权，仅适合本机或受控网络；公网部署前必须增加登录鉴权与 HTTPS。开发环境为系统级安装（`/opt/lwa-dev`），Python/Ruby/PHP 等源码包仍需自行编译后才能执行；安装/卸载需要 root 权限。