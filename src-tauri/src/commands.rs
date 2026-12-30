use crate::autostart;
use crate::config::{self, ApiConfig, Config, HistoryItem};
use crate::inject;
use crate::langs::{self, Lang};
use crate::llm::{self, ChatRequest};
use crate::styles::{self, Style};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub config: Config,
    /// 默认的内置风格，供「恢复默认风格」使用
    pub builtin_styles: Vec<Style>,
    pub langs: Vec<Lang>,
    pub history: Vec<HistoryItem>,
    pub version: &'static str,
    /// 目标语言为「自动」时的界面标签，例如「自动：非中文→中文 / 中文→英文」
    pub auto_rule: String,
    /// 默认快捷键，供「恢复默认」使用
    pub default_shortcuts: config::ShortcutConfig,
    /// 当前系统外观（"dark" / "light"），供「跟随系统」主题使用
    pub system_theme: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPayload {
    pub mode: String,
    pub style_id: String,
    pub source_lang: String,
    pub target_lang: String,
    pub text: String,
}

#[derive(Serialize, Clone)]
struct MetaEvent {
    id: String,
    word_mode: bool,
}

#[derive(Serialize, Clone)]
struct ChunkEvent {
    id: String,
    delta: String,
}

#[derive(Serialize, Clone)]
struct DoneEvent {
    id: String,
    text: String,
    cancelled: bool,
    elapsed_ms: u128,
}

#[derive(Serialize, Clone)]
struct ErrorEvent {
    id: String,
    message: String,
}

#[derive(Serialize)]
pub struct TestResult {
    ok: bool,
    message: String,
    latency_ms: u128,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        // 换到更小的显示器或缩放变大后放不下时，按工作区缩小（不改变位置）
        inject::fit_to_work_area(&w, inject::MAIN_MIN_SIZE, false);
        let _ = w.unminimize();
        let _ = w.show();
        if let Some(state) = app.try_state::<AppState>() {
            let h = state.our_hwnd.load(Ordering::SeqCst);
            if h != 0 {
                inject::force_foreground(h);
            }
        }
        let _ = w.set_focus();
    }
}

/// 在光标附近弹出唤醒小窗
pub fn show_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        inject::place_quick_window(&w);
        let _ = w.unminimize();
        let _ = w.show();
        if let Some(state) = app.try_state::<AppState>() {
            let h = state.quick_hwnd.load(Ordering::SeqCst);
            if h != 0 {
                inject::force_foreground(h);
            }
        }
        let _ = w.set_focus();
    }
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> Bootstrap {
    Bootstrap {
        config: state.config.lock().unwrap().clone(),
        builtin_styles: styles::builtin_styles(),
        langs: langs::all(),
        history: state.history.lock().unwrap().clone(),
        version: env!("CARGO_PKG_VERSION"),
        auto_rule: langs::auto_target_rule().1,
        default_shortcuts: config::ShortcutConfig::default(),
        system_theme: config::system_theme().to_string(),
    }
}

/// 当前系统外观，供「跟随系统」主题在运行期间刷新
#[tauri::command]
pub fn get_system_theme() -> String {
    config::system_theme().to_string()
}

/// 出厂默认配置（模型 API 同样为默认值），供「恢复默认设置」使用；
/// 调用方自行决定保留哪些部分（例如保留模型 API）。
#[tauri::command]
pub fn default_config() -> Config {
    let mut cfg = Config::default();
    config::normalize(&mut cfg);
    cfg
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: State<'_, AppState>, mut config: Config) -> Result<(), String> {
    config::normalize(&mut config);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(config.general.always_on_top);
    }
    autostart::apply(config.general.auto_start, config.general.start_hidden)?;
    config::save(&config)?;
    *state.config.lock().unwrap() = config.clone();
    // 快捷键立即生效（全局唤醒 / 显示主窗口）
    crate::hotkey::apply(&config.shortcuts);
    crate::context_menu::set_enabled(config.general.context_menu);
    // 让另一个窗口（主界面 / 小窗）同步最新的风格、快捷键、语言与外观设置
    let _ = app.emit("config-changed", config);
    Ok(())
}

