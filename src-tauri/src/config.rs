use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;
use tracing::warn;

use crate::hotkey::{normalize_hotkey, DEFAULT_HOTKEY};
use crate::models::AppConfig;

const APP_DIR_NAME: &str = "HexLens";
const FALLBACK_DATA_DIR: &str = "hexlens-data";
const CONFIG_FILE_NAME: &str = "config.json";
const AUGMENTS_CACHE_FILE_NAME: &str = "augments_cache.json";
const ITEMS_CACHE_FILE_NAME: &str = "items_cache.json";

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("无法解析数据存储目录")]
    NoWritableDir,
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON 序列化错误: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub base_dir: PathBuf,
}

impl StoragePaths {
    pub fn resolve() -> Result<Self, StorageError> {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let appdata_dir = PathBuf::from(local_app_data).join(APP_DIR_NAME);
            if ensure_dir_writable(&appdata_dir) {
                return Ok(Self {
                    base_dir: appdata_dir,
                });
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            let fallback = cwd.join(FALLBACK_DATA_DIR);
            if ensure_dir_writable(&fallback) {
                return Ok(Self { base_dir: fallback });
            }
        }

        Err(StorageError::NoWritableDir)
    }

    pub fn config_path(&self) -> PathBuf {
        self.base_dir.join(CONFIG_FILE_NAME)
    }

    pub fn augments_cache_path(&self) -> PathBuf {
        self.base_dir.join(AUGMENTS_CACHE_FILE_NAME)
    }

    pub fn items_cache_path(&self) -> PathBuf {
        self.base_dir.join(ITEMS_CACHE_FILE_NAME)
    }

    pub fn load_config(&self) -> AppConfig {
        let path = self.config_path();
        if !path.exists() {
            let cfg = AppConfig::default();
            let _ = self.save_config(&cfg);
            return cfg;
        }
        match fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AppConfig>(&raw).ok())
        {
            Some(mut cfg) => {
                sanitize_config(&mut cfg);
                cfg
            }
            None => {
                warn!("配置文件读取或解析失败，已使用默认配置");
                AppConfig::default()
            }
        }
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), StorageError> {
        let mut normalized = config.clone();
        sanitize_config(&mut normalized);
        let json = serde_json::to_string_pretty(&normalized)?;
        write_atomic(&self.config_path(), json.as_bytes())
    }
}

fn sanitize_config(cfg: &mut AppConfig) {
    if cfg.hotkey.trim().is_empty() {
        cfg.hotkey = DEFAULT_HOTKEY.to_string();
    } else if let Ok(normalized) = normalize_hotkey(&cfg.hotkey) {
        cfg.hotkey = normalized;
    }
    cfg.proxy_url = cfg.proxy_url.trim().to_string();
}

fn ensure_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write_test");
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}
