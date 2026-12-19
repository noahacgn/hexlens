pub mod preprocess;

use image::RgbaImage;
use thiserror::Error;

use crate::models::WindowRect;

pub(crate) const MIN_GAME_WINDOW_WIDTH: u32 = 480;
pub(crate) const MIN_GAME_WINDOW_HEIGHT: u32 = 320;

const GAME_PROCESS_NAMES: &[&str] = &[
    "tfttencentclient-win64-shipping.exe",
    "tfttencentclient.exe",
    "tftclient-win64-shipping.exe",
    "league of legends.exe",
];

const GAME_WINDOW_TITLES: &[&str] = &[
    "云顶之弈",
    "tfttencentclient",
    "teamfight tactics",
    "league of legends (tm) client",
];

const IGNORED_PROCESSES: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "360chrome.exe",
    "360se.exe",
    "qqbrowser.exe",
    "quark.exe",
    "code.exe",
    "cursor.exe",
    "idea64.exe",
    "clion64.exe",
    "webstorm64.exe",
    "pycharm64.exe",
    "windsurf.exe",
    "antigravity.exe",
    "windowsterminal.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "conhost.exe",
    "notepad.exe",
    "notepad++.exe",
    "typora.exe",
    "obsidian.exe",
    "notion.exe",
    "wechat.exe",
    "weixin.exe",
    "qq.exe",
    "tim.exe",
    "discord.exe",
    "telegram.exe",
    "dingtalk.exe",
    "feishu.exe",
    "lark.exe",
    "kook.exe",
    "yy.exe",
    "explorer.exe",
    "wegame.exe",
    "tgp_browser.exe",
    "hexlens.exe",
];

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("游戏窗口已最小化或尺寸无效")]
    InvalidWindowSize,
    #[error("Windows 截图失败: {0}")]
    Platform(String),
}

#[derive(Debug, Clone)]
pub struct GameWindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub rect: WindowRect,
}

#[derive(Debug)]
pub struct CapturedFrame {
    pub image: RgbaImage,
    pub window: GameWindowInfo,
}

pub(crate) fn title_matches_game_hint(title: &str) -> bool {
    let title_lower = title.trim().to_ascii_lowercase();
    !title_lower.is_empty() && GAME_WINDOW_TITLES.iter().any(|&t| title_lower.contains(t))
}

