use std::collections::HashMap;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::Deserialize;
use tracing::{info, warn};

use crate::data::{DataError, DataProvider};
use crate::models::{AugmentDataset, AugmentRarity, AugmentRecord};

const METATFT_TIERS_URL: &str = "https://api-hc.metatft.com/tft-stat-api/augments_tiers";
const METATFT_LOOKUP_TEMPLATE: &str = "https://data.metatft.com/lookups/{set}_latest_zh_cn.json";
const TENCENT_HEX_URL: &str = "https://game.gtimg.cn/images/lol/act/img/tft/js/hex.js";

#[derive(Debug, Clone)]
pub struct MetaTftProvider {
    pub proxy_url: String,
    pub mirror_base_url: String,
}

impl MetaTftProvider {
    pub fn new(proxy_url: String, mirror_base_url: String) -> Self {
        Self {
            proxy_url: proxy_url.trim().to_string(),
            mirror_base_url: mirror_base_url.trim().to_string(),
        }
    }

    fn build_client(&self, use_proxy: bool) -> Result<Client, DataError> {
        let mut builder = Client::builder()
            .user_agent("HexLens/0.1.0 (+https://github.com/hexlens)")
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10));

        if use_proxy && !self.proxy_url.is_empty() {
            let proxy = reqwest::Proxy::all(&self.proxy_url)
                .map_err(|e| DataError::InvalidProxy(format!("{}: {}", self.proxy_url, e)))?;
            builder = builder.proxy(proxy);
        }

        builder.build().map_err(DataError::Http)
    }

    fn apply_mirror(&self, raw_url: &str) -> String {
        if self.mirror_base_url.is_empty() {
            return raw_url.to_string();
        }
        if self.mirror_base_url.contains("{url}") {
            return self.mirror_base_url.replace("{url}", raw_url);
        }
        let base = self.mirror_base_url.trim_end_matches('/');
        format!("{base}/{raw_url}")
    }
}

#[derive(Debug, Deserialize)]
struct MetaTftTiersResponse {
    tft_set: Option<String>,
    updated: Option<i64>,
    content: Option<MetaTftOuterContent>,
}

#[derive(Debug, Deserialize)]
struct MetaTftOuterContent {
    author: Option<MetaTftAuthor>,
    content: Option<MetaTftInnerContent>,
}

#[derive(Debug, Deserialize)]
struct MetaTftAuthor {
    #[serde(rename = "gameName")]
    game_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MetaTftInnerContent {
    #[serde(rename = "tierList", default)]
    tier_list: Vec<MetaTftTierRow>,
}

#[derive(Debug, Deserialize)]
struct MetaTftTierRow {
    label: Option<String>,
    #[serde(default)]
    content: Vec<MetaTftTierEntry>,
}

#[derive(Debug, Deserialize)]
struct MetaTftTierEntry {
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MetaTftLookupResponse {
    #[serde(default)]
    augments: Vec<MetaTftLookupAugment>,
}

#[derive(Debug, Deserialize)]
struct MetaTftLookupAugment {
    #[serde(rename = "apiName")]
    api_name: Option<String>,
    name: Option<String>,
    rarity: Option<String>,
    #[serde(default)]
    manual_tags: Vec<String>,
    #[serde(default)]
    rounds: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct TencentHexResponse {
    version: Option<String>,
    #[serde(default)]
    data: HashMap<String, TencentHexItem>,
}

#[derive(Debug, Deserialize)]
struct TencentHexItem {
    #[serde(rename = "type")]
    rarity_type: Option<String>,
    name: Option<String>,
    #[serde(rename = "imgUrl")]
    img_url: Option<String>,
    augments: Option<String>,
    description: Option<String>,
}

impl DataProvider for MetaTftProvider {
    fn name(&self) -> &'static str {
        "MetaTFT"
    }

