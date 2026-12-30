use std::ffi::c_void;
use windows::Win32::Foundation::{BOOL, HWND, POINT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C,
    VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};

fn to_hwnd(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

fn from_hwnd(h: HWND) -> isize {
    h.0 as isize
}

/// 取 Tauri 窗口的原生 HWND
pub fn hwnd_of(window: &tauri::WebviewWindow) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle() {
        Ok(h) => match h.as_raw() {
            RawWindowHandle::Win32(w) => w.hwnd.get() as isize,
            _ => 0,
        },
        Err(_) => 0,
    }
}

pub fn foreground_hwnd() -> isize {
    unsafe { from_hwnd(GetForegroundWindow()) }
}

/// 强制把指定窗口提到前台（绕过 Windows 的前台锁定）
pub fn force_foreground(target: isize) -> bool {
    if target == 0 {
        return false;
    }
    unsafe {
        let h = to_hwnd(target);
        let fg = GetForegroundWindow();
        if from_hwnd(fg) == target {
            return true;
        }
        let our_tid = GetCurrentThreadId();
        let fg_tid = GetWindowThreadProcessId(fg, None);
        let _ = AttachThreadInput(our_tid, fg_tid, BOOL(1));
        let ok = SetForegroundWindow(h).as_bool();
        let _ = BringWindowToTop(h);
        let _ = AttachThreadInput(our_tid, fg_tid, BOOL(0));
        ok || from_hwnd(GetForegroundWindow()) == target
    }
}

unsafe fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

unsafe fn send_combo(modifier: VIRTUAL_KEY, key: VIRTUAL_KEY) {
    let inputs = [
        key_input(modifier, false),
        key_input(key, false),
        key_input(key, true),
        key_input(modifier, true),
    ];
    SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
}

pub fn send_ctrl_v() {
    unsafe { send_combo(VK_CONTROL, VK_V) }
}

/// 模拟 Ctrl+C（由全局快捷键唤醒时复制选中的文字）。注入期间暂停全局快捷键判定。
pub fn send_ctrl_c() {
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    crate::hotkey::SUPPRESS.store(true, Ordering::SeqCst);
    unsafe { send_combo(VK_CONTROL, VK_C) }
    std::thread::sleep(Duration::from_millis(80));
    crate::hotkey::SUPPRESS.store(false, Ordering::SeqCst);
}

/// 复制选中文字前必须先松开的修饰键（左右键分别处理）
const MODIFIER_KEYS: [VIRTUAL_KEY; 11] = [
    VK_CONTROL,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_MENU,
    VK_LMENU,
    VK_RMENU,
    VK_SHIFT,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LWIN,
    VK_RWIN,
];

/// 是否还有修饰键被物理按住
pub fn modifiers_held() -> bool {
    MODIFIER_KEYS.iter().any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 })
}

/// 强制松开仍被按住的修饰键。
/// 唤醒快捷键改成 Ctrl+Alt+T、Ctrl+Shift+D 之类时，用户此刻还按着修饰键，
/// 直接注入 Ctrl+C 会变成 Ctrl+Alt+C / Ctrl+Shift+C，复制不到选中的文字。
pub fn release_modifiers() {
    let inputs: Vec<INPUT> = MODIFIER_KEYS.iter().map(|vk| unsafe { key_input(*vk, true) }).collect();
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32); }
}

/// 复制当前选中的文字：先等用户松开修饰键，再强制松开，最后模拟 Ctrl+C。
pub fn copy_selection() {
    for _ in 0..30 {
        if !modifiers_held() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    release_modifiers();
    std::thread::sleep(std::time::Duration::from_millis(25));
    send_ctrl_c();
}

pub fn read_clipboard_text() -> String {
    match arboard::Clipboard::new() {
        Ok(mut cb) => cb.get_text().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("无法访问剪贴板：{e}"))?;
    cb.set_text(text.to_string()).map_err(|e| format!("无法写入剪贴板：{e}"))
}

pub fn cursor_position() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        Some((pt.x, pt.y))
    }
}

/// 小窗位置：以光标为中心、略低于光标，并限制在所在显示器的工作区内。
/// `work` 为 (left, top, right, bottom)，均为物理像素。
pub fn quick_window_origin(cursor: (i32, i32), size: (i32, i32), work: (i32, i32, i32, i32)) -> (i32, i32) {
    let (cx, cy) = cursor;
    let (w, h) = size;
    let (left, top, right, bottom) = work;
    let mut x = cx - w / 2;
    let mut y = cy + 24;
    if x < left {
        x = left;
    }
    if y < top {
        y = top;
    }
    if x + w > right {
        x = (right - w).max(left);
    }
    if y + h > bottom {
        y = (bottom - h).max(top);
    }
    (x, y)
}

/// 窗口四周相对工作区保留的边距（逻辑像素）
pub const WORK_AREA_MARGIN: f64 = 16.0;

/// 把窗口尺寸限制在显示器工作区内（四周留边距），返回限制后的尺寸
pub fn clamp_size_to_work(size: (f64, f64), work: (f64, f64), margin: f64) -> (f64, f64) {
    (
        size.0.min((work.0 - margin * 2.0).max(1.0)),
        size.1.min((work.1 - margin * 2.0).max(1.0)),
    )
}

/// 主界面与小窗的最小尺寸（逻辑像素），与 tauri.conf.json / 窗口构建参数保持一致
pub const MAIN_MIN_SIZE: (f64, f64) = (640.0, 400.0);
pub const QUICK_MIN_SIZE: (f64, f64) = (380.0, 320.0);

