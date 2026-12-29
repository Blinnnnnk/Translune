use crate::styles::Style;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 便携模式标记：可执行文件同目录存在该文件时，配置与历史保存在同目录的 data 文件夹
pub const PORTABLE_MARKER: &str = "portable.txt";

fn resolve_dir(appdata: Option<String>, exe: Option<&Path>) -> PathBuf {
    if let Some(exe) = exe {
        if let Some(parent) = exe.parent() {
            if parent.join(PORTABLE_MARKER).exists() {
                return parent.join("data");
            }
        }
    }
    let mut p = PathBuf::from(appdata.unwrap_or_else(|| ".".into()));
    p.push("Translune");
    p
}

fn default_dir() -> PathBuf {
    resolve_dir(std::env::var("APPDATA").ok(), std::env::current_exe().ok().as_deref())
}

pub fn init_dir(dir: Option<PathBuf>) {
    let _ = CONFIG_DIR.set(dir.unwrap_or_else(default_dir));
}

fn dir() -> PathBuf {
    CONFIG_DIR.get().cloned().unwrap_or_else(default_dir)
}

pub fn config_path() -> PathBuf {
    dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    dir().join("history.json")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiConfig {
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    /// 请求格式：chat（OpenAI 兼容对话）或 qwen-mt（Qwen MT 翻译接口）
    pub format: String,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            api_key: String::new(),
            model: "deepseek-flash".into(),
            temperature: 0.3,
            format: "chat".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralConfig {
    pub theme: String,
    pub auto_hide: bool,
    pub always_on_top: bool,
    pub auto_start: bool,
    pub start_hidden: bool,
    pub auto_translate: bool,
    pub show_diff: bool,
    pub word_detail: bool,
    pub font_size: u16,
    pub source_lang: String,
    pub target_lang: String,
    pub last_mode: String,
    pub last_style: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            auto_hide: true,
            always_on_top: false,
            auto_start: false,
            start_hidden: false,
            auto_translate: true,
            show_diff: true,
            word_detail: true,
            font_size: 15,
            source_lang: "auto".into(),
            target_lang: "auto".into(),
            last_mode: "translate".into(),
            last_style: "general".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub api: ApiConfig,
    pub general: GeneralConfig,
    pub custom_styles: Vec<Style>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    pub time: u64,
    pub mode: String,
    pub style_id: String,
    pub style_name: String,
    pub source_lang: String,
    pub target_lang: String,
    pub source: String,
    pub result: String,
}

pub const HISTORY_LIMIT: usize = 100;

fn read_json<T: for<'de> Deserialize<'de>>(path: &PathBuf) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize + ?Sized>(path: &PathBuf, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录：{e}"))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("无法写入配置文件：{e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("无法保存配置文件：{e}"))?;
    Ok(())
}

pub fn load() -> Config {
    read_json(&config_path()).unwrap_or_default()
}

pub fn save(cfg: &Config) -> Result<(), String> {
    write_json(&config_path(), cfg)
}

pub fn load_history() -> Vec<HistoryItem> {
    read_json(&history_path()).unwrap_or_default()
}

pub fn save_history(items: &[HistoryItem]) -> Result<(), String> {
    write_json(&history_path(), items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_marker_redirects_config_dir() {
        let base = std::env::temp_dir().join(format!("translune-cfg-test-{}", std::process::id()));
        let portable = base.join("portable");
        let normal = base.join("normal");
        fs::create_dir_all(&portable).unwrap();
        fs::create_dir_all(&normal).unwrap();
        fs::write(portable.join(PORTABLE_MARKER), "").unwrap();

        let appdata = Some("C:\\Users\\x\\AppData\\Roaming".to_string());
        // 有标记：配置放到 exe 同目录的 data
        assert_eq!(
            resolve_dir(appdata.clone(), Some(&portable.join("translune.exe"))),
            portable.join("data")
        );
        // 无标记：照常放到 %APPDATA%\Translune
        assert_eq!(
            resolve_dir(appdata, Some(&normal.join("translune.exe"))),
            PathBuf::from("C:\\Users\\x\\AppData\\Roaming").join("Translune")
        );
        // 拿不到任何环境信息时退到当前目录
        assert_eq!(resolve_dir(None, None), PathBuf::from(".").join("Translune"));
    }
}
