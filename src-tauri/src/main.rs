#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod commands;
mod config;
mod context_menu;
mod hotkey;
mod inject;
mod langs;
mod llm;
mod styles;
mod tray;

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub struct AppState {
    pub config: Mutex<config::Config>,
    pub history: Mutex<Vec<config::HistoryItem>>,
    /// 唤醒前的前台窗口，用于把结果回填到原软件
    pub prev_hwnd: AtomicIsize,
    pub our_hwnd: AtomicIsize,
    /// 唤醒小窗的窗口句柄
    pub quick_hwnd: AtomicIsize,
    pub cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub http: llm::LlmClient,
}

fn main() {
    tauri::Builder::default()
        // 必须最先注册：程序已在运行时再次启动（快捷方式、任务栏图标等），
        // 不再开第二个进程，而是让已有实例显示主界面
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(quick) = app.get_webview_window("quick") {
                let _ = quick.hide();
            }
            commands::show_main(app);
        }))
        .setup(|app| {
            config::init_dir(app.path().app_config_dir().ok());
            let cfg = config::load();
            let history = config::load_history();

            app.manage(AppState {
                config: Mutex::new(cfg.clone()),
                history: Mutex::new(history),
                prev_hwnd: AtomicIsize::new(0),
                our_hwnd: AtomicIsize::new(0),
                quick_hwnd: AtomicIsize::new(0),
                cancel: Mutex::new(None),
                http: llm::LlmClient::new(),
            });

            if let Some(window) = app.get_webview_window("main") {
                let hwnd = inject::hwnd_of(&window);
                if hwnd != 0 {
                    app.state::<AppState>().our_hwnd.store(hwnd, Ordering::SeqCst);
                    inject::round_corners(hwnd);
                }
                let _ = window.set_always_on_top(cfg.general.always_on_top);
                // 小屏幕或高缩放下放不下时，按工作区缩小并居中
                inject::fit_to_work_area(&window, inject::MAIN_MIN_SIZE, true);
                let hidden_arg = std::env::args().any(|a| a == "--hidden");
                if cfg.general.start_hidden || hidden_arg {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            // 唤醒小窗：始终隐藏，由全局热键在光标附近弹出
            let quick = tauri::WebviewWindowBuilder::new(app, "quick", tauri::WebviewUrl::App("quick.html".into()))
                .title("Translune")
                .inner_size(540.0, 470.0)
                .min_inner_size(380.0, 320.0)
                .decorations(false)
                .shadow(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(true)
                .visible(false)
                .build()?;
            let quick_hwnd = inject::hwnd_of(&quick);
            if quick_hwnd != 0 {
                app.state::<AppState>().quick_hwnd.store(quick_hwnd, Ordering::SeqCst);
                inject::round_corners(quick_hwnd);
            }

            hotkey::apply(&cfg.shortcuts);
            hotkey::start(app.handle().clone());
            context_menu::set_enabled(cfg.general.context_menu);
            context_menu::start(app.handle().clone());
            tray::setup(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::default_config,
            commands::get_system_theme,
            commands::save_config,
            commands::start_task,
            commands::cancel_task,
            commands::test_connection,
            commands::get_history,
            commands::delete_history,
            commands::clear_history,
            commands::copy_text,
            commands::replace_selection,
            commands::hide_window,
            commands::hide_quick,
            commands::open_in_main,
            commands::minimize_window,
            commands::quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("Translune 启动失败");
}
