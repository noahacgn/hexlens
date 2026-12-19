use std::str::FromStr;

use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

pub const DEFAULT_HOTKEY: &str = "Backquote";

/// 解析并规范化快捷键字符串（兼容单键如 `` ` `` / `Backquote` / `F3` 及组合键如 `Alt+Q`）。
pub fn normalize_hotkey(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }

    let shortcut = Shortcut::from_str(trimmed)
        .map_err(|_| format!("无法识别的快捷键「{trimmed}」，请重新录制"))?;

    if shortcut.key == Code::Escape && shortcut.mods.is_empty() {
        return Err("不支持单独使用 Esc 作为全局快捷键".to_string());
    }

    // global-hotkey 0.8.0 在 Windows 下将 NumpadEqual 误映射到 VK_E，避免误绑字母 E
    if shortcut.key == Code::NumpadEqual {
        return Err("暂不支持使用小键盘等号作为全局快捷键".to_string());
    }

    Ok(format_canonical_shortcut(&shortcut))
}

/// 将 `Shortcut` 格式化为统一且可被 `global-hotkey` 100% 往返解析的字符串。
pub fn format_canonical_shortcut(shortcut: &Shortcut) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(5);
    if shortcut.mods.contains(Modifiers::CONTROL) {
        parts.push("Ctrl".to_string());
    }
    if shortcut.mods.contains(Modifiers::ALT) {
        parts.push("Alt".to_string());
    }
    if shortcut.mods.contains(Modifiers::SHIFT) {
        parts.push("Shift".to_string());
    }
    if shortcut.mods.intersects(Modifiers::SUPER | Modifiers::META) {
        parts.push("Super".to_string());
    }
    parts.push(canonical_code_name(shortcut.key));
    parts.join("+")
}

fn canonical_code_name(code: Code) -> String {
    let raw = code.to_string();
    if let Some(letter) = raw.strip_prefix("Key") {
        if letter.len() == 1 {
            return letter.to_ascii_uppercase();
        }
    }
    if let Some(digit) = raw.strip_prefix("Digit") {
        if digit.len() == 1 {
            return digit.to_string();
        }
    }
    raw
}

