use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::Deserialize;
use tracing::{info, warn};

use crate::data::{DataError, DataProvider};
use crate::models::{
    AugmentDataset, AugmentRarity, AugmentRecord, ItemCategory, ItemDataset, ItemRecord,
};

const METATFT_TIERS_URL: &str = "https://api-hc.metatft.com/tft-stat-api/augments_tiers";
const METATFT_ITEMS_URL: &str = "https://api-hc.metatft.com/tft-stat-api/items_matches?queue=1100&patch=current&days=3&rank=DIAMOND,MASTER,GRANDMASTER,CHALLENGER&permit_filter_adjustment=true";
const METATFT_LOOKUP_TEMPLATE: &str = "https://data.metatft.com/lookups/{set}_latest_zh_cn.json";
const TENCENT_HEX_URL: &str = "https://game.gtimg.cn/images/lol/act/img/tft/js/hex.js";
const TENCENT_EQUIP_URL: &str = "https://game.gtimg.cn/images/lol/act/img/tft/js/equip.js";
const DEFAULT_ITEM_RANK_LABEL: &str = "钻石+ · 近3天";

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
    #[serde(default)]
    items: Vec<MetaTftLookupItem>,
}

#[derive(Debug, Deserialize)]
struct MetaTftLookupAugment {
    #[serde(rename = "apiName")]
    api_name: Option<String>,
    name: Option<String>,
    rarity: Option<String>,
    #[serde(default)]
    curve: Option<String>,
    #[serde(default)]
    manual_tags: Vec<String>,
    #[serde(default)]
    rounds: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MetaTftLookupItem {
    #[serde(rename = "apiName")]
    api_name: Option<String>,
    name: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    composition: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct MetaTftItemsResponse {
    tft_set: Option<String>,
    updated: Option<i64>,
    #[serde(default)]
    games: Option<Vec<MetaTftGamesBucket>>,
    #[serde(default)]
    games_no_cashout: Option<Vec<MetaTftGamesBucket>>,
    #[serde(default)]
    results: Option<Vec<MetaTftItemStatRow>>,
    #[serde(default)]
    results_no_cashout: Option<Vec<MetaTftItemStatRow>>,
    #[serde(default)]
    resolved_patch: Option<MetaTftResolvedPatch>,
}

#[derive(Debug, Deserialize)]
struct MetaTftGamesBucket {
    count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct MetaTftResolvedPatch {
    patch: Option<String>,
    b_patch_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MetaTftItemStatRow {
    #[serde(rename = "itemName")]
    item_name: Option<String>,
    #[serde(default)]
    places: Vec<u64>,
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

#[derive(Debug, Deserialize)]
struct TencentEquipResponse {
    version: Option<String>,
    #[serde(default)]
    data: Vec<TencentEquipItem>,
}

#[derive(Debug, Deserialize)]
struct TencentEquipItem {
    name: Option<String>,
    effect: Option<String>,
    #[serde(rename = "imagePath")]
    image_path: Option<String>,
    #[serde(rename = "englishName")]
    english_name: Option<String>,
}

struct TencentEquipEnrichment {
    patch_version: String,
    by_api_lower: HashMap<String, TencentEquipItem>,
    by_name: HashMap<String, TencentEquipItem>,
}

impl Default for TencentEquipEnrichment {
    fn default() -> Self {
        Self {
            patch_version: String::new(),
            by_api_lower: HashMap::new(),
            by_name: HashMap::new(),
        }
    }
}

impl DataProvider for MetaTftProvider {
    fn name(&self) -> &'static str {
        "MetaTFT"
    }

    async fn fetch_augments(&self) -> Result<AugmentDataset, DataError> {
        let client = self.build_client(true)?;
        let tiers_resp = self.fetch_augment_tiers_raw(&client).await?;
        let tft_set = tiers_resp
            .tft_set
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "TFTSet19".to_string());
        let lookup_resp = self.fetch_lookup_raw(&client, &tft_set).await?;
        let (patch_version, tencent_map) = match self.fetch_tencent_enrichment().await {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 hex.js 补充拉取跳过: {}", err);
                (String::new(), HashMap::new())
            }
        };
        self.build_augment_dataset(tiers_resp, lookup_resp.augments, patch_version, &tencent_map)
    }

    async fn fetch_items(&self) -> Result<ItemDataset, DataError> {
        let client = self.build_client(true)?;
        let items_resp = self.fetch_items_matches_raw(&client).await?;
        let tft_set = items_resp
            .tft_set
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "TFTSet19".to_string());
        let lookup_resp = self.fetch_lookup_raw(&client, &tft_set).await?;
        let equip = match self.fetch_tencent_equip_enrichment().await {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 equip.js 补充拉取跳过: {}", err);
                TencentEquipEnrichment::default()
            }
        };
        self.build_item_dataset(items_resp, lookup_resp.items, &equip)
    }
}

