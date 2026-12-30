//! Ctrl + 右键：在光标处弹出 Translune 菜单（翻译 / 润色），点击后复制选中文字并唤起小窗。
//!
//! Windows 不允许外部程序往其他软件的右键菜单里插入条目，所以这里用全局鼠标钩子
//! 拦截「按住 Ctrl 的右键」，改弹我们自己的菜单；普通右键完全不受影响。
//!
//! 菜单是自绘的顶层弹出窗口（不依赖系统菜单）：
//! - 颜色跟随程序主题（深色 / 浅色），字体取系统菜单字体，尺寸按文字实际宽度收紧；
//! - 点在菜单外立即关闭，这一下点击照常传给下面的软件；
//! - 关闭后程序自身状态（最小化 / 托盘 / 隐藏）保持不变；
//! - 再次 Ctrl + 右键会按新的位置与新选中的文字重新唤起。

use crate::{hotkey, inject, AppState};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateFontIndirectW, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect, MonitorFromPoint, PAINTSTRUCT,
    SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_NORMAL, HBRUSH, HDC, HGDIOBJ, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GA_ROOT, GetAncestor, GetClientRect, GetMessageW,
    HHOOK, HWND_TOPMOST, MSLLHOOKSTRUCT, NONCLIENTMETRICSW, PostMessageW, RegisterClassW, SetForegroundWindow,
    SetWindowsHookExW, SetWindowPos, ShowWindow, SPI_GETNONCLIENTMETRICS, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    SystemParametersInfoW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL,
    WNDCLASSW, WM_APP, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint, MSG,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);
static POPUP_HWND: AtomicIsize = AtomicIsize::new(0);
static CLICK_X: AtomicIsize = AtomicIsize::new(0);
static CLICK_Y: AtomicIsize = AtomicIsize::new(0);
/// 光标下的顶层窗口：菜单弹出后用它来还原焦点并复制选中文字
static PREV_HWND: AtomicIsize = AtomicIsize::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static HOVER: AtomicU32 = AtomicU32::new(0);
/// 弹出窗口的位置与尺寸（屏幕坐标），钩子里用来判断点击是否落在菜单内
static POPUP_X: AtomicIsize = AtomicIsize::new(0);
static POPUP_Y: AtomicIsize = AtomicIsize::new(0);
static POPUP_W: AtomicIsize = AtomicIsize::new(0);
static POPUP_H: AtomicIsize = AtomicIsize::new(0);
/// 主题配色（COLORREF）
static MENU_BG: AtomicU32 = AtomicU32::new(0);
static MENU_TEXT: AtomicU32 = AtomicU32::new(0);
static MENU_HOVER_BG: AtomicU32 = AtomicU32::new(0);
static MENU_HOVER_TEXT: AtomicU32 = AtomicU32::new(0);
static MENU_BORDER: AtomicU32 = AtomicU32::new(0);
static MENU_FONT: AtomicIsize = AtomicIsize::new(0);
static MENU_ITEM_W: AtomicU32 = AtomicU32::new(0);
static MENU_ITEM_H: AtomicU32 = AtomicU32::new(0);
static MENU_PAD_X: AtomicU32 = AtomicU32::new(14);

const WM_SHOW_MENU: u32 = WM_APP + 1;
const WM_DISMISS: u32 = WM_APP + 2;
const ID_TRANSLATE: u32 = 1;
const ID_POLISH: u32 = 2;
const VK_CONTROL: i32 = 0x11;

/// COLORREF：0x00BBGGRR
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

fn hwnd_of(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

fn item_text(id: u32) -> &'static str {
    match id {
        ID_TRANSLATE => "Translune 翻译",
        ID_POLISH => "Translune 润色",
        _ => "",
    }
}

