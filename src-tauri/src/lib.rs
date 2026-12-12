pub mod capture;
pub mod config;
pub mod data;
pub mod hotkey;
pub mod models;
pub mod ocr;
pub mod overlay;
pub mod tasks;

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::ImageFormat;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing::{error, info, warn};

use crate::capture::{capture_game_frame, find_game_window};
use crate::config::StoragePaths;
use crate::data::{fetch_latest_datasets, DatasetRepository};
use crate::hotkey::{format_register_error, normalize_hotkey};
use crate::models::{
    default_armory_region, default_augment_regions, AppConfig, ArmoryRegion, AugmentRecord,
    AugmentSlotRegion, CalibrationSnapshot, DatasetsSummary, ItemRecord, RecognitionRunResult,
    SystemStatus,
};
use crate::ocr::check_ocr_status;
use crate::overlay::OverlayController;
use crate::tasks::augment_task::run_with_regions;
use crate::tasks::item_task::run_with_armory_region;
use crate::tasks::recognize_auto;

#[derive(Debug, Clone, Serialize)]
pub struct SyncDatasetsResult {
    pub summary: DatasetsSummary,
    pub warning: Option<String>,
}

struct HotkeyStatus {
    active: bool,
    paused: bool,
    error: Option<String>,
}

pub struct AppState {
    storage: StoragePaths,
    config: RwLock<AppConfig>,
    repository: RwLock<DatasetRepository>,
    last_recognition: Mutex<Option<RecognitionRunResult>>,
    hotkey_status: Mutex<HotkeyStatus>,
    is_recognizing: AtomicBool,
    overlay: Arc<OverlayController>,
}

impl AppState {
    fn snapshot_config(&self) -> AppConfig {
        self.config.read().unwrap().clone()
    }

    fn build_system_status(&self) -> SystemStatus {
        let cfg = self.snapshot_config();
        let ocr = check_ocr_status();
        let game_win = find_game_window(&cfg);
        let hk = self.hotkey_status.lock().unwrap();

        SystemStatus {
            ocr_available: ocr.available,
            ocr_language: ocr.language_tag,
            available_ocr_languages: ocr.available_languages,
            game_window_found: game_win.is_some(),
            game_window_title: game_win.as_ref().map(|w| {
                if w.title.is_empty() {
                    w.process_name.clone()
                } else {
                    w.title.clone()
                }
            }),
            game_window_rect: game_win.map(|w| w.rect),
            storage_mode: self.storage.mode.clone(),
            storage_dir: self.storage.base_dir.to_string_lossy().to_string(),
            hotkey: cfg.hotkey,
            hotkey_active: hk.active,
            hotkey_error: hk.error.clone(),
            is_elevated: is_current_process_elevated(),
        }
    }
}

fn register_configured_hotkey(app: &AppHandle, hotkey: &str) -> Result<String, String> {
    let normalized = normalize_hotkey(hotkey)?;
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    manager
        .on_shortcut(normalized.as_str(), move |app_handle, _shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let app_clone = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = execute_live_recognition(&app_clone).await {
                    warn!("快捷键触发识别失败: {}", err);
                    let _ = app_clone.emit("hexlens://error", err);
                }
            });
        })
        .map_err(|e| format_register_error(&normalized, &e))?;

    info!("已注册全局快捷键: {}", normalized);
    Ok(normalized)
}

