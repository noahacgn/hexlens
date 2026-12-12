use std::collections::{HashMap, HashSet};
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
    curve: Option<String>,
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

        // 腾讯国服 hex.js 仅用于补充国服译名别名、精确中文描述和图标，失败不阻断同步
        let (patch_version, tencent_map) = match self.fetch_tencent_enrichment().await {
            Ok(res) => res,
            Err(err) => {
                warn!("腾讯官方 hex.js 补充拉取跳过: {}", err);
                (String::new(), HashMap::new())
            }
        };

        let records = merge_augment_records(tier_rows, lookup_resp.augments, &tencent_map);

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
        let unique_apis: HashSet<&str> = dataset
            .augments
            .iter()
            .map(|a| a.api_name.as_str())
            .collect();
        assert_eq!(unique_apis.len(), dataset.augments.len());
        if let Ok(export_path) = std::env::var("HEXLENS_EXPORT_DATASET") {
            let json = serde_json::to_vec(&dataset).expect("serialize dataset");
            std::fs::write(&export_path, json).expect("write exported dataset");
        }
    }
}
