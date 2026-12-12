#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use tracing::warn;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
        INFINITE,
    };

    use super::AcquireOutcome;

    const MUTEX_NAME: PCWSTR = w!("Local\\HexLens.SingleInstance.Mutex");
    const ACTIVATE_EVENT_NAME: PCWSTR = w!("Local\\HexLens.SingleInstance.Activate");
    const RESTART_RETRY_ATTEMPTS: usize = 40;
    const RESTART_RETRY_INTERVAL: Duration = Duration::from_millis(100);

    pub struct SingleInstanceGuard {
        mutex_handle: Option<isize>,
        event_handle: Option<isize>,
        stop_flag: Arc<AtomicBool>,
    }

    impl SingleInstanceGuard {
        pub fn acquire(wait_for_restart: bool) -> AcquireOutcome {
            let max_attempts = if wait_for_restart {
                RESTART_RETRY_ATTEMPTS
            } else {
                1
            };

            for attempt in 0..max_attempts {
                let handle = match unsafe { CreateMutexW(None, false, MUTEX_NAME) } {
                    Ok(h) if !h.is_invalid() => h,
                    Ok(_) => return AcquireOutcome::Unavailable,
                    Err(err) => {
                        warn!("创建单实例互斥量失败，跳过防双开保护: {}", err);
                        return AcquireOutcome::Unavailable;
                    }
                };

                let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
                if !already_exists {
                    let event_handle = match unsafe {
                        CreateEventW(None, false, false, ACTIVATE_EVENT_NAME)
                    } {
                        Ok(ev) if !ev.is_invalid() => Some(ev.0 as isize),
                        Ok(_) => None,
                        Err(err) => {
                            warn!("创建单实例唤起事件失败: {}", err);
                            None
                        }
                    };

                    return AcquireOutcome::Primary(Self {
                        mutex_handle: Some(handle.0 as isize),
                        event_handle,
                        stop_flag: Arc::new(AtomicBool::new(false)),
                    });
                }

                unsafe {
                    let _ = CloseHandle(handle);
                }

                if attempt + 1 < max_attempts {
                    thread::sleep(RESTART_RETRY_INTERVAL);
                }
            }

            signal_existing_instance();
            AcquireOutcome::AlreadyRunning
        }

        pub fn start_activation_listener<F>(&mut self, on_activate: F)
        where
            F: Fn() + Send + 'static,
        {
            let Some(raw_event) = self.event_handle.take() else {
                return;
            };
            let stop_flag = Arc::clone(&self.stop_flag);

            thread::spawn(move || {
                let event = HANDLE(raw_event as *mut c_void);
                loop {
                    let wait = unsafe { WaitForSingleObject(event, INFINITE) };
                    if stop_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    if wait == WAIT_OBJECT_0 {
                        on_activate();
                    } else {
                        break;
                    }
                }
                unsafe {
                    let _ = CloseHandle(event);
                }
            });
        }

        /// 在提权重启等需要交接单实例锁的场景下主动释放互斥量并结束监听线程
        pub fn release(&mut self) {
            self.stop_flag.store(true, Ordering::SeqCst);

            if let Some(raw_mutex) = self.mutex_handle.take() {
                unsafe {
                    let _ = CloseHandle(HANDLE(raw_mutex as *mut c_void));
                }
            }

            if let Some(raw_event) = self.event_handle.take() {
                unsafe {
                    let _ = CloseHandle(HANDLE(raw_event as *mut c_void));
                }
            } else {
                // 监听线程持有 event_handle，通过独立句柄触发一次事件使其立即退出
                signal_existing_instance();
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            self.release();
        }
    }

    fn signal_existing_instance() {
        unsafe {
            if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, ACTIVATE_EVENT_NAME) {
                if !event.is_invalid() {
                    let _ = SetEvent(event);
                    let _ = CloseHandle(event);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::AcquireOutcome;

    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire(_wait_for_restart: bool) -> AcquireOutcome {
            AcquireOutcome::Primary(Self)
        }

        pub fn start_activation_listener<F>(&mut self, _on_activate: F)
        where
            F: Fn() + Send + 'static,
        {
        }

        pub fn release(&mut self) {}
    }
}

pub use platform::SingleInstanceGuard;

pub const ELEVATED_RESTART_ARG: &str = "--elevated-restart";

pub enum AcquireOutcome {
    Primary(SingleInstanceGuard),
    AlreadyRunning,
    Unavailable,
}

pub fn has_elevated_restart_arg<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .any(|arg| arg.as_ref() == ELEVATED_RESTART_ARG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_elevated_restart_flag() {
        assert!(has_elevated_restart_arg([
            "hexlens.exe",
            "--elevated-restart"
        ]));
        assert!(!has_elevated_restart_arg(["hexlens.exe"]));
        assert!(!has_elevated_restart_arg(["hexlens.exe", "--other"]));
    }
}
