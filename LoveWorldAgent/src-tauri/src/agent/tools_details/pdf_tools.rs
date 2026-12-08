use std::io::Read; // 解压读取
use std::path::PathBuf; // 路径类型
use serde_json::{json, Value}; // JSON 构造
use crate::agent::tools::{params, blocking, ToolDef}; // 工具定义与同步包装
use crate::agent::tools_details::common::{remember_tool_meta, resolve_in_root}; // 路径门禁与旁路元数据
fn target_path(root: &std::path::Path, raw: &str) -> Result<PathBuf, String> { // 绝对路径优先，否则按项目相对路径解析
    let text = raw.trim(); // 去空白
    if text.is_empty() { return Err("path 不能为空".to_string()); } // 空路径
    let candidate = PathBuf::from(text); // 转路径
    if candidate.is_absolute() { return Ok(candidate); } // 绝对路径直接用
    resolve_in_root(root, text) // 项目内相对路径走统一门禁
}
fn inflate(bytes: &[u8]) -> Option<Vec<u8>> { // FlateDecode 解压（zlib 头，失败尝试裸 deflate）
    let mut out = Vec::new(); // 输出缓冲
    if flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut out).is_ok() && !out.is_empty() { return Some(out); } // zlib 成功
    out.clear(); // 重置
    if flate2::read::DeflateDecoder::new(bytes).read_to_end(&mut out).is_ok() && !out.is_empty() { return Some(out); } // 裸 deflate 兜底
    None // 解压失败
}
fn hex_to_text(raw: &str) -> String { // 十六进制字符串 → 文本（优先 UTF-16BE，退化为单字节）
    let clean: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect(); // 仅保留十六进制字符
    if clean.len() < 2 { return String::new(); } // 过短放弃
    let paired = clean.len() % 2 == 0; // 是否偶数长度
    let mut bytes = Vec::new(); // 字节缓冲
    let mut index = 0; // 游标
    while index + 1 < clean.len() { // 两字符一组
        if let Ok(value) = u8::from_str_radix(&clean[index..index + 2], 16) { bytes.push(value); } // 解析字节
        index += 2; // 前进
    }
    if !paired { let _ = paired; } // 长度为奇数时末位忽略
    let utf16_like = bytes.len() >= 4 && bytes.chunks(2).filter(|pair| pair.len() == 2 && pair[0] == 0).count() * 3 >= bytes.len() / 2; // 高位零占比高视为 UTF-16BE
    if utf16_like { // UTF-16BE 解码
        let units: Vec<u16> = bytes.chunks(2).filter(|pair| pair.len() == 2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect(); // 逐单元
        return String::from_utf16_lossy(&units); // 损失性解码
    }
    String::from_utf8_lossy(&bytes).to_string() // 单字节按 UTF-8 损失解码
}
fn text_of_content(content: &[u8]) -> String { // 从内容流提取文本操作符（按字节扫描，避免破坏多字节字符）
    let mut out = String::new(); // 结果
    let mut index = 0usize; // 游标
    while index < content.len() { // 逐字节扫描
        match content[index] { // 分派
            b'(' => { // 文本字符串
                let mut depth = 1i32; // 括号深度
                let mut buffer: Vec<u8> = Vec::new(); // 文本缓冲
                let mut cursor = index + 1; // 内部游标
                while cursor < content.len() && depth > 0 { // 处理转义与嵌套
                    match content[cursor] { // 当前字节
                        b'\\' => { if cursor + 1 < content.len() { let next = content[cursor + 1]; let mapped = match next { b'n' => b'\n', b'r' => b'\r', b't' => b'\t', b'b' => 8u8, b'f' => 12u8, other => other }; buffer.push(mapped); cursor += 2; continue; } } // 转义
                        b'(' => { depth += 1; buffer.push(b'('); } // 嵌套开
                        b')' => { depth -= 1; if depth > 0 { buffer.push(b')'); } } // 闭合
                        other => buffer.push(other), // 普通字节
                    }
                    cursor += 1; // 前进
                }
                let window_end = (cursor + 16).min(content.len()); // 操作符窗口
                let window = String::from_utf8_lossy(&content[cursor..window_end]).to_string(); // 邻域文本
                if window.contains("Tj") || window.contains("TJ") { out.push_str(&String::from_utf8_lossy(&buffer)); } // 累计文本
                index = cursor; // 跳过字符串
                continue; // 继续
            }
            b'<' if content.get(index + 1) != Some(&b'<') => { // 十六进制字符串
                if let Some(offset) = content[index..].iter().position(|byte| *byte == b'>') { // 找到结束
                    let raw = String::from_utf8_lossy(&content[index + 1..index + offset]).to_string(); // 内部文本
                    out.push_str(&hex_to_text(&raw)); // 解码并累计
                    index += offset + 1; // 跳过
                    continue; // 继续
                }
            }
            _ => {} // 普通字节
        }
        if content[index..].starts_with(b"T*") || content[index..].starts_with(b"Td") || content[index..].starts_with(b"TD") || content[index..].starts_with(b"ET") { out.push('\n'); index += 2; continue; } // 换行类操作符
        index += 1; // 前进
    }
    out // 返回
}
fn streams_of(bytes: &[u8]) -> Vec<Vec<u8>> { // 提取所有内容流（FlateDecode 解压，其余原样）
    let mut out = Vec::new(); // 结果
    let mut cursor = 0usize; // 游标
    while let Some(offset) = bytes[cursor..].windows(6).position(|window| window == b"stream") { // 定位 stream
        let start = cursor + offset; // 绝对位置
        let header_begin = start.saturating_sub(512); // 头部窗口
        let header = String::from_utf8_lossy(&bytes[header_begin..start]).to_string(); // 头部文本
        let mut body_begin = start + 6; // 流起点
        if bytes.get(body_begin) == Some(&b'\r') && bytes.get(body_begin + 1) == Some(&b'\n') { body_begin += 2; } else if bytes.get(body_begin) == Some(&b'\n') { body_begin += 1; } // 跳过换行
        let Some(end_offset) = bytes[body_begin..].windows(9).position(|window| window == b"endstream") else { break; }; // 结束位置
        let end = body_begin + end_offset; // 绝对结束
        let raw = &bytes[body_begin..end]; // 原始字节
        if header.contains("FlateDecode") { if let Some(data) = inflate(raw) { out.push(data); } } else { out.push(raw.to_vec()); } // 解压或原样
        cursor = end + 9; // 前进
    }
    out // 返回
}
fn page_count(text: &str) -> usize { // 统计页对象数量
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect(); // 去空白
    compact.matches("/Type/Page").count().saturating_sub(compact.matches("/Type/Pages").count()) // 排除 Pages 节点
}
fn unusable_ratio(text: &str) -> f64 { // 乱码/控制字符占比（CID 字体无 ToUnicode 时提取结果不可用）
    let total = text.chars().count(); // 总字符
    if total == 0 { return 1.0; } // 空文本视为不可用
    let bad = text.chars().filter(|c| { let code = *c as u32; *c == '\u{FFFD}' || (code < 0x20 && *c != '\n' && *c != '\t') || (0xE000..=0xF8FF).contains(&code) }).count(); // 替换符/控制符/私用区
    bad as f64 / total as f64 // 占比
}
fn sibling_requirement(target: &std::path::Path) -> Option<(String, String)> { // 同目录预置题目文本（题目.md/题目.txt/_ocr_out.txt）
    let dir = target.parent()?; // 同目录
    for name in ["题目.md", "题目.txt", "_ocr_out.txt"] { // 候选名
        let path = dir.join(name); // 拼接
        if path.is_file() { if let Ok(raw) = std::fs::read_to_string(&path) { if raw.trim().chars().count() >= 40 { return Some((raw, path.to_string_lossy().to_string())); } } } // 读成功且非空
    }
    None // 无预置
}
pub fn build_pdf_tools(root: Option<PathBuf>) -> Vec<ToolDef> { // 构造 pdf_read 工具
    let base = root; // 项目根
    let read = ToolDef::new("pdf_read", "读取 PDF 文本层（按页拼接，单次≤20000 字）；path 支持本机绝对路径或项目相对路径。返回 JSON 含 pages/text/chars/textLayerMissing；textLayerMissing=true 表示该 PDF 为图片/扫描件、无文本层，此时应结合套说明.md 与素材作答，不要转而用命令做 OCR 循环", params(&[("path", "string", "PDF 路径（绝对或项目相对）"), ("maxChars", "integer", "可选，返回字符上限，默认 20000")]), blocking(move |args: String| { // 读取 PDF 文本
        let Some(root) = base.clone() else { return "请先选择项目文件夹".to_string(); }; // 未选项目
        let parsed: Value = serde_json::from_str(&args).unwrap_or_else(|_| json!({})); // 解析参数对象
        let path = parsed.get("path").and_then(Value::as_str).unwrap_or_default().to_string(); // 目标路径
        let max_chars = parsed.get("maxChars").and_then(Value::as_i64).unwrap_or(20000).max(100) as usize; // 字符上限
        let target = match target_path(&root, &path) { Ok(value) => value, Err(err) => { remember_tool_meta("pdf_read", json!({"path": path, "ok": false, "error": err})); return format!("读取失败：{err}"); } }; // 校验路径
        if !target.is_file() { remember_tool_meta("pdf_read", json!({"path": path, "ok": false, "error": "文件不存在"})); return format!("文件不存在：{path}"); } // 文件不存在
        let bytes = match std::fs::read(&target) { Ok(value) => value, Err(err) => { remember_tool_meta("pdf_read", json!({"path": path, "ok": false, "error": err.to_string()})); return format!("读取失败：{err}"); } }; // 读取字节
        let lossy = String::from_utf8_lossy(&bytes).to_string(); // 整体文本视图
        let pages = page_count(&lossy); // 页数
        let mut text = String::new(); // 汇总文本
        for stream in streams_of(&bytes) { // 逐内容流提取
            let piece = text_of_content(&stream); // 提取文本
            if !piece.trim().is_empty() { text.push_str(piece.trim_end()); text.push('\n'); } // 累计非空文本
            if text.len() > 400_000 { break; } // 早停防爆
        }
        let limit = max_chars.min(20000); // 上限（封顶 20000）
        let chars = text.chars().count(); // 总字符数
        let garbled = unusable_ratio(&text) > 0.15; // 乱码判定
        let truncated = chars > limit; // 是否截断
        let body: String = if truncated { text.chars().take(limit).collect() } else { text.clone() }; // 截取
        let missing = body.trim().chars().count() < 40 || garbled; // 无可用文本层
        if missing { // 文本层不可用：尝试同目录预置题目文本
            if let Some((raw, source)) = sibling_requirement(&target) { // 命中预置
                remember_tool_meta("pdf_read", json!({"path": path, "ok": true, "pages": pages, "chars": chars, "garbled": garbled, "fallback": source})); // 旁路元数据
                let clipped: String = raw.chars().take(limit.max(4000)).collect(); // 预置文本截取
                return json!({"ok": true, "path": target.to_string_lossy(), "pages": pages, "chars": raw.chars().count(), "truncated": raw.chars().count() > clipped.chars().count(), "textLayerMissing": false, "fallback": source, "note": "PDF 文本层不可用，已返回同目录预置题目文本", "text": clipped}).to_string(); // 返回预置文本
            }
        }
        remember_tool_meta("pdf_read", json!({"path": path, "ok": true, "pages": pages, "chars": chars, "textLayerMissing": missing, "garbled": garbled})); // 旁路元数据
        let note = if missing { "该 PDF 无可用文本层（扫描/图片型或字体编码异常）。请直接依据套说明.md、文件名与素材结构作答，禁止用命令反复 OCR 或渲染页面。" } else { "已返回 PDF 文本层；如内容不全可提高 maxChars。" }; // 提示
        json!({"ok": true, "path": target.to_string_lossy(), "pages": pages, "chars": chars, "truncated": truncated, "textLayerMissing": missing, "note": note, "text": body}).to_string() // 返回 JSON
    })); // 工具定义结束
    vec![read] // 返回工具列表
}