/// 将规范化快捷键字符串转为面向用户的简洁展示文案（如 `Backquote` -> `` ` ``）。
pub fn display_hotkey_label(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(|part| match part.trim() {
            "Backquote" => "`",
            "Minus" => "-",
            "Equal" => "=",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// 生成更适合界面展示的中文错误文案。
pub fn format_register_error(hotkey: &str, err: &tauri_plugin_global_shortcut::Error) -> String {
    let label = display_hotkey_label(hotkey);
    let raw = err.to_string();
    let lower = raw.to_ascii_lowercase();
    if lower.contains("already registered") || lower.contains("1409") {
        format!("快捷键「{label}」已被系统或其他软件占用，请换一个按键")
    } else if lower.contains("unknown vkcode") || lower.contains("unsupported") {
        format!("当前系统不支持注册快捷键「{label}」: {raw}")
    } else {
        format!("注册全局快捷键「{label}」失败（可能与系统或其他软件冲突）: {raw}")
    }
}

#[cfg(windows)]
mod focus_watcher {
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::thread;

    use tracing::warn;
    use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetForegroundWindow, GetMessageW, KillTimer, PeekMessageW,
        PostThreadMessageW, SetTimer, TranslateMessage, EVENT_OBJECT_NAMECHANGE,
        EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
        EVENT_SYSTEM_MINIMIZESTART, MSG, OBJID_WINDOW, PM_NOREMOVE, WINEVENT_OUTOFCONTEXT,
        WM_QUIT, WM_TIMER,
    };

    use crate::capture::{
        get_window_title, inspect_candidate_window_pid, is_game_hwnd, title_matches_game_hint,
    };

    const RECONCILE_INTERVAL_MS: u32 = 1000;
    const FALLBACK_INTERVAL_MS: u32 = 250;
    const CHILDID_SELF: i32 = 0;

    struct WatcherRuntime {
        own_pid: u32,
        last_fg_hwnd: isize,
        last_fg_pid: Option<u32>,
        last_is_game: bool,
        on_change: Box<dyn Fn(bool) + Send + 'static>,
    }

    impl WatcherRuntime {
        fn evaluate_now(&mut self, force_notify: bool) {
            let fg = unsafe { GetForegroundWindow() };
            let fg_raw = fg.0 as isize;
            let pid = inspect_candidate_window_pid(fg, self.own_pid);
            let is_game = pid.is_some() && is_game_hwnd(fg);

            self.last_fg_hwnd = fg_raw;
            self.last_fg_pid = pid;

            if force_notify || is_game != self.last_is_game {
                self.last_is_game = is_game;
                (self.on_change)(is_game);
            }
        }

        fn on_name_change(&mut self, hwnd: HWND, id_object: i32, id_child: i32) {
            if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF || hwnd.0.is_null() {
                return;
            }
            let fg = unsafe { GetForegroundWindow() };
            if hwnd != fg {
                return;
            }
            if !self.last_is_game {
                // 仅当新标题命中游戏关键词时才做进程校验，避免浏览器/IDE 切标签频繁遍历进程
                let title = get_window_title(hwnd);
                if !title_matches_game_hint(&title) {
                    return;
                }
            }
            self.evaluate_now(false);
        }

        fn on_timer(&mut self) {
            let fg = unsafe { GetForegroundWindow() };
            let fg_raw = fg.0 as isize;
            let pid = inspect_candidate_window_pid(fg, self.own_pid);

            if fg_raw == self.last_fg_hwnd && pid == self.last_fg_pid {
                return;
            }
            self.evaluate_now(false);
        }
    }

    thread_local! {
        static WATCHER_CTX: RefCell<Option<WatcherRuntime>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        WATCHER_CTX.with(|cell| {
            let Ok(mut borrow) = cell.try_borrow_mut() else {
                return;
            };
            let Some(rt) = borrow.as_mut() else {
                return;
            };
            if event == EVENT_OBJECT_NAMECHANGE {
                rt.on_name_change(hwnd, id_object, id_child);
            } else {
                rt.evaluate_now(false);
            }
        });
    }

    /// 监听系统前台窗口切换，仅在云顶之弈游戏窗口处于前台时回调激活热键，切出游戏立即释放。
    pub struct ForegroundGameWatcher {
        thread_id: Option<u32>,
        join_handle: Option<thread::JoinHandle<()>>,
    }

    impl ForegroundGameWatcher {
        pub fn start<F>(initial_is_game: bool, on_change: F) -> Option<Self>
        where
            F: Fn(bool) + Send + 'static,
        {
            let (tx, rx) = mpsc::channel::<u32>();

            let join_handle = match thread::Builder::new()
                .name("hexlens-game-focus-watcher".to_string())
                .spawn(move || {
                    // 先通过 PeekMessageW 建立本线程消息队列，确保外部 PostThreadMessageW(WM_QUIT) 必达
                    let mut init_msg = MSG::default();
                    unsafe {
                        let _ = PeekMessageW(&mut init_msg, HWND::default(), 0, 0, PM_NOREMOVE);
                    }

                    WATCHER_CTX.with(|cell| {
                        *cell.borrow_mut() = Some(WatcherRuntime {
                            own_pid: std::process::id(),
                            last_fg_hwnd: 0,
                            last_fg_pid: None,
                            last_is_game: initial_is_game,
                            on_change: Box::new(on_change),
                        });
                    });

                    // 注意不使用 WINEVENT_SKIPOWNPROCESS：当用户从游戏切回 HexLens 主窗口时，
                    // 也必须立刻收到 EVENT_SYSTEM_FOREGROUND 以释放热键
                    let hook_specs = [
                        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                        (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH),
                        (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
                    ];
                    let mut hooks: Vec<HWINEVENTHOOK> = Vec::with_capacity(hook_specs.len());
                    let mut fg_hook_ok = false;

                    for (idx, (min_ev, max_ev)) in hook_specs.into_iter().enumerate() {
                        let hook = unsafe {
                            SetWinEventHook(
                                min_ev,
                                max_ev,
                                HMODULE::default(),
                                Some(win_event_proc),
                                0,
                                0,
                                WINEVENT_OUTOFCONTEXT,
                            )
                        };
                        if hook.is_invalid() {
                            warn!(
                                "安装前台窗口事件监听失败 (0x{:04X}..=0x{:04X})",
                                min_ev, max_ev
                            );
                        } else {
                            if idx == 0 {
                                fg_hook_ok = true;
                            }
                            hooks.push(hook);
                        }
                    }

                    let timer_interval = if fg_hook_ok {
                        RECONCILE_INTERVAL_MS
                    } else {
                        FALLBACK_INTERVAL_MS
                    };
                    let timer_id =
                        unsafe { SetTimer(HWND::default(), 0, timer_interval, None) };

                    let tid = unsafe { GetCurrentThreadId() };
                    let _ = tx.send(tid);

                    // 补做一次初始同步，覆盖启动与安装钩子之间的窗口切换竞态
                    WATCHER_CTX.with(|cell| {
                        if let Some(rt) = cell.borrow_mut().as_mut() {
                            rt.evaluate_now(true);
                        }
                    });

                    let mut msg = MSG::default();
                    while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 } {
                        if msg.message == WM_TIMER {
                            WATCHER_CTX.with(|cell| {
                                if let Ok(mut borrow) = cell.try_borrow_mut() {
                                    if let Some(rt) = borrow.as_mut() {
                                        rt.on_timer();
                                    }
                                }
                            });
                            continue;
                        }
                        unsafe {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }

                    if timer_id != 0 {
                        unsafe {
                            let _ = KillTimer(HWND::default(), timer_id);
                        }
                    }
                    for hook in hooks {
                        unsafe {
                            let _ = UnhookWinEvent(hook);
                        }
                    }
                    WATCHER_CTX.with(|cell| {
                        *cell.borrow_mut() = None;
                    });
                }) {
                Ok(handle) => handle,
                Err(err) => {
                    warn!("启动前台游戏窗口监听线程失败: {}", err);
                    return None;
                }
            };

            let thread_id = rx.recv().ok()?;
            Some(Self {
                thread_id: Some(thread_id),
                join_handle: Some(join_handle),
            })
        }

        pub fn stop(&mut self) {
            if let Some(tid) = self.thread_id.take() {
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
            if let Some(handle) = self.join_handle.take() {
                if handle.thread().id() != thread::current().id() {
                    let _ = handle.join();
                }
            }
        }
    }

    impl Drop for ForegroundGameWatcher {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(not(windows))]
mod focus_watcher {
    pub struct ForegroundGameWatcher;

    impl ForegroundGameWatcher {
        pub fn start<F>(_initial_is_game: bool, _on_change: F) -> Option<Self>
        where
            F: Fn(bool) + Send + 'static,
        {
            Some(Self)
        }

        pub fn stop(&mut self) {}
    }
}

pub use focus_watcher::ForegroundGameWatcher;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_backquote_and_single_keys() {
        assert_eq!(normalize_hotkey("`").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("Backquote").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("backquote").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("ctrl + `").unwrap(), "Ctrl+Backquote");
        assert_eq!(normalize_hotkey("F3").unwrap(), "F3");
        assert_eq!(normalize_hotkey("f13").unwrap(), "F13");
        assert_eq!(normalize_hotkey("CapsLock").unwrap(), "CapsLock");
        assert_eq!(normalize_hotkey("Numpad0").unwrap(), "Numpad0");
        assert_eq!(normalize_hotkey("NumpadAdd").unwrap(), "NumpadAdd");
        assert_eq!(normalize_hotkey("[").unwrap(), "BracketLeft");
        assert_eq!(normalize_hotkey("q").unwrap(), "Q");
    }

    #[test]
    fn normalizes_modifier_order_and_roundtrips() {
        let cases = [
            ("alt+q", "Alt+Q"),
            ("shift+ctrl+KeyA", "Ctrl+Shift+A"),
            ("Alt+Shift+Digit1", "Alt+Shift+1"),
            ("Backquote", "Backquote"),
            ("Ctrl+Alt+Backquote", "Ctrl+Alt+Backquote"),
            ("Tab", "Tab"),
            ("ArrowUp", "ArrowUp"),
        ];
        for (input, expected) in cases {
            let normalized = normalize_hotkey(input).unwrap();
            assert_eq!(normalized, expected, "input={input}");
            // 规范化后的字符串必须能再次被 global-hotkey 解析
            let reparsed = Shortcut::from_str(&normalized).unwrap();
            assert_eq!(format_canonical_shortcut(&reparsed), expected);
        }
    }

    #[test]
    fn rejects_invalid_or_disallowed_hotkeys() {
        assert!(normalize_hotkey("").is_err());
        assert!(normalize_hotkey("   ").is_err());
        assert!(normalize_hotkey("Escape").is_err());
        assert!(normalize_hotkey("Esc").is_err());
        assert!(normalize_hotkey("NumpadEqual").is_err());
        assert!(normalize_hotkey("Ctrl+Shift").is_err());
        assert!(normalize_hotkey("NotAKey").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn foreground_watcher_starts_notifies_and_stops_cleanly() {
        use std::sync::mpsc;
        use std::time::Duration;

        let (tx, rx) = mpsc::channel::<bool>();
        let mut watcher = ForegroundGameWatcher::start(false, move |is_game| {
            let _ = tx.send(is_game);
        })
        .expect("Windows 前台窗口监听应成功启动");

        let initial = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("应在启动后立即收到初始前台状态同步");
        assert_eq!(initial, crate::capture::is_game_window_foreground());

        watcher.stop();
    }
}