impl MetaTftProvider {
    /// 并行同步强化符文与装备两套数据（复用单次 MetaTFT 中文词库拉取，互不阻断单侧异常）
    pub async fn fetch_all(
        &self,
    ) -> (Result<AugmentDataset, DataError>, Result<ItemDataset, DataError>) {
        let client = match self.build_client(true) {
            Ok(c) => c,
            Err(err) => {
                let msg = err.to_string();
                return (
                    Err(DataError::InvalidProxy(msg.clone())),
                    Err(DataError::InvalidProxy(msg)),
                );
            }
        };

        let (tiers_res, items_res, hex_res, equip_res) = tokio::join!(
            self.fetch_augment_tiers_raw(&client),
            self.fetch_items_matches_raw(&client),
            self.fetch_tencent_enrichment(),
            self.fetch_tencent_equip_enrichment(),
        );

        let tft_set = tiers_res
            .as_ref()
            .ok()
            .and_then(|r| r.tft_set.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                items_res
                    .as_ref()
                    .ok()
                    .and_then(|r| r.tft_set.clone())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| "TFTSet19".to_string());

        let lookup_res = if tiers_res.is_ok() || items_res.is_ok() {
            Some(self.fetch_lookup_raw(&client, &tft_set).await)
        } else {
            None
        };

        let (hex_patch, tencent_hex) = match hex_res {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 hex.js 补充拉取跳过: {}", err);
                (String::new(), HashMap::new())
            }
        };
        let tencent_equip = match equip_res {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 equip.js 补充拉取跳过: {}", err);
                TencentEquipEnrichment::default()
            }
        };

        let (lookup_augments, lookup_items, lookup_err) = match lookup_res {
            Some(Ok(l)) => (Some(l.augments), Some(l.items), None),
            Some(Err(e)) => (None, None, Some(e.to_string())),
            None => (None, None, None),
        };

        let augment_result = match (tiers_res, lookup_augments) {
            (Ok(tiers), Some(augs)) => {
                self.build_augment_dataset(tiers, augs, hex_patch, &tencent_hex)
            }
            (Err(e), _) => Err(e),
            (Ok(_), None) => Err(DataError::InvalidPayload(
                lookup_err
                    .clone()
                    .unwrap_or_else(|| "拉取 MetaTFT 中文词库失败".into()),
            )),
        };

        let item_result = match (items_res, lookup_items) {
            (Ok(items_raw), Some(items_lookup)) => {
                self.build_item_dataset(items_raw, items_lookup, &tencent_equip)
            }
            (Err(e), _) => Err(e),
            (Ok(_), None) => Err(DataError::InvalidPayload(
                lookup_err.unwrap_or_else(|| "拉取 MetaTFT 中文词库失败".into()),
            )),
        };

        (augment_result, item_result)
    }

    async fn fetch_augment_tiers_raw(
        &self,
        client: &Client,
    ) -> Result<MetaTftTiersResponse, DataError> {
        let tiers_url = self.apply_mirror(METATFT_TIERS_URL);
        info!("开始同步 MetaTFT 强化符文评级: {}", tiers_url);
        client
            .get(&tiers_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .map_err(DataError::Http)
    }

    async fn fetch_items_matches_raw(
        &self,
        client: &Client,
    ) -> Result<MetaTftItemsResponse, DataError> {
        let items_url = self.apply_mirror(METATFT_ITEMS_URL);
        info!("开始同步 MetaTFT 装备统计数据: {}", items_url);
        client
            .get(&items_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .map_err(DataError::Http)
    }

    async fn fetch_lookup_raw(
        &self,
        client: &Client,
        tft_set: &str,
    ) -> Result<MetaTftLookupResponse, DataError> {
        let lookup_raw_url = METATFT_LOOKUP_TEMPLATE.replace("{set}", tft_set);
        let lookup_url = self.apply_mirror(&lookup_raw_url);
        info!("拉取 MetaTFT 中文词库: {}", lookup_url);
        client
            .get(&lookup_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .map_err(DataError::Http)
    }

    fn build_augment_dataset(
        &self,
        tiers_resp: MetaTftTiersResponse,
        lookup_augments: Vec<MetaTftLookupAugment>,
        patch_version: String,
        tencent_map: &HashMap<String, TencentHexItem>,
    ) -> Result<AugmentDataset, DataError> {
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

        let records = merge_augment_records(tier_rows, lookup_augments, tencent_map);
        if records.is_empty() {
            return Err(DataError::InvalidPayload("合并后无有效中文符文记录".into()));
        }

        info!(
            "MetaTFT 符文同步完成: 赛季 {}，版本 {}，共 {} 条强化符文",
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

    fn build_item_dataset(
        &self,
        items_resp: MetaTftItemsResponse,
        lookup_items: Vec<MetaTftLookupItem>,
        equip: &TencentEquipEnrichment,
    ) -> Result<ItemDataset, DataError> {
        let tft_set = items_resp
            .tft_set
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "TFTSet19".to_string());
        let updated_ms = items_resp.updated.unwrap_or(0);
        let games_total = items_resp
            .games
            .as_ref()
            .and_then(|g| g.first())
            .and_then(|b| b.count)
            .unwrap_or(0);
        let games_no_cashout = items_resp
            .games_no_cashout
            .as_ref()
            .and_then(|g| g.first())
            .and_then(|b| b.count)
            .filter(|&c| c > 0)
            .unwrap_or(games_total);

        let patch_version = if !equip.patch_version.is_empty() {
            equip.patch_version.clone()
        } else {
            items_resp
                .resolved_patch
                .as_ref()
                .and_then(|rp| {
                    let base = rp.patch.as_deref()?;
                    match rp.b_patch_version.as_deref().filter(|s| !s.is_empty()) {
                        Some(b) => Some(format!("{base}{b}")),
                        None => Some(base.to_string()),
                    }
                })
                .unwrap_or_default()
        };

        let results = items_resp.results.unwrap_or_default();
        if results.is_empty() {
            return Err(DataError::InvalidPayload("MetaTFT 装备统计列表为空".into()));
        }
        let no_cashout = items_resp.results_no_cashout.unwrap_or_default();

        let records = merge_item_records(
            results,
            no_cashout,
            games_total,
            games_no_cashout,
            lookup_items,
            equip,
        );
        if records.is_empty() {
            return Err(DataError::InvalidPayload("合并后无有效中文装备记录".into()));
        }

        info!(
            "MetaTFT 装备同步完成: 赛季 {}，样本对局 {} 场，共 {} 件装备",
            tft_set,
            games_total,
            records.len()
        );

        Ok(ItemDataset {
            source: self.name().to_string(),
            tft_set,
            patch_version,
            rank_filter: DEFAULT_ITEM_RANK_LABEL.to_string(),
            updated_ms,
            synced_at: Utc::now().to_rfc3339(),
            games_count: games_total,
            items: records,
        })
    }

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

    async fn fetch_tencent_equip_enrichment(&self) -> Result<TencentEquipEnrichment, DataError> {
        let direct_client = self.build_client(false)?;
        let resp: TencentEquipResponse = direct_client
            .get(TENCENT_EQUIP_URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut by_api_lower = HashMap::with_capacity(resp.data.len());
        let mut by_name = HashMap::with_capacity(resp.data.len());
        for item in resp.data {
            if let Some(en) = item
                .english_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                by_api_lower.insert(
                    en.to_ascii_lowercase(),
                    TencentEquipItem {
                        name: item.name.clone(),
                        effect: item.effect.clone(),
                        image_path: item.image_path.clone(),
                        english_name: item.english_name.clone(),
                    },
                );
            }
            if let Some(cn) = item.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                by_name.entry(cn.to_string()).or_insert(item);
            }
        }
        Ok(TencentEquipEnrichment {
            patch_version: resp.version.unwrap_or_default(),
            by_api_lower,
            by_name,
        })
    }
}

/// 按 MetaTFT 词库标签与 apiName 规则划分装备品类
pub fn classify_item_category(
    api_name: &str,
    tags: &[String],
    composition: &[String],
) -> ItemCategory {
    let has_tag = |needle: &str| tags.iter().any(|t| t == needle);

    if has_tag("Artifact")
        || has_tag("Item.Equippable.Item.Artifact")
        || api_name.contains("Artifact")
    {
        ItemCategory::Artifact
    } else if has_tag("Radiant")
        || has_tag("Item.Equippable.Item.Radiant")
        || api_name.contains("Radiant")
    {
        ItemCategory::Radiant
    } else if has_tag("Emblem")
        || has_tag("Item.Equippable.Item.Emblem")
        || api_name.contains("Emblem")
        || composition.iter().any(|c| {
            c.contains("Spatula") || c.contains("FryingPan")
        })
    {
        ItemCategory::Emblem
    } else if has_tag("Support") || has_tag("Item.Equippable.Item.Support") {
        ItemCategory::Support
    } else if has_tag("Component") || has_tag("Item.Equippable.Item.Component") {
        ItemCategory::Component
    } else if has_tag("Item.Equippable.Item.Craftable")
        || !composition.is_empty()
        || api_name.contains("TFT_Item_")
    {
        ItemCategory::Craftable
    } else {
        ItemCategory::Other
    }
}

/// 1:1 复刻 MetaTFT 官网 `/items`（Items.js）的 S/A/B/C/D 评级公式：
/// - 神器 / 光明 / 辅助 / 冠冕(ForceOfNature)：`u = 4.5 - avg_place`
/// - `_GenAE` 特殊装：`u = (4.5 - avg_place + 0.125) * freq^0.125`
/// - 纹章：`u = (4.5 - avg_place + 0.125) * freq^0.25`
/// - 普通成装 / 散件：`u = (4.5 - avg_place + 0.5) * freq`
/// - 阈值：`> 0.3 → S`，`> 0.2 → A`，`> 0.1 → B`，`> 0 → C`，其余 `D`
pub fn compute_metatft_item_tier(
    api_name: &str,
    tags: &[String],
    category: ItemCategory,
    avg_place: f32,
    frequency: f32,
) -> (String, f32) {
    let lower = api_name.to_ascii_lowercase();
    let is_special_zero = api_name.contains("Storyweaver")
        || api_name.contains("Inkshadow")
        || category == ItemCategory::Artifact
        || category == ItemCategory::Support
        || category == ItemCategory::Radiant
        || tags.iter().any(|t| t == "Artifact" || t == "Support")
        || api_name.contains("Radiant")
        || lower.contains("forceofnature");

    let (c, n): (f32, f32) = if is_special_zero {
        (0.0, 0.0)
    } else if api_name.contains("_GenAE") {
        (0.125, 0.125)
    } else if category == ItemCategory::Emblem {
        (0.125, 0.25)
    } else {
        (0.5, 1.0)
    };

    let freq_term = if n == 0.0 {
        1.0
    } else {
        frequency.max(0.0).powf(n)
    };
    let u = (4.5 - avg_place + c) * freq_term;
    let tier = if u > 0.3 {
        "S"
    } else if u > 0.2 {
        "A"
    } else if u > 0.1 {
        "B"
    } else if u > 0.0 {
        "C"
    } else {
        "D"
    };
    (tier.to_string(), u)
}

fn tier_sort_rank(tier: &str) -> u8 {
    match tier {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 5,
    }
}

fn merge_item_records(
    results: Vec<MetaTftItemStatRow>,
    results_no_cashout: Vec<MetaTftItemStatRow>,
    games_total: u64,
    games_no_cashout: u64,
    lookup_items: Vec<MetaTftLookupItem>,
    equip: &TencentEquipEnrichment,
) -> Vec<ItemRecord> {
    let mut lookup_map: HashMap<String, MetaTftLookupItem> =
        HashMap::with_capacity(lookup_items.len());
    for item in lookup_items {
        if let Some(api_name) = item.api_name.clone().filter(|s| !s.is_empty()) {
            lookup_map.insert(api_name, item);
        }
    }

    let mut no_cashout_map: HashMap<String, MetaTftItemStatRow> =
        HashMap::with_capacity(results_no_cashout.len());
    for row in results_no_cashout {
        if let Some(api_name) = row.item_name.clone().filter(|s| !s.is_empty()) {
            no_cashout_map.insert(api_name, row);
        }
    }

    let mut records = Vec::with_capacity(results.len());
    let mut seen = HashSet::with_capacity(results.len());

    for row in results {
        let Some(api_name) = row.item_name.clone().filter(|s| !s.is_empty()) else {
            continue;
        };
        if !seen.insert(api_name.clone()) {
            continue;
        }
        let Some(zh) = lookup_map.get(&api_name) else {
            continue;
        };
        let tags = zh.tags.as_deref().unwrap_or(&[]);
        let composition = zh.composition.as_deref().unwrap_or(&[]);
        let category = classify_item_category(&api_name, tags, composition);

        let use_no_cashout =
            (category == ItemCategory::Radiant || category == ItemCategory::Artifact)
                && no_cashout_map.contains_key(&api_name);
        let (places, denom_games) = if use_no_cashout {
            (&no_cashout_map[&api_name].places, games_no_cashout.max(1))
        } else {
            (&row.places, games_total.max(1))
        };

        let sample_count: u64 = places.iter().sum();
        if sample_count == 0 {
            continue;
        }

        let weighted_sum: f64 = places
            .iter()
            .enumerate()
            .map(|(i, &c)| (i as f64 + 1.0) * c as f64)
            .sum();
        let avg_place = (weighted_sum / sample_count as f64) as f32;
        let top4_count: u64 = places.iter().take(4).sum();
        let top4_rate = (top4_count as f64 / sample_count as f64) as f32;
        let win_rate = (*places.first().unwrap_or(&0) as f64 / sample_count as f64) as f32;
        let frequency = (sample_count as f64 / denom_games as f64) as f32;

        let (tier, tier_score) =
            compute_metatft_item_tier(&api_name, tags, category, avg_place, frequency);

        let zh_name = zh
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let tencent = equip
            .by_api_lower
            .get(&api_name.to_ascii_lowercase())
            .or_else(|| zh_name.and_then(|n| equip.by_name.get(n)));

        let eq_name = tencent
            .and_then(|e| e.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let Some(primary_name) = zh_name.or(eq_name) else {
            continue;
        };

        let mut aliases = Vec::new();
        if let (Some(zn), Some(en)) = (zh_name, eq_name) {
            if zn != en {
                aliases.push(en.to_string());
            }
        }

        records.push(ItemRecord {
            api_name,
            name: primary_name.to_string(),
            aliases,
            tier,
            tier_score,
            category,
            avg_place,
            top4_rate,
            win_rate,
            frequency,
            sample_count,
            description: tencent
                .and_then(|e| e.effect.clone())
                .unwrap_or_default(),
            icon_url: tencent
                .and_then(|e| e.image_path.clone())
                .unwrap_or_default(),
        });
    }

    records.sort_by(|a, b| {
        tier_sort_rank(&a.tier)
            .cmp(&tier_sort_rank(&b.tier))
            .then_with(|| {
                b.tier_score
                    .partial_cmp(&a.tier_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                a.avg_place
                    .partial_cmp(&b.avg_place)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    records
}

fn curve_to_api_name(curve: Option<&str>) -> Option<String> {
    let suffix = curve?.trim().strip_prefix("CT_")?;
    if suffix.is_empty() {
        return None;
    }
    Some(format!("DA_{suffix}"))
}

fn rarity_suffix(rarity: AugmentRarity) -> Option<&'static str> {
    match rarity {
        AugmentRarity::Silver => Some("Silver"),
        AugmentRarity::Gold => Some("Gold"),
        AugmentRarity::Prismatic => Some("Prismatic"),
        AugmentRarity::Unknown => None,
    }
}

fn rarities_compatible(a: AugmentRarity, b: AugmentRarity) -> bool {
    a == AugmentRarity::Unknown || b == AugmentRarity::Unknown || a == b
}

fn lookup_tencent_with_rarity<'a>(
    tencent_map: &'a HashMap<String, TencentHexItem>,
    key: &str,
    expected_rarity: AugmentRarity,
) -> Option<&'a TencentHexItem> {
    let item = tencent_map.get(key)?;
    let hx_rarity = item
        .rarity_type
        .as_deref()
        .map(AugmentRarity::from_str_loose)
        .unwrap_or(AugmentRarity::Unknown);
    if rarities_compatible(expected_rarity, hx_rarity) {
        Some(item)
    } else {
        None
    }
}

fn resolve_tencent_item<'a>(
    api_name: &str,
    zh: &MetaTftLookupAugment,
    zh_rarity: AugmentRarity,
    unique_curve_da: Option<&str>,
    is_multi: bool,
    tier_ids: &HashSet<String>,
    tencent_map: &'a HashMap<String, TencentHexItem>,
) -> Option<&'a TencentHexItem> {
    if is_multi {
        if let Some(cda) = unique_curve_da {
            if let Some(item) = lookup_tencent_with_rarity(tencent_map, cda, zh_rarity) {
                return Some(item);
            }
            if let Some(suffix) = rarity_suffix(zh_rarity) {
                let with_rarity = format!("{cda}{suffix}");
                if let Some(item) = lookup_tencent_with_rarity(tencent_map, &with_rarity, zh_rarity)
                {
                    return Some(item);
                }
            }
            // 同 apiName 多变体下，若 curve 已明确标识变体但国服表无该条，绝不回落到父 apiName 避免别名串味
            return None;
        }

        // 无唯一 curve 时，仅当国服译名与当前变体同名且阶位兼容才关联
        let item = lookup_tencent_with_rarity(tencent_map, api_name, zh_rarity)?;
        let zn = zh.name.as_deref().map(str::trim).unwrap_or("");
        let hn = item.name.as_deref().map(str::trim).unwrap_or("");
        if !zn.is_empty() && zn == hn {
            Some(item)
        } else {
            None
        }
    } else {
        if let Some(item) = tencent_map.get(api_name) {
            return Some(item);
        }
        if let Some(cda) = unique_curve_da {
            if cda != api_name && !tier_ids.contains(cda) {
                if let Some(item) = lookup_tencent_with_rarity(tencent_map, cda, zh_rarity) {
                    return Some(item);
                }
                if let Some(suffix) = rarity_suffix(zh_rarity) {
                    let with_rarity = format!("{cda}{suffix}");
                    if !tier_ids.contains(&with_rarity) {
                        if let Some(item) =
                            lookup_tencent_with_rarity(tencent_map, &with_rarity, zh_rarity)
                        {
                            return Some(item);
                        }
                    }
                }
            }
        }
        None
    }
}

fn allocate_unique_api_name(base: String, seen: &mut HashSet<String>) -> String {
    if seen.insert(base.clone()) {
        return base;
    }
    let mut seq = 2usize;
    loop {
        let candidate = format!("{base}#{seq}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        seq += 1;
    }
}

/// 合并 MetaTFT 评级榜、中文词库与腾讯国服 hex.js：
/// - 保留 MetaTFT 词库中同 `apiName` 的所有变体（如暴击符文 / 暴击符文+、手气不错 / 手气不错+、
///   蘑菇大礼包 / 蘑菇大礼包 II、获得21金币 / 获得28金币 / 知识下载 II），避免后项覆盖前项；
/// - 借助全局唯一的 `curve`（`CT_xxx` → `DA_xxx`）与国服 `hex.js` 精准对齐，防止跨变体别名污染，
///   同时保证每条输出记录拥有全局唯一的 `api_name`。
fn merge_augment_records(
    tier_rows: Vec<MetaTftTierRow>,
    lookup_augments: Vec<MetaTftLookupAugment>,
    tencent_map: &HashMap<String, TencentHexItem>,
) -> Vec<AugmentRecord> {
    let tier_ids: HashSet<String> = tier_rows
        .iter()
        .flat_map(|row| row.content.iter())
        .filter_map(|e| e.id.as_ref().filter(|s| !s.is_empty()).cloned())
        .collect();

    let mut zh_map: HashMap<String, Vec<MetaTftLookupAugment>> = HashMap::new();
    let mut curve_counts: HashMap<String, usize> = HashMap::new();
    for aug in lookup_augments {
        if let Some(curve) = aug
            .curve
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *curve_counts.entry(curve.to_string()).or_insert(0) += 1;
        }
        if let Some(api_name) = aug.api_name.clone().filter(|s| !s.is_empty()) {
            zh_map.entry(api_name).or_default().push(aug);
        }
    }

    let mut records = Vec::with_capacity(400);
    let mut seen_api_names: HashSet<String> = HashSet::with_capacity(400);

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

            if let Some(variants) = zh_map.get(&api_name).filter(|v| !v.is_empty()) {
                let is_multi = variants.len() > 1;
                for zh in variants {
                    let unique_curve_da = zh
                        .curve
                        .as_deref()
                        .map(str::trim)
                        .filter(|c| !c.is_empty() && curve_counts.get(*c) == Some(&1))
                        .and_then(|c| curve_to_api_name(Some(c)));

                    // 若多变体中某子变体已在 MetaTFT 评级榜拥有独立条目，跳过父条目下的重复生成
                    if is_multi {
                        if let Some(ref cda) = unique_curve_da {
                            if cda != &api_name && tier_ids.contains(cda) {
                                continue;
                            }
                        }
                    }

                    let zh_rarity = zh
                        .rarity
                        .as_deref()
                        .map(AugmentRarity::from_str_loose)
                        .unwrap_or(AugmentRarity::Unknown);

                    let hx = resolve_tencent_item(
                        &api_name,
                        zh,
                        zh_rarity,
                        unique_curve_da.as_deref(),
                        is_multi,
                        &tier_ids,
                        tencent_map,
                    );

                    let zh_name = zh
                        .name
                        .as_deref()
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

                    let rarity = if zh_rarity != AugmentRarity::Unknown {
                        zh_rarity
                    } else {
                        hx.and_then(|a| a.rarity_type.as_deref())
                            .map(AugmentRarity::from_str_loose)
                            .unwrap_or(AugmentRarity::Unknown)
                    };

                    let preferred_api = if is_multi {
                        unique_curve_da.unwrap_or_else(|| api_name.clone())
                    } else {
                        api_name.clone()
                    };
                    let resolved_api = allocate_unique_api_name(preferred_api, &mut seen_api_names);

                    records.push(AugmentRecord {
                        api_name: resolved_api,
                        name: primary_name.to_string(),
                        aliases,
                        tier: tier.clone(),
                        rarity,
                        tags: zh.manual_tags.clone(),
                        rounds: zh.rounds.clone(),
                        description: hx.and_then(|a| a.description.clone()).unwrap_or_default(),
                        icon_url: hx.and_then(|a| a.img_url.clone()).unwrap_or_default(),
                    });
                }
            } else if let Some(hx) = tencent_map.get(&api_name) {
                let Some(primary_name) = hx
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let rarity = hx
                    .rarity_type
                    .as_deref()
                    .map(AugmentRarity::from_str_loose)
                    .unwrap_or(AugmentRarity::Unknown);
                let resolved_api = allocate_unique_api_name(api_name, &mut seen_api_names);

                records.push(AugmentRecord {
                    api_name: resolved_api,
                    name: primary_name.to_string(),
                    aliases: Vec::new(),
                    tier: tier.clone(),
                    rarity,
                    tags: Vec::new(),
                    rounds: Vec::new(),
                    description: hx.description.clone().unwrap_or_default(),
                    icon_url: hx.img_url.clone().unwrap_or_default(),
                });
            }
        }
    }

    records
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

    #[test]
    fn merge_preserves_duplicate_api_name_variants_and_aligns_tencent() {
        let tier_rows = vec![MetaTftTierRow {
            label: Some("A".into()),
            content: vec![
                MetaTftTierEntry {
                    id: Some("DA_CritQuintessence".into()),
                },
                MetaTftTierEntry {
                    id: Some("DA_BundleOShrooms".into()),
                },
                MetaTftTierEntry {
                    id: Some("DA_GainGold".into()),
                },
                MetaTftTierEntry {
                    id: Some("DA_Steamroll".into()),
                },
                MetaTftTierEntry {
                    id: Some("DA_DangerousDuet".into()),
                },
            ],
        }];

        let lookup_augments = vec![
            MetaTftLookupAugment {
                api_name: Some("DA_CritQuintessence".into()),
                name: Some("暴击符文".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_CritQuintessence".into()),
                manual_tags: vec!["combat".into(), "econ".into()],
                rounds: vec!["2-1".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_CritQuintessence".into()),
                name: Some("暴击符文+".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_CritQuintessencePlus".into()),
                manual_tags: vec!["combat".into(), "econ".into()],
                rounds: vec!["3-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_BundleOShrooms".into()),
                name: Some("蘑菇大礼包 II".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_BundleOShroomsGold".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["2-1".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_BundleOShrooms".into()),
                name: Some("蘑菇大礼包".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_BundleOShrooms".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["2-1".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_GainGold".into()),
                name: Some("获得21金币".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_GainGold".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["3-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_GainGold".into()),
                name: Some("获得28金币".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_GainGoldPlus".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["4-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_GainGold".into()),
                name: Some("知识下载 II".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_KnowledgeDownloadII".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["4-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_Steamroll".into()),
                name: Some("跟上节奏".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_KeepingTempo".into()),
                manual_tags: vec!["econ".into()],
                rounds: vec!["2-1".into()],
            },
            // 共享 curve（出现 2 次）不应被错误用于单条目 fallback
            MetaTftLookupAugment {
                api_name: Some("DA_DangerousDuet".into()),
                name: Some("奇异二重奏".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_BestFriends".into()),
                manual_tags: vec!["combat".into()],
                rounds: vec!["3-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_BestFriends".into()),
                name: Some("最佳好友".into()),
                rarity: Some("Silver".into()),
                curve: Some("CT_BestFriends".into()),
                manual_tags: vec!["combat".into()],
                rounds: vec!["3-2".into()],
            },
        ];

        let mut tencent = HashMap::new();
        for (api, name, ty, desc) in [
            ("DA_CritQuintessence", "暴击符文", "1", "获得8金币。"),
            ("DA_CritQuintessencePlus", "暴击符文+", "1", "获得14金币。"),
            ("DA_BundleOShroomsGold", "蘑菇大礼包", "2", "获得11个蘑菇。"),
            ("DA_BundleOShroomsSilver", "蘑菇大礼包", "1", "获得6个蘑菇。"),
            ("DA_GainGold", "获得21金币", "2", "获得21金币。"),
            ("DA_GainGoldPlus", "获得21金币+", "2", "获得32金币。"),
            ("DA_KnowledgeDownloadII", "知识下载 II", "2", "获得30经验值。"),
            ("DA_KeepingTempo", "跟上节奏", "1", "赢得玩家对战后获得刷新。"),
            ("DA_BestFriends", "最佳好友", "1", "孤立友军获得攻速。"),
        ] {
            tencent.insert(
                api.to_string(),
                TencentHexItem {
                    rarity_type: Some(ty.to_string()),
                    name: Some(name.to_string()),
                    img_url: Some(format!("https://example.test/{api}.png")),
                    augments: Some(api.to_string()),
                    description: Some(desc.to_string()),
                },
            );
        }

        let records = merge_augment_records(tier_rows, lookup_augments, &tencent);

        let by_api: HashMap<&str, &AugmentRecord> =
            records.iter().map(|r| (r.api_name.as_str(), r)).collect();
        assert_eq!(by_api.len(), records.len(), "所有记录 api_name 必须全局唯一");

        let crit = by_api["DA_CritQuintessence"];
        assert_eq!(crit.name, "暴击符文");
        assert!(crit.aliases.is_empty());
        assert_eq!(crit.rounds, vec!["2-1"]);
        assert_eq!(crit.description, "获得8金币。");

        let crit_plus = by_api["DA_CritQuintessencePlus"];
        assert_eq!(crit_plus.name, "暴击符文+");
        assert!(crit_plus.aliases.is_empty());
        assert_eq!(crit_plus.rounds, vec!["3-2"]);
        assert_eq!(crit_plus.description, "获得14金币。");

        let shroom_gold = by_api["DA_BundleOShroomsGold"];
        assert_eq!(shroom_gold.name, "蘑菇大礼包 II");
        assert_eq!(shroom_gold.rarity, AugmentRarity::Gold);
        assert_eq!(shroom_gold.aliases, vec!["蘑菇大礼包"]);
        assert_eq!(shroom_gold.description, "获得11个蘑菇。");

        let shroom_silver = by_api["DA_BundleOShrooms"];
        assert_eq!(shroom_silver.name, "蘑菇大礼包");
        assert_eq!(shroom_silver.rarity, AugmentRarity::Silver);
        assert!(shroom_silver.aliases.is_empty());
        assert_eq!(shroom_silver.description, "获得6个蘑菇。");

        let gain21 = by_api["DA_GainGold"];
        assert_eq!(gain21.name, "获得21金币");
        assert!(gain21.aliases.is_empty());
        assert_eq!(gain21.rounds, vec!["3-2"]);

        let gain28 = by_api["DA_GainGoldPlus"];
        assert_eq!(gain28.name, "获得28金币");
        assert_eq!(gain28.aliases, vec!["获得21金币+"]);
        assert_eq!(gain28.rounds, vec!["4-2"]);

        let kd2 = by_api["DA_KnowledgeDownloadII"];
        assert_eq!(kd2.name, "知识下载 II");
        assert!(kd2.aliases.is_empty());
        assert_eq!(kd2.description, "获得30经验值。");

        // 唯一 curve 回退补充国服描述与图标
        let tempo = by_api["DA_Steamroll"];
        assert_eq!(tempo.description, "赢得玩家对战后获得刷新。");

        // 非唯一 curve（CT_BestFriends）不能误关联到最佳好友
        let duet = by_api["DA_DangerousDuet"];
        assert!(duet.description.is_empty());
        assert!(duet.aliases.is_empty());
    }

    #[test]
    fn merge_skips_variant_that_already_has_dedicated_tier_entry() {
        let tier_rows = vec![
            MetaTftTierRow {
                label: Some("S".into()),
                content: vec![MetaTftTierEntry {
                    id: Some("DA_KnowledgeDownloadII".into()),
                }],
            },
            MetaTftTierRow {
                label: Some("A".into()),
                content: vec![MetaTftTierEntry {
                    id: Some("DA_GainGold".into()),
                }],
            },
        ];
        let lookup_augments = vec![
            MetaTftLookupAugment {
                api_name: Some("DA_GainGold".into()),
                name: Some("获得21金币".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_GainGold".into()),
                manual_tags: vec![],
                rounds: vec!["3-2".into()],
            },
            MetaTftLookupAugment {
                api_name: Some("DA_GainGold".into()),
                name: Some("知识下载 II".into()),
                rarity: Some("Gold".into()),
                curve: Some("CT_KnowledgeDownloadII".into()),
                manual_tags: vec![],
                rounds: vec!["4-2".into()],
            },
        ];
        let mut tencent = HashMap::new();
        tencent.insert(
            "DA_KnowledgeDownloadII".into(),
            TencentHexItem {
                rarity_type: Some("2".into()),
                name: Some("知识下载 II".into()),
                img_url: None,
                augments: Some("DA_KnowledgeDownloadII".into()),
                description: Some("获得30经验值。".into()),
            },
        );

        let records = merge_augment_records(tier_rows, lookup_augments, &tencent);
        assert_eq!(records.len(), 2);
        let kd2 = records
            .iter()
            .find(|r| r.api_name == "DA_KnowledgeDownloadII")
            .unwrap();
        assert_eq!(kd2.tier, "S");
    }

    #[test]
    fn metatft_item_tier_formula_matches_website_for_all_categories() {
        // Artifact: u = 4.5 - avg_place (n = 0, c = 0)
        let (t_s, u_s) = compute_metatft_item_tier(
            "DA_Artifact_BlightingJewel",
            &["Artifact".into()],
            ItemCategory::Artifact,
            3.78,
            0.005,
        );
        assert_eq!(t_s, "S");
        assert!((u_s - 0.72).abs() < 1e-3);

        let (t_d, u_d) = compute_metatft_item_tier(
            "DA_Artifact_LudensTempest",
            &["Artifact".into()],
            ItemCategory::Artifact,
            4.54,
            0.004,
        );
        assert_eq!(t_d, "D");
        assert!(u_d < 0.0);

        // Radiant: u = 4.5 - avg_place
        let (t_rad, _) = compute_metatft_item_tier(
            "DA_BlueBuffRadiant",
            &["Radiant".into()],
            ItemCategory::Radiant,
            4.15,
            0.004,
        );
        assert_eq!(t_rad, "S");

        // Emblem: u = (4.5 - avg_place + 0.125) * freq^0.25
        let (t_emb, u_emb) = compute_metatft_item_tier(
            "DA_Mosher19_Emblem",
            &["Emblem".into()],
            ItemCategory::Emblem,
            3.31,
            0.046,
        );
        assert_eq!(t_emb, "S");
        assert!(u_emb > 0.55);

        // Craftable: u = (4.5 - avg_place + 0.5) * freq
        let (t_craft, u_craft) = compute_metatft_item_tier(
            "DA_GargoyleStoneplate",
            &["Item.Equippable.Item.Craftable".into()],
            ItemCategory::Craftable,
            4.42,
            0.747,
        );
        assert_eq!(t_craft, "S");
        assert!(u_craft > 0.40);

        // Component: u = (4.5 - avg_place + 0.5) * freq
        let (t_comp, _) = compute_metatft_item_tier(
            "DA_Component_GiantsBelt",
            &["Component".into()],
            ItemCategory::Component,
            4.55,
            0.0587,
        );
        assert_eq!(t_comp, "C");
    }

    #[test]
    fn merge_items_prefers_no_cashout_and_enriches_by_api_or_cn_name() {
        let results = vec![
            MetaTftItemStatRow {
                item_name: Some("DA_Artifact_BlightingJewel".into()),
                places: vec![500, 100, 50, 50, 50, 50, 50, 50],
            },
            MetaTftItemStatRow {
                item_name: Some("TFT_Emblem_CHANGEME".into()),
                places: vec![400, 300, 200, 200, 100, 100, 50, 50],
            },
        ];
        let results_no_cashout = vec![MetaTftItemStatRow {
            item_name: Some("DA_Artifact_BlightingJewel".into()),
            // avg = 4.25 => B tier (u = 0.25? wait 4.5 - 4.25 = 0.25 => A tier)
            places: vec![100, 100, 100, 100, 100, 100, 100, 100],
        }];
        let lookup_items = vec![
            MetaTftLookupItem {
                api_name: Some("DA_Artifact_BlightingJewel".into()),
                name: Some("枯萎珠宝".into()),
                tags: Some(vec!["Artifact".into()]),
                composition: Some(vec![]),
            },
            MetaTftLookupItem {
                api_name: Some("TFT_Emblem_CHANGEME".into()),
                name: Some("天才纹章".into()),
                tags: Some(vec!["Emblem".into()]),
                composition: Some(vec![]),
            },
        ];

        let mut equip = TencentEquipEnrichment::default();
        equip.by_api_lower.insert(
            "da_artifact_blightingjewel".into(),
            TencentEquipItem {
                name: Some("枯萎珠宝".into()),
                effect: Some("削减魔抗并回蓝。".into()),
                image_path: Some("https://example.test/jewel.png".into()),
                english_name: Some("DA_Artifact_BlightingJewel".into()),
            },
        );
        equip.by_name.insert(
            "天才纹章".into(),
            TencentEquipItem {
                name: Some("天才纹章".into()),
                effect: Some("携带者获得【天才】羁绊。".into()),
                image_path: Some("https://example.test/genius.png".into()),
                english_name: None,
            },
        );

        let merged = merge_item_records(results, results_no_cashout, 100_000, 95_000, lookup_items, &equip);
        assert_eq!(merged.len(), 2);

        let jewel = merged
            .iter()
            .find(|i| i.api_name == "DA_Artifact_BlightingJewel")
            .unwrap();
        // Uniform 1..8 avg is exactly 4.50 => D tier (confirms results_no_cashout was used!)
        assert!((jewel.avg_place - 4.5).abs() < 1e-3);
        assert_eq!(jewel.tier, "D");
        assert_eq!(jewel.description, "削减魔抗并回蓝。");

        let genius = merged
            .iter()
            .find(|i| i.api_name == "TFT_Emblem_CHANGEME")
            .unwrap();
        assert_eq!(genius.category, ItemCategory::Emblem);
        assert_eq!(genius.description, "携带者获得【天才】羁绊。");
    }

    #[tokio::test]
    async fn live_metatft_sync_when_enabled() {
        if std::env::var("HEXLENS_LIVE_SYNC").ok().as_deref() != Some("1") {
            return;
        }
        let provider = MetaTftProvider::new(String::new(), String::new());
        let (aug_res, item_res) = provider.fetch_all().await;
        let dataset = aug_res.expect("live augment sync failed");
        let items = item_res.expect("live item sync failed");
        println!(
            "Live synced augments: set={} patch={} count={}",
            dataset.tft_set,
            dataset.patch_version,
            dataset.augments.len()
        );
        println!(
            "Live synced items: set={} patch={} games={} count={}",
            items.tft_set,
            items.patch_version,
            items.games_count,
            items.items.len()
        );
        assert!(dataset.augments.len() > 200);
        assert!(dataset.augments.iter().any(|a| a.tier == "S"));
        let unique_apis: HashSet<&str> = dataset
            .augments
            .iter()
            .map(|a| a.api_name.as_str())
            .collect();
        assert_eq!(unique_apis.len(), dataset.augments.len());

        assert!(items.items.len() > 100);
        assert!(items.items.iter().any(|i| i.category == ItemCategory::Artifact && i.tier == "S"));
        assert!(items.items.iter().any(|i| i.name == "卢登的激荡"));
        if let Ok(export_path) = std::env::var("HEXLENS_EXPORT_DATASET") {
            let json = serde_json::to_vec(&dataset).expect("serialize dataset");
            std::fs::write(&export_path, json).expect("write exported dataset");
        }
        if let Ok(export_items_path) = std::env::var("HEXLENS_EXPORT_ITEMS_DATASET") {
            let json = serde_json::to_vec(&items).expect("serialize items dataset");
            std::fs::write(&export_items_path, json).expect("write exported items dataset");
        }
    }
}