/// 把程序主题（深色 / 浅色）换算成菜单配色
fn apply_theme() {
    let theme = APP
        .get()
        .and_then(|app| app.try_state::<AppState>())
        .and_then(|state| state.config.lock().ok().map(|c| c.general.theme.clone()))
        .unwrap_or_else(|| "dark".to_string());
    if theme == "light" {
        // 对齐 ui/styles.css 的浅色主题：底 #ffffff、文字 #0e2032、悬停 #e5eefc、边框 #c6ccd4
        MENU_BG.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
        MENU_TEXT.store(rgb(0x0e, 0x20, 0x32), Ordering::SeqCst);
        MENU_HOVER_BG.store(rgb(0xe5, 0xee, 0xfc), Ordering::SeqCst);
        MENU_HOVER_TEXT.store(rgb(0x0e, 0x20, 0x32), Ordering::SeqCst);
        MENU_BORDER.store(rgb(0xc6, 0xcc, 0xd4), Ordering::SeqCst);
    } else {
        // 对齐深色主题：底 #2b2b2b、文字 #ffffff、悬停 #324249、边框 #4d4d4d
        MENU_BG.store(rgb(0x2b, 0x2b, 0x2b), Ordering::SeqCst);
        MENU_TEXT.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
        MENU_HOVER_BG.store(rgb(0x32, 0x42, 0x49), Ordering::SeqCst);
        MENU_HOVER_TEXT.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
        MENU_BORDER.store(rgb(0x4d, 0x4d, 0x4d), Ordering::SeqCst);
    }
}

/// 菜单字体：优先用系统菜单字体（与原生菜单一致），取不到时退回 Segoe UI
unsafe fn ensure_font() {
    if MENU_FONT.load(Ordering::SeqCst) != 0 {
        return;
    }
    let dpi = GetDpiForSystem().max(96);
    let mut ncm = NONCLIENTMETRICSW::default();
    ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    let ok = SystemParametersInfoW(
        SPI_GETNONCLIENTMETRICS,
        ncm.cbSize,
        Some(&mut ncm as *mut _ as *mut c_void),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    )
    .is_ok();
    let font = if ok {
        let f = CreateFontIndirectW(&ncm.lfMenuFont);
        if f.0 as isize != 0 {
            f
        } else {
            fallback_font(dpi)
        }
    } else {
        fallback_font(dpi)
    };
    MENU_FONT.store(font.0 as isize, Ordering::SeqCst);
}

unsafe fn fallback_font(dpi: u32) -> HFONT {
    let height = -((12.0 * dpi as f32 / 96.0).round()) as i32;
    CreateFontW(
        height,
        0,
        0,
        0,
        FW_NORMAL.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        w!("Segoe UI"),
    )
}

/// 量出文字的实际像素尺寸，用来把菜单项收紧到刚好容纳文字
unsafe fn text_size(text: &str) -> (i32, i32) {
    let font = MENU_FONT.load(Ordering::SeqCst);
    let hdc: HDC = CreateCompatibleDC(HDC(std::ptr::null_mut()));
    let old = SelectObject(hdc, HGDIOBJ(font as *mut c_void));
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    let _ = GetTextExtentPoint32W(hdc, &wide, &mut size);
    SelectObject(hdc, old);
    let _ = DeleteDC(hdc);
    (size.cx, size.cy)
}