async fn execute_live_recognition(app: &AppHandle) -> Result<RecognitionRunResult, String> {
    let state = app.state::<AppState>();
    if state
        .is_recognizing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("正在识别中，请稍候".to_string());
    }

    struct ResetGuard<'a>(&'a AtomicBool);
    impl Drop for ResetGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _guard = ResetGuard(&state.is_recognizing);

    // 若悬浮层正在显示，先短暂隐藏确保截图不被旧徽章/调试框污染
    if state.overlay.is_visible() {
        state.overlay.hide(app);
        tokio::time::sleep(Duration::from_millis(45)).await;
    }

    let cfg = state.snapshot_config();
    let datasets = state.repository.read().unwrap().snapshot_bundle();

    let (result, window_rect) = tokio::task::spawn_blocking(move || {
        let captured = capture_game_frame(&cfg).map_err(|e| e.to_string())?;
        let window_title = if captured.window.title.is_empty() {
            captured.window.process_name.clone()
        } else {
            captured.window.title.clone()
        };
        let run_result =
            recognize_auto(&captured.image, &cfg, &datasets, window_title, false)
                .map_err(|e| e.to_string())?;
        Ok::<_, String>((run_result, captured.window.rect))
    })
    .await
    .map_err(|e| format!("识别任务执行异常: {e}"))??;

    if result.task_id != "none" {
        let mut last = state.last_recognition.lock().unwrap();
        *last = Some(result.clone());
        let _ = app.emit("hexlens://recognition-updated", &result);
    }

    let cfg_latest = state.snapshot_config();
    state.overlay.show(
        app,
        Some(window_rect),
        result.task_id.clone(),
        result.slots.clone(),
        result.notice.clone(),
        &cfg_latest,
    );

    Ok(result)
}

async fn execute_datasets_sync(app: &AppHandle) -> Result<SyncDatasetsResult, String> {
    let state = app.state::<AppState>();
    let cfg = state.snapshot_config();
    let outcome = fetch_latest_datasets(&cfg).await;

    let mut warnings = Vec::new();
    let mut updated_any = false;

    {
        let mut repo = state.repository.write().unwrap();
        match outcome.augments {
            Ok(fresh_augs) => match repo.replace_augments_and_persist(&state.storage, fresh_augs) {
                Ok(_) => updated_any = true,
                Err(e) => warnings.push(format!("符文缓存写入失败: {e}")),
            },
            Err(e) => warnings.push(format!("强化符文同步失败: {e}")),
        }

        match outcome.items {
            Ok(fresh_items) => match repo.replace_items_and_persist(&state.storage, fresh_items) {
                Ok(_) => updated_any = true,
                Err(e) => warnings.push(format!("装备缓存写入失败: {e}")),
            },
            Err(e) => warnings.push(format!("装备数据同步失败: {e}")),
        }
    }

    if !updated_any {
        return Err(warnings.join("；"));
    }

    let summary = state.repository.read().unwrap().summary();
    let _ = app.emit("hexlens://dataset-updated", &summary);
    let warning = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join("；"))
    };

    Ok(SyncDatasetsResult { summary, warning })
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.snapshot_config()
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    mut config: AppConfig,
) -> Result<SystemStatus, String> {
    config.hotkey = normalize_hotkey(&config.hotkey)?;
    let old_hotkey = state.snapshot_config().hotkey;
    let need_reregister = {
        let hk = state.hotkey_status.lock().unwrap();
        old_hotkey != config.hotkey || !hk.active || hk.paused
    };

    state
        .storage
        .save_config(&config)
        .map_err(|e| e.to_string())?;

    {
        let mut current = state.config.write().unwrap();
        *current = config.clone();
    }

    if need_reregister {
        let res = register_configured_hotkey(&app, &config.hotkey);
        let mut hk = state.hotkey_status.lock().unwrap();
        hk.paused = false;
        match res {
            Ok(_) => {
                hk.active = true;
                hk.error = None;
            }
            Err(err) => {
                hk.active = false;
                hk.error = Some(err);
            }
        }
    }

    Ok(state.build_system_status())
}

