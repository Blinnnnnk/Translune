use crate::config::ShortcutConfig;
use crate::{commands, inject, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, MSG,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
/// 由本程序自己注入的按键不参与全局快捷键判定
pub static SUPPRESS: AtomicBool = AtomicBool::new(false);

const DOUBLE_TAP_MS: u64 = 450;
/// 判定「重新按下」的阈值：超过它即使没收到 keyup 也视为新的一次按键
const REPRESS_MS: u64 = 700;

const VK_CTRL: u32 = 0x11;
const VK_ALT: u32 = 0x12;
const VK_SHIFT: u32 = 0x10;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_C: u32 = 0x43;

/// 全局快捷键绑定
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    /// 连按两次「修饰键 + 按键」：如 DoubleCtrl+C、DoubleCtrl+Shift+D
    Double { ctrl: bool, alt: bool, shift: bool, win: bool, key: u32 },
    /// 组合键：如 Ctrl+Shift+D
    Combo { ctrl: bool, alt: bool, shift: bool, win: bool, vk: u32 },
}

impl Binding {
    fn key(&self) -> u32 {
        match self {
            Binding::Double { key, .. } => *key,
            Binding::Combo { vk, .. } => *vk,
        }
    }
}

struct HookState {
    wake: Option<Binding>,
    show: Option<Binding>,
    wake_held: bool,
    wake_down_ms: u64,
    show_held: bool,
    show_down_ms: u64,
    last_tap_ms: u64,
}

static HOOK: Mutex<HookState> = Mutex::new(HookState {
    wake: None,
    show: None,
    wake_held: false,
    wake_down_ms: 0,
    show_held: false,
    show_down_ms: 0,
    last_tap_ms: 0,
});

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn key_down(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// 把按键名转成虚拟键码（A–Z、0–9、F1–F24、常用功能键与标点）
fn parse_vk(token: &str) -> Option<u32> {
    let t = token.trim();
    if t.chars().count() == 1 {
        let c = t.chars().next().unwrap().to_ascii_uppercase();
        return match c {
            'A'..='Z' => Some(c as u32),
            '0'..='9' => Some(c as u32),
            ' ' => Some(0x20),
            ',' => Some(0xBC),
            '.' => Some(0xBE),
            '/' => Some(0xBF),
            ';' => Some(0xBA),
            '\'' => Some(0xDE),
            '[' => Some(0xDB),
            ']' => Some(0xDD),
            '\\' => Some(0xDC),
            '-' => Some(0xBD),
            '=' => Some(0xBB),
            '`' => Some(0xC0),
            _ => None,
        };
    }
    let up = t.to_ascii_uppercase();
    match up.as_str() {
        "SPACE" => Some(0x20),
        "ENTER" | "RETURN" => Some(0x0D),
        "TAB" => Some(0x09),
        "ESC" | "ESCAPE" => Some(0x1B),
        "BACKSPACE" => Some(0x08),
        "DELETE" | "DEL" => Some(0x2E),
        "INSERT" | "INS" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" | "PGUP" => Some(0x21),
        "PAGEDOWN" | "PGDN" => Some(0x22),
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        "COMMA" => Some(0xBC),
        "PERIOD" => Some(0xBE),
        "SLASH" => Some(0xBF),
        "SEMICOLON" => Some(0xBA),
        "MINUS" => Some(0xBD),
        "EQUAL" => Some(0xBB),
        "BACKQUOTE" => Some(0xC0),
        "BACKSLASH" => Some(0xDC),
        "BRACKETLEFT" => Some(0xDB),
        "BRACKETRIGHT" => Some(0xDD),
        "QUOTE" => Some(0xDE),
        s if s.starts_with('F') && s.len() <= 3 => s[1..]
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=24).contains(n))
            .map(|n| 0x70 + n - 1),
        _ => None,
    }
}

/// 把修饰键名解析成标志位；遇到非修饰键返回 None
fn parse_modifiers(parts: &[&str]) -> Option<(bool, bool, bool, bool)> {
    let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "win" | "super" | "meta" => win = true,
            _ => return None,
        }
    }
    Some((ctrl, alt, shift, win))
}

/// 解析快捷键字符串：全局快捷键支持 "Ctrl+Alt+T" 这类组合键，
/// 唤醒快捷键另外支持 "DoubleCtrl+C"、"DoubleCtrl+Shift+D"（连按两次同一组合键）。
pub fn parse_binding(input: &str) -> Option<Binding> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    let is_double = t.to_ascii_lowercase().starts_with("double");
    let body = if is_double { &t[6..] } else { t };
    let parts: Vec<&str> = body.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let (key_tok, mods) = parts.split_last().unwrap();
    let (ctrl, alt, shift, win) = parse_modifiers(mods)?;
    let vk = parse_vk(key_tok)?;
    if [VK_CTRL, VK_ALT, VK_SHIFT, VK_LWIN, VK_RWIN].contains(&vk) {
        return None;
    }
    if is_double {
        return Some(Binding::Double { ctrl, alt, shift, win, key: vk });
    }
    Some(Binding::Combo { ctrl, alt, shift, win, vk })
}

