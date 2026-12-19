pub mod capture;
pub mod config;
pub mod data;
pub mod hotkey;
pub mod models;
pub mod ocr;
pub mod overlay;
pub mod single_instance;
pub mod tasks;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing::{error, info, warn};

use crate::capture::{
    capture_foreground_game_frame, find_game_window, is_game_window_foreground,
};
use crate::config::StoragePaths;
use crate::data::{fetch_latest_datasets, DatasetRepository};
use crate::hotkey::{format_register_error, normalize_hotkey, ForegroundGameWatcher};
use crate::models::{
    AppConfig, AugmentRecord, DatasetsSummary, ItemRecord, RecognitionRunResult, SystemStatus,
};
use crate::ocr::check_ocr_status;
use crate::overlay::OverlayController;
use crate::single_instance::{
    has_elevated_restart_arg, AcquireOutcome, SingleInstanceGuard, ELEVATED_RESTART_ARG,
};
use crate::tasks::recognize_auto;

#[derive(Debug, Clone, Serialize)]
pub struct SyncDatasetsResult {
    pub summary: DatasetsSummary,
    pub warning: Option<String>,
}

struct HotkeyStatus {
    /// 配置的快捷键是否有效且未暂停（并非指此时一定向系统注册，未在游戏前台时会自动释放按键）
    active: bool,
    /// 录制快捷键期间手动暂停
    paused: bool,
    /// 当前已向操作系统注册的快捷键；游戏不在前台或暂停时为 None，不占用按键
    registered_hotkey: Option<String>,
    /// 最近一次校验或注册失败的错误信息
    error: Option<String>,
    /// 最近一次已推送给前端的注册错误，避免频繁切窗重复弹窗
    last_emitted_error: Option<String>,
}

pub struct AppState {
    storage: StoragePaths,
    config: RwLock<AppConfig>,
    repository: RwLock<DatasetRepository>,
    last_recognition: Mutex<Option<RecognitionRunResult>>,
    hotkey_status: Mutex<HotkeyStatus>,
    game_foreground: AtomicBool,
    is_recognizing: AtomicBool,
    overlay: Arc<OverlayController>,
    focus_watcher: Mutex<Option<ForegroundGameWatcher>>,
    instance_guard: Mutex<Option<SingleInstanceGuard>>,
}

impl AppState {
    fn snapshot_config(&self) -> AppConfig {
        self.config.read().unwrap().clone()
    }