#[tauri::command]
fn update_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: String,
) -> Result<SystemStatus, String> {
    let normalized = normalize_hotkey(&hotkey)?;
    let old_config = state.snapshot_config();
    let old_hotkey = old_config.hotkey.clone();

    match register_configured_hotkey(&app, &normalized) {
        Ok(registered) => {
            let mut next_config = old_config;
            next_config.hotkey = registered;

            if let Err(save_err) = state.storage.save_config(&next_config) {
                let rollback = register_configured_hotkey(&app, &old_hotkey);
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.paused = false;
                match rollback {
                    Ok(_) => {
                        hk.active = true;
                        hk.error = None;
                    }
                    Err(rb_err) => {
                        hk.active = false;
                        hk.error = Some(rb_err);
                    }
                }
                return Err(format!("保存快捷键配置失败: {save_err}"));
            }

            {
                let mut current = state.config.write().unwrap();
                *current = next_config;
            }
            {
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.active = true;
                hk.paused = false;
                hk.error = None;
            }

            Ok(state.build_system_status())
        }
        Err(err) => {
            // 注册失败时尽量恢复原有快捷键，避免用户失去可用热键
            if old_hotkey != normalized {
                let rollback = register_configured_hotkey(&app, &old_hotkey);
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.paused = false;
                match rollback {
                    Ok(_) => {
                        hk.active = true;
                        hk.error = None;
                    }
                    Err(rb_err) => {
                        hk.active = false;
                        hk.error = Some(rb_err);
                    }
                }
            } else {
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.active = false;
                hk.paused = false;
                hk.error = Some(err.clone());
            }
            Err(err)
        }
    }
}

#[tauri::command]
fn set_hotkey_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<SystemStatus, String> {
    if paused {
        let _ = app.global_shortcut().unregister_all();
        let mut hk = state.hotkey_status.lock().unwrap();
        hk.paused = true;
        hk.active = false;
    } else {
        let current_hotkey = state.snapshot_config().hotkey;
        let res = register_configured_hotkey(&app, &current_hotkey);
        let mut hk = state.hotkey_status.lock().unwrap();
        hk.paused = false;
        match res {
            Ok(_) => {
                hk.active = true;
                hk.error = None;
            }
            Err(err) => {
                hk.active = false;
                hk.error = Some(err);
            }
        }
    }

    Ok(state.build_system_status())
}

#[tauri::command]
fn reset_default_regions() -> Vec<AugmentSlotRegion> {
    default_augment_regions()
}

#[tauri::command]
fn reset_default_armory_region() -> ArmoryRegion {
    default_armory_region()
}

#[tauri::command]
fn get_system_status(state: State<'_, AppState>) -> SystemStatus {
    state.build_system_status()
}

#[tauri::command]
fn get_datasets_summary(state: State<'_, AppState>) -> DatasetsSummary {
    state.repository.read().unwrap().summary()
}

#[tauri::command]
fn list_augments(state: State<'_, AppState>) -> Vec<AugmentRecord> {
    state.repository.read().unwrap().augments().augments.clone()
}

#[tauri::command]
fn list_items(state: State<'_, AppState>) -> Vec<ItemRecord> {
    state.repository.read().unwrap().items().items.clone()
}

#[tauri::command]
async fn sync_datasets(app: AppHandle) -> Result<SyncDatasetsResult, String> {
    execute_datasets_sync(&app).await
}

#[tauri::command]
fn get_last_recognition(state: State<'_, AppState>) -> Option<RecognitionRunResult> {
    state.last_recognition.lock().unwrap().clone()
}

#[tauri::command]
async fn trigger_recognition(app: AppHandle) -> Result<RecognitionRunResult, String> {
    execute_live_recognition(&app).await
}

#[tauri::command]
fn hide_overlay(app: AppHandle, state: State<'_, AppState>) {
    state.overlay.hide(&app);
}

#[tauri::command]
fn preview_overlay(app: AppHandle, state: State<'_, AppState>, result: RecognitionRunResult) {
    let cfg = state.snapshot_config();
    let rect = find_game_window(&cfg).map(|w| w.rect);
    state.overlay.show(
        &app,
        rect,
        result.task_id,
        result.slots,
        result.notice,
        &cfg,
    );
}

