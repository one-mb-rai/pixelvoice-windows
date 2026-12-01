#![cfg(windows)]

use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use pixelvoice_core::{OverlayState, SttBackend};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateEllipticRgn, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse,
    EndPaint, InvalidateRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, MOD_CONTROL, MOD_SHIFT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowRect, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, HWND_TOPMOST,
    IDC_HAND, MA_NOACTIVATE, MF_STRING, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::focus::UiMessage;

pub const WM_APP_REFRESH: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
const HOTKEY_ID: i32 = 1;
const MENU_TOGGLE_MODE: usize = 1001;
const MENU_BACKEND_GEMINI: usize = 1002;
const MENU_BACKEND_WHISPER: usize = 1003;
const MENU_BACKEND_HYBRID: usize = 1004;
const MENU_DOWNLOAD_WHISPER: usize = 1005;
const MENU_RELOAD_CONFIG: usize = 1006;
const MENU_EXIT: usize = 1007;
const BUTTON_PX: i32 = 58;

#[derive(Default)]
struct OverlayShared {
    tx: Option<Sender<UiMessage>>,
    state: OverlayState,
    dragging: bool,
    drag_moved: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    user_positioned: bool,
}

static SHARED: OnceLock<Mutex<OverlayShared>> = OnceLock::new();

fn shared() -> &'static Mutex<OverlayShared> {
    SHARED.get_or_init(|| Mutex::new(OverlayShared::default()))
}

pub fn create_floating_window(tx: Sender<UiMessage>) -> windows::core::Result<HWND> {
    if let Ok(mut g) = shared().lock() {
        g.tx = Some(tx);
    }

    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("PixelVoiceFloatingMic");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let start_x = (screen_w - BUTTON_PX - 36).max(0);
        let start_y = (screen_h - BUTTON_PX - 96).max(0);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class_name,
            w!("PixelVoice Mic"),
            WS_POPUP,
            start_x,
            start_y,
            BUTTON_PX,
            BUTTON_PX,
            None,
            None,
            hinstance,
            None,
        )?;

        let rgn = CreateEllipticRgn(0, 0, BUTTON_PX + 1, BUTTON_PX + 1);
        let _ = SetWindowRgn(hwnd, rgn, true);
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_ID,
            MOD_CONTROL | MOD_SHIFT,
            u32::from(VK_SPACE.0),
        );
        let _ = ShowWindow(hwnd, SW_HIDE);

        Ok(hwnd)
    }
}

