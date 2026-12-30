//! Ctrl + 右键：在光标处弹出 Translune 菜单（翻译 / 润色），点击后复制选中文字并唤起小窗。
//!
//! Windows 不允许外部程序往其他软件的右键菜单里插入条目，所以这里用全局鼠标钩子
//! 拦截「按住 Ctrl 的右键」，改弹我们自己的菜单；普通右键完全不受影响。
//! 菜单项是自绘的（owner-draw），颜色跟随程序主题（深色 / 浅色），而不是系统主题。

use crate::{hotkey, inject, AppState};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_SWISS, FW_NORMAL, HBRUSH, HDC, HGDIOBJ, HFONT, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetMessageW, HHOOK, HWND_MESSAGE, MF_OWNERDRAW, MSLLHOOKSTRUCT, PostMessageW, RegisterClassW, SetWindowsHookExW,
    TPM_LEFTBUTTON, TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WNDCLASSW, WM_APP,
    WM_DRAWITEM, WM_MEASUREITEM, WM_RBUTTONDOWN, MSG,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);
static MENU_HWND: AtomicIsize = AtomicIsize::new(0);
static CLICK_X: AtomicIsize = AtomicIsize::new(0);
static CLICK_Y: AtomicIsize = AtomicIsize::new(0);
static PREV_HWND: AtomicIsize = AtomicIsize::new(0);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);
/// 自绘用：当前主题的配色（COLORREF）与字体句柄
static MENU_BG: AtomicU32 = AtomicU32::new(0);
static MENU_TEXT: AtomicU32 = AtomicU32::new(0);
static MENU_HOVER_BG: AtomicU32 = AtomicU32::new(0);
static MENU_HOVER_TEXT: AtomicU32 = AtomicU32::new(0);
static MENU_FONT: AtomicIsize = AtomicIsize::new(0);
static MENU_DPI: AtomicU32 = AtomicU32::new(96);

const WM_SHOW_MENU: u32 = WM_APP + 1;
const ID_TRANSLATE: usize = 1;
const ID_POLISH: usize = 2;
const VK_CONTROL: i32 = 0x11;

/// COLORREF：0x00BBGGRR
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

fn hwnd_of(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

fn item_text(id: usize) -> &'static str {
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
        // 对齐 ui/styles.css 的浅色主题：底 #ffffff、文字 #0e2032、悬停 #e5eefc
        MENU_BG.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
        MENU_TEXT.store(rgb(0x0e, 0x20, 0x32), Ordering::SeqCst);
        MENU_HOVER_BG.store(rgb(0xe5, 0xee, 0xfc), Ordering::SeqCst);
        MENU_HOVER_TEXT.store(rgb(0x0e, 0x20, 0x32), Ordering::SeqCst);
    } else {
        // 对齐深色主题：底 #2b2b2b、文字 #ffffff、悬停为强调色淡化后的 #324249
        MENU_BG.store(rgb(0x2b, 0x2b, 0x2b), Ordering::SeqCst);
        MENU_TEXT.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
        MENU_HOVER_BG.store(rgb(0x32, 0x42, 0x49), Ordering::SeqCst);
        MENU_HOVER_TEXT.store(rgb(0xff, 0xff, 0xff), Ordering::SeqCst);
    }
}

unsafe fn create_menu_font(dpi: u32) -> HFONT {
    let height = -((14.0 * dpi as f32 / 96.0).round()) as i32;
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

unsafe fn on_measure_item(lparam: LPARAM) {
    let mis = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
    let scale = MENU_DPI.load(Ordering::SeqCst) as f32 / 96.0;
    mis.itemWidth = (210.0 * scale) as u32;
    mis.itemHeight = (36.0 * scale) as u32;
}

unsafe fn on_draw_item(lparam: LPARAM) {
    let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
    let selected = dis.itemState.0 & ODS_SELECTED.0 != 0;
    let bg = if selected { MENU_HOVER_BG.load(Ordering::SeqCst) } else { MENU_BG.load(Ordering::SeqCst) };
    let fg = if selected { MENU_HOVER_TEXT.load(Ordering::SeqCst) } else { MENU_TEXT.load(Ordering::SeqCst) };

    let brush: HBRUSH = CreateSolidBrush(COLORREF(bg));
    FillRect(dis.hDC, &dis.rcItem, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));

    let text = item_text(dis.itemID as usize);
    if text.is_empty() {
        return;
    }
    let font = MENU_FONT.load(Ordering::SeqCst);
    let scale = MENU_DPI.load(Ordering::SeqCst) as f32 / 96.0;
    let pad = (16.0 * scale) as i32;
    let mut rc = dis.rcItem;
    rc.left += pad;
    rc.right -= pad;
    let hdc: HDC = dis.hDC;
    let old = if font != 0 { SelectObject(hdc, HGDIOBJ(font as *mut c_void)) } else { HGDIOBJ(std::ptr::null_mut()) };
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, COLORREF(fg));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(hdc, &mut wide, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    if font != 0 {
        SelectObject(hdc, old);
    }
}