#[tauri::command]
async fn capture_calibration_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CalibrationSnapshot, String> {
    if state.overlay.is_visible() {
        state.overlay.hide(&app);
        tokio::time::sleep(Duration::from_millis(45)).await;
    }

    let cfg = state.snapshot_config();
    tokio::task::spawn_blocking(move || {
        let captured = capture_game_frame(&cfg).map_err(|e| e.to_string())?;
        let (width, height) = captured.image.dimensions();
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(captured.image)
            .write_to(&mut buf, ImageFormat::Jpeg)
            .map_err(|e| format!("编码校准预览图失败: {e}"))?;
        let b64 = BASE64.encode(buf.into_inner());
        let label = if captured.window.title.is_empty() {
            captured.window.process_name
        } else {
            captured.window.title
        };
        Ok(CalibrationSnapshot {
            data_url: format!("data:image/jpeg;base64,{b64}"),
            width,
            height,
            source_label: label,
        })
    })
    .await
    .map_err(|e| format!("抓帧异常: {e}"))?
}

#[tauri::command]
async fn recognize_image_base64(
    app: AppHandle,
    state: State<'_, AppState>,
    image_base64: String,
    mode: Option<String>,
    regions: Option<Vec<AugmentSlotRegion>>,
    armory_region: Option<ArmoryRegion>,
    show_on_overlay: bool,
) -> Result<RecognitionRunResult, String> {
    let mut cfg = state.snapshot_config();
    if let Some(r) = regions {
        cfg.augment_regions = r;
    }
    if let Some(ar) = armory_region {
        cfg.armory_region = ar;
    }
    let datasets = state.repository.read().unwrap().snapshot_bundle();
    let active_mode = mode.unwrap_or_else(|| "auto".to_string());

    let result = tokio::task::spawn_blocking(move || {
        let payload = image_base64
            .split_once(',')
            .map(|(_, b)| b)
            .unwrap_or(image_base64.as_str());
        let bytes = BASE64
            .decode(payload.trim())
            .map_err(|e| format!("Base64 解码失败: {e}"))?;
        let decoded = image::load_from_memory(&bytes)
            .map_err(|e| format!("图片解析失败（支持 PNG/JPG/BMP/WebP）: {e}"))?
            .to_rgba8();

        match active_mode.as_str() {
            "augment" => run_with_regions(
                &decoded,
                &cfg.augment_regions,
                &datasets.augments,
                "本地截图模拟".to_string(),
                true,
            )
            .map_err(|e| e.to_string()),
            "item" => run_with_armory_region(
                &decoded,
                &cfg.armory_region,
                &datasets.items,
                "本地截图模拟".to_string(),
                true,
                true,
            )
            .map_err(|e| e.to_string()),
            _ => recognize_auto(&decoded, &cfg, &datasets, "本地截图模拟".to_string(), true)
                .map_err(|e| e.to_string()),
        }
    })
    .await
    .map_err(|e| format!("模拟识别异常: {e}"))??;

    if result.task_id != "none" {
        let mut last = state.last_recognition.lock().unwrap();
        *last = Some(result.clone());
        let _ = app.emit("hexlens://recognition-updated", &result);
    }

    if show_on_overlay {
        let cfg_latest = state.snapshot_config();
        let rect = find_game_window(&cfg_latest).map(|w| w.rect);
        state.overlay.show(
            &app,
            rect,
            result.task_id.clone(),
            result.slots.clone(),
            result.notice.clone(),
            &cfg_latest,
        );
    }

    Ok(result)
}

#[cfg(windows)]
fn is_current_process_elevated() -> bool {
    use std::mem::size_of;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut return_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
fn is_current_process_elevated() -> bool {
    true
}

#[tauri::command]
fn restart_as_admin(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
        let exe_wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let dir_wide: Option<Vec<u16>> = exe
            .parent()
            .map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect());

        let result = unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("runas"),
                PCWSTR(exe_wide.as_ptr()),
                PCWSTR::null(),
                dir_wide
                    .as_ref()
                    .map(|d| PCWSTR(d.as_ptr()))
                    .unwrap_or_else(PCWSTR::null),
                SW_SHOWNORMAL,
            )
        };

        if (result.0 as isize) <= 32 {
            return Err("未完成管理员权限提升（可能取消了 UAC 授权）".to_string());
        }

        // 先注销当前进程已绑定的全局热键，再退出让新管理员实例顺利接管
        let _ = app.global_shortcut().unregister_all();
        app.exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
    Ok(())
}