pub(crate) fn match_game_priority(process_name: &str, title: &str) -> u8 {
    let proc_lower = process_name.trim().to_ascii_lowercase();
    if !proc_lower.is_empty() && GAME_PROCESS_NAMES.iter().any(|&p| p == proc_lower) {
        return 2;
    }

    if !IGNORED_PROCESSES.iter().any(|&p| p == proc_lower) && title_matches_game_hint(title) {
        return 1;
    }

    0
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStringExt;

    use image::RgbaImage;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClientRect, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    use super::{
        match_game_priority, CaptureError, CapturedFrame, GameWindowInfo, MIN_GAME_WINDOW_HEIGHT,
        MIN_GAME_WINDOW_WIDTH,
    };
    use crate::models::WindowRect;

    struct EnumContext {
        own_pid: u32,
        pid_to_exe: HashMap<u32, String>,
        best_priority: u8,
        best_area: u64,
        found: Option<GameWindowInfo>,
    }

    pub fn find_game_window() -> Option<GameWindowInfo> {
        let mut ctx = EnumContext {
            own_pid: std::process::id(),
            pid_to_exe: snapshot_process_names(),
            best_priority: 0,
            best_area: 0,
            found: None,
        };

        unsafe {
            let _ = EnumWindows(Some(enum_window_proc), LPARAM(&mut ctx as *mut _ as isize));
        }

        ctx.found
    }

    /// 仅检查当前前台窗口是否为运行中的云顶之弈游戏窗口（不枚举其它窗口）。
    pub fn find_foreground_game_window() -> Option<GameWindowInfo> {
        let hwnd = unsafe { GetForegroundWindow() };
        classify_game_window(hwnd, std::process::id(), find_process_name_by_pid)
            .map(|(_, info)| info)
    }

    pub(crate) fn is_game_hwnd(hwnd: HWND) -> bool {
        classify_game_window(hwnd, std::process::id(), find_process_name_by_pid).is_some()
    }

    pub fn is_game_window_foreground() -> bool {
        find_foreground_game_window().is_some()
    }

    /// 轻量检查指定窗口是否可见、未最小化、非自身进程且尺寸达到游戏窗口门槛，返回所属 PID。
    pub(crate) fn inspect_candidate_window_pid(hwnd: HWND, own_pid: u32) -> Option<u32> {
        unsafe {
            if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return None;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == own_pid {
                return None;
            }
            let rect = get_window_client_rect(hwnd)?;
            if rect.width < MIN_GAME_WINDOW_WIDTH || rect.height < MIN_GAME_WINDOW_HEIGHT {
                return None;
            }
            Some(pid)
        }
    }

    fn classify_game_window(
        hwnd: HWND,
        own_pid: u32,
        resolve_proc_name: impl FnOnce(u32) -> String,
    ) -> Option<(u8, GameWindowInfo)> {
        unsafe {
            if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return None;
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == own_pid {
                return None;
            }

            let rect = get_window_client_rect(hwnd)?;
            if rect.width < MIN_GAME_WINDOW_WIDTH || rect.height < MIN_GAME_WINDOW_HEIGHT {
                return None;
            }

            let process_name = resolve_proc_name(pid);
            let title = get_window_title(hwnd);
            let priority = match_game_priority(&process_name, &title);
            if priority == 0 {
                return None;
            }

            Some((
                priority,
                GameWindowInfo {
                    hwnd: hwnd.0 as isize,
                    title,
                    process_name,
                    rect,
                },
            ))
        }
    }

    /// 使用 Toolhelp32 快照枚举 PID -> 进程名，完全不调用 OpenProcess，兼容反作弊与高权限游戏进程
    fn snapshot_process_names() -> HashMap<u32, String> {
        let mut map = HashMap::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return map;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = OsString::from_wide(&entry.szExeFile[..end])
                        .to_string_lossy()
                        .to_string();
                    map.insert(entry.th32ProcessID, name);
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        map
    }

    /// 按需查询单个 PID 的进程名，找到即提前退出，同样不调用 OpenProcess
    fn find_process_name_by_pid(target_pid: u32) -> String {
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return String::new();
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut found = String::new();
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    if entry.th32ProcessID == target_pid {
                        let end = entry
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szExeFile.len());
                        found = OsString::from_wide(&entry.szExeFile[..end])
                            .to_string_lossy()
                            .to_string();
                        break;
                    }
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
            found
        }
    }

    unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumContext);

        let Some((priority, info)) = classify_game_window(hwnd, ctx.own_pid, |pid| {
            ctx.pid_to_exe.get(&pid).cloned().unwrap_or_default()
        }) else {
            return BOOL(1);
        };

        let area = info.rect.width as u64 * info.rect.height as u64;
        if priority > ctx.best_priority || (priority == ctx.best_priority && area > ctx.best_area) {
            ctx.best_priority = priority;
            ctx.best_area = area;
            ctx.found = Some(info);
        }

        BOOL(1)
    }

    pub(crate) fn get_window_title(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let written = GetWindowTextW(hwnd, &mut buf);
            OsString::from_wide(&buf[..written as usize])
                .to_string_lossy()
                .to_string()
        }
    }

    pub fn get_window_client_rect(hwnd: HWND) -> Option<WindowRect> {
        unsafe {
            let mut client = RECT::default();
            if GetClientRect(hwnd, &mut client).is_err() {
                return None;
            }
            let width = (client.right - client.left).max(0) as u32;
            let height = (client.bottom - client.top).max(0) as u32;
            if width == 0 || height == 0 {
                return None;
            }
            let mut origin = POINT { x: 0, y: 0 };
            if !ClientToScreen(hwnd, &mut origin).as_bool() {
                return None;
            }
            let dpi = GetDpiForWindow(hwnd);
            let dpi = if dpi == 0 { 96 } else { dpi };
            Some(WindowRect {
                x: origin.x,
                y: origin.y,
                width,
                height,
                dpi,
            })
        }
    }

    pub fn capture_foreground_game_frame() -> Result<Option<CapturedFrame>, CaptureError> {
        let Some(info) = find_foreground_game_window() else {
            return Ok(None);
        };
        let image = capture_screen_rect(info.rect)?;
        Ok(Some(CapturedFrame {
            image,
            window: info,
        }))
    }

    pub fn capture_screen_rect(rect: WindowRect) -> Result<RgbaImage, CaptureError> {
        if rect.width == 0 || rect.height == 0 {
            return Err(CaptureError::InvalidWindowSize);
        }

        unsafe {
            let screen_dc = GetDC(HWND::default());
            if screen_dc.is_invalid() {
                return Err(CaptureError::Platform("GetDC 失败".into()));
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_invalid() {
                ReleaseDC(HWND::default(), screen_dc);
                return Err(CaptureError::Platform("CreateCompatibleDC 失败".into()));
            }

            let bmp = CreateCompatibleBitmap(screen_dc, rect.width as i32, rect.height as i32);
            if bmp.is_invalid() {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(HWND::default(), screen_dc);
                return Err(CaptureError::Platform("CreateCompatibleBitmap 失败".into()));
            }

            let old = SelectObject(mem_dc, bmp);
            let blt_res = BitBlt(
                mem_dc,
                0,
                0,
                rect.width as i32,
                rect.height as i32,
                screen_dc,
                rect.x,
                rect.y,
                SRCCOPY,
            );

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: rect.width as i32,
                    biHeight: -(rect.height as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bgra = vec![0u8; (rect.width * rect.height * 4) as usize];
            let lines = if blt_res.is_ok() {
                GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    rect.height,
                    Some(bgra.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };

            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(HWND::default(), screen_dc);

            if blt_res.is_err() || lines == 0 {
                return Err(CaptureError::Platform("BitBlt / GetDIBits 截屏失败".into()));
            }

            // BGRA -> RGBA
            for chunk in bgra.chunks_exact_mut(4) {
                chunk.swap(0, 2);
                chunk[3] = 255;
            }

            RgbaImage::from_raw(rect.width, rect.height, bgra)
                .ok_or_else(|| CaptureError::Platform("无法构建 RGBA 图像缓冲".into()))
        }
    }
}

#[cfg(windows)]
pub(crate) use win::{get_window_title, inspect_candidate_window_pid, is_game_hwnd};

#[cfg(windows)]
pub use win::{
    capture_foreground_game_frame, capture_screen_rect, find_foreground_game_window,
    find_game_window, is_game_window_foreground,
};

#[cfg(not(windows))]
pub fn find_game_window() -> Option<GameWindowInfo> {
    None
}

#[cfg(not(windows))]
pub fn find_foreground_game_window() -> Option<GameWindowInfo> {
    None
}

#[cfg(not(windows))]
pub fn is_game_window_foreground() -> bool {
    false
}

#[cfg(not(windows))]
pub fn capture_foreground_game_frame() -> Result<Option<CapturedFrame>, CaptureError> {
    Err(CaptureError::Platform("仅支持 Windows 平台".into()))
}

#[cfg(not(windows))]
pub fn capture_screen_rect(_rect: WindowRect) -> Result<RgbaImage, CaptureError> {
    Err(CaptureError::Platform("仅支持 Windows 平台".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_known_game_processes_with_highest_priority() {
        assert_eq!(
            match_game_priority("TFTTencentClient-Win64-Shipping.exe", ""),
            2
        );
        assert_eq!(
            match_game_priority("League of Legends.exe", "League of Legends (TM) Client"),
            2
        );
        assert_eq!(match_game_priority("tftclient-win64-shipping.exe", "TFT"), 2);
    }

    #[test]
    fn matches_title_fallback_and_excludes_non_game_apps() {
        assert_eq!(match_game_priority("custom_client.exe", "云顶之弈"), 1);
        assert_eq!(match_game_priority("chrome.exe", "云顶之弈攻略 - Google Chrome"), 0);
        assert_eq!(match_game_priority("idea64.exe", "tft-helper - 云顶之弈"), 0);
        assert_eq!(match_game_priority("WeChat.exe", "云顶之弈开黑群"), 0);
        assert_eq!(match_game_priority("WeGame.exe", "WeGame - 云顶之弈"), 0);
        assert_eq!(match_game_priority("explorer.exe", "云顶之弈"), 0);
        assert_eq!(match_game_priority("hexlens.exe", "HexLens 云顶之弈"), 0);
        assert_eq!(match_game_priority("notepad.exe", "Teamfight Tactics Notes"), 0);
    }
}
