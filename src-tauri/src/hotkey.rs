use crate::{commands, inject, AppState};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_D, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, MSG,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST_C_MS: AtomicU64 = AtomicU64::new(0);
static C_HELD: AtomicBool = AtomicBool::new(false);
/// 由本程序自己注入的按键不参与双击判定
pub static SUPPRESS: AtomicBool = AtomicBool::new(false);

const DOUBLE_TAP_MS: u64 = 450;
/// 字母 C 的虚拟键码（windows crate 未导出该常量）
const VK_C_KEY: u32 = 0x43;
/// 判定「重新按下」的阈值：超过它即使没收到 keyup 也视为新的一次按键
const REPRESS_MS: u64 = 700;

static C_DOWN_MS: AtomicU64 = AtomicU64::new(0);
static D_HELD: AtomicBool = AtomicBool::new(false);
static D_DOWN_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::Builder::new()
        .name("translune-hotkey".into())
        .spawn(|| unsafe {
            let hmod = GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default();
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), HINSTANCE(hmod.0), 0);
            let Ok(hook) = hook else {
                eprintln!("[translune] 无法安装键盘钩子");
                return;
            };
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        })
        .ok();
}

/// 判断这是否是一次新的按下：过滤按住不放产生的自动重复，并容忍丢失的 keyup
fn fresh_press(held: &AtomicBool, down_ms: &AtomicU64) -> bool {
    let now = now_ms();
    if held.load(Ordering::SeqCst) && now.saturating_sub(down_ms.load(Ordering::SeqCst)) < REPRESS_MS {
        return false;
    }
    held.store(true, Ordering::SeqCst);
    down_ms.store(now, Ordering::SeqCst);
    true
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kbd = *(lparam.0 as *const KBDLLHOOKSTRUCT);
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let vk = kbd.vkCode;

        if vk == VK_C_KEY {
            if is_up {
                C_HELD.store(false, Ordering::SeqCst);
            } else if is_down && fresh_press(&C_HELD, &C_DOWN_MS) {
                let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                if ctrl && !alt && !SUPPRESS.load(Ordering::SeqCst) && !our_window_is_foreground() {
                    let now = now_ms();
                    let last = LAST_C_MS.swap(now, Ordering::SeqCst);
                    if now.saturating_sub(last) <= DOUBLE_TAP_MS {
                        LAST_C_MS.store(0, Ordering::SeqCst);
                        on_double_copy();
                    }
                }
            }
        } else if vk == VK_D.0 as u32 {
            if is_up {
                D_HELD.store(false, Ordering::SeqCst);
            } else if is_down && fresh_press(&D_HELD, &D_DOWN_MS) {
                let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
                let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                if ctrl && shift && !alt && !SUPPRESS.load(Ordering::SeqCst) {
                    if let Some(app) = APP.get() {
                        let app = app.clone();
                        std::thread::spawn(move || commands::show_main(&app));
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}

fn our_window_is_foreground() -> bool {
    let Some(app) = APP.get() else { return false };
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let fg = unsafe { GetForegroundWindow().0 as isize };
    let ours = state.our_hwnd.load(Ordering::SeqCst);
    let quick = state.quick_hwnd.load(Ordering::SeqCst);
    fg != 0 && (fg == ours || fg == quick)
}

/// 主界面当前是否处于「已打开」状态：可见且没有最小化
fn main_is_open(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false)
}

fn on_double_copy() {
    let Some(app) = APP.get().cloned() else { return };
    // 此刻前台仍是来源软件，先记住它的窗口句柄，稍后用于回填
    let prev = inject::foreground_hwnd();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let mut text = inject::read_clipboard_text();
        if text.trim().is_empty() {
            std::thread::sleep(Duration::from_millis(130));
            text = inject::read_clipboard_text();
        }
        if let Some(state) = app.try_state::<AppState>() {
            state.prev_hwnd.store(prev, Ordering::SeqCst);
        }
        // 主界面已打开（可见且未最小化）时直接显示主界面；主界面在托盘里或已最小化时只弹出小窗
        if main_is_open(&app) {
            if let Some(q) = app.get_webview_window("quick") {
                let _ = q.hide();
            }
            // 注意：emit_to 只投递给注册时指定了窗口标签的监听器，页面用默认 listen 收不到，
            // 所以这里用全局 emit + 各自独立的事件名
            let _ = app.emit("main-capture", text);
            commands::show_main(&app);
        } else {
            let _ = app.emit("quick-capture", text);
            commands::show_quick(&app);
        }
    });
}
