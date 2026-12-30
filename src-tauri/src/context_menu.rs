//! Ctrl + 右键：在光标处弹出 Translune 菜单（翻译 / 润色），点击后复制选中文字并唤起小窗。
//!
//! Windows 不允许外部程序往其他软件的右键菜单里插入条目，所以这里用全局鼠标钩子
//! 拦截「按住 Ctrl 的右键」，改弹我们自己的菜单；普通右键完全不受影响。

use crate::{hotkey, inject};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::AppHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetMessageW, HHOOK, HWND_MESSAGE, MF_STRING, MSLLHOOKSTRUCT, PostMessageW, RegisterClassW, SetWindowsHookExW,
    TPM_LEFTBUTTON, TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WNDCLASSW,
    WM_APP, WM_RBUTTONDOWN, MSG,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);
static MENU_HWND: AtomicIsize = AtomicIsize::new(0);
static CLICK_X: AtomicIsize = AtomicIsize::new(0);
static CLICK_Y: AtomicIsize = AtomicIsize::new(0);
static PREV_HWND: AtomicIsize = AtomicIsize::new(0);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

const WM_SHOW_MENU: u32 = WM_APP + 1;
const ID_TRANSLATE: usize = 1;
const ID_POLISH: usize = 2;
const VK_CONTROL: i32 = 0x11;

fn hwnd_of(v: isize) -> HWND {
    HWND(v as *mut c_void)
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
            // 消息专用窗口：菜单的所有者，同时用来接收「显示菜单」的消息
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
    DefWindowProcW(hwnd, msg, wparam, lparam)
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
    let hwnd = hwnd_of(MENU_HWND.load(Ordering::SeqCst));
    let Ok(hmenu) = CreatePopupMenu() else {
        MENU_OPEN.store(false, Ordering::SeqCst);
        return;
    };
    let _ = AppendMenuW(hmenu, MF_STRING, ID_TRANSLATE, w!("Translune 翻译"));
    let _ = AppendMenuW(hmenu, MF_STRING, ID_POLISH, w!("Translune 润色"));
    let x = CLICK_X.load(Ordering::SeqCst) as i32;
    let y = CLICK_Y.load(Ordering::SeqCst) as i32;
    let cmd = TrackPopupMenu(hmenu, TPM_RETURNCMD | TPM_LEFTBUTTON, x, y, 0, hwnd, None);
    let _ = DestroyMenu(hmenu);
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
