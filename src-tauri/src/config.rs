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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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

/// 用户保存的模型配置：可在主界面右下角切换
/// 当前系统外观：读取「设置 → 个性化 → 颜色 → 选择模式」中的应用模式。
/// 返回 "dark" 或 "light"；读不到时按浅色处理。
pub fn system_theme() -> &'static str {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize") {
        if let Ok(v) = key.get_value::<u32, _>("AppsUseLightTheme") {
            return if v == 0 { "dark" } else { "light" };
        }
    }
    "light"
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedModel {
    pub id: String,
    pub name: String,
    pub api: ApiConfig,
}

/// 没有填写备注名时，用模型名作为显示名
pub fn model_label(api: &ApiConfig) -> String {
    let model = api.model.trim();
    if model.is_empty() {
        "未命名模型".into()
    } else {
        model.to_string()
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
    /// 当前模型不可用或额度用完时，自动切换到其他已保存的模型
    pub auto_switch_model: bool,
    /// Ctrl + 右键弹出 Translune 翻译 / 润色菜单
    pub context_menu: bool,
    pub font_size: u16,
    pub source_lang: String,
    pub target_lang: String,
    pub last_mode: String,
    pub last_style: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            // 默认跟随系统外观（深色 / 浅色）
            theme: "system".into(),
            auto_hide: true,
            always_on_top: false,
            auto_start: false,
            start_hidden: false,
            auto_translate: true,
            show_diff: true,
            word_detail: true,
            auto_switch_model: true,
            context_menu: true,
            font_size: 15,
            source_lang: "auto".into(),
            target_lang: "auto".into(),
            last_mode: "translate".into(),
            last_style: "general".into(),
        }
    }
}

/// 可编辑的快捷键绑定。全局快捷键（wake / show）使用 "Ctrl+Alt+T" 形式的组合键，
/// 其中 wake 还支持 "DoubleCtrl+C" 表示连按两次 Ctrl+C；其余为窗口内快捷键。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutConfig {
    pub wake: String,
    pub show: String,
    pub replace: String,
    pub rerun: String,
    pub toggle_mode: String,
    pub copy: String,
    pub history: String,
    pub settings: String,
    pub hide: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            wake: "DoubleCtrl+C".into(),
            show: "Ctrl+Shift+D".into(),
            replace: "Ctrl+Enter".into(),
            rerun: "Ctrl+Shift+Enter".into(),
            toggle_mode: "Ctrl+Tab".into(),
            copy: "Ctrl+Shift+C".into(),
            history: "Ctrl+H".into(),
            settings: "Ctrl+,".into(),
            hide: "Esc".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub api: ApiConfig,
    pub general: GeneralConfig,
    pub shortcuts: ShortcutConfig,
    /// 生效的风格列表（包含内置风格，按显示顺序排列，均可编辑 / 删除 / 排序）
    pub styles: Vec<Style>,
    /// 旧版本的自定义风格字段，仅用于迁移到 styles
    pub custom_styles: Vec<Style>,
    /// 用户保存的模型配置（可在主界面右下角切换）
    pub models: Vec<SavedModel>,
    /// 当前选中的模型 id
    pub active_model: String,
}

