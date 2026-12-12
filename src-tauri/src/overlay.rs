use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tracing::warn;

use crate::models::{AppConfig, OverlayPayload, SlotRecognitionResult, WindowRect};

pub struct OverlayController {
    run_id: AtomicU64,
    visible: AtomicBool,
}

impl Default for OverlayController {
    fn default() -> Self {
        Self {
            run_id: AtomicU64::new(0),
            visible: AtomicBool::new(false),
        }
    }
}

impl OverlayController {
    pub fn is_visible(&self) -> bool {
        self.visible.load(Ordering::SeqCst)
    }

    pub fn setup_window(&self, app: &AppHandle) {
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.set_ignore_cursor_events(true);
            apply_no_activate_style(&win);
            let _ = win.hide();
        }
    }

    pub fn show(
        self: &Arc<Self>,
        app: &AppHandle,
        target_rect: Option<WindowRect>,
        task_id: String,
        slots: Vec<SlotRecognitionResult>,
        notice: Option<String>,
        config: &AppConfig,
    ) {
        let Some(win) = app.get_webview_window("overlay") else {
            warn!("未找到 overlay 窗口");
            return;
        };

        let _ = win.set_ignore_cursor_events(true);
        apply_no_activate_style(&win);

        if let Some(rect) = target_rect {
            let _ = win.set_position(PhysicalPosition::new(rect.x, rect.y));
            let _ = win.set_size(PhysicalSize::new(rect.width, rect.height));
        } else if let Ok(Some(monitor)) = win.primary_monitor() {
            let pos = monitor.position();
            let size = monitor.size();
            let _ = win.set_position(PhysicalPosition::new(pos.x, pos.y));
            let _ = win.set_size(PhysicalSize::new(size.width, size.height));
        }

        let is_notice_only = task_id == "none" && slots.is_empty();
        let effective_duration = if is_notice_only {
            if config.overlay_duration_secs == 0 {
                3
            } else {
                config.overlay_duration_secs.min(3)
            }
        } else {
            config.overlay_duration_secs
        };

        let current_run = self.run_id.fetch_add(1, Ordering::SeqCst) + 1;
        let payload = OverlayPayload {
            visible: true,
            run_id: current_run,
            task_id,
            show_annotation: config.show_annotation,
            show_debug_boxes: config.show_debug_boxes,
            duration_secs: effective_duration,
            slots,
            notice,
        };

        let _ = win.emit("hexlens://overlay-update", &payload);
        show_without_focus(&win);
        self.visible.store(true, Ordering::SeqCst);

        if effective_duration > 0 {
            let ctrl = Arc::clone(self);
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(effective_duration)).await;
                if ctrl.run_id.load(Ordering::SeqCst) == current_run {
                    ctrl.hide(&app_clone);
                }
            });
        }
    }

    pub fn hide(&self, app: &AppHandle) {
        self.run_id.fetch_add(1, Ordering::SeqCst);
        self.visible.store(false, Ordering::SeqCst);
        if let Some(win) = app.get_webview_window("overlay") {
            let empty = OverlayPayload {
                visible: false,
                run_id: 0,
                task_id: String::new(),
                show_annotation: false,
                show_debug_boxes: false,
                duration_secs: 0,
                slots: Vec::new(),
                notice: None,
            };
            let _ = win.emit("hexlens://overlay-update", &empty);
            let _ = win.hide();
        }
    }
}

#[cfg(windows)]
fn apply_no_activate_style(win: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    if let Ok(raw_hwnd) = win.hwnd() {
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let desired = ex_style
                | WS_EX_NOACTIVATE.0 as i32
                | WS_EX_TOOLWINDOW.0 as i32
                | WS_EX_TRANSPARENT.0 as i32
                | WS_EX_LAYERED.0 as i32;
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, desired);
        }
    }
}

#[cfg(windows)]
fn show_without_focus(win: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    };

    if let Ok(raw_hwnd) = win.hwnd() {
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    } else {
        let _ = win.show();
    }
}

#[cfg(not(windows))]
fn apply_no_activate_style(_win: &WebviewWindow) {}

#[cfg(not(windows))]
fn show_without_focus(win: &WebviewWindow) {
    let _ = win.show();
}