    async fn fetch_augments(&self) -> Result<AugmentDataset, DataError> {
        let client = self.build_client(true)?;
        let tiers_url = self.apply_mirror(METATFT_TIERS_URL);
        info!("开始同步 MetaTFT 强化符文评级: {}", tiers_url);

        let tiers_resp: MetaTftTiersResponse = client
            .get(&tiers_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let tft_set = tiers_resp
            .tft_set
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "TFTSet19".to_string());
        let updated_ms = tiers_resp.updated.unwrap_or(0);
        let outer = tiers_resp
            .content
            .ok_or_else(|| DataError::InvalidPayload("MetaTFT 响应缺少 content 字段".into()))?;
        let author = outer
            .author
            .and_then(|a| a.game_name)
            .unwrap_or_else(|| "MetaTFT".to_string());
        let tier_rows = outer
            .content
            .map(|c| c.tier_list)
            .unwrap_or_default();

        if tier_rows.is_empty() {
            return Err(DataError::InvalidPayload("MetaTFT 评级列表为空".into()));
        }

        let lookup_raw_url = METATFT_LOOKUP_TEMPLATE.replace("{set}", &tft_set);
        let lookup_url = self.apply_mirror(&lookup_raw_url);
        info!("拉取 MetaTFT 中文词库: {}", lookup_url);

        let lookup_resp: MetaTftLookupResponse = client
            .get(&lookup_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut zh_map: HashMap<String, MetaTftLookupAugment> = HashMap::new();
        for aug in lookup_resp.augments {
            if let Some(api_name) = aug.api_name.clone().filter(|s| !s.is_empty()) {
                zh_map.insert(api_name, aug);
            }
        }

        // 腾讯国服 hex.js 仅用于补充国服译名别名、精确中文描述和图标，失败不阻断同步
        let (patch_version, tencent_map) = match self.fetch_tencent_enrichment().await {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 hex.js 补充拉取跳过: {}", err);
                (String::new(), HashMap::new())
            }
        };

        let mut records = Vec::with_capacity(400);
        for row in tier_rows {
            let tier = row
                .label
                .unwrap_or_else(|| "?".to_string())
                .trim()
                .to_ascii_uppercase();
            for entry in row.content {
                let Some(api_name) = entry.id.filter(|s| !s.is_empty()) else {
                    continue;
                };

                let zh = zh_map.get(&api_name);
                let hx = tencent_map.get(&api_name);

                let zh_name = zh
                    .and_then(|a| a.name.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let hx_name = hx
                    .and_then(|a| a.name.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                let Some(primary_name) = zh_name.or(hx_name) else {
                    continue;
                };

                let mut aliases = Vec::new();
                if let (Some(zn), Some(hn)) = (zh_name, hx_name) {
                    if zn != hn {
                        aliases.push(hn.to_string());
                    }
                }

                let rarity = zh
                    .and_then(|a| a.rarity.as_deref())
                    .map(AugmentRarity::from_str_loose)
                    .filter(|r| *r != AugmentRarity::Unknown)
                    .or_else(|| {
                        hx.and_then(|a| a.rarity_type.as_deref())
                            .map(AugmentRarity::from_str_loose)
                    })
                    .unwrap_or(AugmentRarity::Unknown);

                let tags = zh.map(|a| a.manual_tags.clone()).unwrap_or_default();
                let rounds = zh.map(|a| a.rounds.clone()).unwrap_or_default();
                let description = hx
                    .and_then(|a| a.description.clone())
                    .unwrap_or_default();
                let icon_url = hx.and_then(|a| a.img_url.clone()).unwrap_or_default();

                records.push(AugmentRecord {
                    api_name,
                    name: primary_name.to_string(),
                    aliases,
                    tier: tier.clone(),
                    rarity,
                    tags,
                    rounds,
                    description,
                    icon_url,
                });
            }
        }

        if records.is_empty() {
            return Err(DataError::InvalidPayload("合并后无有效中文符文记录".into()));
        }

        info!(
            "MetaTFT 同步完成: 赛季 {}，版本 {}，共 {} 条强化符文",
            tft_set, patch_version, records.len()
        );

        Ok(AugmentDataset {
            source: self.name().to_string(),
            tft_set,
            patch_version,
            author,
            updated_ms,
            synced_at: Utc::now().to_rfc3339(),
            augments: records,
        })
    }
}

impl MetaTftProvider {
    async fn fetch_tencent_enrichment(
        &self,
    ) -> Result<(String, HashMap<String, TencentHexItem>), DataError> {
        // 国内直连腾讯 CDN 速度最快，不强绑海外代理
        let direct_client = self.build_client(false)?;
        let resp: TencentHexResponse = direct_client
            .get(TENCENT_HEX_URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut by_api = HashMap::with_capacity(resp.data.len());
        for item in resp.data.into_values() {
            if let Some(api_name) = item.augments.clone().filter(|s| !s.is_empty()) {
                by_api.insert(api_name, item);
            }
        }
        Ok((resp.version.unwrap_or_default(), by_api))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_url_formatting() {
        let p1 = MetaTftProvider::new(String::new(), String::new());
        assert_eq!(p1.apply_mirror("https://a.com/x"), "https://a.com/x");

        let p2 = MetaTftProvider::new(String::new(), "https://mirror.test/".to_string());
        assert_eq!(
            p2.apply_mirror("https://a.com/x"),
            "https://mirror.test/https://a.com/x"
        );

        let p3 = MetaTftProvider::new(
            String::new(),
            "https://proxy.test/fetch?target={url}".to_string(),
        );
        assert_eq!(
            p3.apply_mirror("https://a.com/x"),
            "https://proxy.test/fetch?target=https://a.com/x"
        );
    }

    #[tokio::test]
    async fn live_metatft_sync_when_enabled() {
        if std::env::var("HEXLENS_LIVE_SYNC").ok().as_deref() != Some("1") {
            return;
        }
        let provider = MetaTftProvider::new(String::new(), String::new());
        let dataset = provider.fetch_augments().await.expect("live sync failed");
        println!(
            "Live synced: set={} patch={} count={}",
            dataset.tft_set,
            dataset.patch_version,
            dataset.augments.len()
        );
        assert!(dataset.augments.len() > 200);
        assert!(dataset.augments.iter().any(|a| a.tier == "S"));
    }
}
