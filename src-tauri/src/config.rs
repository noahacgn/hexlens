use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;
use tracing::{info, warn};

use crate::hotkey::{normalize_hotkey, DEFAULT_HOTKEY};
use crate::models::{default_armory_region, default_augment_regions, AppConfig};

const APP_DIR_NAME: &str = "HexLens";
const PORTABLE_DATA_DIR: &str = "hexlens-data";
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
    pub mode: String,
    pub base_dir: PathBuf,
}

impl StoragePaths {
    pub fn resolve() -> Result<Self, StorageError> {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let has_portable_marker = exe_dir.join("portable").exists()
                    || exe_dir.join("portable.txt").exists();
                if has_portable_marker {
                    let portable_dir = exe_dir.join(PORTABLE_DATA_DIR);
                    if ensure_dir_writable(&portable_dir) {
                        info!("启用便携同目录存储: {}", portable_dir.display());
                        return Ok(Self {
                            mode: "portable".to_string(),
                            base_dir: portable_dir,
                        });
                    }
                    warn!(
                        "检测到 portable 标记但目录不可写 ({})，将回退至系统用户目录",
                        portable_dir.display()
                    );
                }
            }
        }

        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let appdata_dir = PathBuf::from(local_app_data).join(APP_DIR_NAME);
            if ensure_dir_writable(&appdata_dir) {
                return Ok(Self {
                    mode: "appdata".to_string(),
                    base_dir: appdata_dir,
                });
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            let fallback = cwd.join(PORTABLE_DATA_DIR);
            if ensure_dir_writable(&fallback) {
                return Ok(Self {
                    mode: "portable".to_string(),
                    base_dir: fallback,
                });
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
    if cfg.augment_regions.len() != 3 {
        cfg.augment_regions = default_augment_regions();
    } else {
        for (idx, region) in cfg.augment_regions.iter_mut().enumerate() {
            region.index = idx;
            region.name_box = region.name_box.normalized();
            region.icon_box = region.icon_box.normalized();
            region.badge_anchor[0] = region.badge_anchor[0].clamp(0.0, 1.0);
            region.badge_anchor[1] = region.badge_anchor[1].clamp(0.0, 1.0);
        }
    }
    cfg.armory_region.panel_box = cfg.armory_region.panel_box.normalized();
    cfg.armory_region.name_band = cfg.armory_region.name_band.normalized();
    if cfg.armory_region.panel_box.width() < 0.20 || cfg.armory_region.panel_box.height() < 0.05 {
        cfg.armory_region = default_armory_region();
    } else {
        if cfg.armory_region.name_band.width() < 0.15
            || cfg.armory_region.name_band.height() < 0.015
        {
            cfg.armory_region.name_band = default_armory_region().name_band;
        }
        cfg.armory_region.badge_y = cfg.armory_region.badge_y.clamp(0.05, 0.98);
    }
    if cfg.process_names.is_empty() && cfg.window_titles.is_empty() {
        let def = AppConfig::default();
        cfg.process_names = def.process_names;
        cfg.window_titles = def.window_titles;
    }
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
