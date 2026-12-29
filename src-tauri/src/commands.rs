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
    pub builtin_styles: Vec<Style>,
    pub langs: Vec<Lang>,
    pub history: Vec<HistoryItem>,
    pub version: &'static str,
    /// 目标语言为「自动」时的界面标签，例如「自动：非中文→中文 / 中文→英文」
    pub auto_rule: String,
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
    }
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: State<'_, AppState>, config: Config) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(config.general.always_on_top);
    }
    autostart::apply(config.general.auto_start, config.general.start_hidden)?;
    config::save(&config)?;
    *state.config.lock().unwrap() = config.clone();
    // 让另一个窗口（主界面 / 小窗）同步最新的风格、语言与外观设置
    let _ = app.emit("config-changed", config);
    Ok(())
}

fn cancel_running(state: &AppState) {
    if let Some(prev) = state.cancel.lock().unwrap().take() {
        prev.store(true, Ordering::SeqCst);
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

    let style = styles::resolve(&cfg.custom_styles, &payload.style_id);
    // 单个词语或短语：翻译模式下给出词典式释义（Qwen MT 接口格式固定，不适用）
    let word_mode = cfg.general.word_detail
        && payload.mode == "translate"
        && cfg.api.format != "qwen-mt"
        && llm::is_single_word(&text);
    let kind = if cfg.api.format == "qwen-mt" {
        if payload.mode == "polish" {
            return Err("Qwen MT 是翻译专用模型，不支持润色；请切换到「翻译」或改用其他模型".into());
        }
        let (source_lang, target_lang, content) =
            llm::build_qwen_mt(&text, &style, &payload.source_lang, &payload.target_lang);
        llm::RequestKind::QwenMt { text: content, source_lang, target_lang }
    } else {
        llm::RequestKind::Chat {
            system: if word_mode {
                llm::build_word_system_prompt(&style, &payload.source_lang, &payload.target_lang, &text)
            } else {
                llm::build_system_prompt(&payload.mode, &style, &payload.source_lang, &payload.target_lang)
            },
            user: if word_mode {
                llm::build_word_user_prompt(&text)
            } else {
                llm::build_user_prompt(&payload.mode, &text)
            },
        }
    };
    let req = ChatRequest {
        base_url: cfg.api.base_url.clone(),
        api_key: cfg.api.api_key.clone(),
        model: cfg.api.model.clone(),
        temperature: cfg.api.temperature,
        kind,
    };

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
        let _ = app2.emit("llm-meta", MetaEvent { id: id2.clone(), word_mode });
        let result = http
            .stream_chat(&req, cancel.clone(), |delta| {
                let _ = app2.emit(
                    "llm-chunk",
                    ChunkEvent {
                        id: id2.clone(),
                        delta: delta.to_string(),
                    },
                );
            })
            .await;

        match result {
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