fn modifiers_match(ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
    key_down(VK_CTRL) == ctrl
        && key_down(VK_ALT) == alt
        && key_down(VK_SHIFT) == shift
        && (key_down(VK_LWIN) || key_down(VK_RWIN)) == win
}

/// 应用快捷键配置（启动时与保存设置时调用）
pub fn apply(shortcuts: &ShortcutConfig) {
    let wake = parse_binding(&shortcuts.wake);
    let show = match parse_binding(&shortcuts.show) {
        Some(b @ Binding::Combo { .. }) => Some(b),
        _ => None,
    };
    if let Ok(mut st) = HOOK.lock() {
        st.wake = wake;
        st.show = show;
        st.wake_held = false;
        st.wake_down_ms = 0;
        st.show_held = false;
        st.show_down_ms = 0;
        st.last_tap_ms = 0;
    }
    SUPPRESS.store(false, Ordering::SeqCst);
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

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kbd = *(lparam.0 as *const KBDLLHOOKSTRUCT);
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let vk = kbd.vkCode;

        if (is_down || is_up) && !SUPPRESS.load(Ordering::SeqCst) {
            let mut fire_show = false;
            let mut fire_wake: Option<bool> = None; // Some(需要先模拟 Ctrl+C 复制选中文字)
            let now = now_ms();
            if let Ok(mut st) = HOOK.lock() {
                if vk == st.show.as_ref().map(|b| b.key()).unwrap_or(0) {
                    if let Some(Binding::Combo { ctrl, alt, shift, win, .. }) = st.show.clone() {
                        if is_up {
                            st.show_held = false;
                        } else if !st.show_held || now.saturating_sub(st.show_down_ms) >= REPRESS_MS {
                            st.show_held = true;
                            st.show_down_ms = now;
                            if modifiers_match(ctrl, alt, shift, win) {
                                fire_show = true;
                            }
                        }
                    }
                }
                match st.wake.clone() {
                    Some(Binding::Combo { ctrl, alt, shift, win, vk: kv }) if vk == kv => {
                        if is_up {
                            st.wake_held = false;
                        } else if !st.wake_held || now.saturating_sub(st.wake_down_ms) >= REPRESS_MS {
                            st.wake_held = true;
                            st.wake_down_ms = now;
                            if modifiers_match(ctrl, alt, shift, win) && !our_window_is_foreground() {
                                // 快捷键本身就是 Ctrl+C 时，系统已经复制了选中的文字
                                let already_copied = ctrl && !alt && !shift && !win && kv == VK_C;
                                fire_wake = Some(!already_copied);
                            }
                        }
                    }
                    Some(Binding::Double { ctrl, alt, shift, win, key }) if vk == key => {
                        if is_up {
                            st.wake_held = false;
                        } else if !st.wake_held || now.saturating_sub(st.wake_down_ms) >= REPRESS_MS {
                            st.wake_held = true;
                            st.wake_down_ms = now;
                            // 修饰键按住的连按：例如按住 Ctrl 连按两次 D
                            if modifiers_match(ctrl, alt, shift, win) && !our_window_is_foreground() {
                                let last = st.last_tap_ms;
                                if now.saturating_sub(last) <= DOUBLE_TAP_MS {
                                    st.last_tap_ms = 0;
                                    // 连按两次 Ctrl+C 时，第二次 Ctrl+C 已经由系统复制了选中文字
                                    let already_copied = ctrl && !alt && !shift && !win && key == VK_C;
                                    fire_wake = Some(!already_copied);
                                } else {
                                    st.last_tap_ms = now;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if fire_show {
                if let Some(app) = APP.get() {
                    let app = app.clone();
                    std::thread::spawn(move || commands::show_main(&app));
                }
            }
            if let Some(need_copy) = fire_wake {
                trigger_wake(need_copy);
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

/// 把文字交给界面：主界面已打开（可见且未最小化）时直接显示主界面；否则只弹出小窗。
/// mode 为 Some("translate" / "polish") 时，界面会先切到对应模式再处理这段文字。
pub fn deliver(app: &AppHandle, text: String, prev: isize, mode: Option<&str>) {
    if let Some(state) = app.try_state::<AppState>() {
        state.prev_hwnd.store(prev, Ordering::SeqCst);
    }
    let payload = match mode {
        Some(m) => serde_json::json!({ "text": text, "mode": m }),
        None => serde_json::json!(text),
    };
    if main_is_open(app) {
        if let Some(q) = app.get_webview_window("quick") {
            let _ = q.hide();
        }
        // 注意：emit_to 只投递给注册时指定了窗口标签的监听器，页面用默认 listen 收不到，
        // 所以这里用全局 emit + 各自独立的事件名
        let _ = app.emit("main-capture", payload);
        commands::show_main(app);
    } else {
        let _ = app.emit("quick-capture", payload);
        commands::show_quick(app);
    }
}

/// 触发唤醒：记住前台窗口，读取（或先模拟 Ctrl+C 复制）选中的文字，再显示主界面或小窗
fn trigger_wake(need_copy: bool) {
    let Some(app) = APP.get().cloned() else { return };
    // 此刻前台仍是来源软件，先记住它的窗口句柄，稍后用于回填
    let prev = inject::foreground_hwnd();
    std::thread::spawn(move || {
        if need_copy {
            // 自定义快捷键唤醒时，先复制当前选中的文字。
            // 此刻用户多半还按着快捷键的修饰键，必须先松开，否则注入的 Ctrl+C 会带上这些修饰键而失效。
            std::thread::sleep(Duration::from_millis(30));
            inject::copy_selection();
            std::thread::sleep(Duration::from_millis(90));
        } else {
            std::thread::sleep(Duration::from_millis(150));
        }
        // 复制可能需要一点时间：轮询剪贴板直到拿到文字
        let mut text = String::new();
        for _ in 0..8 {
            text = inject::read_clipboard_text();
            if !text.trim().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(70));
        }
        deliver(&app, text, prev, None);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_double_tap_wake_binding() {
        assert_eq!(
            parse_binding("DoubleCtrl+C"),
            Some(Binding::Double { ctrl: true, alt: false, shift: false, win: false, key: VK_C })
        );
        // 大小写与空格不敏感
        assert!(matches!(parse_binding("  doublectrl+v "), Some(Binding::Double { key: 0x56, .. })));
        // 任意「修饰键 + 按键」都能录成连按：Ctrl+D+D、Ctrl+Shift+D+D、Alt+F2+F2
        assert_eq!(
            parse_binding("DoubleCtrl+D"),
            Some(Binding::Double { ctrl: true, alt: false, shift: false, win: false, key: 0x44 })
        );
        assert_eq!(
            parse_binding("DoubleCtrl+Shift+D"),
            Some(Binding::Double { ctrl: true, alt: false, shift: true, win: false, key: 0x44 })
        );
        assert!(matches!(parse_binding("DoubleAlt+F2"), Some(Binding::Double { alt: true, key: 0x71, .. })));
        // 缺少按键或修饰键
        assert_eq!(parse_binding("DoubleCtrl"), None);
        assert_eq!(parse_binding("DoubleC"), None);
        assert_eq!(parse_binding("DoubleCtrl+Shift"), None);
        assert_eq!(parse_binding("DoubleFoo+D"), None);
    }

    #[test]
    fn parses_global_combo_bindings() {
        assert_eq!(
            parse_binding("Ctrl+Alt+T"),
            Some(Binding::Combo { ctrl: true, alt: true, shift: false, win: false, vk: 0x54 })
        );
        assert_eq!(
            parse_binding("Ctrl+Shift+D"),
            Some(Binding::Combo { ctrl: true, alt: false, shift: true, win: false, vk: 0x44 })
        );
        assert_eq!(
            parse_binding("Ctrl+Space"),
            Some(Binding::Combo { ctrl: true, alt: false, shift: false, win: false, vk: 0x20 })
        );
        // 全局快捷键必须带修饰键
        assert_eq!(parse_binding("T"), None);
        assert_eq!(parse_binding(""), None);
        assert_eq!(parse_binding("Ctrl+"), None);
        // 主键不能是修饰键本身
        assert_eq!(parse_binding("Ctrl+Shift"), None);
        assert_eq!(parse_binding("Foo+T"), None);
    }

    #[test]
    fn window_shortcut_defaults_are_valid_accelerators() {
        let d = ShortcutConfig::default();
        assert_eq!(d.wake, "DoubleCtrl+C");
        assert_eq!(d.show, "Ctrl+Shift+D");
        assert_eq!(d.replace, "Ctrl+Enter");
        // 所有默认值都能被前端与后端理解的基本形状：非空且不含空白
        for v in [&d.wake, &d.show, &d.replace, &d.rerun, &d.toggle_mode, &d.copy, &d.history, &d.settings, &d.hide] {
            assert!(!v.trim().is_empty());
        }
    }
}