fn cancel_running(state: &AppState) {
    if let Some(prev) = state.cancel.lock().unwrap().take() {
        prev.store(true, Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone)]
struct ModelSwitchedEvent {
    from: String,
    to: String,
}

/// 按给定的 API 配置构造请求；返回（请求, 是否为词语释义模式）
fn build_request(
    api: &ApiConfig,
    word_detail: bool,
    payload: &TaskPayload,
    style: &Style,
    text: &str,
) -> Result<(ChatRequest, bool), String> {
    // 单个词语或短语：翻译模式下给出词典式释义（Qwen MT 接口格式固定，不适用）
    let word_mode = word_detail
        && payload.mode == "translate"
        && api.format != "qwen-mt"
        && llm::is_single_word(text);
    let kind = if api.format == "qwen-mt" {
        if payload.mode == "polish" {
            return Err("Qwen MT 是翻译专用模型，不支持润色；请切换到「翻译」或改用其他模型".into());
        }
        let (source_lang, target_lang, content) =
            llm::build_qwen_mt(text, style, &payload.source_lang, &payload.target_lang);
        llm::RequestKind::QwenMt { text: content, source_lang, target_lang }
    } else {
        llm::RequestKind::Chat {
            system: if word_mode {
                llm::build_word_system_prompt(style, &payload.source_lang, &payload.target_lang, text)
            } else {
                llm::build_system_prompt(&payload.mode, style, &payload.source_lang, &payload.target_lang)
            },
            user: if word_mode {
                llm::build_word_user_prompt(text)
            } else {
                llm::build_user_prompt(&payload.mode, text)
            },
        }
    };
    Ok((
        ChatRequest {
            base_url: api.base_url.clone(),
            api_key: api.api_key.clone(),
            model: api.model.clone(),
            temperature: api.temperature,
            kind,
        },
        word_mode,
    ))
}

fn model_display_name(api: &ApiConfig) -> String {
    if api.model.trim().is_empty() {
        "当前模型".into()
    } else {
        api.model.clone()
    }
}

#[tauri::command]
pub fn start_task(app: AppHandle, state: State<'_, AppState>, payload: TaskPayload) -> Result<String, String> {
    let text = payload.text.clone();
    if text.trim().is_empty() {
        return Err("请输入要处理的文本".into());
    }
    let cfg = state.config.lock().unwrap().clone();
    if cfg.api.base_url.trim().is_empty() {
        return Err("尚未配置模型 API，请先在设置中填写 Base URL".into());
    }
    if cfg.api.model.trim().is_empty() {
        return Err("尚未配置模型名称，请先在设置中填写模型".into());
    }

    let style = styles::resolve(&cfg.styles, &payload.style_id);

    // 候选模型：当前模型排第一；开启「自动切换模型」时，其余已保存的模型依次作为后备
    let mut candidates: Vec<(String, String, ApiConfig)> = vec![(
        cfg.active_model.clone(),
        model_display_name(&cfg.api),
        cfg.api.clone(),
    )];
    if cfg.general.auto_switch_model {
        for m in &cfg.models {
            if m.id == cfg.active_model {
                continue;
            }
            if m.api.base_url.trim().is_empty() || m.api.model.trim().is_empty() {
                continue;
            }
            let name = if m.name.trim().is_empty() { m.api.model.clone() } else { m.name.clone() };
            candidates.push((m.id.clone(), name, m.api.clone()));
        }
    }
    let word_detail = cfg.general.word_detail;

    cancel_running(&state);
    let cancel = Arc::new(AtomicBool::new(false));
    *state.cancel.lock().unwrap() = Some(cancel.clone());

    let id = format!("t{}", now_ms());
    let app2 = app.clone();
    let id2 = id.clone();
    let http = state.http.clone();
    let meta = payload;
    let style_name = style.name.clone();

    tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        let mut outcome: Result<llm::StreamOutcome, String> = Err("没有可用的模型".into());
        let mut used = 0usize;
        let mut switched_from: Option<String> = None;

        for (i, (_mid, mname, api)) in candidates.iter().enumerate() {
            let (req, word_mode) = match build_request(api, word_detail, &meta, &style, &text) {
                Ok(v) => v,
                Err(e) => {
                    // 这个模型不支持当前任务（例如 Qwen MT 不能润色）：换下一个
                    if i + 1 < candidates.len() {
                        if switched_from.is_none() {
                            switched_from = Some(mname.clone());
                        }
                        continue;
                    }
                    outcome = Err(e);
                    break;
                }
            };
            let _ = app2.emit("llm-meta", MetaEvent { id: id2.clone(), word_mode });
            let emitted = Arc::new(AtomicBool::new(false));
            let app3 = app2.clone();
            let id3 = id2.clone();
            let emitted2 = emitted.clone();
            let result = http
                .stream_chat(&req, cancel.clone(), move |delta| {
                    emitted2.store(true, Ordering::SeqCst);
                    let _ = app3.emit(
                        "llm-chunk",
                        ChunkEvent {
                            id: id3.clone(),
                            delta: delta.to_string(),
                        },
                    );
                })
                .await;
            match result {
                Ok(ok) => {
                    outcome = Ok(ok);
                    used = i;
                    break;
                }
                Err(message) => {
                    // 只有在还没输出任何内容时才切换，避免两次输出被拼在一起
                    let can_switch = i + 1 < candidates.len()
                        && !emitted.load(Ordering::SeqCst)
                        && llm::is_model_unavailable(&message);
                    if !can_switch {
                        outcome = Err(message);
                        break;
                    }
                    if switched_from.is_none() {
                        switched_from = Some(mname.clone());
                    }
                }
            }
        }

        // 自动切换成功：把新模型设为当前并落盘，通知界面
        if used > 0 {
            let (mid, mname, api) = &candidates[used];
            let state = app2.state::<AppState>();
            let snapshot = {
                let mut c = state.config.lock().unwrap();
                c.api = api.clone();
                c.active_model = mid.clone();
                let _ = config::save(&c);
                c.clone()
            };
            let _ = app2.emit("config-changed", snapshot);
            let _ = app2.emit(
                "model-switched",
                ModelSwitchedEvent {
                    from: switched_from.clone().unwrap_or_default(),
                    to: mname.clone(),
                },
            );
        }

        match outcome {
            Ok(outcome) => {
                if !outcome.cancelled && !outcome.text.trim().is_empty() {
                    let state = app2.state::<AppState>();
                    let snapshot = {
                        let mut items = state.history.lock().unwrap();
                        items.insert(
                            0,
                            HistoryItem {
                                id: id2.clone(),
                                time: (now_ms() / 1000) as u64,
                                mode: meta.mode.clone(),
                                style_id: meta.style_id.clone(),
                                style_name: style_name.clone(),
                                source_lang: meta.source_lang.clone(),
                                target_lang: meta.target_lang.clone(),
                                source: meta.text.clone(),
                                result: outcome.text.clone(),
                            },
                        );
                        items.truncate(config::HISTORY_LIMIT);
                        items.clone()
                    };
                    let _ = config::save_history(&snapshot);
                }
                let _ = app2.emit(
                    "llm-done",
                    DoneEvent {
                        id: id2,
                        text: outcome.text,
                        cancelled: outcome.cancelled,
                        elapsed_ms: started.elapsed().as_millis(),
                    },
                );
            }
            Err(message) => {
                let _ = app2.emit(
                    "llm-error",
                    ErrorEvent {
                        id: id2,
                        message,
                    },
                );
            }
        }
    });

    Ok(id)
}

