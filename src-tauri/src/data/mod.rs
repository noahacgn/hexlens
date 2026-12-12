pub mod metatft;
pub mod seed;

use std::fs;
use std::future::Future;

use thiserror::Error;
use tracing::{info, warn};

use crate::config::{write_atomic, StorageError, StoragePaths};
use crate::data::metatft::MetaTftProvider;
use crate::data::seed::{load_seed_dataset, load_seed_items_dataset};
use crate::models::{
    AppConfig, AugmentDataset, DatasetBundle, DatasetsSummary, ItemDataset,
};

#[derive(Debug, Error)]
pub enum DataError {
    #[error("网络请求失败: {0}")]
    Http(#[from] reqwest::Error),
    #[error("代理地址无效: {0}")]
    InvalidProxy(String),
    #[error("接口返回结构异常: {0}")]
    InvalidPayload(String),
    #[error("本地缓存写入失败: {0}")]
    Storage(#[from] StorageError),
}

pub trait DataProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn fetch_augments(&self) -> impl Future<Output = Result<AugmentDataset, DataError>> + Send;
    fn fetch_items(&self) -> impl Future<Output = Result<ItemDataset, DataError>> + Send;
}

pub struct DatasetRepository {
    augments: AugmentDataset,
    augments_is_seed: bool,
    items: ItemDataset,
    items_is_seed: bool,
}

impl DatasetRepository {
    pub fn load_initial(storage: &StoragePaths) -> Self {
        let (augments, augments_is_seed) = load_cached_augments(storage);
        let (items, items_is_seed) = load_cached_items(storage);
        Self {
            augments,
            augments_is_seed,
            items,
            items_is_seed,
        }
    }

    pub fn augments(&self) -> &AugmentDataset {
        &self.augments
    }

    pub fn items(&self) -> &ItemDataset {
        &self.items
    }

    pub fn snapshot_bundle(&self) -> DatasetBundle {
        DatasetBundle {
            augments: self.augments.clone(),
            items: self.items.clone(),
        }
    }

    pub fn summary(&self) -> DatasetsSummary {
        DatasetsSummary {
            augments: self.augments.summary(self.augments_is_seed),
            items: self.items.summary(self.items_is_seed),
        }
    }

    pub fn replace_augments_and_persist(
        &mut self,
        storage: &StoragePaths,
        dataset: AugmentDataset,
    ) -> Result<(), DataError> {
        let json = serde_json::to_vec(&dataset).map_err(StorageError::Serde)?;
        write_atomic(&storage.augments_cache_path(), &json)?;
        self.augments = dataset;
        self.augments_is_seed = false;
        Ok(())
    }

    pub fn replace_items_and_persist(
        &mut self,
        storage: &StoragePaths,
        dataset: ItemDataset,
    ) -> Result<(), DataError> {
        let json = serde_json::to_vec(&dataset).map_err(StorageError::Serde)?;
        write_atomic(&storage.items_cache_path(), &json)?;
        self.items = dataset;
        self.items_is_seed = false;
        Ok(())
    }
}

fn load_cached_augments(storage: &StoragePaths) -> (AugmentDataset, bool) {
    let cache_path = storage.augments_cache_path();
    if cache_path.exists() {
        match fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AugmentDataset>(&raw).ok())
        {
            Some(dataset) if !dataset.augments.is_empty() => {
                info!(
                    "从本地缓存加载强化符文数据: {} ({} 条)",
                    dataset.tft_set,
                    dataset.augments.len()
                );
                return (dataset, false);
            }
            _ => {
                warn!("本地符文缓存文件无效，将回退至内置 S19 离线种子数据");
            }
        }
    }

    let seed = load_seed_dataset();
    info!(
        "使用内置离线符文种子数据: {} ({} 条)",
        seed.tft_set,
        seed.augments.len()
    );
    (seed, true)
}

fn load_cached_items(storage: &StoragePaths) -> (ItemDataset, bool) {
    let cache_path = storage.items_cache_path();
    if cache_path.exists() {
        match fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<ItemDataset>(&raw).ok())
        {
            Some(dataset) if !dataset.items.is_empty() => {
                info!(
                    "从本地缓存加载装备数据: {} ({} 件)",
                    dataset.tft_set,
                    dataset.items.len()
                );
                return (dataset, false);
            }
            _ => {
                warn!("本地装备缓存文件无效，将回退至内置 S19 离线种子数据");
            }
        }
    }

    let seed = load_seed_items_dataset();
    info!(
        "使用内置离线装备种子数据: {} ({} 件)",
        seed.tft_set,
        seed.items.len()
    );
    (seed, true)
}

pub struct SyncOutcome {
    pub augments: Result<AugmentDataset, DataError>,
    pub items: Result<ItemDataset, DataError>,
}

pub async fn fetch_latest_datasets(config: &AppConfig) -> SyncOutcome {
    let provider = MetaTftProvider::new(config.proxy_url.clone(), config.mirror_base_url.clone());
    let (augments, items) = provider.fetch_all().await;
    SyncOutcome { augments, items }
}