pub fn sync_overlay_window(hwnd: HWND, new_state: &OverlayState) {
    let mut should_show = true;
    let mut maybe_rect = None;
    let mut user_positioned = false;

    if let Ok(mut g) = shared().lock() {
        g.state = new_state.clone();
        user_positioned = g.user_positioned;
        match new_state {
            OverlayState::Hidden => should_show = false,
            OverlayState::Ready { target }
            | OverlayState::Listening { target, .. }
            | OverlayState::Processing { target } => {
                maybe_rect = target.rect;
            }
            OverlayState::Error { target, .. } => {
                maybe_rect = target.as_ref().and_then(|t| t.rect);
            }
        }
    }

    unsafe {
        if !should_show {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }

        if !user_positioned {
            if let Some(rect) = maybe_rect {
                let screen_w = GetSystemMetrics(SM_CXSCREEN);
                let screen_h = GetSystemMetrics(SM_CYSCREEN);
                let x = (rect.right - BUTTON_PX - 8).clamp(12, (screen_w - BUTTON_PX - 12).max(12));
                let y = (rect.top - BUTTON_PX / 2).clamp(12, (screen_h - BUTTON_PX - 12).max(12));
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(hwnd, None, true);
    }
}

pub fn run_message_loop() {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_ID {
                send_ui(UiMessage::MicTapped);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut cursor = POINT::default();
            let mut win_rect = RECT::default();
            let _ = GetCursorPos(&mut cursor);
            let _ = GetWindowRect(hwnd, &mut win_rect);
            if let Ok(mut g) = shared().lock() {
                g.dragging = true;
                g.drag_moved = false;
                g.drag_start_cursor = cursor;
                g.drag_start_win = POINT {
                    x: win_rect.left,
                    y: win_rect.top,
                };
            }
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut move_to: Option<(i32, i32)> = None;
            if let Ok(mut g) = shared().lock() {
                if g.dragging {
                    let mut cursor = POINT::default();
                    let _ = GetCursorPos(&mut cursor);
                    let dx = cursor.x - g.drag_start_cursor.x;
                    let dy = cursor.y - g.drag_start_cursor.y;
                    if dx.abs() > 4 || dy.abs() > 4 {
                        g.drag_moved = true;
                        g.user_positioned = true;
                        move_to = Some((g.drag_start_win.x + dx, g.drag_start_win.y + dy));
                    }
                }
            }
            if let Some((nx, ny)) = move_to {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut tapped = false;
            if let Ok(mut g) = shared().lock() {
                if g.dragging {
                    tapped = !g.drag_moved;
                }
                g.dragging = false;
                g.drag_moved = false;
            }
            let _ = ReleaseCapture();
            if tapped {
                send_ui(UiMessage::MicTapped);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            show_context_menu(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                MENU_TOGGLE_MODE => send_ui(UiMessage::ToggleMode),
                MENU_BACKEND_GEMINI => send_ui(UiMessage::SwitchBackend(SttBackend::Gemini)),
                MENU_BACKEND_WHISPER => send_ui(UiMessage::SwitchBackend(SttBackend::LocalWhisper)),
                MENU_BACKEND_HYBRID => {
                    send_ui(UiMessage::SwitchBackend(SttBackend::HybridWhisperGemini))
                }
                MENU_DOWNLOAD_WHISPER => send_ui(UiMessage::DownloadWhisperModel),
                MENU_RELOAD_CONFIG => send_ui(UiMessage::ReloadConfig),
                MENU_EXIT => send_ui(UiMessage::Quit),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_REFRESH | WM_PAINT => {
            if msg == WM_APP_REFRESH {
                let _ = InvalidateRect(hwnd, None, true);
                return LRESULT(0);
            }
            paint_button(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_button(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);

    let state = shared()
        .lock()
        .map(|g| g.state.clone())
        .unwrap_or(OverlayState::Hidden);

    let (fill_rgb, border_rgb, label): (u32, u32, PCWSTR) = match &state {
        OverlayState::Hidden => (0x0024242C, 0x00444455, w!("")),
        OverlayState::Ready { .. } => (0x00E85D2A, 0x00FFFFFF, w!("MIC")),
        OverlayState::Listening { audio_level, .. } => {
            if *audio_level > 0.25 {
                (0x003333FF, 0x00FFFFFF, w!("REC"))
            } else {
                (0x002222CC, 0x0099CCFF, w!("REC"))
            }
        }
        OverlayState::Processing { .. } => (0x001188EE, 0x00FFFFFF, w!("...")),
        OverlayState::Error { .. } => (0x002211AA, 0x0066AAFF, w!("ERR")),
    };

    let brush = CreateSolidBrush(COLORREF(fill_rgb));
    let pen = CreatePen(PS_SOLID, 2, COLORREF(border_rgb));
    let old_brush = SelectObject(hdc, brush);
    let old_pen = SelectObject(hdc, pen);

    let _ = Ellipse(hdc, 2, 2, BUTTON_PX - 2, BUTTON_PX - 2);

    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, COLORREF(0x00FFFFFF));
    let mut text_rect = RECT {
        left: 0,
        top: 0,
        right: BUTTON_PX,
        bottom: BUTTON_PX,
    };
    let mut wide_buf: Vec<u16> = label.as_wide().to_vec();
    let _ = DrawTextW(
        hdc,
        &mut wide_buf,
        &mut text_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(brush);
    let _ = DeleteObject(pen);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn show_context_menu(hwnd: HWND) {
    if let Ok(menu) = CreatePopupMenu() {
        let _ = AppendMenuW(menu, MF_STRING, MENU_BACKEND_GEMINI, w!("Backend: Gemini (Cloud)"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_BACKEND_WHISPER,
            w!("Backend: Offline whisper.cpp"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_BACKEND_HYBRID,
            w!("Backend: Hybrid (whisper.cpp + Gemini)"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_DOWNLOAD_WHISPER,
            w!("Download Whisper base.en Model"),
        );
        let _ = AppendMenuW(menu, MF_STRING, MENU_TOGGLE_MODE, w!("Toggle Rambler / Verbatim"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_RELOAD_CONFIG, w!("Reload config.json"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Exit PixelVoice"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

fn send_ui(msg: UiMessage) {
    if let Ok(g) = shared().lock() {
        if let Some(tx) = &g.tx {
            let _ = tx.send(msg);
        }
    }
}