#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>) {
    cancel_running(&state);
}

#[tauri::command]
pub async fn test_connection(state: State<'_, AppState>, api: ApiConfig) -> Result<TestResult, String> {
    if api.base_url.trim().is_empty() || api.model.trim().is_empty() {
        return Ok(TestResult {
            ok: false,
            message: "请先填写 Base URL 与模型名称".into(),
            latency_ms: 0,
        });
    }
    let kind = if api.format == "qwen-mt" {
        llm::RequestKind::QwenMt { text: "你好".into(), source_lang: "auto".into(), target_lang: "English".into() }
    } else {
        llm::RequestKind::Chat {
            system: "You are a connectivity check. Reply with the single word OK.".into(),
            user: "ping".into(),
        }
    };
    let req = ChatRequest { base_url: api.base_url, api_key: api.api_key, model: api.model, temperature: 0.0, kind };
    let started = Instant::now();
    let http = state.http.clone();
    let result = http.chat_once(&req).await;
    Ok(TestResult {
        ok: result.is_ok(),
        message: match result {
            Ok(reply) => format!("连接成功，模型回复：{}", reply.trim().chars().take(60).collect::<String>()),
            Err(e) => e,
        },
        latency_ms: started.elapsed().as_millis(),
    })
}

#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Vec<HistoryItem> {
    state.history.lock().unwrap().clone()
}

#[tauri::command]
pub fn delete_history(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let snapshot = {
        let mut items = state.history.lock().unwrap();
        items.retain(|i| i.id != id);
        items.clone()
    };
    config::save_history(&snapshot)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.history.lock().unwrap().clear();
    config::save_history(&[])
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    inject::write_clipboard_text(&text)
}

/// 把结果写回唤醒前的窗口：隐藏自身 → 还原前台 → 剪贴板 + Ctrl+V
#[tauri::command(async)]
pub fn replace_selection(app: AppHandle, state: State<'_, AppState>, text: String) -> Result<(), String> {
    let target = state.prev_hwnd.load(Ordering::SeqCst);
    if target == 0 {
        return Err("NO_TARGET".into());
    }
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
    inject::write_clipboard_text(&text)?;
    if !inject::force_foreground(target) {
        std::thread::sleep(Duration::from_millis(180));
        if !inject::force_foreground(target) {
            return Err("FOCUS_FAILED".into());
        }
    }
    std::thread::sleep(Duration::from_millis(180));
    inject::send_ctrl_v();
    Ok(())
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

#[tauri::command]
pub fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
}

/// 把小窗里的文本交给主界面处理，并显示主界面
#[tauri::command]
pub fn open_in_main(app: AppHandle, text: String) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
    let _ = app.emit("open-in-main", text);
    show_main(&app);
}

#[tauri::command]
pub fn minimize_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