/// 设置里的开关：关闭后 Ctrl + 右键不再拦截，直接交给原软件
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::Builder::new()
        .name("translune-context-menu".into())
        .spawn(|| unsafe {
            let hmod = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
            let hinst = HINSTANCE(hmod.0);
            let class = w!("TransluneMenuWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(menu_wnd_proc),
                hInstance: hinst,
                lpszClassName: class,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            // 消息专用窗口：菜单的所有者，负责自绘菜单项，同时接收「显示菜单」的消息
            let hwnd = CreateWindowExW(
                Default::default(),
                class,
                w!("Translune"),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                hinst,
                None,
            );
            let Ok(hwnd) = hwnd else {
                eprintln!("[translune] 无法创建菜单窗口");
                return;
            };
            MENU_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hinst, 0);
            let Ok(hook) = hook else {
                eprintln!("[translune] 无法安装鼠标钩子");
                return;
            };

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_SHOW_MENU {
                    // 在消息循环里弹菜单，而不是在钩子回调里，避免重入
                    show_menu();
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        })
        .ok();
}

unsafe extern "system" fn menu_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MEASUREITEM => {
            on_measure_item(lparam);
            LRESULT(1)
        }
        WM_DRAWITEM => {
            on_draw_item(lparam);
            LRESULT(1)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && ENABLED.load(Ordering::SeqCst) && !hotkey::SUPPRESS.load(Ordering::SeqCst) {
        let msg = wparam.0 as u32;
        if msg == WM_RBUTTONDOWN && GetAsyncKeyState(VK_CONTROL) < 0 && !MENU_OPEN.load(Ordering::SeqCst) {
            let ms = *(lparam.0 as *const MSLLHOOKSTRUCT);
            CLICK_X.store(ms.pt.x as isize, Ordering::SeqCst);
            CLICK_Y.store(ms.pt.y as isize, Ordering::SeqCst);
            PREV_HWND.store(inject::foreground_hwnd(), Ordering::SeqCst);
            let hwnd = MENU_HWND.load(Ordering::SeqCst);
            if hwnd != 0 {
                let _ = PostMessageW(hwnd_of(hwnd), WM_SHOW_MENU, WPARAM(0), LPARAM(0));
                // 拦截这次右键，不让原软件弹它自己的菜单
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}

unsafe fn show_menu() {
    MENU_OPEN.store(true, Ordering::SeqCst);
    apply_theme();
    let hwnd = hwnd_of(MENU_HWND.load(Ordering::SeqCst));
    let Ok(hmenu) = CreatePopupMenu() else {
        MENU_OPEN.store(false, Ordering::SeqCst);
        return;
    };
    // 自绘菜单项：颜色跟随程序主题
    let _ = AppendMenuW(hmenu, MF_OWNERDRAW, ID_TRANSLATE, PCWSTR::null());
    let _ = AppendMenuW(hmenu, MF_OWNERDRAW, ID_POLISH, PCWSTR::null());

    let dpi = GetDpiForSystem().max(96);
    MENU_DPI.store(dpi, Ordering::SeqCst);
    let font = create_menu_font(dpi);
    MENU_FONT.store(font.0 as isize, Ordering::SeqCst);

    let x = CLICK_X.load(Ordering::SeqCst) as i32;
    let y = CLICK_Y.load(Ordering::SeqCst) as i32;
    let cmd = TrackPopupMenu(hmenu, TPM_RETURNCMD | TPM_LEFTBUTTON, x, y, 0, hwnd, None);

    let _ = DestroyMenu(hmenu);
    let font_handle = MENU_FONT.swap(0, Ordering::SeqCst);
    if font_handle != 0 {
        let _ = DeleteObject(HGDIOBJ(font_handle as *mut c_void));
    }
    MENU_OPEN.store(false, Ordering::SeqCst);

    let mode = match cmd.0 as usize {
        ID_TRANSLATE => "translate",
        ID_POLISH => "polish",
        _ => return,
    };
    let prev = PREV_HWND.load(Ordering::SeqCst);
    let Some(app) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        // 菜单抢过焦点：先切回原软件，再复制选中的文字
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
