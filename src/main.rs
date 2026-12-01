#[cfg(windows)]
mod config_store;
#[cfg(windows)]
mod focus;
#[cfg(windows)]
mod injector;
#[cfg(windows)]
mod overlay;

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "pixelvoice-windows targets Windows (build with `cargo build --target x86_64-pc-windows-gnu -p pixelvoice-windows`)."
    );
}

#[cfg(windows)]
fn main() {
    use std::sync::mpsc;
    use std::thread;

    use pixelvoice_core::audio::desktop::DesktopRecorder;
    use pixelvoice_core::{
        transcribe_and_refine, AudioBuffer, DictationMode, HostAction, OverlayController,
        VoiceCommand,
    };
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    use crate::config_store::{
        download_default_whisper_model, load_or_create_config, save_config,
    };
    use crate::focus::{spawn_focus_watcher, UiMessage};
    use crate::injector::{inject_text, send_clear_all, send_undo};
    use crate::overlay::{create_floating_window, run_message_loop, sync_overlay_window};

    env_logger::init();

    let (tx, rx) = mpsc::channel::<UiMessage>();
    let hwnd = create_floating_window(tx.clone()).expect("failed to create floating mic window");
    let hwnd_raw = hwnd.0 as isize;

    spawn_focus_watcher(tx.clone(), hwnd_raw);

    thread::spawn(move || {
        let mut controller = OverlayController::new(load_or_create_config());
        let buffer = AudioBuffer::new();
        let mut recorder: Option<DesktopRecorder> = None;

        while let Ok(msg) = rx.recv() {
            match msg {
                UiMessage::FocusChanged(target) => {
                    let _ = controller.on_focus_changed(target);
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::MicTapped => {
                    let action = controller.on_mic_tapped();
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());

                    match action {
                        HostAction::StartAudioCapture => {
                            if recorder.is_none() {
                                let tx_lvl = tx.clone();
                                match DesktopRecorder::start(buffer.clone(), move |lvl, count| {
                                    let _ = tx_lvl.send(UiMessage::AudioLevel(lvl, count));
                                }) {
                                    Ok(rec) => recorder = Some(rec),
                                    Err(err) => {
                                        controller.on_transcription_error(err.to_string());
                                        sync_overlay_window(hwnd_local, controller.state());
                                    }
                                }
                            }
                        }
                        HostAction::StopAudioCaptureAndTranscribe => {
                            if let Some(rec) = recorder.take() {
                                let samples_16k = rec.stop_and_take_16k();
                                let cfg = controller.config().clone();
                                let tx_done = tx.clone();
                                thread::spawn(move || {
                                    match transcribe_and_refine(&samples_16k, &cfg) {
                                        Ok(cmd) => {
                                            let _ = tx_done.send(UiMessage::TranscriptionDone(cmd));
                                        }
                                        Err(err) => {
                                            let _ = tx_done.send(UiMessage::TranscriptionError(
                                                err.to_string(),
                                            ));
                                        }
                                    }
                                });
                            } else {
                                controller.on_transcription_finished();
                                sync_overlay_window(hwnd_local, controller.state());
                            }
                        }
                        _ => {}
                    }
                }
                UiMessage::AudioLevel(lvl, count) => {
                    controller.on_audio_progress(lvl, count);
                }
                UiMessage::TranscriptionDone(cmd) => {
                    match cmd {
                        VoiceCommand::Undo => send_undo(),
                        VoiceCommand::ClearAll => send_clear_all(),
                        VoiceCommand::Text(text) => inject_text(&text),
                    }
                    controller.on_transcription_finished();
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::TranscriptionError(err) => {
                    log::error!("Transcription failed: {err}");
                    controller.on_transcription_error(err);
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::SwitchBackend(backend) => {
                    let mut cfg = controller.config().clone();
                    cfg.backend = backend;
                    let _ = save_config(&cfg);
                    let _ = controller.update_config(cfg);
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::DownloadWhisperModel => {
                    let tx_dl = tx.clone();
                    thread::spawn(move || {
                        let res = download_default_whisper_model()
                            .map(|p| p.to_string_lossy().into_owned());
                        let _ = tx_dl.send(UiMessage::ModelDownloadDone(res));
                    });
                }
                UiMessage::ModelDownloadDone(res) => {
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    match res {
                        Ok(path) => {
                            let mut cfg = controller.config().clone();
                            cfg.whisper_model_path = path;
                            let _ = save_config(&cfg);
                            let _ = controller.update_config(cfg);
                            controller.on_transcription_finished();
                        }
                        Err(err) => {
                            log::error!("Whisper model download failed: {err}");
                            controller.on_transcription_error(err);
                        }
                    }
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::ToggleMode => {
                    let mut cfg = controller.config().clone();
                    cfg.mode = match cfg.mode {
                        DictationMode::Rambler => DictationMode::Verbatim,
                        DictationMode::Verbatim => DictationMode::Rambler,
                    };
                    let _ = save_config(&cfg);
                    let _ = controller.update_config(cfg);
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::ReloadConfig => {
                    let cfg = load_or_create_config();
                    let _ = controller.update_config(cfg);
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    sync_overlay_window(hwnd_local, controller.state());
                }
                UiMessage::Quit => {
                    let hwnd_local = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
                    unsafe {
                        let _ = PostMessageW(hwnd_local, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    break;
                }
            }
        }
    });

    run_message_loop();
}
