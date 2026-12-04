pub mod preprocess;

use image::RgbaImage;
use thiserror::Error;

#[cfg(not(windows))]
use crate::models::AppConfig;
use crate::models::WindowRect;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("未检测到运行中的云顶之弈游戏窗口")]
    WindowNotFound,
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
        EnumWindows, GetClientRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible,
    };

    use super::{CaptureError, CapturedFrame, GameWindowInfo};
    use crate::models::{AppConfig, WindowRect};

    const IGNORED_PROCESSES: &[&str] = &[
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "brave.exe",
        "opera.exe",
        "code.exe",
        "hexlens.exe",
    ];

    struct EnumContext {
        own_pid: u32,
        pid_to_exe: HashMap<u32, String>,
        process_names: Vec<String>,
        window_titles: Vec<String>,
        best_priority: u8,
        best_area: u64,
        found: Option<GameWindowInfo>,
    }

    pub fn find_game_window(config: &AppConfig) -> Option<GameWindowInfo> {
        let mut ctx = EnumContext {
            own_pid: std::process::id(),
            pid_to_exe: snapshot_process_names(),
            process_names: config
                .process_names
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            window_titles: config
                .window_titles
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            best_priority: 0,
            best_area: 0,
            found: None,
        };

        unsafe {
            let _ = EnumWindows(Some(enum_window_proc), LPARAM(&mut ctx as *mut _ as isize));
        }

        ctx.found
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

    unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumContext);

        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == ctx.own_pid {
            return BOOL(1);
        }

        let Some(rect) = get_window_client_rect(hwnd) else {
            return BOOL(1);
        };
        if rect.width < 480 || rect.height < 320 {
            return BOOL(1);
        }

        let process_name = ctx.pid_to_exe.get(&pid).cloned().unwrap_or_default();
        let proc_lower = process_name.to_ascii_lowercase();
        let title = get_window_title(hwnd);
        let title_lower = title.to_ascii_lowercase();

        let priority = if !proc_lower.is_empty()
            && ctx.process_names.iter().any(|p| p == &proc_lower)
        {
            2
        } else if !title_lower.is_empty()
            && !IGNORED_PROCESSES.iter().any(|p| p == &proc_lower)
            && ctx.window_titles.iter().any(|t| title_lower.contains(t))
        {
            1
        } else {
            0
        };

        if priority == 0 {
            return BOOL(1);
        }

        let area = rect.width as u64 * rect.height as u64;
        if priority > ctx.best_priority || (priority == ctx.best_priority && area > ctx.best_area) {
            ctx.best_priority = priority;
            ctx.best_area = area;
            ctx.found = Some(GameWindowInfo {
                hwnd: hwnd.0 as isize,
                title,
                process_name,
                rect,
            });
        }

        BOOL(1)
    }

    fn get_window_title(hwnd: HWND) -> String {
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

    pub fn capture_game_frame(config: &AppConfig) -> Result<CapturedFrame, CaptureError> {
        let info = find_game_window(config).ok_or(CaptureError::WindowNotFound)?;
        let image = capture_screen_rect(info.rect)?;
        Ok(CapturedFrame {
            image,
            window: info,
        })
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
pub use win::{capture_game_frame, capture_screen_rect, find_game_window};

#[cfg(not(windows))]
pub fn find_game_window(_config: &AppConfig) -> Option<GameWindowInfo> {
    None
}

#[cfg(not(windows))]
pub fn capture_game_frame(_config: &AppConfig) -> Result<CapturedFrame, CaptureError> {
    Err(CaptureError::Platform("仅支持 Windows 平台".into()))
}

#[cfg(not(windows))]
pub fn capture_screen_rect(_rect: WindowRect) -> Result<RgbaImage, CaptureError> {
    Err(CaptureError::Platform("仅支持 Windows 平台".into()))
}
