use once_cell::sync::Lazy; // 语言目录：读取 app_images.json 的 8 种开发语言与版本
use serde::Deserialize; // JSON 反序列化
use std::path::PathBuf; // 路径类型
fn default_true() -> bool { true } // 默认可用
#[derive(Clone, Deserialize)] // 版本信息
pub struct VersionInfo {
    pub version: String, // 版本号
    #[serde(default)]
    pub description: String, // 版本说明
    #[serde(default, alias = "url")]
    pub download_url: String, // 下载地址
    #[serde(default = "default_true")]
    pub available: bool, // 源是否可用
}
#[derive(Clone, Deserialize)] // 语言信息
pub struct LangInfo {
    #[serde(default)]
    pub name: String, // 显示名
    pub kind: String, // 语言标识
    #[serde(default)]
    pub description: String, // 描述
    #[serde(default)]
    pub website: String, // 官网
    #[serde(default)]
    pub install_method: String, // 安装方式
    #[serde(default)]
    pub versions: Vec<VersionInfo>, // 版本列表
}
#[derive(Deserialize)] // JSON 顶层
struct Catalog {
    #[serde(default)]
    services: Vec<LangInfo>, // 语言列表
}
fn catalog_path() -> PathBuf { // 目录文件
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static").join("servers").join("app_images.json")
}
fn load_catalog() -> Vec<LangInfo> { // 读取并解析
    let path = catalog_path();
    let text = match std::fs::read_to_string(&path) { Ok(text) => text, Err(err) => { crate::utils::logger::error("deve_environ", &format!("读取 app_images.json 失败: {err}")); return Vec::new(); } };
    match serde_json::from_str::<Catalog>(&text) { Ok(catalog) => catalog.services, Err(err) => { crate::utils::logger::error("deve_environ", &format!("解析 app_images.json 失败: {err}")); Vec::new() } }
}
static LANGS: Lazy<Vec<LangInfo>> = Lazy::new(load_catalog); // 进程内缓存
pub fn languages() -> &'static [LangInfo] { LANGS.as_slice() } // 全部语言
pub fn language_by_kind(kind: &str) -> Option<&'static LangInfo> { LANGS.iter().find(|item| item.kind == kind) } // 按标识查找
pub fn versions(kind: &str) -> Vec<VersionInfo> { language_by_kind(kind).map(|item| item.versions.clone()).unwrap_or_default() } // 版本列表
pub fn version_info(kind: &str, version: &str) -> Option<VersionInfo> { // 单个版本
    language_by_kind(kind).and_then(|item| item.versions.iter().find(|entry| entry.version == version)).cloned()
}
pub fn download_url(kind: &str, version: &str) -> String { version_info(kind, version).map(|entry| entry.download_url).unwrap_or_default() } // 下载地址
pub fn is_available(kind: &str, version: &str) -> bool { version_info(kind, version).map(|entry| entry.available && !entry.download_url.is_empty()).unwrap_or(false) } // 源可用
pub fn resolve_version(kind: &str, version: &str) -> String { let _ = kind; version.trim().to_string() } // 版本归一化