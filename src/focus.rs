#![cfg(windows)]

use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use pixelvoice_core::{InputTargetInfo, TargetRect};
use windows::core::{implement, Result};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationFocusChangedEventHandler,
    IUIAutomationFocusChangedEventHandler_Impl, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_TextPatternId, UIA_ValuePatternId,
};

#[derive(Debug, Clone)]
pub enum UiMessage {
    FocusChanged(InputTargetInfo),
    MicTapped,
    AudioLevel(f32, usize),
    TranscriptionDone(pixelvoice_core::VoiceCommand),
    TranscriptionError(String),
    SwitchBackend(pixelvoice_core::SttBackend),
    DownloadWhisperModel,
    ModelDownloadDone(std::result::Result<String, String>),
    ToggleMode,
    ReloadConfig,
    Quit,
}

#[implement(IUIAutomationFocusChangedEventHandler)]
struct FocusHandler {
    automation: IUIAutomation,
    tx: Sender<UiMessage>,
    overlay_hwnd_raw: isize,
}

impl IUIAutomationFocusChangedEventHandler_Impl for FocusHandler_Impl {
    fn HandleFocusChangedEvent(&self, sender: Option<&IUIAutomationElement>) -> Result<()> {
        if let Some(element) = sender {
            if let Some(info) = inspect_element(element, self.overlay_hwnd_raw) {
                let _ = self.tx.send(UiMessage::FocusChanged(info));
            }
        } else if let Ok(el) = unsafe { self.automation.GetFocusedElement() } {
            if let Some(info) = inspect_element(&el, self.overlay_hwnd_raw) {
                let _ = self.tx.send(UiMessage::FocusChanged(info));
            }
        }
        Ok(())
    }
}

/// Spawns a dedicated STA COM thread that monitors Windows UI Automation focus changes.
pub fn spawn_focus_watcher(tx: Sender<UiMessage>, overlay_hwnd_raw: isize) {
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }

        let automation: Result<IUIAutomation> =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };

        match automation {
            Ok(uia) => {
                let handler: IUIAutomationFocusChangedEventHandler = FocusHandler {
                    automation: uia.clone(),
                    tx: tx.clone(),
                    overlay_hwnd_raw,
                }
                .into();

                if let Err(err) = unsafe { uia.AddFocusChangedEventHandler(None, &handler) } {
                    log::warn!("AddFocusChangedEventHandler failed, relying on polling: {err}");
                }

                let mut last_sent: Option<InputTargetInfo> = None;
                loop {
                    if let Ok(el) = unsafe { uia.GetFocusedElement() } {
                        if let Some(info) = inspect_element(&el, overlay_hwnd_raw) {
                            if last_sent.as_ref() != Some(&info) {
                                last_sent = Some(info.clone());
                                if tx.send(UiMessage::FocusChanged(info)).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(200));
                }

                let _ = unsafe { uia.RemoveFocusChangedEventHandler(&handler) };
            }
            Err(err) => {
                log::error!("Failed to initialize UIAutomation: {err}");
            }
        }

        unsafe {
            CoUninitialize();
        }
    });
}

fn inspect_element(el: &IUIAutomationElement, overlay_hwnd_raw: isize) -> Option<InputTargetInfo> {
    if let Ok(hwnd) = unsafe { el.CurrentNativeWindowHandle() } {
        if hwnd.0 as isize == overlay_hwnd_raw {
            return None;
        }
    }

    let control_type = unsafe { el.CurrentControlType() }.ok()?;
    let is_password = unsafe { el.CurrentIsPassword() }.map(|b| b.as_bool()).unwrap_or(false);
    let is_focusable = unsafe { el.CurrentIsKeyboardFocusable() }
        .map(|b| b.as_bool())
        .unwrap_or(true);

    let has_text_pattern = unsafe {
        el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
    }
    .is_ok();
    let value_pattern =
        unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok();
    let is_read_only = value_pattern
        .as_ref()
        .and_then(|vp| unsafe { vp.CurrentIsReadOnly() }.ok())
        .map(|b| b.as_bool())
        .unwrap_or(false);

    let is_text_control = control_type == UIA_EditControlTypeId
        || control_type == UIA_DocumentControlTypeId
        || control_type == UIA_ComboBoxControlTypeId
        || (value_pattern.is_some() && has_text_pattern);

    let is_editable = is_focusable && !is_read_only && is_text_control;

    let field_hint = unsafe { el.CurrentName() }
        .map(|b| b.to_string())
        .unwrap_or_default();
    let app_id = unsafe { el.CurrentProcessId() }
        .map(|pid| format!("pid:{pid}"))
        .unwrap_or_default();
    let rect = unsafe { el.CurrentBoundingRectangle() }.ok().map(|r| TargetRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    });

    Some(InputTargetInfo {
        is_editable,
        is_password,
        app_id,
        field_hint,
        rect,
    })
}
