pub mod metatft;
pub mod seed;

use std::fs;
use std::future::Future;

use thiserror::Error;
use tracing::{info, warn};

use crate::config::{write_atomic, StorageError, StoragePaths};
use crate::data::metatft::MetaTftProvider;
use crate::data::seed::load_seed_dataset;
use crate::models::{AppConfig, AugmentDataset, DatasetSummary};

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
}

pub struct AugmentRepository {
    dataset: AugmentDataset,
    is_seed_fallback: bool,
}

impl AugmentRepository {
    pub fn load_initial(storage: &StoragePaths) -> Self {
        let cache_path = storage.cache_path();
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
                    return Self {
                        dataset,
                        is_seed_fallback: false,
                    };
                }
                _ => {
                    warn!("本地缓存文件无效，将回退至内置 S19 离线种子数据");
                }
            }
        }

        let seed = load_seed_dataset();
        info!(
            "使用内置离线种子数据: {} ({} 条)",
            seed.tft_set,
            seed.augments.len()
        );
        Self {
            dataset: seed,
            is_seed_fallback: true,
        }
    }

    pub fn dataset(&self) -> &AugmentDataset {
        &self.dataset
    }

    pub fn summary(&self) -> DatasetSummary {
        self.dataset.summary(self.is_seed_fallback)
    }

    pub fn replace_and_persist(
        &mut self,
        storage: &StoragePaths,
        dataset: AugmentDataset,
    ) -> Result<DatasetSummary, DataError> {
        let json = serde_json::to_vec(&dataset).map_err(StorageError::Serde)?;
        write_atomic(&storage.cache_path(), &json)?;
        self.dataset = dataset;
        self.is_seed_fallback = false;
        Ok(self.summary())
    }
}

pub async fn fetch_latest_dataset(config: &AppConfig) -> Result<AugmentDataset, DataError> {
    let provider = MetaTftProvider::new(config.proxy_url.clone(), config.mirror_base_url.clone());
    provider.fetch_augments().await
}