    fn build_system_status(&self) -> SystemStatus {
        let cfg = self.snapshot_config();
        let ocr = check_ocr_status();
        let game_win = find_game_window();
        let hk = self.hotkey_status.lock().unwrap();

        SystemStatus {
            ocr_available: ocr.available,
            ocr_language: ocr.language_tag,
            game_window_found: game_win.is_some(),
            game_window_title: game_win.as_ref().map(|w| {
                if w.title.is_empty() {
                    w.process_name.clone()
                } else {
                    w.title.clone()
                }
            }),
            game_window_rect: game_win.map(|w| w.rect),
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

    Ok(normalized)
}

/// 在游戏未处于前台时探测按键是否可注册（检测系统保留键或与其他软件冲突），校验完成后立即释放按键。
fn probe_hotkey_availability(app: &AppHandle, hotkey: &str) -> Result<String, String> {
    let normalized = normalize_hotkey(hotkey)?;
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    manager
        .register(normalized.as_str())
        .map_err(|e| format_register_error(&normalized, &e))?;
    let _ = manager.unregister_all();
    Ok(normalized)
}

/// 根据「是否暂停录制」与「游戏窗口是否位于前台」同步系统热键注册状态；
/// 仅游戏在前台且未暂停时注册，切出游戏立即注销以释放按键。
fn reconcile_hotkey_registration(app: &AppHandle, probe_if_unarmed: bool) {
    let state = app.state::<AppState>();
    let configured = state.snapshot_config().hotkey;
    let game_foreground = state.game_foreground.load(Ordering::SeqCst);

    let mut hk = state.hotkey_status.lock().unwrap();
    if hk.paused || !game_foreground {
        if let Some(prev) = hk.registered_hotkey.take() {
            let _ = app.global_shortcut().unregister_all();
            info!("游戏窗口已离开前台或已暂停，释放快捷键: {}", prev);
        }

        if hk.paused {
            hk.active = false;
            return;
        }

        if probe_if_unarmed {
            match probe_hotkey_availability(app, &configured) {
                Ok(_) => {
                    hk.active = true;
                    hk.error = None;
                    hk.last_emitted_error = None;
                }
                Err(err) => {
                    warn!("{}", err);
                    hk.active = false;
                    hk.error = Some(err);
                }
            }
        } else {
            hk.active = hk.error.is_none();
        }
        return;
    }

    if hk.registered_hotkey.as_deref() == Some(configured.as_str()) {
        hk.active = true;
        hk.error = None;
        hk.last_emitted_error = None;
        return;
    }

    match register_configured_hotkey(app, &configured) {
        Ok(registered) => {
            info!("游戏窗口已切至前台，已激活快捷键: {}", registered);
            hk.registered_hotkey = Some(registered);
            hk.active = true;
            hk.error = None;
            hk.last_emitted_error = None;
        }
        Err(err) => {
            warn!("{}", err);
            hk.registered_hotkey = None;
            hk.active = false;
            let should_emit = hk.last_emitted_error.as_deref() != Some(err.as_str());
            hk.error = Some(err.clone());
            if should_emit {
                hk.last_emitted_error = Some(err.clone());
                drop(hk);
                let _ = app.emit("hexlens://error", err);
            }
        }
    }
}

fn restore_hotkey_after_failure(
    app: &AppHandle,
    state: &AppState,
    old_hotkey: &str,
    game_foreground: bool,
) {
    let res = if game_foreground {
        register_configured_hotkey(app, old_hotkey)
    } else {
        probe_hotkey_availability(app, old_hotkey)
    };
    let mut hk = state.hotkey_status.lock().unwrap();
    hk.paused = false;
    match res {
        Ok(validated) => {
            hk.active = true;
            hk.registered_hotkey = if game_foreground {
                Some(validated)
            } else {
                None
            };
            hk.error = None;
            hk.last_emitted_error = None;
        }
        Err(rb_err) => {
            hk.active = false;
            hk.registered_hotkey = None;
            hk.error = Some(rb_err);
        }
    }
}

fn shutdown_hotkey_subsystem(app: &AppHandle, state: &AppState) {
    if let Ok(mut watcher) = state.focus_watcher.lock() {
        watcher.take();
    }
    if let Ok(mut hk) = state.hotkey_status.lock() {
        hk.paused = true;
        hk.active = false;
        hk.registered_hotkey = None;
    }
    let _ = app.global_shortcut().unregister_all();
}

async fn execute_live_recognition(app: &AppHandle) -> Result<Option<RecognitionRunResult>, String> {
    let state = app.state::<AppState>();

    // 若触发瞬间游戏已离开前台，静默跳过并立即释放热键，避免切窗竞态误触发或错截桌面
    if !is_game_window_foreground() {
        state.game_foreground.store(false, Ordering::SeqCst);
        let app_for_reconcile = app.clone();
        let _ = app.run_on_main_thread(move || {
            reconcile_hotkey_registration(&app_for_reconcile, false);
        });
        return Ok(None);
    }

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

    // 若悬浮层正在显示，先短暂隐藏确保截图不被旧徽章污染
    if state.overlay.is_visible() {
        state.overlay.hide(app);
        tokio::time::sleep(Duration::from_millis(45)).await;
    }

    let datasets = state.repository.read().unwrap().snapshot_bundle();

    let maybe_outcome = tokio::task::spawn_blocking(move || {
        let Some(captured) = capture_foreground_game_frame().map_err(|e| e.to_string())? else {
            return Ok::<_, String>(None);
        };
        let window_title = if captured.window.title.is_empty() {
            captured.window.process_name.clone()
        } else {
            captured.window.title.clone()
        };
        let run_result = recognize_auto(&captured.image, &datasets, window_title, false)
            .map_err(|e| e.to_string())?;
        Ok(Some((run_result, captured.window.rect)))
    })
    .await
    .map_err(|e| format!("识别任务执行异常: {e}"))??;

    let Some((result, window_rect)) = maybe_outcome else {
        state.game_foreground.store(false, Ordering::SeqCst);
        let app_for_reconcile = app.clone();
        let _ = app.run_on_main_thread(move || {
            reconcile_hotkey_registration(&app_for_reconcile, false);
        });
        return Ok(None);
    };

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

    Ok(Some(result))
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
    let hotkey_changed = old_hotkey != config.hotkey;

    state
        .storage
        .save_config(&config)
        .map_err(|e| e.to_string())?;

    {
        let mut current = state.config.write().unwrap();
        *current = config;
    }

    let (should_reconcile, should_probe) = {
        let mut hk = state.hotkey_status.lock().unwrap();
        let was_paused = hk.paused;
        let had_error = hk.error.is_some();
        if hotkey_changed || was_paused {
            hk.paused = false;
        }
        (
            hotkey_changed || was_paused || had_error,
            hotkey_changed || had_error,
        )
    };

    if should_reconcile {
        state
            .game_foreground
            .store(is_game_window_foreground(), Ordering::SeqCst);
        reconcile_hotkey_registration(&app, should_probe);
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
    let game_foreground = is_game_window_foreground();
    state
        .game_foreground
        .store(game_foreground, Ordering::SeqCst);

    let validation = if game_foreground {
        register_configured_hotkey(&app, &normalized)
    } else {
        probe_hotkey_availability(&app, &normalized)
    };

    match validation {
        Ok(validated) => {
            let mut next_config = old_config;
            next_config.hotkey = validated.clone();

            if let Err(save_err) = state.storage.save_config(&next_config) {
                restore_hotkey_after_failure(&app, &state, &old_hotkey, game_foreground);
                return Err(format!("保存快捷键配置失败: {save_err}"));
            }

            {
                let mut current = state.config.write().unwrap();
                *current = next_config;
            }
            {
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.paused = false;
                hk.active = true;
                hk.registered_hotkey = if game_foreground {
                    Some(validated)
                } else {
                    None
                };
                hk.error = None;
                hk.last_emitted_error = None;
            }

            Ok(state.build_system_status())
        }
        Err(err) => {
            if old_hotkey != normalized {
                restore_hotkey_after_failure(&app, &state, &old_hotkey, game_foreground);
            } else {
                let mut hk = state.hotkey_status.lock().unwrap();
                hk.paused = false;
                hk.active = false;
                hk.registered_hotkey = None;
                hk.error = Some(err.clone());
                hk.last_emitted_error = None;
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
        hk.registered_hotkey = None;
    } else {
        {
            let mut hk = state.hotkey_status.lock().unwrap();
            hk.paused = false;
        }
        state
            .game_foreground
            .store(is_game_window_foreground(), Ordering::SeqCst);
        reconcile_hotkey_registration(&app, false);
    }

    Ok(state.build_system_status())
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
fn restart_as_admin(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
        let exe_wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let args_wide: Vec<u16> = ELEVATED_RESTART_ARG
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let dir_wide: Option<Vec<u16>> = exe
            .parent()
            .map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect());

        let result = unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("runas"),
                PCWSTR(exe_wide.as_ptr()),
                PCWSTR(args_wide.as_ptr()),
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

        if let Ok(mut guard) = state.instance_guard.lock() {
            guard.take();
        }
        shutdown_hotkey_subsystem(&app, &state);
        app.exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = (app, state);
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

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "打开 HexLens", true, None::<&str>)?;
    let hide_item = MenuItem::with_id(app, "hide_overlay", "隐藏悬浮标签", true, None::<&str>)?;
    let sync_item = MenuItem::with_id(app, "sync", "刷新评级数据", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&show_item, &hide_item, &sync_item, &sep, &quit_item],
    )?;

    let mut builder = TrayIconBuilder::with_id("hexlens-tray")
        .menu(&menu)
        .tooltip("HexLens · 海克斯视界")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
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
                let state = app.state::<AppState>();
                shutdown_hotkey_subsystem(app, &state);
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

    let wait_for_restart = has_elevated_restart_arg(std::env::args().skip(1));
    let instance_guard = match SingleInstanceGuard::acquire(wait_for_restart) {
        AcquireOutcome::Primary(guard) => Some(guard),
        AcquireOutcome::AlreadyRunning => {
            info!("检测到已有 HexLens 实例在运行，已唤起主窗口并退出重复进程");
            return;
        }
        AcquireOutcome::Unavailable => None,
    };

    let storage = StoragePaths::resolve().expect("无法初始化 HexLens 本地存储目录");
    let initial_config = storage.load_config();
    let repository = DatasetRepository::load_initial(&storage);

    let app_state = AppState {
        storage,
        config: RwLock::new(initial_config),
        repository: RwLock::new(repository),
        last_recognition: Mutex::new(None),
        hotkey_status: Mutex::new(HotkeyStatus {
            active: false,
            paused: false,
            registered_hotkey: None,
            error: None,
            last_emitted_error: None,
        }),
        game_foreground: AtomicBool::new(false),
        is_recognizing: AtomicBool::new(false),
        overlay: Arc::new(OverlayController::default()),
        focus_watcher: Mutex::new(None),
        instance_guard: Mutex::new(instance_guard),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle();
            let state = handle.state::<AppState>();

            if let Ok(mut guard) = state.instance_guard.lock() {
                if let Some(ref mut g) = *guard {
                    let app_for_activate = handle.clone();
                    g.start_activation_listener(move || {
                        let app_inner = app_for_activate.clone();
                        let _ = app_for_activate.run_on_main_thread(move || {
                            show_main_window(&app_inner);
                        });
                    });
                }
            }

            state.overlay.setup_window(handle);

            if let Err(err) = setup_tray(handle) {
                error!("初始化系统托盘失败: {}", err);
            }

            let initial_fg = is_game_window_foreground();
            state.game_foreground.store(initial_fg, Ordering::SeqCst);
            reconcile_hotkey_registration(handle, true);

            let app_for_watcher = handle.clone();
            let watcher = ForegroundGameWatcher::start(initial_fg, move |is_game_fg| {
                app_for_watcher
                    .state::<AppState>()
                    .game_foreground
                    .store(is_game_fg, Ordering::SeqCst);
                let app_inner = app_for_watcher.clone();
                let _ = app_for_watcher.run_on_main_thread(move || {
                    reconcile_hotkey_registration(&app_inner, false);
                });
            });
            if let Ok(mut slot) = state.focus_watcher.lock() {
                *slot = watcher;
            }

            let app_clone = handle.clone();
            tauri::async_runtime::spawn(async move {
                match execute_datasets_sync(&app_clone).await {
                    Ok(res) => {
                        if let Some(w) = res.warning {
                            warn!("启动后台同步部分告警: {}", w);
                        }
                    }
                    Err(err) => {
                        warn!(
                            "启动后台同步 MetaTFT 数据失败（将继续使用本地缓存/种子数据）: {}",
                            err
                        );
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            update_hotkey,
            set_hotkey_paused,
            get_system_status,
            get_datasets_summary,
            list_augments,
            list_items,
            sync_datasets,
            get_last_recognition,
            restart_as_admin,
            open_windows_language_settings,
        ])
        .run(tauri::generate_context!())
        .expect("启动 HexLens 应用失败");
}