/// 规范化配置：
/// - styles 为空时，用内置风格 + 旧版 customStyles 生成初始列表（迁移旧配置）；
/// - 修正空的 id / 名称 / 图标，去掉重复 id，保证至少有一个风格；
/// - 保证 lastStyle 指向存在的风格。
pub fn normalize(cfg: &mut Config) {
    if cfg.styles.is_empty() {
        let mut list = crate::styles::builtin_styles();
        for old in cfg.custom_styles.drain(..) {
            if !old.id.trim().is_empty() && !list.iter().any(|s| s.id == old.id) {
                let mut s = old;
                s.builtin = false;
                list.push(s);
            }
        }
        cfg.styles = list;
    }
    cfg.custom_styles.clear();
    if cfg.styles.is_empty() {
        cfg.styles = crate::styles::builtin_styles();
    }
    for (i, s) in cfg.styles.iter_mut().enumerate() {
        if s.id.trim().is_empty() {
            s.id = format!("style-{}", i);
        }
        if s.name.trim().is_empty() {
            s.name = "未命名风格".into();
        }
        if s.icon.trim().is_empty() {
            s.icon = "✦".into();
        }
    }
    let mut seen = std::collections::HashSet::new();
    cfg.styles.retain(|s| seen.insert(s.id.clone()));
    if !cfg.styles.iter().any(|s| s.id == cfg.general.last_style) {
        cfg.general.last_style = cfg.styles[0].id.clone();
    }

    // 模型列表：允许为空（用户还没保存任何模型时，设置里直接显示模型详情页）
    for (i, m) in cfg.models.iter_mut().enumerate() {
        if m.id.trim().is_empty() {
            m.id = format!("model-{}", i + 1);
        }
        if m.name.trim().is_empty() {
            m.name = model_label(&m.api);
        }
    }
    let mut seen_models = std::collections::HashSet::new();
    cfg.models.retain(|m| seen_models.insert(m.id.clone()));
    cfg.active_model = if cfg.models.iter().any(|m| m.id == cfg.active_model) {
        cfg.active_model.clone()
    } else {
        cfg.models.first().map(|m| m.id.clone()).unwrap_or_default()
    };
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
    let mut cfg: Config = read_json(&config_path()).unwrap_or_default();
    normalize(&mut cfg);
    cfg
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

    #[test]
    fn models_stay_empty_until_saved_and_active_stays_valid() {
        // 还没有保存任何模型：列表保持为空，当前模型为空（设置里直接进模型详情页）
        let mut cfg = Config::default();
        cfg.api.model = "deepseek-flash".into();
        normalize(&mut cfg);
        assert!(cfg.models.is_empty());
        assert_eq!(cfg.active_model, "");

        // 重复 id 去重；active_model 失效时回落到第一个
        let mut cfg = Config::default();
        let first = SavedModel { id: "m1".into(), name: "A".into(), api: ApiConfig::default() };
        cfg.models = vec![first.clone(), first];
        cfg.active_model = "gone".into();
        normalize(&mut cfg);
        assert_eq!(cfg.models.len(), 1);
        assert_eq!(cfg.active_model, "m1");

        // 空 id / 空名称补齐
        let mut cfg = Config::default();
        cfg.models = vec![SavedModel {
            id: "  ".into(),
            name: " ".into(),
            api: ApiConfig { model: "qwen-mt-flash".into(), ..Default::default() },
        }];
        cfg.active_model = "model-1".into();
        normalize(&mut cfg);
        assert_eq!(cfg.models[0].id, "model-1");
        assert_eq!(cfg.models[0].name, "qwen-mt-flash");
    }

    #[test]
    fn styles_normalization_migrates_and_keeps_edits() {
        // 旧配置：没有 styles，只有 customStyles → 内置风格 + 旧自定义风格
        let mut cfg = Config::default();
        cfg.general.last_style = "gone".into();
        cfg.custom_styles = vec![crate::styles::Style {
            id: "c1".into(),
            name: "我的风格".into(),
            builtin: false,
            ..Default::default()
        }];
        normalize(&mut cfg);
        assert!(cfg.styles.len() > 1);
        assert_eq!(cfg.styles.first().unwrap().id, "general");
        assert_eq!(cfg.styles.last().unwrap().id, "c1");
        assert!(cfg.custom_styles.is_empty());
        assert_eq!(cfg.general.last_style, cfg.styles[0].id);

        // 已编辑的内置风格（改名）与自定义顺序在下次规范化时保留
        let mut edited = cfg.clone();
        edited.styles[0].name = "通用（改）".into();
        edited.styles.rotate_left(1);
        edited.styles.rotate_right(1);
        edited.styles.swap(0, 1);
        let moved = edited.styles[0].id.clone();
        edited.general.last_style = moved.clone();
        normalize(&mut edited);
        assert_eq!(edited.styles.len(), cfg.styles.len());
        assert_eq!(edited.styles[0].id, moved);
        assert!(edited.styles.iter().any(|s| s.id == "general" && s.name == "通用（改）"));
        assert_eq!(edited.general.last_style, moved);

        // id 重复时去重
        let mut dup = cfg.clone();
        let first = dup.styles[0].clone();
        dup.styles.push(first);
        let before = dup.styles.len();
        normalize(&mut dup);
        assert_eq!(dup.styles.len(), before - 1);
    }
}