unsafe fn fill(hdc: HDC, rc: &RECT, color: u32) {
    let brush: HBRUSH = CreateSolidBrush(COLORREF(color));
    FillRect(hdc, rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

/// 命中测试：返回菜单项 id（0 表示不在任何一项上）；坐标为窗口客户区坐标
fn hit_test(x: i32, y: i32) -> u32 {
    let item_h = MENU_ITEM_H.load(Ordering::SeqCst) as i32;
    if item_h <= 0 || x < 0 || y < 1 {
        return 0;
    }
    let index = (y - 1) / item_h;
    match index {
        0 => ID_TRANSLATE,
        1 => ID_POLISH,
        _ => 0,
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    let _ = GetClientRect(hwnd, &mut rc);
    // 外框
    fill(hdc, &rc, MENU_BORDER.load(Ordering::SeqCst));
    // 内部背景
    let mut inner = rc;
    inner.left += 1;
    inner.top += 1;
    inner.right -= 1;
    inner.bottom -= 1;
    fill(hdc, &inner, MENU_BG.load(Ordering::SeqCst));

    let item_h = MENU_ITEM_H.load(Ordering::SeqCst) as i32;
    let pad = MENU_PAD_X.load(Ordering::SeqCst) as i32;
    let hover = HOVER.load(Ordering::SeqCst);
    let font = MENU_FONT.load(Ordering::SeqCst);
    let old = if font != 0 { SelectObject(hdc, HGDIOBJ(font as *mut c_void)) } else { HGDIOBJ(std::ptr::null_mut()) };
    SetBkMode(hdc, TRANSPARENT);
    for (i, id) in [ID_TRANSLATE, ID_POLISH].iter().enumerate() {
        let mut ir = RECT {
            left: 1,
            top: 1 + i as i32 * item_h,
            right: rc.right - 1,
            bottom: 1 + (i as i32 + 1) * item_h,
        };
        let hovered = hover == *id;
        if hovered {
            fill(hdc, &ir, MENU_HOVER_BG.load(Ordering::SeqCst));
        }
        SetTextColor(
            hdc,
            COLORREF(if hovered { MENU_HOVER_TEXT.load(Ordering::SeqCst) } else { MENU_TEXT.load(Ordering::SeqCst) }),
        );
        ir.left += pad;
        ir.right -= pad;
        let mut wide: Vec<u16> = item_text(*id).encode_utf16().collect();
        DrawTextW(hdc, &mut wide, &mut ir, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
    if font != 0 {
        SelectObject(hdc, old);
    }
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn show_popup() {
    let hwnd = hwnd_of(POPUP_HWND.load(Ordering::SeqCst));
    if hwnd.0 as isize == 0 {
        return;
    }
    apply_theme();
    ensure_font();
    let dpi = GetDpiForSystem().max(96);
    let scale = dpi as f32 / 96.0;
    let pad_x = (14.0 * scale).round() as i32;
    let pad_y = (6.0 * scale).round() as i32;
    MENU_PAD_X.store(pad_x as u32, Ordering::SeqCst);
    let (mut text_w, mut text_h) = (0i32, 0i32);
    for id in [ID_TRANSLATE, ID_POLISH] {
        let (w, h) = text_size(item_text(id));
        text_w = text_w.max(w);
        text_h = text_h.max(h);
    }
    let item_w = (text_w + pad_x * 2).max(1);
    let item_h = (text_h + pad_y * 2).max(1);
    MENU_ITEM_W.store(item_w as u32, Ordering::SeqCst);
    MENU_ITEM_H.store(item_h as u32, Ordering::SeqCst);
    let width = item_w + 2;
    let height = item_h * 2 + 2;

    // 位置：光标处，并限制在所在显示器的工作区内
    let pt = POINT {
        x: CLICK_X.load(Ordering::SeqCst) as i32,
        y: CLICK_Y.load(Ordering::SeqCst) as i32,
    };
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = GetMonitorInfoW(hmon, &mut mi);
    let mut x = pt.x;
    let mut y = pt.y;
    if x + width > mi.rcWork.right {
        x = mi.rcWork.right - width;
    }
    if y + height > mi.rcWork.bottom {
        y = mi.rcWork.bottom - height;
    }
    if x < mi.rcWork.left {
        x = mi.rcWork.left;
    }
    if y < mi.rcWork.top {
        y = mi.rcWork.top;
    }
    POPUP_X.store(x as isize, Ordering::SeqCst);
    POPUP_Y.store(y as isize, Ordering::SeqCst);
    POPUP_W.store(width as isize, Ordering::SeqCst);
    POPUP_H.store(height as isize, Ordering::SeqCst);
    HOVER.store(0, Ordering::SeqCst);

    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_SHOWWINDOW);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    OPEN.store(true, Ordering::SeqCst);
    let _ = InvalidateRect(hwnd, None, false);
}

unsafe fn hide_popup() {
    if !OPEN.swap(false, Ordering::SeqCst) {
        return;
    }
    let hwnd = hwnd_of(POPUP_HWND.load(Ordering::SeqCst));
    if hwnd.0 as isize != 0 {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    HOVER.store(0, Ordering::SeqCst);
}

/// 选中某一项：切回原软件、复制选中文字、交给界面处理
fn run_choice(id: u32) {
    let mode = match id {
        ID_TRANSLATE => "translate",
        ID_POLISH => "polish",
        _ => return,
    };
    let prev = PREV_HWND.load(Ordering::SeqCst);
    let Some(app) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        inject::force_foreground(prev);
        std::thread::sleep(Duration::from_millis(60));
        inject::copy_selection();
        let mut text = String::new();
        for _ in 0..8 {
            text = inject::read_clipboard_text();
            if !text.trim().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(70));
        }
        hotkey::deliver(&app, text, prev, Some(mode));
    });
}

unsafe extern "system" fn popup_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SHOW_MENU => {
            show_popup();
            LRESULT(0)
        }
        WM_DISMISS => {
            hide_popup();
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let id = hit_test(x, y);
            if HOVER.load(Ordering::SeqCst) != id {
                HOVER.store(id, Ordering::SeqCst);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let id = hit_test(x, y);
            hide_popup();
            if id != 0 {
                run_choice(id);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            hide_popup();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // Esc 关闭菜单，不改变程序状态
            if wparam.0 as u32 == 0x1B {
                hide_popup();
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            if OPEN.load(Ordering::SeqCst) {
                hide_popup();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 设置里的开关：关闭后 Ctrl + 右键不再拦截，直接交给原软件
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
    if !enabled {
        unsafe { hide_popup() };
    }
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    // 菜单线程：独立的消息循环与自绘弹出窗口
    std::thread::Builder::new()
        .name("translune-menu".into())
        .spawn(|| unsafe { menu_thread() })
        .ok();
    // 钩子线程：只负责拦截 Ctrl + 右键与「点在菜单外」；菜单在另一个线程里显示
    std::thread::Builder::new()
        .name("translune-context-menu".into())
        .spawn(|| unsafe { hook_thread() })
        .ok();
}

unsafe fn menu_thread() {
    let hmod = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
    let hinst = HINSTANCE(hmod.0);
    let class = w!("TransluneMenuPopup");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(popup_wnd_proc),
        hInstance: hinst,
        lpszClassName: class,
        ..Default::default()
    };
    let _ = RegisterClassW(&wc);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class,
        w!("Translune"),
        WS_POPUP,
        0,
        0,
        10,
        10,
        HWND::default(),
        None,
        hinst,
        None,
    );
    let Ok(hwnd) = hwnd else {
        eprintln!("[translune] 无法创建菜单窗口");
        return;
    };
    POPUP_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    inject::round_corners(hwnd.0 as isize);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn hook_thread() {
    let hmod = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
    let hinst = HINSTANCE(hmod.0);
    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hinst, 0);
    let Ok(hook) = hook else {
        eprintln!("[translune] 无法安装鼠标钩子");
        return;
    };
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    let _ = UnhookWindowsHookEx(hook);
}

fn inside_popup(x: i32, y: i32) -> bool {
    let px = POPUP_X.load(Ordering::SeqCst) as i32;
    let py = POPUP_Y.load(Ordering::SeqCst) as i32;
    let w = POPUP_W.load(Ordering::SeqCst) as i32;
    let h = POPUP_H.load(Ordering::SeqCst) as i32;
    x >= px && x < px + w && y >= py && y < py + h
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && ENABLED.load(Ordering::SeqCst) && !hotkey::SUPPRESS.load(Ordering::SeqCst) {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
            let ms = *(lparam.0 as *const MSLLHOOKSTRUCT);
            let (x, y) = (ms.pt.x, ms.pt.y);
            if OPEN.load(Ordering::SeqCst) && inside_popup(x, y) && msg == WM_RBUTTONDOWN {
                // 在菜单自身上 Ctrl + 右键：只关闭菜单
                let hwnd = POPUP_HWND.load(Ordering::SeqCst);
                if hwnd != 0 {
                    let _ = PostMessageW(hwnd_of(hwnd), WM_DISMISS, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }
            if msg == WM_RBUTTONDOWN && GetAsyncKeyState(VK_CONTROL) < 0 {
                // 记录位置与光标下的顶层窗口；菜单已打开时按新位置重新唤起（用新选中的文字）
                CLICK_X.store(x as isize, Ordering::SeqCst);
                CLICK_Y.store(y as isize, Ordering::SeqCst);
                let under = WindowFromPoint(ms.pt);
                let root = GetAncestor(under, GA_ROOT);
                let target = if root.0 as isize != 0 { root.0 as isize } else { under.0 as isize };
                PREV_HWND.store(target, Ordering::SeqCst);
                let hwnd = POPUP_HWND.load(Ordering::SeqCst);
                if hwnd != 0 {
                    let _ = PostMessageW(hwnd_of(hwnd), WM_SHOW_MENU, WPARAM(0), LPARAM(0));
                    // 拦截这次右键，不让原软件弹它自己的菜单
                    return LRESULT(1);
                }
            } else if OPEN.load(Ordering::SeqCst) && !inside_popup(x, y) {
                // 点在菜单外：关闭菜单；这一下点击照常传给下面的软件
                let hwnd = POPUP_HWND.load(Ordering::SeqCst);
                if hwnd != 0 {
                    let _ = PostMessageW(hwnd_of(hwnd), WM_DISMISS, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}