#[tauri::command]
fn open_windows_language_settings() -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:regionlanguage"])
            .spawn()
            .map_err(|e| format!("打开 Windows 语言设置失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_data_directory(state: State<'_, AppState>) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&state.storage.base_dir)
            .spawn()
            .map_err(|e| format!("打开数据目录失败: {e}"))?;
    }
    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "打开 HexLens 主界面", true, None::<&str>)?;
    let trigger_item = MenuItem::with_id(app, "trigger", "立即识别（符文 / 装备）", true, None::<&str>)?;
    let hide_item = MenuItem::with_id(app, "hide_overlay", "隐藏悬浮标签", true, None::<&str>)?;
    let sync_item = MenuItem::with_id(app, "sync", "刷新 MetaTFT 数据", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出程序", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &trigger_item,
            &hide_item,
            &sync_item,
            &sep,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("hexlens-tray")
        .menu(&menu)
        .tooltip("HexLens · 海克斯视界")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "trigger" => {
                let app_clone = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = execute_live_recognition(&app_clone).await {
                        let _ = app_clone.emit("hexlens://error", err);
                    }
                });
            }
            "hide_overlay" => {
                let state = app.state::<AppState>();
                state.overlay.hide(app);
            }
            "sync" => {
                let app_clone = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = execute_datasets_sync(&app_clone).await {
                        let _ = app_clone.emit("hexlens://error", err);
                    }
                });
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "hexlens_lib=info,warn".into()),
        )
        .try_init();

    let storage = StoragePaths::resolve().expect("无法初始化 HexLens 本地存储目录");
    let initial_config = storage.load_config();
    let repository = DatasetRepository::load_initial(&storage);
    let auto_sync = initial_config.auto_sync_on_startup;
    let initial_hotkey = initial_config.hotkey.clone();

    let app_state = AppState {
        storage,
        config: RwLock::new(initial_config),
        repository: RwLock::new(repository),
        last_recognition: Mutex::new(None),
        hotkey_status: Mutex::new(HotkeyStatus {
            active: false,
            paused: false,
            error: None,
        }),
        is_recognizing: AtomicBool::new(false),
        overlay: Arc::new(OverlayController::default()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle();
            let state = handle.state::<AppState>();

            state.overlay.setup_window(handle);

            if let Err(err) = setup_tray(handle) {
                error!("初始化系统托盘失败: {}", err);
            }

            let hk_res = register_configured_hotkey(handle, &initial_hotkey);
            {
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.paused = false;
                match hk_res {
                    Ok(_) => {
                        hk.active = true;
                        hk.error = None;
                    }
                    Err(err) => {
                        warn!("{}", err);
                        hk.active = false;
                        hk.error = Some(err);
                    }
                }
            }

            if auto_sync {
                let app_clone = handle.clone();
                tauri::async_runtime::spawn(async move {
                    match execute_datasets_sync(&app_clone).await {
                        Ok(res) => {
                            if let Some(w) = res.warning {
                                warn!("启动后台同步部分告警: {}", w);
                            }
                        }
                        Err(err) => {
                            warn!("启动后台同步 MetaTFT 数据失败（将继续使用本地缓存/种子数据）: {}", err);
                        }
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let minimize = window
                        .app_handle()
                        .state::<AppState>()
                        .snapshot_config()
                        .minimize_to_tray;
                    if minimize {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        window.app_handle().exit(0);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            update_hotkey,
            set_hotkey_paused,
            reset_default_regions,
            reset_default_armory_region,
            get_system_status,
            get_datasets_summary,
            list_augments,
            list_items,
            sync_datasets,
            get_last_recognition,
            trigger_recognition,
            hide_overlay,
            preview_overlay,
            capture_calibration_snapshot,
            recognize_image_base64,
            restart_as_admin,
            open_windows_language_settings,
            open_data_directory,
        ])
        .run(tauri::generate_context!())
        .expect("启动 HexLens 应用失败");
}
