#![cfg(windows)]

use std::mem::size_of;
use std::ptr::copy_nonoverlapping;

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_RETURN, VK_V, VK_Z,
};

const CF_UNICODETEXT: u32 = 13;

/// Injects text directly into the active Windows input control without stealing focus.
/// Uses `SendInput` Unicode keystrokes for short text and clipboard paste for long text.
pub fn inject_text(text: &str) {
    if text.is_empty() {
        return;
    }
    if text.chars().count() > 400 {
        if set_clipboard_utf16(text) {
            send_ctrl_combo(VK_V);
            return;
        }
    }
    send_unicode_string(text);
}

pub fn send_undo() {
    send_ctrl_combo(VK_Z);
}

pub fn send_clear_all() {
    send_ctrl_combo(VIRTUAL_KEY(b'A' as u16));
    send_key_tap(VK_BACK);
}

fn send_unicode_string(text: &str) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if ch == '\n' {
            push_vk_tap(&mut inputs, VK_RETURN);
            continue;
        }
        let mut buf = [0u16; 2];
        for unit in ch.encode_utf16(&mut buf).iter() {
            inputs.push(unicode_input(*unit, false));
            inputs.push(unicode_input(*unit, true));
        }
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}

fn unicode_input(scan: u16, key_up: bool) -> INPUT {
    let flags = if key_up {
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
    } else {
        KEYEVENTF_UNICODE
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn push_vk_tap(inputs: &mut Vec<INPUT>, vk: VIRTUAL_KEY) {
    inputs.push(vk_input(vk, false));
    inputs.push(vk_input(vk, true));
}

fn send_key_tap(vk: VIRTUAL_KEY) {
    let inputs = [vk_input(vk, false), vk_input(vk, true)];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn send_ctrl_combo(vk: VIRTUAL_KEY) {
    let inputs = [
        vk_input(VK_CONTROL, false),
        vk_input(vk, false),
        vk_input(vk, true),
        vk_input(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn set_clipboard_utf16(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();

        let Ok(hmem): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let locked = GlobalLock(hmem);
        if locked.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        copy_nonoverlapping(wide.as_ptr(), locked as *mut u16, wide.len());
        let _ = GlobalUnlock(hmem);

        let ok = SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