/// 让窗口不超出所在显示器的工作区（小屏幕、高缩放下窗口会放不下）；
/// `center` 为 true 时同时在工作区内居中。尺寸按目标显示器的缩放换算成物理像素。
pub fn fit_to_work_area(window: &tauri::WebviewWindow, min_logical: (f64, f64), center: bool) {
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let Ok(inner) = window.inner_size() else { return };
    let scale = monitor.scale_factor();
    let current_scale = window.scale_factor().unwrap_or(scale);
    let w = inner.width as f64 / current_scale * scale;
    let h = inner.height as f64 / current_scale * scale;
    let work = monitor.work_area();
    let (nw, nh) = clamp_size_to_work(
        (w, h),
        (work.size.width as f64, work.size.height as f64),
        WORK_AREA_MARGIN * scale,
    );
    // 极小屏幕配高缩放时，工作区比窗口最小尺寸还小：临时把最小尺寸放宽到工作区大小
    let avail_w = (work.size.width as f64 - WORK_AREA_MARGIN * 2.0 * scale).max(1.0);
    let avail_h = (work.size.height as f64 - WORK_AREA_MARGIN * 2.0 * scale).max(1.0);
    if min_logical.0 * scale > avail_w || min_logical.1 * scale > avail_h {
        let _ = window.set_min_size(Some(tauri::PhysicalSize::new(avail_w.round() as u32, avail_h.round() as u32)));
    }
    if (nw - w).abs() > 0.5 || (nh - h).abs() > 0.5 {
        let _ = window.set_size(tauri::PhysicalSize::new(nw.round() as u32, nh.round() as u32));
    }
    if center {
        let x = work.position.x + ((work.size.width as f64 - nw) / 2.0).round() as i32;
        let y = work.position.y + ((work.size.height as f64 - nh) / 2.0).round() as i32;
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

/// 把唤醒小窗移动到光标所在显示器的工作区内、光标下方；放不下时先缩小
pub fn place_quick_window(window: &tauri::WebviewWindow) {
    let Some((cx, cy)) = cursor_position() else { return };
    let Ok(Some(monitor)) = window.monitor_from_point(cx as f64, cy as f64) else { return };
    let Ok(inner) = window.inner_size() else { return };
    let target_scale = monitor.scale_factor();
    let current_scale = window.scale_factor().unwrap_or(target_scale);
    let w = inner.width as f64 / current_scale * target_scale;
    let h = inner.height as f64 / current_scale * target_scale;
    let work = monitor.work_area();
    let (nw, nh) = clamp_size_to_work(
        (w, h),
        (work.size.width as f64, work.size.height as f64),
        WORK_AREA_MARGIN * target_scale,
    );
    // 工作区比小窗最小尺寸还小时，临时放宽最小尺寸
    if QUICK_MIN_SIZE.0 * target_scale > nw || QUICK_MIN_SIZE.1 * target_scale > nh {
        let avail_w = (work.size.width as f64 - WORK_AREA_MARGIN * 2.0 * target_scale).max(1.0);
        let avail_h = (work.size.height as f64 - WORK_AREA_MARGIN * 2.0 * target_scale).max(1.0);
        let _ = window.set_min_size(Some(tauri::PhysicalSize::new(avail_w.round() as u32, avail_h.round() as u32)));
    }
    if (nw - w).abs() > 0.5 || (nh - h).abs() > 0.5 {
        let _ = window.set_size(tauri::PhysicalSize::new(nw.round() as u32, nh.round() as u32));
    }
    let rect = (
        work.position.x,
        work.position.y,
        work.position.x + work.size.width as i32,
        work.position.y + work.size.height as i32,
    );
    let (x, y) = quick_window_origin((cx, cy), (nw.round() as i32, nh.round() as i32), rect);
    let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
}

/// Windows 11 圆角窗口
#[cfg(test)]
mod tests {
    use super::{clamp_size_to_work, quick_window_origin};

    #[test]
    fn quick_window_follows_cursor() {
        let work = (0, 0, 1920, 1040);
        // 光标在屏幕中部：窗口以光标为中心，位于光标下方
        assert_eq!(quick_window_origin((960, 500), (540, 470), work), (690, 524));
        // 靠近右边缘：向左收拢
        assert_eq!(quick_window_origin((1900, 500), (540, 470), work), (1380, 524));
        // 靠近底部：向上收拢
        assert_eq!(quick_window_origin((960, 1030), (540, 470), work), (690, 570));
        // 靠近左上角：水平贴齐工作区左边缘，仍位于光标下方
        assert_eq!(quick_window_origin((10, 5), (540, 470), work), (0, 29));
        // 工作区小于窗口：优先保证左上角可见
        assert_eq!(quick_window_origin((100, 100), (540, 470), (0, 0, 300, 200)), (0, 0));
        // 副显示器（原点为负）：位置相对该显示器计算
        assert_eq!(quick_window_origin((-1500, 300), (540, 470), (-1920, 0, 0, 1040)), (-1770, 324));
    }

    #[test]
    fn window_size_fits_work_area() {
        // 放得下：保持原尺寸
        assert_eq!(clamp_size_to_work((1120.0, 700.0), (1920.0, 1040.0), 16.0), (1120.0, 700.0));
        // 1366×768 配 150% 缩放：工作区约 911×485，窗口缩到工作区内
        assert_eq!(clamp_size_to_work((1120.0, 700.0), (911.0, 485.0), 16.0), (879.0, 453.0));
        // 只超一个方向
        assert_eq!(clamp_size_to_work((1120.0, 700.0), (1024.0, 728.0), 16.0), (992.0, 696.0));
        // 工作区极小：不会得到零或负数
        assert_eq!(clamp_size_to_work((540.0, 470.0), (20.0, 10.0), 16.0), (1.0, 1.0));
    }
}

pub fn round_corners(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            to_hwnd(hwnd),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}
